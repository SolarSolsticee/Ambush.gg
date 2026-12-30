//! What can be read out of the numbers: a match taken apart, how a champion is played, and two players side by side.
use crate::data::{self, Detail, Kind, Line, Match, Pic, Profile, Purses, Usual, What};
use crate::live::{clock, signed, thousands};
use crate::look::{role_icon, style, Aligned, Pics};
use crate::pages::{empty, rank_name, ratio, Act, Hit, Look, State};
use crate::tiers::{fair, Count, Record};
use crate::views::{back_button, rate_colour, tier_colour, Opened, ROLE_NAMES};
use smooth_compose::Painter;
use smooth_shapes::color::{rgb, Color, Palette};
use smooth_shapes::{rect, Rect};

/// How somebody did in a match of the history.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub score: f32,
    /// One is the best of everybody.
    pub place: usize,
    pub win: bool,
    /// The best of their team.
    pub best: bool,
    pub part: f32,
}
impl Mark {
    pub fn of(d: &Detail, seat: u32) -> Option<Mark> {
        let s = d.sides.iter().find(|s| s.lines.iter().any(|l| l.seat == seat))?;
        let l = s.lines.iter().find(|l| l.seat == seat)?;
        let above = |v: &mut dyn Iterator<Item = &Line>| v.filter(|o| o.score > l.score).count();
        Some(Mark { score: l.score, place: 1 + above(&mut d.sides.iter().flat_map(|s| &s.lines)), win: s.win, best: above(&mut s.lines.iter()) == 0, part: s.part(l) })
    }
    pub fn word(&self) -> String {
        match (self.best, self.win) {
            (true, true) => "MVP".into(),
            (true, false) => "ACE".into(),
            _ => format!("{}{}", self.place, match self.place { 1 => "st", 2 => "nd", 3 => "rd", _ => "th" }),
        }
    }
}
/// The one whose history a match was opened from.
pub fn mine<'a>(d: &'a Detail, m: &Match) -> Option<&'a Line> {
    d.sides.iter().flat_map(|s| &s.lines).find(|l| l.champ == m.champ && l.kda == m.kda && l.cs == m.cs)
}
pub fn score_colour(v: f32, p: &Palette) -> Color {
    match v {
        v if v >= 7.5 => rgb(0xf5a524),
        v if v >= 6.0 => p.good,
        v if v >= 4.0 => p.text,
        _ => p.dim,
    }
}
/// A score with a word under it.
pub fn badge(q: &mut Painter, a: Rect, m: &Mark, p: &Palette) {
    let c = score_colour(m.score, p);
    let mut a = rect(a.x, a.cy() - 18.0, a.w, 36.0);
    q.text(&format!("{:.1}", m.score), a.cut_top(19.0), style(14.0, 700, c).center());
    if m.best {
        let gold = if m.win { rgb(0xf5a524) } else { rgb(0xa78bfa) };
        let b = rect(a.cx() - 17.0, a.y + 1.0, 34.0, 14.0);
        q.fill(b, 7.0, gold.alpha(0.2));
        q.text(&m.word(), b, style(9.0, 700, if p.dark { gold } else { gold.mix(Color::BLACK, 0.35) }).center());
    } else {
        q.text(&m.word(), a, style(11.0, 400, p.dim).center());
    }
}

/// How a note about somebody is meant.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone {
    Plain,
    /// They are at home here.
    Sure,
    /// This is not what they usually do.
    Odd,
}
/// What stands out about somebody, for the people in a running game: how used they are to their role
/// and champion comes first. `role`: where they play now, if that is known.
pub fn notes(d: &Profile, champ: i32, role: Option<usize>) -> Vec<(String, Tone)> {
    use Tone::*;
    let m: Vec<Match> = d.matches.iter().flatten().filter(|m| !m.remake).cloned().collect();
    let mut v = vec![];
    let placed: Vec<&Match> = m.iter().filter(|m| m.role.is_some()).collect();
    if let Some(now) = role.filter(|_| placed.len() >= 6) {
        let mut n = [0usize; 5];
        placed.iter().for_each(|m| n[m.role.unwrap_or(0) as usize % 5] += 1);
        let main = (0..5).max_by_key(|r| (n[*r], *r == now)).unwrap_or(0);
        if main == now {
            v.push(("Main role".into(), Sure));
        } else if n[now] * 6 <= placed.len() {
            v.push((format!("Off-role, usually {}", ROLE_NAMES[main]), Odd));
        } else {
            v.push(("Second role".into(), Plain));
        }
    }
    // Among the games of the same kind, because everybody plays everything in ARAM.
    let kind: Vec<&Match> = if role.is_some() { placed } else { m.iter().collect() };
    let of = |c: i32| kind.iter().filter(|m| m.champ == c).count();
    let most = kind.iter().map(|m| m.champ).max_by_key(|c| of(*c)).unwrap_or(0);
    let trick = role.is_some() && kind.len() >= 8 && of(most) * 10 >= kind.len() * 6;
    let mastery = d.mastery.get(&champ).copied().unwrap_or_default();
    if champ > 0 {
        if trick && most == champ {
            v.push(("One-trick".into(), Sure));
        } else if trick {
            v.push(("Off their one-trick".into(), Odd));
        }
        // Without any mastery at all, the client simply did not tell.
        if of(champ) == 0 && !d.mastery.is_empty() && mastery.1 < 5000 {
            v.push(("New to this champion".into(), Odd));
        } else if of(champ) > 0 && !(trick && most == champ) {
            v.push((format!("{} lately on this", of(champ)), if of(champ) >= 5 { Sure } else { Plain }));
        }
    }
    if !m.is_empty() {
        let u = Usual::of(&m);
        v.push((format!("{}W {}L", u.wins, u.games - u.wins), Plain));
        let s = data::streak(&m);
        if s >= 3 {
            v.push((format!("{s} wins in a row"), Sure));
        }
    }
    if mastery.0 >= 10 {
        v.push((format!("Mastery {}", mastery.0), if mastery.0 >= 25 { Sure } else { Plain }));
    }
    v
}
/// So many matches together make two people a duo, and so many make it likely. One is chance:
/// people who queue at the same time meet again.
pub const DUO: usize = 3;
const MAYBE: usize = 2;
/// People of one team who queued together.
#[derive(Clone, Debug, PartialEq)]
pub struct Bond {
    /// Their places in the team, without one's own.
    pub with: Vec<usize>,
    pub games: usize,
    pub wins: usize,
    pub sure: bool,
    /// Tells the groups of a game apart.
    pub group: usize,
}
/// Who of a team belongs together, by the matches they share. `first` is the number of the first group.
pub fn bonds(team: &[Option<&Profile>], first: usize) -> Vec<Option<Bond>> {
    let mut pairs = vec![];
    for a in 0..team.len() {
        for b in a + 1..team.len() {
            if let (Some(x), Some(y)) = (team[a], team[b]) {
                let n = data::together(&x.seen, &y.seen).len();
                if n >= MAYBE {
                    pairs.push((n, a, b));
                }
            }
        }
    }
    pairs.sort_by_key(|p| std::cmp::Reverse(p.0));
    let mut groups: Vec<(bool, Vec<usize>)> = vec![];
    for (n, a, b) in pairs {
        let at = |g: &[(bool, Vec<usize>)], who| g.iter().position(|g| g.1.contains(&who));
        match (at(&groups, a), at(&groups, b)) {
            (None, None) => groups.push((n >= DUO, vec![a, b])),
            // Only what is certain makes a pair larger.
            (Some(i), None) if n >= DUO => groups[i].1.push(b),
            (None, Some(i)) if n >= DUO => groups[i].1.push(a),
            (Some(i), Some(j)) if n >= DUO && i != j => {
                let more = groups.remove(i.max(j)).1;
                groups[i.min(j)].1.extend(more);
            }
            _ => {}
        }
    }
    groups.sort_by_key(|g| g.1.iter().min().copied());
    let mut out = vec![None; team.len()];
    for (n, (sure, who)) in groups.into_iter().enumerate() {
        let of = |i: usize| team[who[i]].map_or(&[][..], |p| &p.seen[..]);
        // Those that all of them played.
        let mut shared = data::together(of(0), of(1));
        for i in 2..who.len() {
            shared.retain(|s| of(i).iter().any(|x| (x.id, x.win) == *s));
        }
        for me in &who {
            let mut with: Vec<usize> = who.iter().copied().filter(|w| w != me).collect();
            with.sort();
            out[*me] = Some(Bond { with, games: shared.len(), wins: shared.iter().filter(|s| s.1).count(), sure, group: first + n });
        }
    }
    out
}
impl Bond {
    /// `names`: the champions of the team.
    pub fn text(&self, names: &[String]) -> String {
        let other = self.with.first().and_then(|w| names.get(*w)).map_or("", |n| n.as_str());
        let who = match (self.sure, self.with.len()) {
            (true, 1) => format!("Duo with {other}"),
            (false, _) => format!("Maybe duo with {other}"),
            (_, n) => format!("Group of {}", n + 1),
        };
        match self.games {
            0 => who,
            n if n < DUO => format!("{who}  {}W {}L", self.wins, n - self.wins),
            n => format!("{who}  {} of {n}", percent(self.wins as f32 / n as f32)),
        }
    }
    fn colour(&self, p: &Palette) -> Color {
        let c = rgb([0xa78bfa, 0x2dd4bf, 0xf472b6, 0xa3e635][self.group % 4]);
        if p.dark { c } else { c.mix(Color::BLACK, 0.4) }
    }
}
/// Somebody who was on the same side more than once.
#[derive(Clone, Debug, PartialEq)]
pub struct Mate {
    pub name: String,
    pub games: usize,
    pub wins: usize,
    /// Start of the latest match, and the champion they played most.
    pub last: i64,
    pub champ: i32,
}
/// What is remembered of a match of the history: how the player did, and who was with them.
pub type Marked = (Mark, Vec<(String, i32)>);
/// The people somebody played with, most matches first.
pub fn mates(matches: &[Match], marks: &std::collections::HashMap<i64, Marked>) -> Vec<Mate> {
    let mut all: std::collections::HashMap<&str, Vec<(&Match, i32)>> = Default::default();
    for m in matches {
        for (name, champ) in marks.get(&m.id).iter().flat_map(|k| &k.1) {
            all.entry(name).or_default().push((m, *champ));
        }
    }
    let mut v: Vec<Mate> = all
        .into_iter()
        .filter(|(_, m)| m.len() >= MAYBE)
        .map(|(name, m)| Mate {
            name: name.into(),
            games: m.len(),
            wins: m.iter().filter(|m| m.0.win).count(),
            last: m.iter().map(|m| m.0.started).max().unwrap_or(0),
            champ: m.iter().map(|x| x.1).max_by_key(|c| (m.iter().filter(|x| x.1 == *c).count(), *c)).unwrap_or(0),
        })
        .collect();
    v.sort_by(|a, b| (b.games, b.last, &a.name).cmp(&(a.games, a.last, &b.name)));
    v
}
/// One line of them, as many as fit. Whom they play with comes first.
#[allow(clippy::too_many_arguments)]
pub fn notes_line(q: &mut Painter, a: Rect, d: &Profile, champ: i32, role: Option<usize>, bond: Option<(&Bond, String)>, left: bool, p: &Palette) {
    let mut a = a;
    if let Some((b, s)) = bond {
        let c = b.colour(p);
        let w = (q.measure(&s, 11.0, 600).ceil() + 18.0).min(a.w);
        let t = if left { a.cut_left(w) } else { a.cut_right(w) };
        let t = rect(t.x, t.y + 2.0, t.w, 16.0);
        if b.sure {
            q.fill(t, t.h / 2.0, c.alpha(0.18));
        } else {
            q.stroke(t.inset(0.5, 0.5), t.h / 2.0, 1.0, c.alpha(0.5));
        }
        q.text(&s, t, style(11.0, 600, c).center());
        let _ = if left { a.cut_left(9.0) } else { a.cut_right(9.0) };
    }
    for (i, (s, tone)) in notes(d, champ, role).into_iter().enumerate() {
        let w = q.measure(&s, 11.0, 500).ceil() + 2.0;
        let gap = if i > 0 { 14.0 } else { 0.0 };
        if w + gap > a.w {
            break;
        }
        if i > 0 {
            let g = if left { a.cut_left(gap) } else { a.cut_right(gap) };
            q.circle(g.cx(), g.cy(), 1.5, p.faint);
        }
        let t = if left { a.cut_left(w) } else { a.cut_right(w) };
        q.text(&s, t, style(11.0, 500, match tone { Tone::Plain => p.dim, Tone::Sure => p.accent, Tone::Odd => p.warn }));
    }
}

fn percent(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}
fn card_title(q: &mut Painter, r: &mut Rect, s: &str, p: &Palette) {
    q.text(s, r.cut_top(26.0), style(13.0, 600, p.dim));
}

/// Two lines of a match next to each other, for the part that opens below them.
pub const FACING: f32 = 9.0 * 30.0 + 62.0;
pub fn facing(q: &mut Painter, a: Rect, sides: [&data::Side; 2], l: [&Line; 2], p: &Palette, hits: &mut Vec<Hit>) {
    q.fill(a, 18.0, p.card);
    let mut c = a.inset(18.0, 10.0);
    let whole: fn(f32) -> String = |v| thousands(v as i64);
    let few: fn(f32) -> String = |v| format!("{v:.0}");
    let of = |f: fn(&Line) -> u32| (f(l[0]) as f32, f(l[1]) as f32);
    let (dmg, taken, gold, cs, vis, wards, obj) = (of(|l| l.damage), of(|l| l.taken), of(|l| l.gold), of(|l| l.cs), of(|l| l.vision), of(|l| l.wards.0), of(|l| l.objectives));
    duel(q, &mut c, &[
        ("Score", l[0].score, l[1].score, |v| format!("{v:.1}"), false),
        ("Part in kills", sides[0].part(l[0]), sides[1].part(l[1]), percent, false),
        ("Damage", dmg.0, dmg.1, whole, false),
        ("Damage taken", taken.0, taken.1, whole, false),
        ("Gold", gold.0, gold.1, whole, false),
        ("CS", cs.0, cs.1, few, false),
        ("Vision", vis.0, vis.1, few, false),
        ("Wards placed", wards.0, wards.1, few, false),
        ("To objectives", obj.0, obj.1, whole, false),
    ], p);
    c.cut_top(8.0);
    for (l, b) in l.into_iter().zip([rect(c.x, c.y, 112.0, 32.0), rect(c.right() - 112.0, c.y, 112.0, 32.0)]) {
        q.fill(b, 16.0, p.track);
        q.text("Full analysis", b, style(12.0, 600, p.text).center());
        hits.push(Hit { at: b, radius: 16.0, act: Act::Seat(l.seat) });
    }
}

/// What two people are measured by: name, value, how it is written, and whether less is better.
type Measure = (&'static str, f32, f32, fn(f32) -> String, bool);
/// Two bars that grow from the middle.
fn duel(q: &mut Painter, r: &mut Rect, rows: &[Measure], p: &Palette) {
    for (name, a, b, say, less) in rows {
        let row = r.cut_top(30.0);
        let mid = rect(row.cx() - 62.0, row.y, 124.0, row.h);
        q.text(name, mid, style(12.0, 400, p.dim).center());
        let most = a.max(*b).max(0.001);
        let ahead = if *less { a < b } else { a > b };
        for (v, left, wins) in [(*a, true, ahead && a != b), (*b, false, !ahead && a != b)] {
            let mut half = if left { rect(row.x, row.y, mid.x - row.x, row.h) } else { rect(mid.right(), row.y, row.right() - mid.right(), row.h) };
            let num = if left { half.cut_left(64.0) } else { half.cut_right(64.0) };
            let t = style(13.0, if wins { 700 } else { 400 }, if wins { p.text } else { p.dim });
            q.text(&say(v), num, if left { t } else { t.right() });
            let track = rect(half.x, half.cy() - 3.0, half.w, 6.0);
            q.fill(track, 3.0, p.track);
            let w = (track.w * v / most).max(6.0);
            let bar = if left { rect(track.right() - w, track.y, w, 6.0) } else { rect(track.x, track.y, w, 6.0) };
            q.fill(bar, 3.0, if wins { p.accent } else { p.faint });
        }
    }
}

const TILE: f32 = 66.0;
/// The strip with the roles of a champion.
const ROLES: f32 = 68.0;
const MOMENT: f32 = 34.0;

impl State {
    // ---------- one player of a match ----------

    pub fn analysis_height(&self, d: &Detail, o: &Opened) -> f32 {
        56.0 + 86.0 + 3.0 * (TILE + 8.0) + 12.0 + if d.rival(o.seat).is_some() { 26.0 + 32.0 + 7.0 * 30.0 + 96.0 + 24.0 } else { 0.0 } + 40.0
    }
    pub fn paint_analysis(&self, q: &mut Painter, mut r: Rect, o: &Opened, d: &Detail, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        // Whom to look at.
        let mut pick = r.cut_top(56.0);
        pick.h = 44.0;
        // Opponents stand next to each other here too, the own team on the left of every pair.
        let first = mine(d, &o.of).and_then(|m| d.sides.iter().position(|s| s.lines.iter().any(|l| l.seat == m.seat))).unwrap_or(0);
        let most = d.sides.iter().map(|s| s.lines.len()).max().unwrap_or(1).max(1);
        for (i, pair) in pick.columns(most, 8.0).into_iter().enumerate() {
            let pair = pair.center(114.0, pick.h);
            if d.lanes() {
                role_icon(q, i, pair, 18.0, p);
            }
            for (n, s) in d.sides.iter().enumerate() {
                let Some(l) = s.lines.get(i) else { continue };
                let a = rect(if n == first { pair.x } else { pair.right() - 38.0 }, pair.y + 2.0, 38.0, 38.0);
                if l.seat == o.seat {
                    q.fill(a.inset(-3.0, -3.0), 15.0, p.accent);
                }
                pics.draw(q, &Pic::Champ(self.champ(l.champ).0), a, 12.0, p);
                hits.push(Hit { at: a, radius: 12.0, act: Act::Seat(l.seat) });
            }
        }
        let Some((side, l)) = d.sides.iter().find_map(|s| s.lines.iter().find(|l| l.seat == o.seat).map(|l| (s, l))) else { return };
        let mark = Mark::of(d, l.seat);
        let mins = (o.of.seconds as f32 / 60.0).max(1.0);

        let mut head = r.cut_top(78.0);
        r.cut_top(8.0);
        q.fill(head, 20.0, p.card);
        head = head.inset(16.0, 12.0);
        let (key, champ) = self.champ(l.champ);
        pics.draw(q, &Pic::Champ(key), head.cut_left(54.0), 17.0, p);
        head.cut_left(14.0);
        if let Some(m) = &mark {
            badge(q, head.cut_right(60.0), m, p);
            head.cut_right(12.0);
        }
        if !l.name.is_empty() {
            let b = head.cut_right(76.0);
            let b = rect(b.x, b.cy() - 16.0, 76.0, 32.0);
            q.fill(b, 16.0, p.track);
            q.text("Profile", b, style(12.0, 600, p.text).center());
            hits.push(Hit { at: b, radius: 16.0, act: Act::Find(l.name.clone()) });
            head.cut_right(16.0);
        }
        let mut x = head.right();
        for (pic, n) in [(self.names.spell(l.spells.1), l.spells.1), (self.names.spell(l.spells.0), l.spells.0), (self.names.rune(l.second), l.second), (self.names.rune(l.keystone), l.keystone)] {
            if n > 0 {
                x -= 32.0;
                pics.draw(q, &pic, rect(x, head.cy() - 14.0, 28.0, 28.0), 9.0, p);
            }
        }
        head.w = x - head.x - 8.0;
        let mut up = head.cut_top(28.0);
        let name = if l.name.is_empty() { champ.as_str() } else { l.name.as_str() };
        let w = q.measure(name, 18.0, 600) + 12.0;
        q.text(name, up.cut_left(w.min(up.w)), style(18.0, 600, p.text));
        q.text(&format!("{champ}  \u{00B7}  {} / {} / {}  \u{00B7}  {}", l.kda.0, l.kda.1, l.kda.2, ratio(l.kda.0, l.kda.1, l.kda.2)), head, style(13.0, 400, p.dim));

        // The numbers. Next to one's own stands what is usual for them.
        let own = mine(d, &o.of).is_some_and(|m| m.seat == l.seat);
        let usual = match &self.look {
            Look::Done(pr) if own => pr.matches.as_ref().map(|m| Usual::of(m)).filter(|u| u.games >= 5),
            _ => None,
        };
        let per = |v: u32| v as f32 / mins;
        let than = |now: f32, u: Option<f32>, digits: usize| match u {
            Some(u) => (format!("usually {u:.digits$}"), Some(now >= u)),
            None => (String::new(), None),
        };
        let team = |s: String| (s, None);
        let multi = ["\u{2013}", "\u{2013}", "Double", "Triple", "Quadra", "Penta"][l.multi.min(5) as usize];
        let (cs, gold, dmg, vis) = (per(l.cs), per(l.gold), per(l.damage), per(l.vision));
        let tiles: [(&str, String, (String, Option<bool>)); 12] = [
            ("Part in kills", percent(side.part(l)), team(format!("of {} kills", side.kills()))),
            ("Damage / min", format!("{dmg:.0}"), than(dmg, usual.map(|u| u.damage), 0)),
            ("Gold / min", format!("{gold:.0}"), than(gold, usual.map(|u| u.gold), 0)),
            ("CS / min", format!("{cs:.1}"), than(cs, usual.map(|u| u.cs), 1)),
            ("Share of damage", percent(l.damage as f32 / side.sum(|l| l.damage)), team(format!("{} to champions", thousands(l.damage as i64)))),
            ("Damage taken", percent(l.taken as f32 / side.sum(|l| l.taken)), team(format!("{} for the team", thousands(l.taken as i64)))),
            ("Share of gold", percent(l.gold as f32 / side.sum(|l| l.gold)), team(format!("{} in all", thousands(l.gold as i64)))),
            ("Vision / min", format!("{vis:.2}"), than(vis, usual.map(|u| u.vision), 2)),
            ("To objectives", thousands(l.objectives as i64), team("towers, dragons, Baron".into())),
            ("Wards", format!("{} / {}", l.wards.0, l.wards.1), team(format!("placed / cleared, {} control", l.wards.2))),
            ("Crowd control", format!("{} s", l.cc), team("others held in place".into())),
            ("Best streak", multi.into(), team(if l.first_blood { "and first blood".into() } else { "kills at once".into() })),
        ];
        for row in tiles.chunks(4) {
            let cells = r.cut_top(TILE).columns(4, 8.0);
            r.cut_top(8.0);
            for ((name, v, (more, good)), a) in row.iter().zip(cells) {
                q.fill(a, 16.0, p.card);
                let mut a = a.inset(14.0, 8.0);
                q.text(name, a.cut_top(15.0), style(11.0, 400, p.dim));
                q.text(v, a.cut_top(20.0), style(16.0, 600, p.text));
                q.text(more, a, style(11.0, 400, match good { Some(true) => p.good, Some(false) => p.warn, None => p.faint }));
            }
        }
        r.cut_top(12.0);

        let Some(foe) = d.rival(l.seat) else { return };
        let mut c = r.cut_top(26.0 + 32.0 + 7.0 * 30.0 + 96.0 + 24.0);
        q.fill(c, 20.0, p.card);
        c = c.inset(18.0, 12.0);
        card_title(q, &mut c, "Against the lane opponent", p);
        let names = c.cut_top(32.0);
        for (who, left) in [(l, true), (foe, false)] {
            let (key, name) = self.champ(who.champ);
            let i = if left { rect(names.x, names.y, 26.0, 26.0) } else { rect(names.right() - 26.0, names.y, 26.0, 26.0) };
            pics.draw(q, &Pic::Champ(key), i, 8.0, p);
            let t = rect(names.x + 34.0, names.y, names.w - 68.0, 26.0);
            q.text(&name, t, if left { style(13.0, 600, p.text) } else { style(13.0, 600, p.text).right() });
        }
        let whole: fn(f32) -> String = |v| thousands(v as i64);
        let few: fn(f32) -> String = |v| format!("{v:.0}");
        let kda = |l: &Line| (l.kda.0 + l.kda.2) as f32 / l.kda.1.max(1) as f32;
        duel(q, &mut c, &[
            ("Score", l.score, foe.score, |v| format!("{v:.1}"), false),
            ("KDA", kda(l), kda(foe), |v| format!("{v:.2}"), false),
            ("Damage", l.damage as f32, foe.damage as f32, whole, false),
            ("Damage taken", l.taken as f32, foe.taken as f32, whole, false),
            ("Gold", l.gold as f32, foe.gold as f32, whole, false),
            ("CS", l.cs as f32, foe.cs as f32, few, false),
            ("Vision", l.vision as f32, foe.vision as f32, few, false),
        ], p);
        c.cut_top(10.0);
        let story = match &o.story {
            None => return q.text("Reading the early game\u{2026}", c.cut_top(60.0), style(12.0, 400, p.faint).center()),
            Some(None) => return q.text("The client kept no timeline of this match.", c.cut_top(60.0), style(12.0, 400, p.faint).center()),
            Some(Some(s)) => s,
        };
        for (a, minute) in c.cut_top(70.0).columns(3, 8.0).into_iter().zip([5, 10, 15]) {
            q.fill(a, 14.0, p.track.alpha(p.track.a * 0.5));
            let mut a = a.inset(14.0, 7.0);
            q.text(&format!("At {minute} min"), a.cut_top(16.0), style(11.0, 400, p.dim));
            let Some(Purses { gold, xp, cs }) = story.ahead(l.seat, foe.seat, minute) else {
                q.text("Over by then", a, style(12.0, 400, p.faint));
                continue;
            };
            q.text(&format!("{} gold", signed(gold)), a.cut_top(21.0), style(14.0, 600, crate::overlay::colour(gold, p)));
            q.text(&format!("{cs:+} CS  \u{00B7}  {} XP", signed(xp)), a, style(11.0, 400, p.dim));
        }
    }

    // ---------- minute by minute ----------

    pub fn story_height(&self, o: &Opened) -> f32 {
        match &o.story {
            Some(Some(s)) => 30.0 + s.events.len() as f32 * MOMENT + 30.0,
            _ => 300.0,
        }
    }
    pub fn paint_story(&self, q: &mut Painter, mut r: Rect, o: &Opened, d: &Detail, p: &Palette, pics: &mut Pics) {
        let s = match &o.story {
            None => return empty(q, r, '\u{E895}', "Reading the timeline\u{2026}", "The client takes a few seconds for this.", p),
            Some(None) => return empty(q, r, '\u{E823}', "No timeline", "The client kept none of this match.", p),
            Some(Some(s)) => s,
        };
        let us = d.sides.iter().find(|s| s.id == 100).is_some_and(|s| s.win == o.of.win);
        let mut head = r.cut_top(30.0);
        q.text("Good for this team", head.cut_left(head.w / 2.0), style(12.0, 600, p.good));
        q.text("Good for the others", head, style(12.0, 600, p.bad).right());
        let champ = |seat: u32| d.sides.iter().flat_map(|s| &s.lines).find(|l| l.seat == seat).map(|l| self.champ(l.champ));
        let me = mine(d, &o.of).map(|l| l.seat);
        let all = rect(r.x, r.y, r.w, s.events.len() as f32 * MOMENT);
        q.fill(rect(all.cx() - 0.5, all.y, 1.0, all.h), 0.5, p.line);
        for e in &s.events {
            let row = r.cut_top(MOMENT);
            if !q.sees(row) {
                continue;
            }
            let ours = e.blue == us;
            let col = if ours { p.good } else { p.bad };
            let t = rect(row.cx() - 26.0, row.cy() - 10.0, 52.0, 20.0);
            q.fill(t, 10.0, p.solid);
            q.fill(t, 10.0, p.card);
            q.text(&clock(e.secs), t, style(11.0, 600, p.dim).center());
            let mut a = if ours { rect(row.x, row.y + 2.0, t.x - 10.0 - row.x, MOMENT - 4.0) } else { rect(t.right() + 10.0, row.y + 2.0, row.right() - t.right() - 10.0, MOMENT - 4.0) };
            let there = me.is_some_and(|m| matches!(&e.what, What::Kill(k, v, h) if *k == m || *v == m || h.contains(&m)));
            if there {
                q.fill(a, 12.0, p.accent.alpha(0.12));
            }
            a = a.inset(6.0, 0.0);
            // Everything is laid out from the middle outwards.
            let mut take = |w: f32| if ours { a.cut_right(w) } else { a.cut_left(w) };
            match &e.what {
                What::Big(name) => {
                    let i = take(24.0);
                    q.circle(i.cx(), i.cy(), 5.0, col);
                    let t = style(13.0, 600, p.text);
                    q.text(name, take(220.0), if ours { t.right() } else { t });
                }
                What::Kill(k, v, h) => {
                    let face = |q: &mut Painter, pics: &mut Pics, a: Rect, seat: u32, size: f32, dim: bool| {
                        let b = a.center(size, size);
                        match champ(seat) {
                            Some((key, _)) => pics.draw(q, &Pic::Champ(key), b, size * 0.32, p),
                            None => q.icon('\u{E7FC}', b, 12.0, p.faint),
                        }
                        if dim {
                            q.fill(b, size * 0.32, Color::BLACK.alpha(0.45));
                        }
                    };
                    face(q, pics, take(28.0), *k, 24.0, false);
                    q.icon(if ours { '\u{E76B}' } else { '\u{E76C}' }, take(16.0), 8.0, col);
                    face(q, pics, take(28.0), *v, 24.0, true);
                    if !h.is_empty() {
                        let t = take(44.0);
                        q.text("with", t, style(11.0, 400, p.faint).center());
                    }
                    for x in h {
                        face(q, pics, take(21.0), *x, 18.0, false);
                    }
                }
            }
        }
    }

    // ---------- how a champion is played ----------

    pub fn build_height(&self, champ: i32, role: u8) -> f32 {
        let c = self.tiers.count(champ, role);
        let strip = if self.tiers.roles(champ).len() > 1 { ROLES } else { 0.0 };
        strip + 52.0 + 44.0 + 96.0 + 12.0 + if c.is_some_and(|c| !c.runes.is_empty() || !c.items.is_empty()) { 372.0 + 12.0 + 26.0 + 5.0 * 38.0 + 36.0 + 40.0 } else { 260.0 }
    }
    pub fn paint_build(&self, q: &mut Painter, mut r: Rect, champ: i32, role: u8, picking: bool, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        let t = &self.tiers;
        let mut head = r.cut_top(52.0);
        head.h = 42.0;
        if picking {
            q.text("Your pick", head, style(14.0, 600, p.dim));
        } else {
            back_button(q, &mut head, p, hits);
        }
        self.ranks(q, r.cut_top(44.0), p, hits);
        let (key, name) = self.champ(champ);
        let mut c = r.cut_top(96.0);
        r.cut_top(12.0);
        q.fill(c, 20.0, p.card);
        c = c.inset(18.0, 16.0);
        pics.draw(q, &Pic::Champ(key), c.cut_left(64.0), 20.0, p);
        c.cut_left(16.0);
        let row = t.list(role).into_iter().find(|r| r.champ == champ);
        let mut n = c.cut_left((c.w * 0.32).max(150.0));
        n.cut_top(6.0);
        let mut up = n.cut_top(30.0);
        if let Some(r) = &row {
            let col = tier_colour(r.tier);
            let b = up.cut_left(28.0);
            let b = rect(b.x, b.cy() - 11.0, 22.0, 22.0);
            q.fill(b, 8.0, col.alpha(0.2));
            q.text(&r.tier.to_string(), b, style(13.0, 700, if p.dark { col } else { col.mix(Color::BLACK, 0.4) }).center());
        }
        q.text(&name, up, style(20.0, 600, p.text));
        q.text(if role < 5 { ROLE_NAMES[role as usize] } else { "" }, n, style(13.0, 400, p.dim));
        let roles = t.roles(champ);
        if roles.len() > 1 {
            // Every role it is played in, with how it does there. One click shows the build for it.
            let all: u32 = roles.iter().filter_map(|r| t.count(champ, *r)).map(|k| k.games).sum();
            let line = r.cut_top(ROLES);
            for (a, one) in rect(line.x, line.y, line.w, ROLES - 12.0).columns(roles.len(), 8.0).into_iter().zip(&roles) {
                let Some(k) = t.count(champ, *one) else { continue };
                let on = *one == role;
                q.fill(a, 16.0, if on { p.accent.alpha(0.16) } else { p.card });
                hits.push(Hit { at: a, radius: 16.0, act: Act::Champ(champ, *one) });
                let mut c = a.inset(14.0, 8.0);
                let win = k.wins as f32 / k.games.max(1) as f32;
                let mut up = c.cut_top(20.0);
                q.text(&format!("{:.1}%", win * 100.0), up.cut_right(52.0), style(13.0, 600, if k.games < 20 { p.dim } else { rate_colour(win, p) }).right());
                q.text(ROLE_NAMES[*one as usize], up, style(13.0, 600, if on { p.accent } else { p.text }));
                let few = if a.w > 150.0 { format!("  \u{00B7}  {} games", k.games) } else { String::new() };
                q.text(&format!("{} here{few}", percent(k.games as f32 / all.max(1) as f32)), c, style(11.0, 400, p.dim));
            }
        }
        let count = t.count(champ, role);
        let Some(k) = count.filter(|k| k.games > 0) else {
            let text = if self.has_key || self.has_invite { "It shows up as soon as some matches with it are counted." } else { "Connect on the tier list page to see builds." };
            return empty(q, r, '\u{E9D2}', "Nothing counted yet", text, p);
        };
        let win = k.wins as f32 / k.games as f32;
        let pick = k.games as f32 / t.matches.max(1) as f32;
        for ((n, v, col), mut a) in [("Win rate", win, rate_colour(win, p)), ("Pick rate", pick, p.text), ("Ban rate", t.ban(champ), p.text), ("Games", -1.0, p.text)].into_iter().zip(c.columns(4, 0.0)) {
            a.cut_top(8.0);
            q.text(&if v < 0.0 { k.games.to_string() } else { format!("{:.1}%", v * 100.0) }, a.cut_top(26.0), style(18.0, 600, col).center());
            q.text(n, a.cut_top(18.0), style(11.0, 400, p.dim).center());
        }
        if k.runes.is_empty() && k.items.is_empty() {
            return empty(q, r, '\u{E9D2}', "Builds are on their way", "These matches were counted before Ambush.GG looked at builds. New ones fill this in.", p);
        }
        let mut two = r.cut_top(372.0);
        r.cut_top(12.0);
        let left = two.cut_left((two.w - 12.0) / 2.0);
        two.cut_left(12.0);
        self.runes(q, left, k, &name, p, pics, hits);
        self.items(q, two, k, p, pics);
        self.foes(q, r.cut_top(26.0 + 5.0 * 38.0 + 36.0), k, role, p, pics, hits);
        let few = if k.games < 100 { "Few games so far, so take the win rates with a grain of salt.  " } else { "" };
        q.text(&format!("{few}Patch {}, {} Solo queue, {}.", t.patch, t.ranks(), t.region), r.cut_top(36.0), style(12.0, 400, p.faint).center());
    }
    #[allow(clippy::too_many_arguments)]
    fn runes(&self, q: &mut Painter, a: Rect, k: &Count, name: &str, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        q.fill(a, 20.0, p.card);
        let mut c = a.inset(18.0, 14.0);
        card_title(q, &mut c, "Runes", p);
        for (i, (page, rec)) in best(&k.runes, 2).into_iter().enumerate() {
            let ids: Vec<u32> = page.split(',').filter_map(|n| n.parse().ok()).collect();
            let [_, second, r @ ..] = &ids[..] else { continue };
            if r.len() != 6 {
                continue;
            }
            let mut b = c.cut_top(104.0);
            let mut line = b.cut_top(46.0);
            let use_it = line.cut_right(64.0);
            let use_it = rect(use_it.x, use_it.cy() - 16.0, 64.0, 32.0);
            q.fill(use_it, 16.0, if i == 0 { p.accent } else { p.track });
            q.text("Use", use_it, style(13.0, 600, if i == 0 { p.on_accent } else { p.text }).center());
            hits.push(Hit { at: use_it, radius: 16.0, act: Act::Runes(name.to_string(), page.clone(), best(&k.shards, 1).first().map_or("5008,5008,5001".into(), |s| s.0.clone())) });
            pics.draw(q, &self.names.rune(r[0]), rect(line.x, line.y, 42.0, 42.0), 21.0, p);
            let mut x = line.x + 50.0;
            for id in &r[1..4] {
                pics.draw(q, &self.names.rune(*id), rect(x, line.y + 8.0, 26.0, 26.0), 13.0, p);
                x += 30.0;
            }
            x += 10.0;
            pics.draw(q, &self.names.rune(*second), rect(x, line.y + 11.0, 20.0, 20.0), 10.0, p);
            x += 26.0;
            for id in &r[4..6] {
                pics.draw(q, &self.names.rune(*id), rect(x, line.y + 8.0, 26.0, 26.0), 13.0, p);
                x += 30.0;
            }
            let rune = self.names.runes.get(&r[0]).map_or("", |r| r.0.as_str());
            q.text(rune, b.cut_top(20.0), style(13.0, 600, p.text));
            rates(q, b.cut_top(18.0), rec, k.games, p);
        }
        if !self.rune_note.is_empty() {
            q.text(self.rune_note, rect(a.x + 18.0, a.bottom() - 112.0, a.w - 36.0, 18.0), style(12.0, 500, p.accent));
        }
        let mut s = rect(a.x + 18.0, a.bottom() - 92.0, a.w - 36.0, 80.0);
        card_title(q, &mut s, "Spells", p);
        for ((pair, rec), mut b) in best(&k.spells, 2).into_iter().zip(s.columns(2, 10.0)) {
            for id in pair.split(',').filter_map(|n| n.parse().ok()) {
                let i = b.cut_left(34.0);
                pics.draw(q, &self.names.spell(id), rect(i.x, i.y + 4.0, 30.0, 30.0), 9.0, p);
            }
            b.cut_left(6.0);
            q.text(&format!("{} wins", percent(rec.1 as f32 / rec.0 as f32)), rect(b.x, b.y + 2.0, b.w, 18.0), style(12.0, 600, p.text));
            q.text(&format!("{} of games", percent(rec.0 as f32 / k.games as f32)), rect(b.x, b.y + 19.0, b.w, 16.0), style(11.0, 400, p.dim));
        }
    }
    fn items(&self, q: &mut Painter, a: Rect, k: &Count, p: &Palette, pics: &mut Pics) {
        q.fill(a, 20.0, p.card);
        let mut c = a.inset(18.0, 14.0);
        let group = |n: &std::collections::HashMap<u32, String>, most: usize| -> Vec<(u32, Record)> {
            let mut v: Vec<(u32, Record)> = k.items.iter().filter(|i| n.contains_key(i.0)).map(|(i, r)| (*i, *r)).collect();
            v.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(&b.0)));
            v.truncate(most);
            v
        };
        for (title, names, most) in [("Finished items", &self.names.finished, 6), ("Boots", &self.names.boots, 2)] {
            card_title(q, &mut c, title, p);
            for (id, rec) in group(names, most) {
                let mut row = c.cut_top(35.0);
                let i = row.cut_left(30.0);
                pics.draw(q, &Pic::Item(id), rect(i.x, i.cy() - 14.0, 28.0, 28.0), 8.0, p);
                row.cut_left(10.0);
                let win = rec.1 as f32 / rec.0 as f32;
                q.text(&percent(win), row.cut_right(42.0), style(13.0, 600, rate_colour(win, p)).right());
                q.text(&format!("in {}", percent(rec.0 as f32 / k.games as f32)), row.cut_right(64.0), style(12.0, 400, p.dim).right());
                q.text(&names[&id], row, style(13.0, 500, p.text));
            }
            c.cut_top(6.0);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn foes(&self, q: &mut Painter, a: Rect, k: &Count, role: u8, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        q.fill(a, 20.0, p.card);
        let mut c = a.inset(18.0, 14.0);
        let right = c.cut_right((c.w - 24.0) / 2.0);
        c.cut_right(24.0);
        let mut v: Vec<(i32, Record)> = k.foes.iter().filter(|f| f.1 .0 >= 3).map(|(c, r)| (*c, *r)).collect();
        v.sort_by(|a, b| fair(b.1, 20.0).total_cmp(&fair(a.1, 20.0)).then(a.0.cmp(&b.0)));
        let (good, bad): (Vec<_>, Vec<_>) = v.iter().partition(|f| f.1 .1 * 2 >= f.1 .0);
        let good: Vec<(i32, Record)> = good.into_iter().take(5).collect();
        let bad: Vec<(i32, Record)> = bad.into_iter().rev().take(5).collect();
        for (title, list, mut c) in [("Does well against", good, c), ("Has a hard time against", bad, right)] {
            card_title(q, &mut c, title, p);
            if list.is_empty() {
                q.text("Not enough games in this lane yet.", c.cut_top(30.0), style(12.0, 400, p.faint));
            }
            for (foe, rec) in list {
                let row = c.cut_top(38.0);
                hits.push(Hit { at: rect(row.x - 8.0, row.y + 1.0, row.w + 16.0, 36.0), radius: 12.0, act: Act::Champ(foe, role) });
                let mut row = row;
                let i = row.cut_left(30.0);
                let (key, name) = self.champ(foe);
                pics.draw(q, &Pic::Champ(key), rect(i.x, i.cy() - 14.0, 28.0, 28.0), 9.0, p);
                row.cut_left(10.0);
                let win = rec.1 as f32 / rec.0 as f32;
                q.text(&percent(win), row.cut_right(42.0), style(13.0, 600, rate_colour(win, p)).right());
                q.text(&format!("{} games", rec.0), row.cut_right(72.0), style(12.0, 400, p.dim).right());
                q.text(&name, row, style(13.0, 500, p.text));
            }
        }
    }

    // ---------- two players ----------

    pub fn versus_height(&self) -> f32 {
        52.0 + 50.0 + 96.0 + 12.0 + 26.0 + 9.0 * 30.0 + 36.0 + 12.0 + 26.0 + 3.0 * 44.0 + 40.0
    }
    pub fn paint_versus(&self, q: &mut Painter, mut r: Rect, d: &Profile, v: &Versus, p: &Palette, pics: &mut Pics, hits: &mut Vec<Hit>) {
        let mut head = r.cut_top(52.0);
        head.h = 42.0;
        back_button(q, &mut head, p, hits);
        q.text("Compare the last 20 matches", head, style(14.0, 600, p.dim));
        // With whom: you, and who was looked up lately.
        let mut row = r.cut_top(50.0);
        let shown = format!("{}#{}", d.name, d.tag);
        let mut all = vec![(String::new(), "Me".to_string())];
        all.extend(self.cfg.recent.iter().filter(|n| !n.eq_ignore_ascii_case(&shown)).map(|n| (n.clone(), n.clone())));
        for (name, text) in all {
            let w = q.measure(&text, 12.0, 500).ceil() + 26.0;
            if w > row.w {
                break;
            }
            let b = row.cut_left(w);
            row.cut_left(8.0);
            let b = rect(b.x, b.y + 4.0, w, 32.0);
            let on = name == v.with;
            q.fill(b, 16.0, if on { p.accent.alpha(0.2) } else { p.card });
            q.text(&text, b, style(12.0, 500, if on { p.accent } else { p.text }).center());
            hits.push(Hit { at: b, radius: 16.0, act: Act::Compare(name) });
        }
        let o = match &v.data {
            None => return empty(q, r, '\u{E895}', "Looking them up\u{2026}", "", p),
            Some(None) => return empty(q, r, '\u{E783}', "The client could not answer", "Pick somebody else, or try again in a moment.", p),
            Some(Some(o)) => o,
        };
        if o.puuid == d.puuid {
            return empty(q, r, '\u{E716}', "That is the same player", "Pick somebody above. Look a player up once and they appear there.", p);
        }
        let cards = r.cut_top(96.0).columns(2, 12.0);
        r.cut_top(12.0);
        for (who, a) in [d, o].into_iter().zip(cards) {
            q.fill(a, 20.0, p.card);
            let mut a = a.inset(16.0, 16.0);
            pics.draw(q, &Pic::Face(who.icon), a.cut_left(64.0), 20.0, p);
            a.cut_left(14.0);
            q.text(&who.name, a.cut_top(26.0), style(17.0, 600, p.text));
            let rank = who.solo.as_ref().map_or("Unranked".into(), |k| format!("{}  {} LP", rank_name(k), k.league_points));
            q.text(&rank, a.cut_top(20.0), style(13.0, 500, p.dim));
            let s = data::streak(who.matches.as_deref().unwrap_or_default());
            q.text(&match s { s if s > 1 => format!("{s} wins in a row"), s if s < -1 => format!("{} losses in a row", -s), _ => String::new() }, a, style(12.0, 400, if s > 0 { p.good } else { p.faint }));
        }
        let mut c = r.cut_top(26.0 + 9.0 * 30.0 + 28.0);
        r.cut_top(12.0);
        q.fill(c, 20.0, p.card);
        c = c.inset(20.0, 14.0);
        card_title(q, &mut c, "On average", p);
        let [a, b] = [d, o].map(|w| Usual::of(w.matches.as_deref().unwrap_or_default()));
        let one: fn(f32) -> String = |v| format!("{v:.1}");
        let whole: fn(f32) -> String = |v| format!("{v:.0}");
        let win = |u: &Usual| u.wins as f32 / u.games.max(1) as f32;
        let kda = |u: &Usual| (u.kda.0 + u.kda.2) / u.kda.1.max(0.1);
        duel(q, &mut c, &[
            ("Win rate", win(&a), win(&b), percent, false),
            ("KDA", kda(&a), kda(&b), |v| format!("{v:.2}"), false),
            ("Kills", a.kda.0, b.kda.0, one, false),
            ("Deaths", a.kda.1, b.kda.1, one, true),
            ("Assists", a.kda.2, b.kda.2, one, false),
            ("CS / min", a.cs, b.cs, one, false),
            ("Gold / min", a.gold, b.gold, whole, false),
            ("Damage / min", a.damage, b.damage, whole, false),
            ("Vision / min", a.vision, b.vision, |v| format!("{v:.2}"), false),
        ], p);
        let cards = r.cut_top(26.0 + 3.0 * 44.0 + 24.0).columns(2, 12.0);
        for (who, a) in [d, o].into_iter().zip(cards) {
            q.fill(a, 20.0, p.card);
            let mut a = a.inset(16.0, 12.0);
            card_title(q, &mut a, "Most played", p);
            for c in data::champions(who, Kind::All).into_iter().filter(|c| c.games > 0).take(3) {
                let mut row = a.cut_top(44.0);
                let i = row.cut_left(36.0);
                let (key, name) = self.champ(c.champ);
                pics.draw(q, &Pic::Champ(key), rect(i.x, i.cy() - 17.0, 34.0, 34.0), 11.0, p);
                row.cut_left(10.0);
                let win = c.wins as f32 / c.games as f32;
                q.text(&percent(win), row.cut_right(44.0), style(14.0, 600, rate_colour(win, p)).right());
                let mut t = rect(row.x, row.cy() - 18.0, row.w, 36.0);
                q.text(&name, t.cut_top(19.0), style(13.0, 600, p.text));
                q.text(&format!("{} games  \u{00B7}  {}", c.games, ratio(c.kda.0, c.kda.1, c.kda.2)), t, style(11.0, 400, p.dim));
            }
        }
    }
}

/// Somebody to compare the shown player with; an empty name is whoever is signed in.
pub struct Versus {
    pub with: String,
    pub data: Option<Option<Profile>>,
}

/// The most common ones. Most common rather than most won: with few games, luck wins that contest.
fn best(m: &std::collections::HashMap<String, Record>, n: usize) -> Vec<(String, Record)> {
    let mut v: Vec<_> = m.iter().map(|(k, r)| (k.clone(), *r)).collect();
    v.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(&b.0)));
    v.truncate(n);
    v
}
fn rates(q: &mut Painter, a: Rect, r: Record, of: u32, p: &Palette) {
    q.text(&format!("{} wins  \u{00B7}  taken in {}  \u{00B7}  {} games", percent(r.1 as f32 / r.0.max(1) as f32), percent(r.0 as f32 / of.max(1) as f32), r.0), a, style(12.0, 400, p.dim));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Side;
    fn line(seat: u32, score: f32) -> Line {
        Line { seat, score, ..Default::default() }
    }
    #[test]
    fn the_best_of_each_team_gets_a_word() {
        let d = Detail { sides: vec![Side { win: true, lines: vec![line(1, 6.0), line(2, 5.0)], ..Default::default() }, Side { lines: vec![line(6, 7.0), line(7, 1.0)], ..Default::default() }] };
        let w = |s| Mark::of(&d, s).unwrap().word();
        assert_eq!([w(1), w(2), w(6), w(7)], ["MVP", "3rd", "ACE", "4th"]);
        assert_eq!(Mark::of(&d, 9), None);
    }
    #[test]
    fn notes_only_say_what_is_known() {
        let m = |id: i64, champ, win| Match { id, champ, win, seconds: 1800, queue_id: 420, ..Default::default() };
        let d = Profile { matches: Some(vec![m(9, 1, true), m(8, 1, true), m(7, 2, true), m(6, 2, false)]), mastery: [(2, (30, 1))].into(), ..Default::default() };
        let say = |c| notes(&d, c, None).into_iter().map(|n| n.0).collect::<Vec<_>>().join("|");
        assert_eq!(say(2), "2 lately on this|3W 1L|3 wins in a row|Mastery 30");
        assert_eq!(say(5), "New to this champion|3W 1L|3 wins in a row");
        assert!(notes(&Profile::default(), 1, Some(1)).is_empty());
        // Without any mastery the client did not tell, so nobody is called new.
        let quiet = Profile { mastery: Default::default(), ..d.clone() };
        assert!(notes(&quiet, 5, None).iter().all(|n| n.1 != Tone::Odd));
    }
    fn played(ids: &[(i64, bool)]) -> Profile {
        Profile { seen: ids.iter().map(|(id, win)| data::Seen { id: *id, at: *id, champ: 1, queue: 420, win: *win, kda: (0, 0, 0), cs: 0, secs: 1800 }).collect(), ..Default::default() }
    }
    #[test]
    fn who_shares_matches_belongs_together() {
        let a = played(&[(1, true), (2, true), (3, false), (4, true)]);
        let b = played(&[(1, true), (2, true), (3, false), (9, true)]);
        // Two together, and one against each other.
        let c = played(&[(20, true), (21, false), (4, false)]);
        let d = played(&[(20, true), (21, false), (30, true)]);
        // Met once: chance.
        let e = played(&[(30, true), (1, true)]);
        let v = bonds(&[Some(&a), Some(&c), Some(&b), Some(&d), Some(&e)], 0);
        assert_eq!(v[0], Some(Bond { with: vec![2], games: 3, wins: 2, sure: true, group: 0 }));
        assert_eq!((v[2].as_ref().unwrap().with[0], v[2].as_ref().unwrap().group), (0, 0));
        assert_eq!(v[1], Some(Bond { with: vec![3], games: 2, wins: 1, sure: false, group: 1 }));
        assert_eq!(v[4], None);
        let names: Vec<String> = ["Ahri", "Jinx", "Vi", "Lulu", "Zed"].map(String::from).into();
        assert_eq!(v[0].as_ref().unwrap().text(&names), "Duo with Vi  67% of 3");
        assert_eq!(v[1].as_ref().unwrap().text(&names), "Maybe duo with Lulu  1W 1L");
        // Whoever is not known is in no group.
        assert_eq!(bonds(&[Some(&a), None], 0), [None, None]);
    }
    #[test]
    fn a_group_counts_what_all_of_them_played() {
        let a = played(&[(1, true), (2, true), (3, false), (4, true)]);
        let b = played(&[(1, true), (2, true), (3, false), (5, true), (6, true), (7, true)]);
        let c = played(&[(5, true), (6, true), (7, true), (1, true)]);
        let v = bonds(&[Some(&a), Some(&b), Some(&c)], 2);
        assert_eq!(v[2], Some(Bond { with: vec![0, 1], games: 1, wins: 1, sure: true, group: 2 }));
        assert_eq!(v[0].as_ref().unwrap().text(&[]), "Group of 3  1W 0L");
    }
    #[test]
    fn mates_are_counted_from_the_matches() {
        let k = Mark { score: 5.0, place: 1, win: true, best: false, part: 0.5 };
        let m = |id, win| Match { id, win, started: id * 10, ..Default::default() };
        let marks = [(1, vec![("A#1", 7), ("B#1", 8)]), (2, vec![("A#1", 9), ("C#1", 8)]), (3, vec![("A#1", 9), ("B#1", 8)])];
        let marks = marks.into_iter().map(|(id, v)| (id, (k, v.into_iter().map(|(n, c)| (n.to_string(), c)).collect()))).collect();
        let v = mates(&[m(3, true), m(2, false), m(1, true), m(4, true)], &marks);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0], Mate { name: "A#1".into(), games: 3, wins: 2, last: 30, champ: 9 });
        assert_eq!((v[1].games, v[1].wins), (2, 2));
    }
    #[test]
    fn habits_come_from_games_with_roles() {
        // Ten games: eight mid on champion 1, one top and one support on others. ARAM says nothing.
        let m = |id: i64, champ, role| Match { id, champ, role, seconds: 1800, queue_id: 420, ..Default::default() };
        let mut v: Vec<Match> = (0..8).map(|i| m(i, 1, Some(2))).collect();
        v.extend([m(8, 2, Some(0)), m(9, 3, Some(4))]);
        v.extend((10..20).map(|i| m(i, 50 + i as i32, None)));
        let d = Profile { matches: Some(v), mastery: [(1, (9, 90_000)), (2, (5, 20_000))].into(), ..Default::default() };
        let first = |c, r| notes(&d, c, r).into_iter().take(2).collect::<Vec<_>>();
        assert_eq!(first(1, Some(2)), [("Main role".to_string(), Tone::Sure), ("One-trick".into(), Tone::Sure)]);
        assert_eq!(first(2, Some(0)), [("Off-role, usually Mid".to_string(), Tone::Odd), ("Off their one-trick".into(), Tone::Odd)]);
        // Where the role is not known, nothing is said about it.
        assert_eq!(first(2, None)[0].0, "1 lately on this");
        // And six games are the least to go by.
        let few = Profile { matches: Some((0..5).map(|i| m(i, 1, Some(2))).collect()), ..Default::default() };
        assert!(notes(&few, 1, Some(0)).iter().all(|n| !n.0.contains("role")));
    }
}
