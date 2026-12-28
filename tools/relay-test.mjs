// Runs the relay in Node, without Cloudflare: node tools/relay-test.mjs
// With a folder of key.pem/cert.pem it stays up on port 29991 instead, in front of the pretend Riot of mock.mjs.
import assert from "node:assert";
import fs from "node:fs";
import https from "node:https";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";
import worker, { Gate, add } from "../relay/worker.js";

const FRIEND = "f-friend000000";
const env = { RIOT_KEY: "RGAPI-0000-secret\r\n", INVITE: FRIEND + "\r\n", REGION: "NA" };
const db = new DatabaseSync(":memory:");
let alarm = null, wrote = 0;
const sql = { exec: (q, ...a) => { const s = db.prepare(q); if (/^SELECT/.test(q)) { const rows = s.all(...a); return { toArray: () => rows }; } wrote += Number(s.run(...a).changes); return { toArray: () => [] }; } };
const boot = () => new Gate({ storage: { sql, getAlarm: async () => alarm, setAlarm: async (t) => { alarm = t; } } }, env);
let gate = boot();
env.GATE = { idFromName: (n) => n, get: () => gate };
const call = (p, code, more = {}) => worker.fetch(new Request("https://relay" + p, { ...more, headers: code ? { "x-am-bush": code } : {} }), env);

if (process.argv[2]) {
  const dir = process.argv[2], tls = { key: fs.readFileSync(path.join(dir, "key.pem")), cert: fs.readFileSync(path.join(dir, "cert.pem")) };
  globalThis.fetch = (url, o) => url.includes("versions.json") ? Promise.resolve(new Response('["16.24.1"]')) : new Promise((ok, no) => https.get({ host: "127.0.0.1", port: 29990, path: new URL(url).pathname + new URL(url).search, headers: o.headers, rejectUnauthorized: false }, (r) => {
    let b = ""; r.on("data", (d) => (b += d)).on("end", () => ok(new Response(b, { status: r.statusCode })));
  }).on("error", no));
  https.createServer(tls, async (q, r) => {
    const a = await call(q.url, q.headers["x-am-bush"], { method: q.method });
    console.log(q.method, q.url.split("/").slice(0, 7).join("/"), a.status);
    r.writeHead(a.status).end(await a.text());
  }).listen(29991, "127.0.0.1");
  // Counts without waiting for the clock.
  for (;;) { gate.spent = {}; if ((await gate.step().catch((e) => (console.log(e), 9e4))) > 10000) await new Promise((r) => setTimeout(r, 500)); }
}

let asked = [], answer = 200, reply = () => '{"a":1}';
globalThis.fetch = async (url, o) => { asked.push([url, o?.headers["X-Riot-Token"]]); return new Response(reply(url), { status: answer }); };
const rank = (i) => "/riot/na1/lol/league/v4/entries/by-puuid/p" + i;
for (const c of [undefined, "", "wrong", FRIEND + "2"]) assert.equal((await call(rank(0), c)).status, 401);
assert.equal(asked.length, 0, "strangers cost nothing");

const r = await call(rank(0), FRIEND);
assert.deepEqual([r.status, await r.text()], [200, '{"a":1}']);
assert.deepEqual(asked, [["https://na1.api.riotgames.com/lol/league/v4/entries/by-puuid/p0", "RGAPI-0000-secret"]]);
await call(rank(0), FRIEND);
await Promise.all([call(rank(1), FRIEND), call(rank(1), FRIEND)]);
assert.equal(asked.length, 2, "asked twice, sent once");

// Nothing else gets through: other questions, other servers, other hosts, tricks with dots.
for (const p of ["/riot/na1/lol/match/v5/matches/NA1_1", "/riot/evil/lol/league/v4/entries/by-puuid/a", "/riot/americas/lol/league/v4/entries/by-puuid/a", "/riot/na1/lol/league/v4/entries/by-puuid/a/../../../x", "/riot/na1.evil.com/lol/league/v4/entries/by-puuid/a", "/", "/link.json"])
  assert.equal((await call(p, FRIEND)).status, 404, p);
assert.equal((await call("/tiers", FRIEND, { method: "PUT", body: "{}" })).status, 405);
assert.equal(asked.length, 2);
assert.equal((await call("/riot/americas/riot/account/v1/accounts/by-riot-id/A%20b%C3%A9/NA1", FRIEND)).status, 200);
assert.match(asked[2][0], /by-riot-id\/A%20b%C3%A9\/NA1$/);

// The key never comes back, and trouble with it is not blamed on the friend.
answer = 403;
assert.equal((await call(rank("bad"), FRIEND)).status, 503);
assert.equal((await (await call("/hello", FRIEND)).json()).riot, 403);
answer = 200;
let full = 0;
for (let i = 0; i < 110; i++) full += (await call(rank("x" + i), FRIEND)).status === 429;
assert.equal(asked.filter(([u]) => u.startsWith("https://na1.")).length, 95);
assert.ok(full > 0 && alarm !== null, "asking for anything also starts the counting");

// Counting, on a clock of our own. First what the relay before this one left behind: all of it Master and up.
let now = Date.now(), version = "16.24.1";
Date.now = () => now;
const seat = (championId, teamPosition, win) => ({ championId, teamPosition, win, item0: 3031, item1: 3006, item2: 0, summoner1Id: 14, summoner2Id: 4, perks: { statPerks: { offense: 5008, flex: 5008, defense: 5001 }, styles: [{ style: 8000, selections: [1, 2, 3, 4].map((perk) => ({ perk })) }, { style: 8100, selections: [5, 6].map((perk) => ({ perk })) }] } });
const match = (n, old) => ({ gameVersion: old ? "16.23.9.9" : version + "35.1", gameDuration: n % 10 === 7 ? 200 : 1800, participants: [seat(103, "MIDDLE", n % 4 > 0), seat(238, "MIDDLE", n % 4 === 0), seat(1, "", true)], teams: [{ bans: [{ championId: 157 }] }, { bans: [{ championId: 157 }, { championId: -1 }] }] });
{
  const was = {}, bans = {};
  for (let i = 0; i < 30; i++) add(was, bans, match(1));
  sql.exec("DELETE FROM docs");
  for (const [k, c] of Object.entries(was)) gate.save("counts" + (c.champ % 16), { [k]: c });
  gate.save("tiers", "{}");
  add({}, bans, match(1));
  gate.save("turn", { meta: { patch: "16.24", matches: 31, bans, pending: ["NA1_9"], next: 3 }, fresh: [{ id: "NA1_before", info: match(1) }] });

  gate = boot(); gate = boot();
  assert.deepEqual([gate.meta.totals[3].matches, gate.fresh.length, gate.load("counts7"), gate.load("tiers")], [31, 1, undefined, undefined]);
}
// Every group has players of its own, and the lower ones are asked for page by page.
let pages = [];
reply = (url) => {
  if (url.includes("versions.json")) return JSON.stringify([version]);
  const l = url.match(/v4\/(\w+)leagues/)?.[1];
  if (l) return JSON.stringify({ entries: [{ puuid: l }, { puuid: l + "2" }] });
  const e = url.match(/entries\/RANKED_SOLO_5x5\/(\w+)\/(\w+)\?page=(\d+)/);
  if (e) { pages.push(e.slice(1).join(" ")); return JSON.stringify(Number(e[3]) > 3 ? [] : Array.from({ length: 205 }, (_, i) => ({ puuid: `${e[1]}-${e[2]}-${e[3]}-${i}`, inactive: i % 2 === 0 }))); }
  const who = url.match(/by-puuid\/([\w-]+)\/ids/)?.[1];
  // Two people of the same page share their matches.
  if (who) { const n = Number(who.split("-")[3] ?? 0) >> 2, k = who.split("-").slice(0, 3).join("_"); return JSON.stringify([...Array.from({ length: 5 }, (_, i) => `${k}_${n * 10 + i + 5}`), "NA1_OLD", "NA1_OLDER"]); }
  assert.ok(!url.includes("OLDER"), "nothing after an old match is asked for");
  return JSON.stringify({ info: match(Number(url.match(/_(\d+)$/)?.[1] ?? 0), url.includes("OLD")) });
};
// Cloudflare forgets everything in memory between two turns, so this does too.
const run = async (turns, each = () => {}) => { for (let i = 0; i < turns; i++) { gate = boot(); await gate.alarm(); assert.ok(alarm > now); now = alarm; each(); } };
const hello = async () => (await call("/hello", FRIEND)).json();
const list = async (rank) => { gate = boot(); const r = await call("/tiers" + (rank ? "?rank=" + rank : ""), FRIEND); return r.status === 200 ? r.json() : r.status; };
asked = []; wrote = 0;
const start = now;
await run(12);
gate = boot();
const early = await hello();
assert.ok(early.matches > 40 && early.ranks[0] > 5, JSON.stringify(early));
assert.equal(await list("emerald"), 404, "nothing to show yet");
// Lists only change all at once, when everything is worked in.
const shown = new Set();
await run(400, () => { const s = boot().meta.shown; shown.add(s && `${s.slot}: ${s.totals.map((t) => t.matches)}`); });
assert.ok(shown.size >= 4);
const { totals } = boot().meta.shown, m = totals.map((t) => t.matches);
const share = totals.map((t) => t.matches / m.reduce((a, b) => a + b));
assert.ok(Math.abs(share[0] - 0.4) < 0.06 && Math.abs(share[1] - 0.2) < 0.06 && Math.abs(share[2] - 0.2) < 0.06, share.join());
let left = m.reduce((a, b) => a + b);
for (const [i, rank] of ["emerald", "diamond4", "diamond2", "master"].entries()) {
  const t = await list(rank), ahri = t.counts.find((c) => c.champ === 103);
  assert.deepEqual([t.patch, t.region, t.rank, t.matches, t.bans[157]], ["16.24", "NA", rank, left, left], "a group and all above it");
  assert.deepEqual([t.counts.length, ahri.role, ahri.games, ahri.items[3031][0], ahri.foes[238][0], ahri.spells["4,14"][0]], [2, 2, left, left, left, left], "each match counted once");
  assert.deepEqual([Object.keys(ahri.runes), Object.keys(ahri.shards)], [["8000,8100,1,2,3,4,5,6"], ["5008,5008,5001"]]);
  assert.equal(ahri.wins + t.counts.find((c) => c.champ === 238).wins, left);
  left -= m[i];
}
assert.deepEqual([(await list()).rank, await list("iron")], ["master", 404]);
// Division after division, then the next page of each; after the last page a rest, and from the start.
gate = boot(); gate.meta.queues[1] = { next: 0, page: 0, resume: 0 }; pages = [];
const save = gate.save; gate.save = () => {};
for (let i = 0; i < 7; i++) { gate.spent = {}; assert.equal(await gate.refill(1, "na1", now), undefined); assert.equal(gate.players[1].length, i < 6 ? 40 : 0); assert.equal(new Set(gate.players[1]).size, gate.players[1].length); }
gate.save = save;
assert.deepEqual(pages, ["DIAMOND III 1", "DIAMOND IV 1", "DIAMOND III 2", "DIAMOND IV 2", "DIAMOND III 3", "DIAMOND IV 3", "DIAMOND III 4"]);
assert.deepEqual(gate.meta.queues[1], { next: 0, page: 0, resume: now + 900_000 });
// Never too fast for Riot, with room left for people; and within what may be written in a day.
const far = asked.filter(([u]) => u.includes("americas")).length;
assert.ok(far / ((now - start) / 121_000) <= 76, `${far} in ${(now - start) / 1000}s`);
const daily = (wrote + 412) / ((now - start) / 86_400_000);
assert.ok(daily < 85_000, `${daily} rows a day`);
// A new patch starts over, but the old lists stay until there is enough of the new one.
const before = await list("emerald");
version = "17.1.1"; now += 4_000_000;
await run(3);
let t = await list("emerald");
assert.deepEqual([t.patch, t.matches, boot().meta.patch], ["16.24", before.matches, "17.1"]);
await run(60);
assert.equal(t.matches, (await list("emerald")).matches, "the old list is not written over");
await run(400);
t = await list("emerald");
assert.deepEqual([t.patch, t.counts.find((c) => c.champ === 103).games], ["17.1", t.matches]);
gate = boot();
// A key that ended: ask rarely, and go on when it is replaced.
answer = 403; gate.meta.pending = []; gate.players = gate.players.map(() => []); gate.meta.queues.forEach((q) => (q.resume = 0));
await gate.alarm();
assert.equal(alarm - now, 600_000);
const counts = {}, bans = {};
for (let i = 0; i < 3; i++) add(counts, bans, { gameDuration: 1000, teams: [], participants: [seat(5, "TOP", true)] });
assert.deepEqual(counts["5-0"].foes, {});
console.log(`relay: all good; about ${Math.round(daily)} rows written a day`);
