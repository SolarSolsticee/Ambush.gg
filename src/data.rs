//! Player lookup through the League client that is running on this computer, and names, prices
//! and pictures from Riot's Data Dragon. No API key and no server in between.
use crate::http::{encode, Fail, Host};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

// ---------- the client ----------

/// Where League is installed, as the Riot client wrote it down.
fn installs() -> Vec<PathBuf> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Installs {
        associated_client: HashMap<String, String>,
    }
    let base = std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".into());
    let known: Installs = std::fs::read(PathBuf::from(base).join("Riot Games\\RiotClientInstalls.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut v: Vec<PathBuf> = known.associated_client.into_keys().filter(|p| p.contains("League of Legends")).map(PathBuf::from).collect();
    v.push("C:\\Riot Games\\League of Legends".into());
    // The live game before the test realm.
    v.sort_by_key(|p| p.to_string_lossy().contains("PBE"));
    v
}

/// `name:pid:port:password:protocol`
fn parse_lock(s: &str) -> Option<(u16, String)> {
    let p: Vec<&str> = s.trim().split(':').collect();
    (p.len() == 5).then(|| Some((p[2].parse().ok()?, p[3].to_string())))?
}

pub fn client() -> Option<Host> {
    let files: Vec<PathBuf> = match std::env::var("AMBUSH_LOCKFILE") {
        Ok(f) => vec![f.into()],
        Err(_) => installs().into_iter().map(|p| p.join("lockfile")).collect(),
    };
    files.iter().find_map(|f| {
        let (port, pass) = parse_lock(&std::fs::read_to_string(f).ok()?)?;
        let h = Host::local(port, Some(&pass)).ok()?;
        // A crash leaves the file behind, so ask.
        h.get("/lol-gameflow/v1/gameflow-phase").ok().map(|_| h)
    })
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
struct Summoner {
    puuid: String,
    game_name: String,
    tag_line: String,
    summoner_level: u32,
    profile_icon_id: u32,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Alias {
    puuid: String,
}
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Queue {
    pub queue_type: String,
    pub tier: String,
    /// Riot's API calls it "rank".
    #[serde(alias = "rank")]
    pub division: String,
    pub league_points: i32,
    pub wins: u32,
    pub losses: u32,
    pub is_provisional: bool,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Ranked {
    queues: Vec<Queue>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct History {
    games: Page,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Page {
    games: Vec<RawGame>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct RawGame {
    game_id: i64,
    teams: Vec<RawTeam>,
    game_creation: i64,
    game_duration: u32,
    queue_id: u32,
    game_mode: String,
    participants: Vec<Part>,
    participant_identities: Vec<Ident>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Part {
    participant_id: u32,
    team_id: u32,
    champion_id: i32,
    #[serde(rename = "spell1Id")]
    spell1: u32,
    #[serde(rename = "spell2Id")]
    spell2: u32,
    stats: PartStats,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct PartStats {
    win: bool,
    kills: u32,
    deaths: u32,
    assists: u32,
    total_minions_killed: u32,
    neutral_minions_killed: u32,
    champ_level: u32,
    gold_earned: u32,
    total_damage_dealt_to_champions: u32,
    total_damage_taken: u32,
    damage_dealt_to_objectives: u32,
    #[serde(rename = "timeCCingOthers")]
    cc: u32,
    wards_placed: u32,
    wards_killed: u32,
    vision_wards_bought_in_game: u32,
    largest_multi_kill: u32,
    first_blood_kill: bool,
    perk0: u32,
    perk_sub_style: u32,
    vision_score: u32,
    game_ended_in_early_surrender: bool,
    item0: u32,
    item1: u32,
    item2: u32,
    item3: u32,
    item4: u32,
    item5: u32,
    item6: u32,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Ident {
    participant_id: u32,
    player: IdentPlayer,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct IdentPlayer {
    puuid: String,
    game_name: String,
    tag_line: String,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct RawTeam {
    team_id: u32,
    tower_kills: u32,
    dragon_kills: u32,
    baron_kills: u32,
    bans: Vec<RawBan>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct RawBan {
    champion_id: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Match {
    pub id: i64,
    pub queue_id: u32,
    pub champ: i32,
    /// Where they played, if the mode has roles.
    pub role: Option<u8>,
    pub win: bool,
    /// Ended before it counted.
    pub remake: bool,
    pub kda: (u32, u32, u32),
    pub cs: u32,
    pub level: u32,
    pub items: [u32; 7],
    pub queue: &'static str,
    pub seconds: u32,
    /// Milliseconds since 1970.
    pub started: i64,
    pub gold: u32,
    pub damage: u32,
    pub vision: u32,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub puuid: String,
    /// Every match Ambush.GG ever saw of them, newest first.
    pub seen: Vec<Seen>,
    /// Champion → mastery level and points
    pub mastery: HashMap<i32, (u32, u32)>,
    pub name: String,
    pub tag: String,
    pub level: u32,
    pub icon: u32,
    /// When this was read, in milliseconds since 1970.
    pub at: i64,
    pub solo: Option<Queue>,
    pub flex: Option<Queue>,
    /// `None` when the client could not say.
    pub matches: Option<Vec<Match>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LookupError {
    NoClient,
    NoTag,
    NotFound,
    Failed,
}

pub fn queue_name(id: u32, mode: &str) -> Option<&'static str> {
    Some(match id {
        420 => "Ranked Solo",
        440 => "Ranked Flex",
        400 => "Draft",
        430 => "Blind",
        480 => "Swiftplay",
        490 => "Quickplay",
        450 => "ARAM",
        2400 => "ARAM: Mayhem",
        700 => "Clash",
        720 => "ARAM Clash",
        900 | 1900 => "URF",
        1700 | 1710 => "Arena",
        0 => "Custom",
        _ => match mode {
            // Riot does not want histories of these shown.
            "BRAWL" | "RUBY" => return None,
            "CLASSIC" => "Summoner's Rift",
            "ARAM" => "ARAM",
            "CHERRY" => "Arena",
            "PRACTICETOOL" => "Practice",
            _ => "Special mode",
        },
    })
}

pub const SMITE: u32 = 11;
/// The modes in which everybody gets a role before the game.
pub fn has_roles(queue: u32) -> bool {
    matches!(queue, 400 | 420 | 440 | 480 | 490 | 700)
}
/// The seats of both teams go from top to support. What the client calls "lane" is often wrong.
fn role_of(queue: u32, seat: u32) -> Option<u8> {
    (has_roles(queue) && (1..=10).contains(&seat)).then(|| ((seat - 1) % 5) as u8)
}

fn tidy(h: History, puuid: &str) -> Vec<Match> {
    let mut v: Vec<Match> = h
        .games
        .games
        .into_iter()
        .filter_map(|g| {
            let id = g.participant_identities.iter().find(|i| i.player.puuid == puuid).map(|i| i.participant_id);
            let p = g.participants.iter().find(|p| Some(p.participant_id) == id).or(if g.participants.len() == 1 { g.participants.first() } else { None })?;
            let s = &p.stats;
            Some(Match {
                id: g.game_id,
                queue_id: g.queue_id,
                champ: p.champion_id,
                role: role_of(g.queue_id, p.participant_id),
                win: s.win,
                remake: s.game_ended_in_early_surrender || g.game_duration < 210,
                kda: (s.kills, s.deaths, s.assists),
                cs: s.total_minions_killed + s.neutral_minions_killed,
                level: s.champ_level,
                items: [s.item0, s.item1, s.item2, s.item3, s.item4, s.item5, s.item6],
                queue: queue_name(g.queue_id, &g.game_mode)?,
                seconds: g.game_duration,
                started: g.game_creation,
                gold: s.gold_earned,
                damage: s.total_damage_dealt_to_champions,
                vision: s.vision_score,
            })
        })
        .collect();
    v.sort_by_key(|m| -m.started);
    v
}

/// `query` is `Name#TAG`; empty for whoever is signed in.
pub fn lookup(query: &str) -> Result<Profile, LookupError> {
    ask(query, true)
}
/// Whoever is signed in: name and picture.
pub fn me() -> Option<(String, u32)> {
    let s: Summoner = client()?.json("/lol-summoner/v1/current-summoner").ok()?;
    (!s.game_name.is_empty()).then(|| (format!("{}#{}", s.game_name, s.tag_line), s.profile_icon_id))
}
/// The number the running game will have in the match history.
pub fn game_id() -> Option<i64> {
    #[derive(Deserialize, Default)]
    #[serde(default, rename_all = "camelCase")]
    struct Session {
        game_data: GameData,
    }
    #[derive(Deserialize, Default)]
    #[serde(default, rename_all = "camelCase")]
    struct GameData {
        game_id: i64,
    }
    let s: Session = client()?.json("/lol-gameflow/v1/session").ok()?;
    Some(s.game_data.game_id).filter(|i| *i > 0)
}
/// The match that was just played, as soon as the client has it. `since`: when the game was first seen running.
pub fn just_played(id: Option<i64>, since: i64) -> Option<Match> {
    let h = client()?;
    let me: Summoner = h.json("/lol-summoner/v1/current-summoner").ok()?;
    let all = tidy(h.json(&format!("/lol-match-history/v1/products/lol/{}/matches?begIndex=0&endIndex=19", encode(&me.puuid))).ok()?, &me.puuid);
    all.into_iter().find(|m| was_it(m, id, since))
}
fn was_it(m: &Match, id: Option<i64>, since: i64) -> bool {
    // Without a number, only a match that ended after the game was seen can be it.
    id.map_or(m.started + m.seconds as i64 * 1000 > since, |i| m.id == i)
}
/// The same for people who only happen to be in a game: nothing about them is written down.
pub fn scout(query: &str) -> Option<Profile> {
    ask(query, false).ok()
}
fn ask(query: &str, keep: bool) -> Result<Profile, LookupError> {
    let h = client().ok_or(LookupError::NoClient)?;
    let fail = |e: Fail| match e {
        Fail::Offline => LookupError::NoClient,
        Fail::Status(400 | 404 | 422) => LookupError::NotFound,
        Fail::Status(_) => LookupError::Failed,
    };
    let me: Summoner = if query.is_empty() {
        h.json("/lol-summoner/v1/current-summoner").map_err(fail)?
    } else {
        let (name, tag) = query.rsplit_once('#').map(|(a, b)| (a.trim(), b.trim())).filter(|(a, b)| !a.is_empty() && !b.is_empty()).ok_or(LookupError::NoTag)?;
        let a: Alias = h.json(&format!("/lol-summoner/v1/alias/lookup?gameName={}&tagLine={}", encode(name), encode(tag))).map_err(fail)?;
        if a.puuid.is_empty() {
            return Err(LookupError::NotFound);
        }
        let mut s: Summoner = h.json(&format!("/lol-summoner/v1/summoners-by-puuid-cached/{}", encode(&a.puuid))).map_err(fail)?;
        if s.game_name.is_empty() {
            (s.game_name, s.tag_line) = (name.into(), tag.into());
        }
        s.puuid = a.puuid;
        s
    };
    if me.puuid.is_empty() {
        return Err(LookupError::NotFound);
    }
    let id = encode(&me.puuid);
    let ranked: Ranked = h.json(&format!("/lol-ranked/v1/ranked-stats/{id}")).unwrap_or_default();
    let queue = |t: &str| ranked.queues.iter().find(|q| q.queue_type == t && !matches!(q.tier.as_str(), "" | "NONE")).cloned();
    let matches = h.json::<History>(&format!("/lol-match-history/v1/products/lol/{id}/matches?begIndex=0&endIndex=19")).ok().map(|m| tidy(m, &me.puuid));
    let new = matches.as_deref().unwrap_or_default();
    let seen = if keep { remember_games(&me.puuid, new) } else { merge(vec![], new) };
    let mastery = h.json::<Vec<Mastery>>(&format!("/lol-champion-mastery/v1/{id}/champion-mastery")).unwrap_or_default();
    let mastery = mastery.into_iter().map(|m| (m.champion_id, (m.champion_level, m.champion_points))).collect();
    Ok(Profile { puuid: me.puuid, seen, mastery, solo: queue("RANKED_SOLO_5x5"), flex: queue("RANKED_FLEX_SR"), matches, name: me.game_name, tag: me.tag_line, level: me.summoner_level, icon: me.profile_icon_id, at: crate::pages::now_ms() })
}

// ---------- champions of a player ----------

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Mastery {
    champion_id: i32,
    champion_level: u32,
    champion_points: u32,
}

/// One match, as small as it can be kept. The client only ever gives out the latest twenty,
/// so what was seen is written down and the numbers get better with time.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Seen {
    pub id: i64,
    pub at: i64,
    pub champ: i32,
    pub queue: u32,
    pub win: bool,
    pub kda: (u32, u32, u32),
    pub cs: u32,
    pub secs: u32,
}

fn merge(kept: Vec<Seen>, new: &[Match]) -> Vec<Seen> {
    join(kept, new.iter().filter(|m| !m.remake).map(|m| Seen { id: m.id, at: m.started, champ: m.champ, queue: m.queue_id, win: m.win, kda: m.kda, cs: m.cs, secs: m.seconds }))
}
fn join(mut kept: Vec<Seen>, new: impl Iterator<Item = Seen>) -> Vec<Seen> {
    let mut have: std::collections::HashSet<i64> = kept.iter().map(|k| k.id).collect();
    kept.extend(new.filter(|s| have.insert(s.id)));
    kept.sort_by_key(|k| -k.at);
    kept.truncate(1000);
    kept
}
/// The form in which a group's apps hand matches to each other.
type Told = (i64, i64, i32, u32, u8, u32, u32, u32, u32, u32);
fn told(s: &Seen) -> Told {
    (s.id, s.at, s.champ, s.queue, s.win as u8, s.kda.0, s.kda.1, s.kda.2, s.cs, s.secs)
}
fn heard(t: Told) -> Seen {
    Seen { id: t.0, at: t.1, champ: t.2, queue: t.3, win: t.4 == 1, kda: (t.5, t.6, t.7), cs: t.8, secs: t.9 }
}
/// Tell the group what this app has seen of a player. Gives back everything anybody saw, if that is more.
pub fn share(p: &Profile, group: &Host) -> Option<Vec<Seen>> {
    let body = serde_json::json!({ "name": p.name, "tag": p.tag, "region": region()?, "games": p.seen.iter().map(told).collect::<Vec<_>>() });
    let got = group.tell(&format!("/history/{}", p.puuid.to_ascii_lowercase()), body.to_string().as_bytes()).ok()?;
    let got: Vec<Told> = serde_json::from_slice(&got).ok()?;
    let all = join(p.seen.clone(), got.into_iter().map(heard));
    if all.len() == p.seen.len() || !file_name(&p.puuid) {
        return None;
    }
    let _ = std::fs::write(folder().join("games").join(format!("{}.json", p.puuid)), serde_json::to_vec(&all).unwrap_or_default());
    Some(all)
}
fn file_name(puuid: &str) -> bool {
    !puuid.is_empty() && puuid.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}
fn remember_games(puuid: &str, new: &[Match]) -> Vec<Seen> {
    // It becomes a file name.
    let ok = file_name(puuid);
    let file = folder().join("games").join(format!("{puuid}.json"));
    let kept: Vec<Seen> = if ok { std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() } else { vec![] };
    let all = merge(kept.clone(), new);
    if ok && all != kept {
        let _ = std::fs::write(file, serde_json::to_vec(&all).unwrap_or_default());
    }
    all
}

/// Matches two people played on the same side, and how many of them they won.
pub fn together(a: &[Seen], b: &[Seen]) -> Vec<(i64, bool)> {
    // With two teams, whoever has the same result was on the same side.
    a.iter().filter(|x| two_teams(x.queue)).filter_map(|x| b.iter().find(|y| y.id == x.id && y.win == x.win).map(|_| (x.id, x.win))).collect()
}
/// All modes but Arena.
pub fn two_teams(queue: u32) -> bool {
    !(1700..1800).contains(&queue)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    All,
    Ranked,
    Normal,
    Aram,
}
impl Kind {
    pub fn has(self, queue: u32) -> bool {
        match self {
            Kind::All => true,
            Kind::Ranked => matches!(queue, 420 | 440),
            Kind::Normal => matches!(queue, 400 | 430 | 480 | 490),
            Kind::Aram => matches!(queue, 450 | 720 | 2400),
        }
    }
}
/// Averages over some matches.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usual {
    pub games: usize,
    pub wins: usize,
    pub kda: (f32, f32, f32),
    pub cs: f32,
    pub gold: f32,
    pub damage: f32,
    pub vision: f32,
}
impl Usual {
    /// Everything but wins and KDA is per minute. On the big map where there is enough of it, or else anywhere.
    pub fn of(all: &[Match]) -> Usual {
        let real: Vec<&Match> = all.iter().filter(|m| !m.remake).collect();
        let rift: Vec<&Match> = real.iter().copied().filter(|m| Kind::Ranked.has(m.queue_id) || Kind::Normal.has(m.queue_id)).collect();
        let v = if rift.len() >= 3 { rift } else { real };
        let n = v.len().max(1) as f32;
        let mins = v.iter().map(|m| m.seconds).sum::<u32>().max(1) as f32 / 60.0;
        let sum = |f: fn(&Match) -> u32| v.iter().map(|m| f(m)).sum::<u32>() as f32;
        Usual {
            games: v.len(),
            wins: v.iter().filter(|m| m.win).count(),
            kda: (sum(|m| m.kda.0) / n, sum(|m| m.kda.1) / n, sum(|m| m.kda.2) / n),
            cs: sum(|m| m.cs) / mins,
            gold: sum(|m| m.gold) / mins,
            damage: sum(|m| m.damage) / mins,
            vision: sum(|m| m.vision) / mins,
        }
    }
}
/// Wins in a row, or losses as a negative number.
pub fn streak(m: &[Match]) -> i32 {
    let mut v = m.iter().filter(|m| !m.remake).map(|m| m.win);
    let Some(first) = v.next() else { return 0 };
    let n = 1 + v.take_while(|w| *w == first).count() as i32;
    if first { n } else { -n }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChampRow {
    pub champ: i32,
    pub games: u32,
    pub wins: u32,
    pub kda: (u32, u32, u32),
    pub cs: u32,
    pub secs: u32,
    pub mastery: (u32, u32),
}
/// Champions by how often they were played, then by mastery.
pub fn champions(p: &Profile, kind: Kind) -> Vec<ChampRow> {
    let mut rows: Vec<ChampRow> = vec![];
    for s in p.seen.iter().filter(|s| kind.has(s.queue)) {
        let i = rows.iter().position(|r| r.champ == s.champ).unwrap_or_else(|| {
            rows.push(ChampRow { champ: s.champ, ..Default::default() });
            rows.len() - 1
        });
        let r = &mut rows[i];
        r.games += 1;
        r.wins += s.win as u32;
        r.kda = (r.kda.0 + s.kda.0, r.kda.1 + s.kda.1, r.kda.2 + s.kda.2);
        r.cs += s.cs;
        r.secs += s.secs;
    }
    if kind == Kind::All {
        let mut rest: Vec<_> = p.mastery.iter().filter(|m| !rows.iter().any(|r| r.champ == *m.0)).collect();
        rest.sort_by_key(|m| std::cmp::Reverse(m.1 .1));
        rows.extend(rest.into_iter().take(10).map(|m| ChampRow { champ: *m.0, ..Default::default() }));
    }
    for r in &mut rows {
        r.mastery = p.mastery.get(&r.champ).copied().unwrap_or_default();
    }
    rows.sort_by_key(|r| std::cmp::Reverse((r.games, r.mastery.1)));
    rows.truncate(60);
    rows
}

// ---------- one match ----------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub name: String,
    pub champ: i32,
    pub level: u32,
    pub kda: (u32, u32, u32),
    pub cs: u32,
    pub gold: u32,
    pub damage: u32,
    pub vision: u32,
    pub items: [u32; 7],
    /// One to ten, as the timeline calls them.
    pub seat: u32,
    pub taken: u32,
    pub objectives: u32,
    /// Seconds that others could not act.
    pub cc: u32,
    /// Placed, destroyed, and control wards bought.
    pub wards: (u32, u32, u32),
    pub multi: u32,
    pub first_blood: bool,
    pub keystone: u32,
    pub second: u32,
    pub spells: (u32, u32),
    /// Nought to ten, see `rate`.
    pub score: f32,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    pub id: u32,
    pub win: bool,
    pub lines: Vec<Line>,
    pub bans: Vec<i32>,
    pub towers: u32,
    pub dragons: u32,
    pub barons: u32,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    pub sides: Vec<Side>,
}

fn detail_of(g: RawGame) -> Detail {
    let mut ids: Vec<u32> = g.participants.iter().map(|p| p.team_id).collect();
    ids.sort();
    ids.dedup();
    let sides = ids.into_iter().map(|id| {
        let of: Vec<&Part> = g.participants.iter().filter(|p| p.team_id == id).collect();
        let t = g.teams.iter().find(|t| t.team_id == id);
        Side {
            id,
            win: of.iter().any(|p| p.stats.win),
            bans: t.map(|t| t.bans.iter().map(|b| b.champion_id).filter(|b| *b > 0).collect()).unwrap_or_default(),
            towers: t.map_or(0, |t| t.tower_kills),
            dragons: t.map_or(0, |t| t.dragon_kills),
            barons: t.map_or(0, |t| t.baron_kills),
            lines: of
                .into_iter()
                .map(|p| {
                    let s = &p.stats;
                    let who = g.participant_identities.iter().find(|i| i.participant_id == p.participant_id).map(|i| &i.player);
                    Line {
                        // Bots, and players the game hides, have no name.
                        name: who.filter(|w| !w.game_name.is_empty() && !w.tag_line.is_empty()).map_or(String::new(), |w| format!("{}#{}", w.game_name, w.tag_line)),
                        champ: p.champion_id,
                        level: s.champ_level,
                        kda: (s.kills, s.deaths, s.assists),
                        cs: s.total_minions_killed + s.neutral_minions_killed,
                        gold: s.gold_earned,
                        damage: s.total_damage_dealt_to_champions,
                        vision: s.vision_score,
                        items: [s.item0, s.item1, s.item2, s.item3, s.item4, s.item5, s.item6],
                        seat: p.participant_id,
                        taken: s.total_damage_taken,
                        objectives: s.damage_dealt_to_objectives,
                        cc: s.cc,
                        wards: (s.wards_placed, s.wards_killed, s.vision_wards_bought_in_game),
                        multi: s.largest_multi_kill,
                        first_blood: s.first_blood_kill,
                        keystone: s.perk0,
                        second: s.perk_sub_style,
                        spells: (p.spell1, p.spell2),
                        score: 0.0,
                    }
                })
                .collect(),
        }
    });
    let mut d = Detail { sides: sides.collect() };
    rate(&mut d);
    d
}
impl Side {
    pub fn kills(&self) -> u32 {
        self.lines.iter().map(|l| l.kda.0).sum()
    }
    pub fn sum(&self, f: fn(&Line) -> u32) -> f32 {
        self.lines.iter().map(f).sum::<u32>().max(1) as f32
    }
    /// Share of the team's kills somebody had a part in.
    pub fn part(&self, l: &Line) -> f32 {
        ((l.kda.0 + l.kda.2) as f32 / self.kills().max(1) as f32).min(1.0)
    }
}
impl Detail {
    /// Everybody has a role. Such games list the players in the order of the roles.
    pub fn lanes(&self) -> bool {
        let sorted = |s: &Side| s.lines.len() == 5 && [s.lines[1].spells.0, s.lines[1].spells.1].contains(&SMITE);
        self.sides.len() == 2 && self.sides.iter().all(sorted)
    }
    /// The one in the same lane on the other side.
    pub fn rival(&self, seat: u32) -> Option<&Line> {
        let [a, b] = &self.sides[..] else { return None };
        if !self.lanes() {
            return None;
        }
        let find = |x: &Side| x.lines.iter().position(|l| l.seat == seat);
        find(a).map(|i| &b.lines[i]).or_else(|| find(b).map(|i| &a.lines[i]))
    }
}
/// How well everybody did, compared with the rest of this one match. Our own recipe, and no more than a hint:
/// KDA 28 %, part in kills 22, damage (dealt, or taken for the team) 20, gold 12, vision 10, objectives 8.
fn rate(d: &mut Detail) {
    let vision = d.sides.iter().flat_map(|s| &s.lines).map(|l| l.vision).max().unwrap_or(0).max(1) as f32;
    for s in &mut d.sides {
        let n = s.lines.len().max(1) as f32;
        let (dmg, taken, gold, obj) = (s.sum(|l| l.damage), s.sum(|l| l.taken), s.sum(|l| l.gold), s.sum(|l| l.objectives));
        let scores: Vec<f32> = s
            .lines
            .iter()
            .map(|l| {
                let kda = ((l.kda.0 + l.kda.2) as f32 / l.kda.1.max(1) as f32 / 6.0).min(1.0);
                // One is what two of the team would have to share evenly.
                let share = |v: u32, all: f32| (v as f32 / all * n / 1.8).min(1.0);
                let fight = share(l.damage, dmg).max(share(l.taken, taken) * 0.85);
                let all = 0.28 * kda + 0.22 * s.part(l).min(1.0) + 0.20 * fight + 0.12 * share(l.gold, gold) + 0.10 * l.vision as f32 / vision + 0.08 * share(l.objectives, obj);
                (all * 10.0 + if s.win { 0.7 } else { 0.0 }).clamp(0.0, 10.0)
            })
            .collect();
        for (l, v) in s.lines.iter_mut().zip(scores) {
            l.score = v;
        }
    }
}
pub fn detail(id: i64) -> Option<Detail> {
    Some(detail_of(client()?.json(&format!("/lol-match-history/v1/games/{id}")).ok()?)).filter(|d| !d.sides.is_empty())
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Frames {
    frames: Vec<FrameOf>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct FrameOf {
    participant_frames: HashMap<String, Purse>,
    events: Vec<RawEvent>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Purse {
    participant_id: u32,
    total_gold: i64,
    xp: i64,
    minions_killed: i64,
    jungle_minions_killed: i64,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct RawEvent {
    #[serde(rename = "type")]
    kind: String,
    timestamp: i64,
    killer_id: u32,
    victim_id: u32,
    team_id: u32,
    assisting_participant_ids: Vec<u32>,
    monster_type: String,
    monster_sub_type: String,
    building_type: String,
    tower_type: String,
    lane_type: String,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Purses {
    pub gold: i64,
    pub xp: i64,
    pub cs: i64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Killer (0 for none), victim, helpers.
    Kill(u32, u32, Vec<u32>),
    /// Something the whole team gets.
    Big(String),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub secs: f64,
    /// Whose good news it is.
    pub blue: bool,
    pub what: What,
}
/// How a match went, minute by minute.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Story {
    /// How far the blue side was ahead.
    pub lead: Vec<i64>,
    /// Seat one is at 0.
    pub minutes: Vec<[Purses; 10]>,
    pub events: Vec<Event>,
}
impl Story {
    /// How far `a` was ahead of `b` at a minute, if the match lasted that long.
    pub fn ahead(&self, a: u32, b: u32, minute: usize) -> Option<Purses> {
        let m = self.minutes.get(minute)?;
        let (a, b) = (m.get(a.checked_sub(1)? as usize)?, m.get(b.checked_sub(1)? as usize)?);
        Some(Purses { gold: a.gold - b.gold, xp: a.xp - b.xp, cs: a.cs - b.cs })
    }
}
fn big(e: &RawEvent) -> Option<(bool, String)> {
    let blue = (1..=5).contains(&e.killer_id);
    if e.kind == "ELITE_MONSTER_KILL" {
        let name = match (e.monster_type.as_str(), e.monster_sub_type.as_str()) {
            ("DRAGON", "FIRE_DRAGON") => "Infernal Drake",
            ("DRAGON", "WATER_DRAGON") => "Ocean Drake",
            ("DRAGON", "AIR_DRAGON") => "Cloud Drake",
            ("DRAGON", "EARTH_DRAGON") => "Mountain Drake",
            ("DRAGON", "HEXTECH_DRAGON") => "Hextech Drake",
            ("DRAGON", "CHEMTECH_DRAGON") => "Chemtech Drake",
            ("DRAGON", "ELDER_DRAGON") => "Elder Dragon",
            ("DRAGON", _) => "Dragon",
            ("BARON_NASHOR", _) => "Baron Nashor",
            ("RIFTHERALD", _) => "Rift Herald",
            ("HORDE", _) => "Voidgrub",
            ("ATAKHAN", _) => "Atakhan",
            _ => "Epic monster",
        };
        return Some((blue, name.into()));
    }
    let lane = match e.lane_type.as_str() {
        "TOP_LANE" => "top",
        "MID_LANE" => "mid",
        "BOT_LANE" => "bot",
        _ => "",
    };
    let name = match (e.building_type.as_str(), e.tower_type.as_str()) {
        ("INHIBITOR_BUILDING", _) => "Inhibitor",
        (_, "OUTER_TURRET") => "Outer tower",
        (_, "INNER_TURRET") => "Inner tower",
        (_, "BASE_TURRET") => "Inhibitor tower",
        (_, "NEXUS_TURRET") => "Nexus tower",
        _ => "Tower",
    };
    // The team named here is the one that lost it.
    (e.kind == "BUILDING_KILL").then(|| (e.team_id == 200, format!("{name} {lane}").trim_end().to_string()))
}
fn story(f: &Frames) -> Story {
    let minutes: Vec<[Purses; 10]> = f
        .frames
        .iter()
        .map(|f| {
            let mut m = [Purses::default(); 10];
            for p in f.participant_frames.values().filter(|p| (1..=10).contains(&p.participant_id)) {
                m[p.participant_id as usize - 1] = Purses { gold: p.total_gold, xp: p.xp, cs: p.minions_killed + p.jungle_minions_killed };
            }
            m
        })
        .collect();
    let mut events: Vec<Event> = f
        .frames
        .iter()
        .flat_map(|f| &f.events)
        .filter_map(|e| {
            let secs = e.timestamp as f64 / 1000.0;
            if e.kind == "CHAMPION_KILL" {
                // Whoever died to a tower still gave the other side something.
                return Some(Event { secs, blue: e.victim_id > 5, what: What::Kill(e.killer_id, e.victim_id, e.assisting_participant_ids.clone()) });
            }
            big(e).map(|(blue, name)| Event { secs, blue, what: What::Big(name) })
        })
        .collect();
    events.sort_by(|a, b| a.secs.total_cmp(&b.secs));
    // One to five are the blue side, always.
    let lead = minutes.iter().map(|m| m[..5].iter().map(|p| p.gold).sum::<i64>() - m[5..].iter().map(|p| p.gold).sum::<i64>()).collect();
    Story { lead, minutes, events }
}
pub fn timeline(id: i64) -> Option<Story> {
    let f: Frames = client()?.json(&format!("/lol-match-history/v1/game-timelines/{id}")).ok()?;
    Some(story(&f)).filter(|s| s.lead.len() > 2)
}

// ---------- champion select and runes ----------

/// The champion somebody is about to play, and the role (5 when there is none).
pub fn picking() -> Option<(i32, u8)> {
    #[derive(Deserialize, Default)]
    #[serde(default, rename_all = "camelCase")]
    struct Session {
        local_player_cell_id: i64,
        my_team: Vec<Cell>,
    }
    #[derive(Deserialize, Default)]
    #[serde(default, rename_all = "camelCase")]
    struct Cell {
        cell_id: i64,
        champion_id: i32,
        champion_pick_intent: i32,
        assigned_position: String,
    }
    let s: Session = client()?.json("/lol-champ-select/v1/session").ok()?;
    let me = s.my_team.iter().find(|c| c.cell_id == s.local_player_cell_id)?;
    let champ = if me.champion_id > 0 { me.champion_id } else { me.champion_pick_intent };
    let role = ["top", "jungle", "middle", "bottom", "utility"].iter().position(|r| me.assigned_position.eq_ignore_ascii_case(r)).unwrap_or(5) as u8;
    (champ > 0).then_some((champ, role))
}

const PAGE: &str = "Ambush.GG";
/// What the page was called before.
const OLD_PAGE: &str = "AM-BUSH";
/// Put a rune page into the client. Only ever replaces the page that came from here.
pub fn use_runes(champ: &str, runes: &str, shards: &str) -> Result<(), &'static str> {
    #[derive(Deserialize, Default)]
    #[serde(default, rename_all = "camelCase")]
    struct Have {
        id: i64,
        name: String,
        is_deletable: bool,
    }
    #[derive(Deserialize, Default)]
    #[serde(default, rename_all = "camelCase")]
    struct Room {
        can_add_custom_page: bool,
    }
    let nums = |s: &str| s.split(',').filter_map(|n| n.parse::<u32>().ok()).collect::<Vec<_>>();
    let (r, s) = (nums(runes), nums(shards));
    if r.len() != 8 || s.len() != 3 {
        return Err("This page is not complete");
    }
    const LOST: &str = "The client did not take it";
    let h = client().ok_or("Open League first")?;
    let pages: Vec<Have> = h.json("/lol-perks/v1/pages").map_err(|_| LOST)?;
    if let Some(ours) = pages.iter().find(|p| p.is_deletable && [PAGE, OLD_PAGE].iter().any(|n| p.name.get(..n.len()).is_some_and(|start| start.eq_ignore_ascii_case(n)))) {
        h.delete(&format!("/lol-perks/v1/pages/{}", ours.id)).map_err(|_| LOST)?;
    } else if !h.json::<Room>("/lol-perks/v1/inventory").map_err(|_| LOST)?.can_add_custom_page {
        return Err("No room for another rune page. Delete one in League first");
    }
    let all: Vec<u32> = r[2..].iter().chain(&s).copied().collect();
    let page = serde_json::json!({ "name": format!("{PAGE} {champ}"), "primaryStyleId": r[0], "subStyleId": r[1], "selectedPerkIds": all, "current": true });
    h.post("/lol-perks/v1/pages", page.to_string().as_bytes()).map_err(|_| LOST)
}

// ---------- friends ----------

#[derive(Clone, Debug, PartialEq)]
pub enum Doing {
    /// Champion, mode, and since when (milliseconds since 1970).
    Playing(i32, &'static str, i64),
    Picking,
    Waiting,
    Online,
    Away,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Friend {
    pub name: String,
    pub tag: String,
    pub icon: u32,
    pub doing: Doing,
    pub rank: Option<Queue>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct RawFriend {
    availability: String,
    game_name: String,
    game_tag: String,
    icon: i64,
    /// Every value in here is a string, but nobody promises that.
    lol: HashMap<String, serde_json::Value>,
}
fn friend(f: RawFriend) -> Option<Friend> {
    let get = |k: &str| match f.lol.get(k) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    let status = get("gameStatus");
    // Only those who are in League, not in another game or on the phone.
    if f.game_name.is_empty() || status.is_empty() || matches!(f.availability.as_str(), "offline" | "mobile") {
        return None;
    }
    let doing = match status.as_str() {
        "inGame" => Doing::Playing(get("championId").parse().unwrap_or(0), queue_name(get("queueId").parse().unwrap_or(1), &get("gameMode")).unwrap_or("In a game"), get("timeStamp").parse().unwrap_or(0)),
        "championSelect" => Doing::Picking,
        s if s == "inQueue" || s.starts_with("hosting") => Doing::Waiting,
        _ if f.availability == "away" => Doing::Away,
        _ => Doing::Online,
    };
    let tier = get("rankedLeagueTier");
    let rank = (!matches!(tier.as_str(), "" | "NONE" | "UNRANKED")).then(|| Queue { tier, division: get("rankedLeagueDivision"), ..Default::default() });
    Some(Friend { name: f.game_name.clone(), tag: f.game_tag.clone(), icon: f.icon.max(0) as u32, doing, rank })
}
pub fn friends() -> Result<Vec<Friend>, LookupError> {
    let raw: Vec<RawFriend> = client().ok_or(LookupError::NoClient)?.json("/lol-chat/v1/friends").map_err(|_| LookupError::Failed)?;
    let mut v: Vec<Friend> = raw.into_iter().filter_map(friend).collect();
    let order = |d: &Doing| match d {
        Doing::Playing(_, _, t) => (0, -*t),
        Doing::Picking => (1, 0),
        Doing::Waiting => (2, 0),
        Doing::Online => (3, 0),
        Doing::Away => (4, 0),
    };
    v.sort_by(|a, b| order(&a.doing).cmp(&order(&b.doing)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    v.truncate(120);
    Ok(v)
}

/// "NA", "EUW"…
pub fn region() -> Option<String> {
    #[derive(Deserialize)]
    struct R {
        region: String,
    }
    client()?.json::<R>("/riotclient/region-locale").ok().map(|r| r.region)
}

// ---------- names, prices and pictures ----------

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Names {
    pub version: String,
    /// Champion number → (key, name)
    pub champs: HashMap<i32, (String, String)>,
    /// Item number → full price
    pub prices: HashMap<u32, u32>,
    /// Finished items and boots → name
    #[serde(default)]
    pub finished: HashMap<u32, String>,
    #[serde(default)]
    pub boots: HashMap<u32, String>,
    /// Runes and their styles → name and picture
    #[serde(default)]
    pub runes: HashMap<u32, (String, String)>,
    /// Summoner spells → name and picture
    #[serde(default)]
    pub spells: HashMap<u32, (String, String)>,
}
impl Names {
    pub fn rune(&self, id: u32) -> Pic {
        Pic::Rune(self.runes.get(&id).map(|r| r.1.clone()).unwrap_or_default())
    }
    pub fn spell(&self, id: u32) -> Pic {
        Pic::Spell(self.spells.get(&id).map(|s| s.1.clone()).unwrap_or_default())
    }
}
/// The app was called Ward, then AM-BUSH; what it had saved moves along.
fn home(base: &std::path::Path) -> PathBuf {
    let new = base.join("Ambush.GG");
    if !new.exists() {
        for old in ["AM-BUSH", "Ward"].map(|n| base.join(n)) {
            if old.join("names.json").exists() {
                // If something still has it open, use it where it is and try again next time.
                return if std::fs::rename(&old, &new).is_ok() { new } else { old };
            }
        }
    }
    new
}
impl Names {
    /// The game and Data Dragon do not agree on capitals ("FiddleSticks").
    pub fn key(&self, raw: &str) -> String {
        self.champs.values().find(|c| c.0.eq_ignore_ascii_case(raw)).map_or(raw, |c| &c.0).to_string()
    }
}

pub fn folder() -> PathBuf {
    static AT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let p = AT.get_or_init(|| home(&std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir))).clone();
    for d in ["cache", "games"] {
        let _ = std::fs::create_dir_all(p.join(d));
    }
    p
}

const CDN: &str = "ddragon.leagueoflegends.com";

/// What was kept from last time, so that everything works at once and offline.
pub fn kept_names() -> Option<Names> {
    // An older version of the program did not keep the runes; then everything is fetched again.
    serde_json::from_slice::<Names>(&std::fs::read(folder().join("names.json")).ok()?).ok().map(|n| if n.runes.is_empty() { Names { version: String::new(), ..n } } else { n })
}
/// The current patch, if it is not the one we have.
pub fn fresh_names(have: Option<&str>) -> Result<Option<Names>, Fail> {
    #[derive(Deserialize)]
    struct List<T> {
        data: HashMap<String, T>,
    }
    #[derive(Deserialize)]
    struct Champ {
        id: String,
        key: String,
        name: String,
    }
    #[derive(Deserialize)]
    struct It {
        name: String,
        gold: Gold,
        #[serde(default)]
        into: Vec<String>,
        #[serde(default)]
        tags: Vec<String>,
    }
    #[derive(Deserialize)]
    struct Gold {
        total: u32,
    }
    #[derive(Deserialize)]
    struct Tree {
        id: u32,
        name: String,
        icon: String,
        #[serde(default)]
        slots: Vec<Slot>,
    }
    #[derive(Deserialize)]
    struct Slot {
        runes: Vec<Tree>,
    }
    let h = Host::remote(CDN)?;
    let version = h.json::<Vec<String>>("/api/versions.json")?.into_iter().next().ok_or(Fail::Status(0))?;
    if have == Some(version.as_str()) || !version.chars().all(|c| c.is_ascii_alphanumeric() || c == '.') {
        return Ok(None);
    }
    let champs: List<Champ> = h.json(&format!("/cdn/{version}/data/en_US/champion.json"))?;
    let items: List<It> = h.json(&format!("/cdn/{version}/data/en_US/item.json"))?;
    let trees: Vec<Tree> = h.json(&format!("/cdn/{version}/data/en_US/runesReforged.json"))?;
    let spells: List<Champ> = h.json(&format!("/cdn/{version}/data/en_US/summoner.json"))?;
    let boots = |i: &It| i.tags.iter().any(|t| t == "Boots");
    let pick = |f: &dyn Fn(&It) -> bool| items.data.iter().filter(|i| f(i.1)).filter_map(|(k, v)| Some((k.parse().ok()?, v.name.clone()))).collect();
    let n = Names {
        finished: pick(&|i| !boots(i) && i.gold.total >= 2000 && i.into.is_empty()),
        boots: pick(&|i| boots(i) && i.gold.total >= 900),
        runes: trees.iter().flat_map(|t| std::iter::once(t).chain(t.slots.iter().flat_map(|s| &s.runes))).map(|t| (t.id, (t.name.clone(), t.icon.clone()))).collect(),
        spells: spells.data.into_values().filter_map(|c| Some((c.key.parse().ok()?, (c.name, c.id)))).collect(),
        champs: champs.data.into_values().filter_map(|c| Some((c.key.parse().ok()?, (c.id, c.name)))).collect(),
        prices: items.data.into_iter().filter_map(|(k, v)| Some((k.parse().ok()?, v.gold.total))).collect(),
        version,
    };
    let _ = std::fs::write(folder().join("names.json"), serde_json::to_vec(&n).unwrap_or_default());
    Ok(Some(n))
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Pic {
    Champ(String),
    Item(u32),
    Face(u32),
    Spell(String),
    /// By the path Riot keeps it at.
    Rune(String),
}
impl Pic {
    fn parts(&self) -> (&'static str, String) {
        match self {
            Pic::Champ(k) => ("champion", k.clone()),
            Pic::Item(i) => ("item", i.to_string()),
            Pic::Face(i) => ("profileicon", i.to_string()),
            Pic::Spell(k) => ("spell", k.clone()),
            Pic::Rune(k) => ("rune", k.clone()),
        }
    }
    /// Pixels it is kept at in memory.
    pub fn size(&self) -> u32 {
        match self {
            Pic::Champ(_) => 88,
            Pic::Item(_) | Pic::Spell(_) => 48,
            Pic::Rune(_) => 64,
            Pic::Face(_) => 128,
        }
    }
    /// The PNG, from disk or from Riot.
    pub fn load(&self, version: &str, host: &mut Option<Host>) -> Option<Vec<u8>> {
        let (kind, name) = self.parts();
        let rune = kind == "rune";
        let fine = |c: char| c.is_ascii_alphanumeric() || c == '_' || rune && matches!(c, '/' | '-' | '.');
        if name.is_empty() || !name.chars().all(fine) || name.contains("..") {
            return None;
        }
        let short = name.replace('/', "-");
        let file = folder().join("cache").join(format!("{kind}-{}.png", short.trim_end_matches(".png")));
        if let Ok(b) = std::fs::read(&file) {
            return Some(b);
        }
        if host.is_none() {
            *host = Host::remote(CDN).ok();
        }
        let b = host.as_ref()?.get(&if rune { format!("/cdn/img/{name}") } else { format!("/cdn/{version}/img/{kind}/{name}.png") }).ok()?;
        let _ = std::fs::write(file, &b);
        Some(b)
    }
}

// ---------- settings ----------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    pub overlay: bool,
    /// The gold difference of every lane while Tab is held…
    pub lanes_on_tab: bool,
    /// …next to the rows of the game's scoreboard instead of below the strip.
    pub on_board: bool,
    /// Where those rows are, all as shares of the game's height, because that is what its HUD goes by:
    /// the middle of the column from the middle of the screen, its middle from the top, and from row to row.
    pub board: (f32, f32, f32),
    pub cs: bool,
    /// Shift+Tab opens the players of the running game on top of it.
    pub hotkey: bool,
    /// Show the analysis of a match once it is over.
    pub after: bool,
    /// 0 small, 1 medium, 2 large
    pub size: u8,
    /// The middle of the strip's top edge, as a share of the game window.
    pub at: (f32, f32),
    pub recent: Vec<String>,
    /// Gather matches for the tier list.
    pub collect: bool,
    /// No bounces.
    pub calm: bool,
    /// 0 relaxed, 1 normal, 2 snappy
    pub speed: u8,
    /// Keep an entry in the Start menu, so that Windows search finds the app.
    pub start_menu: bool,
    /// Pool match histories with the group.
    pub share: bool,
    /// Which ranks the tier list and the builds are from, see `tiers::RANKS`.
    pub rank: u8,
}
impl Default for Config {
    fn default() -> Self {
        Config { overlay: true, lanes_on_tab: true, on_board: false, board: (-0.058, 0.44, 0.0701), cs: true, hotkey: true, after: true, size: 1, at: (0.5, 0.035), recent: vec![], collect: true, calm: false, speed: 1, start_menu: true, share: true, rank: 0 }
    }
}
impl Config {
    pub fn load() -> Config {
        let mut c: Config = std::fs::read(folder().join("config.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        c.lower();
        c
    }
    /// Up to version 1.2 the strip began at the very top, over the game's own timers. Whoever moved it keeps their place.
    fn lower(&mut self) {
        if self.at == (0.5, 0.012) {
            self.at = Config::default().at;
        }
    }
    pub fn save(&self) {
        let _ = std::fs::write(folder().join("config.json"), serde_json::to_vec_pretty(self).unwrap_or_default());
    }
    pub fn remember(&mut self, name: &str) {
        self.recent.retain(|r| !r.eq_ignore_ascii_case(name));
        self.recent.insert(0, name.to_string());
        self.recent.truncate(6);
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_an_unmoved_strip_goes_down() {
        let at = |s: &str| {
            let mut c: Config = serde_json::from_str(s).unwrap();
            c.lower();
            c.at
        };
        assert_eq!(at(r#"{"at":[0.5,0.012]}"#), Config::default().at);
        assert_eq!(at(r#"{"at":[0.3,0.012]}"#), (0.3, 0.012));
        assert_eq!(at("{}"), Config::default().at);
    }
    #[test]
    fn seats_tell_the_role() {
        assert_eq!([1, 5, 6, 9].map(|s| role_of(420, s)), [Some(0), Some(4), Some(0), Some(3)]);
        assert_eq!((role_of(450, 2), role_of(420, 0), role_of(420, 11)), (None, None, None));
    }
    #[test]
    fn the_match_just_played_is_known() {
        let m = Match { id: 7, queue_id: 420, champ: 1, role: None, win: true, remake: false, kda: (0, 0, 0), cs: 0, level: 1, items: [0; 7], queue: "", seconds: 1800, started: 1_000_000, gold: 0, damage: 0, vision: 0 };
        assert!(was_it(&m, Some(7), i64::MAX) && !was_it(&m, Some(8), 0));
        assert!(was_it(&m, None, 1_200_000) && !was_it(&m, None, 2_900_000));
    }
    #[test]
    fn the_lockfile_is_read() {
        assert_eq!(parse_lock("LeagueClient:1234:52345:s3cret:https\n"), Some((52345, "s3cret".into())));
        assert_eq!(parse_lock("nonsense"), None);
        assert_eq!(parse_lock("a:b:notaport:c:https"), None);
    }
    #[test]
    fn a_history_keeps_the_right_player_and_order() {
        let g = |t: i64, q: u32, mode: &str, dur: u32| format!(r#"{{"gameCreation":{t},"gameDuration":{dur},"queueId":{q},"gameMode":"{mode}","participants":[{{"participantId":1,"championId":1,"stats":{{"win":false}}}},{{"participantId":7,"championId":103,"stats":{{"win":true,"kills":9,"item0":3157,"totalMinionsKilled":180,"neutralMinionsKilled":12}}}}],"participantIdentities":[{{"participantId":1,"player":{{"puuid":"x"}}}},{{"participantId":7,"player":{{"puuid":"me"}}}}]}}"#);
        let h: History = serde_json::from_str(&format!(r#"{{"games":{{"games":[{},{},{}]}}}}"#, g(5, 420, "CLASSIC", 1800), g(9, 450, "ARAM", 100), g(7, 9999, "BRAWL", 900))).unwrap();
        let m = tidy(h, "me");
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].queue, m[0].remake), ("ARAM", true));
        assert_eq!((m[1].champ, m[1].cs, m[1].win, m[1].items[0]), (103, 192, true, 3157));
    }
    #[test]
    fn recent_names_do_not_repeat() {
        let mut c = Config { recent: vec!["A#1".into(), "b#2".into()], ..Default::default() };
        c.recent.retain(|r| !r.eq_ignore_ascii_case("B#2"));
        assert_eq!(c.recent, ["A#1"]);
    }
    fn seen(id: i64, champ: i32, win: bool, queue: u32) -> Seen {
        Seen { id, at: id, champ, queue, win, kda: (2, 1, 3), cs: 100, secs: 600 }
    }
    #[test]
    fn matches_are_kept_once_and_remakes_never() {
        let m = |id, remake| Match { id, queue_id: 420, champ: 1, win: true, remake, kda: (1, 1, 1), cs: 1, level: 1, items: [0; 7], queue: "", seconds: 900, started: id, ..Default::default() };
        let k = merge(vec![seen(5, 1, true, 420), seen(1, 1, true, 420)], &[m(5, false), m(9, false), m(10, true)]);
        assert_eq!(k.iter().map(|k| k.id).collect::<Vec<_>>(), [9, 5, 1]);
    }
    #[test]
    fn champions_are_counted_by_kind() {
        let p = Profile { seen: vec![seen(1, 103, true, 420), seen(2, 103, false, 450), seen(3, 1, true, 420)], mastery: [(103, (7, 9000)), (22, (5, 100))].into(), ..Default::default() };
        let all = champions(&p, Kind::All);
        assert_eq!(all.iter().map(|r| (r.champ, r.games, r.wins)).collect::<Vec<_>>(), [(103, 2, 1), (1, 1, 1), (22, 0, 0)]);
        assert_eq!(all[0].mastery, (7, 9000));
        assert_eq!(champions(&p, Kind::Ranked).len(), 2);
        assert_eq!(champions(&p, Kind::Aram)[0].games, 1);
    }
    #[test]
    fn a_match_is_split_into_its_sides() {
        let g: RawGame = serde_json::from_str(r#"{"participants":[{"participantId":1,"teamId":100,"championId":1,"stats":{"win":true,"goldEarned":900}},{"participantId":2,"teamId":200,"championId":2,"stats":{}}],"participantIdentities":[{"participantId":1,"player":{"gameName":"A","tagLine":"B"}},{"participantId":2,"player":{}}],"teams":[{"teamId":100,"win":"Win","dragonKills":3,"bans":[{"championId":-1},{"championId":7}]}]}"#).unwrap();
        let d = detail_of(g);
        assert_eq!((d.sides.len(), d.sides[0].win, d.sides[1].win), (2, true, false));
        assert_eq!((d.sides[0].lines[0].name.as_str(), d.sides[1].lines[0].name.as_str()), ("A#B", ""));
        assert_eq!((d.sides[0].bans.as_slice(), d.sides[0].dragons), (&[7][..], 3));
    }
    #[test]
    fn the_gold_lead_is_blue_minus_red() {
        let f: Frames = serde_json::from_str(r#"{"frames":[{"participantFrames":{"1":{"participantId":1,"totalGold":500},"6":{"participantId":6,"totalGold":700}}}]}"#).unwrap();
        let s = story(&f);
        assert_eq!((s.lead.as_slice(), s.ahead(6, 1, 0).unwrap().gold, s.ahead(1, 6, 9)), (&[-200][..], 200, None));
    }
    #[test]
    fn a_timeline_says_whom_something_was_good_for() {
        let f: Frames = serde_json::from_str(r#"{"frames":[{"events":[{"type":"BUILDING_KILL","teamId":200,"buildingType":"TOWER_BUILDING","towerType":"OUTER_TURRET","laneType":"TOP_LANE","timestamp":9000,"killerId":1},{"type":"CHAMPION_KILL","killerId":0,"victimId":3,"timestamp":5000},{"type":"ELITE_MONSTER_KILL","killerId":7,"monsterType":"DRAGON","monsterSubType":"FIRE_DRAGON","timestamp":7000},{"type":"SOMETHING_NEW"}]}]}"#).unwrap();
        let e = story(&f).events;
        assert_eq!(e.iter().map(|e| e.blue).collect::<Vec<_>>(), [false, false, true]);
        assert_eq!((&e[1].what, &e[2].what), (&What::Big("Infernal Drake".into()), &What::Big("Outer tower top".into())));
    }
    #[test]
    fn scores_reward_the_better_player() {
        let l = |k: u32, d: u32, dmg: u32| Line { kda: (k, d, 5), damage: dmg, gold: 10_000, vision: 10, ..Default::default() };
        let mut d = Detail { sides: vec![Side { win: true, lines: vec![l(12, 2, 30_000), l(1, 9, 5_000)], ..Default::default() }] };
        rate(&mut d);
        let s = &d.sides[0].lines;
        assert!(s[0].score > s[1].score + 2.0 && s[0].score <= 10.0 && s[1].score >= 0.0, "{} {}", s[0].score, s[1].score);
        assert_eq!(streak(&[]), 0);
    }
    #[test]
    fn friends_say_what_they_do() {
        let f = |avail: &str, lol: &str| friend(serde_json::from_str(&format!(r#"{{"availability":"{avail}","gameName":"A","gameTag":"B","icon":-1,"lol":{lol}}}"#)).unwrap());
        let g = f("dnd", r#"{"gameStatus":"inGame","championId":"103","queueId":"420","timeStamp":"1700000000000"}"#).unwrap();
        assert_eq!(g.doing, Doing::Playing(103, "Ranked Solo", 1_700_000_000_000));
        assert_eq!(f("chat", r#"{"gameStatus":"hosting_RANKED_SOLO_5x5","rankedLeagueTier":"GOLD"}"#).map(|f| (f.doing, f.rank.is_some())), Some((Doing::Waiting, true)));
        assert_eq!(f("away", r#"{"gameStatus":"outOfGame"}"#).unwrap().doing, Doing::Away);
        assert_eq!((f("offline", "{}"), f("chat", "{}")), (None, None));
    }
    #[test]
    fn saved_things_move_along_with_the_name() {
        let base = std::env::temp_dir().join(format!("ambush-test-{}", std::process::id()));
        for was in ["Ward", "AM-BUSH"] {
            std::fs::create_dir_all(base.join(was)).unwrap();
            std::fs::write(base.join(was).join("names.json"), "x").unwrap();
            std::fs::write(base.join(was).join("key.bin"), "k").unwrap();
            for _ in 0..2 {
                assert_eq!(home(&base), base.join("Ambush.GG"));
                assert_eq!(std::fs::read(base.join("Ambush.GG/key.bin")).unwrap(), b"k");
                assert!(!base.join(was).exists());
            }
            std::fs::remove_dir_all(&base).unwrap();
        }
    }
    #[test]
    fn matches_of_the_group_are_added_once() {
        let s = |id: i64, at: i64| Seen { id, at, champ: 29, queue: 420, win: id % 2 == 0, kda: (1, 2, 3), cs: 200, secs: 1800 };
        let wire = serde_json::to_string(&told(&s(4, 40))).unwrap();
        assert_eq!(wire, "[4,40,29,420,1,1,2,3,200,1800]");
        assert_eq!(heard(serde_json::from_str(&wire).unwrap()), s(4, 40));
        let all = join(vec![s(3, 30), s(1, 10)], [s(4, 40), s(3, 30), s(2, 20), s(2, 20)].into_iter());
        assert_eq!(all.iter().map(|m| m.id).collect::<Vec<_>>(), [4, 3, 2, 1]);
    }
    /// Against the League client that is open right now. Prints numbers only:
    /// cargo test real_client -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_client() {
        let p = lookup("").unwrap();
        let m = p.matches.as_ref().unwrap();
        println!("own matches {}, seen {}, champions {}, mastery {}", m.len(), p.seen.len(), champions(&p, Kind::All).len(), p.mastery.len());
        let d = detail(m[0].id).unwrap();
        println!("sides {:?}, bans {:?}, unnamed {}", d.sides.iter().map(|s| s.lines.len()).collect::<Vec<_>>(), d.sides.iter().map(|s| s.bans.len()).collect::<Vec<_>>(), d.sides.iter().flat_map(|s| &s.lines).filter(|l| l.name.is_empty()).count());
        println!("gold lead minutes {:?}", timeline(m[0].id).map(|g| (g.lead.len(), g.events.len())));
        println!("scores {:?}, a lane opponent {}", d.sides.iter().flat_map(|s| &s.lines).map(|l| (l.score * 10.0).round() / 10.0).collect::<Vec<_>>(), d.rival(1).is_some());
        println!("usual {:?}, in champion select {:?}", Usual::of(m), picking());
        let f = friends().unwrap();
        println!("friends in League {}, playing {}, region known {}", f.len(), f.iter().filter(|f| matches!(f.doing, Doing::Playing(c, _, t) if c > 0 && t > 0)).count(), region().is_some());
        let other = d.sides.iter().flat_map(|s| &s.lines).map(|l| &l.name).find(|n| !n.is_empty() && **n != format!("{}#{}", p.name, p.tag)).unwrap();
        let o = lookup(other).unwrap();
        println!("other player: matches {:?}, mastery {}", o.matches.map(|m| m.len()), o.mastery.len());
    }
}
