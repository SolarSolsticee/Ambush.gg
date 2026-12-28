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
  globalThis.fetch = (url, o) => url.includes("versions.json") ? Promise.resolve(new Response('["16.24.1"]')) : new Promise((ok, no) => https.get({ host: "127.0.0.1", port: 29990, path: new URL(url).pathname, headers: o.headers, rejectUnauthorized: false }, (r) => {
    let b = ""; r.on("data", (d) => (b += d)).on("end", () => ok(new Response(b, { status: r.statusCode })));
  }).on("error", no));
  https.createServer(tls, async (q, r) => {
    const a = await call(q.url, q.headers["x-am-bush"], { method: q.method });
    console.log(q.method, q.url.split("/").slice(0, 7).join("/"), a.status);
    r.writeHead(a.status).end(await a.text());
  }).listen(29991, "127.0.0.1");
  // Counts without waiting for the clock.
  for (;;) { gate.spent = {}; if ((await gate.step().catch(() => 9e4)) > 10000) await new Promise((r) => setTimeout(r, 500)); }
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

// Counting: 4 players with the same 40 matches and then an old one, on a clock of our own.
let now = Date.now(), version = "16.24.1", listed = 0;
Date.now = () => now;
const seat = (championId, teamPosition, win) => ({ championId, teamPosition, win, item0: 3031, item1: 3006, item2: 0, summoner1Id: 14, summoner2Id: 4, perks: { statPerks: { offense: 5008, flex: 5008, defense: 5001 }, styles: [{ style: 8000, selections: [1, 2, 3, 4].map((perk) => ({ perk })) }, { style: 8100, selections: [5, 6].map((perk) => ({ perk })) }] } });
reply = (url) => {
  if (url.includes("versions.json")) return JSON.stringify([version]);
  if (url.includes("challenger")) return JSON.stringify({ entries: [1, 2].map((i) => ({ puuid: "c" + i })) });
  if (url.includes("grandmaster")) return JSON.stringify({ entries: [3, 4].map((i) => ({ puuid: "g" + i })) });
  if (url.includes("/ids")) { listed++; return JSON.stringify([...Array.from({ length: 20 }, (_, i) => `NA1_${i + (listed % 2) * 20}`), "NA1_OLD", "NA1_OLDER"]); }
  assert.ok(!url.includes("OLDER"), "nothing after an old match is asked for");
  const old = url.includes("OLD"), n = Number(url.match(/NA1_(\d+)/)?.[1] ?? 0);
  return JSON.stringify({ info: { gameVersion: old ? "16.23.9.9" : "16.24.735.1", gameDuration: n === 7 ? 200 : 1800, participants: [seat(103, "MIDDLE", n % 4 > 0), seat(238, "MIDDLE", n % 4 === 0), seat(1, "", true)], teams: [{ bans: [{ championId: 157 }] }, { bans: [{ championId: 157 }, { championId: -1 }] }] } });
};
// Cloudflare forgets everything in memory between two turns, so this does too.
const run = async (turns) => { for (let i = 0; i < turns; i++) { gate = boot(); await gate.alarm(); assert.ok(alarm > now); now = alarm; } };
asked = [];
// The first few are safe long before everything is written down together.
await run(22);
gate = boot();
const early = (await (await call("/hello", FRIEND)).json()).matches;
assert.ok(early > 5 && early < 39, `${early} after a few turns`);
assert.equal(gate.counts["103-2"].games, early, "the counts know every match");
assert.ok(wrote < 4000);
await run(90);
const list = async () => (await call("/tiers", FRIEND)).json();
let t = await list();
assert.deepEqual([t.patch, t.region, t.matches], ["16.24", "NA", 39], "each match once, and not the one that ended early");
const ahri = t.counts.find((c) => c.champ === 103);
assert.deepEqual([ahri.role, ahri.games, ahri.wins, ahri.items[3031], ahri.foes[238], ahri.spells["4,14"][0]], [2, 39, 29, [39, 29], [39, 29], 39]);
assert.deepEqual([Object.keys(ahri.runes), Object.keys(ahri.shards)], [["8000,8100,1,2,3,4,5,6"], ["5008,5008,5001"]]);
assert.equal(t.bans[157], 39);

// It is thrown out of memory at times, and must neither forget nor count twice.
gate = boot();
await run(20);
assert.equal((await list()).matches, 39);
// Never too fast for Riot, with room left for people.
const big = Array.from({ length: 400 }, (_, i) => "p" + i);
[gate.players, gate.meta.next, gate.meta.pending] = [big, 0, []];
gate.save("players", big); gate.keep();
asked = [];
const from = now;
await run(60);
assert.ok(asked.length / ((now - from) / 121_000) <= 76, `${asked.length} in ${(now - from) / 1000}s`);
// A new patch starts over, but the old list stays until there is enough of the new one.
gate.meta.matches = 5000; gate.keep();
version = "17.1.1"; now += 4_000_000;
await run(3);
t = await list();
assert.deepEqual([t.patch, t.matches, gate.meta.patch, gate.meta.matches], ["16.24", 5000, "17.1", 0]);
// A key that ended: ask rarely, and go on when it is replaced.
answer = 403; gate.meta.resume = 0; [gate.players, gate.meta.next] = [[], 0];
await gate.alarm();
assert.equal(alarm - now, 600_000);
const counts = {}, bans = {};
for (let i = 0; i < 3; i++) add(counts, bans, { gameDuration: 1000, teams: [], participants: [seat(5, "TOP", true)] });
assert.deepEqual(counts["5-0"].foes, {});
console.log("relay: all good;", wrote, "rows written in the test");
