//! Everything that waits for something runs here, away from the interface.
use crate::data::{self, Detail, Friend, LookupError, Match, Names, Pic, Profile, Story};
use crate::insight::{mine, Mark};
use crate::http::Host;
use crate::riot::{self, Access, Board, Relay, WatchError};
use crate::tiers::{self, Orders, Tiers};
use crate::live::{self, Events, Game, Player, Stats};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_NEWS: u32 = WM_APP + 1;

pub enum News {
    Names(Arc<Names>),
    Profile(u64, std::result::Result<Profile, LookupError>),
    /// More matches of a player, from the rest of the group.
    History(String, Vec<data::Seen>),
    /// Premultiplied BGRA.
    Pic(Pic, u32, Vec<u8>),
    Game(Option<Game>),
    /// Whoever is signed in: name and picture.
    Me(String, u32),
    /// A game ended; this is its match, or nothing if it never got into the history.
    Over(Option<Match>),
    Detail(i64, Option<Detail>),
    Story(i64, Option<Story>),
    /// How the player did in a match of the history.
    Mark(i64, crate::insight::Marked),
    /// Somebody in a running game.
    Scout(String, Option<Profile>),
    /// Somebody to compare with.
    Versus(String, Option<Profile>),
    Runes(&'static str),
    /// The champion being picked right now, and the role.
    Picking(Option<(i32, u8)>),
    Friends(std::result::Result<Vec<Friend>, LookupError>),
    Update(crate::update::Search),
    Tiers(Option<Arc<Tiers>>, tiers::State),
    Watch(u32, std::result::Result<Board, WatchError>),
}

enum Ask {
    Detail(i64),
    Friends,
    Me,
    Versus(String),
    /// Champion, page, shards
    Runes(String, String, String),
}

pub struct Work {
    post: Post,
    lookups: Sender<(u64, String)>,
    pics: Sender<Pic>,
    asks: Sender<Ask>,
    orders: Arc<Orders>,
    /// Which game is being looked at; older questions stop when it changes.
    watching: Arc<AtomicU32>,
    /// The same for the people in a game, and for the matches of a history.
    scouting: Arc<AtomicU32>,
    marking: Arc<AtomicU32>,
    updates: Sender<crate::update::Nudge>,
    /// Somebody looks at the window.
    pub seen: Arc<AtomicBool>,
    pub news: Receiver<News>,
}

#[derive(Clone)]
struct Post {
    tx: Sender<News>,
    to: Arc<AtomicIsize>,
}
impl Post {
    fn send(&self, n: News) {
        let _ = self.tx.send(n);
        unsafe {
            let _ = PostMessageW(Some(HWND(self.to.load(Ordering::Relaxed) as _)), WM_NEWS, WPARAM(0), LPARAM(0));
        }
    }
}

/// Set by tests with a pretend game: there is no game window to look for then.
pub fn testing() -> bool {
    std::env::var_os("AMBUSH_TEST").is_some()
}

pub fn game_window() -> Option<HWND> {
    let (class, name) = if testing() { (PCWSTR::null(), w!("AmBush pretend game")) } else { (w!("RiotWindowClass"), PCWSTR::null()) };
    unsafe { FindWindowW(class, name).ok().filter(|h| !h.is_invalid()) }
}

impl Work {
    pub fn start(hwnd: HWND, collect: bool, share: bool, rank: u8) -> Work {
        let (tx, news) = channel();
        let post = Post { tx, to: Arc::new(AtomicIsize::new(hwnd.0 as isize)) };
        let names: Arc<RwLock<Arc<Names>>> = Arc::new(RwLock::new(Arc::new(data::kept_names().unwrap_or_default())));
        if !names.read().unwrap().version.is_empty() {
            post.send(News::Names(names.read().unwrap().clone()));
        }
        let ready = Arc::new(AtomicBool::new(false));

        let (p, n, r) = (post.clone(), names.clone(), ready.clone());
        std::thread::spawn(move || loop {
            let have = n.read().unwrap().version.clone();
            let got = data::fresh_names(Some(&have).filter(|h| !h.is_empty()).map(|s| s.as_str()));
            if let Ok(Some(new)) = &got {
                let new = Arc::new(new.clone());
                *n.write().unwrap() = new.clone();
                p.send(News::Names(new));
            }
            r.store(true, Ordering::Relaxed);
            // A new patch can arrive while the program sits in the tray for days.
            std::thread::sleep(Duration::from_secs(if got.is_ok() { 6 * 3600 } else { 60 }));
        });

        let orders = Arc::new(Orders { key: std::sync::Mutex::new(tiers::load_key()), relay: std::sync::Mutex::new(tiers::load_relay()), on: std::sync::Mutex::new(collect), share: AtomicBool::new(share), rank: std::sync::atomic::AtomicUsize::new(rank as usize), pasted: AtomicU32::new(0) });
        let (lookups, rx) = channel::<(u64, String)>();
        let (p, o) = (post.clone(), orders.clone());
        std::thread::spawn(move || {
            while let Ok(mut q) = rx.recv() {
                // Only the last question still matters.
                while let Ok(newer) = rx.try_recv() {
                    q = newer;
                }
                let found = data::lookup(&q.1);
                p.send(News::Profile(q.0, found.clone()));
                // The group's memory comes after, and nobody waits for it.
                let relay = o.relay.lock().unwrap().clone().filter(|_| o.share.load(Ordering::Relaxed));
                if let (Ok(who), Some(relay)) = (found, relay) {
                    let p = p.clone();
                    std::thread::spawn(move || {
                        if let Some(all) = relay.host().ok().and_then(|h| data::share(&who, &h)) {
                            p.send(News::History(who.puuid, all));
                        }
                    });
                }
            }
        });

        let (pics, rx) = channel::<Pic>();
        let (p, n) = (post.clone(), names.clone());
        std::thread::spawn(move || pictures(rx, p, n, ready));

        let (asks, rx) = channel::<Ask>();
        let p = post.clone();
        std::thread::spawn(move || {
            for a in rx {
                match a {
                    Ask::Me => {
                        if let Some((name, icon)) = data::me() {
                            p.send(News::Me(name, icon));
                        }
                    }
                    Ask::Friends => p.send(News::Friends(data::friends())),
                    Ask::Detail(id) => {
                        p.send(News::Detail(id, data::detail(id)));
                        // The client takes its time for this one, so it comes on its own.
                        p.send(News::Story(id, data::timeline(id)));
                    }
                    Ask::Versus(name) => {
                        let d = data::scout(&name);
                        p.send(News::Versus(name, d));
                    }
                    Ask::Runes(champ, runes, shards) => p.send(News::Runes(data::use_runes(&champ, &runes, &shards).map_or_else(|e| e, |_| "Set as your rune page"))),
                }
            }
        });

        let (p, o, n) = (post.clone(), orders.clone(), names.clone());
        std::thread::spawn(move || tiers::gather(o, n, |t, s| p.send(News::Tiers(t, s))));

        let p = post.clone();
        let updates = crate::update::look_out(move |v| p.send(News::Update(v)));
        let again = post.clone();
        let seen = Arc::new(AtomicBool::new(false));
        let s = seen.clone();
        std::thread::spawn(move || watch(post, names, s));
        Work { lookups, pics, asks, orders, watching: Default::default(), scouting: Default::default(), marking: Default::default(), seen, post: again, updates, news }
    }
    pub fn lookup(&self, id: u64, q: String) {
        let _ = self.lookups.send((id, q));
    }
    pub fn look_for_update(&self, why: crate::update::Nudge) {
        let _ = self.updates.send(why);
    }
    pub fn detail(&self, id: i64) {
        let _ = self.asks.send(Ask::Detail(id));
    }
    pub fn versus(&self, name: String) {
        let _ = self.asks.send(Ask::Versus(name));
    }
    pub fn runes(&self, champ: String, runes: String, shards: String) {
        let _ = self.asks.send(Ask::Runes(champ, runes, shards));
    }
    /// Read up on the people in a game, one after the other.
    pub fn scout(&self, names: Vec<String>) {
        let id = self.scouting.fetch_add(1, Ordering::Relaxed) + 1;
        let (now, post) = (self.scouting.clone(), self.post.clone());
        std::thread::spawn(move || {
            for n in names {
                if now.load(Ordering::Relaxed) != id {
                    return;
                }
                let d = data::scout(&n);
                post.send(News::Scout(n, d));
            }
        });
    }
    /// Score every match of a history.
    pub fn mark(&self, matches: Vec<Match>) {
        let id = self.marking.fetch_add(1, Ordering::Relaxed) + 1;
        let (now, post) = (self.marking.clone(), self.post.clone());
        std::thread::spawn(move || {
            for m in matches.iter().filter(|m| !m.remake) {
                if now.load(Ordering::Relaxed) != id {
                    return;
                }
                let mark = data::detail(m.id).filter(|d| d.sides.len() == 2).and_then(|d| {
                    let me = mine(&d, m)?.seat;
                    let side = d.sides.iter().find(|s| s.lines.iter().any(|l| l.seat == me)).filter(|_| data::two_teams(m.queue_id));
                    let mates = side.iter().flat_map(|s| &s.lines).filter(|l| l.seat != me && !l.name.is_empty()).map(|l| (l.name.clone(), l.champ)).collect();
                    Some((Mark::of(&d, me)?, mates))
                });
                if let Some(k) = mark {
                    post.send(News::Mark(m.id, k));
                }
            }
        });
    }
    /// Look at the game somebody is in. Returns the number its news will carry.
    pub fn watch(&self, name: String, region: String) -> u32 {
        let id = self.unwatch();
        // The relay first: it remembers what others asked, and it counts for everybody.
        let relay = self.orders.relay.lock().unwrap().clone().map(Access::Relay);
        let by = relay.or_else(|| self.orders.key.lock().unwrap().clone().map(Access::Key));
        let (now, post) = (self.watching.clone(), self.post.clone());
        std::thread::spawn(move || {
            let wanted = || now.load(Ordering::Relaxed) == id;
            riot::watch(&name, by, &region, |b| post.send(News::Watch(id, b)), &wanted);
        });
        id
    }
    pub fn unwatch(&self) -> u32 {
        self.watching.fetch_add(1, Ordering::Relaxed) + 1
    }
    pub fn me(&self) {
        let _ = self.asks.send(Ask::Me);
    }
    pub fn friends(&self) {
        let _ = self.asks.send(Ask::Friends);
    }
    pub fn rank(&self, rank: u8) {
        self.orders.rank.store(rank as usize, Ordering::Relaxed);
    }
    pub fn share(&self, on: bool) {
        self.orders.share.store(on, Ordering::Relaxed);
    }
    pub fn collect(&self, on: bool) {
        *self.orders.on.lock().unwrap() = on;
    }
    pub fn key(&self, k: Option<String>) {
        tiers::save_key(k.as_deref());
        *self.orders.key.lock().unwrap() = k;
        self.orders.pasted.fetch_add(1, Ordering::Relaxed);
    }
    pub fn invite(&self, link: Option<&str>) {
        tiers::save_invite(link);
        *self.orders.relay.lock().unwrap() = link.and_then(Relay::read);
        self.orders.pasted.fetch_add(1, Ordering::Relaxed);
    }
    pub fn has_invite(&self) -> bool {
        self.orders.relay.lock().unwrap().is_some()
    }
    pub fn has_key(&self) -> bool {
        self.orders.key.lock().unwrap().is_some()
    }
    pub fn pic(&self, p: Pic) {
        let _ = self.pics.send(p);
    }
}

fn pictures(rx: Receiver<Pic>, post: Post, names: Arc<RwLock<Arc<Names>>>, ready: Arc<AtomicBool>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(wic) = CoCreateInstance::<_, IWICImagingFactory>(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) else { return };
        let mut host: Option<Host> = None;
        loop {
            // The connection is let go when nothing was asked for a while.
            let pic = match rx.recv_timeout(Duration::from_secs(20)) {
                Ok(p) => p,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    host = None;
                    match rx.recv() {
                        Ok(p) => p,
                        Err(_) => return,
                    }
                }
                Err(_) => return,
            };
            for _ in 0..100 {
                if ready.load(Ordering::Relaxed) || !names.read().unwrap().version.is_empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let version = names.read().unwrap().version.clone();
            let size = pic.size();
            if let Some(px) = pic.load(&version, &mut host).and_then(|png| decode(&wic, &png, size).ok()) {
                post.send(News::Pic(pic, size, px));
            }
        }
    }
}

unsafe fn decode(wic: &IWICImagingFactory, png: &[u8], size: u32) -> Result<Vec<u8>> {
    let s = wic.CreateStream()?;
    s.InitializeFromMemory(png)?;
    let f = wic.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
    let c = wic.CreateFormatConverter()?;
    c.Initialize(&f, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let k = wic.CreateBitmapScaler()?;
    k.Initialize(&c, size, size, WICBitmapInterpolationModeFant)?;
    let mut px = vec![0u8; (size * size * 4) as usize];
    k.CopyPixels(std::ptr::null(), size * 4, &mut px)?;
    Ok(px)
}

/// Wait for the match of a game that ended. The client needs a moment to get it.
fn over(post: &Post, games: &Arc<AtomicU32>, id: Option<i64>, since: i64) {
    let (post, games, this) = (post.clone(), games.clone(), games.load(Ordering::Relaxed));
    std::thread::spawn(move || {
        let mut found = None;
        for _ in 0..60 {
            std::thread::sleep(Duration::from_secs(3));
            // It went on after all, or the next one began.
            if games.load(Ordering::Relaxed) != this {
                break;
            }
            found = data::just_played(id, since);
            if found.is_some() {
                break;
            }
        }
        post.send(News::Over(found));
    });
}

/// Ask the game once a second while there is one.
fn watch(post: Post, names: Arc<RwLock<Arc<Names>>>, seen: Arc<AtomicBool>) {
    let mut picked = None;
    let mut host: Option<Host> = None;
    let mut me = String::new();
    let mut playing = false;
    let mut misses = 0;
    let games = Arc::new(AtomicU32::new(0));
    // Its number in the history, and when it was first seen.
    let (mut id, mut since) = (None, 0);
    loop {
        // Champion select only matters while somebody looks at the window.
        let pick = if !playing && seen.load(Ordering::Relaxed) { data::picking() } else { None };
        if pick != picked {
            picked = pick;
            post.send(News::Picking(pick));
        }
        if !testing() && game_window().is_none() {
            if playing {
                post.send(News::Game(None));
                over(&post, &games, id, since);
            }
            (host, playing, misses) = (None, false, 0);
            me.clear();
            std::thread::sleep(Duration::from_secs(3));
            continue;
        }
        if host.is_none() {
            host = Host::local(2999, None).ok();
        }
        let seen = host.as_ref().and_then(|h| {
            if me.is_empty() {
                me = h.json("/liveclientdata/activeplayername").ok()?;
            }
            let stats: Stats = h.json("/liveclientdata/gamestats").ok()?;
            let players: Vec<Player> = h.json("/liveclientdata/playerlist").ok()?;
            let events: Events = h.json("/liveclientdata/eventdata").ok()?;
            if !live::knows(&players, &me) {
                // The game and the client do not always agree on how a name is written.
                if let Some((name, _)) = data::me().filter(|m| live::knows(&players, &m.0)) {
                    me = name;
                }
            }
            let n = names.read().unwrap().clone();
            live::build(&players, &events.events, &stats, &me, |i| n.prices.get(&i).copied()).map(|mut g| {
                for s in g.ours.iter_mut().chain(&mut g.theirs) {
                    s.champ = n.key(&s.champ);
                }
                g
            })
        });
        match seen {
            Some(g) => {
                if !playing {
                    games.fetch_add(1, Ordering::Relaxed);
                    (id, since) = (None, crate::pages::now_ms());
                }
                if id.is_none() {
                    id = data::game_id();
                }
                (playing, misses) = (true, 0);
                post.send(News::Game(Some(g)));
            }
            None => {
                // One missed answer is no reason to take the overlay away.
                misses += 1;
                if playing && misses >= 4 {
                    playing = false;
                    me.clear();
                    post.send(News::Game(None));
                    over(&post, &games, id, since);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(if playing { 1000 } else { 2000 }));
    }
}
