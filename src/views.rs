//! The larger lists: one match, champions of a player, friends, and the tier list.
use crate::insight::{badge, bonds, mates, facing, mine, notes_line, Mark, DUO, FACING};
use crate::data::{self, Detail, Doing, Friend, Kind, LookupError, Match, Pic, Profile, Side, Story};
use crate::live::{clock, signed, thousands};
use crate::look::{role_icon, style, Aligned, Pics};
use crate::pages::{paint_line, played, ago, empty, now_ms, rank_name, ratio, Act, Hit, Page, State};
use crate::riot::{Board, WatchError};
use crate::tiers::{self, Row};
use smooth_compose::Painter;
use smooth_shapes::color::{rgb, Color, Palette};
use smooth_shapes::{rect, Rect};

/// A match that is being looked at.
pub struct Opened {
    pub of: Match,
    pub data: Option<Option<Detail>>,
    pub story: Option<Option<Story>>,
    /// Overview, one player, timeline.
    pub part: u8,
    /// Whom the second part is about.
    pub seat: u32,
    /// Which opponents are shown in full.
    pub wide: Option<usize>,
}

/// A game somebody is in right now.
pub struct Watched {
    pub name: String,
    /// The page it was opened from.
    pub on: Page,
    pub id: u32,
    pub data: Option<Result<Board, WatchError>>,
}

const SEAT: f32 = 70.0;
const LINE: f32 = 42.0;
const FRIEND: f32 = 60.0;
const CHAMP: f32 = 50.0;
const TIER: f32 = 42.0;
const TILE: f32 = 58.0;
/// How many champions fit next to each other.
fn across(w: f32) -> usize {
    ((w / 215.0) as usize).clamp(2, 6)
}
const GAP: f32 = 6.0;
/// A finished match: what is said about the teams, one player, and the room between opponents.
const HEAD: f32 = 62.0;
const FACE: f32 = 78.0;
const MIDDLE: f32 = 88.0;
pub const ROLE_NAMES: [&str; 6] = ["Top", "Jungle", "Mid", "Bot", "Support", "All"];
pub const KINDS: [(Kind, &str); 4] = [(Kind::All, "All"), (Kind::Ranked, "Ranked"), (Kind::Normal, "Normal"), (Kind::Aram, "ARAM")];

/// Small switches in a row; the chosen one is raised.
pub fn segments(q: &mut Painter, well: Rect, names: &[&str], on: usize, p: &Palette, hits: &mut Vec<Hit>, act: impl Fn(usize) -> Act) {
    q.fill(well, well.h / 2.0, p.well);
    for (i, s) in well.inset(3.0, 3.0).columns(names.len(), 0.0).into_iter().enumerate() {
        if i == on {
            q.fill(s, s.h / 2.0, p.raised);
        }
        q.text(names[i], s, style(12.0, if i == on { 600 } else { 400 }, if i == on { p.text } else { p.dim }).center());
        hits.push(Hit { at: s, radius: s.h / 2.0, act: act(i) });
    }
}
/// Cuts the button off the left of `head`.
pub fn back_button(q: &mut Painter, head: &mut Rect, p: &Palette, hits: &mut Vec<Hit>) {
    let back = rect(head.x, head.y + 4.0, 84.0, 34.0);
    q.fill(back, 17.0, p.card);
    q.icon('\u{E72B}', rect(back.x + 6.0, back.y, 28.0, back.h), 11.0, p.text);
    q.text("Back", rect(back.x + 34.0, back.y, 44.0, back.h), style(13.0, 500, p.text));
    hits.push(Hit { at: back, radius: 17.0, act: Act::Back });
    head.cut_left(100.0);
}
pub fn tier_colour(t: char) -> Color {
    rgb(match t {
        'S' => 0xf5a524,
        'A' => 0x4ade80,
        'B' => 0x60a5fa,
        'C' => 0x9aa3b2,
        _ => 0xb07a7a,
    })
}
pub fn rate_colour(win: f32, p: &Palette) -> Color {
    if win >= 0.5 {
        p.good
    } else {
        p.bad
    }
}

impl State {
    pub fn champ(&self, id: i32) -> (String, String) {
        self.names.champs.get(&id).cloned().unwrap_or((String::new(), "Unknown".into()))
    }

    // ---------- one match ----------

    pub fn detail_height(&self, o: &Opened) -> f32 {
        let Some(Some(d)) = &o.data else { return 340.0 };
        if two_sides(o) && o.part == 1 {
            return 52.0 + self.analysis_height(d, o);
        }
        if two_sides(o) && o.part == 2 {
            return 52.0 + self.story_height(o);
        }
        let sides: f32 = if two_sides(o) {
            HEAD + GAP + rows(d) as f32 * (FACE + GAP) + if o.wide.is_some() { FACING + GAP } else { 0.0 }
        } else {
            d.sides.iter().map(|s| 78.0 + s.lines.len() as f32 * LINE).sum()
        };
        52.0 + sides + if matches!(o.story, Some(None)) || !two_sides(o) { 0.0 } else { 182.0 } + 20.0
    }
    pub fn paint_detail(&self, q: &mut Painter, mut r: Rect, o: &Opened, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        let mut head = r.cut_top(52.0);
        head.h = 42.0;
        back_button(q, &mut head, p, hits);
        if two_sides(o) {
            let s = head.cut_right(300.0);
            segments(q, rect(s.x, s.y + 4.0, s.w, 34.0), &["Overview", "Analysis", "Timeline"], o.part as usize, p, hits, |i| Act::Part(i as u8));
            head.cut_right(12.0);
        }
        let m = &o.of;
        q.text(&format!("{}   \u{00B7}   {}   \u{00B7}   {}", m.queue, clock(m.seconds as f64), ago(now_ms() - m.started - m.seconds as i64 * 1000)), head, style(14.0, 600, p.dim));
        let d = match &o.data {
            None => return empty(q, r, '\u{E895}', "Opening the match\u{2026}", "", p),
            Some(None) => return empty(q, r, '\u{E783}', "The client could not open this match", "It may be too old, or League was closed.", p),
            Some(Some(d)) => d,
        };
        if two_sides(o) && o.part == 1 {
            return self.paint_analysis(q, r, o, d, p, pics, hits);
        }
        if two_sides(o) && o.part == 2 {
            return self.paint_story(q, r, o, d, p, pics);
        }
        if two_sides(o) {
            match &o.story {
                Some(None) => {}
                g => {
                    let a = r.cut_top(170.0);
                    r.cut_top(12.0);
                    // From the side of the player whose history this is.
                    let blue = d.sides.iter().find(|s| s.id == 100).is_some_and(|s| s.win == m.win);
                    graph(q, a, g.as_ref().and_then(|g| g.as_ref()), blue, p);
                }
            }
        }
        let most = d.sides.iter().flat_map(|s| &s.lines).map(|l| l.damage).max().unwrap_or(1).max(1);
        if two_sides(o) {
            return self.paint_teams(q, r, o, d, most, p, pics, hits);
        }
        for s in &d.sides {
            self.side(q, &mut r, d, s, m, most, p, pics, hits);
        }
    }
    /// Both teams as each other's mirror image: opponents share a row, with their role in the middle.
    #[allow(clippy::too_many_arguments)]
    fn paint_teams(&self, q: &mut Painter, mut r: Rect, o: &Opened, d: &Detail, most: u32, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        let own = mine(d, &o.of).map(|l| l.seat);
        // The one whose history this is stands on the left.
        let first = own.and_then(|n| d.sides.iter().position(|s| s.lines.iter().any(|l| l.seat == n))).unwrap_or(0);
        let sides = [&d.sides[first], &d.sides[1 - first]];
        let halves = |row: Rect| {
            let w = (row.w - MIDDLE) / 2.0;
            [rect(row.x, row.y, w, row.h), rect(row.right() - w, row.y, w, row.h)]
        };
        let row = r.cut_top(HEAD);
        r.cut_top(GAP);
        for (i, (s, a)) in sides.into_iter().zip(halves(row)).enumerate() {
            q.fill(a, 16.0, p.card);
            let t = |s: smooth_compose::TextStyle| if i == 0 { s } else { s.right() };
            let mut a = a.inset(14.0, 8.0);
            let mut top = a.cut_top(24.0);
            let word = if i == 0 { top.cut_left(70.0) } else { top.cut_right(70.0) };
            q.text(if s.win { "Victory" } else { "Defeat" }, word, t(style(15.0, 700, if s.win { p.good } else { p.bad })));
            let gold: u32 = s.lines.iter().map(|l| l.gold).sum();
            q.text(&format!("{} kills  \u{00B7}  {} gold", s.kills(), thousands(gold as i64)), top, t(style(12.0, 400, p.dim)));
            for b in &s.bans {
                let c = if i == 0 { a.cut_right(23.0) } else { a.cut_left(23.0) };
                let c = c.center(19.0, 19.0);
                pics.draw(q, &Pic::Champ(self.champ(*b).0), c, 6.0, p);
                q.fill(c, 6.0, Color::BLACK.alpha(0.45));
            }
            let taken: Vec<String> = [(s.towers, "tower"), (s.dragons, "dragon"), (s.barons, "baron")].iter().filter(|x| x.0 > 0).map(|(n, w)| format!("{n} {w}{}", if *n == 1 { "" } else { "s" })).collect();
            q.text(&taken.join("  \u{00B7}  "), a, t(style(11.0, 400, p.faint)));
        }
        let lanes = d.lanes();
        for i in 0..rows(d) {
            let row = r.cut_top(FACE);
            r.cut_top(GAP);
            let two = [sides[0].lines.get(i), sides[1].lines.get(i)];
            for (left, (l, a)) in two.into_iter().zip(halves(row)).enumerate().map(|(n, x)| (n == 0, x)) {
                let Some(l) = l else { continue };
                self.face(q, a, d, sides[!left as usize], l, left, own == Some(l.seat), most, p, pics);
                if !l.name.is_empty() {
                    hits.push(Hit { at: a, radius: 16.0, act: Act::Find(l.name.clone()) });
                }
            }
            let mid = row.center(MIDDLE - 12.0, row.h);
            let [Some(a), Some(b)] = two else { continue };
            let wide = o.wide == Some(i);
            if wide {
                q.fill(mid, 16.0, p.card);
            }
            let lead = a.gold as i64 - b.gold as i64;
            if lanes {
                role_icon(q, i, rect(mid.x, mid.y + 8.0, mid.w, 20.0), 18.0, p);
            }
            q.text(&signed(lead), rect(mid.x, mid.y + if lanes { 31.0 } else { 20.0 }, mid.w, 20.0), style(13.0, 700, crate::overlay::colour(lead, p)).center());
            q.icon(if wide { '\u{E70E}' } else { '\u{E70D}' }, rect(mid.x, mid.bottom() - 25.0, mid.w, 18.0), 10.0, p.dim);
            hits.push(Hit { at: mid, radius: 16.0, act: Act::Expand(i) });
            if wide {
                let a = r.cut_top(FACING);
                r.cut_top(GAP);
                facing(q, a, sides, [two[0].unwrap(), two[1].unwrap()], p, hits);
            }
        }
    }
    /// One player of a match, seen from the outside to the middle.
    #[allow(clippy::too_many_arguments)]
    fn face(&self, q: &mut Painter, a: Rect, d: &Detail, s: &Side, l: &data::Line, left: bool, own: bool, most: u32, p: &Palette, pics: &mut Pics) {
        q.fill(a, 16.0, if own { p.accent.alpha(0.13) } else { p.card });
        let near = |r: &mut Rect, w: f32| if left { r.cut_left(w) } else { r.cut_right(w) };
        let far = |r: &mut Rect, w: f32| if left { r.cut_right(w) } else { r.cut_left(w) };
        let t = |s: smooth_compose::TextStyle| if left { s } else { s.right() };
        let e = |s: smooth_compose::TextStyle| if left { s.right() } else { s };
        let mut c = a.inset(12.0, 9.0);
        let (key, champ) = self.champ(l.champ);
        let icon = near(&mut c, 42.0);
        pics.draw(q, &Pic::Champ(key), rect(icon.x, icon.y, 42.0, 42.0), 13.0, p);
        q.text(&format!("Lv {}", l.level), rect(icon.x, icon.y + 43.0, 42.0, 16.0), style(10.0, 400, p.faint).center());
        near(&mut c, 10.0);
        if let Some(k) = Mark::of(d, l.seat) {
            let b = far(&mut c, 40.0);
            badge(q, rect(b.x, b.y, b.w, 40.0), &k, p);
            far(&mut c, 6.0);
        }
        let mut top = c.cut_top(20.0);
        q.text(&format!("{} / {} / {}", l.kda.0, l.kda.1, l.kda.2), far(&mut top, 86.0), e(style(13.0, 600, p.text)));
        q.text(if l.name.is_empty() { &champ } else { &l.name }, top, t(style(13.0, 600, p.text)));
        let mut mid = c.cut_top(24.0);
        q.text(&format!("{} CS", l.cs), far(&mut mid, 56.0), e(style(12.0, 400, p.dim)));
        for k in l.items {
            let slot = near(&mut mid, 22.0).center(20.0, 20.0);
            if k == 0 {
                q.fill(slot, 6.0, p.track.alpha(p.track.a * 0.5));
            } else {
                pics.draw(q, &Pic::Item(k), slot, 6.0, p);
            }
        }
        q.text(&format!("{} damage", thousands(l.damage as i64)), far(&mut c, 92.0), e(style(11.0, 400, p.dim)));
        let bar = rect(c.x, c.cy() - 2.0, c.w, 4.0);
        q.fill(bar, 2.0, p.track);
        let w = (bar.w * l.damage as f32 / most as f32).max(4.0);
        q.fill(rect(if left { bar.x } else { bar.right() - w }, bar.y, w, 4.0), 2.0, if s.win { p.good } else { p.bad }.alpha(0.8));
    }
    #[allow(clippy::too_many_arguments)]
    fn side(&self, q: &mut Painter, r: &mut Rect, d: &Detail, s: &Side, m: &Match, most: u32, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        let all = r.cut_top(66.0 + s.lines.len() as f32 * LINE);
        r.cut_top(12.0);
        q.fill(all, 20.0, p.card);
        let mut a = all.inset(16.0, 8.0);
        let mut head = a.cut_top(28.0);
        let col = if s.win { p.good } else { p.bad };
        q.text(if s.win { "Victory" } else { "Defeat" }, head.cut_left(70.0), style(14.0, 700, col));
        let gold: u32 = s.lines.iter().map(|l| l.gold).sum();
        let kills: u32 = s.lines.iter().map(|l| l.kda.0).sum();
        let mut about = format!("{kills} kills  \u{00B7}  {} gold", thousands(gold as i64));
        if s.towers + s.dragons + s.barons > 0 {
            for (n, what) in [(s.towers, "tower"), (s.dragons, "dragon"), (s.barons, "baron")] {
                about += &format!("  \u{00B7}  {n} {what}{}", if n == 1 { "" } else { "s" });
            }
        }
        let mut x = head.right();
        for b in s.bans.iter().rev() {
            x -= 24.0;
            let i = rect(x, head.cy() - 10.0, 20.0, 20.0);
            pics.draw(q, &Pic::Champ(self.champ(*b).0), i, 6.0, p);
            q.fill(i, 6.0, Color::BLACK.alpha(0.45));
        }
        if !s.bans.is_empty() {
            q.text("Bans", rect(x - 40.0, head.y, 34.0, head.h), style(11.0, 400, p.faint).right());
            x -= 44.0;
        }
        q.text(&about, rect(head.x, head.y, x - head.x, head.h), style(12.0, 400, p.dim));
        // Columns from the right; the name gets the rest.
        let wide = all.w > 800.0;
        let items = if wide { 7.0 * 25.0 + 6.0 } else { 0.0 };
        let cols = [("Kills in", 54.0), ("Damage", if wide { 116.0 } else { 100.0 }), ("Gold", 52.0), ("CS", 42.0), ("Vision", 46.0)];
        let mut t = a.cut_top(20.0);
        t.cut_right(items);
        for (n, w) in cols.iter().rev() {
            q.text(n, t.cut_right(*w), style(11.0, 400, p.faint));
        }
        q.text("KDA", t.cut_right(96.0), style(11.0, 400, p.faint));
        for l in &s.lines {
            let row = a.cut_top(LINE);
            let mine = mine(d, m).is_some_and(|x| x.seat == l.seat);
            let back = rect(all.x + 6.0, row.y + 1.0, all.w - 12.0, LINE - 2.0);
            if mine {
                q.fill(back, 13.0, p.accent.alpha(0.13));
            }
            let mut c = row;
            let icon = c.cut_left(32.0);
            let (key, name) = self.champ(l.champ);
            pics.draw(q, &Pic::Champ(key), rect(icon.x, icon.cy() - 16.0, 32.0, 32.0), 10.0, p);
            c.cut_left(10.0);
            if wide {
                let mut i = c.cut_right(items);
                i.cut_left(6.0);
                for k in l.items {
                    let slot = i.cut_left(25.0);
                    let slot = rect(slot.x + 2.0, slot.cy() - 11.5, 23.0, 23.0);
                    if k == 0 {
                        q.fill(slot, 7.0, p.track.alpha(p.track.a * 0.5));
                    } else {
                        pics.draw(q, &Pic::Item(k), slot, 7.0, p);
                    }
                }
            }
            q.text(&l.vision.to_string(), c.cut_right(46.0), style(13.0, 400, p.dim));
            q.text(&l.cs.to_string(), c.cut_right(42.0), style(13.0, 400, p.text));
            q.text(&thousands(l.gold as i64), c.cut_right(52.0), style(13.0, 400, p.text));
            let mut dmg = c.cut_right(cols[1].1);
            q.text(&thousands(l.damage as i64), dmg.cut_left(44.0), style(13.0, 400, p.text));
            let bar = rect(dmg.x, dmg.cy() - 2.5, dmg.w - 12.0, 5.0);
            q.fill(bar, 2.5, p.track);
            q.fill(rect(bar.x, bar.y, (bar.w * l.damage as f32 / most as f32).max(5.0), 5.0), 2.5, col.alpha(0.8));
            q.text(&format!("{:.0}%", s.part(l) * 100.0), c.cut_right(54.0), style(13.0, 400, p.text));
            let mut k = c.cut_right(96.0);
            k = rect(k.x, k.y + 3.0, k.w, LINE - 6.0);
            q.text(&format!("{} / {} / {}", l.kda.0, l.kda.1, l.kda.2), k.cut_top(19.0), style(13.0, 600, p.text));
            q.text(&ratio(l.kda.0, l.kda.1, l.kda.2), k, style(11.0, 400, p.dim));
            let mut n = rect(c.x, c.y + 3.0, c.w - 8.0, LINE - 6.0);
            q.text(if l.name.is_empty() { &name } else { &l.name }, n.cut_top(19.0), style(13.0, 600, p.text));
            q.text(&format!("{name}  \u{00B7}  Lv {}", l.level), n, style(11.0, 400, p.dim));
            if !l.name.is_empty() {
                hits.push(Hit { at: back, radius: 13.0, act: Act::Find(l.name.clone()) });
            }
        }
    }

    // ---------- champions ----------

    pub fn champs_height(&self, d: &Profile) -> f32 {
        40.0 + data::champions(d, self.kind).len().max(2) as f32 * (CHAMP + GAP) + 34.0
    }
    pub fn champs(&self, q: &mut Painter, mut r: Rect, d: &Profile, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        let rows = data::champions(d, self.kind);
        let n = rows.iter().map(|r| r.games).sum::<u32>();
        let note = format!("From {n} matches Ambush.GG has seen. The client only shows the latest 20, so this grows each time you look.");
        q.text(&note, r.cut_top(34.0), style(12.0, 400, p.faint));
        if rows.is_empty() {
            q.text("No matches of this kind yet.", r.cut_top(40.0), style(13.0, 400, p.dim));
        }
        for c in rows {
            let a = r.cut_top(CHAMP);
            r.cut_top(GAP);
            q.fill(a, 15.0, p.card);
            if let Some(role) = self.tiers.roles(c.champ).first() {
                hits.push(Hit { at: a, radius: 15.0, act: Act::Champ(c.champ, *role) });
            }
            let mut l = a.inset(10.0, 7.0);
            let (key, name) = self.champ(c.champ);
            let icon = l.cut_left(36.0);
            pics.draw(q, &Pic::Champ(key), icon, 11.0, p);
            l.cut_left(12.0);
            let mut m = l.cut_right(130.0);
            if c.mastery.1 > 0 {
                q.text(&format!("Mastery {}", c.mastery.0), m.cut_top(19.0), style(12.0, 600, p.text).right());
                q.text(&format!("{} points", thousands(c.mastery.1 as i64)), m, style(11.0, 400, p.dim).right());
            }
            let name_w = (l.w * 0.26).max(110.0);
            q.text(&name, l.cut_left(name_w), style(14.0, 600, p.text));
            if c.games == 0 {
                q.text("Not in the matches seen so far", l, style(12.0, 400, p.faint));
                continue;
            }
            let win = c.wins as f32 / c.games as f32;
            let two = |q: &mut Painter, mut a: Rect, t: &str, col: Color, b: &str| {
                q.text(t, a.cut_top(19.0), style(13.0, 600, col));
                q.text(b, a, style(11.0, 400, p.dim));
            };
            let w = l.w / 3.0;
            let mut first = l.cut_left(w);
            let ring = first.cut_left(36.0);
            q.ring(ring.x + 14.0, ring.cy(), 11.0, 3.0, win, rate_colour(win, p), p.track);
            two(q, first, &format!("{:.0}%", win * 100.0), rate_colour(win, p), &format!("{}W {}L", c.wins, c.games - c.wins));
            let g = c.games as f32;
            two(q, l.cut_left(w), &ratio(c.kda.0, c.kda.1, c.kda.2), p.text, &format!("{:.1} / {:.1} / {:.1}", c.kda.0 as f32 / g, c.kda.1 as f32 / g, c.kda.2 as f32 / g));
            two(q, l, &format!("{:.1} CS/m", c.cs as f32 * 60.0 / c.secs.max(1) as f32), p.text, &format!("{:.0} per game", c.cs as f32 / g));
        }
    }

    // ---------- teammates ----------

    pub fn mates_height(&self, d: &Profile) -> f32 {
        34.0 + mates(d.matches.as_deref().unwrap_or_default(), &self.marks).len().max(1) as f32 * (CHAMP + GAP) + 34.0
    }
    pub fn paint_mates(&self, q: &mut Painter, mut r: Rect, d: &Profile, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        let all: Vec<&Match> = d.matches.iter().flatten().filter(|m| !m.remake).collect();
        let read: Vec<&&Match> = all.iter().filter(|m| self.marks.contains_key(&m.id)).collect();
        q.text(&format!("Whoever was on the same team at least twice, from {} recent matches.", read.len()), r.cut_top(34.0), style(12.0, 400, p.faint));
        let list = mates(d.matches.as_deref().unwrap_or_default(), &self.marks);
        if list.is_empty() {
            let s = if read.is_empty() && !all.is_empty() { "Reading the matches\u{2026}" } else { "Nobody so far." };
            return q.text(s, r.cut_top(40.0), style(13.0, 400, p.dim));
        }
        let wins = read.iter().filter(|m| m.win).count();
        for m in list {
            let a = r.cut_top(CHAMP);
            r.cut_top(GAP);
            q.fill(a, 15.0, p.card);
            hits.push(Hit { at: a, radius: 15.0, act: Act::Find(m.name.clone()) });
            let mut l = a.inset(10.0, 7.0);
            pics.draw(q, &Pic::Champ(self.champ(m.champ).0), l.cut_left(36.0), 11.0, p);
            l.cut_left(12.0);
            let two = |q: &mut Painter, mut a: Rect, t: &str, col: Color, b: &str| {
                q.text(t, a.cut_top(19.0), style(13.0, 600, col));
                q.text(b, a, style(11.0, 400, p.dim));
            };
            let rate = |w: usize, n: usize| w as f32 / n.max(1) as f32;
            let win = rate(m.wins, m.games);
            // How it goes without them, if there is enough to tell.
            let without = l.cut_right(120.0);
            let (n, w) = (read.len() - m.games.min(read.len()), wins - m.wins.min(wins));
            if n >= 3 {
                two(q, without, &format!("{:.0}%", rate(w, n) * 100.0), p.text, &format!("{n} without them"));
            }
            let mut with = l.cut_right(170.0);
            let ring = with.cut_left(36.0);
            q.ring(ring.x + 14.0, ring.cy(), 11.0, 3.0, win, rate_colour(win, p), p.track);
            two(q, with, &format!("{:.0}%", win * 100.0), rate_colour(win, p), &format!("{}W {}L together", m.wins, m.games - m.wins));
            let tag = l.cut_right(100.0);
            let b = tag.center(84.0, 22.0);
            if m.games >= DUO {
                q.fill(b, 11.0, p.accent.alpha(0.16));
                q.text("Duo", b, style(11.0, 600, p.accent).center());
            } else {
                q.text("Maybe a duo", b, style(11.0, 400, p.faint).center());
            }
            two(q, l, &m.name, p.text, &format!("{} games  \u{00B7}  last {}", m.games, ago(now_ms() - m.last)));
        }
    }

    // ---------- friends ----------

    pub fn friends_height(&self) -> f32 {
        let Some(Ok(f)) = &self.friends else { return 420.0 };
        if f.is_empty() {
            return 420.0;
        }
        let playing = f.iter().filter(|f| matches!(f.doing, Doing::Playing(..))).count();
        let rest = f.len() - playing;
        let part = |n: usize, each: f32| if n == 0 { 0.0 } else { 36.0 + n.div_ceil(2) as f32 * (each + GAP) + 10.0 };
        part(playing, 74.0) + part(rest, FRIEND) + 24.0
    }
    pub fn paint_friends(&self, q: &mut Painter, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        let mut r = q.area();
        let f = match &self.friends {
            None => return empty(q, r, '\u{E895}', "Asking the client\u{2026}", "", p),
            Some(Err(LookupError::NoClient)) => return empty(q, r, '\u{E7FC}', "League isn\u{2019}t open", "Open it and sign in to see what your friends are playing.", p),
            Some(Err(_)) => return empty(q, r, '\u{E783}', "The client could not answer", "Ambush.GG tries again in a few seconds.", p),
            Some(Ok(f)) if f.is_empty() => return empty(q, r, '\u{E716}', "Nobody is around", "Friends show up here when they are in League.", p),
            Some(Ok(f)) => f,
        };
        let (playing, rest): (Vec<&Friend>, Vec<&Friend>) = f.iter().partition(|f| matches!(f.doing, Doing::Playing(..)));
        let now = now_ms();
        for (title, list, each) in [("In a game", playing, 74.0), ("Online", rest, FRIEND)] {
            if list.is_empty() {
                continue;
            }
            q.text(&format!("{title}  \u{00B7}  {}", list.len()), r.cut_top(36.0), style(14.0, 600, p.dim));
            for pair in list.chunks(2) {
                let cells = r.cut_top(each).columns(2, 10.0);
                r.cut_top(GAP);
                for (f, a) in pair.iter().zip(cells) {
                    self.friend(q, a, f, now, p, pics);
                    let name = format!("{}#{}", f.name, f.tag);
                    let act = if matches!(f.doing, Doing::Playing(..)) { Act::Watch(name) } else { Act::Find(name) };
                    hits.push(Hit { at: a, radius: 18.0, act });
                }
            }
            r.cut_top(10.0);
        }
    }
    fn friend(&self, q: &mut Painter, a: Rect, f: &Friend, now: i64, p: &Palette, pics: &mut Pics) {
        q.fill(a, 18.0, p.card);
        let mut r = a.inset(12.0, 11.0);
        let icon = r.cut_left(r.h);
        r.cut_left(12.0);
        let (pic, line, dot) = match &f.doing {
            Doing::Playing(c, mode, since) => {
                let (key, name) = self.champ(*c);
                let what = if *c > 0 { format!("{name}  \u{00B7}  {mode}") } else { mode.to_string() };
                // A start in the future or yesterday means the clock is of no use.
                let mins = (now - since) / 60_000;
                if *since > 0 && (0..180).contains(&mins) {
                    q.text(&format!("{mins} min"), r.cut_right(56.0), style(14.0, 600, p.good).right());
                }
                (if key.is_empty() { Pic::Face(f.icon) } else { Pic::Champ(key) }, what, p.good)
            }
            Doing::Picking => (Pic::Face(f.icon), "Champion select".into(), p.warn),
            Doing::Waiting => (Pic::Face(f.icon), "In a lobby or queue".into(), p.warn),
            Doing::Online => (Pic::Face(f.icon), "Online".into(), p.accent),
            Doing::Away => (Pic::Face(f.icon), "Away".into(), p.faint),
        };
        pics.draw(q, &pic, icon, 13.0, p);
        let mut top = rect(r.x, r.cy() - 20.0, r.w, 21.0);
        if let Some(k) = f.rank.as_ref().filter(|_| r.w > 190.0) {
            q.text(&rank_name(k), top.cut_right(92.0), style(11.0, 400, p.faint).right());
        }
        q.text(&f.name, top, style(14.0, 600, p.text));
        q.circle(r.x + 3.5, r.cy() + 11.0, 3.5, dot);
        q.text(&line, rect(r.x + 14.0, r.cy() + 1.0, r.w - 14.0, 20.0), style(12.0, 400, p.dim));
    }

    // ---------- a game somebody is in ----------

    pub fn watched_height(&self, w: &Watched) -> f32 {
        match &w.data {
            Some(Ok(b)) if b.sides.len() == 2 => 56.0 + 44.0 + b.sides.iter().map(|s| s.len()).max().unwrap_or(0) as f32 * (SEAT + GAP) + 60.0,
            Some(Ok(b)) => 56.0 + b.sides.iter().map(|s| 44.0 + s.len() as f32 * (SEAT + GAP)).sum::<f32>() + 60.0,
            _ => 440.0,
        }
    }
    pub fn paint_watched(&self, q: &mut Painter, w: &Watched, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        let mut r = q.area();
        let mut head = r.cut_top(56.0);
        head.h = 42.0;
        let pill = |q: &mut Painter, hits: &mut Vec<Hit>, b: Rect, s: &str, act: Act| {
            q.fill(b, 17.0, p.card);
            q.text(s, b, style(13.0, 500, p.text).center());
            hits.push(Hit { at: b, radius: 17.0, act });
        };
        back_button(q, &mut head, p, hits);
        pill(q, hits, rect(head.right() - 88.0, head.y + 4.0, 88.0, 34.0), "Refresh", Act::Again);
        pill(q, hits, rect(head.right() - 178.0, head.y + 4.0, 82.0, 34.0), "Profile", Act::Find(w.name.clone()));
        let mut title = rect(head.x, head.y, head.w - 190.0, head.h);
        let short = w.name.split('#').next().unwrap_or("");
        let b = match &w.data {
            Some(Ok(b)) => b,
            other => {
                q.text(short, title, style(15.0, 600, p.text));
                let (icon, a, t) = match other {
                    None => ('\u{E895}', "Finding the game\u{2026}", ""),
                    Some(Err(WatchError::NoKey)) => ('\u{E8D7}', "Connect to see both teams", "Copy the invite link of your group, or a Riot key of your own, then:"),
                    Some(Err(WatchError::BadKey)) => ('\u{E8D7}', "Riot doesn\u{2019}t know this key", "It ended or was replaced. Sign in at developer.riotgames.com, press Regenerate, copy it, then:"),
                    Some(Err(WatchError::BadInvite)) => ('\u{E8D7}', "This invite no longer works", "Ask whoever runs your group for the new link, copy it, then:"),
                    Some(Err(WatchError::NoGame)) => ('\u{E7FC}', "No game to show", "They are not playing, or it is a mode that Riot doesn\u{2019}t show."),
                    Some(Err(WatchError::NoRegion)) => ('\u{E7FC}', "Open League first", "Ambush.GG has to know your region."),
                    Some(Err(WatchError::Busy)) => ('\u{E823}', "Too many requests", "Riot allows 100 in two minutes. Try again in a moment."),
                    _ => ('\u{E783}', "Riot could not answer", "Try again in a moment."),
                };
                empty(q, r, icon, a, t, p);
                if matches!(other, Some(Err(WatchError::NoKey | WatchError::BadKey | WatchError::BadInvite))) {
                    self.paste_button(q, r, p, hits);
                }
                return;
            }
        };
        let mins = (now_ms() - b.since) / 60_000;
        let time = if b.since > 0 && (0..300).contains(&mins) { format!("{mins} min") } else { "Loading".into() };
        let nw = q.measure(short, 15.0, 600) + 16.0;
        q.text(short, title.cut_left(nw.min(title.w * 0.6)), style(15.0, 600, p.text));
        q.text(&format!("{}  \u{00B7}  {time}", b.mode), title, style(13.0, 400, p.dim));

        let two = b.sides.len() == 2;
        let half = (r.w - MIDDLE) / 2.0;
        let mut cols = if two { vec![rect(r.x, r.y, half, r.h), rect(r.right() - half, r.y, half, r.h)] } else { vec![r] };
        if two && b.lanes {
            for i in 0..5 {
                let m = rect(r.cx() - MIDDLE / 2.0, r.y + 44.0 + i as f32 * (SEAT + GAP), MIDDLE, SEAT);
                role_icon(q, i, rect(m.x, m.y + 14.0, m.w, 22.0), 20.0, p);
                q.text(ROLE_NAMES[i], rect(m.x, m.y + 39.0, m.w, 18.0), style(11.0, 400, p.faint).center());
            }
        }
        for (i, side) in b.sides.iter().enumerate() {
            let left = !two || i == 0;
            let near = |r: &mut Rect, w: f32| if left { r.cut_left(w) } else { r.cut_right(w) };
            let far = |r: &mut Rect, w: f32| if left { r.cut_right(w) } else { r.cut_left(w) };
            let t = |s: smooth_compose::TextStyle| if left { s } else { s.right() };
            let e = |s: smooth_compose::TextStyle| if left { s.right() } else { s };
            let c = &mut cols[if two { i } else { 0 }];
            let mut top = c.cut_top(44.0);
            let name = if two { ["Their team", "Opponents"][i].to_string() } else { format!("Team {}", i + 1) };
            q.text(&name, near(&mut top, 100.0), t(style(14.0, 600, if i == 0 { p.good } else { p.bad })));
            for ban in b.bans.get(i).into_iter().flatten().rev() {
                let s = far(&mut top, 24.0).center(20.0, 20.0);
                pics.draw(q, &Pic::Champ(self.champ(*ban).0), s, 6.0, p);
                q.fill(s, 6.0, Color::BLACK.alpha(0.45));
            }
            if b.bans.get(i).is_some_and(|b| !b.is_empty()) {
                q.text("Bans", far(&mut top, 38.0), t(style(11.0, 400, p.faint)));
            }
            let known: Vec<_> = side.iter().map(|s| self.scouted.get(&s.name).and_then(|d| d.as_ref())).collect();
            let names: Vec<String> = side.iter().map(|s| self.champ(s.champ).1).collect();
            let bonds = bonds(&known, i * 2);
            for (n, s) in side.iter().enumerate() {
                let a = c.cut_top(SEAT);
                c.cut_top(GAP);
                q.fill(a, 15.0, if s.me { p.accent.alpha(0.13) } else { p.card });
                let mut l = a.inset(9.0, 7.0);
                let line = l.cut_bottom(18.0);
                if let Some(Some(d)) = self.scouted.get(&s.name) {
                    notes_line(q, rect(line.x + 2.0, line.y, line.w - 4.0, line.h), d, s.champ, b.lanes.then_some(n), bonds[n].as_ref().map(|b| (b, b.text(&names))), left, p);
                }
                let (key, champ) = self.champ(s.champ);
                let icon = near(&mut l, 38.0);
                pics.draw(q, &Pic::Champ(key), icon, 11.0, p);
                near(&mut l, 10.0);
                let mut k = far(&mut l, 118.0);
                let (up, down) = match &s.rank {
                    None => ("\u{2026}".to_string(), String::new()),
                    Some(None) if s.name.is_empty() => (String::new(), String::new()),
                    Some(None) => ("Unranked".into(), String::new()),
                    Some(Some(o)) => {
                        let n = o.wins + o.losses;
                        (format!("{}  {} LP", rank_name(o), o.league_points), if n > 0 { format!("{:.0}% of {n}", o.wins as f32 * 100.0 / n as f32) } else { String::new() })
                    }
                };
                if down.is_empty() {
                    q.text(&up, k, e(style(12.0, 400, p.faint)));
                } else {
                    q.text(&up, k.cut_top(19.0), e(style(12.0, 600, p.text)));
                    q.text(&down, k, e(style(11.0, 400, p.dim)));
                }
                q.text(if s.name.is_empty() { "Hidden player" } else { &s.name }, l.cut_top(19.0), t(style(13.0, 600, if s.name.is_empty() { p.dim } else { p.text })));
                let level = self.scouted.get(&s.name).and_then(|d| d.as_ref()).map_or(0, |d| d.level);
                q.text(&played(&champ, level), l, t(style(11.0, 400, p.dim)));
                if !s.name.is_empty() {
                    hits.push(Hit { at: a, radius: 15.0, act: Act::Find(s.name.clone()) });
                }
            }
        }
    }
    /// Below what `empty` says.
    fn paste_button(&self, q: &mut Painter, r: Rect, p: &Palette, hits: &mut Vec<Hit>) {
        let b = rect(r.cx() - 66.0, r.y + 204.0, 132.0, 36.0);
        q.fill(b, 18.0, p.accent);
        q.text("Paste it", b, style(13.0, 600, p.on_accent).center());
        hits.push(Hit { at: b, radius: 18.0, act: Act::PasteKey });
        q.text(self.key_note, rect(r.x, b.bottom() + 10.0, r.w, 22.0), style(12.0, 400, p.warn).center());
    }

    // ---------- tiers ----------

    pub fn tiers_height(&self) -> f32 {
        if let Some((c, role)) = self.build {
            return self.build_height(c, role);
        }
        let n = self.tiers.list(self.role).len();
        if n == 0 {
            420.0
        } else {
            154.0 + n as f32 * (TIER + 4.0) + 24.0
        }
    }
    pub fn paint_tiers(&self, q: &mut Painter, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        use tiers::State::*;
        let mut r = q.area();
        if let Some((c, role)) = self.build {
            return self.paint_build(q, r, c, role, false, p, pics, hits);
        }
        let mut top = r.cut_top(44.0);
        segments(q, rect(top.x, top.y + 2.0, 440.0, 34.0), &ROLE_NAMES, self.role as usize, p, hits, |i| Act::Role(i as u8));
        let t = &self.tiers;
        let doing = match self.tier_state {
            NoKey => "Not connected",
            Shared if self.other_ranks() => "Loading\u{2026}",
            Shared => "Shared by your group",
            BadInvite => "Invite not accepted",
            Off => "Paused",
            NoRegion => "Waiting for League",
            Checking => "Checking the key\u{2026}",
            Working => "Gathering\u{2026}",
            Waiting => "Waiting for Riot",
            BadKey => "Key not accepted",
            Done => "Up to date",
        };
        top.cut_left(450.0);
        q.text(doing, rect(top.x, top.y + 2.0, top.w, 34.0), style(12.0, 500, if matches!(self.tier_state, BadKey | BadInvite) { p.bad } else { p.dim }).right());
        self.ranks(q, r.cut_top(44.0), p, hits);
        let rows = t.list(self.role);
        if rows.is_empty() {
            let (a, b) = match self.tier_state {
                NoKey => ("Connect to see the tier list", "Copy the invite link of your group, or a Riot key of your own, then:"),
                BadInvite => ("This invite no longer works", "Ask whoever runs your group for the new link, copy it, then:"),
                Shared if self.other_ranks() => ("One moment\u{2026}", ""),
                Shared => ("Nothing here yet", "The relay has not counted enough of these ranks. Give it an hour or two."),
                BadKey => ("Riot doesn\u{2019}t know this key", "It ended or was replaced. Sign in at developer.riotgames.com, press Regenerate, copy it, then:"),
                Checking => ("Checking the key\u{2026}", ""),
                Waiting => ("Riot isn\u{2019}t answering", "It may be busy. Ambush.GG tries again within two minutes."),
                Off => ("Gathering is paused", "Switch it on in the settings."),
                NoRegion => ("Open League once", "Ambush.GG has to know which region to look at."),
                _ => ("Counting matches\u{2026}", "A champion shows up after 20 games in a role. Give it about an hour for a first picture."),
            };
            empty(q, r, '\u{E9D2}', a, b, p);
            if matches!(self.tier_state, NoKey | BadKey | BadInvite) {
                self.paste_button(q, r, p, hits);
            } else if t.matches > 0 {
                q.text(&format!("{} matches of patch {} so far", t.matches, t.patch), rect(r.x, r.y + 204.0, r.w, 24.0), style(13.0, 600, p.accent).center());
            }
            return;
        }
        q.text(&format!("Patch {}  \u{00B7}  {}  \u{00B7}  {} Solo queue  \u{00B7}  {} matches counted", t.patch, t.region, t.ranks(), t.matches), r.cut_top(28.0), style(12.0, 400, p.faint));
        let cols = |r: Rect| {
            let mut c = rect(r.x + 14.0, r.y, r.w - 28.0, r.h);
            let tier = c.cut_left(44.0);
            let name = c.cut_left(c.w * 0.40);
            let mut v = c.columns(4, 0.0);
            v.insert(0, name);
            v.insert(0, tier);
            v
        };
        let head = cols(r.cut_top(26.0));
        for (c, n) in head.iter().zip(["Tier", "Champion", "Win rate", "Pick rate", "Ban rate", "Games"]) {
            q.text(n, *c, style(11.0, 400, p.faint));
        }
        for row in rows {
            let a = r.cut_top(TIER);
            r.cut_top(4.0);
            hits.push(Hit { at: a, radius: 13.0, act: Act::Champ(row.champ, row.role) });
            if q.sees(a) {
                self.tier_row(q, a, &cols(a), &row, p, pics);
            }
        }
    }
    // ---------- all champions ----------

    /// Everybody who fits the text and the role: number, name, usual roles. By name, whether counted yet or not.
    pub fn pool(&self) -> Vec<(i32, &str, Vec<&tiers::Count>)> {
        let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
        let wanted = plain(&self.find.string());
        let mut v: Vec<_> = self
            .names
            .champs
            .iter()
            .filter(|(_, (key, name))| plain(name).contains(&wanted) || key.to_lowercase().contains(&wanted))
            .map(|(id, (_, name))| (*id, name.as_str(), self.tiers.common(*id)))
            .filter(|(_, _, roles)| self.role > 4 || roles.iter().any(|c| c.role == self.role))
            .collect();
        // Names that begin with it come first.
        v.sort_by_cached_key(|c| (!plain(c.1).starts_with(&wanted), plain(c.1)));
        v
    }
    /// The role to open a champion in: the one that is looked at, or else its usual one.
    pub fn home(&self, roles: &[&tiers::Count]) -> u8 {
        if self.role < 5 { self.role } else { roles.first().map_or(5, |c| c.role) }
    }
    pub fn pool_height(&self, w: f32) -> f32 {
        if let Some((c, role)) = self.build {
            return self.build_height(c, role);
        }
        let n = self.pool().len();
        if n == 0 { 420.0 } else { 62.0 + 44.0 + 44.0 + 28.0 + n.div_ceil(across(w)) as f32 * (TILE + 8.0) + 24.0 }
    }
    pub fn paint_pool(&self, q: &mut Painter, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        let mut r = q.area();
        if let Some((c, role)) = self.build {
            return self.paint_build(q, r, c, role, false, p, pics, hits);
        }
        paint_line(q, &self.find, "Find a champion", p, hits);
        r.cut_top(62.0);
        let top = r.cut_top(44.0);
        segments(q, rect(top.x, top.y + 2.0, 440.0, 34.0), &ROLE_NAMES, self.role as usize, p, hits, |i| Act::Role(i as u8));
        self.ranks(q, r.cut_top(44.0), p, hits);
        let t = &self.tiers;
        let pool = self.pool();
        if pool.is_empty() {
            let (a, b) = if self.names.champs.is_empty() {
                ("Loading the champions\u{2026}", "")
            } else if self.role < 5 && t.matches == 0 {
                ("No roles counted yet", "Who plays where comes from the counted matches. Choose All to see every champion.")
            } else {
                ("No champion fits", "Try another role, or fewer letters.")
            };
            return empty(q, r, '\u{E721}', a, b, p);
        }
        let note = if t.matches > 0 { format!("{} champions  \u{00B7}  Patch {}  \u{00B7}  {} Solo queue  \u{00B7}  {} matches counted", pool.len(), t.patch, t.ranks(), t.matches) } else { format!("{} champions  \u{00B7}  no matches counted yet", pool.len()) };
        q.text(&note, r.cut_top(28.0), style(12.0, 400, p.faint));
        for row in pool.chunks(across(r.w)) {
            let line = r.cut_top(TILE);
            r.cut_top(8.0);
            for ((id, name, roles), a) in row.iter().zip(line.columns(across(line.w), 8.0)) {
                let home = self.home(roles);
                hits.push(Hit { at: a, radius: 15.0, act: Act::Champ(*id, home) });
                if !q.sees(a) {
                    continue;
                }
                q.fill(a, 15.0, p.card);
                let mut c = a.inset(10.0, 9.0);
                let (key, _) = self.champ(*id);
                pics.draw(q, &Pic::Champ(key), c.cut_left(40.0), 12.0, p);
                c.cut_left(10.0);
                if let Some(k) = roles.iter().find(|k| k.role == home) {
                    let mut n = c.cut_right(56.0);
                    let win = k.wins as f32 / k.games.max(1) as f32;
                    // A handful of games says nothing, so it gets no colour.
                    let col = if k.games < 20 { p.dim } else { rate_colour(win, p) };
                    q.text(&format!("{:.1}%", win * 100.0), n.cut_top(21.0), style(13.0, 600, col).right());
                    q.text(&format!("{} games", k.games), n, style(10.0, 400, p.faint).right());
                }
                q.text(name, c.cut_top(21.0), style(13.0, 600, p.text));
                let played: Vec<&str> = roles.iter().map(|k| ROLE_NAMES[k.role as usize]).collect();
                q.text(&if played.is_empty() { "No games yet".into() } else { played.join(", ") }, c, style(11.0, 400, p.dim));
            }
        }
    }
    /// The list on screen is not of the ranks that were asked for yet.
    fn other_ranks(&self) -> bool {
        self.tiers.rank != tiers::RANKS[self.cfg.rank.min(3) as usize].0
    }
    /// Whose games the numbers are from.
    pub fn ranks(&self, q: &mut Painter, r: Rect, p: &Palette, hits: &mut Vec<Hit>) {
        segments(q, rect(r.x, r.y + 2.0, 440.0, 34.0), &tiers::RANKS.map(|r| r.1), self.cfg.rank as usize, p, hits, |i| Act::Rank(i as u8));
    }
    fn tier_row(&self, q: &mut Painter, a: Rect, c: &[Rect], row: &Row, p: &Palette, pics: &mut Pics) {
        q.fill(a, 13.0, p.card);
        let col = tier_colour(row.tier);
        let b = rect(c[0].x, a.cy() - 13.0, 26.0, 26.0);
        q.fill(b, 9.0, col.alpha(0.2));
        q.text(&row.tier.to_string(), b, style(14.0, 700, if p.dark { col } else { col.mix(Color::BLACK, 0.4) }).center());
        let (key, name) = self.champ(row.champ);
        pics.draw(q, &Pic::Champ(key), rect(c[1].x, a.cy() - 15.0, 30.0, 30.0), 10.0, p);
        let mut n = rect(c[1].x + 42.0, a.y, c[1].w - 46.0, a.h);
        let w = q.measure(&name, 14.0, 600) + 10.0;
        q.text(&name, n.cut_left(w), style(14.0, 600, p.text));
        q.text(ROLE_NAMES[row.role as usize], n, style(11.0, 400, p.faint));
        let pct = |v: f32| format!("{:.1}%", v * 100.0);
        q.text(&pct(row.win), c[2], style(14.0, 600, rate_colour(row.win, p)));
        q.text(&pct(row.pick), c[3], style(13.0, 400, p.text));
        q.text(&pct(row.ban), c[4], style(13.0, 400, p.text));
        q.text(&row.games.to_string(), c[5], style(13.0, 400, p.dim));
    }
}

fn rows(d: &Detail) -> usize {
    d.sides.iter().map(|s| s.lines.len()).max().unwrap_or(0)
}
fn two_sides(o: &Opened) -> bool {
    matches!(&o.data, Some(Some(d)) if d.sides.len() == 2 && d.sides.iter().all(|s| s.lines.len() <= 5))
}

/// The gold lead over time: above the middle is good.
fn graph(q: &mut Painter, a: Rect, story: Option<&Story>, blue: bool, p: &Palette) {
    q.fill(a, 20.0, p.card);
    let mut r = a.inset(18.0, 12.0);
    let mut top = r.cut_top(20.0);
    q.text("Gold lead", top.cut_left(120.0), style(12.0, 400, p.dim));
    let Some(story) = story else {
        q.text("Loading\u{2026}", r, style(12.0, 400, p.faint).center());
        return;
    };
    let v: Vec<i64> = story.lead.iter().map(|g| if blue { *g } else { -g }).collect();
    let (hi, lo) = (v.iter().max().copied().unwrap_or(0).max(0), v.iter().min().copied().unwrap_or(0).min(0));
    q.text(&format!("Best {}   Worst {}", signed(hi), signed(lo)), top, style(12.0, 400, p.dim).right());
    let foot = r.cut_bottom(16.0);
    r.cut_top(4.0);
    let most = hi.max(-lo).max(500) as f32;
    let mid = r.cy();
    q.fill(rect(r.x, mid - 0.5, r.w, 1.0), 0.5, p.line);
    let half = r.h / 2.0;
    // The same line twice, each time with only one half to be seen.
    for (up, col) in [(true, p.good), (false, p.bad)] {
        let part = rect(r.x - 3.0, if up { r.y - 3.0 } else { mid }, r.w + 6.0, half + 3.0);
        let line: Vec<f32> = v.iter().map(|g| 0.5 + *g as f32 / most / 2.0).collect();
        q.clip(part);
        q.chart(r, &line, 2.0, col, false);
        q.unclip();
    }
    // What the lead came from: ours above, theirs below.
    let mins = v.len() - 1;
    for e in &story.events {
        if let data::What::Big(name) = &e.what {
            let x = r.x + r.w * (e.secs as f32 / 60.0 / mins as f32).min(1.0);
            let ours = e.blue == blue;
            let huge = name.starts_with("Baron") || name.starts_with("Elder");
            let col = if name.contains("Drake") || name.contains("Dragon") { rgb(0xfb923c) } else if huge { rgb(0xe879f9) } else if name.contains("ower") || name.starts_with("Inhib") { p.dim } else { rgb(0xa78bfa) };
            q.circle(x, if ours { r.y - 1.0 } else { r.bottom() + 1.0 }, if huge { 4.0 } else { 2.8 }, col);
        }
    }
    let mut key = rect(a.x + 100.0, a.y + 12.0, 300.0, 20.0);
    for (n, col) in [("Dragons", rgb(0xfb923c)), ("Baron", rgb(0xe879f9)), ("Towers", p.dim)] {
        let w = q.measure(n, 11.0, 400) + 26.0;
        let c = key.cut_left(w);
        q.circle(c.x + 4.0, c.cy(), 2.8, col);
        q.text(n, rect(c.x + 11.0, c.y, w, c.h), style(11.0, 400, p.faint));
    }
    q.text("0", foot, style(10.0, 400, p.faint));
    q.text(&format!("{mins} min"), foot, style(10.0, 400, p.faint).right());
    q.text(&format!("{} min", mins / 2), foot, style(10.0, 400, p.faint).center());
}
