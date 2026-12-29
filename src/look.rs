//! Text styles, pictures, and what Windows says about colours and movement.
use crate::data::Pic;
use smooth_compose::{Align, Bitmap, Painter, TextStyle};
use smooth_motion::{Motion, Speed, Style};
use smooth_shapes::color::{rgb, vivid, Color, Palette};
use smooth_shapes::Rect;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use windows::core::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn style(size: f32, weight: u16, color: Color) -> TextStyle {
    TextStyle { size, weight, align: Align::Left, color, wrap: false }
}
pub trait Aligned {
    fn center(self) -> Self;
    fn right(self) -> Self;
}
impl Aligned for TextStyle {
    fn center(self) -> Self {
        TextStyle { align: Align::Center, ..self }
    }
    fn right(self) -> Self {
        TextStyle { align: Align::Right, ..self }
    }
}

/// The icon of a role, in the middle of `a`. Made by tools/roles.py.
pub fn role_icon(q: &Painter, role: usize, a: Rect, size: f32, p: &Palette) {
    const EDGE: usize = 64 * 64 * 4;
    thread_local!(static ALL: Vec<[Rc<Bitmap>; 2]> = include_bytes!("../res/roles.bgra").chunks(EDGE).map(|b| {
        // White for dark windows, black for light ones; the pixels are premultiplied.
        let black = b.chunks(4).flat_map(|c| [0, 0, 0, c[3]]).collect();
        [Bitmap::new(64, 64, b.to_vec()), Bitmap::new(64, 64, black)]
    }).collect());
    ALL.with(|all| {
        if let Some(i) = all.get(role) {
            q.image(&i[!p.dark as usize], a.center(size, size), 0.0, 0.85);
        }
    });
}

/// Pictures by what they show. Asking for one that is missing puts it on the list to fetch.
#[derive(Default)]
pub struct Pics {
    have: HashMap<Pic, Rc<Bitmap>>,
    asked: HashSet<Pic>,
    pub wanted: Vec<Pic>,
    generation: u64,
}
impl Pics {
    pub fn draw(&mut self, q: &Painter, pic: &Pic, a: Rect, radius: f32, p: &Palette) {
        match self.have.get(pic) {
            Some(b) => q.image(b, a, radius, 1.0),
            None => {
                q.fill(a, radius, p.track);
                if self.asked.insert(pic.clone()) {
                    self.wanted.push(pic.clone());
                }
            }
        }
    }
    pub fn put(&mut self, pic: Pic, size: u32, px: Vec<u8>) {
        self.have.insert(pic, Bitmap::new(size, size, px));
        self.generation += 1;
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    /// Forget everything; the disk still has it.
    pub fn clear(&mut self) {
        *self = Pics { generation: self.generation + 1, ..Default::default() };
    }
    /// Pictures that never came may be asked for again.
    pub fn retry(&mut self) {
        self.asked.retain(|p| self.have.contains_key(p));
    }
}

fn dword(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) }.is_ok().then_some(v)
}

pub fn palette() -> Palette {
    let forced = std::env::var("AMBUSH_THEME").ok();
    let light = forced.map(|t| (t == "light") as u32).or_else(|| dword(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"))) == Some(1);
    // Stored as ABGR.
    let accent = dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor")).map_or(rgb(0x5eeabe), |c| rgb((c & 255) << 16 | (c & 0xff00) | (c >> 16) & 255));
    Palette::new(!light, vivid(accent), 0.62)
}

pub fn motion(calm: bool, speed: u8) -> Motion {
    let mut on = windows::core::BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), Default::default()) };
    let speed = [Speed::Relaxed, Speed::Normal, Speed::Snappy][speed.min(2) as usize];
    Motion { style: if calm { Style::Calm } else { Style::Springy }, speed, reduced: !on.as_bool() }
}

/// Windows' "Transparency effects".
pub fn transparent() -> bool {
    dword(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("EnableTransparency")) != Some(0)
}
