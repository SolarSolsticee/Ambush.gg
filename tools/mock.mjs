// A pretend League client and a pretend running game, for trying Ambush.GG without League.
//   node tools/mock.mjs <folder with key.pem and cert.pem> [seconds into the game]
// Writes a lockfile into that folder. Then start Ambush.GG with AMBUSH_LOCKFILE=<folder>\lockfile and AMBUSH_TEST=1.
import https from "node:https";
import fs from "node:fs";
import path from "node:path";

const dir = process.argv[2];
const start = Date.now() - 1000 * Number(process.argv[3] ?? 1075);
const tls = { key: fs.readFileSync(path.join(dir, "key.pem")), cert: fs.readFileSync(path.join(dir, "cert.pem")) };
const PASS = "secret";
const AUTH = "Basic " + Buffer.from("riot:" + PASS).toString("base64");

const people = { "Demo Player#NA1": "0a1b2c3d-1111-2222-3333-444455556666", "Níght Öwl#777": "p-2", "Zed Main#102": "p-3", "Jinx Main#103": "p-4", "Garen Main#100": "p-5", "Caitlyn Main#103": "p-6", "Lulu Main#104": "p-7", "Riverwalker#NA1": "p-8", "Warded#NA1": "p-9" };
// Whose matches somebody shares, and how many of them. All others have matches of their own.
const shared = { "p-4": ["me", 11], "p-7": ["p-6", 2], "p-9": ["p-8", 5] };
const own = (puuid, n) => { const at = ["", "", "p-2", "p-3", "p-4", "p-5", "p-6", "p-7", "p-8", "p-9"].indexOf(puuid); const s = shared[puuid]; return at < 0 || s?.[0] === "me" && n < s[1] ? 9000 + n : s && n < s[1] ? own(s[0], n) : 9000 + at * 1000 + n; };
const champs = [103, 64, 222, 412, 86, 157, 238];
// Seat (1 top … 5 support) and champion somebody nearly always plays: at home, off their one-trick, off-role.
const habits = { "p-5": [1, 86], "p-3": [3, 157], "p-4": [5, 412] };
const history = (puuid) => habits[puuid] ? habitual(puuid) : usual(puuid);
const habitual = (puuid) => {
  const h = usual(puuid), [seat, champ] = habits[puuid];
  h.games.games.forEach((g, i) => { g.participants[0].participantId = g.participantIdentities[0].participantId = seat; if (i % 7) g.participants[0].championId = champ; });
  return h;
};
const usual = (puuid) => ({
  games: {
    games: (over && Date.now() - over > 5000 ? [-1] : []).concat(Array.from({ length: 20 }, (_, i) => i)).map((n) => [n, Math.max(n, 0)]).map(([n, i]) => ({
      gameId: own(puuid, n), gameCreation: Date.now() - (i * 5 + 1) * 3600e3, gameDuration: i === 4 ? 180 : 1500 + ((i * 137) % 900),
      queueId: [420, 420, 440, 450, 400][i % 5], gameMode: "CLASSIC",
      participants: [{ participantId: 3, championId: champs[i % champs.length], stats: {
        win: i % 5 !== 1 && i % 7 !== 3, kills: (i * 3) % 13, deaths: 1 + ((i * 5) % 8), assists: (i * 7) % 16, champLevel: 16,
        totalMinionsKilled: 120 + ((i * 31) % 110), neutralMinionsKilled: 8, gameEndedInEarlySurrender: i === 4, goldEarned: 9000 + ((i * 1300) % 6000), totalDamageDealtToChampions: 14000 + ((i * 3100) % 20000), visionScore: 14 + (i * 7) % 22,
        item0: 3157, item1: 3020, item2: 3089, item3: 3135, item4: 1058, item5: 0, item6: 3340 } }],
      participantIdentities: [{ participantId: 3, player: { puuid } }],
    })),
  },
});

const more = (i) => ({ totalDamageTaken: 14000 + ((i * 6100) % 21000), damageDealtToObjectives: (i * 5300) % 18000, timeCCingOthers: (i * 13) % 40, wardsPlaced: 6 + (i * 5) % 20, wardsKilled: (i * 3) % 9, visionWardsBoughtInGame: i % 5, largestMultiKill: 1 + (i % 3), firstBloodKill: i === 2, perk0: [8005, 8010, 8112, 8008, 8439][i % 5], perkSubStyle: [8200, 8300, 8300, 8100, 8300][i % 5] });
const spells = (i) => ({ spell1Id: [14, 11, 14, 21, 3][i % 5], spell2Id: 4 });
// The rest of a match from the history: nine others around the player.
function match(id) {
  const mine = history("0a1b2c3d-1111-2222-3333-444455556666").games.games.find((g) => g.gameId === id);
  if (!mine || id === 9003) return undefined;
  const me = mine.participants[0], cs = [1, 2, 0, 22, 25, 122, 254, 238, 51, 117];
  return { ...mine, participants: cs.map((c, i) => (i === 2 ? { ...me, ...spells(2), teamId: 100, stats: { ...me.stats, ...more(2) } } : {
      participantId: i + 1, teamId: i < 5 ? 100 : 200, championId: c, ...spells(i), stats: { ...more(i), win: i < 5 === me.stats.win, kills: (i * 5) % 11, deaths: 2 + (i % 6), assists: (i * 3) % 14, champLevel: 12 + (i % 6), goldEarned: 8000 + ((i * 1700) % 7000), totalDamageDealtToChampions: 6000 + ((i * 7919) % 24000), visionScore: 12 + i * 4, totalMinionsKilled: 30 + ((i * 47) % 200), item0: 3071, item1: 3047, item2: 3065, item6: 3340 } })),
    participantIdentities: cs.map((_, i) => ({ participantId: i + 1, player: i === 2 ? { puuid: "0a1b2c3d-1111-2222-3333-444455556666", gameName: "Demo Player", tagLine: "NA1" } : i === 8 ? {} : { puuid: "x" + i, gameName: ["Night Owl", "Tall Order", "", "Small Wave", "Warded", "Long Lane", "Pathing", "Midnight", "", "Peel"][i], tagLine: "NA" + i + (i === 0 && id % 2 || i === 4 && id < 9002 ? "" : "x" + id) } })),
    teams: [100, 200].map((teamId, t) => ({ teamId, win: "Win", towerKills: 9 - t * 6, dragonKills: 3 - t * 2, baronKills: 1 - t, bans: [84, 157, 11, 555, 53].map((c, i) => ({ championId: c + t * 0, pickTurn: i })) })) };
}
const events = (m) => [
  ...(m % 2 ? [{ type: "CHAMPION_KILL", timestamp: m * 60e3 + 9000, killerId: (m % 10) + 1, victimId: ((m % 10) + 5) % 10 + 1, assistingParticipantIds: m % 3 ? [((m + 1) % 5) + (m % 10 < 5 ? 1 : 6)] : [] }] : []),
  ...(m % 6 === 5 ? [{ type: "ELITE_MONSTER_KILL", timestamp: m * 60e3 + 20000, killerId: m % 12 === 5 ? 2 : 7, monsterType: "DRAGON", monsterSubType: ["FIRE_DRAGON", "WATER_DRAGON", "AIR_DRAGON"][m % 3] }] : []),
  ...(m === 14 ? [{ type: "BUILDING_KILL", timestamp: m * 60e3, killerId: 3, teamId: 200, buildingType: "TOWER_BUILDING", towerType: "OUTER_TURRET", laneType: "MID_LANE" }] : []),
  ...(m === 25 ? [{ type: "ELITE_MONSTER_KILL", timestamp: m * 60e3, killerId: 2, monsterType: "BARON_NASHOR" }] : []),
];
const pal = (gameName, availability, lol, icon = 588) => ({ gameName, gameTag: "NA1", availability, icon, lol });
const ago = (m) => String(Date.now() - m * 60e3);
const friends = [
  pal("Early Bird", "chat", { gameStatus: "outOfGame", rankedLeagueTier: "SILVER", rankedLeagueDivision: "I" }),
  pal("Riverwalker", "dnd", { gameStatus: "inGame", championId: "103", queueId: "420", gameMode: "CLASSIC", timeStamp: ago(17), rankedLeagueTier: "EMERALD", rankedLeagueDivision: "II" }),
  pal("A Very Long Player Name", "dnd", { gameStatus: "inGame", championId: "222", queueId: "2400", gameMode: "KIWI", timeStamp: ago(4), rankedLeagueTier: "GRANDMASTER", rankedLeagueDivision: "I" }),
  pal("Brushcamper", "dnd", { gameStatus: "inGame", championId: "86", queueId: "400", gameMode: "CLASSIC", timeStamp: ago(31) }),
  pal("Queue Dodger", "dnd", { gameStatus: "championSelect" }), pal("Patient One", "chat", { gameStatus: "hosting_RANKED_SOLO_5x5", rankedLeagueTier: "GOLD", rankedLeagueDivision: "IV" }),
  pal("Kettle On", "away", { gameStatus: "outOfGame" }), pal("Gone", "offline", {}), pal("On The Bus", "mobile", {}), pal("Elsewhere", "chat", {}),
];

const pages = [{ id: 1, name: "My own page", isDeletable: true }];
function client(url, q, body) {
  if (q.method === "DELETE") { const i = pages.findIndex((x) => x.id === Number(url.pathname.split("/").pop())); if (pages[i].name === "My own page") console.log("WRONG PAGE DELETED"); pages.splice(i, 1); return null; }
  if (q.method === "POST") { pages.push({ id: 7 + pages.length, isDeletable: true, ...JSON.parse(body) }); console.log("pages", JSON.stringify(pages)); return {}; }
  const p = url.pathname;
  const person = (puuid) => {
    const n = Object.keys(people).find((k) => people[k] === puuid);
    const [gameName, tagLine] = n.split("#");
    return { puuid, gameName, tagLine, summonerLevel: 412, profileIconId: 588 };
  };
  if (p === "/lol-gameflow/v1/gameflow-phase") return "None";
  if (p === "/lol-gameflow/v1/session") return { gameData: { gameId: 8999 } };
  if (p === "/lol-summoner/v1/current-summoner") return person("0a1b2c3d-1111-2222-3333-444455556666");
  if (p === "/lol-summoner/v1/alias/lookup") {
    const want = `${url.searchParams.get("gameName")}#${url.searchParams.get("tagLine")}`.toLowerCase();
    const n = Object.keys(people).find((k) => k.toLowerCase() === want);
    return n && { alias: {}, puuid: people[n] };
  }
  if (p === "/riotclient/region-locale") return { region: "NA" };
  if (p === "/lol-champ-select/v1/session") return process.argv[3] === "select" ? { localPlayerCellId: 2, myTeam: [{ cellId: 2, championId: 103, assignedPosition: "middle" }] } : undefined;
  if (p === "/lol-perks/v1/pages") return pages;
  if (p === "/lol-perks/v1/inventory") return { canAddCustomPage: true };
  if (p === "/lol-chat/v1/friends") return friends;
  if (p.startsWith("/lol-match-history/v1/games/")) return match(Number(p.split("/").pop()));
  if (p.startsWith("/lol-match-history/v1/game-timelines/")) return { frames: Array.from({ length: 31 }, (_, m) => ({ participantFrames: Object.fromEntries(Array.from({ length: 10 }, (_, i) => [i + 1, { participantId: i + 1, totalGold: 500 + m * 380 + Math.round((i < 5 ? 1 : -1) * Math.sin(m / 5) * m * 12), xp: m * (440 + i * 9), minionsKilled: m * (5 + (i % 4)), jungleMinionsKilled: 0 }])), events: events(m) })) };
  if (p.endsWith("/champion-mastery")) return [103, 64, 222, 412, 86, 157, 238, 1, 22, 99].map((championId, i) => ({ championId, championLevel: 30 - i * 3, championPoints: 400000 >> i }));
  const id = p.split("/").find((s) => Object.values(people).includes(s));
  if (p.startsWith("/lol-summoner/v1/summoners-by-puuid-cached/")) return person(id);
  if (p.startsWith("/lol-ranked/v1/ranked-stats/"))
    return { queues: [{ queueType: "RANKED_SOLO_5x5", tier: "EMERALD", division: "II", leaguePoints: 64, wins: 87, losses: 74 }, { queueType: "RANKED_FLEX_SR", tier: "GOLD", division: "I", leaguePoints: 12, wins: 9, losses: 0 }] };
  if (p.startsWith("/lol-match-history/v1/products/lol/")) return history(id);
}

const LANES = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];
const sides = { ORDER: ["Garen", "LeeSin", "Ahri", "Jinx", "Thresh"], CHAOS: ["Darius", "FiddleSticks", "Zed", "Caitlyn", "Lulu"] };
const carry = [[3071, 3047], [3078], [3157, 3020, 3089], [3031, 3006], [3190]];
const now = () => (Date.now() - start) / 1000;
// Asking for /over ends the game; its match is in the history 5 seconds later.
let over = 0;
function game(url) {
  if (url.pathname === "/over") over = Date.now();
  if (over) return undefined;
  const players = Object.entries(sides).flatMap(([team, list]) => list.map((c, i) => ({
    championName: c, rawChampionName: `game_character_displayname_${c}`, level: 13 - i, position: LANES[i], team,
    riotId: team === (process.env.SIDE === "right" ? "CHAOS" : "ORDER") && i === 2 ? "Demo Player#NA1" : `${c} Main#${100 + i}`, riotIdGameName: "", summonerName: "",
    items: (team === "ORDER" ? carry[i] : carry[(i + 1) % 5].slice(0, 2)).map((itemID) => ({ itemID, count: 1, price: 1 })),
    scores: { kills: (i * 3) % 7, deaths: i, assists: 6 - i, creepScore: 180 - i * 25 } })));
  switch (url.pathname) {
    case "/liveclientdata/activeplayername": return "Demo Player#NA1";
    case "/liveclientdata/gamestats": return { gameMode: "CLASSIC", gameTime: now(), mapNumber: 11 };
    case "/liveclientdata/playerlist": return players;
    case "/liveclientdata/eventdata": return { Events: [
      { EventID: 0, EventName: "GameStart", EventTime: 0 },
      { EventID: 1, EventName: "DragonKill", EventTime: 800, DragonType: "Fire", KillerName: "LeeSin Main#101", Assisters: [] },
      { EventID: 2, EventName: "InhibKilled", EventTime: 1000, InhibKilled: "Barracks_T2_L1", KillerName: "x", Assisters: [] }] };
  }
}

const build = (r, x) => ({ ...Object.fromEntries([[3071, 3153, 3065], [3078, 3053, 3143], [3157, 3089, 3135], [3031, 3094, 3036], [3190, 3107, 3504]][r].concat([[3047, 3111], [3047, 3006], [3020, 3158], [3006, 3006], [3158, 3111]][r][x < 0.7 ? 0 : 1], x < 0.5 ? 3026 : 3102).map((id, i) => ["item" + i, id])), summoner1Id: [14, 11, 14, 21, 3][r], summoner2Id: x < 0.8 ? 4 : 6,
  perks: { statPerks: { offense: 5008, flex: 5008, defense: 5001 }, styles: x < 0.6 ? [{ style: 8100, selections: [8112, 8139, 8138, 8135].map((perk) => ({ perk })) }, { style: 8200, selections: [8226, 8210].map((perk) => ({ perk })) }] : [{ style: 8000, selections: [8010, 9111, 9104, 8299].map((perk) => ({ perk })) }, { style: 8400, selections: [8473, 8451].map((perk) => ({ perk })) }] } });
// Riot's API: 40 players, 800 matches, and champions that are not equally good.
const pool = { TOP: [122, 86, 24, 114, 266, 54, 516, 64], JUNGLE: [64, 254, 9, 141, 121, 60, 234, 11], MIDDLE: [103, 238, 157, 61, 112, 64, 1, 117], BOTTOM: [222, 51, 145, 81, 202, 498, 21, 67], UTILITY: [412, 117, 53, 111, 16, 43, 25, 89] };
let old = 0;
const tiers = ["DIAMOND", "MASTER", "EMERALD", "GRANDMASTER", "PLATINUM"];
function riot(url, q) {
  const p = url.pathname;
  if (!q.headers["x-riot-token"]?.startsWith("RGAPI-0000")) return 401;
  if (p.includes("/accounts/by-riot-id/Riverwalker/")) return { puuid: "live3" };
  if (p.includes("/accounts/by-riot-id/")) return { puuid: "idle" };
  if (p.endsWith("/by-summoner/live3")) return { gameQueueConfigId: 420, gameMode: "CLASSIC", gameStartTime: Date.now() - 17 * 60e3,
    participants: [1, 2, 22, 103, 25, 122, 254, 238, 51, 117].map((championId, i) => ({ championId, teamId: i < 5 ? 100 : 200, spell1Id: 4, spell2Id: [1, 6].includes(i) ? 11 : 14, puuid: i === 7 ? null : "live" + i, riotId: i === 7 ? null : ["Night Owl", "Tall Order", "Small Wave", "Riverwalker", "Warded", "Long Lane", "Pathing", "", "A Very Long Player Name", "Peel"][i] + "#NA1" })),
    bannedChampions: [84, 157, 11, 555, 53, 86, 24, -1, 266, 54].map((championId, i) => ({ championId, teamId: i < 5 ? 100 : 200 })) };
  if (p.includes("/entries/by-puuid/live4")) return [];
  if (p.includes("/entries/by-puuid/")) { const i = Number(p.slice(-1)); return [{ queueType: "RANKED_FLEX_SR", tier: "IRON", rank: "IV", wins: 1, losses: 1 }, { queueType: "RANKED_SOLO_5x5", tier: tiers[i % 5], rank: "III", leaguePoints: 11 * i, wins: 60 + i * 9, losses: 58 }]; }
  // Everybody in the lower ranks is on the first page of their division.
  const div = p.match(/\/entries\/RANKED_SOLO_5x5\/(EMERALD|DIAMOND)\/(I|II|III|IV)$/);
  if (div) { const at = 100 + ["EMERALD I", "EMERALD II", "EMERALD III", "EMERALD IV", "DIAMOND III", "DIAMOND IV", "DIAMOND I", "DIAMOND II"].indexOf(div[1] + " " + div[2]) * 20; return url.searchParams.get("page") === "1" ? Array.from({ length: 20 }, (_, i) => ({ puuid: "r" + (at + i) })) : []; }
  if (p.startsWith("/lol/league/v4/")) return { entries: p.includes("challenger") ? Array.from({ length: 40 }, (_, i) => ({ puuid: "r" + i })) : [] };
  let m = p.match(/by-puuid\/r(\d+)\/ids$/);
  if (m) return [...Array.from({ length: 20 }, (_, i) => `NA1_${m[1] * 20 + i}`), "NA1_OLD", "NA1_OLDER"];
  m = p.match(/matches\/NA1_(\w+)$/);
  if (!m) return undefined;
  if (m[1] === "OLDER") console.error("asked for a match after an old one", ++old);
  const n = m[1].startsWith("OLD") ? 0 : Number(m[1]), roll = (k) => { const x = Math.sin(n * 91.7 + k * 13.3) * 43758.5; return x - Math.floor(x); };
  const picks = Object.entries(pool).map(([role, l], r) => { const a = Math.floor(roll(r) * 8), b = (a + 1 + Math.floor(roll(r + 9) * 7)) % 8; return [role, l, a, b]; });
  const blue = roll(50) < 0.5 + picks.reduce((s, [, , a, b]) => s + (b - a) * 0.02, 0);
  return { info: { gameVersion: m[1].startsWith("OLD") ? "16.23.1.1" : "16.24.735.1", gameDuration: 1700, teams: [{ bans: [{ championId: 157 }, { championId: 84 }] }, { bans: [{ championId: roll(70) < 0.4 ? 238 : -1 }] }],
    participants: picks.flatMap(([teamPosition, l, a, b], r) => [{ championId: l[a], teamPosition, win: blue, ...build(r, roll(r + 20)) }, { championId: l[b], teamPosition, win: !blue, ...build(r, roll(r + 30)) }]) } };
}

const serve = (port, answer, auth) => https.createServer(tls, (q, r) => {
  if (auth && q.headers.authorization !== auth) return r.writeHead(403).end();
  let body = "";
  q.on("data", (d) => (body += d)).on("end", () => {
    const a = answer(new URL(q.url, "https://x"), q, body);
    r.writeHead(a === undefined ? 404 : a === 401 ? 401 : a === null ? 204 : 200, { "content-type": "application/json" }).end(a === null ? "" : JSON.stringify(a ?? {}));
  });
}).listen(port, "127.0.0.1");

const s = serve(0, client, AUTH);
s.on("listening", () => fs.writeFileSync(path.join(dir, "lockfile"), `LeagueClient:1:${s.address().port}:${PASS}:https`));
serve(29990, riot);
if (!["nogame", "select"].includes(process.argv[3])) serve(2999, game);
console.log("ready");
