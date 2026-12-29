//! Ambush.GG: a small companion for League of Legends. One native window, one strip over the game.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod data;
mod http;
mod insight;
mod live;
mod notes;
mod look;
mod overlay;
mod pages;
mod riot;
mod shortcut;
mod stage;
mod tiers;
mod update;
mod views;
mod work;

use data::{Config, LookupError};
use look::{style, Aligned, Pics};
use overlay::{Board, Overlay};
use pages::{field_inner, field_rect, Act, Field, Hit, Look, Page, State, FIELD_TEXT, PAGES};
use smooth_compose::effect::Effect;
use smooth_compose::glass::{put, ui_color};
use smooth_compose::parts::{glide, Caret, Frame};
use smooth_compose::{Gfx, Layer};
use smooth_motion::Motion;
use smooth_shapes::color::{rgb, Palette};
use smooth_shapes::{rect, Rect};
use stage::{Bloom, Icon, Lift, Unfold};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;
use windows::core::*;
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};
use work::{News, Work, WM_NEWS};

/// The bush of the icon, for the title bar. Made by tools/icon.py.
fn logo() -> std::rc::Rc<smooth_compose::Bitmap> {
    smooth_compose::Bitmap::new(96, 96, include_bytes!("../res/logo.bgra").to_vec())
}
/// Tests get names of their own, so that they never meet the Ambush.GG somebody is using.
fn class() -> PCWSTR {
    if work::testing() { w!("AmBushMainTest") } else { w!("AmBushMain") }
}
fn class_over() -> PCWSTR {
    if work::testing() { w!("AmBushOverlayTest") } else { w!("AmBushOverlay") }
}
const WM_TRAY: u32 = WM_APP + 2;
const WM_WAKE: u32 = WM_APP + 3;
/// A setup asks the running program to make room.
const WM_LEAVE: u32 = WM_APP + 4;
/// Shift+Tab, while a game is in front.
const HOTKEY: i32 = 1;
const TICK: usize = 1;
/// Asks what the friends are doing, while somebody looks.
const FRIENDS: usize = 2;
/// Tidies up after movements that have come to an end.
const REST: usize = 3;
/// News often comes in bursts; one painting does for all of it.
const PAINT: usize = 4;
/// Gives memory back that the graphics driver keeps for the next painting, once there was none for a while.
const QUIET: usize = 5;
/// The own profile and the logo among the icons, after the pages and the three buttons.
const FACE: usize = PAGES.len() + 3;
const LOGO: usize = FACE + 1;
const TITLE: f32 = 56.0;
const SIDE: f32 = 28.0;
const WIDEST: f32 = 900.0;

/// Calls that make Windows send messages back at once; they wait until the state is free again.
enum Later {
    Show(HWND, SHOW_WINDOW_CMD),
    /// Make place for the new version; true: without a window.
    Renew(HWND, bool),
    Quit(HWND),
    /// On top of the game, or whatever covers this part of the screen.
    Over(HWND, RECT),
    /// Back to where it was, and the game in front again.
    Under(HWND, WINDOWPLACEMENT, Option<HWND>),
    Front(HWND),
    /// In sight, but without taking the keyboard from anybody.
    Peek(HWND),
}

/// Shift+Tab, as the overlay sees it.
#[derive(Clone, Copy, PartialEq)]
enum Keys {
    Up,
    Down,
    /// Still held, but already answered.
    Done,
}
fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) < 0 }
}

/// Where "back" leads.
struct Stop {
    page: Page,
    scroll: f32,
    kept: f32,
    watched: Option<views::Watched>,
    build: Option<(i32, u8)>,
    /// What the page of players showed; nothing if it was left as it was.
    shown: Option<Shown>,
}
struct Shown {
    look: Look,
    field: String,
    opened: Option<views::Opened>,
    versus: Option<insight::Versus>,
    marks: std::collections::HashMap<i64, insight::Mark>,
    champs: bool,
}

struct App {
    hwnd: HWND,
    gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    back: SpriteVisual,
    tint: SpriteVisual,
    chrome: Layer,
    logo: std::rc::Rc<smooth_compose::Bitmap>,
    tab: Frame,
    port: ContainerVisual,
    scroller: ContainerVisual,
    page: Layer,
    glow: Frame,
    icons: Vec<Icon>,
    /// In the title bar, and on the page.
    blooms: [Bloom; 2],
    /// Holds the lifted things and the parts of an unfolding page.
    raised: ContainerVisual,
    lifts: Vec<Lift>,
    unfold: Option<Unfold>,
    /// How large the page was painted.
    painted: (f32, f32),
    mouse: (f32, f32),
    caret: Caret,
    overlay: Overlay,
    board: Board,
    work: Work,
    st: State,
    pics: Pics,
    palette: Palette,
    motion: Motion,
    scale: f32,
    size: (f32, f32),
    chrome_hits: Vec<Hit>,
    hits: Vec<Hit>,
    hover: Option<(bool, usize)>,
    pressed: Option<Act>,
    scroll: f32,
    /// Where the list was before a match was opened.
    kept: f32,
    asked: u64,
    trail: Vec<Stop>,
    /// Shown on top of a game: where the window was before, and whether it was open.
    over: Option<(WINDOWPLACEMENT, bool)>,
    /// Since when, and whether the window ever got the keyboard.
    since: Option<(Instant, bool)>,
    hot: bool,
    keys: Keys,
    /// A game ended and its match is not there yet.
    awaited: bool,
    placing: Option<Instant>,
    ticking: bool,
    visible: bool,
    later: Vec<Later>,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    let (out, later) = APP.with(|a| {
        let mut a = a.try_borrow_mut().ok()?;
        let a = a.as_mut()?;
        let out = f(a);
        Some((out, std::mem::take(&mut a.later)))
    })?;
    for l in later {
        unsafe {
            match l {
                Later::Show(h, c) => {
                    let _ = ShowWindow(h, c);
                    if c != SW_HIDE && c != SW_MINIMIZE {
                        let _ = SetForegroundWindow(h);
                    }
                }
                Later::Over(h, game) => {
                    let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                    if IsZoomed(h).as_bool() || IsIconic(h).as_bool() {
                        let _ = ShowWindow(h, SW_RESTORE);
                    }
                    // The first step may change the scale, when the game is on another screen.
                    for _ in 0..2 {
                        let r = middle(game, GetDpiForWindow(h) as f32 / 96.0);
                        let _ = SetWindowPos(h, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_SHOWWINDOW);
                    }
                    let _ = SetForegroundWindow(h);
                }
                Later::Under(h, place, game) => {
                    let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    let _ = SetWindowPlacement(h, &place);
                    if let Some(g) = game {
                        // Where it was may be in the middle of the game, so it goes below that.
                        let _ = SetWindowPos(h, Some(g), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                        let _ = SetForegroundWindow(g);
                    }
                }
                Later::Front(h) => {
                    let _ = SetForegroundWindow(h);
                }
                Later::Peek(h) => {
                    let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                    for z in [HWND_TOPMOST, HWND_NOTOPMOST] {
                        let _ = SetWindowPos(h, Some(z), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    }
                }
                Later::Quit(h) => {
                    tray(h, NIM_DELETE);
                    PostQuitMessage(0);
                }
                Later::Renew(h, hidden) => {
                    if update::renew(hidden) {
                        tray(h, NIM_DELETE);
                        PostQuitMessage(0);
                    }
                }
            }
        }
    }
    Some(out)
}

fn main() -> Result<()> {
    if update::first() {
        return Ok(());
    }
    unsafe {
        if let Ok(h) = FindWindowW(class(), PCWSTR::null()) {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = PostMessageW(Some(h), WM_WAKE, WPARAM(0), LPARAM(0));
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE })?;
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        for (name, f) in [(class(), main_proc as unsafe extern "system" fn(_, _, _, _) -> _), (class_over(), over_proc)] {
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(f),
                hInstance: inst,
                lpszClassName: name,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                hIcon: LoadIconW(Some(inst), PCWSTR(1 as _)).unwrap_or_default(),
                ..Default::default()
            });
        }
        let k = GetDpiForSystem() as f32 / 96.0;
        let screen = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let (w, h) = ((960.0 * k) as i32, ((760.0 * k) as i32).min(screen.1 - 80));
        let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, class(), w!("Ambush.GG"), WS_OVERLAPPEDWINDOW, (screen.0 - w) / 2, (screen.1 - h) / 2, w, h, None, None, Some(inst), None)?;
        let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let over = CreateWindowExW(ex, class_over(), w!("Ambush.GG overlay"), WS_POPUP, 0, 0, 10, 10, None, None, Some(inst), None)?;
        let board = CreateWindowExW(ex, class_over(), w!("Ambush.GG scoreboard"), WS_POPUP, 0, 0, 10, 10, None, None, Some(inst), None)?;
        let app = App::new(hwnd, over, board)?;
        APP.with(|a| *a.borrow_mut() = Some(app));
        // Makes the new frame count.
        SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE)?;
        with(|a| a.restyle());
        tray(hwnd, NIM_ADD);
        if !work::testing() && !update::guest() {
            shortcut::keep(Config::load().start_menu);
        }
        if !std::env::args().any(|a| a == "--tray") {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            with(|a| a.appear());
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        APP.with(|a| a.borrow_mut().take());
        // Threads that wait for an answer must not keep the program alive.
        std::process::exit(0);
    }
}

fn tray(hwnd: HWND, what: NOTIFY_ICON_MESSAGE) {
    unsafe {
        let mut n = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, ..Default::default() };
        if let Ok(m) = GetModuleHandleW(None) {
            n.hIcon = LoadIconW(Some(m.into()), PCWSTR(1 as _)).unwrap_or_default();
        }
        for (d, s) in n.szTip.iter_mut().zip("Ambush.GG".encode_utf16()) {
            *d = s;
        }
        let _ = Shell_NotifyIconW(what, &n);
    }
}

fn monitor_of(h: HWND) -> RECT {
    unsafe {
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY), &mut m);
        m.rcMonitor
    }
}

/// The window's place on top of a game.
fn middle(game: RECT, k: f32) -> RECT {
    let fit = |want: f32, room: i32| ((want * k) as i32).min((room as f32 * 0.94) as i32);
    let (w, h) = (fit(960.0, game.right - game.left), fit(820.0, game.bottom - game.top));
    let (x, y) = ((game.left + game.right - w) / 2, (game.top + game.bottom - h) / 2);
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

/// Where the game is, if it is on top and not minimised.
fn game_area() -> Option<(HWND, RECT)> {
    unsafe {
        let h = work::game_window()?;
        if IsIconic(h).as_bool() {
            return None;
        }
        let (mut r, mut at) = (RECT::default(), POINT::default());
        GetClientRect(h, &mut r).ok()?;
        let _ = ClientToScreen(h, &mut at);
        Some((h, RECT { left: at.x, top: at.y, right: at.x + r.right, bottom: at.y + r.bottom }))
    }
}

impl App {
    fn new(hwnd: HWND, over: HWND, board: HWND) -> Result<App> {
        unsafe {
            for h in [hwnd, over] {
                let on = BOOL(1);
                let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
            }
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
            let gfx = Gfx::new()?;
            let desk: ICompositorDesktopInterop = gfx.compositor.cast()?;
            let target = desk.CreateDesktopWindowTarget(hwnd, false)?;
            let c = &gfx.compositor;
            let root = c.CreateContainerVisual()?;
            target.SetRoot(&root)?;
            let (back, tint) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
            for v in [&back, &tint] {
                v.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
                root.Children()?.InsertAtTop(v)?;
            }
            root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
            let palette = look::palette();
            let (chrome, page) = (gfx.layer()?, gfx.layer()?);
            let tab = Frame::new(&gfx, (4000.0, 200.0), 0.0, palette.raised)?;
            let glow = Frame::new(&gfx, (4000.0, 8000.0), 0.0, palette.glow)?;
            let caret = Caret::new(&gfx, palette.accent)?;
            let (port, scroller) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
            port.SetClip(&c.CreateInsetClip()?)?;
            port.Children()?.InsertAtTop(&scroller)?;
            let kids = scroller.Children()?;
            kids.InsertAtTop(&page.visual)?;
            kids.InsertAtTop(&glow.visual)?;
            let raised = c.CreateContainerVisual()?;
            kids.InsertAtTop(&raised)?;
            kids.InsertAtTop(&caret.visual)?;
            caret.visual.SetIsVisible(false)?;
            let kids = root.Children()?;
            kids.InsertAtTop(&port)?;
            kids.InsertAtTop(&tab.visual)?;
            kids.InsertAtTop(&chrome.visual)?;
            let bar = c.CreateContainerVisual()?;
            kids.InsertAtTop(&bar)?;
            let blooms = [Bloom::new(&gfx, &bar)?, Bloom::new(&gfx, &port)?];
            let icons = (0..=LOGO).map(|_| Icon::new(&gfx, &bar)).collect::<Result<Vec<_>>>()?;
            let overlay = Overlay::new(&gfx, over, desk.CreateDesktopWindowTarget(over, true)?)?;
            let board = Board::new(&gfx, board, desk.CreateDesktopWindowTarget(board, true)?)?;
            let cfg = Config::load();
            let motion = look::motion(cfg.calm, cfg.speed);
            let work = Work::start(hwnd, cfg.collect, cfg.share, cfg.rank);
            let field = Field { focus: true, ..Default::default() };
            Ok(App {
                hwnd,
                gfx,
                _target: target,
                back,
                tint,
                chrome,
                tab,
                port,
                scroller,
                page,
                glow,
                icons,
                blooms,
                raised,
                lifts: vec![],
                unfold: None,
                painted: (1.0, 1.0),
                mouse: (480.0, 200.0),
                caret,
                overlay,
                board,
                work,
                st: State { page: Page::Players, field, find: Default::default(), look: Look::Idle, names: Default::default(), game: None, cfg, moving: false, notes: false, opened: None, watched: None, champs: false, kind: data::Kind::All, friends: None, tiers: Default::default(), tier_state: tiers::State::NoKey, role: 5, has_key: false, has_invite: false, key_note: "", build: None, rune_note: "", picking: None, versus: None, marks: Default::default(), scouted: Default::default(), update: Default::default(), me: None, from: None, renewing: false, renew_note: "" },
                pics: Pics::default(),
                palette,
                motion,
                scale: GetDpiForWindow(hwnd) as f32 / 96.0,
                size: (0.0, 0.0),
                chrome_hits: vec![],
                hits: vec![],
                hover: None,
                pressed: None,
                scroll: 0.0,
                kept: 0.0,
                logo: logo(),
                asked: 0,
                trail: vec![],
                over: None,
                since: None,
                hot: false,
                keys: Keys::Up,
                awaited: false,
                placing: None,
                ticking: false,
                visible: false,
                later: vec![],
            })
        }
    }

    // ---------- looks ----------

    fn restyle(&mut self) {
        let _ = self.try_restyle();
        self.layout();
    }
    fn try_restyle(&mut self) -> Result<()> {
        self.palette = look::palette();
        self.motion = look::motion(self.st.cfg.calm, self.st.cfg.speed);
        let (p, c) = (&self.palette, &self.gfx.compositor);
        unsafe {
            let dark = BOOL(p.dark as i32);
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
        }
        if look::transparent() {
            let src = CompositionEffectSourceParameter::Create(h!("behind"))?;
            let fx = Effect::saturation(src.cast::<IGraphicsEffectSource>()?, if p.dark { 1.55 } else { 1.35 });
            let b = c.CreateEffectFactory(&fx)?.CreateBrush()?;
            b.SetSourceParameter(h!("behind"), &c.CreateHostBackdropBrush()?)?;
            self.back.SetBrush(&b)?;
        } else {
            self.back.SetBrush(&c.CreateColorBrushWithColor(ui_color(p.solid))?)?;
        }
        let g = c.CreateLinearGradientBrush()?;
        g.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        g.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        // Text sits on this without a card, so it is denser than Smooth's small panels.
        for (at, col) in [(0.0, p.tint.0), (1.0, p.tint.1)] {
            g.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(col.alpha((col.a + 0.16).min(0.94))))?)?;
        }
        self.tint.SetBrush(&g)?;
        self.tab.color(&self.gfx, p.raised)?;
        self.glow.color(&self.gfx, p.glow)?;
        for b in &self.blooms {
            b.color(&self.gfx, p.text)?;
        }
        self.caret.visual.SetBrush(&c.CreateColorBrushWithColor(ui_color(p.accent))?)
    }

    fn column(&self) -> (f32, f32) {
        let w = (self.size.0 - SIDE * 2.0).min(WIDEST).max(200.0).floor();
        (((self.size.0 - w) / 2.0).floor(), w)
    }
    fn view(&self) -> f32 {
        (self.size.1 - TITLE).max(1.0)
    }

    /// Everything that depends on the size of the window.
    fn layout(&mut self) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        if r.right == 0 || r.bottom == 0 {
            return;
        }
        self.scale = unsafe { GetDpiForWindow(self.hwnd) } as f32 / 96.0;
        self.size = (r.right as f32 / self.scale, r.bottom as f32 / self.scale);
        let k = self.scale;
        let _ = self.port.SetOffset(Vector3 { X: 0.0, Y: (TITLE * k).round(), Z: 0.0 });
        let _ = self.port.SetSize(Vector2 { X: r.right as f32, Y: self.view() * k });
        self.settle();
        self.unhover();
        self.paint_chrome();
        self.paint_page();
        self.scroll_to(self.scroll, false);
    }

    fn paint_chrome(&mut self) {
        let (w, p, k) = (self.size.0, self.palette, self.scale);
        let mut hits = vec![];
        let segs = {
            // Between the name and the buttons.
            let wide = 570f32.min(w - 328.0);
            rect((w / 2.0 - wide / 2.0).min(w - 176.0 - wide).max(152.0), 12.0, wide, 34.0)
        };
        let max = unsafe { IsZoomed(self.hwnd) }.as_bool();
        // A new version takes the place of the name, where it is seen from every page.
        let ready = matches!(self.st.update, update::Search::Ready(_));
        let pill = rect(SIDE + 29.0, 15.0, 92.0, 28.0);
        let _ = self.chrome.paint(w, TITLE, k, |q| {
            if ready {
                q.fill(pill, 14.0, p.accent);
                q.text("Update ready", pill, style(12.0, 600, p.on_accent).center());
            } else if w > 620.0 {
                q.text("Ambush.GG", rect(SIDE + 30.0, 12.0, 90.0, 34.0), style(15.0, 700, p.text));
            }
            q.fill(segs, 17.0, p.well);
        });
        let live = self.st.game.is_some() || self.st.picking.is_some();
        for (i, ((page, name), r)) in PAGES.into_iter().zip(segs.inset(3.0, 3.0).columns(PAGES.len(), 0.0)).enumerate() {
            let on = page == self.st.page;
            self.icons[i].paint(r, k, |q, a| {
                q.text(name, a, style(13.0, if on { 600 } else { 400 }, if on { p.text } else { p.dim }).center());
                if page == Page::Live && live {
                    q.circle(a.right() - 9.0, a.cy() - 6.0, 3.0, p.good);
                }
            });
            hits.push(Hit { at: r, radius: 14.0, act: Act::Go(page) });
        }
        let buttons = [('\u{E8BB}', Act::Close), (if max { '\u{E923}' } else { '\u{E922}' }, Act::Max), ('\u{E921}', Act::Min)];
        for (i, (g, act)) in buttons.into_iter().enumerate() {
            let r = rect(w - 12.0 - 38.0 * (i + 1) as f32, 12.0, 34.0, 34.0);
            let over = self.hover == Some((true, PAGES.len() + i));
            self.icons[PAGES.len() + i].paint(r, k, |q, a| {
                if over {
                    q.fill(a, 17.0, if act == Act::Close { rgb(0xe5484d) } else { p.track });
                }
                q.icon(g, a, 10.0, if over && act == Act::Close { smooth_shapes::color::Color::WHITE } else { p.text });
            });
            hits.push(Hit { at: r, radius: 17.0, act });
        }
        let r = rect(w - 168.0, 12.0, 34.0, 34.0);
        let over = self.hover == Some((true, FACE));
        let (me, pics) = (&self.st.me, &mut self.pics);
        self.icons[FACE].paint(r, k, |q, a| {
            match me {
                Some((_, icon)) => pics.draw(q, &data::Pic::Face(*icon), a.inset(3.0, 3.0), 14.0, &p),
                None => {
                    q.fill(a.inset(3.0, 3.0), 14.0, p.track);
                    q.icon('\u{E77B}', a, 12.0, p.text);
                }
            }
            if over {
                q.stroke(a.inset(1.5, 1.5), 15.5, 1.5, p.accent);
            }
        });
        hits.push(Hit { at: r, radius: 17.0, act: Act::Me });
        for pic in self.pics.wanted.drain(..) {
            self.work.pic(pic);
        }
        // After the buttons, because those are counted.
        if ready {
            hits.push(Hit { at: pill, radius: 14.0, act: Act::Renew });
        }
        let logo = &self.logo;
        self.icons[LOGO].paint(rect(SIDE - 8.0, 12.0, 32.0, 32.0), k, |q, a| q.image(logo, a, 0.0, 1.0));
        let on = PAGES.iter().position(|x| x.0 == self.st.page).unwrap_or(0);
        let r = hits[on].at.scale(k);
        self.chrome_hits = hits;
        let _ = self.tab.go(r, 14.0 * k, self.motion.follow(), self.motion.content_in());
    }

    fn paint_page(&mut self) {
        let (x, w) = self.column();
        let h = self.st.height(w).max(self.view() - 12.0);
        if (w, h) != self.painted {
            // What unfolds shows parts of a page that is no longer like that.
            self.unroll();
        }
        self.painted = (w, h);
        let mut hits = vec![];
        let (st, p, pics, lifts) = (&self.st, self.palette, &mut self.pics, &self.lifts);
        let _ = self.page.paint(w, h, self.scale, |q| {
            st.paint(q, &p, pics, &mut hits);
            for l in lifts {
                q.erase(l.at, l.radius);
            }
        });
        self.hits = hits;
        // What was lifted may be gone or somewhere else by now.
        let hits = &self.hits;
        let (stay, gone): (Vec<Lift>, Vec<Lift>) = std::mem::take(&mut self.lifts).into_iter().partition(|l| hits.iter().any(|h| h.at == l.at && h.act == l.act));
        self.lifts = stay;
        for l in gone {
            self.patch(l.at);
        }
        for i in 0..self.lifts.len() {
            self.paint_lift(i);
        }
        // Only sideways: setting the whole place would stop what is on its way.
        for v in [self.page.visual.cast::<Visual>(), self.glow.visual.cast()].into_iter().flatten() {
            let _ = put(&v, h!("Offset.X"), (x * self.scale).round());
        }
        for pic in self.pics.wanted.drain(..) {
            self.work.pic(pic);
        }
        unsafe {
            let _ = KillTimer(Some(self.hwnd), PAINT);
            SetTimer(Some(self.hwnd), QUIET, 1500, None);
        }
        self.icons[LOGO].hop(self.st.busy() && self.visible, 7.0 * self.scale, &self.motion);
        self.place_caret();
    }
    /// Only the field changed.
    fn paint_field(&mut self) {
        self.patch(field_rect(self.column().1));
        self.place_caret();
    }
    /// Paint a part of the page again.
    fn patch(&mut self, at: Rect) {
        let mut hits = vec![];
        let (st, p, pics, lifts, (w, h)) = (&self.st, self.palette, &mut self.pics, &self.lifts, self.painted);
        let _ = self.page.repaint(at, w, h, self.scale, |q| {
            st.paint(q, &p, pics, &mut hits);
            for l in lifts {
                q.erase(l.at, l.radius);
            }
        });
        self.hits = hits;
    }
    fn paint_lift(&mut self, i: usize) {
        let left = self.column().0;
        let (st, p, pics) = (&self.st, self.palette, &mut self.pics);
        let _ = self.lifts[i].paint(left, self.painted, self.scale, |q| st.paint(q, &p, pics, &mut vec![]));
    }
    fn place_caret(&mut self) {
        let before = self.st.line().filter(|f| f.focus && !f.all).map(|f| f.before());
        let _ = self.caret.visual.SetIsVisible(before.is_some());
        if let Some(before) = before {
            let (x, w) = self.column();
            let r = field_inner(w);
            let dx = self.gfx.shared.measure(&before, FIELD_TEXT, 400, None).0;
            let _ = self.caret.place(rect(x + r.x + dx.min(r.w), r.cy() - 9.0, 1.5, 18.0).scale(self.scale));
        }
    }

    /// New content unfolds from where the pointer is.
    fn enter(&mut self) {
        self.unroll();
        let spans = self.gfx.shared.spans.take().unwrap_or_default();
        let (left, view) = (self.column().0, self.view());
        let at = (self.mouse.1 - TITLE).clamp(0.0, view) + self.scroll;
        self.unfold = Unfold::new(&self.page, &self.raised, spans, (self.scroll, self.scroll + view), self.painted, at, left, self.scale, &self.motion).ok().flatten();
        self.rest();
    }
    fn unroll(&mut self) {
        if let Some(u) = self.unfold.take() {
            u.finish(&self.page);
        }
    }
    /// End every movement of the page at once.
    fn settle(&mut self) {
        self.unroll();
        self.lifts.clear();
    }
    /// Tidy up what has come to rest, and come back when the next thing will have.
    fn rest(&mut self) {
        let now = Instant::now();
        if self.unfold.as_ref().is_some_and(|u| u.until <= now) {
            self.unroll();
            // Whatever the pointer is on by now rises only here.
            self.hover = None;
            self.moved(self.mouse.0, self.mouse.1);
        }
        while let Some(i) = self.lifts.iter().position(|l| l.until.is_some_and(|u| u <= now)) {
            let l = self.lifts.remove(i);
            self.patch(l.at);
        }
        let next = self.lifts.iter().filter_map(|l| l.until).chain(self.unfold.iter().map(|u| u.until)).min();
        unsafe {
            match next {
                Some(t) => {
                    SetTimer(Some(self.hwnd), REST, t.saturating_duration_since(now).as_millis() as u32 + 5, None);
                }
                None => {
                    let _ = KillTimer(Some(self.hwnd), REST);
                }
            }
        }
    }
    fn fresh(&mut self) {
        self.fresh_at(0.0);
    }
    fn fresh_at(&mut self, y: f32) {
        self.settle();
        self.unhover();
        self.gfx.shared.spans.replace(Some(vec![]));
        self.paint_page();
        self.scroll_to(y, false);
        self.enter();
    }

    fn scroll_to(&mut self, y: f32, smooth: bool) {
        let most = (self.st.height(self.column().1) - self.view()).max(0.0);
        self.scroll = y.clamp(0.0, most);
        let on = if smooth { self.motion.retreat() } else { None };
        let _ = glide(&self.scroller, 0.0, -(self.scroll * self.scale).round(), on);
    }

    // ---------- the pointer ----------

    fn at(&self, x: f32, y: f32) -> Option<(bool, usize)> {
        let find = |v: &[Hit], x: f32, y: f32| v.iter().rposition(|h| h.at.contains(x, y));
        if y < TITLE {
            return find(&self.chrome_hits, x, y).map(|i| (true, i));
        }
        find(&self.hits, x - self.column().0, y - TITLE + self.scroll).map(|i| (false, i))
    }
    fn hit(&self, h: (bool, usize)) -> Option<&Hit> {
        if h.0 { &self.chrome_hits } else { &self.hits }.get(h.1)
    }
    fn unhover(&mut self) {
        let was = self.hover.take();
        let _ = self.glow.hide(self.motion.content_out());
        self.left(was);
        self.rest();
    }
    /// The pointer went away from there.
    fn left(&mut self, was: Option<(bool, usize)>) {
        match was {
            Some((true, i)) => {
                self.icons[i].grow(1.0, self.motion.follow());
                if i >= PAGES.len() {
                    self.paint_chrome();
                }
            }
            _ => self.lifts.iter_mut().for_each(|l| l.sink(&self.motion)),
        }
    }
    fn moved(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
        let now = self.at(x, y);
        let (px, py) = (x - self.column().0, y - TITLE + self.scroll);
        if now == self.hover {
            if let Some(l) = self.lifts.iter_mut().find(|l| l.until.is_none()).filter(|_| self.pressed.is_none()) {
                l.rise(px, py, &self.motion);
            }
            return;
        }
        let was = std::mem::replace(&mut self.hover, now);
        self.left(was);
        if let Some((true, i)) = now {
            self.icons[i].grow(if i < PAGES.len() { 1.07 } else { 1.14 }, self.motion.follow());
            if i >= PAGES.len() {
                self.paint_chrome();
            }
        }
        let Some((r, q, act)) = now.filter(|n| !n.0).and_then(|n| self.hit(n)).filter(|h| h.act != Act::Field).map(|h| (h.at, h.radius, h.act.clone())) else {
            let _ = self.glow.hide(self.motion.content_out());
            return self.rest();
        };
        let _ = self.glow.go(r.scale(self.scale), q * self.scale, self.motion.follow(), self.motion.content_in());
        if self.unfold.is_none() && self.motion.follow().is_some() {
            let i = self.lifts.iter().position(|l| l.at == r && l.act == act).or_else(|| {
                if self.lifts.len() > 3 {
                    let l = self.lifts.remove(0);
                    self.patch(l.at);
                }
                self.lifts.push(Lift::new(&self.gfx, &self.raised, act, r, q).ok()?);
                let i = self.lifts.len() - 1;
                self.paint_lift(i);
                self.patch(r);
                Some(i)
            });
            if let Some(i) = i {
                self.lifts[i].rise(px, py, &self.motion);
            }
        }
        self.rest();
    }
    fn down(&mut self, x: f32, y: f32) {
        self.moved(x, y);
        self.pressed = self.hover.and_then(|h| self.hit(h)).map(|h| h.act.clone());
        let _ = self.glow.squeeze(2.0 * self.scale, self.motion.feedback());
        match self.hover {
            Some((true, i)) => self.icons[i].grow(0.88, self.motion.feedback()),
            _ => self.lifts.iter().filter(|l| l.until.is_none()).for_each(|l| l.press(&self.motion)),
        }
        if let Some((r, q, top)) = self.hover.and_then(|n| Some((self.hit(n)?, n.0))).filter(|(h, _)| h.act != Act::Field).map(|(h, top)| (h.at, h.radius, top)) {
            let (k, left) = (self.scale, self.column().0);
            // On the page, seen from the corner below the title bar.
            let (r, y) = if top { (r, y) } else { (r.offset(left, -self.scroll), y - TITLE) };
            self.blooms[!top as usize].go(r.scale(k), q * k, x * k, y * k, &self.motion);
        }
        let focus = matches!(self.pressed, Some(Act::Field | Act::Clear));
        if self.st.line().is_some() && y >= TITLE {
            if self.pressed == Some(Act::Field) {
                let (cx, w) = self.column();
                let s = self.st.line().map(|f| f.string()).unwrap_or_default();
                let i = self.gfx.shared.char_at(&s, FIELD_TEXT, 400, x - cx - field_inner(w).x);
                if let Some(f) = self.st.line_mut() {
                    f.go(i);
                }
            }
            let (nowhere, champs) = (self.pressed.is_none(), self.st.page == Page::Champs);
            if let Some(f) = self.st.line_mut() {
                // Among the champions, choosing a role does not end the typing.
                f.focus = focus || (nowhere || champs) && f.focus;
            }
            self.paint_field();
        }
    }
    fn up(&mut self, x: f32, y: f32) {
        let _ = self.glow.squeeze(0.0, self.motion.bounce());
        match self.hover {
            Some((true, i)) => self.icons[i].grow(if i < PAGES.len() { 1.07 } else { 1.14 }, self.motion.bounce()),
            _ => self.lifts.iter().filter(|l| l.until.is_none()).for_each(|l| l.release(&self.motion)),
        }
        let act = self.at(x, y).and_then(|h| self.hit(h)).map(|h| h.act.clone());
        if let Some(a) = self.pressed.take().filter(|a| Some(a) == act.as_ref()) {
            self.act(a);
        }
    }

    // ---------- doing things ----------

    fn act(&mut self, a: Act) {
        match a {
            Act::Go(p) => self.go(p),
            Act::Min => self.later.push(Later::Show(self.hwnd, SW_MINIMIZE)),
            Act::Max => {
                let c = if unsafe { IsZoomed(self.hwnd) }.as_bool() { SW_RESTORE } else { SW_MAXIMIZE };
                self.later.push(Later::Show(self.hwnd, c));
            }
            Act::Close => self.close(),
            Act::Field => {}
            Act::Clear if self.st.page == Page::Champs => {
                self.st.find.set("");
                self.st.find.focus = true;
                self.found();
            }
            Act::Clear => {
                self.st.field.set("");
                self.st.field.focus = true;
                self.st.look = Look::Idle;
                self.st.opened = None;
                self.st.versus = None;
                self.asked += 1;
                self.fresh();
            }
            Act::Search => self.search(self.st.field.string()),
            Act::Me => self.search(String::new()),
            Act::Find(n) => self.search(n),
            Act::Overlay => self.set(|c| c.overlay = !c.overlay),
            Act::Lanes(n) => {
                self.set(|c| (c.lanes_on_tab, c.on_board) = (n > 0, n == 2));
                self.scroll_to(self.scroll, false);
            }
            Act::Rows(more) => self.set(|c| c.board.2 = overlay::spread(c.board.2, more)),
            Act::Cs => self.set(|c| c.cs = !c.cs),
            Act::Hotkey => self.set(|c| c.hotkey = !c.hotkey),
            Act::After => self.set(|c| c.after = !c.after),
            Act::Size(n) => self.set(|c| c.size = n),
            Act::Home => {
                self.set(|c| (c.at, c.board) = (Config::default().at, Config::default().board));
                // While it is being placed it only moves by hand, so start it over.
                if self.st.moving {
                    self.place(false);
                    self.place(true);
                }
            }
            Act::Place => self.place(!self.st.moving),
            Act::Open(id) => {
                let Look::Done(p) = &self.st.look else { return };
                let Some(m) = p.matches.iter().flatten().find(|m| m.id == id) else { return };
                self.st.opened = Some(views::Opened { of: m.clone(), data: None, story: None, part: 0, seat: 0, wide: None });
                self.st.field.focus = false;
                self.kept = self.scroll;
                self.work.detail(id);
                self.fresh();
            }
            Act::Back => self.back(),
            Act::Reload => self.reload(),
            Act::Expand(i) => {
                if let Some(o) = &mut self.st.opened {
                    o.wide = if o.wide == Some(i) { None } else { Some(i) };
                    self.settle();
                    self.paint_page();
                    self.scroll_to(self.scroll, true);
                }
            }
            Act::Part(n) => self.turn(|o| o.part = n),
            Act::Seat(n) => self.turn(|o| (o.part, o.seat) = (1, n)),
            Act::Champ(c, role) => {
                self.st.rune_note = "";
                if self.st.page == Page::Live {
                    return self.change(|s| s.build = Some((c, role)));
                }
                if !matches!(self.st.page, Page::Tiers | Page::Champs) {
                    self.leave(false);
                    self.open(Page::Champs);
                    self.kept = 0.0;
                } else if self.st.build.is_none() {
                    self.kept = self.scroll;
                }
                self.st.build = Some((c, role));
                self.fresh();
            }
            Act::Runes(champ, runes, shards) => {
                self.work.runes(champ, runes, shards);
                self.change(|s| s.rune_note = "Asking the client\u{2026}");
            }
            Act::Compare(with) => {
                if self.st.versus.is_none() {
                    self.kept = self.scroll;
                }
                self.st.field.focus = false;
                self.st.versus = Some(insight::Versus { with: with.clone(), data: None });
                self.work.versus(with);
                self.fresh();
            }
            Act::Calm(on) => self.set(|c| c.calm = on),
            Act::Speed(n) => self.set(|c| c.speed = n),
            Act::Watch(name) => {
                self.kept = self.scroll;
                self.watch(name);
            }
            Act::Again => {
                if let Some(w) = &self.st.watched {
                    self.watch(w.name.clone());
                }
            }
            Act::Tab(c) => self.change(|s| s.champs = c),
            Act::Kind(k) => self.change(|s| s.kind = k),
            Act::Role(r) => {
                self.change(|s| s.role = r);
                self.scroll_to(0.0, true);
            }
            Act::Notes => {
                self.kept = self.scroll;
                self.st.notes = true;
                self.fresh();
            }
            Act::Update => {
                self.work.look_for_update(update::Nudge::Asked);
                self.st.update = update::Search::Looking;
                self.paint_page();
            }
            Act::Renew => self.later.push(Later::Renew(self.hwnd, false)),
            Act::Install => {
                if update::settle() {
                    self.later.push(Later::Quit(self.hwnd));
                }
            }
            Act::Rank(r) => {
                self.set(|c| c.rank = r);
                self.work.rank(r);
            }
            Act::StartMenu => {
                self.set(|c| c.start_menu = !c.start_menu);
                shortcut::keep(self.st.cfg.start_menu);
            }
            Act::Share => {
                self.set(|c| c.share = !c.share);
                self.work.share(self.st.cfg.share);
            }
            Act::Collect => {
                self.set(|c| c.collect = !c.collect);
                self.work.collect(self.st.cfg.collect);
            }
            Act::PasteKey => {
                let s = pasted(self.hwnd).unwrap_or_default().trim().to_string();
                self.st.key_note = "";
                if tiers::is_key(&s) {
                    self.work.key(Some(s));
                } else if riot::Relay::read(&s).is_some() {
                    self.work.invite(Some(&s));
                } else {
                    self.st.key_note = "Copy an invite link (https://\u{2026}#\u{2026}) or a Riot key (RGAPI-\u{2026}) first";
                }
                if self.st.key_note.is_empty() {
                    self.st.tier_state = tiers::State::Checking;
                }
                (self.st.has_key, self.st.has_invite) = (self.work.has_key(), self.work.has_invite());
                match &self.st.watched {
                    Some(w) if self.st.key_note.is_empty() => self.watch(w.name.clone()),
                    _ => self.paint_page(),
                }
            }
            Act::DropInvite => {
                self.work.invite(None);
                (self.st.has_invite, self.st.key_note) = (false, "");
                self.paint_page();
            }
            Act::DropKey => {
                self.work.key(None);
                (self.st.has_key, self.st.key_note) = (false, "");
                self.paint_page();
            }
        }
    }
    fn watch(&mut self, name: String) {
        let id = self.work.watch(name.clone(), self.st.tiers.region.clone());
        self.st.key_note = "";
        self.st.field.focus = false;
        self.st.watched = Some(views::Watched { name, on: self.st.page, id, data: None });
        self.fresh();
    }
    fn unwatch(&mut self) -> bool {
        self.work.unwatch();
        self.st.watched.take().is_some()
    }
    /// Remember this place before something else takes it.
    fn leave(&mut self, players: bool) {
        let s = &mut self.st;
        let shown = players.then(|| Shown {
            look: std::mem::replace(&mut s.look, Look::Idle),
            field: s.field.string(),
            opened: s.opened.take(),
            versus: s.versus.take(),
            marks: std::mem::take(&mut s.marks),
            champs: s.champs,
        });
        self.trail.push(Stop { page: s.page, scroll: self.scroll, kept: self.kept, watched: s.watched.take(), build: s.build.take(), shown });
        if self.trail.len() > 12 {
            self.trail.remove(0);
        }
        self.name_trail();
    }
    fn name_trail(&mut self) {
        self.st.from = self.trail.last().map(|t| match &t.shown {
            Some(Shown { opened: Some(_), .. }) if t.page == Page::Players => "the match".into(),
            Some(Shown { look: Look::Done(d), .. }) if t.page == Page::Players => d.name.clone(),
            _ => PAGES.iter().find(|p| p.0 == t.page).map_or("", |p| p.1).to_string(),
        });
    }
    fn forget(&mut self) {
        self.trail.clear();
        self.st.from = None;
    }
    /// Through the tabs: a new start, so nothing to go back to.
    fn go(&mut self, p: Page) {
        if self.st.notes && p == self.st.page {
            return self.back();
        }
        if p != self.st.page {
            self.forget();
            self.open(p);
        }
    }
    /// Go back to where the last jump came from.
    fn retrace(&mut self) {
        let Some(t) = self.trail.pop() else { return };
        self.name_trail();
        self.work.unwatch();
        self.st.page = t.page;
        self.st.notes = false;
        (self.st.build, self.st.rune_note) = (t.build, "");
        (self.st.field.focus, self.st.find.focus) = (false, false);
        if let Some(s) = t.shown {
            self.asked += 1;
            (self.st.renewing, self.st.renew_note) = (false, "");
            self.st.field.set(&s.field);
            (self.st.look, self.st.opened, self.st.versus, self.st.marks, self.st.champs) = (s.look, s.opened, s.versus, s.marks, s.champs);
            // Ask again for whatever had not arrived.
            match &self.st.look {
                Look::Loading => self.work.lookup(self.asked, s.field),
                Look::Done(d) => self.work.mark(d.matches.iter().flatten().filter(|m| !self.st.marks.contains_key(&m.id)).cloned().collect()),
                _ => {}
            }
            if let Some(o) = self.st.opened.as_ref().filter(|o| o.data.is_none() || o.story.is_none()) {
                self.work.detail(o.of.id);
            }
            if let Some(v) = self.st.versus.as_ref().filter(|v| v.data.is_none()) {
                self.work.versus(v.with.clone());
            }
        }
        self.st.watched = t.watched.map(|w| views::Watched { id: self.work.watch(w.name.clone(), self.st.tiers.region.clone()), ..w });
        self.kept = t.kept;
        self.paint_chrome();
        self.fresh_at(t.scroll);
        self.follow_friends();
        self.scout();
    }
    fn can_go_back(&self) -> bool {
        self.st.watched.is_some() || self.st.built() || self.st.notes || self.st.page == Page::Players && (self.st.opened.is_some() || self.st.versus.is_some() || !self.trail.is_empty())
    }
    fn back(&mut self) {
        // One champion that was opened from another page.
        if self.st.built() && self.trail.last().is_some_and(|t| t.shown.is_none()) {
            return self.retrace();
        }
        let build = self.st.built() && self.st.build.take().is_some();
        if std::mem::take(&mut self.st.notes) || self.unwatch() || build || self.st.page == Page::Players && (self.st.opened.take().is_some() || self.st.versus.take().is_some()) {
            self.fresh_at(self.kept);
        } else if self.can_go_back() {
            self.retrace();
        }
    }
    /// Another part of the opened match.
    fn turn(&mut self, f: impl FnOnce(&mut views::Opened)) {
        if let Some(o) = &mut self.st.opened {
            f(o);
            self.fresh();
        }
    }
    /// Read up on the people of the game that is on screen.
    fn scout(&mut self) {
        let names: Vec<String> = match (&self.st.watched, &self.st.game) {
            (Some(w), _) if w.on == self.st.page => w.data.iter().flatten().flat_map(|b| b.sides.iter().flatten()).map(|s| s.name.clone()).collect(),
            (_, Some(g)) if self.st.page == Page::Live => g.ours.iter().chain(&g.theirs).map(|s| s.name.clone()).collect(),
            _ => return,
        };
        // Whoever hides their name is left alone.
        let new: Vec<String> = names.into_iter().filter(|n| n.contains('#') && !self.st.scouted.contains_key(n)).collect();
        if self.visible && !new.is_empty() {
            self.st.scouted.extend(new.iter().map(|n| (n.clone(), None)));
            self.work.scout(new);
        }
    }
    /// The same page with another choice made on it.
    fn change(&mut self, f: impl FnOnce(&mut State)) {
        f(&mut self.st);
        self.unroll();
        self.paint_page();
        self.scroll_to(self.scroll, false);
        stage::blink(&self.page, &self.motion);
    }
    /// Ask for the friends now and then, but only while they are looked at.
    fn follow_friends(&mut self) {
        let on = self.visible && self.st.page == Page::Friends;
        unsafe {
            if on {
                self.work.friends();
                SetTimer(Some(self.hwnd), FRIENDS, 10_000, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), FRIENDS);
            }
        }
    }
    fn set(&mut self, f: impl FnOnce(&mut Config)) {
        f(&mut self.st.cfg);
        self.st.cfg.save();
        self.motion = look::motion(self.st.cfg.calm, self.st.cfg.speed);
        self.paint_page();
        self.tick();
    }
    fn open(&mut self, p: Page) {
        if self.st.page == p {
            return;
        }
        if self.st.moving {
            self.place(false);
        }
        self.unwatch();
        self.st.page = p;
        self.st.notes = false;
        (self.st.build, self.st.rune_note) = (None, "");
        // Nothing found yet: whoever comes here wants to type.
        self.st.field.focus |= p == Page::Players && matches!(self.st.look, Look::Idle);
        if p == Page::Champs {
            // Every visit starts with all of them, ready to type.
            self.st.find.set("");
            self.st.find.focus = true;
        }
        self.st.key_note = "";
        self.paint_chrome();
        self.fresh();
        self.follow_friends();
        self.scout();
    }
    /// Read the profile on screen once more, while it stays there.
    fn reload(&mut self) {
        let Look::Done(p) = &self.st.look else { return };
        if !self.st.renewing {
            self.asked += 1;
            self.work.lookup(self.asked, format!("{}#{}", p.name, p.tag));
            (self.st.renewing, self.st.renew_note) = (true, "");
            self.pics.retry();
            self.paint_page();
        }
    }
    fn search(&mut self, q: String) {
        let q = q.trim().to_string();
        let st = &self.st;
        let same = |n: &str| n.eq_ignore_ascii_case(&q) || q.is_empty() && st.me.as_ref().is_some_and(|m| m.0 == n);
        let other = matches!(&st.look, Look::Done(d) if !same(&format!("{}#{}", d.name, d.tag)));
        if st.page != Page::Players || st.opened.is_some() || st.versus.is_some() || other {
            self.leave(true);
        }
        if self.st.page != Page::Players {
            self.open(Page::Players);
        }
        self.st.field.set(&q);
        self.st.field.focus = false;
        self.st.opened = None;
        self.st.versus = None;
        (self.st.renewing, self.st.renew_note) = (false, "");
        self.st.marks.clear();
        self.unwatch();
        self.asked += 1;
        self.pics.retry();
        if !q.is_empty() && !q.contains('#') {
            self.st.look = Look::Lost(LookupError::NoTag);
            self.st.field.focus = true;
        } else {
            self.st.look = Look::Loading;
            self.work.lookup(self.asked, q);
        }
        self.fresh();
    }
    fn place(&mut self, on: bool) {
        self.st.moving = on;
        self.placing = on.then(Instant::now);
        // Clicks go through the strip to the game, except while it is being placed. A layered window
        // that only the compositor draws into never gets the mouse, so that has to go as well.
        unsafe {
            for h in [self.overlay.hwnd, self.board.hwnd] {
                let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
                let through = (WS_EX_TRANSPARENT | WS_EX_LAYERED).0 as isize;
                SetWindowLongPtrW(h, GWL_EXSTYLE, if on { ex & !through } else { ex | through });
            }
        }
        if on {
            self.overlay.hide(&Motion { reduced: true, ..self.motion });
            self.board.hide();
        }
        if self.st.page == Page::Settings {
            self.paint_page();
        }
        self.tick();
    }
    /// A new version starts when nobody would notice.
    fn renew_unseen(&mut self) {
        if !self.visible && !self.awaited && self.st.game.is_none() && matches!(self.st.update, update::Search::Ready(_)) {
            self.later.push(Later::Renew(self.hwnd, true));
        }
    }
    fn close(&mut self) {
        if self.st.moving {
            self.place(false);
        }
        match self.over.take() {
            // It was open before: back to that, below the game.
            Some((mut place, true)) => {
                if place.showCmd == SW_SHOWNORMAL.0 as u32 {
                    place.showCmd = SW_SHOWNOACTIVATE.0 as u32;
                }
                return self.later.push(Later::Under(self.hwnd, place, self.front_game()));
            }
            Some((mut place, false)) => {
                place.showCmd = SW_HIDE.0 as u32;
                self.later.push(Later::Under(self.hwnd, place, self.front_game()));
            }
            None => self.later.push(Later::Show(self.hwnd, SW_HIDE)),
        }
        self.visible = false;
        self.work.seen.store(false, std::sync::atomic::Ordering::Relaxed);
        self.follow_friends();
        self.renew_unseen();
        // Give back what only the window needed.
        self.settle();
        self.icons[LOGO].hop(false, 0.0, &self.motion);
        let _ = self.page.paint(1.0, 1.0, 1.0, |_| {});
        self.pics.clear();
        self.gfx.trim();
    }
    fn front_game(&self) -> Option<HWND> {
        self.st.game.as_ref().and_then(|_| game_area()).map(|g| g.0)
    }
    /// Follow Shift+Tab and the panel it opens. Windows tells about the keys as well, but a game can
    /// switch that off, and then only looking helps. The panel waits for Tab to be let go, because the
    /// game would believe it is still held if it lost the keyboard before.
    fn follow_keys(&mut self, game: Option<HWND>, front: HWND) {
        let ours = front == self.hwnd;
        let near = self.st.cfg.hotkey && self.st.game.is_some() && (self.over.is_some() || game == Some(front));
        let tab = unsafe { GetAsyncKeyState(VK_TAB.0 as i32) };
        self.keys = match self.keys {
            Keys::Up if near && tab != 0 && held(VK_SHIFT) && !held(VK_MENU) => Keys::Down,
            Keys::Down if tab >= 0 => {
                self.summon();
                Keys::Up
            }
            Keys::Done if tab >= 0 => Keys::Up,
            k => k,
        };
        let (Some((at, had)), true) = (self.since, self.over.is_some()) else { return };
        if ours {
            self.since = Some((at, true));
        } else if game == Some(front) {
            let (mut p, mut r) = (POINT::default(), RECT::default());
            let away = unsafe { GetCursorPos(&mut p).is_ok() && GetWindowRect(self.hwnd, &mut r).is_ok() && !PtInRect(&r, p).as_bool() };
            if (held(VK_LBUTTON) || held(VK_RBUTTON)) && away {
                self.close();
            } else if !had && at.elapsed().as_millis() < 1500 {
                self.later.push(Later::Front(self.hwnd));
            }
        } else if had && !front.is_invalid() {
            // Somewhere else altogether.
            self.close();
        }
    }
    /// Shift+Tab in a game: both teams on top of it, and away again.
    fn summon(&mut self) {
        if self.over.is_some() {
            return self.close();
        }
        if self.st.game.is_none() {
            return;
        }
        let area = game_area().map_or_else(|| monitor_of(self.hwnd), |g| g.1);
        let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let _ = unsafe { GetWindowPlacement(self.hwnd, &mut place) };
        self.over = Some((place, self.visible));
        self.since = Some((Instant::now(), false));
        self.go(Page::Live);
        self.later.push(Later::Over(self.hwnd, area));
        self.appear();
    }
    /// The game is over, or somebody went elsewhere: an ordinary window again.
    fn unpin(&mut self) {
        if let Some((place, true)) = self.over.take() {
            self.later.push(Later::Under(self.hwnd, place, None));
        } else {
            self.later.push(Later::Peek(self.hwnd));
        }
    }
    /// Show how the match went that just ended.
    fn review(&mut self, m: data::Match) {
        if self.over.is_some() {
            self.unpin();
        }
        self.search(String::new());
        self.work.detail(m.id);
        self.st.opened = Some(views::Opened { of: m, data: None, story: None, part: 1, seat: 0, wide: None });
        self.kept = 0.0;
        self.later.push(Later::Peek(self.hwnd));
        let shown = self.visible;
        self.appear();
        if shown {
            self.fresh();
        }
    }
    fn wake(&mut self) {
        let c = if unsafe { IsIconic(self.hwnd) }.as_bool() { SW_RESTORE } else { SW_SHOW };
        self.later.push(Later::Show(self.hwnd, c));
        self.appear();
    }
    fn appear(&mut self) {
        if !std::mem::replace(&mut self.visible, true) {
            self.work.seen.store(true, std::sync::atomic::Ordering::Relaxed);
            self.work.look_for_update(update::Nudge::Opened);
            self.work.me();
            (self.st.has_key, self.st.has_invite) = (self.work.has_key(), self.work.has_invite());
            self.layout();
            self.fresh_at(self.scroll);
            self.follow_friends();
        }
    }

    fn news(&mut self) {
        let (mut page, mut whole) = (false, false);
        while let Ok(n) = self.work.news.try_recv() {
            match n {
                News::Names(n) => {
                    self.st.names = n;
                    self.pics.retry();
                    page = true;
                }
                News::Profile(id, r) if id == self.asked && std::mem::take(&mut self.st.renewing) => {
                    match r {
                        Ok(p) => {
                            // Only what is new needs a score.
                            self.work.mark(p.matches.iter().flatten().filter(|m| !self.st.marks.contains_key(&m.id)).cloned().collect());
                            self.st.look = Look::Done(p);
                        }
                        Err(LookupError::NoClient) => self.st.renew_note = "League isn\u{2019}t open",
                        Err(_) => self.st.renew_note = "Could not be read again",
                    }
                    page = true;
                }
                News::Profile(id, r) if id == self.asked => {
                    self.st.look = match r {
                        Ok(p) => {
                            let name = format!("{}#{}", p.name, p.tag);
                            self.st.field.set(&name);
                            self.st.cfg.remember(&name);
                            self.work.mark(p.matches.clone().unwrap_or_default());
                            Look::Done(p)
                        }
                        Err(e) => Look::Lost(e),
                    };
                    whole |= self.st.page == Page::Players;
                }
                News::Profile(..) => {}
                News::History(puuid, all) => {
                    if let Look::Done(p) = &mut self.st.look {
                        if p.puuid == puuid {
                            p.seen = all;
                            page |= self.st.page == Page::Players;
                        }
                    }
                }
                News::Detail(id, d) => {
                    if let Some(o) = self.st.opened.as_mut().filter(|o| o.of.id == id) {
                        o.seat = d.as_ref().and_then(|d| insight::mine(d, &o.of)).map_or(1, |l| l.seat);
                        o.data = Some(d);
                        whole |= self.st.page == Page::Players;
                    }
                }
                News::Mark(id, k) => {
                    self.st.marks.insert(id, k);
                    page |= self.st.page == Page::Players;
                }
                News::Scout(name, d) => {
                    self.st.scouted.insert(name, d);
                    page |= self.st.page == Page::Live || self.st.watched.is_some();
                }
                News::Versus(name, d) => {
                    // Nobody compares themself with themself: take whoever was looked up before.
                    if let (true, Some(d), Look::Done(me)) = (name.is_empty(), &d, &self.st.look) {
                        let shown = format!("{}#{}", me.name, me.tag);
                        let other = self.st.cfg.recent.iter().find(|n| !n.eq_ignore_ascii_case(&shown)).cloned();
                        if let (true, Some(v), Some(o)) = (d.puuid == me.puuid, self.st.versus.as_mut().filter(|v| v.with.is_empty() && v.data.is_none()), other) {
                            v.with = o.clone();
                            self.work.versus(o);
                        }
                    }
                    if let Some(v) = self.st.versus.as_mut().filter(|v| v.with == name) {
                        v.data = Some(d);
                        whole |= self.st.page == Page::Players;
                    }
                }
                News::Runes(s) => {
                    self.st.rune_note = s;
                    page = true;
                }
                News::Picking(c) => {
                    self.st.picking = c;
                    if self.st.page == Page::Live && self.st.game.is_none() {
                        (self.st.build, self.st.rune_note) = (None, "");
                        whole = true;
                    }
                    self.paint_chrome();
                }
                News::Story(id, g) => {
                    if let Some(o) = self.st.opened.as_mut().filter(|o| o.of.id == id) {
                        o.story = Some(g);
                        page |= self.st.page == Page::Players;
                    }
                }
                News::Watch(id, b) => {
                    if let Some(w) = self.st.watched.as_mut().filter(|w| w.id == id) {
                        let first = w.data.is_none();
                        w.data = Some(b.map(|mut b| {
                            b.arrange(&self.st.tiers);
                            b
                        }));
                        whole |= first && w.on == self.st.page;
                        page |= w.on == self.st.page;
                    }
                }
                News::Friends(f) => {
                    let first = self.st.friends.is_none();
                    self.st.friends = Some(f);
                    whole |= first && self.st.page == Page::Friends;
                    page |= self.st.page == Page::Friends;
                }
                News::Update(v) => {
                    let ready = matches!(v, update::Search::Ready(_));
                    self.st.update = v;
                    if ready {
                        self.paint_chrome();
                    }
                    page |= self.st.page == Page::Settings;
                    self.renew_unseen();
                }
                News::Tiers(t, s) => {
                    if let Some(t) = t {
                        self.st.tiers = t;
                    }
                    self.st.tier_state = s;
                    page |= matches!(self.st.page, Page::Tiers | Page::Champs) || self.st.page == Page::Live && self.st.picking.is_some();
                }
                News::Me(name, icon) => {
                    self.st.me = Some((name, icon));
                    self.paint_chrome();
                }
                News::Over(m) => {
                    self.awaited = false;
                    // Whoever is in the next game already does not want to read about the last one.
                    match m.filter(|m| self.st.cfg.after && !m.remake && self.st.game.is_none() && !self.st.moving) {
                        Some(m) => self.review(m),
                        None => self.renew_unseen(),
                    }
                }
                News::Pic(p, size, px) => {
                    let mine = matches!((&p, &self.st.me), (data::Pic::Face(i), Some(m)) if *i == m.1);
                    self.pics.put(p, size, px);
                    if mine {
                        self.paint_chrome();
                    }
                    page = true;
                }
                News::Game(g) => {
                    let changed = g.is_some() != self.st.game.is_some();
                    if g.is_none() {
                        self.st.scouted.clear();
                    }
                    if let Some(g) = &g {
                        self.overlay.hear(g);
                    }
                    self.st.game = g;
                    if changed {
                        self.awaited = self.st.game.is_none();
                        if self.awaited && self.over.is_some() {
                            self.unpin();
                        }
                        self.renew_unseen();
                        self.paint_chrome();
                        whole |= self.st.page == Page::Live;
                    }
                    page |= self.st.page == Page::Live;
                }
            }
        }
        if self.visible {
            self.scout();
            if whole {
                self.fresh();
            } else if page {
                unsafe {
                    SetTimer(Some(self.hwnd), PAINT, 40, None);
                }
            }
        }
        self.tick();
    }

    fn paint_news(&mut self) {
        if !self.visible {
            let _ = unsafe { KillTimer(Some(self.hwnd), PAINT) };
            return;
        }
        self.paint_page();
        // It may have become shorter than where it was scrolled to.
        if self.scroll > (self.st.height(self.column().1) - self.view()).max(0.0) {
            self.scroll_to(self.scroll, true);
        }
    }

    /// Decide about the overlay. Runs twenty times a second during a game, and not at all otherwise.
    fn tick(&mut self) {
        let area = game_area();
        let front = unsafe { GetForegroundWindow() };
        let playing = self.st.cfg.overlay && self.st.game.is_some() && (work::testing() || area.is_some_and(|a| a.0 == front));
        self.follow_keys(area.map(|a| a.0), front);
        // Only while the game is in front, so that Shift+Tab stays what it is everywhere else.
        let hot = self.st.cfg.hotkey && self.st.game.is_some() && (self.over.is_some() || area.is_some_and(|a| a.0 == front));
        if hot != self.hot {
            unsafe {
                if hot {
                    // Somebody else may have it; then it is asked for again in a moment.
                    self.hot = RegisterHotKey(Some(self.hwnd), HOTKEY, MOD_SHIFT | MOD_NOREPEAT, VK_TAB.0 as u32).is_ok();
                } else {
                    let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY);
                    self.hot = false;
                }
            }
        }
        if playing || self.st.moving {
            let sample;
            let g = match (&self.st.game, self.placing) {
                (Some(g), _) => g,
                (None, at) => {
                    let t = 1082.0 + at.map_or(0.0, |a| a.elapsed().as_secs_f64());
                    sample = live::sample(t);
                    self.overlay.hear(&sample);
                    &sample
                }
            };
            let tab = held(VK_TAB) && self.keys == Keys::Up && self.over.is_none();
            let open = self.st.cfg.lanes_on_tab && (self.st.moving || tab);
            let on_board = self.st.cfg.on_board;
            let r = area.map_or_else(|| monitor_of(self.hwnd), |a| a.1);
            let dpi = unsafe { GetDpiForWindow(area.map_or(self.hwnd, |a| a.0)) } as f32 / 96.0;
            let _ = self.overlay.show(g, open && !on_board, self.st.moving, r, dpi.max(1.0), &self.st.cfg, &mut self.pics, &self.motion);
            if open && on_board && !g.rows().is_empty() {
                let _ = self.board.show(g, self.st.moving, r, self.st.cfg.board);
            } else {
                self.board.hide();
            }
            for pic in self.pics.wanted.drain(..) {
                self.work.pic(pic);
            }
        } else {
            self.overlay.hide(&self.motion);
            self.board.hide();
        }
        self.overlay.tick();
        let need = self.st.moving || self.st.game.is_some() || self.overlay.shown() || unsafe { IsWindowVisible(self.overlay.hwnd) }.as_bool();
        if need != self.ticking {
            self.ticking = need;
            unsafe {
                if need {
                    SetTimer(Some(self.hwnd), TICK, 50, None);
                } else {
                    let _ = KillTimer(Some(self.hwnd), TICK);
                }
            }
        }
    }

    // ---------- the keyboard ----------

    fn key(&mut self, k: VIRTUAL_KEY) {
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        let writing = self.st.line().is_some_and(|f| f.focus);
        let champs = self.st.page == Page::Champs;
        let page = self.view() * 0.85;
        match k {
            VK_ESCAPE if self.st.moving => return self.place(false),
            VK_1 | VK_2 | VK_3 | VK_4 | VK_5 | VK_6 if ctrl => return self.go(PAGES[(k.0 - VK_1.0) as usize].0),
            VK_F if ctrl && champs && self.st.build.is_none() => {
                self.scroll_to(0.0, true);
                self.st.find.focus = true;
                self.st.find.all = !self.st.find.text.is_empty();
            }
            VK_L | VK_F if ctrl => {
                self.go(Page::Players);
                self.scroll_to(0.0, true);
                self.st.field.focus = true;
                self.st.field.all = !self.st.field.text.is_empty();
            }
            VK_ESCAPE | VK_BACK if self.can_go_back() && !writing => return self.back(),
            VK_ESCAPE if self.over.is_some() && !writing => return self.close(),
            VK_DOWN => return self.scroll_to(self.scroll + 70.0, true),
            VK_UP => return self.scroll_to(self.scroll - 70.0, true),
            VK_NEXT => return self.scroll_to(self.scroll + page, true),
            VK_PRIOR => return self.scroll_to(self.scroll - page, true),
            VK_F5 => {
                if self.st.page == Page::Players {
                    self.reload();
                }
                return;
            }
            _ if !writing => return,
            VK_RETURN if champs => {
                let first = self.st.pool().first().map(|c| (c.0, self.st.home(&c.2)));
                return first.map_or((), |(c, role)| self.act(Act::Champ(c, role)));
            }
            VK_RETURN => return self.search(self.st.field.string()),
            _ => {
                let paste = if k == VK_V && ctrl { pasted(self.hwnd) } else { None };
                let Some(f) = self.st.line_mut() else { return };
                match k {
                    VK_ESCAPE => f.focus = false,
                    VK_BACK => f.erase(false),
                    VK_DELETE => f.erase(true),
                    VK_LEFT => f.go(f.at.saturating_sub(1)),
                    VK_RIGHT => f.go(f.at + 1),
                    VK_HOME => f.go(0),
                    VK_END => f.go(usize::MAX),
                    VK_A if ctrl => f.all = !f.text.is_empty(),
                    VK_V if ctrl => f.insert(paste.as_deref().unwrap_or_default().trim()),
                    _ => return,
                }
            }
        }
        self.typed();
    }
    /// Something changed in the line of text. The champions follow it at once.
    fn typed(&mut self) {
        if self.st.page == Page::Champs { self.found() } else { self.paint_field() }
    }
    fn found(&mut self) {
        self.settle();
        self.unhover();
        self.paint_page();
        self.scroll_to(0.0, false);
    }
    fn char(&mut self, c: u16, high: &mut Option<u16>) {
        // Among the champions, any letter starts a search.
        if self.st.page == Page::Champs && c > 32 {
            self.st.find.focus = true;
        }
        if !self.st.line().is_some_and(|f| f.focus) {
            return;
        }
        let units: Vec<u16> = high.take().into_iter().chain([c]).collect();
        match String::from_utf16(&units) {
            Ok(s) if c >= 32 && c != 127 => {
                if let Some(f) = self.st.line_mut() {
                    f.insert(&s);
                }
                self.typed();
            }
            Err(_) if (0xD800..0xDC00).contains(&c) => *high = Some(c),
            _ => {}
        }
    }
}

fn pasted(h: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(h)).ok()?;
        let s = GetClipboardData(13).ok().and_then(|d| {
            let g = HGLOBAL(d.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() {
                return None;
            }
            let most = GlobalSize(g) / 2;
            let all = std::slice::from_raw_parts(p, most.min(256));
            let s = String::from_utf16_lossy(&all[..all.iter().position(|c| *c == 0).unwrap_or(all.len())]);
            let _ = GlobalUnlock(g);
            Some(s)
        });
        let _ = CloseClipboard();
        s
    }
}

fn point(l: LPARAM) -> (i32, i32) {
    ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32)
}

unsafe extern "system" fn main_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    thread_local! {
        static HIGH: RefCell<Option<u16>> = const { RefCell::new(None) };
        static TASKBAR: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    }
    let dip = |a: &App| {
        let (x, y) = point(l);
        (x as f32 / a.scale, y as f32 / a.scale)
    };
    // The same point, for messages that speak in screen coordinates.
    let nc = |a: &App| {
        let (x, y) = point(l);
        let mut p = POINT { x, y };
        let _ = ScreenToClient(h, &mut p);
        (p.x as f32 / a.scale, p.y as f32 / a.scale)
    };
    let zero = LRESULT(0);
    match m {
        WM_NCCALCSIZE if w.0 != 0 => {
            // Keep the side and bottom borders for resizing, drop the title bar.
            let p = &mut *(l.0 as *mut NCCALCSIZE_PARAMS);
            let top = p.rgrc[0].top;
            let r = DefWindowProcW(h, m, w, l);
            p.rgrc[0].top = top;
            if IsZoomed(h).as_bool() {
                let d = GetDpiForWindow(h);
                p.rgrc[0].top += GetSystemMetricsForDpi(SM_CYFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d);
            }
            return r;
        }
        WM_NCHITTEST => {
            let r = DefWindowProcW(h, m, w, l);
            if r.0 as u32 != HTCLIENT {
                return r;
            }
            let on = with(|a| {
                let (x, y) = nc(a);
                if y < 5.0 && !IsZoomed(h).as_bool() {
                    return HTTOP;
                }
                match a.at(x, y) {
                    Some(k) if a.hit(k).is_some_and(|h| h.act == Act::Max) => HTMAXBUTTON,
                    None if y < TITLE => HTCAPTION,
                    _ => HTCLIENT,
                }
            });
            return LRESULT(on.unwrap_or(HTCLIENT) as isize);
        }
        // Over the maximise button Windows wants to show its layouts, so it speaks for itself.
        WM_NCMOUSEMOVE => {
            with(|a| {
                let (x, y) = nc(a);
                a.moved(x, y);
            });
            let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 });
        }
        WM_NCLBUTTONDOWN if w.0 as u32 == HTMAXBUTTON => return zero,
        WM_NCLBUTTONUP if w.0 as u32 == HTMAXBUTTON => {
            with(|a| a.act(Act::Max));
            return zero;
        }
        WM_MOUSEMOVE => {
            with(|a| {
                let (x, y) = dip(a);
                a.moved(x, y);
            });
            let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
            return zero;
        }
        WM_MOUSELEAVE | WM_NCMOUSELEAVE => {
            with(|a| a.unhover());
        }
        WM_LBUTTONDOWN => {
            SetCapture(h);
            with(|a| {
                let (x, y) = dip(a);
                a.down(x, y);
            });
            return zero;
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            with(|a| {
                let (x, y) = dip(a);
                a.up(x, y);
            });
            return zero;
        }
        WM_MOUSEWHEEL => {
            let d = (w.0 >> 16 & 0xffff) as i16 as f32 / 120.0;
            with(|a| {
                a.unhover();
                a.scroll_to(a.scroll - d * 110.0, true);
            });
            return zero;
        }
        WM_SETCURSOR if (l.0 & 0xffff) as u32 == HTCLIENT => {
            let on = with(|a| a.hover.and_then(|k| a.hit(k)).map(|h| h.act == Act::Field)).flatten();
            let c = match on {
                Some(true) => IDC_IBEAM,
                Some(false) => IDC_HAND,
                None => IDC_ARROW,
            };
            if let Ok(c) = LoadCursorW(None, c) {
                SetCursor(Some(c));
            }
            return LRESULT(1);
        }
        WM_XBUTTONUP if (w.0 >> 16 & 0xffff) as u16 == XBUTTON1 => {
            with(|a| {
                if a.can_go_back() {
                    a.back();
                }
            });
            return LRESULT(1);
        }
        WM_HOTKEY => {
            with(|a| {
                a.keys = Keys::Done;
                a.summon();
            });
            return zero;
        }
        WM_KEYDOWN => {
            with(|a| a.key(VIRTUAL_KEY(w.0 as u16)));
            return zero;
        }
        WM_CHAR => {
            HIGH.with(|x| with(|a| a.char(w.0 as u16, &mut x.borrow_mut())));
            return zero;
        }
        WM_SIZE if w.0 as u32 != SIZE_MINIMIZED => {
            with(|a| a.layout());
        }
        WM_DPICHANGED => {
            let r = *(l.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            with(|a| a.layout());
            return zero;
        }
        WM_GETMINMAXINFO => {
            let k = GetDpiForWindow(h) as f32 / 96.0;
            (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (860.0 * k) as i32, y: (480.0 * k) as i32 };
            return zero;
        }
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            with(|a| a.restyle());
        }
        WM_DISPLAYCHANGE => {
            with(|a| {
                if a.gfx.recover() {
                    a.overlay.restyle();
                }
                a.layout();
            });
        }
        WM_TIMER => {
            with(|a| match w.0 {
                FRIENDS => a.work.friends(),
                REST => a.rest(),
                PAINT => a.paint_news(),
                QUIET => {
                    let _ = KillTimer(Some(h), QUIET);
                    a.gfx.trim();
                }
                _ => a.tick(),
            });
            return zero;
        }
        WM_NEWS => {
            with(|a| a.news());
            return zero;
        }
        WM_WAKE => {
            with(|a| a.wake());
            return zero;
        }
        WM_TRAY => {
            match l.0 as u32 {
                WM_LBUTTONUP => {
                    with(|a| a.wake());
                }
                WM_RBUTTONUP => menu(h),
                _ => {}
            }
            return zero;
        }
        WM_LEAVE => {
            with(|a| a.later.push(Later::Quit(h)));
            return zero;
        }
        WM_CLOSE => {
            with(|a| a.close());
            return zero;
        }
        WM_ENDSESSION if w.0 != 0 => tray(h, NIM_DELETE),
        WM_ERASEBKGND => return LRESULT(1),
        _ if m == TASKBAR.with(|t| *t) => tray(h, NIM_ADD),
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

unsafe fn menu(h: HWND) {
    let Ok(m) = CreatePopupMenu() else { return };
    let on = with(|a| a.st.cfg.overlay).unwrap_or(false);
    let _ = AppendMenuW(m, MF_STRING, 1, w!("Open Ambush.GG"));
    let _ = AppendMenuW(m, if on { MF_STRING | MF_CHECKED } else { MF_STRING }, 2, w!("In-game overlay"));
    let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(m, MF_STRING, 3, w!("Quit"));
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    // Without this the menu would stay open after a click elsewhere.
    let _ = SetForegroundWindow(h);
    let got = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, h, None);
    let _ = DestroyMenu(m);
    with(|a| match got.0 {
        1 => a.wake(),
        2 => a.act(Act::Overlay),
        3 => a.later.push(Later::Quit(h)),
        _ => {}
    });
}

unsafe extern "system" fn over_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_NCHITTEST => {
            let (x, y) = point(l);
            let on = with(|a| a.st.moving && (h == a.board.hwnd || a.overlay.hit(x, y))).unwrap_or(false);
            return LRESULT(if on { HTCAPTION as isize } else { HTTRANSPARENT as isize });
        }
        WM_EXITSIZEMOVE => {
            with(|a| {
                let r = game_area().map_or_else(|| monitor_of(a.hwnd), |g| g.1);
                if h == a.board.hwnd {
                    a.st.cfg.board = a.board.share(r, a.st.cfg.board.2, a.st.game.as_ref().is_some_and(|g| g.right));
                } else {
                    a.st.cfg.at = a.overlay.share(r);
                }
                a.st.cfg.save();
            });
        }
        WM_MOUSEWHEEL => {
            with(|a| {
                if a.st.moving && h == a.board.hwnd {
                    a.act(Act::Rows((w.0 >> 16) as i16 > 0));
                }
            });
            return LRESULT(0);
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_CLOSE => return LRESULT(0),
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

