//! What is going on in the running game, from the Live Client Data API that the game serves on
//! this computer. Only things the scoreboard and the announcer already told the player are used.
//! Enemy ultimates and summoner spells are left out on purpose: Riot does not allow tracking them.
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Item {
    #[serde(rename = "itemID")]
    pub id: u32,
    pub count: u32,
    pub price: u32,
}
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Scores {
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub creep_score: u32,
}
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Player {
    pub champion_name: String,
    pub raw_champion_name: String,
    pub riot_id: String,
    pub riot_id_game_name: String,
    pub summoner_name: String,
    pub team: String,
    pub position: String,
    pub level: u32,
    pub items: Vec<Item>,
    pub scores: Scores,
}
impl Player {
    /// The name Data Dragon knows the champion by.
    pub fn champ_key(&self) -> &str {
        self.raw_champion_name.rsplit('_').next().unwrap_or("")
    }
    /// The same person, however the name is written: with or without the tag, in another case,
    /// or with the invisible signs that Riot sometimes puts around names.
    fn like(&self, name: &str) -> bool {
        let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric() || *c == '#').flat_map(|c| c.to_lowercase()).collect::<String>();
        let (want, id) = (plain(name), plain(&self.riot_id));
        let short = want.split('#').next().unwrap_or("");
        !short.is_empty() && (want == id || [&self.riot_id_game_name, &self.summoner_name].iter().any(|n| plain(n) == want || plain(n) == short))
    }
    fn is(&self, name: &str) -> bool {
        !name.is_empty() && [&self.riot_id, &self.riot_id_game_name, &self.summoner_name].iter().any(|n| *n == name)
    }
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct Event {
    pub event_name: String,
    pub event_time: f64,
    pub killer_name: String,
    pub dragon_type: String,
    pub inhib_killed: String,
    pub inhib_respawned: String,
    pub assisters: Vec<String>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct Events {
    pub events: Vec<Event>,
}
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Stats {
    pub game_mode: String,
    pub game_time: f64,
    pub map_number: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum When {
    /// Game time at which it appears.
    At(f64),
    Up,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum What {
    Dragon,
    Elder,
    Grubs,
    Herald,
    Baron,
    /// Theirs is down: super minions for us.
    EnemyInhib,
    OurInhib,
}
impl What {
    pub fn name(self) -> &'static str {
        match self {
            What::Dragon => "Dragon",
            What::Elder => "Elder",
            What::Grubs => "Grubs",
            What::Herald => "Herald",
            What::Baron => "Baron",
            What::EnemyInhib => "Enemy inhib",
            What::OurInhib => "Our inhib",
        }
    }
    /// How long it is away, for the ring.
    pub fn cycle(self) -> f64 {
        match self {
            What::Dragon | What::EnemyInhib | What::OurInhib => 300.0,
            What::Elder | What::Baron => 360.0,
            What::Grubs => 480.0,
            What::Herald => 900.0,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timer {
    pub what: What,
    pub when: When,
}

// Summoner's Rift, season 2026.
const DRAGON_FIRST: f64 = 300.0;
const DRAGON_AGAIN: f64 = 300.0;
const ELDER_AGAIN: f64 = 360.0;
const GRUBS: (f64, f64) = (480.0, 885.0);
const HERALD: (f64, f64) = (900.0, 1185.0);
const BARON_FIRST: f64 = 1200.0;
const BARON_AGAIN: f64 = 360.0;
const INHIB_AGAIN: f64 = 300.0;

/// Every objective worth a place on the strip at `now`. `team_of` finds a player's side.
pub fn timers(events: &[Event], now: f64, my_team: &str, team_of: impl Fn(&str) -> Option<String>) -> Vec<Timer> {
    let up = |t: f64| if now >= t { When::Up } else { When::At(t) };
    let last = |n: &str| events.iter().rev().find(|e| e.event_name == n).map(|e| e.event_time);
    let mut out = vec![];

    let mut drakes: HashMap<String, u32> = HashMap::new();
    let mut dragon = (What::Dragon, DRAGON_FIRST);
    for e in events.iter().filter(|e| e.event_name == "DragonKill") {
        if e.dragon_type != "Elder" {
            if let Some(t) = std::iter::once(&e.killer_name).chain(&e.assisters).find_map(|n| team_of(n)) {
                *drakes.entry(t).or_default() += 1;
            }
        }
        let elder = e.dragon_type == "Elder" || drakes.values().any(|n| *n >= 4);
        dragon = if elder { (What::Elder, e.event_time + ELDER_AGAIN) } else { (What::Dragon, e.event_time + DRAGON_AGAIN) };
    }
    out.push(Timer { what: dragon.0, when: up(dragon.1) });

    let grubs = events.iter().filter(|e| e.event_name == "HordeKill").count();
    if now < GRUBS.1 && grubs < 3 {
        out.push(Timer { what: What::Grubs, when: up(GRUBS.0) });
    } else if now < HERALD.1 && last("HeraldKill").is_none() {
        out.push(Timer { what: What::Herald, when: up(HERALD.0) });
    }

    // Before ten minutes nobody plans for Baron.
    if now >= 600.0 {
        out.push(Timer { what: What::Baron, when: up(last("BaronKill").map_or(BARON_FIRST, |t| t + BARON_AGAIN)) });
    }

    let mut inhibs: HashMap<&str, f64> = HashMap::new();
    for e in events {
        match e.event_name.as_str() {
            "InhibKilled" => drop(inhibs.insert(&e.inhib_killed, e.event_time + INHIB_AGAIN)),
            "InhibRespawned" => drop(inhibs.remove(e.inhib_respawned.as_str())),
            _ => {}
        }
    }
    // Per side, the one that is back first.
    for (what, ours) in [(What::EnemyInhib, false), (What::OurInhib, true)] {
        let first = inhibs.iter().filter(|(n, t)| **t > now && (n.contains("_T1") == (my_team == "ORDER")) == ours).map(|(_, t)| *t).reduce(f64::min);
        out.extend(first.map(|t| Timer { what, when: When::At(t) }));
    }
    out
}

/// One player as the interface needs them.
#[derive(Clone, Debug, PartialEq)]
pub struct Seat {
    pub name: String,
    pub champ: String,
    pub champ_name: String,
    pub level: u32,
    pub kda: (u32, u32, u32),
    pub cs: u32,
    /// What the items they carry cost.
    pub gold: u32,
    pub items: Vec<u32>,
    pub me: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    pub time: f64,
    pub mode: String,
    /// Ours and theirs, sorted so that opponents share an index when the game tells the lanes.
    pub ours: Vec<Seat>,
    pub theirs: Vec<Seat>,
    pub lanes: bool,
    /// Our team is the one on the right of the scoreboard.
    pub right: bool,
    pub timers: Vec<Timer>,
    pub cs_per_min: f32,
}
impl Game {
    /// The gold difference of every row of the scoreboard. The game lists the players in the order of
    /// its scoreboard, so this also holds where nobody has a lane. Nothing if a row would have no opponent.
    pub fn rows(&self) -> Vec<i64> {
        if self.ours.len() != self.theirs.len() || self.ours.len() > 5 {
            return vec![];
        }
        self.ours.iter().zip(&self.theirs).map(|(a, b)| a.gold as i64 - b.gold as i64).collect()
    }
    pub fn gold(&self) -> (u32, u32) {
        let sum = |s: &[Seat]| s.iter().map(|p| p.gold).sum();
        (sum(&self.ours), sum(&self.theirs))
    }
}

const LANES: [&str; 5] = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];
pub const LANE_NAMES: [&str; 5] = ["Top", "Jungle", "Mid", "Bot", "Support"];

pub fn build(players: &[Player], events: &[Event], stats: &Stats, me: &str, price: impl Fn(u32) -> Option<u32>) -> Option<Game> {
    let mine = players.iter().find(|p| p.is(me)).or_else(|| players.iter().find(|p| p.like(me))).or(players.first())?;
    let seat = |p: &Player| Seat {
        name: if p.riot_id.is_empty() { p.summoner_name.clone() } else { p.riot_id.clone() },
        champ: p.champ_key().to_string(),
        champ_name: p.champion_name.clone(),
        level: p.level,
        kda: (p.scores.kills, p.scores.deaths, p.scores.assists),
        cs: p.scores.creep_score,
        // The game only reports what combining the parts costs, so the full price comes first.
        gold: p.items.iter().map(|i| price(i.id).unwrap_or(i.price) * i.count.max(1)).sum(),
        items: p.items.iter().map(|i| i.id).collect(),
        me: std::ptr::eq(p, mine),
    };
    let side = |ours: bool| {
        let mut v: Vec<&Player> = players.iter().filter(|p| (p.team == mine.team) == ours).collect();
        v.sort_by_key(|p| LANES.iter().position(|l| *l == p.position).unwrap_or(9));
        v
    };
    let (ours, theirs) = (side(true), side(false));
    let full = |v: &[&Player]| v.len() == 5 && v.iter().zip(LANES).all(|(p, l)| p.position == l);
    let team_of = |n: &str| players.iter().find(|p| p.is(n)).map(|p| p.team.clone());
    let classic = stats.map_number == 11 && stats.game_mode == "CLASSIC";
    Some(Game {
        time: stats.game_time,
        mode: stats.game_mode.clone(),
        right: mine.team == "CHAOS",
        lanes: full(&ours) && full(&theirs),
        timers: if classic { timers(events, stats.game_time, &mine.team, team_of) } else { vec![] },
        cs_per_min: if stats.game_time > 60.0 { mine.scores.creep_score as f32 / (stats.game_time / 60.0) as f32 } else { 0.0 },
        ours: ours.into_iter().map(seat).collect(),
        theirs: theirs.into_iter().map(seat).collect(),
    })
}

/// Whether the player is found among the others by this name.
pub fn knows(players: &[Player], me: &str) -> bool {
    players.iter().any(|p| p.is(me) || p.like(me))
}

/// A made-up game, for placing the overlay without playing.
pub fn sample(time: f64) -> Game {
    let seat = |c: &str, lvl, kda, cs, gold, me| Seat { name: format!("{c}#DEMO"), champ: c.into(), champ_name: c.into(), level: lvl, kda, cs, gold, items: vec![], me };
    let at = |what, t: f64| Timer { what, when: if time >= t { When::Up } else { When::At(t) } };
    Game {
        time,
        mode: "CLASSIC".into(),
        ours: vec![seat("Garen", 13, (3, 2, 4), 168, 7900, false), seat("LeeSin", 12, (5, 3, 7), 121, 7450, false), seat("Ahri", 13, (6, 1, 5), 182, 9100, true), seat("Jinx", 11, (4, 2, 6), 174, 8350, false), seat("Thresh", 10, (1, 4, 12), 28, 4600, false)],
        theirs: vec![seat("Darius", 13, (4, 3, 2), 171, 8400, false), seat("Vi", 11, (2, 5, 6), 104, 6300, false), seat("Zed", 12, (3, 4, 1), 160, 7700, false), seat("Caitlyn", 12, (3, 3, 3), 191, 8800, false), seat("Lulu", 9, (0, 4, 8), 19, 4150, false)],
        lanes: true,
        right: false,
        timers: vec![at(What::Dragon, 1174.0), at(What::Baron, 1200.0), at(What::EnemyInhib, 1290.0)],
        cs_per_min: 9.9,
    }
}

pub fn clock(s: f64) -> String {
    let s = s.max(0.0).ceil() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}
pub fn thousands(n: i64) -> String {
    if n.abs() >= 1000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}
pub fn signed(n: i64) -> String {
    if n > 0 {
        format!("+{}", thousands(n))
    } else {
        thousands(n).replace('-', "\u{2212}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ev(name: &str, t: f64, killer: &str, kind: &str) -> Event {
        Event { event_name: name.into(), event_time: t, killer_name: killer.into(), dragon_type: kind.into(), ..Default::default() }
    }
    fn team(n: &str) -> Option<String> {
        match n {
            "a" => Some("ORDER".into()),
            "b" => Some("CHAOS".into()),
            _ => None,
        }
    }
    fn when(v: &[Timer], w: What) -> Option<When> {
        v.iter().find(|t| t.what == w).map(|t| t.when)
    }

    #[test]
    fn a_fresh_game_counts_down_to_the_first_spawns() {
        let t = timers(&[], 60.0, "ORDER", team);
        assert_eq!(when(&t, What::Dragon), Some(When::At(300.0)));
        assert_eq!(when(&t, What::Grubs), Some(When::At(480.0)));
        assert_eq!(when(&t, What::Baron), None);
    }
    #[test]
    fn grubs_give_way_to_herald_and_herald_to_nothing() {
        assert_eq!(when(&timers(&[], 500.0, "ORDER", team), What::Grubs), Some(When::Up));
        let three = vec![ev("HordeKill", 490.0, "a", ""); 3];
        let t = timers(&three, 500.0, "ORDER", team);
        assert_eq!((when(&t, What::Grubs), when(&t, What::Herald)), (None, Some(When::At(900.0))));
        assert_eq!(when(&timers(&[], 1190.0, "ORDER", team), What::Herald), None);
        assert_eq!(when(&timers(&[ev("HeraldKill", 910.0, "a", "")], 920.0, "ORDER", team), What::Herald), None);
    }
    #[test]
    fn the_fourth_dragon_of_one_side_brings_the_elder() {
        let mut e: Vec<_> = (0..3).map(|i| ev("DragonKill", 310.0 + 310.0 * i as f64, "a", "Fire")).collect();
        e.push(ev("DragonKill", 1240.0, "b", "Fire"));
        assert_eq!(when(&timers(&e, 1250.0, "ORDER", team), What::Dragon), Some(When::At(1540.0)));
        e.push(ev("DragonKill", 1550.0, "a", "Fire"));
        assert_eq!(when(&timers(&e, 1560.0, "ORDER", team), What::Elder), Some(When::At(1910.0)));
        e.push(ev("DragonKill", 1920.0, "b", "Elder"));
        assert_eq!(when(&timers(&e, 2300.0, "ORDER", team), What::Elder), Some(When::Up));
    }
    #[test]
    fn baron_comes_back_after_six_minutes() {
        assert_eq!(when(&timers(&[ev("BaronKill", 1300.0, "a", "")], 1310.0, "ORDER", team), What::Baron), Some(When::At(1660.0)));
    }
    #[test]
    fn inhibitors_belong_to_the_right_side() {
        let k = |n: &str, t| Event { event_name: "InhibKilled".into(), event_time: t, inhib_killed: n.into(), ..Default::default() };
        let mut e = vec![k("Barracks_T1_L1", 1500.0), k("Barracks_T2_R1", 1510.0)];
        let t = timers(&e, 1520.0, "ORDER", team);
        assert_eq!(when(&t, What::OurInhib), Some(When::At(1800.0)));
        assert_eq!(when(&t, What::EnemyInhib), Some(When::At(1810.0)));
        assert_eq!(when(&timers(&e, 1520.0, "CHAOS", team), What::OurInhib), Some(When::At(1810.0)));
        e.push(Event { event_name: "InhibRespawned".into(), event_time: 1800.0, inhib_respawned: "Barracks_T1_L1".into(), ..Default::default() });
        assert_eq!(when(&timers(&e, 1799.0, "ORDER", team), What::OurInhib), None);
    }
    fn player(name: &str, team: &str, pos: &str, items: Vec<Item>) -> Player {
        Player { riot_id: name.into(), team: team.into(), position: pos.into(), raw_champion_name: "game_character_displayname_Ahri".into(), items, ..Default::default() }
    }
    #[test]
    fn gold_is_seen_from_my_side_with_full_prices() {
        let it = |id, price, count| Item { id, price, count };
        let p = [player("x#1", "ORDER", "TOP", vec![it(1, 100, 1)]), player("me#1", "CHAOS", "TOP", vec![it(2, 400, 1), it(9, 50, 2)])];
        let s = Stats { game_mode: "CLASSIC".into(), game_time: 600.0, map_number: 11 };
        let g = build(&p, &[], &s, "me#1", |id| (id < 5).then_some(id * 1000)).unwrap();
        assert_eq!(g.gold(), (2100, 1000));
        assert!(g.ours[0].me && !g.theirs[0].me && !g.lanes);
        assert!(g.ours.len() != g.theirs.len() || g.rows()[0] == g.ours[0].gold as i64 - g.theirs[0].gold as i64);
        // On the other side, under a name that is written differently.
        let two: Vec<Player> = [("Ann#1", "ORDER"), ("B\u{f6}b Lee#EUW", "CHAOS")].iter().map(|(n, t)| Player { riot_id: n.to_string(), team: t.to_string(), ..Default::default() }).collect();
        for me in ["B\u{f6}b Lee#EUW", "\u{2066}b\u{f6}b lee\u{2069}#euw"] {
            let g = build(&two, &[], &s, me, |_| None).unwrap();
            assert!(g.right && g.ours[0].name == two[1].riot_id && knows(&two, me));
        }
        assert!(!build(&two, &[], &s, "Ann#1", |_| None).unwrap().right && !knows(&two, "Bob Lee#EUW"));
        assert_eq!(sample(0.0).rows(), [-500, 1150, 1400, -450, 450]);
        assert!(Game { theirs: vec![], ..sample(0.0) }.rows().is_empty());
        assert_eq!(g.ours[0].champ, "Ahri");
    }
    #[test]
    fn other_modes_have_no_timers() {
        let p = [player("me#1", "ORDER", "", vec![])];
        assert!(build(&p, &[], &Stats { game_mode: "ARAM".into(), game_time: 400.0, map_number: 12 }, "me#1", |_| None).unwrap().timers.is_empty());
        assert!(build(&[], &[], &Stats::default(), "me", |_| None).is_none());
    }
    #[test]
    fn numbers_read_well() {
        assert_eq!([clock(61.0), clock(59.2), clock(-3.0)], ["1:01", "1:00", "0:00"]);
        assert_eq!([signed(1450), signed(-300), signed(0)], ["+1.4k", "\u{2212}300", "0"]);
    }
    #[test]
    fn riots_own_sample_is_understood() {
        let p: Vec<Player> = serde_json::from_str(r#"[{"championName":"Annie","isBot":false,"isDead":false,"items":[{"canUse":false,"consumable":false,"count":1,"displayName":"Warding Totem (Trinket)","itemID":3340,"price":0,"rawDescription":"x","rawDisplayName":"y","slot":6}],"level":1,"position":"MIDDLE","rawChampionName":"game_character_displayname_Annie","respawnTimer":0.0,"riotId":"Riot Tuxedo#TXC1","riotIdGameName":"Riot Tuxedo","riotIdTagLine":"TXC1","runes":{},"scores":{"assists":0,"creepScore":0,"deaths":0,"kills":0,"wardScore":0.0},"skinID":0,"summonerName":"Riot Tuxedo#TXC1","summonerSpells":{},"team":"ORDER"}]"#).unwrap();
        assert_eq!((p[0].items[0].id, p[0].champ_key()), (3340, "Annie"));
        let e: Events = serde_json::from_str(r#"{"Events":[{"EventID":0,"EventName":"GameStart","EventTime":0.05},{"EventID":3,"EventName":"DragonKill","EventTime":320.5,"DragonType":"Earth","Stolen":"False","KillerName":"Riot Tuxedo","Assisters":[]}]}"#).unwrap();
        assert_eq!(e.events[1].dragon_type, "Earth");
    }
}
