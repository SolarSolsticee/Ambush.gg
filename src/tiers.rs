//! A tier list of our own: ranked games of good players, counted. They come from Riot's
//! official API with the user's own key, at the slow pace that a personal key allows.
use crate::data::{folder, region, Names};
use crate::http::Fail;
use crate::riot::{servers, Access, Relay, Server, BACKGROUND};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::*;

pub const ROLES: [&str; 5] = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];
/// What the relay calls the groups of ranks, and what people do. Each is that rank and everything above.
pub const RANKS: [(&str, &str); 4] = [("emerald", "Emerald+"), ("diamond4", "Diamond 4+"), ("diamond2", "Diamond 2+"), ("master", "Master+")];
/// Below this many games a win rate says nothing.
const FEW: u32 = 20;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Count {
    pub champ: i32,
    pub role: u8,
    pub games: u32,
    pub wins: u32,
    /// Games and wins with each item in the finished build.
    #[serde(default)]
    pub items: HashMap<u32, Record>,
    /// "main style,second style,four runes,two runes"
    #[serde(default)]
    pub runes: HashMap<String, Record>,
    #[serde(default)]
    pub shards: HashMap<String, Record>,
    /// Two numbers, the smaller one first.
    #[serde(default)]
    pub spells: HashMap<String, Record>,
    /// Against each champion in the same role.
    #[serde(default)]
    pub foes: HashMap<i32, Record>,
}
/// Games and wins.
pub type Record = (u32, u32);
fn note<K: std::hash::Hash + Eq>(m: &mut HashMap<K, Record>, k: K, win: bool) {
    let c = m.entry(k).or_default();
    *c = (c.0 + 1, c.1 + win as u32);
}
fn top<K: std::hash::Hash + Eq + Clone + Ord>(m: &HashMap<K, Record>, n: usize) -> HashMap<K, Record> {
    let mut v: Vec<_> = m.iter().collect();
    v.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(b.0)));
    v.into_iter().take(n).map(|(k, r)| (k.clone(), *r)).collect()
}
/// Pulled towards one half, the more the fewer games there are.
pub fn fair(r: Record, pull: f32) -> f32 {
    (r.1 as f32 + pull / 2.0) / (r.0 as f32 + pull)
}
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Tiers {
    pub patch: String,
    pub region: String,
    pub matches: u32,
    /// One of `RANKS`. Empty for a list from before there was a choice, which is of Master and up.
    #[serde(default)]
    pub rank: String,
    counts: Vec<Count>,
    bans: HashMap<i32, u32>,
    seen: HashSet<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub champ: i32,
    pub role: u8,
    pub games: u32,
    /// Shares of one.
    pub win: f32,
    pub pick: f32,
    pub ban: f32,
    pub tier: char,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Game {
    info: Info,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Info {
    game_version: String,
    game_duration: u32,
    participants: Vec<Who>,
    teams: Vec<Team>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Who {
    champion_id: i32,
    team_position: String,
    win: bool,
    item0: u32,
    item1: u32,
    item2: u32,
    item3: u32,
    item4: u32,
    item5: u32,
    #[serde(rename = "summoner1Id")]
    spell1: u32,
    #[serde(rename = "summoner2Id")]
    spell2: u32,
    perks: Perks,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Perks {
    stat_perks: Shards,
    styles: Vec<Style>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Shards {
    offense: u32,
    flex: u32,
    defense: u32,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Style {
    style: u32,
    selections: Vec<Rune>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Rune {
    perk: u32,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Team {
    bans: Vec<Ban>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Ban {
    champion_id: i32,
}

/// "16.24.1" and "16.24.735.1234" are both 16.24.
fn patch(v: &str) -> String {
    v.split('.').take(2).collect::<Vec<_>>().join(".")
}

impl Tiers {
    /// One for each group. The first one has its name from the time when only Master and up was counted.
    fn file(group: usize) -> std::path::PathBuf {
        folder().join(if group == 3 { "tiers.json".into() } else { format!("tiers-{}.json", RANKS[group].0) })
    }
    fn load(group: usize) -> Tiers {
        std::fs::read(Self::file(group)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    /// Without the list of matches, which only the counting needs.
    fn shown(&self) -> Arc<Tiers> {
        Arc::new(Tiers { patch: self.patch.clone(), region: self.region.clone(), matches: self.matches, rank: self.rank.clone(), counts: self.counts.iter().filter(|c| c.games >= 5).map(|c| Count { champ: c.champ, role: c.role, games: c.games, wins: c.wins, items: top(&c.items, 24), runes: top(&c.runes, 4), shards: top(&c.shards, 1), spells: top(&c.spells, 3), foes: top(&c.foes, 30) }).collect(), bans: self.bans.clone(), seen: HashSet::new() })
    }
    fn save(&self, group: usize) {
        let _ = std::fs::write(Self::file(group), serde_json::to_vec(self).unwrap_or_default());
    }
    fn add(&mut self, i: &Info) {
        if i.game_duration < 300 {
            return;
        }
        self.matches += 1;
        for p in &i.participants {
            let Some(role) = ROLES.iter().position(|r| *r == p.team_position) else { continue };
            let role = role as u8;
            let at = self.counts.iter().position(|c| (c.champ, c.role) == (p.champion_id, role)).unwrap_or_else(|| {
                self.counts.push(Count { champ: p.champion_id, role, ..Default::default() });
                self.counts.len() - 1
            });
            let foe = i.participants.iter().find(|o| o.team_position == p.team_position && o.win != p.win).map(|o| o.champion_id);
            let c = &mut self.counts[at];
            c.games += 1;
            c.wins += p.win as u32;
            for item in [p.item0, p.item1, p.item2, p.item3, p.item4, p.item5].into_iter().filter(|i| *i > 0).collect::<HashSet<_>>() {
                note(&mut c.items, item, p.win);
            }
            if let [a, b, ..] = &p.perks.styles[..] {
                if a.selections.len() == 4 && b.selections.len() == 2 {
                    let all: Vec<String> = [a.style, b.style].into_iter().chain(a.selections.iter().chain(&b.selections).map(|r| r.perk)).map(|n| n.to_string()).collect();
                    note(&mut c.runes, all.join(","), p.win);
                    let s = &p.perks.stat_perks;
                    note(&mut c.shards, format!("{},{},{}", s.offense, s.flex, s.defense), p.win);
                }
            }
            if p.spell1 > 0 && p.spell2 > 0 {
                note(&mut c.spells, format!("{},{}", p.spell1.min(p.spell2), p.spell1.max(p.spell2)), p.win);
            }
            if let Some(f) = foe {
                note(&mut c.foes, f, p.win);
            }
            // What nobody else did is thrown away before it piles up.
            if c.items.len() > 80 {
                c.items.retain(|_, r| r.0 > 1);
            }
            if c.runes.len() > 80 {
                c.runes.retain(|_, r| r.0 > 1);
            }
        }
        // Both teams may ban the same champion; that is one game without it.
        let bans: HashSet<i32> = i.teams.iter().flat_map(|t| &t.bans).map(|b| b.champion_id).filter(|b| *b > 0).collect();
        for b in bans {
            *self.bans.entry(b).or_default() += 1;
        }
    }
    /// "Emerald+"
    pub fn ranks(&self) -> &'static str {
        RANKS.iter().find(|r| r.0 == self.rank).unwrap_or(&RANKS[3]).1
    }
    pub fn count(&self, champ: i32, role: u8) -> Option<&Count> {
        self.counts.iter().find(|c| c.champ == champ && c.role == role)
    }
    /// Where a champion is played, most common first.
    pub fn roles(&self, champ: i32) -> Vec<u8> {
        let mut v: Vec<&Count> = self.counts.iter().filter(|c| c.champ == champ).collect();
        v.sort_by_key(|c| std::cmp::Reverse(c.games));
        let most = v.first().map_or(0, |c| c.games);
        v.into_iter().filter(|c| c.games * 20 >= most).map(|c| c.role).collect()
    }
    /// Who of a team plays where: for every role the number of the player. From where the champions are
    /// usually played, and who brought Smite. Nothing while too little is known.
    pub fn places(&self, team: &[(i32, bool)]) -> Option<[usize; 5]> {
        if team.len() != 5 || self.matches < 50 {
            return None;
        }
        let fits = |who: usize, role: usize| {
            let (champ, smite) = team[who];
            let all: u32 = self.counts.iter().filter(|c| c.champ == champ).map(|c| c.games).sum();
            let here = self.counts.iter().find(|c| c.champ == champ && c.role as usize == role).map_or(0, |c| c.games);
            ((here as f32 + 0.5) / (all as f32 + 2.5)).ln() + if (role == 1) == smite { 0.0 } else { -6.0 }
        };
        let mut best = (f32::MIN, [0; 5]);
        let mut now = [0, 1, 2, 3, 4];
        fn all(at: usize, now: &mut [usize; 5], look: &mut dyn FnMut(&[usize; 5])) {
            if at == 5 {
                return look(now);
            }
            for i in at..5 {
                now.swap(at, i);
                all(at + 1, now, look);
                now.swap(at, i);
            }
        }
        all(0, &mut now, &mut |n| {
            let sum: f32 = (0..5).map(|r| fits(n[r], r)).sum();
            if sum > best.0 {
                best = (sum, *n);
            }
        });
        Some(best.1)
    }
    /// The roles somebody would expect a champion in: at least a tenth of its games. Most common first.
    pub fn common(&self, champ: i32) -> Vec<&Count> {
        let mut v: Vec<&Count> = self.counts.iter().filter(|c| c.champ == champ).collect();
        let all: u32 = v.iter().map(|c| c.games).sum();
        v.retain(|c| c.games * 10 >= all);
        v.sort_by_key(|c| std::cmp::Reverse(c.games));
        v
    }
    pub fn ban(&self, champ: i32) -> f32 {
        *self.bans.get(&champ).unwrap_or(&0) as f32 / self.matches.max(1) as f32
    }
    /// Best first. `role` 5 is all of them.
    pub fn list(&self, role: u8) -> Vec<Row> {
        let all = self.matches.max(1) as f32;
        let mut v: Vec<(f32, Row)> = self
            .counts
            .iter()
            .filter(|c| (role == 5 || c.role == role) && c.games >= FEW)
            .map(|c| {
                let s = fair((c.games, c.wins), 100.0);
                let tier = match s {
                    s if s >= 0.525 => 'S',
                    s if s >= 0.51 => 'A',
                    s if s >= 0.495 => 'B',
                    s if s >= 0.48 => 'C',
                    _ => 'D',
                };
                (s, Row { champ: c.champ, role: c.role, games: c.games, win: c.wins as f32 / c.games as f32, pick: c.games as f32 / all, ban: *self.bans.get(&c.champ).unwrap_or(&0) as f32 / all, tier })
            })
            .collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.games.cmp(&a.1.games)));
        v.into_iter().map(|r| r.1).take(100).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    NoKey,
    Off,
    NoRegion,
    /// Counted by somebody else in the group.
    Shared,
    BadInvite,
    /// A key was just pasted.
    Checking,
    Working,
    /// Riot said to slow down, or nobody answered.
    Waiting,
    BadKey,
    /// Nothing new for now.
    Done,
}

// ---------- the key ----------

/// What Riot's keys look like. It also keeps anything odd out of the header.
pub fn is_key(s: &str) -> bool {
    s.strip_prefix("RGAPI-").is_some_and(|r| (8..80).contains(&r.len()) && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}
fn sealed(data: &[u8], open: bool) -> Option<Vec<u8>> {
    let given = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as _ };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if open {
            CryptUnprotectData(&given, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        } else {
            CryptProtectData(&given, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}
/// Kept so that only this Windows account can read it.
pub fn load_key() -> Option<String> {
    unseal("key.bin").filter(|k| is_key(k))
}
pub fn save_key(k: Option<&str>) {
    seal("key.bin", k);
}
pub fn load_relay() -> Option<Relay> {
    Relay::read(&unseal("invite.bin")?)
}
pub fn save_invite(link: Option<&str>) {
    seal("invite.bin", link);
}
fn unseal(file: &str) -> Option<String> {
    String::from_utf8(sealed(&std::fs::read(folder().join(file)).ok()?, true)?).ok()
}
fn seal(file: &str, s: Option<&str>) {
    let file = folder().join(file);
    match s.and_then(|s| sealed(s.as_bytes(), false)) {
        Some(b) => drop(std::fs::write(file, b)),
        None => drop(std::fs::remove_file(file)),
    }
}

// ---------- gathering ----------

pub struct Orders {
    pub key: Mutex<Option<String>>,
    pub relay: Mutex<Option<Relay>>,
    pub on: Mutex<bool>,
    /// Which of `RANKS` to show.
    pub rank: AtomicUsize,
    /// Pool match histories with the group.
    pub share: std::sync::atomic::AtomicBool,
    /// Goes up with every paste, so that the same key gets another chance.
    pub pasted: AtomicU32,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct League {
    entries: Vec<Entry>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Entry {
    puuid: String,
    inactive: bool,
}

/// Runs for ever on a thread of its own.
pub fn gather(orders: Arc<Orders>, names: Arc<RwLock<Arc<Names>>>, tell: impl Fn(Option<Arc<Tiers>>, State)) {
    // Only for those who count themselves.
    let mut own: Option<Own> = None;
    let mut last = None;
    // The ranks on screen, if they are from here.
    let mut shown = None;
    // The paste that Riot took.
    let mut good = None;
    // The paste that was turned down.
    let mut bad = None;
    macro_rules! say {
        ($s:expr) => {{
            let s = $s;
            if last != Some(s) {
                last = Some(s);
                tell(None, s);
            }
        }};
    }
    let nap = |s| std::thread::sleep(Duration::from_secs(s));
    let mut place = String::new();
    loop {
        let paste = orders.pasted.load(Ordering::Relaxed);
        let key = orders.key.lock().unwrap().clone();
        let relay = orders.relay.lock().unwrap().clone();
        let rank = orders.rank.load(Ordering::Relaxed).min(3);
        if let Some(r) = relay {
            // The relay counts for the group.
            (own, shown) = (None, None);
            let still = || orders.pasted.load(Ordering::Relaxed) == paste && orders.rank.load(Ordering::Relaxed).min(3) == rank;
            let name = RANKS[rank].0;
            let got = r.host().and_then(|h| h.json::<Tiers>(&format!("/tiers?rank={name}")));
            if !still() {
                continue;
            }
            let secs = match got {
                Ok(got) => {
                    tell(Some(Arc::new(got)), State::Shared);
                    last = Some(State::Shared);
                    600
                }
                Err(Fail::Status(404)) => {
                    // Not enough of these yet. Another group's list must not stay up in their name.
                    tell(Some(Arc::new(Tiers { rank: name.into(), ..Default::default() })), State::Shared);
                    last = Some(State::Shared);
                    60
                }
                Err(e) => {
                    say!(match e {
                        Fail::Status(401) => State::BadInvite,
                        _ => State::Waiting,
                    });
                    60
                }
            };
            for _ in 0..secs {
                for _ in 0..5 {
                    if still() {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                }
            }
            continue;
        }
        let own = own.get_or_insert_with(Own::load);
        if shown != Some(rank) {
            shown = Some(rank);
            let s = last.filter(|s| *s != State::Shared).unwrap_or(State::Off);
            last = Some(s);
            tell(Some(own.above(rank)), s);
        }
        let Some(key) = key else {
            say!(State::NoKey);
            nap(2);
            continue;
        };
        if bad == Some(paste) {
            say!(State::BadKey);
            nap(2);
            continue;
        }
        if !*orders.on.lock().unwrap() {
            say!(State::Off);
            nap(2);
            continue;
        }
        let now = patch(&names.read().unwrap().version);
        if place.is_empty() {
            place = region().or_else(|| own.groups.iter().map(|g| &g.region).find(|r| !r.is_empty()).cloned()).unwrap_or_default();
        }
        let Some((near, far)) = servers(&place).filter(|_| !now.is_empty()) else {
            place.clear();
            say!(State::NoRegion);
            nap(10);
            continue;
        };
        if own.turn_page(&now, &place) {
            tell(Some(own.above(rank)), State::Checking);
        }
        say!(if good == Some(paste) { State::Working } else { State::Checking });
        let wanted = || orders.pasted.load(Ordering::Relaxed) == paste && orders.rank.load(Ordering::Relaxed).min(3) == rank && *orders.on.lock().unwrap();
        let done = round(own, rank, near, far, &Access::Key(key), &wanted, &mut |o| {
            good = Some(paste);
            tell(Some(o.above(rank)), State::Working);
        });
        own.save();
        if matches!(done, Err(Fail::Status(401 | 403))) {
            (bad, good) = (Some(paste), None);
            say!(State::BadKey);
            continue;
        }
        if wanted() {
            tell(Some(own.above(rank)), State::Working);
            last = Some(State::Working);
        }
        last_nap(done, &mut |s| say!(s), &wanted);
    }
}
fn last_nap(done: Result<(), Fail>, say: &mut impl FnMut(State), wanted: &impl Fn() -> bool) {
    let (state, secs) = match done {
        Err(_) => (State::Waiting, 120),
        Ok(()) => (State::Done, 900),
    };
    if wanted() {
        say(state);
    }
    for _ in 0..secs {
        if !wanted() {
            return;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// The divisions a group's players are taken from. Master and up come as whole leagues instead.
const SEEDS: [&[(&str, &str)]; 3] = [&[("EMERALD", "I"), ("EMERALD", "II"), ("EMERALD", "III"), ("EMERALD", "IV")], &[("DIAMOND", "III"), ("DIAMOND", "IV")], &[("DIAMOND", "I"), ("DIAMOND", "II")]];
/// How often each group gets its turn.
const WEIGHT: [u32; 4] = [4, 2, 2, 2];
/// Players taken from one page of a division, so that every division gets its share early.
const SAMPLE: usize = 40;

/// Whom to ask next in one group.
#[derive(Default)]
struct Line {
    players: VecDeque<String>,
    seed: usize,
    page: u32,
    asked: u32,
    done: bool,
}
/// What this app counts with its user's own key. A match belongs to the group of the player it was found through.
struct Own {
    groups: [Tiers; 4],
    lines: [Line; 4],
}
impl Own {
    fn load() -> Own {
        Own { groups: std::array::from_fn(Tiers::load), lines: Default::default() }
    }
    fn save(&self) {
        for (i, g) in self.groups.iter().enumerate() {
            g.save(i);
        }
    }
    /// Start over with a new patch or region.
    fn turn_page(&mut self, patch: &str, region: &str) -> bool {
        let mut turned = false;
        for (g, l) in self.groups.iter_mut().zip(&mut self.lines) {
            if g.patch != patch || g.region != region {
                *g = Tiers { patch: patch.into(), region: region.into(), ..Default::default() };
                *l = Line::default();
                turned = true;
            }
        }
        turned
    }
    /// A group and everything above it, as one list.
    fn above(&self, rank: usize) -> Arc<Tiers> {
        // Right after a new patch, some may still be from the old one.
        let Some(lead) = self.groups.iter().max_by_key(|g| g.matches) else { return Default::default() };
        let mut all = Tiers { patch: lead.patch.clone(), region: lead.region.clone(), rank: RANKS[rank].0.into(), ..Default::default() };
        let mut at: HashMap<(i32, u8), usize> = HashMap::new();
        for g in self.groups[rank..].iter().filter(|g| g.patch == lead.patch && g.region == lead.region) {
            all.matches += g.matches;
            for (c, n) in &g.bans {
                *all.bans.entry(*c).or_default() += n;
            }
            for c in &g.counts {
                let i = *at.entry((c.champ, c.role)).or_insert_with(|| {
                    all.counts.push(Count { champ: c.champ, role: c.role, ..Default::default() });
                    all.counts.len() - 1
                });
                let a = &mut all.counts[i];
                a.games += c.games;
                a.wins += c.wins;
                pour(&mut a.items, &c.items);
                pour(&mut a.runes, &c.runes);
                pour(&mut a.shards, &c.shards);
                pour(&mut a.spells, &c.spells);
                pour(&mut a.foes, &c.foes);
            }
        }
        all.shown()
    }
    /// Whose turn it is among the groups that are looked at.
    fn due(&self, rank: usize) -> Option<usize> {
        (rank..4).filter(|i| !self.lines[*i].done).min_by_key(|i| self.lines[*i].asked * 4 / WEIGHT[*i])
    }
}
fn pour<K: std::hash::Hash + Eq + Clone>(into: &mut HashMap<K, Record>, from: &HashMap<K, Record>) {
    for (k, r) in from {
        let a = into.entry(k.clone()).or_default();
        *a = (a.0 + r.0, a.1 + r.1);
    }
}
fn refill(l: &mut Line, group: usize, near: &Server, wanted: &impl Fn() -> bool) -> Result<(), Fail> {
    let Some(seeds) = SEEDS.get(group) else {
        // Everybody at once, the best first.
        if l.asked > 0 {
            l.done = true;
            return Ok(());
        }
        for league in ["challenger", "grandmaster", "master"] {
            let got: League = near.json(&format!("/lol/league/v4/{league}leagues/by-queue/RANKED_SOLO_5x5"), wanted)?;
            l.players.extend(got.entries.into_iter().map(|e| e.puuid).filter(|p| !p.is_empty()));
        }
        l.done = l.players.is_empty();
        return Ok(());
    };
    let (tier, division) = seeds[l.seed];
    let got: Vec<Entry> = near.json(&format!("/lol/league/v4/entries/RANKED_SOLO_5x5/{tier}/{division}?page={}", l.page + 1), wanted)?;
    let end = got.is_empty();
    let some: Vec<String> = got.into_iter().filter(|e| !e.inactive && !e.puuid.is_empty()).map(|e| e.puuid).collect();
    let step = (some.len() / SAMPLE).max(1);
    l.players.extend(some.into_iter().step_by(step).take(SAMPLE));
    l.seed += 1;
    if l.seed == seeds.len() {
        (l.seed, l.page) = (0, l.page + 1);
        l.done = end;
    }
    Ok(())
}
/// Asks one player after the other, until everybody had a turn or something else is wanted.
fn round(own: &mut Own, rank: usize, near: &str, far: &str, by: &Access, wanted: &impl Fn() -> bool, tell: &mut impl FnMut(&Own)) -> Result<(), Fail> {
    let (near, far) = (Server::new(near, by, BACKGROUND)?, Server::new(far, by, BACKGROUND)?);
    let mut good = false;
    while let Some(i) = own.due(rank) {
        if !wanted() {
            return Ok(());
        }
        let Some(p) = own.lines[i].players.pop_front() else {
            refill(&mut own.lines[i], i, &near, wanted)?;
            if !std::mem::replace(&mut good, true) {
                // The key is good.
                tell(own);
            }
            continue;
        };
        own.lines[i].asked += 1;
        let ids: Vec<String> = far.json(&format!("/lol/match/v5/matches/by-puuid/{}/ids?queue=420&start=0&count=10", crate::http::encode(&p)), wanted)?;
        for id in ids {
            if !wanted() {
                return Ok(());
            }
            if own.groups.iter().any(|g| g.seen.contains(&id)) {
                continue;
            }
            let g: Game = match far.json(&format!("/lol/match/v5/matches/{}", crate::http::encode(&id)), wanted) {
                Err(Fail::Status(404 | 0)) => continue,
                g => g?,
            };
            let t = &mut own.groups[i];
            // Newest first, so everything after this one is older still.
            if patch(&g.info.game_version) != t.patch {
                break;
            }
            t.seen.insert(id);
            t.add(&g.info);
            let n = t.matches;
            if n % 50 == 0 {
                t.save(i);
            }
            if n % 10 == 0 {
                tell(own);
            }
        }
    }
    own.lines = Default::default();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Host;
    fn game(win: bool, bans: &str) -> Info {
        serde_json::from_str(&format!(r#"{{"gameVersion":"16.24.700.1","gameDuration":1500,"participants":[{{"championId":1,"teamPosition":"TOP","win":{win}}},{{"championId":2,"teamPosition":"TOP","win":{}}},{{"championId":3,"teamPosition":"","win":true}}],"teams":[{{"bans":[{bans}]}},{{"bans":[{bans}]}}]}}"#, !win)).unwrap()
    }
    #[test]
    fn games_are_counted() {
        let mut t = Tiers::default();
        (0..200).for_each(|i| t.add(&game(i % 4 != 0, r#"{"championId":9},{"championId":-1}"#)));
        t.bans.insert(1, 50);
        let l = t.list(0);
        assert_eq!(l.iter().map(|r| (r.champ, r.tier)).collect::<Vec<_>>(), [(1, 'S'), (2, 'D')]);
        assert_eq!((l[0].win, l[0].pick, l[0].ban), (0.75, 1.0, 0.25));
        assert_eq!((t.bans[&9], t.matches), (200, 200));
        assert!(t.list(1).is_empty() && t.list(5).len() == 2);
    }
    #[test]
    fn a_list_says_which_ranks_it_is_of() {
        let read = |s: &str| serde_json::from_str::<Tiers>(s).unwrap().ranks();
        assert_eq!(read(r#"{"patch":"16.24","region":"NA","rank":"diamond4","matches":0,"seen":[],"bans":{"157":2},"counts":[]}"#), "Diamond 4+");
        assert_eq!(read(r#"{"patch":"16.24","region":"NA","matches":0,"seen":[],"bans":{},"counts":[]}"#), "Master+");
    }
    #[test]
    fn a_list_is_a_group_and_all_above() {
        let mut own = Own { groups: Default::default(), lines: Default::default() };
        assert!(own.turn_page("16.24", "NA") && !own.turn_page("16.24", "NA"));
        for (i, n) in [40, 30, 20, 10].into_iter().enumerate() {
            (0..n).for_each(|_| own.groups[i].add(&game(true, r#"{"championId":9}"#)));
        }
        for (rank, n) in [100, 60, 30, 10].into_iter().enumerate() {
            let t = own.above(rank);
            assert_eq!((t.matches, t.bans[&9], t.count(1, 0).map(|c| (c.games, c.wins, c.foes[&2])), t.count(2, 0).map(|c| c.wins)), (n, n, Some((n, n, (n, n))), Some(0)));
            assert_eq!((t.rank.as_str(), t.patch.as_str(), t.counts.len()), (RANKS[rank].0, "16.24", 2));
        }
        // What is left from an old patch is not mixed in.
        own.groups[3].patch = "16.23".into();
        assert_eq!(own.above(0).matches, 90);
    }
    #[test]
    fn groups_take_turns_and_only_wanted_ones() {
        let mut own = Own { groups: Default::default(), lines: Default::default() };
        let mut turns = [0; 4];
        for _ in 0..100 {
            let i = own.due(0).unwrap();
            own.lines[i].asked += 1;
            turns[i] += 1;
        }
        assert_eq!(turns, [40, 20, 20, 20]);
        assert_eq!(own.due(3), Some(3));
        own.lines[3].done = true;
        assert_eq!(own.due(3), None);
    }
    #[test]
    fn a_team_finds_its_places() {
        let mut t = Tiers { matches: 100, ..Default::default() };
        // Champion 10 is a top laner that is also played mid; 12 a mid laner through and through.
        for (champ, role, games) in [(10, 0, 60), (10, 2, 40), (11, 1, 50), (12, 2, 80), (13, 3, 90), (14, 4, 70)] {
            t.counts.push(Count { champ, role, games, ..Default::default() });
        }
        assert_eq!(t.places(&[(14, false), (12, false), (10, false), (13, false), (11, true)]), Some([2, 4, 1, 3, 0]));
        // Smite counts for more than habit, and somebody never seen takes what is left.
        assert_eq!(t.places(&[(12, true), (99, false), (10, false), (13, false), (14, false)]), Some([2, 0, 1, 3, 4]));
        assert_eq!(t.places(&[(12, true)]), None);
        assert_eq!(Tiers::default().places(&[(1, false); 5]), None);
    }
    #[test]
    fn common_roles_leave_out_the_odd_game() {
        let mut t = Tiers::default();
        for (role, games) in [(0, 5), (2, 100), (4, 30)] {
            t.counts.push(Count { champ: 7, role, games, ..Default::default() });
        }
        assert_eq!(t.common(7).iter().map(|c| c.role).collect::<Vec<_>>(), [2, 4]);
        assert!(t.common(8).is_empty());
    }
    #[test]
    fn few_games_prove_little() {
        let mut t = Tiers::default();
        (0..FEW - 1).for_each(|_| t.add(&game(true, "")));
        assert!(t.list(5).is_empty());
        t.add(&game(true, ""));
        assert!(t.list(5)[0].win == 1.0);
        t.add(&Info { game_duration: 100, ..Default::default() });
        assert_eq!(t.matches, FEW);
    }
    #[test]
    fn keys_and_patches() {
        assert!(is_key("RGAPI-0a1b2c3d-1111-2222-3333-444455556666"));
        assert!(!is_key("RGAPI-abc\r\nX: y-0000000") && !is_key("hello") && !is_key("RGAPI-"));
        assert_eq!((patch("16.24.1"), patch("16.24.735.1")), ("16.24".into(), "16.24".into()));
    }
    #[test]
    fn a_sealed_key_opens_again() {
        let s = sealed(b"secret", false).unwrap();
        assert_ne!(s, b"secret");
        assert_eq!(sealed(&s, true).unwrap(), b"secret");
    }
    /// What Riot says to the saved key. Prints statuses only:
    /// cargo test real_riot -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_riot() {
        let key = load_key().expect("no key saved");
        let shape: String = key.chars().map(|c| if c == '-' { '-' } else if c.is_ascii_digit() || ('a'..='f').contains(&c) { 'x' } else { '?' }).collect();
        println!("key: {} characters, shape after the prefix {}", key.len(), &shape[6..]);
        println!("made-up key:");
        let _ = Host::riot("na1.api.riotgames.com", "RGAPI-00000000-1111-2222-3333-444455556666").unwrap().get("/lol/status/v4/platform-data");
        println!("no key:");
        let _ = Host::remote("na1.api.riotgames.com").unwrap().get("/lol/status/v4/platform-data");
        let place = region().or_else(|| Some(Tiers::load(3).region)).unwrap();
        println!("region {place:?}, servers {:?}", servers(&place));
        let (near, far) = servers(&place).unwrap();
        let ask = |host: &str, path: &str| {
            let r = Host::riot(&format!("{host}.api.riotgames.com"), &key).unwrap().get(path);
            println!("{host} {} -> {:?}", path.split('?').next().unwrap().chars().take(48).collect::<String>(), r.as_ref().map(|b| b.len()));
            r.ok()
        };
        ask(near, "/lol/status/v4/platform-data");
        let mut who = String::new();
        for l in ["challenger", "grandmaster", "master"] {
            if let Some(b) = ask(near, &format!("/lol/league/v4/{l}leagues/by-queue/RANKED_SOLO_5x5")) {
                let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
                println!("  entries {}, first has {:?}", v["entries"].as_array().map_or(0, |e| e.len()), v["entries"][0].as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()));
                println!("  our reading: {:?}", serde_json::from_slice::<League>(&b).map(|l| l.entries.len()).map_err(|e| e.to_string()));
                who = v["entries"][0]["puuid"].as_str().unwrap_or(&who).to_string();
            }
        }
        if let Some(b) = ask(far, &format!("/lol/match/v5/matches/by-puuid/{who}/ids?queue=420&start=0&count=20")) {
            let ids: Vec<String> = serde_json::from_slice(&b).unwrap();
            println!("  ids {}", ids.len());
            if let Some(b) = ids.first().and_then(|i| ask(far, &format!("/lol/match/v5/matches/{i}"))) {
                println!("  our reading: {:?}", serde_json::from_slice::<Game>(&b).map(|g| (g.info.game_version, g.info.participants.len())).map_err(|e| e.to_string()));
            }
        }
        ask(near, &format!("/lol/spectator/v5/active-games/by-summoner/{who}"));
    }
}
