//! What the pages of the window look like. Painting a page also says what can be clicked on it.
use crate::data::{self, Config, Friend, Kind, LookupError, Match, Names, Pic, Profile, Queue, Usual};
use crate::live::{clock, signed, thousands, Game, Seat, LANE_NAMES};
use crate::look::{style, Aligned, Pics};
use crate::overlay::{colour, say};
use crate::tiers::{self, Tiers};
use crate::update;
use crate::insight::{badge, notes_line, Mark, Versus};
use crate::views::{back_button, segments, Opened, Watched, KINDS};
use smooth_compose::Painter;
use smooth_shapes::color::{rgb, Color, Palette};
use smooth_shapes::{rect, Rect};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Players,
    Friends,
    Champs,
    Tiers,
    Live,
    Settings,
}
pub const PAGES: [(Page, &str); 6] = [(Page::Players, "Players"), (Page::Friends, "Friends"), (Page::Champs, "Champions"), (Page::Tiers, "Tier list"), (Page::Live, "Live game"), (Page::Settings, "Settings")];

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Go(Page),
    Min,
    Max,
    Close,
    Field,
    Clear,
    Search,
    Me,
    Find(String),
    Overlay,
    /// Lane gold with Tab: not at all, below the strip, on the scoreboard.
    Lanes(u8),
    /// Rows of the scoreboard further apart, or closer.
    Rows(bool),
    Cs,
    /// Shift+Tab in a game, and the analysis after it.
    Hotkey,
    After,
    Size(u8),
    Place,
    Home,
    Open(i64),
    Watch(String),
    Again,
    Back,
    Tab(bool),
    Kind(Kind),
    Role(u8),
    /// Which ranks to show numbers of.
    Rank(u8),
    PasteKey,
    DropKey,
    DropInvite,
    Collect,
    Share,
    /// Look for a new version.
    Update,
    /// Restart into the new version.
    Renew,
    Install,
    StartMenu,
    /// A part of an opened match, and one of its players.
    Part(u8),
    Seat(u32),
    /// How a champion is played in a role.
    Champ(i32, u8),
    /// Champion, page, shards: put them into the client.
    Runes(String, String, String),
    /// With whom; empty for whoever is signed in.
    Compare(String),
    Calm(bool),
    Speed(u8),
}
pub struct Hit {
    pub at: Rect,
    pub radius: f32,
    pub act: Act,
}

pub enum Look {
    Idle,
    Loading,
    Done(Profile),
    Lost(LookupError),
}

/// Draws a line of text to write in. True if there is something in it.
pub fn paint_line(q: &mut Painter, field: &Field, hint: &str, p: &Palette, hits: &mut Vec<Hit>) -> bool {
    let w = q.area().w;
    let f = field_rect(w);
    q.fill(f, 23.0, p.well);
    q.stroke(f, 23.0, if field.focus { 1.5 } else { 1.0 }, if field.focus { p.accent.alpha(0.7) } else { p.line });
    q.icon('\u{E721}', rect(f.x + 8.0, f.y, 36.0, f.h), 15.0, p.dim);
    hits.push(Hit { at: f, radius: 23.0, act: Act::Field });
    let inner = field_inner(w);
    let s = field.string();
    if s.is_empty() {
        q.text(hint, inner, style(FIELD_TEXT, 400, p.faint));
        return false;
    }
    if field.all {
        q.fill(rect(inner.x - 2.0, inner.cy() - 12.0, q.measure(&s, FIELD_TEXT, 400) + 4.0, 24.0), 5.0, p.accent.alpha(0.3));
    }
    q.text(&s, inner, style(FIELD_TEXT, 400, p.text));
    let x = rect(f.right() - 106.0, f.cy() - 14.0, 28.0, 28.0);
    q.icon('\u{E711}', x, 10.0, p.faint);
    hits.push(Hit { at: x, radius: 14.0, act: Act::Clear });
    true
}
/// A line of text being written.
#[derive(Default)]
pub struct Field {
    pub text: Vec<char>,
    pub at: usize,
    pub all: bool,
    pub focus: bool,
}
impl Field {
    pub fn string(&self) -> String {
        self.text.iter().collect()
    }
    pub fn before(&self) -> String {
        self.text[..self.at].iter().collect()
    }
    pub fn set(&mut self, s: &str) {
        self.text = s.chars().collect();
        (self.at, self.all) = (self.text.len(), false);
    }
    pub fn insert(&mut self, s: &str) {
        if std::mem::take(&mut self.all) {
            self.set("");
        }
        for c in s.chars().filter(|c| !c.is_control()) {
            // 16 for the name, 5 for the tag, and some for spaces pasted along.
            if self.text.len() < 32 {
                self.text.insert(self.at, c);
                self.at += 1;
            }
        }
    }
    pub fn erase(&mut self, forward: bool) {
        if std::mem::take(&mut self.all) {
            self.set("");
        } else if forward && self.at < self.text.len() {
            self.text.remove(self.at);
        } else if !forward && self.at > 0 {
            self.at -= 1;
            self.text.remove(self.at);
        }
    }
    pub fn go(&mut self, to: usize) {
        (self.at, self.all) = (to.min(self.text.len()), false);
    }
}

pub struct State {
    pub page: Page,
    pub field: Field,
    /// What the champions are searched for.
    pub find: Field,
    pub look: Look,
    pub names: Arc<Names>,
    pub game: Option<Game>,
    pub cfg: Config,
    pub moving: bool,
    pub opened: Option<Opened>,
    pub watched: Option<Watched>,
    /// Champions instead of matches.
    pub champs: bool,
    pub kind: Kind,
    pub friends: Option<Result<Vec<Friend>, LookupError>>,
    pub tiers: Arc<Tiers>,
    pub tier_state: tiers::State,
    pub update: update::Search,
    pub role: u8,
    pub has_key: bool,
    pub has_invite: bool,
    pub key_note: &'static str,
    /// A champion opened from the tier list or the list of champions.
    pub build: Option<(i32, u8)>,
    pub rune_note: &'static str,
    pub picking: Option<(i32, u8)>,
    pub versus: Option<Versus>,
    /// Match → how the player did
    pub marks: HashMap<i64, Mark>,
    /// The people of a running game, by name
    pub scouted: HashMap<String, Option<Profile>>,
    /// Whoever is signed in: name and picture.
    pub me: Option<(String, u32)>,
    /// Where "back" leads from a profile.
    pub from: Option<String>,
}

pub const FIELD_TEXT: f32 = 15.0;
const ROW: f32 = 62.0;
const SEAT: f32 = 76.0;
const GAP: f32 = 6.0;
/// The row with the way back above a profile.
const BACK: f32 = 50.0;

pub fn field_rect(w: f32) -> Rect {
    rect(0.0, 2.0, w, 46.0)
}
pub fn field_inner(w: f32) -> Rect {
    let r = field_rect(w);
    rect(r.x + 46.0, r.y, r.w - 46.0 - 110.0, r.h)
}

impl State {
    /// The line of text on the page that is open, if it has one.
    pub fn line(&self) -> Option<&Field> {
        match self.page {
            Page::Players => Some(&self.field),
            Page::Champs if self.build.is_none() => Some(&self.find),
            _ => None,
        }
    }
    pub fn line_mut(&mut self) -> Option<&mut Field> {
        match self.page {
            Page::Players => Some(&mut self.field),
            Page::Champs if self.build.is_none() => Some(&mut self.find),
            _ => None,
        }
    }
    /// The page is showing one champion.
    pub fn built(&self) -> bool {
        matches!(self.page, Page::Tiers | Page::Champs) && self.build.is_some()
    }
    /// Something this page shows is still on its way.
    pub fn busy(&self) -> bool {
        if let Some(w) = self.watched.as_ref().filter(|w| w.on == self.page) {
            return w.data.is_none();
        }
        self.page == Page::Players && (matches!(self.look, Look::Loading) || self.opened.as_ref().is_some_and(|o| o.data.is_none() || o.story.is_none()) || self.versus.as_ref().is_some_and(|v| v.data.is_none()))
    }
    /// The champion of the running champion select, with a role it is really played in.
    pub fn picked(&self) -> Option<(i32, u8)> {
        let (c, role) = self.picking?;
        let role = if role < 5 { role } else { self.tiers.roles(c).first().copied().unwrap_or(5) };
        Some(self.build.filter(|b| b.0 == c).unwrap_or((c, role)))
    }
    pub fn height(&self, w: f32) -> f32 {
        if let Some(w) = self.watched.as_ref().filter(|w| w.on == self.page) {
            return self.watched_height(w);
        }
        match self.page {
            Page::Players => self.players_height() + if self.returns() { BACK } else { 0.0 },
            Page::Live => match (&self.game, self.picked()) {
                (Some(g), _) => 118.0 + 34.0 + g.ours.len().max(g.theirs.len()) as f32 * (SEAT + GAP) + 40.0,
                (None, Some((c, role))) => self.build_height(c, role),
                _ => 420.0,
            },
            Page::Friends => self.friends_height(),
            Page::Tiers => self.tiers_height(),
            Page::Champs => self.pool_height(w),
            Page::Settings => 1000.0 + (5.0 + (self.cfg.lanes_on_tab && self.cfg.on_board) as u8 as f32) * (64.0 + GAP),
        }
    }
    /// A profile that was reached from elsewhere has a way back.
    fn returns(&self) -> bool {
        self.from.is_some() && self.opened.is_none() && self.versus.is_none()
    }
    fn players_height(&self) -> f32 {
        if let Some(o) = &self.opened {
            return 62.0 + self.detail_height(o);
        }
        match &self.look {
            Look::Done(_) if self.versus.is_some() => 62.0 + self.versus_height(),
            Look::Done(p) if self.champs => 62.0 + 92.0 + 112.0 + 62.0 + 40.0 + self.champs_height(p),
            Look::Done(p) => 62.0 + 92.0 + 112.0 + 62.0 + 40.0 + p.matches.as_ref().map_or(60.0, |m| m.len().max(1) as f32 * (ROW + GAP)) + 20.0,
            _ => 420.0,
        }
    }
    pub fn paint(&self, q: &mut Painter, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        if let Some(w) = self.watched.as_ref().filter(|w| w.on == self.page) {
            return self.paint_watched(q, w, p, pics, hits);
        }
        match self.page {
            Page::Players => self.players(q, p, pics, hits),
            Page::Live => self.live(q, p, pics, hits),
            Page::Friends => self.paint_friends(q, p, pics, hits),
            Page::Tiers => self.paint_tiers(q, p, pics, hits),
            Page::Champs => self.paint_pool(q, p, pics, hits),
            Page::Settings => self.settings(q, p, hits),
        }
    }

    fn players(&self, q: &mut Painter, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        let f = field_rect(q.area().w);
        if paint_line(q, &self.field, "Name#TAG", p, hits) {
            let b = rect(f.right() - 74.0, f.y + 6.0, 68.0, 34.0);
            q.fill(b, 17.0, p.accent);
            q.text("Find", b, style(13.0, 600, p.on_accent).center());
            hits.push(Hit { at: b, radius: 17.0, act: Act::Search });
        }
        let mut r = q.area();
        r.cut_top(62.0);
        if let Some(o) = &self.opened {
            return self.paint_detail(q, r, o, p, pics, hits);
        }
        if let Some(from) = self.from.as_ref().filter(|_| self.returns()) {
            let mut head = r.cut_top(BACK);
            head.h = 42.0;
            back_button(q, &mut head, p, hits);
            q.text(&format!("to {from}"), head, style(13.0, 400, p.dim));
        }
        match &self.look {
            Look::Done(d) if self.versus.is_some() => self.paint_versus(q, r, d, self.versus.as_ref().unwrap(), p, pics, hits),
            Look::Done(d) => self.profile(q, r, d, p, pics, hits),
            Look::Loading => empty(q, r, '\u{E895}', "Looking them up\u{2026}", "", p),
            Look::Lost(e) => {
                let (icon, a, b) = match e {
                    LookupError::NoClient => ('\u{E7FC}', "League isn\u{2019}t open", "Ambush.GG looks players up through your own League client. Open it, sign in and try again."),
                    LookupError::NoTag => ('\u{E8EC}', "Add the tag", "Riot names have two parts, like Name#TAG."),
                    LookupError::NotFound => ('\u{E721}', "Nobody by that name", "Check the spelling and the tag. Only players of your own region can be found."),
                    LookupError::Failed => ('\u{E783}', "The client could not answer", "Wait a moment and try again."),
                };
                empty(q, r, icon, a, b, p);
                self.chips(q, rect(r.x, r.y + 220.0, r.w, 80.0), p, hits);
            }
            Look::Idle => {
                empty(q, r, '\u{E77B}', "Look up a player", "Rank, recent matches and form, straight from your League client.", p);
                self.chips(q, rect(r.x, r.y + 220.0, r.w, 80.0), p, hits);
            }
        }
    }

    /// Your own profile, and who was looked up before.
    fn chips(&self, q: &mut Painter, a: Rect, p: &Palette, hits: &mut Vec<Hit>) {
        let mut all = vec![("My profile".to_string(), Act::Me)];
        all.extend(self.cfg.recent.iter().map(|r| (r.clone(), Act::Find(r.clone()))));
        let wide = |q: &Painter, s: &str| q.measure(s, 13.0, 500).ceil() + 30.0;
        let mut y = a.y;
        while !all.is_empty() {
            let (mut n, mut sum) = (0, 0.0);
            while n < all.len() && (n == 0 || sum + wide(q, &all[n].0) + 8.0 <= a.w) {
                sum += wide(q, &all[n].0) + 8.0;
                n += 1;
            }
            let mut x = a.cx() - (sum - 8.0) / 2.0;
            for (s, act) in all.drain(..n) {
                let c = rect(x, y, wide(q, &s), 34.0);
                let me = act == Act::Me;
                q.fill(c, 17.0, if me { p.accent.alpha(0.18) } else { p.card });
                q.text(&s, c, style(13.0, 500, if me { p.accent } else { p.text }).center());
                x = c.right() + 8.0;
                hits.push(Hit { at: c, radius: 17.0, act });
            }
            y += 42.0;
        }
    }

    fn profile(&self, q: &mut Painter, mut r: Rect, d: &Profile, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        let mut head = r.cut_top(80.0);
        r.cut_top(12.0);
        q.fill(head, 20.0, p.card);
        let b = rect(head.right() - 126.0, head.cy() - 17.0, 110.0, 34.0);
        q.fill(b, 17.0, p.track);
        q.text("Live game", b, style(13.0, 600, p.text).center());
        hits.push(Hit { at: b, radius: 17.0, act: Act::Watch(format!("{}#{}", d.name, d.tag)) });
        let b = rect(b.x - 102.0, b.y, 94.0, 34.0);
        q.fill(b, 17.0, p.track);
        q.text("Compare", b, style(13.0, 600, p.text).center());
        hits.push(Hit { at: b, radius: 17.0, act: Act::Compare(String::new()) });
        head = head.inset(14.0, 12.0);
        head.w -= 228.0;
        let face = head.cut_left(56.0);
        pics.draw(q, &Pic::Face(d.icon), face, 18.0, p);
        head.cut_left(14.0);
        let mut top = head.cut_top(32.0);
        let nw = q.measure(&d.name, 22.0, 600);
        q.text(&d.name, top.cut_left(nw + 6.0), style(22.0, 600, p.text));
        q.text(&format!("#{}", d.tag), top, style(15.0, 400, p.faint));
        q.text(&format!("Level {}", d.level), head, style(13.0, 400, p.dim));

        let cards = r.cut_top(100.0).columns(3, 12.0);
        r.cut_top(12.0);
        rank(q, cards[0], "Ranked Solo", &d.solo, p);
        rank(q, cards[1], "Ranked Flex", &d.flex, p);
        let none = vec![];
        let played: Vec<&Match> = d.matches.as_ref().unwrap_or(&none).iter().filter(|m| !m.remake).collect();
        form(q, cards[2], &played, p);
        let usual = Usual::of(d.matches.as_ref().unwrap_or(&none));
        let bar = r.cut_top(50.0);
        r.cut_top(12.0);
        q.fill(bar, 18.0, p.card);
        let streak = match data::streak(d.matches.as_ref().unwrap_or(&none)) {
            n if n < 0 => (format!("{} losses", -n), p.bad),
            n => (format!("{n} win{}", if n == 1 { "" } else { "s" }), p.good),
        };
        let cells = [("CS / min", format!("{:.1}", usual.cs), p.text), ("Gold / min", format!("{:.0}", usual.gold), p.text), ("Damage / min", format!("{:.0}", usual.damage), p.text), ("Vision / min", format!("{:.2}", usual.vision), p.text), ("Current streak", streak.0, streak.1)];
        for ((n, v, col), a) in cells.into_iter().zip(bar.inset(8.0, 6.0).columns(5, 0.0)) {
            let mut a = a;
            q.text(&if usual.games == 0 { "\u{2013}".into() } else { v }, a.cut_top(21.0), style(14.0, 600, col).center());
            q.text(n, a, style(11.0, 400, p.dim).center());
        }

        let bar = r.cut_top(44.0);
        segments(q, rect(bar.x, bar.y + 2.0, 196.0, 32.0), &["Matches", "Champions"], self.champs as usize, p, hits, |i| Act::Tab(i == 1));
        if self.champs {
            let on = KINDS.iter().position(|k| k.0 == self.kind).unwrap_or(0);
            segments(q, rect(bar.right() - 280.0, bar.y + 2.0, 280.0, 32.0), &KINDS.map(|k| k.1), on, p, hits, |i| Act::Kind(KINDS[i].0));
            return self.champs(q, r, d, p, pics, hits);
        }
        match &d.matches {
            None => q.text("The client did not give out the match history.", r.cut_top(40.0), style(13.0, 400, p.faint)),
            Some(m) if m.is_empty() => q.text("No recent matches.", r.cut_top(40.0), style(13.0, 400, p.faint)),
            Some(m) => {
                let now = now_ms();
                for m in m {
                    let a = r.cut_top(ROW);
                    self.game_row(q, a, m, now, p, pics);
                    hits.push(Hit { at: a, radius: 16.0, act: Act::Open(m.id) });
                    r.cut_top(GAP);
                }
            }
        }
    }

    fn game_row(&self, q: &mut Painter, a: Rect, m: &Match, now: i64, p: &Palette, pics: &mut Pics) {
        let col = if m.remake { p.faint } else if m.win { p.good } else { p.bad };
        q.fill(a, 16.0, p.card);
        q.fill(a, 16.0, col.alpha(0.05));
        q.fill(rect(a.x + 8.0, a.y + 16.0, 3.0, a.h - 32.0), 1.5, col);
        let mut r = a.inset(20.0, 9.0);
        let none = (String::new(), String::from("Unknown"));
        let (key, name) = self.names.champs.get(&m.champ).unwrap_or(&none);
        let icon = r.cut_left(44.0);
        pics.draw(q, &Pic::Champ(key.clone()), icon, 13.0, p);
        r.cut_left(12.0);
        let two = |q: &mut Painter, mut c: Rect, a: &str, ac: Color, b: &str| {
            q.text(a, c.cut_top(24.0), style(14.0, 600, ac));
            q.text(b, c, style(12.0, 400, p.dim));
        };
        let what = if m.remake { "Remake" } else if m.win { "Victory" } else { "Defeat" };
        two(q, r.cut_left(118.0), name, p.text, m.queue);
        two(q, r.cut_left(68.0), what, col, &clock(m.seconds as f64));
        let (k, d, s) = m.kda;
        two(q, r.cut_left(96.0), &format!("{k} / {d} / {s}"), p.text, &ratio(k, d, s));
        two(q, r.cut_left(80.0), &format!("{} CS", m.cs), p.text, &format!("{:.1} / min", m.cs as f32 * 60.0 / m.seconds.max(1) as f32));
        q.text(&ago(now - m.started - m.seconds as i64 * 1000), r.cut_right(62.0), style(12.0, 400, p.faint).right());
        let slot = r.cut_right(56.0);
        if let Some(k) = self.marks.get(&m.id) {
            badge(q, slot, k, p);
        }
        // The build, as far as there is room for it.
        let mut x = r.x;
        for i in m.items.iter().filter(|i| **i != 0) {
            if x + 28.0 > r.right() {
                break;
            }
            pics.draw(q, &Pic::Item(*i), rect(x, a.cy() - 14.0, 28.0, 28.0), 8.0, p);
            x += 32.0;
        }
    }

    fn live(&self, q: &mut Painter, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        let mut r = q.area();
        let Some(g) = &self.game else {
            if let Some((c, role)) = self.picked() {
                return self.paint_build(q, r, c, role, true, p, pics, hits);
            }
            r.cut_top(40.0);
            empty(q, r, '\u{E7FC}', "No game running", "In champion select this shows how to build your pick, and in a match both teams.", p);
            return;
        };
        let mut head = r.cut_top(106.0);
        r.cut_top(12.0);
        q.fill(head, 20.0, p.card);
        head = head.inset(22.0, 14.0);
        let (a, b) = g.gold();
        let d = a as i64 - b as i64;
        let mut top = head.cut_top(40.0);
        let sides = [("Your team", a), ("Enemy team", b)];
        for (i, (n, v)) in sides.into_iter().enumerate() {
            let mut c = if i == 0 { top.cut_left(150.0) } else { top.cut_right(150.0) };
            let t = |s: smooth_compose::TextStyle| if i == 0 { s } else { s.right() };
            q.text(&thousands(v as i64), c.cut_top(24.0), t(style(20.0, 600, p.text)));
            q.text(n, c, t(style(12.0, 400, p.dim)));
        }
        q.text(&signed(d), top, style(26.0, 700, colour(d, p)).center());
        head.cut_top(8.0);
        let bar = head.cut_top(6.0);
        let share = if a + b == 0 { 0.5 } else { a as f32 / (a + b) as f32 };
        q.fill(bar, 3.0, p.bad.alpha(0.55));
        q.fill(rect(bar.x, bar.y, (bar.w * share).max(6.0), 6.0), 3.0, p.good);
        let mut line = vec![clock(g.time.floor())];
        line.extend(g.timers.iter().map(|t| format!("{} {}", t.what.name(), say(t, g.time).0)));
        q.text(&line.join("   \u{00B7}   "), head, style(12.0, 400, p.dim).center());

        q.text("Gold is what each player\u{2019}s items cost, so unspent gold is not in it.", r.cut_top(34.0), style(12.0, 400, p.faint).center());
        for i in 0..g.ours.len().max(g.theirs.len()) {
            let row = r.cut_top(SEAT);
            r.cut_top(GAP);
            let mid = 92.0;
            let half = (row.w - mid) / 2.0;
            for (s, left) in [(g.ours.get(i), true), (g.theirs.get(i), false)] {
                if let Some(s) = s {
                    let c = rect(if left { row.x } else { row.right() - half }, row.y, half, row.h);
                    let champ = self.names.champs.iter().find(|n| n.1 .0 == s.champ).map_or(0, |n| *n.0);
                    seat(q, rect(c.x, c.y, c.w, SEAT), s, left, p, pics, hits);
                    if let Some(Some(d)) = self.scouted.get(&s.name) {
                        let l = rect(c.x + 14.0, c.bottom() - 24.0, c.w - 28.0, 18.0);
                        notes_line(q, l, d, champ, left, p);
                    }
                }
            }
            let m = row.center(mid, row.h);
            if g.lanes {
                let d = g.ours[i].gold as i64 - g.theirs[i].gold as i64;
                q.text(LANE_NAMES[i], rect(m.x, m.y + 16.0, m.w, 18.0), style(11.0, 400, p.faint).center());
                q.text(&signed(d), rect(m.x, m.y + 34.0, m.w, 22.0), style(15.0, 700, colour(d, p)).center());
            }
        }
    }

    fn settings(&self, q: &mut Painter, p: &Palette, hits: &mut Vec<Hit>) {
        let mut r = q.area();
        q.text("In-game overlay", r.cut_top(40.0), style(14.0, 600, p.dim));
        let rows = [
            ("Show the overlay", "Gold difference and objective timers on top of the game", self.cfg.overlay, Act::Overlay),
            ("CS per minute", "Your own farm at the end of the strip", self.cfg.cs, Act::Cs),
            ("Players with Shift+Tab", "Opens both teams on top of the game. Click someone to look them up", self.cfg.hotkey, Act::Hotkey),
            ("Analysis after a game", "Ambush.GG shows how you did as soon as the match is in your history", self.cfg.after, Act::After),
        ];
        for (a, b, on, act) in rows {
            let c = r.cut_top(64.0);
            r.cut_top(GAP);
            label(q, c, a, b, p);
            toggle(q, c, on, p);
            hits.push(Hit { at: c, radius: 16.0, act });
        }
        let c = r.cut_top(64.0);
        r.cut_top(GAP);
        label(q, c, "Gold with Tab", if self.cfg.on_board { "The gold difference of every row, in any mode" } else { "The gold difference of every lane" }, p);
        let on = if !self.cfg.lanes_on_tab { 0 } else { 1 + self.cfg.on_board as usize };
        segments(q, rect(c.right() - 392.0, c.cy() - 17.0, 374.0, 34.0), &["Off", "Below the strip", "On the scoreboard"], on, p, hits, |i| Act::Lanes(i as u8));
        if on == 2 {
            let c = r.cut_top(64.0);
            r.cut_top(GAP);
            label(q, c, "Fit the scoreboard", "Distance between the rows. Move it, below, drags the column", p);
            for (x, icon, more) in [(94.0, '\u{E738}', false), (52.0, '\u{E710}', true)] {
                let b = rect(c.right() - x, c.cy() - 17.0, 34.0, 34.0);
                q.fill(b, 17.0, p.track);
                q.icon(icon, b, 11.0, p.text);
                hits.push(Hit { at: b, radius: 17.0, act: Act::Rows(more) });
            }
        }
        let c = r.cut_top(64.0);
        r.cut_top(GAP);
        label(q, c, "Size", "", p);
        let well = rect(c.right() - 224.0, c.cy() - 17.0, 206.0, 34.0);
        q.fill(well, 17.0, p.well);
        for (i, s) in well.inset(3.0, 3.0).columns(3, 0.0).into_iter().enumerate() {
            let on = self.cfg.size == i as u8;
            if on {
                q.fill(s, 14.0, p.raised);
            }
            q.text(["Small", "Medium", "Large"][i], s, style(12.0, if on { 600 } else { 400 }, if on { p.text } else { p.dim }).center());
            hits.push(Hit { at: s, radius: 14.0, act: Act::Size(i as u8) });
        }
        let c = r.cut_top(64.0);
        label(q, c, "Position", if self.moving && self.cfg.lanes_on_tab && self.cfg.on_board { "Drag the strip and the gold column. Scroll on the column to spread its rows" } else if self.moving { "Drag the strip to where you want it" } else { "Shows the overlay with made-up numbers" }, p);
        let b = rect(c.right() - 118.0, c.cy() - 17.0, 100.0, 34.0);
        q.fill(b, 17.0, if self.moving { p.accent } else { p.track });
        q.text(if self.moving { "Done" } else { "Move it" }, b, style(13.0, 600, if self.moving { p.on_accent } else { p.text }).center());
        hits.push(Hit { at: b, radius: 17.0, act: Act::Place });
        let b = rect(b.x - 84.0, b.y, 76.0, 34.0);
        q.text("Reset", b, style(13.0, 500, p.dim).center());
        hits.push(Hit { at: b, radius: 17.0, act: Act::Home });
        r.cut_top(8.0);
        q.text("Movement and Windows", r.cut_top(40.0), style(14.0, 600, p.dim));
        for (i, (name, about, names)) in [("Style", "Playful things give way and spring back; calm ones just arrive", &["Playful", "Calm"][..]), ("Speed", "Windows\u{2019} \u{201C}Animation effects\u{201D} switches all of it off", &["Relaxed", "Normal", "Snappy"][..])].into_iter().enumerate() {
            let c = r.cut_top(64.0);
            r.cut_top(GAP);
            label(q, c, name, about, p);
            let w = 74.0 * names.len() as f32;
            let on = if i == 0 { self.cfg.calm as usize } else { self.cfg.speed as usize };
            segments(q, rect(c.right() - 16.0 - w, c.cy() - 17.0, w, 34.0), names, on, p, hits, |n| if i == 0 { Act::Calm(n == 1) } else { Act::Speed(n as u8) });
        }
        let c = r.cut_top(64.0);
        r.cut_top(GAP);
        label(q, c, "Show in Windows search", "Keeps an entry in the Start menu that opens this copy of the app", p);
        toggle(q, c, self.cfg.start_menu, p);
        hits.push(Hit { at: c, radius: 16.0, act: Act::StartMenu });
        r.cut_top(2.0);
        q.text("Tier list and live games", r.cut_top(40.0), style(14.0, 600, p.dim));
        let kept = "Saved, and readable only by your Windows account";
        let secrets = [
            ("Group invite", self.has_invite, "The link that whoever runs your group\u{2019}s relay gave you", "Paste link", Act::DropInvite),
            ("Riot API key", self.has_key, "Not needed with an invite. Free at developer.riotgames.com", "Paste key", Act::DropKey),
        ];
        for (name, have, about, paste, drop) in secrets {
            let c = r.cut_top(64.0);
            r.cut_top(GAP);
            label(q, c, name, if have { kept } else { about }, p);
            let b = rect(c.right() - 118.0, c.cy() - 17.0, 100.0, 34.0);
            q.fill(b, 17.0, p.track);
            q.text(if have { "Remove" } else { paste }, b, style(13.0, 600, p.text).center());
            hits.push(Hit { at: b, radius: 17.0, act: if have { drop } else { Act::PasteKey } });
        }
        if !self.key_note.is_empty() {
            q.text(self.key_note, r.cut_top(26.0), style(12.0, 400, p.warn));
        }
        let c = r.cut_top(64.0);
        r.cut_top(GAP);
        label(q, c, "Share match histories", "Pools the matches of players you look up with your group. Needs an invite", p);
        toggle(q, c, self.cfg.share, p);
        hits.push(Hit { at: c, radius: 16.0, act: Act::Share });
        let c = r.cut_top(64.0);
        r.cut_top(GAP);
        label(q, c, "Gather matches", "Counts ranked games in the background. Only with a Riot key of your own", p);
        toggle(q, c, self.cfg.collect, p);
        hits.push(Hit { at: c, radius: 16.0, act: Act::Collect });
        let c = r.cut_top(64.0);
        r.cut_top(GAP);
        let installed = update::installed();
        let (about, button) = match (installed, &self.update) {
            (false, _) => ("This copy stays as it is. Install it to get new versions by themselves".into(), Some(("Install", Act::Install))),
            (_, update::Search::Ready(v)) => (format!("{v} is ready and starts by itself when you close the window"), Some(("Restart", Act::Renew))),
            (_, update::Search::Looking) => ("Looking for a new version\u{2026}".into(), None),
            (_, update::Search::Latest) => ("This is the newest version. New ones are installed by themselves".into(), Some(("Check again", Act::Update))),
            (_, update::Search::NotYet) => ("New versions are installed by themselves".into(), Some(("Check now", Act::Update))),
            (_, update::Search::Failed(t)) => (t.text().into(), Some(("Try again", Act::Update))),
        };
        label(q, c, &format!("Version {}", update::version()), &about, p);
        if let Some((name, act)) = button {
            let b = rect(c.right() - 118.0, c.cy() - 17.0, 100.0, 34.0);
            let quiet = act == Act::Update;
            q.fill(b, 17.0, if quiet { p.track } else { p.accent });
            q.text(name, b, style(13.0, 600, if quiet { p.text } else { p.on_accent }).center());
            hits.push(Hit { at: b, radius: 17.0, act });
        }
        r.cut_top(12.0);
        q.text("The overlay needs League\u{2019}s window mode set to Borderless or Windowed.", r.cut_top(22.0), style(12.0, 400, p.faint));
        let legal = "Ambush.GG isn\u{2019}t endorsed by Riot Games and doesn\u{2019}t reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games and all associated properties are trademarks or registered trademarks of Riot Games, Inc.";
        q.text(legal, r.cut_top(60.0), smooth_compose::TextStyle { wrap: true, ..style(11.0, 400, p.faint) });
    }
}

fn toggle(q: &mut Painter, c: Rect, on: bool, p: &Palette) {
    let s = rect(c.right() - 60.0, c.cy() - 12.0, 42.0, 24.0);
    q.fill(s, 12.0, if on { p.accent } else { p.track });
    q.circle(if on { s.right() - 12.0 } else { s.x + 12.0 }, s.cy(), 8.0, if on { p.on_accent } else { p.dim });
}

fn label(q: &mut Painter, c: Rect, a: &str, b: &str, p: &Palette) {
    q.fill(c, 16.0, p.card);
    let t = rect(c.x + 18.0, c.y, c.w - 260.0, c.h);
    if b.is_empty() {
        q.text(a, t, style(14.0, 500, p.text));
    } else {
        q.text(a, rect(t.x, c.y + 11.0, t.w, 22.0), style(14.0, 500, p.text));
        q.text(b, rect(t.x, c.y + 32.0, t.w + 160.0, 20.0), style(12.0, 400, p.dim));
    }
}

pub fn empty(q: &mut Painter, a: Rect, icon: char, title: &str, text: &str, p: &Palette) {
    let c = rect(a.cx() - 34.0, a.y + 48.0, 68.0, 68.0);
    q.fill(c, 24.0, p.card);
    q.icon(icon, c, 26.0, p.accent);
    q.text(title, rect(a.x, a.y + 130.0, a.w, 30.0), style(19.0, 600, p.text).center());
    q.text(text, rect(a.x, a.y + 160.0, a.w, 24.0), style(13.0, 400, p.dim).center());
}

fn tier_colour(t: &str) -> Color {
    rgb(match t {
        "IRON" => 0x9a8f8c,
        "BRONZE" => 0xc58a61,
        "SILVER" => 0xa9b8c4,
        "GOLD" => 0xe5b94e,
        "PLATINUM" => 0x4fc4b8,
        "EMERALD" => 0x3ecf7e,
        "DIAMOND" => 0x7fa6ff,
        "MASTER" => 0xc07cf0,
        "GRANDMASTER" => 0xf06a6a,
        "CHALLENGER" => 0x6fd3ff,
        _ => 0x9aa0aa,
    })
}
fn title(s: &str) -> String {
    let l = s.to_lowercase();
    l.chars().next().map_or(String::new(), |c| c.to_uppercase().collect::<String>() + &l[c.len_utf8()..])
}
pub fn rank_name(q: &Queue) -> String {
    let apex = matches!(q.tier.as_str(), "MASTER" | "GRANDMASTER" | "CHALLENGER");
    if apex || matches!(q.division.as_str(), "" | "NA") {
        title(&q.tier)
    } else {
        format!("{} {}", title(&q.tier), q.division)
    }
}
fn rank(q: &mut Painter, a: Rect, name: &str, of: &Option<Queue>, p: &Palette) {
    q.fill(a, 18.0, p.card);
    let mut r = a.inset(16.0, 12.0);
    q.text(name, r.cut_top(20.0), style(12.0, 400, p.dim));
    let Some(k) = of else {
        q.text("Unranked", r.cut_top(28.0), style(18.0, 600, p.faint));
        return;
    };
    let games = k.wins + k.losses;
    // The client hides the losses of other players at times; a rate of 100 % would be a lie then.
    if k.losses > 0 {
        let rate = k.wins as f32 / games as f32;
        let ring = rect(r.right() - 46.0, a.cy() - 23.0, 46.0, 46.0);
        q.ring(ring.cx(), ring.cy(), 21.0, 4.0, rate, if rate >= 0.5 { p.good } else { p.bad }, p.track);
        q.text(&format!("{:.0}%", rate * 100.0), ring, style(11.0, 600, p.text).center());
        r.w -= 52.0;
    }
    let c = if p.dark { tier_colour(&k.tier) } else { tier_colour(&k.tier).mix(Color::BLACK, 0.35) };
    q.text(&rank_name(k), r.cut_top(28.0), style(18.0, 600, c));
    let record = if k.losses > 0 { format!("{} LP  \u{00B7}  {}W {}L", k.league_points, k.wins, k.losses) } else { format!("{} LP  \u{00B7}  {} wins", k.league_points, k.wins) };
    q.text(&record, r.cut_top(22.0), style(12.0, 400, p.dim));
}
fn form(q: &mut Painter, a: Rect, m: &[&Match], p: &Palette) {
    q.fill(a, 18.0, p.card);
    let mut r = a.inset(16.0, 12.0);
    q.text(&format!("Last {} games", m.len()), r.cut_top(20.0), style(12.0, 400, p.dim));
    if m.is_empty() {
        q.text("\u{2013}", r.cut_top(28.0), style(18.0, 600, p.faint));
        return;
    }
    let wins = m.iter().filter(|m| m.win).count();
    let (k, d, s) = m.iter().fold((0, 0, 0), |t, m| (t.0 + m.kda.0, t.1 + m.kda.1, t.2 + m.kda.2));
    q.text(&format!("{}W {}L", wins, m.len() - wins), r.cut_top(28.0), style(18.0, 600, p.text));
    q.text(&ratio(k, d, s), r.cut_top(18.0), style(12.0, 400, p.dim));
    // Oldest on the left.
    let step = r.w / m.len() as f32;
    for (i, m) in m.iter().rev().enumerate() {
        q.fill(rect(r.x + i as f32 * step, a.bottom() - 16.0, (step - 2.0).max(2.0), 5.0), 2.5, if m.win { p.good } else { p.bad.alpha(0.6) });
    }
}
fn seat(q: &mut Painter, c: Rect, s: &Seat, left: bool, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
    q.fill(c, 16.0, if s.me { p.accent.alpha(0.12) } else { p.card });
    let mut r = c.inset(12.0, 9.0);
    r.h = 40.0;
    let icon = if left { r.cut_left(40.0) } else { r.cut_right(40.0) };
    let _ = if left { r.cut_left(10.0) } else { r.cut_right(10.0) };
    pics.draw(q, &Pic::Champ(s.champ.clone()), icon, 12.0, p);
    let t = |s: smooth_compose::TextStyle| if left { s } else { s.right() };
    let o = |s: smooth_compose::TextStyle| if left { s.right() } else { s };
    let mut nums = if left { r.cut_right(92.0) } else { r.cut_left(92.0) };
    let mut r2 = r;
    q.text(&s.name, r2.cut_top(20.0), t(style(13.0, 600, p.text)));
    q.text(&format!("{}  \u{00B7}  Lv {}", s.champ_name, s.level), r2, t(style(12.0, 400, p.dim)));
    let (k, d, a) = s.kda;
    q.text(&format!("{k} / {d} / {a}"), nums.cut_top(20.0), o(style(13.0, 600, p.text)));
    q.text(&format!("{} CS  \u{00B7}  {}", s.cs, thousands(s.gold as i64)), nums, o(style(12.0, 400, p.dim)));
    if s.name.contains('#') {
        hits.push(Hit { at: c, radius: 16.0, act: Act::Find(s.name.clone()) });
    }
}

pub fn ratio(k: u32, d: u32, a: u32) -> String {
    if d == 0 {
        "Perfect KDA".into()
    } else {
        format!("{:.2} KDA", (k + a) as f32 / d as f32)
    }
}
pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
pub fn ago(ms: i64) -> String {
    let m = ms.max(0) / 60_000;
    match m {
        0 => "just now".into(),
        1..=59 => format!("{m}m ago"),
        60..=1439 => format!("{}h ago", m / 60),
        _ => format!("{}d ago", m / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_field_can_be_edited() {
        let mut f = Field::default();
        f.insert("Fakr#KR1");
        f.go(3);
        f.insert("e");
        assert_eq!(f.string(), "Faker#KR1");
        f.erase(false);
        f.erase(true);
        assert_eq!((f.string().as_str(), f.at), ("Fak#KR1", 3));
        f.all = true;
        f.insert("x\r\n");
        assert_eq!(f.string(), "x");
        f.insert(&"y".repeat(99));
        assert_eq!(f.text.len(), 32);
    }
    #[test]
    fn ranks_and_times_read_well() {
        let k = |t: &str, d: &str| rank_name(&Queue { tier: t.into(), division: d.into(), ..Default::default() });
        assert_eq!([k("GOLD", "II"), k("MASTER", "I"), k("SILVER", "NA")], ["Gold II", "Master", "Silver"]);
        assert_eq!([ago(0), ago(5 * 60_000), ago(3 * 3_600_000), ago(50 * 3_600_000)], ["just now", "5m ago", "3h ago", "2d ago"]);
        assert_eq!(ratio(3, 0, 1), "Perfect KDA");
    }
}
