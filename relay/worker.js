// The Ambush.GG relay: holds the Riot key, so that friends can use the app without ever seeing it,
// and counts ranked matches for the tier list and the builds, day and night, without anybody's PC.
// It answers only to people with the code, and passes on only the three questions the app needs.
// Secrets (set by setup.ps1): RIOT_KEY, INVITE, and SUPABASE_URL and SUPABASE_KEY for a shared history. Setting (wrangler.toml): REGION, whose matches are counted.

const SERVERS = {
  NA: ["na1", "americas"], BR: ["br1", "americas"], LAN: ["la1", "americas"], LAS: ["la2", "americas"],
  EUW: ["euw1", "europe"], EUNE: ["eun1", "europe"], TR: ["tr1", "europe"], RU: ["ru", "europe"], ME: ["me1", "europe"],
  KR: ["kr", "asia"], JP: ["jp1", "asia"], OCE: ["oc1", "sea"], SG: ["sg2", "sea"], TW: ["tw2", "sea"], VN: ["vn2", "sea"],
};
const PLATFORM = /^(na1|br1|la1|la2|euw1|eun1|tr1|ru|me1|kr|jp1|oc1|sg2|tw2|vn2)$/;
const REGION = /^(americas|europe|asia)$/;
/** What may be asked, of which servers, and for how many seconds an answer stays good. */
const ROUTES = [
  [/^\/riot\/account\/v1\/accounts\/by-riot-id\/[^/]{1,120}\/[^/]{1,40}$/, REGION, 86400],
  [/^\/lol\/spectator\/v5\/active-games\/by-summoner\/[\w-]{1,100}$/, PLATFORM, 20],
  [/^\/lol\/league\/v4\/entries\/by-puuid\/[\w-]{1,100}$/, PLATFORM, 900],
];
/** Riot allows 100 in two minutes for each server. Counting leaves room for people who click. */
const SPAN = 121_000, COUNTING = 75, ASKED = 95;
/** Cloudflare's free plan likes short turns, and limits what is written in a day: this makes about 25,000 matches. */
const TURN = 3, PAUSE = 10_000, KEEP_EVERY = 60;
const ROLES = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];
const SHARDS = 16;
/** Until a new patch has this many matches, the list of the last one is shown. */
const ENOUGH = 300;
const COPY = 6 * 3_600_000;

const say = (status, body = {}) => new Response(typeof body === "string" ? body : JSON.stringify(body), { status, headers: { "content-type": "application/json", "cache-control": "no-store" } });

async function same(a, b) {
  if (!a || !b?.trim()) return false;
  const h = async (s) => new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(s.trim())));
  const [x, y] = [await h(a), await h(b)];
  return x.reduce((d, v, i) => d | (v ^ y[i]), 0) === 0;
}
// One place for everybody, so that the requests are counted together.
const gate = (env) => env.GATE.get(env.GATE.idFromName("gate"));

// ---------- the group's memory, in Supabase ----------

/** Null without a database; everything else works without one. */
async function database(env, path, body, more = {}) {
  const base = env.SUPABASE_URL?.trim().replace(/\/+$/, ""), key = env.SUPABASE_KEY?.trim();
  if (!base || !key) return null;
  return fetch(base + "/rest/v1/" + path, { method: "POST", headers: { apikey: key, "content-type": "application/json", ...more }, body: JSON.stringify(body), signal: AbortSignal.timeout(8000) });
}
const words = (s, most) => typeof s === "string" && s.trim().length > 0 && s.length <= most;
/** Takes the matches one app has seen of a player, and answers with those that anybody has seen. */
async function history(request, env, who) {
  if (Number(request.headers.get("content-length")) > 300_000) return say(413);
  let b;
  try {
    b = JSON.parse(await request.text());
  } catch {
    return say(400);
  }
  const game = (g) => Array.isArray(g) && g.length === 10 && g.every((n) => Number.isSafeInteger(n) && n >= 0) && g[0] > 0 && g[1] < 4e12 && g.slice(5, 9).every((n) => n < 32_000) && [2, 3, 9].every((i) => g[i] < 2e9);
  if (!words(b?.name, 40) || !words(b.tag, 10) || !/^[A-Z0-9]{2,5}$/.test(b.region) || !Array.isArray(b.games) || b.games.length > 1000 || !b.games.every(game)) return say(400);
  try {
    const r = await database(env, "rpc/share_matches", { who, player_name: b.name, player_tag: b.tag, player_region: b.region, games: b.games });
    if (!r) return say(404);
    if (r.ok) return say(200, await r.text());
    console.log("the database answered", r.status);
  } catch (e) {
    console.log("no database:", e?.message);
  }
  return say(503);
}

export default {
  async fetch(request, env) {
    if (!(await same(request.headers.get("x-am-bush"), env.INVITE))) return say(401);
    const who = new URL(request.url).pathname.match(/^\/history\/([0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12})$/)?.[1];
    if (who) return request.method === "POST" ? history(request, env, who) : say(405);
    if (request.method !== "GET") return say(405);
    return gate(env).fetch(request);
  },
  // Only makes sure that the counting has not stopped; it winds itself up after that.
  async scheduled(_, env) {
    await gate(env).fetch(new Request("https://gate/wake"));
  },
};

const patchOf = (v) => String(v).split(".").slice(0, 2).join(".");
const note = (map, key, win) => {
  const c = (map[key] ??= [0, 0]);
  c[0]++;
  c[1] += win ? 1 : 0;
};
const top = (map, n) => Object.fromEntries(Object.entries(map).sort((a, b) => b[1][0] - a[1][0]).slice(0, n));

/** Add one match to the counts. The app does exactly the same in src/tiers.rs. */
export function add(counts, bans, info) {
  if (info.gameDuration < 300) return false;
  const seats = info.participants.filter((p) => ROLES.includes(p.teamPosition));
  for (const p of seats) {
    const role = ROLES.indexOf(p.teamPosition);
    const c = (counts[`${p.championId}-${role}`] ??= { champ: p.championId, role, games: 0, wins: 0, items: {}, runes: {}, shards: {}, spells: {}, foes: {} });
    c.games++;
    c.wins += p.win ? 1 : 0;
    for (const i of new Set([p.item0, p.item1, p.item2, p.item3, p.item4, p.item5])) if (i > 0) note(c.items, i, p.win);
    const [a, b] = p.perks?.styles ?? [];
    if (a?.selections?.length === 4 && b?.selections?.length === 2) {
      note(c.runes, [a.style, b.style, ...a.selections.map((s) => s.perk), ...b.selections.map((s) => s.perk)].join(","), p.win);
      const s = p.perks.statPerks;
      if (s) note(c.shards, [s.offense, s.flex, s.defense].join(","), p.win);
    }
    if (p.summoner1Id > 0 && p.summoner2Id > 0) note(c.spells, [p.summoner1Id, p.summoner2Id].sort((x, y) => x - y).join(","), p.win);
    const foe = seats.find((o) => o.teamPosition === p.teamPosition && o.win !== p.win);
    if (foe) note(c.foes, foe.championId, p.win);
    // What nobody else did is thrown away before it piles up.
    for (const m of [c.items, c.runes]) if (Object.keys(m).length > 80) for (const k of Object.keys(m)) if (m[k][0] < 2) delete m[k];
  }
  // Both teams may ban the same champion; that is one game without it.
  for (const b of new Set(info.teams.flatMap((t) => t.bans ?? []).map((b) => b.championId))) if (b > 0) bans[b] = (bans[b] ?? 0) + 1;
  return true;
}

/** Only what add() looks at, to be kept until the next time everything is written down. */
const slim = ({ gameDuration, participants, teams }) => ({
  gameDuration,
  participants: participants.filter((p) => ROLES.includes(p.teamPosition)).map(({ championId, teamPosition, win, item0, item1, item2, item3, item4, item5, summoner1Id, summoner2Id, perks }) => ({ championId, teamPosition, win, item0, item1, item2, item3, item4, item5, summoner1Id, summoner2Id, perks })),
  teams: teams.map((t) => ({ bans: t.bans })),
});

/** Cloudflare puts this to sleep after ten quiet seconds, so between two turns nothing may live in memory alone. */
export class Gate {
  constructor(state, env) {
    this.env = env;
    this.storage = state.storage;
    this.sql = state.storage.sql;
    this.kept = new Map();
    this.asked = new Map();
    this.sql.exec("CREATE TABLE IF NOT EXISTS docs (name TEXT PRIMARY KEY, body TEXT) WITHOUT ROWID");
    this.sql.exec("CREATE TABLE IF NOT EXISTS seen (id TEXT PRIMARY KEY) WITHOUT ROWID");
    this.spent = this.load("spent") ?? {};
    this.meta = this.load("meta") ?? { patch: "", matches: 0, next: 0, pending: [], resume: 0, checked: 0, bans: {}, riot: 0 };
    this.players = this.load("players") ?? [];
    this.counts = {};
    for (let i = 0; i < SHARDS; i++) Object.assign(this.counts, this.load("counts" + i));
    // The matches since everything was last written down. `meta` knows about them already, the counts do not.
    const turn = this.load("turn");
    if (turn) this.meta = turn.meta;
    this.fresh = turn?.fresh ?? [];
    for (const { info } of this.fresh) add(this.counts, {}, info);
  }
  load(name) {
    const [row] = this.sql.exec("SELECT body FROM docs WHERE name = ?", name).toArray();
    return row && JSON.parse(row.body);
  }
  save(name, body) {
    this.sql.exec("INSERT OR REPLACE INTO docs VALUES (?, ?)", name, typeof body === "string" ? body : JSON.stringify(body));
  }

  async fetch(request) {
    if ((await this.storage.getAlarm()) === null) await this.storage.setAlarm(Date.now() + 1000);
    const path = new URL(request.url).pathname;
    if (path === "/wake") return say(200);
    if (path === "/hello") {
      // Does Riot accept the key?
      const r = await this.riot("na1", "/lol/status/v4/platform-data", 60);
      return say(200, { riot: r.status, patch: this.meta.patch, matches: this.meta.matches });
    }
    if (path === "/tiers") {
      const [row] = this.sql.exec("SELECT body FROM docs WHERE name = ?", this.meta.matches >= ENOUGH ? "tiers" : "last").toArray();
      const [now] = row ? [row] : this.sql.exec("SELECT body FROM docs WHERE name = 'tiers'").toArray();
      return now ? say(200, now.body) : say(404);
    }
    const m = path.match(/^\/riot\/([a-z0-9]+)(\/.*)$/);
    const route = m && ROUTES.find(([p, servers]) => p.test(m[2]) && servers.test(m[1]));
    if (!route) return say(404);
    const { status, body } = await this.riot(m[1], m[2], route[2]);
    // Trouble with the key is ours, not that of whoever asks.
    return say(status === 401 || status === 403 ? 503 : status, body);
  }

  // ---------- asking Riot ----------

  /** The same question asked twice at once goes out once. */
  riot(server, path, secs) {
    const what = server + path, now = Date.now();
    for (const [k, v] of this.kept) if (v.until <= now) this.kept.delete(k);
    const have = this.kept.get(what);
    if (have) return Promise.resolve(have);
    let ask = this.asked.get(what);
    if (!ask) {
      ask = this.ask(server, path, ASKED).then((got) => {
        if (got.status === 200) this.kept.set(what, { ...got, until: now + secs * 1000 });
        return got;
      }).finally(() => this.asked.delete(what));
      this.asked.set(what, ask);
    }
    return ask;
  }
  async ask(server, path, most) {
    const now = Date.now();
    const times = (this.spent[server] = (this.spent[server] ?? []).filter((t) => t > now - SPAN));
    if (times.length >= most) return { status: 429, body: "{}", ours: true };
    times.push(now);
    if (most === ASKED) this.remember();
    try {
      const r = await fetch(`https://${server}.api.riotgames.com${path}`, { headers: { "X-Riot-Token": this.env.RIOT_KEY?.trim() ?? "" } });
      return { status: r.status, body: await r.text() };
    } catch {
      return { status: 502, body: "{}" };
    }
  }

  /** How often Riot was asked. The free plan has a daily limit for writing; reaching it must not stop anybody. */
  remember() {
    try {
      this.save("spent", this.spent);
    } catch (e) {
      console.log("not written down:", e?.message);
    }
  }

  // ---------- counting ----------

  async alarm() {
    let wait = 60_000;
    try {
      wait = await this.step();
    } catch (e) {
      console.log("counting stumbled:", e?.message);
    }
    await this.copy();
    // One row a turn: the free plan allows 100,000 a day, and this comes to about 76,000.
    this.save("turn", { meta: this.meta, fresh: this.fresh });
    this.remember();
    await this.storage.setAlarm(Date.now() + wait);
  }
  /** A little of the work. Returns how long to rest. */
  async step() {
    const [near, far] = SERVERS[this.env.REGION ?? "NA"] ?? SERVERS.NA, now = Date.now(), m = this.meta;
    if (!this.env.RIOT_KEY?.trim()) return 60_000;
    if (now - m.checked > 3_600_000) {
      const r = await fetch("https://ddragon.leagueoflegends.com/api/versions.json");
      if (!r.ok) return 60_000;
      const patch = patchOf((await r.json())[0]);
      m.checked = now;
      if (patch !== m.patch) this.turnPage(patch);
    }
    if (m.next >= this.players.length && !m.pending.length) {
      if (now < m.resume) return Math.min(m.resume - now, 300_000);
      const all = [];
      for (const l of ["challenger", "grandmaster"]) {
        const r = await this.ask(near, `/lol/league/v4/${l}leagues/by-queue/RANKED_SOLO_5x5`, ASKED);
        m.riot = r.status;
        if (r.status !== 200) return this.trouble(r);
        for (const e of JSON.parse(r.body).entries ?? []) if (e.puuid) all.push(e.puuid);
      }
      this.players = all;
      [m.next, m.resume] = [0, now + 900_000];
      this.save("players", all);
      this.keep();
      return PAUSE;
    }
    for (let i = 0; i < TURN; i++) {
      if (!m.pending.length) {
        if (m.next >= this.players.length) break;
        const r = await this.ask(far, `/lol/match/v5/matches/by-puuid/${encodeURIComponent(this.players[m.next])}/ids?queue=420&start=0&count=20`, COUNTING);
        if (r.status !== 200 && r.status !== 404) return this.trouble(r);
        m.next++;
        m.pending = r.status === 200 ? JSON.parse(r.body).filter((id) => /^\w{3,24}$/.test(id) && !this.knows(id)) : [];
        continue;
      }
      const id = m.pending[0];
      const r = await this.ask(far, `/lol/match/v5/matches/${id}`, COUNTING);
      if (r.status !== 200 && r.status !== 404) return this.trouble(r);
      m.pending.shift();
      if (r.status === 404 || this.knows(id)) continue;
      const { info } = JSON.parse(r.body), kept = slim(info);
      // Newest first, so everything after an old one is older still.
      if (patchOf(info.gameVersion) !== m.patch) {
        m.pending = [];
        continue;
      }
      if (add(this.counts, m.bans, kept)) m.matches++;
      this.fresh.push({ id, info: kept });
    }
    if (this.fresh.length >= KEEP_EVERY || m.next >= this.players.length) this.keep();
    return PAUSE;
  }
  /** Keep a copy of the list in the database, four times a day. */
  async copy() {
    const m = this.meta, now = Date.now();
    if (!m.matches || now - (m.copied ?? 0) < COPY) return;
    try {
      const { patch, region, matches, ...data } = this.list();
      const r = await database(this.env, "tier_lists?on_conflict=patch,region", { patch, region, matches, data, updated_at: new Date(now).toISOString() }, { prefer: "resolution=merge-duplicates,return=minimal" });
      if (r && !r.ok) console.log("no copy of the list:", r.status);
      m.copied = !r || r.ok ? now : now - COPY + 3_600_000;
    } catch (e) {
      console.log("no copy of the list:", e?.message);
      m.copied = now - COPY + 3_600_000;
    }
  }
  trouble(r) {
    if (r.ours) return PAUSE;
    this.meta.riot = r.status;
    console.log("Riot answered", r.status);
    return r.status === 401 || r.status === 403 ? 600_000 : 120_000;
  }
  knows(id) {
    return this.fresh.some((f) => f.id === id) || this.sql.exec("SELECT id FROM seen WHERE id = ?", id).toArray().length > 0;
  }
  /** Write everything down together, so that a match is never counted twice or lost. */
  keep() {
    for (const { id } of this.fresh) this.sql.exec("INSERT OR IGNORE INTO seen VALUES (?)", id);
    this.fresh = [];
    const parts = Array.from({ length: SHARDS }, () => ({}));
    for (const [k, c] of Object.entries(this.counts)) parts[c.champ % SHARDS][k] = c;
    parts.forEach((p, i) => this.save("counts" + i, p));
    this.save("meta", this.meta);
    this.save("turn", { meta: this.meta, fresh: [] });
    if (this.meta.matches) this.save("tiers", this.list());
  }
  /** What the app gets: everything that is common enough to mean something. */
  list() {
    const counts = Object.values(this.counts).filter((c) => c.games >= 5).map((c) => ({ ...c, items: top(c.items, 24), runes: top(c.runes, 4), shards: top(c.shards, 1), spells: top(c.spells, 3), foes: top(c.foes, 30) }));
    return { patch: this.meta.patch, region: this.env.REGION ?? "NA", matches: this.meta.matches, counts, bans: this.meta.bans, seen: [] };
  }
  turnPage(patch) {
    if (this.meta.matches >= ENOUGH) this.save("last", this.list());
    // Not DELETE: that costs a written row for every match of the old patch.
    this.sql.exec("DROP TABLE seen");
    this.sql.exec("CREATE TABLE seen (id TEXT PRIMARY KEY) WITHOUT ROWID");
    this.counts = {};
    this.fresh = [];
    Object.assign(this.meta, { patch, matches: 0, bans: {}, pending: [], next: this.players.length, resume: 0 });
    this.keep();
  }
}
