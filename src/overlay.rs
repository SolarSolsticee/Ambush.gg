//! The strip above the game: one piece of glass that grows when the scoreboard is open.
//! It is an ordinary window that lies on top. Nothing touches the game itself.
use crate::data::{Config, Pic};
use crate::live::{clock, signed, thousands, Game, Timer, What, When, LANE_NAMES};
use crate::look::{style, Aligned, Pics};
use smooth_compose::{Backdrop, Gfx, Glass, GlassStyle, Layer, Painter, Shape};
use smooth_motion::Motion;
use smooth_shapes::color::{rgb, Color, Palette};
use smooth_shapes::{rect, Rect};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;

const W: f32 = 860.0;
const H: f32 = 190.0;
/// Room for the shadow.
const TOP: f32 = 26.0;
const STRIP: f32 = 44.0;
const LANES: f32 = 78.0;

pub struct Overlay {
    pub hwnd: HWND,
    _target: DesktopWindowTarget,
    gfx: Rc<Gfx>,
    glass: Glass,
    strip: Layer,
    lanes: Layer,
    scale: f32,
    styled: bool,
    shown: bool,
    open: bool,
    said: String,
    width: f32,
    /// The game time when it was last heard, and when that was.
    heard: Option<(f64, Instant)>,
}

fn hue(w: What) -> Color {
    match w {
        What::Dragon => rgb(0xfb923c),
        What::Elder => rgb(0x7dd3fc),
        What::Grubs => rgb(0xa78bfa),
        What::Herald => rgb(0xc084fc),
        What::Baron => rgb(0xe879f9),
        What::EnemyInhib => rgb(0x4ade80),
        What::OurInhib => rgb(0xf87171),
    }
}

/// What a timer says: its text, how full the ring is, and whether it is close.
pub fn say(t: &Timer, now: f64) -> (String, f32, bool) {
    match t.when {
        When::Up => ("Up".into(), 1.0, true),
        When::At(at) if at <= now => ("Up".into(), 1.0, true),
        When::At(at) => (clock(at - now), (1.0 - (at - now) / t.what.cycle()).clamp(0.0, 1.0) as f32, at - now <= 30.0),
    }
}

pub fn colour(diff: i64, p: &Palette) -> Color {
    match diff {
        0 => p.dim,
        d if d > 0 => p.good,
        _ => p.bad,
    }
}

impl Overlay {
    pub fn new(gfx: &Rc<Gfx>, hwnd: HWND, target: DesktopWindowTarget) -> Result<Overlay> {
        let root = gfx.compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let glass = Glass::new(gfx, (W, H))?;
        glass.set_anchor(0.5, 0.0)?;
        root.Children()?.InsertAtTop(&glass.root)?;
        let (strip, lanes) = (gfx.layer()?, gfx.layer()?);
        glass.content.Children()?.InsertAtTop(&strip.visual)?;
        glass.content.Children()?.InsertAtTop(&lanes.visual)?;
        lanes.visual.SetOpacity(0.0)?;
        Ok(Overlay { hwnd, _target: target, gfx: gfx.clone(), glass, strip, lanes, scale: 0.0, styled: false, shown: false, open: false, said: String::new(), width: 0.0, heard: None })
    }
    pub fn shown(&self) -> bool {
        self.shown
    }
    pub fn restyle(&mut self) {
        (self.styled, self.scale) = (false, 0.0);
    }
    pub fn hear(&mut self, g: &Game) {
        self.heard = Some((g.time, Instant::now()));
    }
    pub fn now(&self, g: &Game) -> f64 {
        // Between two answers the clock runs on, but not through a pause.
        self.heard.map_or(g.time, |(t, at)| t + at.elapsed().as_secs_f64().min(1.5))
    }
    fn size(&self) -> (i32, i32) {
        ((W * self.scale) as i32, (H * self.scale) as i32)
    }
    /// The window's place for a strip whose top centre is at `at` of `game`.
    fn place(&self, game: RECT, at: (f32, f32)) -> (i32, i32) {
        let (gw, gh) = ((game.right - game.left) as f32, (game.bottom - game.top) as f32);
        let x = game.left as f32 + gw * at.0 - W * self.scale / 2.0;
        let y = game.top as f32 + gh * at.1 - TOP * self.scale;
        (x.round() as i32, y.round() as i32)
    }
    /// The other way round, after it was dragged.
    pub fn share(&self, game: RECT) -> (f32, f32) {
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let x = r.left as f32 + W * self.scale / 2.0 - game.left as f32;
        let y = r.top as f32 + TOP * self.scale - game.top as f32;
        ((x / (game.right - game.left).max(1) as f32).clamp(0.0, 1.0), (y / (game.bottom - game.top).max(1) as f32).clamp(0.0, 0.95))
    }
    /// Whether a point on the screen is on the glass.
    pub fn hit(&self, x: i32, y: i32) -> bool {
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        self.glass.target().rect.contains((x - r.left) as f32, (y - r.top) as f32)
    }
    pub fn hide(&mut self, m: &Motion) {
        if std::mem::replace(&mut self.shown, false) {
            let _ = self.glass.pop_out(m.content_out());
        }
    }
    /// Finish hiding.
    pub fn tick(&mut self) {
        let _ = self.glass.tick(Instant::now());
        if !self.shown && !self.glass.leaving() && unsafe { IsWindowVisible(self.hwnd) }.as_bool() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(&mut self, g: &Game, open: bool, moving: bool, area: RECT, dpi: f32, cfg: &Config, pics: &mut Pics, m: &Motion) -> Result<()> {
        let p = Palette::new(true, rgb(0x5eeabe), 0.8);
        let scale = dpi * [0.85, 1.0, 1.25][cfg.size.min(2) as usize];
        if scale != self.scale || !self.styled {
            (self.scale, self.styled) = (scale, true);
            self.said.clear();
            // Live blur would make the graphics card blur the game in every frame, so: tinted, not blurred.
            let clear = Palette { solid: p.solid.alpha(0.0), ..p };
            self.glass.resize_overlay(W * scale, H * scale)?;
            self.glass.style(&GlassStyle::new(&self.gfx, Backdrop::Solid, scale * 0.7, 0.55)?, &clear)?;
        }
        let now = self.now(g);
        let lanes = open && g.lanes;
        let said = format!("{:?}{:?}{:?}{lanes}{}{}", g.gold(), g.timers.iter().map(|t| say(t, now).0).collect::<Vec<_>>(), (g.cs_per_min * 10.0) as i32, cfg.cs, pics.generation());
        let first = !self.shown;
        if said != self.said || self.strip.stale() {
            self.said = said;
            let w = strip_width(&self.gfx, g, now, cfg.cs);
            let left = |w: f32| ((W - w) / 2.0 * scale).round();
            self.strip.paint(w, STRIP, scale, |q| paint_strip(q, g, now, cfg.cs, &p))?;
            self.strip.visual.SetOffset(windows_numerics::Vector3 { X: left(w), Y: (TOP * scale).round(), Z: 0.0 })?;
            let wide = if lanes { w.max(560.0) } else { w };
            if lanes {
                self.lanes.paint(wide, LANES, scale, |q| paint_lanes(q, g, &p, pics))?;
                self.lanes.visual.SetOffset(windows_numerics::Vector3 { X: left(wide), Y: ((TOP + STRIP) * scale).round(), Z: 0.0 })?;
            }
            self.width = wide;
        }
        let tall = if lanes { STRIP + LANES } else { STRIP };
        let shape = Shape { rect: rect((W - self.width) / 2.0, TOP, self.width, tall).scale(scale), radius: 22.0 * scale };
        if self.glass.target() != shape {
            if first && !moving {
                // It unfolds from its middle to both sides.
                let s = shape.rect;
                self.glass.move_to(Shape { rect: rect(s.cx() - s.h, s.y, s.h * 2.0, s.h), ..shape }, None)?;
            }
            let spring = if first && moving { None } else if lanes || first { m.panel() } else { m.retreat() };
            self.glass.move_to(shape, spring)?;
        }
        if self.open != lanes {
            self.open = lanes;
            let time = if lanes { m.content_in() } else { m.content_out() };
            smooth_compose::glass::fade(&self.lanes.visual, None, lanes as u8 as f32, time, Duration::ZERO)?;
        }
        unsafe {
            let (w, h) = self.size();
            if first {
                let (x, y) = self.place(area, cfg.at);
                SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
                self.shown = true;
                let r = shape.rect;
                self.glass.pop_in((r.cx(), r.y), m.popover())?;
            } else if !moving {
                let (x, y) = self.place(area, cfg.at);
                let mut r = RECT::default();
                GetWindowRect(self.hwnd, &mut r)?;
                if (r.left, r.top, r.right - r.left, r.bottom - r.top) != (x, y, w, h) {
                    SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE)?;
                }
            }
        }
        Ok(())
    }
}

/// The gold difference of every lane, in a column that lies on the game's own scoreboard.
/// How big that is depends on the player's HUD, so the column can be dragged and its rows spread.
pub struct Board {
    pub hwnd: HWND,
    _target: DesktopWindowTarget,
    layer: Layer,
    shown: bool,
    said: String,
}
impl Board {
    pub fn new(gfx: &Rc<Gfx>, hwnd: HWND, target: DesktopWindowTarget) -> Result<Board> {
        let root = gfx.compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let layer = gfx.layer()?;
        root.Children()?.InsertAtTop(&layer.visual)?;
        Ok(Board { hwnd, _target: target, layer, shown: false, said: String::new() })
    }
    pub fn hide(&mut self) {
        if std::mem::replace(&mut self.shown, false) {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
    pub fn show(&mut self, g: &Game, moving: bool, game: RECT, at: (f32, f32, f32)) -> Result<()> {
        // The numbers are about our team, so they stand on its side.
        let place = column(game, (at.0 + across(at, g.right), at.1, at.2));
        let (w, h) = (place.right - place.left, place.bottom - place.top);
        let diffs = g.rows();
        let said = format!("{diffs:?}{moving}{w}{h}");
        if said != self.said || self.layer.stale() {
            self.said = said;
            self.layer.paint(w as f32, h as f32, 1.0, |q| paint_board(q, &diffs, moving))?;
        }
        unsafe {
            let mut r = RECT::default();
            GetWindowRect(self.hwnd, &mut r)?;
            // While it is dragged, only its size is decided here.
            let same = if moving && self.shown { (r.right - r.left, r.bottom - r.top) == (w, h) } else { r == place };
            if !self.shown || !same {
                SetWindowPos(self.hwnd, Some(HWND_TOPMOST), place.left, place.top, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
                self.shown = true;
            }
        }
        Ok(())
    }
    /// Where it was dragged to.
    pub fn share(&self, game: RECT, pitch: f32, right: bool) -> (f32, f32, f32) {
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let high = (game.bottom - game.top).max(1) as f32;
        let mid = |a: i32, b: i32| (a + b) as f32 / 2.0;
        ((mid(r.left, r.right) - mid(game.left, game.right)) / high - across((0.0, 0.0, pitch), right), (mid(r.top, r.bottom) - game.top as f32) / high, pitch)
    }
}
/// From the free space beside the names on the left to that on the right, for rows this far apart.
fn across(at: (f32, f32, f32), right: bool) -> f32 {
    if right { at.2 * 7.1 } else { 0.0 }
}
/// How far apart the rows may be.
pub fn spread(pitch: f32, more: bool) -> f32 {
    (pitch + if more { 0.001 } else { -0.001 }).clamp(0.025, 0.13)
}
/// The column's window for a game that covers `game`.
fn column(game: RECT, at: (f32, f32, f32)) -> RECT {
    let high = (game.bottom - game.top) as f32;
    let (w, h) = ((high * at.2 * 1.4).round(), (high * at.2 * 5.0).round());
    let x = (game.left + game.right) as f32 / 2.0 + high * at.0 - w / 2.0;
    let y = game.top as f32 + high * at.1 - h / 2.0;
    let (x, y) = (x.round() as i32, y.round() as i32);
    RECT { left: x, top: y, right: x + w as i32, bottom: y + h as i32 }
}
fn paint_board(q: &mut Painter, diffs: &[i64], moving: bool) {
    let p = Palette::new(true, rgb(0x5eeabe), 0.8);
    let a = q.area();
    if moving {
        q.fill(a, 12.0, Color::BLACK.alpha(0.35));
        q.stroke(a.inset(1.0, 1.0), 12.0, 1.5, p.accent.alpha(0.8));
    }
    let row = a.h / 5.0;
    for (i, d) in diffs.iter().take(5).enumerate() {
        // Small enough to stay between two rows of items, beside the names.
        let size = row * 0.19;
        let text = signed(*d);
        let w = (q.measure(&text, size, 700) + size * 1.2).min(a.w - 4.0);
        let h = size * 1.7;
        let b = rect(a.right() - w, a.y + row * (i as f32 + 0.5) - h / 2.0, w, h);
        q.fill(b, b.h / 2.0, rgb(0x0a0f14).alpha(0.9));
        q.text(&text, b, style(size, 700, colour(*d, &p)).center());
    }
}

const PAD: f32 = 20.0;
const GAP: f32 = 18.0;

fn timer_width(gfx: &Gfx, t: &Timer, now: f64) -> f32 {
    let name = gfx.shared.measure(t.what.name(), 12.0, 400, None).0;
    26.0 + name + 6.0 + clock_width(&say(t, now).0)
}
/// Room by the number of signs, so the strip does not twitch with every second.
fn clock_width(s: &str) -> f32 {
    if s == "Up" {
        20.0
    } else {
        s.len() as f32 * 8.0
    }
}
fn strip_width(gfx: &Gfx, g: &Game, now: f64, cs: bool) -> f32 {
    let timers: f32 = g.timers.iter().map(|t| timer_width(gfx, t, now) + GAP).sum();
    (PAD * 2.0 + 186.0 + timers + if cs { 76.0 } else { 0.0 }).ceil().min(W - 30.0)
}

fn paint_strip(q: &mut Painter, g: &Game, now: f64, cs: bool, p: &Palette) {
    let (a, b) = g.gold();
    let d = a as i64 - b as i64;
    let mut r = q.area().inset(PAD, 0.0);
    // Gold: ours, the difference, theirs.
    let mut gold = r.cut_left(186.0);
    q.text(&thousands(a as i64), gold.cut_left(48.0), style(13.0, 600, p.dim));
    q.text(&thousands(b as i64), gold.cut_right(48.0), style(13.0, 600, p.dim).right());
    let c = colour(d, p);
    q.fill(gold.center(gold.w - 8.0, 26.0), 13.0, c.alpha(0.16));
    q.text(&signed(d), gold, style(15.0, 700, c).center());
    let line = |q: &mut Painter, r: &mut Rect| {
        let s = r.cut_left(GAP);
        q.fill(rect(s.cx() - 0.5, 14.0, 1.0, STRIP - 28.0), 0.5, p.line);
    };
    for t in &g.timers {
        line(q, &mut r);
        let (text, full, close) = say(t, now);
        let col = hue(t.what);
        let ring = r.cut_left(26.0);
        q.ring(ring.x + 9.0, ring.cy(), 7.0, 2.5, full, col, p.track);
        if text == "Up" {
            q.circle(ring.x + 9.0, ring.cy(), 3.0, col);
        }
        let name = q.measure(t.what.name(), 12.0, 400);
        q.text(t.what.name(), r.cut_left(name + 6.0), style(12.0, 400, p.dim));
        q.text(&text, r.cut_left(clock_width(&text)), style(14.0, 600, if close { p.warn } else { p.text }));
    }
    if cs {
        line(q, &mut r);
        let num = format!("{:.1}", g.cs_per_min);
        let w = q.measure(&num, 14.0, 600) + 4.0;
        q.text(&num, r.cut_left(w), style(14.0, 600, p.text));
        q.text("cs/m", r, style(11.0, 400, p.faint));
    }
}

fn paint_lanes(q: &mut Painter, g: &Game, p: &Palette, pics: &mut Pics) {
    let area = q.area().inset(14.0, 0.0);
    q.fill(rect(area.x + 6.0, 0.0, area.w - 12.0, 1.0), 0.5, p.line);
    for (i, c) in area.columns(5, 6.0).into_iter().enumerate() {
        let (a, b) = (&g.ours[i], &g.theirs[i]);
        let d = a.gold as i64 - b.gold as i64;
        let c = c.inset(0.0, 8.0);
        q.fill(c, 14.0, if a.me { p.accent.alpha(0.12) } else { p.card });
        let mut c = c.inset(8.0, 7.0);
        let top = c.cut_top(30.0);
        pics.draw(q, &Pic::Champ(a.champ.clone()), rect(top.x, top.y, 28.0, 28.0), 9.0, p);
        pics.draw(q, &Pic::Champ(b.champ.clone()), rect(top.right() - 28.0, top.y, 28.0, 28.0), 9.0, p);
        q.text(LANE_NAMES[i], top.inset(28.0, 0.0), style(10.0, 400, p.faint).center());
        q.text(&signed(d), c, style(13.0, 700, colour(d, p)).center());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_column_goes_by_the_height_of_the_game() {
        let at = (0.0, 0.5, 0.06);
        let (a, b) = (column(RECT { left: 0, top: 0, right: 2560, bottom: 1440 }, at), column(RECT { left: 100, top: 0, right: 5220, bottom: 1440 }, at));
        // As big and as high up on a wide screen, and still in the middle.
        assert_eq!((a.right - a.left, a.top, a.bottom), (b.right - b.left, b.top, b.bottom));
        assert_eq!(((a.left + a.right) / 2, (b.left + b.right) / 2), (1280, 2660));
        assert_eq!(a.bottom - a.top, 432);
        assert!(spread(0.13, true) <= 0.13 && spread(0.06, true) > 0.06 && spread(0.06, false) < 0.06);
    }
    #[test]
    fn a_timer_says_what_is_left() {
        let t = |at| Timer { what: What::Dragon, when: When::At(at) };
        assert_eq!(say(&t(400.0), 325.0), ("1:15".into(), 0.75, false));
        assert!(say(&t(400.0), 380.0).2);
        assert_eq!(say(&t(400.0), 401.0).0, "Up");
    }
}
