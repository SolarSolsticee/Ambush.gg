//! Riot's official API: which server to ask, how often, and games that others are playing now.
use crate::data::{queue_name, region, Queue};
use crate::http::{encode, Fail, Host};
use serde::Deserialize;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The server of a region, and the one that keeps its matches.
pub fn servers(region: &str) -> Option<(&'static str, &'static str)> {
    Some(match region {
        "NA" => ("na1", "americas"),
        "BR" => ("br1", "americas"),
        "LAN" | "LA1" => ("la1", "americas"),
        "LAS" | "LA2" => ("la2", "americas"),
        "EUW" => ("euw1", "europe"),
        "EUNE" => ("eun1", "europe"),
        "TR" => ("tr1", "europe"),
        "RU" => ("ru", "europe"),
        "ME" | "ME1" => ("me1", "europe"),
        "KR" => ("kr", "asia"),
        "JP" => ("jp1", "asia"),
        "OCE" | "OC1" => ("oc1", "sea"),
        "SG" | "SG2" => ("sg2", "sea"),
        "TW" | "TW2" => ("tw2", "sea"),
        "VN" | "VN2" => ("vn2", "sea"),
        _ => return None,
    })
}

/// The way to Riot's data: a key of one's own, or the relay of a group, which keeps the key to itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Access {
    Key(String),
    Relay(Relay),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Relay {
    host: String,
    port: u16,
    code: String,
}
impl Relay {
    /// From an invite link: https://name.workers.dev/#f-0123...
    pub fn read(s: &str) -> Option<Relay> {
        let (host, code) = s.trim().strip_prefix("https://")?.split_once('#')?;
        let host = host.trim_end_matches('/');
        let (host, port) = match host.split_once(':') {
            // Tests run one on this computer.
            Some(("127.0.0.1", p)) if crate::work::testing() => ("127.0.0.1", p.parse().ok()?),
            Some(_) => return None,
            None => (host, 443),
        };
        let good = host.contains('.') && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
        let code_good = matches!(code.get(..2), Some("f-")) && (8..80).contains(&code.len()) && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        (good && code_good).then(|| Relay { host: host.into(), port, code: code.into() })
    }
    pub fn host(&self) -> Result<Host, Fail> {
        Host::relay(&self.host, self.port, &self.code)
    }
}

/// A personal key may ask each server 100 times in two minutes. Counting for the tier list leaves
/// some of that free, so that somebody who clicks does not have to wait for it.
const SPAN: Duration = Duration::from_secs(121);
pub const BACKGROUND: usize = 80;
pub const CLICKED: usize = 96;

static SPENT: Mutex<Vec<(String, VecDeque<Instant>)>> = Mutex::new(vec![]);

/// How long until one more request fits; none means it was booked.
fn book(spent: &mut VecDeque<Instant>, now: Instant, most: usize) -> Option<Duration> {
    while spent.front().is_some_and(|t| now.duration_since(*t) >= SPAN) {
        spent.pop_front();
    }
    if spent.len() < most {
        spent.push_back(now);
        return None;
    }
    // Room comes when enough of the old ones have run out.
    Some(SPAN.saturating_sub(now.duration_since(spent[spent.len() - most])))
}

pub struct Server {
    host: Host,
    name: String,
    most: usize,
    /// Nobody to wait for: a test, or a relay that counts for itself.
    free: bool,
    before: String,
}
impl Server {
    pub fn new(name: &str, by: &Access, most: usize) -> Result<Server, Fail> {
        let key = match by {
            Access::Key(k) => k,
            Access::Relay(r) => return Ok(Server { host: r.host()?, name: name.into(), most, free: true, before: format!("/riot/{name}") }),
        };
        // Tests put a pretend Riot on this computer.
        let test = std::env::var("AMBUSH_RIOT").ok().and_then(|p| p.parse::<u16>().ok());
        let host = match test {
            Some(p) => Host::riot_here(p, key)?,
            None => Host::riot(&format!("{name}.api.riotgames.com"), key)?,
        };
        Ok(Server { host, name: name.into(), most, free: test.is_some(), before: String::new() })
    }
    /// `wanted` is asked while waiting for a turn.
    pub fn json<T: serde::de::DeserializeOwned>(&self, path: &str, wanted: &dyn Fn() -> bool) -> Result<T, Fail> {
        while !self.free {
            let wait = {
                let mut all = SPENT.lock().unwrap();
                let i = all.iter().position(|s| s.0 == self.name).unwrap_or_else(|| {
                    all.push((self.name.clone(), VecDeque::new()));
                    all.len() - 1
                });
                book(&mut all[i].1, Instant::now(), self.most)
            };
            let Some(wait) = wait else { break };
            if !wanted() {
                return Err(Fail::Offline);
            }
            std::thread::sleep(wait.clamp(Duration::from_millis(50), Duration::from_secs(1)));
        }
        // And never more than 20 in a second.
        std::thread::sleep(Duration::from_millis(if self.free { 3 } else { 60 }));
        self.host.json(&format!("{}{path}", self.before))
    }
}

// ---------- somebody's game ----------

#[derive(Clone, Debug, PartialEq)]
pub enum WatchError {
    NoKey,
    BadKey,
    BadInvite,
    NoRegion,
    /// Not playing, or in a mode Riot does not show.
    NoGame,
    Busy,
    Failed,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Playing {
    /// Empty when the player hides it.
    pub name: String,
    pub champ: i32,
    pub me: bool,
    pub smite: bool,
    /// Outer: not known yet. Inner: unranked.
    pub rank: Option<Option<Queue>>,
    puuid: String,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Board {
    pub mode: &'static str,
    /// Everybody has a role, and the teams are in the order of the roles.
    pub lanes: bool,
    /// Milliseconds since 1970; 0 while it still loads.
    pub since: i64,
    pub sides: Vec<Vec<Playing>>,
    pub bans: Vec<Vec<i32>>,
    ranked_roles: bool,
}
impl Board {
    /// Put opponents next to each other. Riot tells nothing about roles while a game runs.
    pub fn arrange(&mut self, t: &crate::tiers::Tiers) {
        if !self.ranked_roles || self.sides.len() != 2 {
            return;
        }
        let all: Vec<_> = self.sides.iter().filter_map(|s| t.places(&s.iter().map(|p| (p.champ, p.smite)).collect::<Vec<_>>())).collect();
        if all.len() == 2 {
            for (s, order) in self.sides.iter_mut().zip(all) {
                *s = order.iter().map(|i| s[*i].clone()).collect();
            }
            self.lanes = true;
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Account {
    puuid: String,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Active {
    game_queue_config_id: u32,
    game_mode: String,
    game_start_time: i64,
    participants: Vec<Someone>,
    banned_champions: Vec<Banned>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Someone {
    puuid: Option<String>,
    riot_id: Option<String>,
    champion_id: i32,
    team_id: u32,
    #[serde(rename = "spell1Id")]
    spell1: u32,
    #[serde(rename = "spell2Id")]
    spell2: u32,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Banned {
    champion_id: i32,
    team_id: u32,
}

fn board(a: Active, of: &str) -> Board {
    let mut teams: Vec<u32> = a.participants.iter().map(|p| p.team_id).collect();
    teams.sort();
    teams.dedup();
    let mine = a.participants.iter().find(|p| p.puuid.as_deref() == Some(of)).map(|p| p.team_id);
    // The side of the one we came for goes first.
    teams.sort_by_key(|t| Some(*t) != mine);
    Board {
        mode: queue_name(a.game_queue_config_id, &a.game_mode).unwrap_or("In a game"),
        lanes: false,
        ranked_roles: crate::data::has_roles(a.game_queue_config_id),
        since: a.game_start_time,
        bans: teams.iter().map(|t| a.banned_champions.iter().filter(|b| b.team_id == *t && b.champion_id > 0).map(|b| b.champion_id).collect()).collect(),
        sides: teams
            .iter()
            .map(|t| {
                let of_team = a.participants.iter().filter(|p| p.team_id == *t);
                of_team
                    .map(|p| {
                        let puuid = p.puuid.clone().unwrap_or_default();
                        // Whoever hides stays hidden: no name, and no rank that could give them away.
                        let name = p.riot_id.clone().filter(|n| n.contains('#')).unwrap_or_default();
                        Playing { champ: p.champion_id, me: !puuid.is_empty() && puuid == of, smite: [p.spell1, p.spell2].contains(&crate::data::SMITE), rank: if name.is_empty() || puuid.is_empty() { Some(None) } else { None }, name, puuid }
                    })
                    .collect()
            })
            .collect(),
    }
}

/// The game `name` is in. Told once with the teams, and again as the ranks come in.
pub fn watch(name: &str, by: Option<Access>, known: &str, tell: impl Fn(Result<Board, WatchError>), wanted: &dyn Fn() -> bool) {
    let run = || -> Result<(), WatchError> {
        let by = by.ok_or(WatchError::NoKey)?;
        let relayed = matches!(by, Access::Relay(_));
        let fail = |e: Fail| match e {
            Fail::Status(401) if relayed => WatchError::BadInvite,
            Fail::Status(401 | 403) => WatchError::BadKey,
            Fail::Status(404) => WatchError::NoGame,
            Fail::Status(429) => WatchError::Busy,
            _ => WatchError::Failed,
        };
        let place = region().unwrap_or_else(|| known.to_string());
        let (near, far) = servers(&place).ok_or(WatchError::NoRegion)?;
        // Accounts are known everywhere but there.
        let far = if far == "sea" { "asia" } else { far };
        let (n, tag) = name.rsplit_once('#').ok_or(WatchError::NoGame)?;
        let who: Account = Server::new(far, &by, CLICKED).map_err(fail)?.json(&format!("/riot/account/v1/accounts/by-riot-id/{}/{}", encode(n), encode(tag)), wanted).map_err(fail)?;
        let near = Server::new(near, &by, CLICKED).map_err(fail)?;
        let game: Active = near.json(&format!("/lol/spectator/v5/active-games/by-summoner/{}", encode(&who.puuid)), wanted).map_err(fail)?;
        let mut b = board(game, &who.puuid);
        tell(Ok(b.clone()));
        for s in 0..b.sides.len() {
            for p in 0..b.sides[s].len() {
                let one = &mut b.sides[s][p];
                if one.rank.is_some() || !wanted() {
                    continue;
                }
                let got: Vec<Queue> = near.json(&format!("/lol/league/v4/entries/by-puuid/{}", encode(&one.puuid)), wanted).unwrap_or_default();
                one.rank = Some(got.into_iter().find(|q| q.queue_type == "RANKED_SOLO_5x5"));
                if p % 2 == 0 || p + 1 == b.sides[s].len() {
                    tell(Ok(b.clone()));
                }
            }
        }
        Ok(())
    };
    if let Err(e) = run() {
        tell(Err(e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invites_are_read_with_care() {
        let r = Relay::read(" https://am-bush-relay.someone.workers.dev/#f-0123456789abcdef\r\n").unwrap();
        assert_eq!((r.host.as_str(), r.port, r.code.as_str()), ("am-bush-relay.someone.workers.dev", 443, "f-0123456789abcdef"));
        for bad in ["", "RGAPI-0123456789", "http://a.b/#f-0123456789", "https://a.b/", "https://a.b/#x-0123456789", "https://a.b/x#f-0123456789", "https://a.b:81/#f-0123456789", "https://a.b/#f-01234567\r\nX: y"] {
            assert_eq!(Relay::read(bad), None, "{bad}");
        }
    }
    #[test]
    fn requests_wait_for_their_turn() {
        let t = Instant::now();
        let mut q = VecDeque::new();
        for i in 0..3 {
            assert_eq!(book(&mut q, t + Duration::from_secs(i), 3), None);
        }
        assert_eq!(book(&mut q, t + Duration::from_secs(10), 3), Some(Duration::from_secs(111)));
        // A click still fits where counting has to wait.
        assert_eq!(book(&mut q, t + Duration::from_secs(10), 4), None);
        assert_eq!(book(&mut q, t + Duration::from_secs(122), 3), None);
    }
    #[test]
    fn the_board_starts_with_our_side_and_keeps_secrets() {
        let a: Active = serde_json::from_str(r#"{"gameQueueConfigId":420,"gameMode":"CLASSIC","gameStartTime":5,"participants":[
            {"puuid":"x","riotId":"X#1","championId":1,"teamId":100},{"puuid":null,"riotId":null,"championId":2,"teamId":100},{"puuid":"me","riotId":"Me#1","championId":3,"teamId":200}],
            "bannedChampions":[{"championId":-1,"teamId":100},{"championId":9,"teamId":200}]}"#).unwrap();
        let b = board(a, "me");
        assert_eq!((b.mode, b.sides[0][0].name.as_str(), b.sides[0][0].me), ("Ranked Solo", "Me#1", true));
        assert_eq!(b.bans, [vec![9], vec![]]);
        assert_eq!((b.sides[1][1].name.as_str(), &b.sides[1][1].rank), ("", &Some(None)));
        assert_eq!(b.sides[1][0].rank, None);
    }
}
