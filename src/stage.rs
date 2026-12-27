//! What moves in the window. Every movement is handed to the compositor as a spring that can be sent
//! elsewhere at any moment; the program itself sleeps in between.
use crate::pages::Act;
use smooth_compose::glass::{fade, go, put, scale, span, ui_color, zoom};
use smooth_compose::parts::glide;
use smooth_compose::{Gfx, Layer, Painter};
use smooth_motion::Motion;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

/// A clip with round corners that can be moved.
struct Round(CompositionRoundedRectangleGeometry);
impl Round {
    fn new(gfx: &Gfx, on: &Visual) -> Result<Round> {
        let geo = gfx.compositor.CreateRoundedRectangleGeometry()?;
        on.SetClip(&gfx.compositor.CreateGeometricClipWithGeometry(&geo)?)?;
        Ok(Round(geo))
    }
    fn set(&self, w: f32, h: f32, radius: f32) -> Result<()> {
        let q = radius.min(w / 2.0).min(h / 2.0);
        self.0.SetCornerRadius(v2(q, q))?;
        self.0.SetSize(v2(w, h))
    }
}

/// Something small in the title bar that grows under the pointer and gives way to it.
pub struct Icon {
    pub layer: Layer,
    home: (f32, f32),
    hopping: bool,
}
impl Icon {
    pub fn new(gfx: &Rc<Gfx>, on: &ContainerVisual) -> Result<Icon> {
        let layer = gfx.layer()?;
        on.Children()?.InsertAtTop(&layer.visual)?;
        Ok(Icon { layer, home: (0.0, 0.0), hopping: false })
    }
    /// `r` in DIPs.
    pub fn paint(&mut self, r: Rect, k: f32, draw: impl FnOnce(&mut Painter, Rect)) {
        let _ = self.layer.paint(r.w, r.h, k, |q| draw(q, rect(0.0, 0.0, r.w, r.h)));
        let v = &self.layer.visual;
        let _ = v.SetCenterPoint(Vector3 { X: r.w * k / 2.0, Y: r.h * k / 2.0, Z: 0.0 });
        let home = ((r.x * k).round(), (r.y * k).round());
        if home != self.home {
            (self.home, self.hopping) = (home, false);
            let _ = glide(v, home.0, home.1, None);
        }
    }
    pub fn grow(&self, to: f32, on: Option<smooth_motion::Spring>) {
        // Without springs it would jump, which is worse than nothing.
        if on.is_some() {
            let _ = scale(&self.layer.visual, None, to, on, Duration::ZERO);
        }
    }
    /// Hop while something is on its way.
    pub fn hop(&mut self, busy: bool, high: f32, m: &Motion) {
        if busy == self.hopping || busy && m.hop().is_zero() {
            return;
        }
        self.hopping = busy;
        let v = &self.layer.visual;
        let _ = (|| {
            if !busy {
                return go(v, h!("Offset.Y"), None, self.home.1, m.bounce(), Duration::ZERO);
            }
            let c = v.Compositor()?;
            let a = c.CreateScalarKeyFrameAnimation()?;
            let up = c.CreateCubicBezierEasingFunction(v2(0.2, 0.7), v2(0.5, 1.0))?;
            let down = c.CreateCubicBezierEasingFunction(v2(0.5, 0.0), v2(0.8, 0.3))?;
            a.InsertKeyFrame(0.0, self.home.1)?;
            a.InsertKeyFrameWithEasingFunction(0.5, self.home.1 - high, &up)?;
            a.InsertKeyFrameWithEasingFunction(1.0, self.home.1, &down)?;
            a.SetDuration(span(m.hop()))?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            v.StartAnimation(h!("Offset.Y"), &a)
        })();
    }
}

/// Light that spreads from a click, inside the thing that was clicked.
pub struct Bloom {
    room: ContainerVisual,
    light: SpriteVisual,
    clip: Round,
}
impl Bloom {
    pub fn new(gfx: &Gfx, on: &ContainerVisual) -> Result<Bloom> {
        let c = &gfx.compositor;
        let (room, light) = (c.CreateContainerVisual()?, c.CreateSpriteVisual()?);
        let clip = Round::new(gfx, &room.cast()?)?;
        light.SetOpacity(0.0)?;
        room.Children()?.InsertAtTop(&light)?;
        on.Children()?.InsertAtTop(&room)?;
        Ok(Bloom { room, light, clip })
    }
    pub fn color(&self, gfx: &Gfx, col: Color) -> Result<()> {
        let b = gfx.compositor.CreateRadialGradientBrush()?;
        for (at, a) in [(0.0, 0.42), (0.55, 0.26), (1.0, 0.0)] {
            b.ColorStops()?.Append(&gfx.compositor.CreateColorGradientStopWithOffsetAndColor(at, ui_color(col.alpha(a)))?)?;
        }
        self.light.SetBrush(&b)
    }
    /// Physical pixels, like the parent's.
    pub fn go(&self, r: Rect, radius: f32, x: f32, y: f32, m: &Motion) {
        if m.bloom().is_zero() {
            return;
        }
        let _ = (|| {
            self.room.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
            self.room.SetSize(v2(r.w, r.h))?;
            self.clip.set(r.w, r.h, radius)?;
            let (dx, dy) = ((x - r.x).max(r.right() - x), (y - r.y).max(r.bottom() - y));
            // On something very wide it stays near the pointer.
            let reach = dx.hypot(dy).min(r.h * 4.0) * 1.15;
            self.light.SetSize(v2(reach * 2.0, reach * 2.0))?;
            self.light.SetCenterPoint(Vector3 { X: reach, Y: reach, Z: 0.0 })?;
            self.light.SetOffset(Vector3 { X: x - r.x - reach, Y: y - r.y - reach, Z: 0.0 })?;
            zoom(&self.light, Some(0.12), 1.0, m.bloom())?;
            fade(&self.light, Some(1.0), 0.0, m.bloom() * 3 / 2, Duration::ZERO)
        })();
    }
}

/// Something of the page that rose to meet the pointer. It is cut out of the page meanwhile.
pub struct Lift {
    pub act: Act,
    pub at: Rect,
    pub radius: f32,
    layer: Layer,
    clip: Round,
    home: (f32, f32),
    k: f32,
    /// Lies still again from then on.
    pub until: Option<Instant>,
}
impl Lift {
    pub fn new(gfx: &Rc<Gfx>, on: &ContainerVisual, act: Act, at: Rect, radius: f32) -> Result<Lift> {
        let layer = gfx.layer()?;
        let clip = Round::new(gfx, &layer.visual.cast()?)?;
        on.Children()?.InsertAtTop(&layer.visual)?;
        Ok(Lift { act, at, radius, layer, clip, home: (0.0, 0.0), k: 1.0, until: None })
    }
    /// `left`: where the page starts. `draw` paints the whole page.
    pub fn paint(&mut self, left: f32, page: (f32, f32), k: f32, draw: impl FnOnce(&mut Painter)) -> Result<()> {
        let a = self.at;
        self.layer.paint(a.w, a.h, k, |q| q.inner(rect(-a.x, -a.y, page.0, page.1), draw))?;
        self.clip.set(a.w * k, a.h * k, self.radius * k)?;
        let home = ((left * k).round() + a.x * k, a.y * k);
        if home != self.home || k != self.k {
            (self.home, self.k) = (home, k);
            self.layer.visual.SetCenterPoint(Vector3 { X: a.w * k / 2.0, Y: a.h * k / 2.0, Z: 0.0 })?;
            glide(&self.layer.visual, home.0, home.1, None)?;
        }
        Ok(())
    }
    /// Lean towards the pointer, which is at `x`, `y` of the page.
    pub fn rise(&mut self, x: f32, y: f32, m: &Motion) {
        self.until = None;
        let a = self.at;
        // As many pixels for something wide as for something small.
        let to = 1.0 + (9.0 / a.w).clamp(0.008, 0.07);
        let (dx, dy) = (((x - a.cx()) / a.w * 2.0).clamp(-1.0, 1.0), ((y - a.cy()) / a.h * 2.0).clamp(-1.0, 1.0));
        let v = &self.layer.visual;
        let _ = scale(v, None, to, m.follow(), Duration::ZERO);
        let _ = glide(v, self.home.0 + dx * 3.0 * self.k, self.home.1 + (dy * 1.5 - 1.0) * self.k, m.follow());
    }
    pub fn press(&self, m: &Motion) {
        let _ = scale(&self.layer.visual, None, 1.0 - (7.0 / self.at.w).clamp(0.007, 0.06), m.feedback(), Duration::ZERO);
    }
    pub fn release(&self, m: &Motion) {
        let _ = scale(&self.layer.visual, None, 1.0 + (9.0 / self.at.w).clamp(0.008, 0.07), m.bounce(), Duration::ZERO);
    }
    pub fn sink(&mut self, m: &Motion) {
        if self.until.is_none() {
            let v = &self.layer.visual;
            let _ = scale(v, None, 1.0, m.sink(), Duration::ZERO);
            let _ = glide(v, self.home.0, self.home.1, m.sink());
            self.until = Some(Instant::now() + m.sink().map_or(Duration::ZERO, |s| Duration::from_secs_f32(s.settle(0.02))));
        }
    }
}
impl Drop for Lift {
    fn drop(&mut self) {
        let v = &self.layer.visual;
        let _ = v.Parent().and_then(|p| p.Children()).and_then(|c| c.Remove(v));
    }
}

/// The page unfolding from under the pointer, part by part.
pub struct Unfold {
    parts: Vec<SpriteVisual>,
    pub until: Instant,
}
impl Unfold {
    /// `spans`: what lies on the page, from top to bottom. `at`: the pointer. Everything in DIPs of the page.
    #[allow(clippy::too_many_arguments)]
    pub fn new(page: &Layer, on: &ContainerVisual, spans: Vec<(f32, f32)>, seen: (f32, f32), total: (f32, f32), at: f32, left: f32, k: f32, m: &Motion) -> Result<Option<Unfold>> {
        let cuts = bands(spans, seen, total.1);
        let (Some(_), false) = (m.emerge(0.0), cuts.is_empty()) else { return Ok(None) };
        let (mut parts, mut last) = (vec![], Duration::ZERO);
        for (a, b) in cuts {
            let (y, h) = ((a * k).round(), (b * k).round() - (a * k).round());
            let v = page.window(rect(0.0, y, (total.0 * k).ceil(), h))?;
            let mid = (a + b.min(seen.1)) / 2.0;
            let far = (mid - at).abs();
            let near = (1.0 - far / (seen.1 - seen.0).max(1.0)).clamp(0.0, 1.0);
            let wait = m.wave(far);
            v.SetOffset(Vector3 { X: (left * k).round(), Y: y, Z: 0.0 })?;
            v.SetOpacity(0.0)?;
            on.Children()?.InsertAtTop(&v)?;
            // It comes from where the pointer is.
            let from = y + (at - mid).clamp(-30.0, 30.0) * k;
            go(&v, h!("Offset.Y"), Some(from), y, m.emerge(near), wait)?;
            fade(&v, Some(0.0), 1.0, m.content_in(), wait)?;
            last = last.max(wait + m.emerge(near).map_or(Duration::ZERO, |s| Duration::from_secs_f32(s.settle(0.01))));
            parts.push(v);
        }
        put(&page.visual, h!("Opacity"), 0.0)?;
        Ok(Some(Unfold { parts, until: Instant::now() + last }))
    }
    pub fn finish(self, page: &Layer) {
        let _ = put(&page.visual, h!("Opacity"), 1.0);
        for v in self.parts {
            let _ = v.Parent().and_then(|p| p.Children()).and_then(|c| c.Remove(&v));
        }
    }
}
/// Where the page can be cut without going through anything.
fn bands(mut spans: Vec<(f32, f32)>, seen: (f32, f32), total: f32) -> Vec<(f32, f32)> {
    spans.retain(|s| s.1 > seen.0 && s.0 < seen.1);
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut cuts = vec![0.0f32];
    let mut end = f32::MIN;
    for (a, b) in spans {
        if end > f32::MIN && a > end + 0.5 {
            let at = (a + end) / 2.0;
            if at - cuts.last().unwrap() >= 24.0 && cuts.len() < 24 {
                cuts.push(at);
            }
        }
        end = end.max(b);
    }
    if end == f32::MIN {
        return vec![];
    }
    cuts.push(total);
    cuts.windows(2).map(|w| (w[0], w[1])).collect()
}

/// Come in by getting lighter only; for a choice made on the same page.
pub fn blink(page: &Layer, m: &Motion) {
    let _ = fade(&page.visual, Some(0.35), 1.0, m.content_in(), Duration::ZERO);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_page_is_only_cut_between_things() {
        let s = vec![(0.0, 46.0), (10.0, 20.0), (62.0, 142.0), (154.0, 254.0), (156.0, 170.0), (900.0, 950.0)];
        assert_eq!(bands(s, (0.0, 700.0), 1000.0), [(0.0, 54.0), (54.0, 148.0), (148.0, 1000.0)]);
        assert!(bands(vec![], (0.0, 700.0), 1000.0).is_empty());
        // Lines of text that nearly touch stay together.
        assert_eq!(bands(vec![(0.0, 10.0), (12.0, 20.0), (22.0, 60.0)], (0.0, 100.0), 80.0), [(0.0, 80.0)]);
    }
}
