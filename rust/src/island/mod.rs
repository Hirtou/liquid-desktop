//! Динамический остров: капсула сверху экрана. Музыка, таймер, фокус, звонок, погода, уведомления, помощники.
//! Отдельная программа (--island): настройки берёт из папки острова и из общих настроек виджетов.
mod agents;
mod draw;
#[cfg(feature = "film")]
pub mod film;
pub mod glass;
mod hangup;
mod sense;
mod test;

use crate::config::{system_lang, Store, Words};
use crate::gpu::*;
use crate::paint::*;
use crate::skins::Look;
use crate::win::{self, Menu, Mon};
use crate::{audio, bg, comet, ipc, media, time};
use serde_json::{Map, Value};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicPtr, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::{ID2D1Geometry, ID2D1PathGeometry1};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WIN: (f32, f32) = (1100.0, 200.0);
const TOP: f32 = 8.0;
const H: f32 = 36.0;
const GAP: f32 = 8.0;
const LINE: (f32, f32) = (110.0, 5.0);
const SWAP_T: f32 = 0.5;
const WPILL: f32 = 74.0;
const SNAP: f32 = 3.0;
const ORANGE: Col = rgb(0xff9f0a);
const RED: Col = rgb(0xff453a);
const GREEN: Col = rgb(0x30d158);
const YELLOW: Col = rgb(0xffd60a);
const TOMATO: Col = rgb(0xff6b5a);
const GOLD: Col = rgb(0xffcf5a);
const HANGUP: Col = rgb(0xff3b30);

/// Вид: что показано и как. big: 0 — капсула, 1 — раскрыто, 2 — капсула с названием песни. toast — какое уведомление.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View { kind: &'static str, big: u8, toast: &'static str }
const fn view(kind: &'static str, big: u8) -> View { View { kind, big, toast: "" } }
fn size_of(v: View) -> (f32, f32) {
    match (v.kind, v.big) {
        ("music", 0) => (236.0, H), ("music", 1) => (384.0, 156.0), ("music", _) => (372.0, H),
        ("timer", 0) => (164.0, H), ("focus", 0) => (172.0, H), ("timer" | "focus", _) => (364.0, 100.0),
        ("agent", 0) => (236.0, H), ("agent", _) => (392.0, 108.0),
        ("call", 0) => (204.0, H), ("call", _) => (372.0, 100.0),
        ("weather", 0) => (116.0, H), ("weather", _) => (384.0, 164.0),
        ("clock", 0) => (116.0, H),
        ("newyear", 0) => (150.0, H), ("newyear", _) => (384.0, 132.0),
        ("line", _) => LINE,
        _ => (236.0, H), // микрофон и часы раскрытые
    }
}
fn toast_size(k: &str) -> (f32, f32) {
    match k { "volume" => (270.0, H), "clip" => (300.0, H), "caps" => (196.0, H), "device" => (290.0, H), "island" => (260.0, H), "weather" => (300.0, H), "layout" => (196.0, H), "shot" => (340.0, 88.0), "notif" => (392.0, 68.0), _ => (240.0, H) }
}
fn ease(t: f32) -> f32 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3) }
fn pill_w(k: Option<&str>) -> f32 { match k { Some("call") => 92.0, Some("clock") => 64.0, _ => H } }

#[derive(Clone, Copy)]
struct Spring { x: f32, to: f32, v: f32, k: f32, z: f32 }
impl Spring {
    fn new(x: f32, k: f32, z: f32) -> Spring { Spring { x, to: x, v: 0.0, k, z } }
    fn jump(&mut self, x: f32) { (self.x, self.to, self.v) = (x, x, 0.0); }
    fn step(&mut self, dt: f32) -> bool {
        if self.x == self.to && self.v == 0.0 { return false; }
        let n = (dt / 0.004).ceil().max(1.0);
        let c = 2.0 * self.z * self.k.sqrt();
        for _ in 0..n as i32 {
            let a = self.k * (self.to - self.x) - c * self.v;
            self.v += a * dt / n;
            self.x += self.v * dt / n;
        }
        if (self.to - self.x).abs() < 0.02 && self.v.abs() < 0.3 { (self.x, self.v) = (self.to, 0.0); }
        true
    }
    fn still(&self) -> bool { self.x == self.to }
}
#[derive(Default)]
struct Toast {
    kind: &'static str, until: Option<Instant>, text: String, name: String, code: String, app: String, title: String, link: Option<&'static str>, color: u32,
    img: Option<Rc<Img>>, dib: Option<Arc<Vec<u8>>>, size: (u32, u32), secret: bool, event: String, at: String, minutes: f64, temp: Option<i64>, precip: String,
}
#[derive(Clone, Default)]
struct Hour { t: String, temp: i64, code: i64, day: bool, pop: f64 }
#[derive(Clone, Default)]
struct Weather { temp: i64, feels: Option<i64>, hi: Option<i64>, lo: Option<i64>, code: i64, day: bool, text: String, city: String, hours: Vec<Hour>, updated: f64 }
/// Форма острова на этот кадр.
#[derive(Clone, Default)]
struct Shape { pill: R, bub: Option<R>, wp: Option<R>, bub2: Option<R>, blob: Option<R>, geo: Option<ID2D1Geometry>, bounds: R }

/// Настройки самого острова: его config.json, общий с версией на Python.
struct Set { path: PathBuf, m: Map<String, Value>, at: Option<SystemTime>, ro: bool }
fn stamp(p: &PathBuf) -> Option<SystemTime> { std::fs::metadata(p).and_then(|m| m.modified()).ok() }
fn load(p: &PathBuf) -> Option<Map<String, Value>> { serde_json::from_str(std::fs::read_to_string(p).ok()?.trim_start_matches('\u{feff}')).ok() }
/// Записать json, как это делает Python: отступ в один пробел, через временный файл.
fn store(p: &PathBuf, m: &Map<String, Value>) {
    let mut b = vec![];
    let mut s = serde_json::Serializer::with_formatter(&mut b, serde_json::ser::PrettyFormatter::with_indent(b" "));
    if serde::Serialize::serialize(m, &mut s).is_err() { return; }
    let tmp = p.with_extension("json.island.tmp");
    if std::fs::write(&tmp, b).is_err() { return; }
    for i in 0..8 { if std::fs::rename(&tmp, p).is_ok() { return; } std::thread::sleep(Duration::from_millis(30 * (i + 1))); }
}
impl Set {
    fn reload(&mut self) -> bool {
        let m = stamp(&self.path);
        if m.is_none() || m == self.at { return false; }
        let Some(v) = load(&self.path) else { return false };
        (self.m, self.at) = (v, m);
        true
    }
    fn flag(&self, k: &str, or: bool) -> bool { self.m.get(k).and_then(|v| v.as_bool()).unwrap_or(or) }
    fn str(&self, k: &str) -> Option<String> { self.m.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from) }
    fn set(&mut self, k: &str, v: Value) {
        self.reload();
        self.m.insert(k.into(), v);
        if self.ro { return; }
        store(&self.path, &self.m);
        self.at = stamp(&self.path);
    }
}

// ---------- окно ----------
thread_local! {
    static QUEUE: RefCell<VecDeque<(u32, usize, isize)>> = RefCell::default();
    /// Рядом с островом двигались окна: стекло пора обновить.
    static MOVED: Cell<bool> = const { Cell::new(false) };
    static AREA: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) };
    static PLACES: RefCell<std::collections::HashMap<isize, RECT>> = RefCell::default();
}
static HOT: AtomicBool = AtomicBool::new(false);
static ME: AtomicPtr<Isl> = AtomicPtr::new(std::ptr::null_mut());
static HWND_: AtomicIsize = AtomicIsize::new(0);
static KEY: AtomicBool = AtomicBool::new(false); // нажали снимок экрана
static TASKBAR: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
const HUNG: u32 = WM_APP + 9;

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_SETCURSOR => { SetCursor(LoadCursorW(None, if HOT.load(Relaxed) { IDC_HAND } else { IDC_ARROW }).unwrap_or_default()); LRESULT(1) }
        WM_ENTERMENULOOP => { SetTimer(h, 77, 10, None); LRESULT(0) }
        WM_EXITMENULOOP => { let _ = KillTimer(h, 77); LRESULT(0) }
        WM_TIMER if w.0 == 77 => { let p = ME.load(Relaxed); if !p.is_null() { (*p).turn(); } LRESULT(0) }
        WM_CLOSE => LRESULT(0),
        WM_QUERYENDSESSION => LRESULT(1),
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONUP | WM_MOUSEMOVE | WM_MOUSEWHEEL | WM_CAPTURECHANGED | WM_DISPLAYCHANGE | WM_DPICHANGED | WM_CLIPBOARDUPDATE | WM_HOTKEY | win::TRAY | bg::WAKE | HUNG => {
            QUEUE.with_borrow_mut(|q| {
                if m == WM_MOUSEMOVE && q.back().is_some_and(|e| e.0 == m) { q.pop_back(); }
                q.push_back((m, w.0, l.0));
            });
            if m == WM_DISPLAYCHANGE { DefWindowProcW(h, m, w, l) } else { LRESULT(0) }
        }
        _ if m != 0 && m == TASKBAR.load(Relaxed) => { QUEUE.with_borrow_mut(|q| q.push_back((WM_NULL, 0, 0))); LRESULT(0) }
        _ => DefWindowProcW(h, m, w, l),
    }
}
unsafe extern "system" fn moved(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
    if h.is_invalid() || obj != 0 || child != 0 || GetAncestor(h, GA_ROOT) != h { return; }
    let r = win::rect(h);
    let same = PLACES.with_borrow_mut(|m| { if m.len() > 500 { m.clear(); } m.insert(h.0 as isize, r) == Some(r) });
    if ev == EVENT_OBJECT_LOCATIONCHANGE && same { return; }
    let a = AREA.get();
    if ev == EVENT_SYSTEM_FOREGROUND || !(r.right <= a.left || r.left >= a.right || r.bottom <= a.top || r.top >= a.bottom) { MOVED.set(true); }
}
unsafe extern "system" fn keys(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == 0 && matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let vk = VIRTUAL_KEY((*(l.0 as *const KBDLLHOOKSTRUCT)).vkCode as u16);
        let down = |k: VIRTUAL_KEY| GetAsyncKeyState(k.0 as i32) < 0;
        if vk == VK_SNAPSHOT || (vk == VK_S && down(VK_SHIFT) && (down(VK_LWIN) || down(VK_RWIN))) {
            // показаться в снимке нужно до того, как его сделают
            let _ = SetWindowDisplayAffinity(HWND(HWND_.load(Relaxed) as *mut _), WDA_NONE);
            KEY.store(true, Relaxed);
            bg::wake();
        }
    }
    CallNextHookEx(None, code, w, l)
}
fn watch_keys() {
    std::thread::spawn(|| unsafe {
        if SetWindowsHookExW(WH_KEYBOARD_LL, Some(keys), None, 0).is_err() { return; }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {}
    });
}
fn hotkey(s: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let (mut m, mut vk) = (MOD_NOREPEAT, None);
    for p in s.to_lowercase().replace(' ', "").split('+') {
        match p {
            "alt" => m |= MOD_ALT, "ctrl" => m |= MOD_CONTROL, "shift" => m |= MOD_SHIFT, "win" => m |= MOD_WIN,
            _ if p.len() == 1 && p.as_bytes()[0].is_ascii_alphanumeric() => vk = Some(p.as_bytes()[0].to_ascii_uppercase() as u32),
            _ => vk = Some(0x6f + p.strip_prefix('f')?.parse::<u32>().ok().filter(|n| (1..=24).contains(n))?),
        }
    }
    Some((m, vk?))
}
/// «ctrl+alt+i» -> «Ctrl+Alt+I».
fn title(s: &str) -> String { s.split('+').map(|p| { let mut c = p.trim().chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect::<Vec<_>>().join("+") }
/// Главный экран занят целиком (игра, видео).
fn full_screen(mon: &Mon) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() { return false; }
        let mut c = [0u16; 64];
        let n = GetClassNameW(h, &mut c);
        if matches!(String::from_utf16_lossy(&c[..n as usize]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") { return false; }
        if IsZoomed(h).as_bool() && GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION.0 != 0 { return false; }
        win::rect(h) == mon.all
    }
}
fn icon() -> HICON {
    let n = 32i32;
    let mut px = vec![0u8; (n * n * 4) as usize];
    let mut put = |x: f32, y: f32, w: f32, h: f32, r: f32, c: [f32; 4]| for j in 0..n { for i in 0..n {
        let (fx, fy) = (i as f32 + 0.5, j as f32 + 0.5);
        let (dx, dy) = (((fx - x - w / 2.0).abs() - w / 2.0 + r).max(0.0), ((fy - y - h / 2.0).abs() - h / 2.0 + r).max(0.0));
        let a = (r - dx.hypot(dy) + 0.5).clamp(0.0, 1.0) * c[3];
        let o = ((j * n + i) * 4) as usize;
        for k in 0..3 { px[o + k] = (px[o + k] as f32 * (1.0 - a) + c[2 - k] * a * 255.0) as u8; }
        px[o + 3] = (px[o + 3] as f32 * (1.0 - a) + a * 255.0) as u8;
    } };
    put(1.5, 9.5, 29.0, 13.0, 6.5, [1.0, 1.0, 1.0, 0.6]);
    put(2.0, 10.0, 28.0, 12.0, 6.0, rgb(0x0b0b0f));
    put(6.0, 13.5, 5.0, 5.0, 2.5, ORANGE);
    put(13.5, 14.5, 12.0, 3.0, 1.5, rgb(0xf4f4f7));
    let and = vec![0u8; (n * n / 8) as usize];
    unsafe { CreateIcon(None, n, n, 1, 32, and.as_ptr(), px.as_ptr()).unwrap_or_default() }
}

/// Скопировали картинку или текст.
struct Clip { dib: Option<Arc<Vec<u8>>>, thumb: Option<Pic>, size: (u32, u32), text: String, secret: bool }

pub struct Isl {
    pub st: Store, set: Set, words: Arc<Words>, sense_words: Arc<Mutex<Arc<Words>>>, stamps: (Option<SystemTime>, Option<SystemTime>), checked: Option<Instant>,
    g: Gpu, s: Surface, hwnd: HWND, mon: Mon, shown: bool, look: Look, acrylic: bool, theme: String, shots: bool, look_key: String, dark: bool, auto_dark: bool, k: f64, blue: Col,
    w: Spring, h: Spring, bub: Spring, bub2: Spring, wbub: Spring, alpha: Spring, glow: Spring,
    want: [bool; 3], bub_w: f32, bub2_w: f32, swap: Option<(Instant, R, &'static str)>, ripples: Vec<(Option<(f32, f32)>, Instant, Col)>, waved: Option<Instant>,
    view: Option<View>, old: Option<View>, fade: f32, items: Vec<(&'static str, &'static str)>, third: Option<&'static str>, pinned: Option<&'static str>,
    peek: Option<(&'static str, Instant)>, mini: Option<Instant>, hover: bool, call_hidden: bool, enter: Option<Instant>, leave: Option<Instant>,
    music: Option<media::State>, music_no: u32, song: Option<(String, String)>, cover: Option<Rc<Img>>, color: Option<Col>, comet: comet::Morph,
    agents: agents::Agents, agent: agents::Now, agent_was: (&'static str, &'static str), done_seen: Option<f64>, paused_at: Option<f64>, focus_was: &'static str, focus_paused: Option<f64>, ready_until: f64,
    toast: Option<Toast>, audio: audio::Audio, vol: Option<(f32, bool)>, audio_at: Instant, caps: bool, started: Instant, layout_was: (isize, u32), alert_at: Option<Instant>, alert_key: String,
    wx: Option<Weather>, wx_data: Option<Weather>, wx_at: Option<Instant>, wx_stamp: Option<SystemTime>, sense: Arc<Mutex<sense::State>>, now: sense::State, levels: (f32, f32), last_call: Option<sense::Call>, call_was: bool, hanging: Option<Instant>,
    ny: (&'static str, f64), ny_was: &'static str, shot_key: Option<Instant>, snap: Option<Instant>, clip: bg::Slot<Option<Clip>>, clip_sig: Option<u64>,
    buttons: Vec<(&'static str, R)>, bars: Vec<(&'static str, R)>, small: [Option<R>; 3], drag: Option<(&'static str, f32)>, swipe: Option<(f32, f32)>, through: Option<bool>, shape_key: [i32; 8], shape: Shape,
    glass: bg::Slot<Option<(Pic, f32)>>, bg: Option<Rc<Img>>, bg_every: u64, bg_next: Option<Instant>, bg_more: Vec<Instant>, bg_kick: Option<Instant>, black: u32, glow_key: Option<([i32; 8], String)>, glow_img: Option<Rc<Img>>, base: Option<(Surface, ([i32; 8], String, usize, bool))>, base_ok: bool,
    hooks: Vec<HWINEVENTHOOK>, running: (bool, Option<Instant>), obs: (bool, Option<Instant>), poll_at: Instant, pass_at: Instant, frame_at: Instant, last: Instant, fast: bool, dirty: bool, hot: String, hot_ok: bool, menu: Option<Vec<Menu>>, quit: bool, test: bool,
}

impl Isl {
    fn new(test: bool) -> Result<Isl> {
        let st = Store::load();
        let dir = crate::island_link::folder(&st).unwrap_or_else(|| std::env::current_exe().unwrap_or_default().parent().unwrap().to_path_buf());
        let mut set = Set { path: dir.join("config.json"), m: Map::new(), at: None, ro: test };
        set.reload();
        let g = Gpu::new()?;
        let mon = win::monitors().into_iter().find(|m| m.all.left == 0 && m.all.top == 0).unwrap_or(win::monitor_at(&win::monitors(), 0, 0));
        let s = g.surface(None, WIN.0 as u32, WIN.1 as u32)?;
        let now = Instant::now();
        let look = Look::read(&st);
        let words = Arc::new(Words::default());
        let sp = |x: f32, k: f32, z: f32| Spring::new(x, k, z);
        let mut i = Isl {
            st, set, words: words.clone(), sense_words: Arc::new(Mutex::new(words)), stamps: (None, None), checked: None, g, s, hwnd: HWND::default(), mon, shown: false, look, acrylic: true, theme: "dark".into(), shots: false, look_key: String::new(),
            dark: true, auto_dark: true, k: 1.0, blue: rgb(0x4c8dff), w: sp(H, 300.0, 0.84), h: sp(H, 240.0, 0.86), bub: sp(0.0, 220.0, 0.72), bub2: sp(0.0, 220.0, 0.72), wbub: sp(0.0, 220.0, 0.72), alpha: sp(0.0, 200.0, 1.0), glow: sp(0.0, 120.0, 1.0),
            want: [false; 3], bub_w: H, bub2_w: H, swap: None, ripples: vec![], waved: None, view: None, old: None, fade: 1.0, items: vec![], third: None, pinned: None, peek: None, mini: None, hover: false, call_hidden: false, enter: None, leave: None,
            music: None, music_no: 0, song: None, cover: None, color: None, comet: Default::default(), agents: Default::default(), agent: Default::default(), agent_was: ("", ""), done_seen: None, paused_at: None, focus_was: "", focus_paused: None, ready_until: 0.0,
            toast: None, audio: Default::default(), vol: None, audio_at: now, caps: false, started: now, layout_was: (0, 0), alert_at: None, alert_key: String::new(), wx: None, wx_data: None, wx_at: None, wx_stamp: None, sense: Default::default(), now: Default::default(), levels: (0.0, 0.0), last_call: None, call_was: false, hanging: None,
            ny: ("", 0.0), ny_was: "", shot_key: None, snap: None, clip: Default::default(), clip_sig: None, buttons: vec![], bars: vec![], small: [None; 3], drag: None, swipe: None, through: None, shape_key: [-1; 8], shape: Shape::default(),
            glass: Default::default(), bg: None, bg_every: 700, bg_next: None, bg_more: vec![], bg_kick: None, black: 0, glow_key: None, glow_img: None, base: None, base_ok: false, hooks: vec![], running: (false, None), obs: (false, None), poll_at: now, pass_at: now, frame_at: now, last: now, fast: false, dirty: true, hot: String::new(), hot_ok: false, menu: None, quit: false, test,
        };
        i.language();
        i.restyle(true);
        Ok(i)
    }
    fn tr(&self, s: &str) -> String { self.words.tr(s) }
    fn trf(&self, s: &str, a: &[&str]) -> String { self.words.trf(s, a) }
    /// Слова: сначала свои (папка острова), потом общие с виджетами.
    fn language(&mut self) {
        let l = self.set.str("lang").or_else(|| Some(self.st.str("app", "lang", "")).filter(|s| !s.is_empty())).unwrap_or_else(|| system_lang().into());
        let mut map = std::collections::HashMap::new();
        if l != "ru" {
            for d in [self.st.root.clone(), self.set.path.parent().unwrap().to_path_buf()] {
                for (k, v) in load(&d.join(format!("lang_{l}.json"))).unwrap_or_default() { if let Some(v) = v.as_str() { map.insert(k, v.to_string()); } }
            }
        }
        self.words = Arc::new(Words { map, lang: l });
        *self.sense_words.lock().unwrap() = self.words.clone();
    }

    // ---------- общие настройки с виджетами ----------
    fn reload(&mut self) {
        if self.test || self.checked.is_some_and(|t| t.elapsed().as_millis() < 500) { return; }
        self.checked = Some(Instant::now());
        let n = (stamp(&self.st.root.join("config.json")), stamp(&Store::own_file()));
        if n == self.stamps { return; }
        self.stamps = n;
        self.st = Store::load();
    }
    fn alive(&mut self) -> bool {
        if self.running.1.is_none_or(|t| t.elapsed().as_secs() >= 3) { self.running = (ipc::alive(ipc::WIDGETS), Some(Instant::now())); }
        self.running.0
    }
    /// Виджет сам на столе — тогда он и ведёт счёт, остров только показывает.
    fn open(&mut self, key: &str) -> bool { self.alive() && self.st.flag(key, "visible", false) }
    /// Поменять настройки виджета; Null — убрать.
    fn patch(&mut self, sec: &str, ch: &[(&str, Value)]) {
        for (k, v) in ch { if v.is_null() { self.st.unset(sec, k); } else { self.st.set(sec, k, v.clone()); } }
        if self.set.ro { return; }
        let set: Map<String, Value> = ch.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
        if self.alive() { ipc::send(ipc::WIDGETS, &format!("cfg {}", serde_json::json!({ "section": sec, "set": set }))); return; }
        for (p, always) in [(self.st.root.join("config.json"), true), (Store::own_file(), false)] {
            let Some(mut m) = load(&p) else { continue };
            if !always && !m.contains_key(sec) { continue; }
            if let Some(o) = m.entry(sec).or_insert_with(|| Value::Object(Map::new())).as_object_mut() { for (k, v) in &set { if v.is_null() { o.shift_remove(k); } else { o.insert(k.clone(), v.clone()); } } }
            store(&p, &m);
        }
        self.stamps = (stamp(&self.st.root.join("config.json")), stamp(&Store::own_file()));
    }
    /// Идёт ли запись или стрим; список программ перебираем не чаще раза в 3 секунды.
    fn streaming(&mut self) -> bool {
        if self.obs.1.is_none_or(|t| t.elapsed().as_secs() >= 3) { self.obs = (!sense::pids(&["obs64", "obs32", "obs", "streamlabs obs", "streamlabs desktop", "xsplit.core", "twitchstudio", "vmix", "vmix64"]).is_empty(), Some(Instant::now())); }
        self.obs.0
    }
    fn restyle(&mut self, force: bool) {
        let k = self.set.m.get("font_scale").and_then(|v| v.as_f64()).unwrap_or(100.0).clamp(80.0, 140.0) / 100.0;
        let scaled = k != self.k;
        self.k = k;
        let mut v = Store::view(&self.st);
        if !self.set.flag("follow_widgets", true) {
            let own = self.set.m.get("look").cloned().unwrap_or(Value::Null);
            for (n, d) in [("acrylic", Value::Bool(true)), ("blur", 6.into()), ("haze", 50.into()), ("fill", 62.into()), ("theme", "dark".into())] { v.set("app", n, own.get(n).cloned().unwrap_or(d)); }
        }
        let theme = v.str("app", "theme", "dark");
        let shots = self.set.flag("on_streams", false) && (!self.st.flag("app", "streams_auto", false) || self.streaming());
        let shots = shots || std::env::var("ISLAND_SHOTS").is_ok();
        let a = v.section("app");
        let key = format!("{:?}{shots}", ["skin", "custom_skin", "glow_sizes", "blur", "haze", "fill", "acrylic", "theme"].map(|k| a.get(k).cloned()));
        if !force && !scaled && key == self.look_key { return; }
        self.look_key = key;
        self.look = Look::read(&v);
        self.acrylic = self.look.fill == 0.0;
        self.theme = if self.look.skin.dark && theme != "light" { "dark".into() } else { theme };
        self.dark = match self.theme.as_str() { "dark" => true, "light" => false, _ => self.auto_dark };
        self.blue = if self.look.skin.id == "liquid" { rgb(0x4c8dff) } else { let a = self.look.accent; [a[0], a[1], a[2], 1.0] };
        let was = std::mem::replace(&mut self.shots, shots);
        self.glow_key = None;
        self.dirty = true;
        if !self.acrylic { self.bg = None; self.bg_next = None; } else if self.shown { self.grab(); }
        if was != shots { self.hide_from_capture(); }
        self.hook();
        if scaled && self.view.is_some() { self.retarget(); }
    }
    fn hide_from_capture(&self) { if self.shown { unsafe { let _ = SetWindowDisplayAffinity(self.hwnd, if self.shots { WDA_NONE } else { WINDOW_DISPLAY_AFFINITY(0x11) }); } } }
    fn hook(&mut self) {
        let want = self.shown && self.acrylic;
        if want && self.hooks.is_empty() {
            let f = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
            self.hooks = [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND), (EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE),
                (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE), (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED)].map(|(a, b)| unsafe { SetWinEventHook(a, b, None, Some(moved), 0, 0, f) }).to_vec();
        } else if !want { for h in self.hooks.drain(..) { unsafe { let _ = UnhookWinEvent(h); } } }
    }
    fn place(&mut self) {
        let all = win::monitors();
        if all.is_empty() { return; }
        self.mon = all.iter().find(|m| m.all.left == 0 && m.all.top == 0).copied().unwrap_or(all[0]);
        let (k, a) = (self.mon.scale, self.mon.all);
        let (w, h) = ((WIN.0 * k).round() as i32, (WIN.1 * k).round() as i32);
        let x = a.left + (a.right - a.left - w) / 2;
        let y = a.top + std::env::var("ISLAND_Y").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        AREA.set(RECT { left: x, top: y, right: x + w, bottom: y + h });
        unsafe { let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE); }
        if (self.s.content.w, self.s.content.h) != (w as u32, h as u32) { let _ = self.g.resize(&mut self.s, w as u32, h as u32); }
        self.glow_key = None;
        self.dirty = true;
    }
    fn show(&mut self, on: bool) {
        if on == self.shown || self.test { return; }
        self.shown = on;
        unsafe { let _ = ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }); }
        if on { self.hide_from_capture(); unsafe { let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } self.grab(); } else { self.bg = None; self.bg_next = None; self.bg_more.clear(); }
        self.hook();
    }

    // ---------- стекло ----------
    fn grab(&mut self) {
        if !self.shown || !self.acrylic || self.snap.is_some() { return; }
        let now = Instant::now();
        self.bg_next = Some(now + Duration::from_millis(self.bg_every));
        let a = AREA.get();
        let (q, blur, haze, was, behind) = ([a.left, a.top, a.right - a.left, a.bottom - a.top], self.look.blur, self.look.haze, self.auto_dark, self.shots);
        let theme = match self.theme.as_str() { "dark" => Some(true), "light" => Some(false), _ => None };
        if !self.glass.run(move || Some(glass::frost(glass::take(q, behind)?, blur, haze, theme, was))) { self.bg_more.push(now + Duration::from_millis(20)); }
    }
    fn got_glass(&mut self, p: Pic, lum: f32) {
        if !self.shown { return; }
        if lum <= 0.0 && !self.shots {
            if full_screen(&self.mon) { self.black = 0; return; }
            self.black += 1;
            self.bg_every = 700;
            if self.black == 2 { crate::log::line("остров: снимок под островом чёрный — заново прячусь от снимков"); unsafe { let _ = SetWindowDisplayAffinity(self.hwnd, WDA_NONE); } self.hide_from_capture(); }
            return;
        }
        self.black = 0;
        let same = self.bg.as_ref().is_some_and(|b| b.px == p.px);
        self.bg_every = if same { (self.bg_every + 500).min(3000) } else { 700 };
        if same { return; }
        self.bg = Some(Rc::new(Img::new(p)));
        self.auto_dark = lum < if self.auto_dark { 0.40 } else { 0.34 };
        if !matches!(self.theme.as_str(), "dark" | "light") { self.dark = self.auto_dark; }
        self.dirty = true;
    }

    // ---------- что происходит ----------
    fn on_media(&mut self) {
        let (no, s) = media::get();
        if no == self.music_no { return; }
        self.music_no = no;
        let s = s.map(|s| (*s).clone());
        if let Some(n) = &s {
            let song = (n.title.clone(), n.artist.clone());
            let new = self.song.as_ref() != Some(&song);
            let had = self.song.is_some();
            let other = match (&n.cover, self.music.as_ref().and_then(|m| m.cover.as_ref())) { (Some(a), Some(b)) => !Arc::ptr_eq(a, b), (a, b) => a.is_some() != b.is_some() };
            if new || other || self.music.is_none() { self.cover = n.cover.as_ref().map(|p| Rc::new(Img::new((**p).clone()))); if new || n.cover.is_some() { self.color = n.cover.as_ref().map(|p| p.accent()); } }
            if new {
                self.song = Some(song);
                if had && n.playing { self.mini = Some(Instant::now() + Duration::from_millis(3500)); self.wave(); }
            }
            if self.music.as_ref().is_some_and(|m| m.playing != n.playing) && self.view.is_some_and(|v| v.kind == "music") { self.wave(); }
        }
        self.music = s;
        self.dirty = true;
    }
    fn timer_left(&self, now: f64) -> f64 {
        match self.st.num("timer", "end") { Some(e) if e > 0.0 => (e - now).max(0.0), _ => self.st.num("timer", "left").unwrap_or_else(|| self.duration()) }
    }
    fn duration(&self) -> f64 { self.st.num("timer", "duration").unwrap_or(300.0) }
    fn timer_state(&mut self, now: f64) -> &'static str {
        let end = self.st.num("timer", "end").filter(|e| *e > 0.0);
        let left = self.st.num("timer", "left");
        let own = !self.open("timer");
        if end.is_some_and(|e| now >= e) || (end.is_none() && left == Some(0.0)) {
            let seen = match self.done_seen { Some(t) => t, None => {
                self.done_seen = Some(now);
                self.peek("timer", 8.0);
                self.ripple(None, RED);
                if own { self.sound(w!("SystemExclamation")); }
                now
            } };
            if own && end.is_some() { self.patch("timer", &[("end", Value::Null), ("left", 0.into())]); }
            if now - seen < 12.0 { return "done"; }
            if own { self.patch("timer", &[("left", Value::Null)]); }
            return "";
        }
        self.done_seen = None;
        if end.is_some() { self.paused_at = None; return "run"; }
        if left.is_some_and(|l| l > 0.0) { let t = *self.paused_at.get_or_insert(now); return if now - t < 120.0 { "pause" } else { "" }; }
        self.paused_at = None;
        ""
    }
    fn focus_mode(&self) -> String { self.st.str("focus", "mode", "work") }
    fn focus_len(&self, mode: &str) -> f64 { let (w, r) = if self.st.str("focus", "preset", "25/5") == "50/10" { (50.0, 10.0) } else { (25.0, 5.0) }; if mode == "work" { w * 60.0 } else { r * 60.0 } }
    fn focus_left(&self, now: f64) -> f64 {
        match self.st.num("focus", "end") { Some(e) if e > 0.0 => (e - now).max(0.0), _ => self.st.num("focus", "left").unwrap_or_else(|| self.focus_len(&self.focus_mode())) }
    }
    fn focus_today(&self) -> i64 { self.st.get("focus", "done").filter(|d| d["day"] == time::iso(time::today())).and_then(|d| d["count"].as_i64()).unwrap_or(0) }
    fn focus_state(&mut self, now: f64) -> &'static str {
        let end = |s: &Isl| s.st.num("focus", "end").filter(|e| *e > 0.0);
        if end(self).is_some_and(|e| now >= e) && !self.open("focus") {
            if self.focus_mode() == "work" {
                let done = serde_json::json!({ "day": time::iso(time::today()), "count": self.focus_today() + 1 });
                let e = now + self.focus_len("break");
                self.patch("focus", &[("done", done), ("mode", "break".into()), ("end", e.into())]);
            } else { self.patch("focus", &[("mode", "work".into()), ("end", Value::Null), ("left", Value::Null)]); }
        }
        let st = if end(self).is_some() { if self.focus_mode() == "work" { "work" } else { "break" } } else if self.st.num("focus", "left").is_some_and(|l| l > 0.0) { "pause" } else { "" };
        let was = std::mem::replace(&mut self.focus_was, st);
        if was == "work" && st == "break" { self.peek("focus", 5.0); self.ripple(None, GREEN); self.sound(w!("SystemAsterisk")); }
        else if was == "break" && st.is_empty() { self.peek("focus", 5.0); self.ripple(None, TOMATO); self.sound(w!("SystemAsterisk")); self.ready_until = now + 60.0; }
        if st == "pause" { let t = *self.focus_paused.get_or_insert(now); return if now - t < 120.0 { st } else { "" }; }
        self.focus_paused = None;
        if st.is_empty() && now < self.ready_until { "ready" } else { st }
    }
    fn sound(&self, n: PCWSTR) { if !self.set.ro { unsafe { let _ = windows::Win32::Media::Audio::PlaySoundW(n, None, windows::Win32::Media::Audio::SND_ALIAS | windows::Win32::Media::Audio::SND_ASYNC); } } }
    fn toast(&mut self, kind: &'static str, sec: f32, t: Toast) {
        self.toast = Some(Toast { kind, until: Some(Instant::now() + Duration::from_secs_f32(sec)), ..t });
        self.poll();
    }
    fn volume(&mut self) { self.vol = self.audio.read(); }
    fn check_audio(&mut self) {
        let level = |v: Option<(f32, bool)>| v.map(|v| ((v.0 * 1000.0).round() as i32, v.1));
        let mut v = self.audio.read();
        if self.audio_at.elapsed().as_secs() >= 5 {
            self.audio_at = Instant::now();
            let n = self.audio.name.clone();
            self.audio.refresh();
            if !self.audio.name.is_empty() && !n.is_empty() && self.audio.name != n {
                self.volume();
                let name = self.audio.name.clone();
                return self.toast("device", 2.5, Toast { name, ..Default::default() });
            }
            v = self.audio.read();
        }
        let changed = v.is_some() && self.vol.is_some() && level(v) != level(self.vol);
        self.vol = v;
        if changed { self.toast("volume", 1.8, Toast::default()); }
    }
    fn check_weather(&mut self) {
        if self.alert_at.is_some_and(|t| t.elapsed().as_secs() < 30) { return; }
        self.alert_at = Some(Instant::now());
        let Some(a) = load(&self.st.root.join("weather_alert.json")).map(Value::Object) else { return };
        let key = a["key"].as_str().map(String::from).unwrap_or_else(|| if a["key"].is_null() { String::new() } else { a["key"].to_string() });
        if key.is_empty() || key == self.alert_key || time::unix() - a["updated"].as_f64().unwrap_or(0.0) > 1200.0 { return; }
        self.alert_key = key;
        if self.started.elapsed().as_secs() < 5 { return; }
        let s = |k: &str| a[k].as_str().unwrap_or("").to_string();
        self.toast("weather", 5.0, Toast { precip: s("kind"), event: s("event"), at: s("at"), minutes: a["minutes"].as_f64().unwrap_or(0.0), temp: a["temp"].as_f64().map(|t| t.round() as i64), ..Default::default() });
    }
    fn weather_now(&mut self) -> Option<Weather> {
        if self.wx_at.is_none_or(|t| t.elapsed().as_secs() > 20) {
            self.wx_at = Some(Instant::now());
            let p = self.st.root.join("weather_now.json");
            let m = stamp(&p);
            if m != self.wx_stamp { self.wx_stamp = m; self.wx_data = load(&p).map(|m| read_weather(&Value::Object(m))); }
        }
        self.wx_data.clone().filter(|w| time::unix() - w.updated < 7200.0)
    }
    fn check_notes(&mut self) {
        if self.now.notes.is_empty() { return; }
        if !self.set.flag("notifications", true) || full_screen(&self.mon) { self.sense.lock().unwrap().notes.clear(); return; }
        if self.toast.as_ref().is_some_and(|t| matches!(t.kind, "shot" | "notif") && t.until.is_some_and(|u| u > Instant::now() + Duration::from_millis(3500))) { return; }
        let n = self.sense.lock().unwrap().notes.remove(0);
        let img = n.image.and_then(|p| crate::pic::file(&p, 160)).map(|p| Rc::new(Img::new(p)));
        self.toast("notif", 5.0, Toast { app: n.app, color: n.color, link: n.open, title: n.title, text: n.text, img, ..Default::default() });
        self.ripple(None, rgb(n.color));
    }
    fn call(&self) -> Option<sense::Call> { self.now.call.clone().filter(|c| self.set.flag("calls", true) && time::unix() - c.since >= 1.5) }
    fn on_clip(&mut self) {
        if self.started.elapsed().as_secs() < 3 { return; }
        self.clip.run(read_clip);
    }
    fn got_clip(&mut self, c: Clip) {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        (c.size, &c.text, c.thumb.as_ref().map(|t| &t.px)).hash(&mut h);
        let sig = Some(h.finish());
        if sig == self.clip_sig { return; }
        self.clip_sig = sig;
        let img = c.thumb.map(|t| Rc::new(Img::new(t)));
        if img.is_none() { return self.toast("clip", 2.0, Toast { text: if c.secret { String::new() } else { c.text }, ..Default::default() }); }
        if self.shot_key.take_if(|t| t.elapsed().as_secs() < 90).is_some() { return self.toast("shot", 5.0, Toast { img, dib: c.dib, size: c.size, ..Default::default() }); }
        let text = self.tr("Картинка");
        self.toast("clip", 2.4, Toast { text, img, ..Default::default() });
    }
    fn newyear(&self) -> (&'static str, f64) {
        if !self.set.flag("newyear", true) { return ("", 0.0); }
        let n = time::now();
        let sec = (n.h * 3600 + n.m * 60 + n.s) as f64 + time::unix().fract();
        if (n.month, n.day) == (12, 31) && 86400.0 - sec <= 60.0 { return ("count", 86400.0 - sec); }
        if (n.month, n.day) == (1, 1) && sec < 25.0 { return ("party", sec); }
        ("", 0.0)
    }
    fn peek(&mut self, k: &'static str, sec: f64) { self.peek = Some((k, Instant::now() + Duration::from_secs_f64(sec))); }
    fn peeking(&self) -> bool { self.peek.is_some_and(|p| Instant::now() < p.1) }

    fn poll(&mut self) {
        let now = time::unix();
        self.set.reload();
        let keys = self.set.str("hotkey").unwrap_or("ctrl+alt+i".into());
        if keys != self.hot { self.hot = keys; self.register(); }
        self.reload();
        let want = self.set.str("lang").unwrap_or_else(|| self.st.str("app", "lang", system_lang()));
        if want != self.words.lang { self.language(); self.dirty = true; }
        self.restyle(false);
        self.now = self.sense.lock().unwrap().clone();
        self.check_audio();
        let caps = unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0;
        if caps != self.caps { self.caps = caps; self.toast("caps", 1.5, Toast::default()); }
        self.check_weather();
        let l = sense::layout();
        let was = std::mem::replace(&mut self.layout_was, l);
        if l.0 != 0 && l.0 == was.0 && l.1 != 0 && was.1 != 0 && l.1 != was.1 && self.set.flag("layout_toast", true) {
            let (code, name) = sense::layout_names(l.1);
            self.toast("layout", 1.4, Toast { code, name, ..Default::default() });
        }
        self.check_notes();
        self.arrange(now);
    }
    /// Решить, что сейчас важнее всего.
    fn arrange(&mut self, now: f64) {
        let t = Instant::now();
        let hover = self.hover;
        if let Some(x) = &mut self.toast { if matches!(x.kind, "shot" | "notif") && hover { x.until = x.until.max(Some(t + Duration::from_secs(1))); } }
        if self.toast.as_ref().is_some_and(|x| x.until.is_some_and(|u| t >= u)) { self.toast = None; }
        let call = self.call();
        if let (Some(c), false) = (&call, self.call_was) { self.peek("call", 4.0); self.ripple(None, rgb(c.color)); }
        self.call_was = call.is_some();
        self.agent = if self.set.flag("agents", true) { let d = self.st.root.clone(); self.agents.pick(&d, now).unwrap_or_default() } else { Default::default() };
        let a = (self.agent.who, self.agent.state);
        if a != self.agent_was && matches!(a.1, "ask" | "done") { let ask = a.1 == "ask"; self.peek("agent", if ask { 6.0 } else { 4.0 }); self.ripple(None, if ask { YELLOW } else { GREEN }); }
        self.agent_was = a;
        let (ts, fs) = (self.timer_state(now), self.focus_state(now));
        let mut v: Vec<(f32, &'static str, &'static str)> = vec![];
        self.ny = self.newyear();
        if !self.ny.0.is_empty() {
            v.push((-0.5, "newyear", self.ny.0));
            let stage = if self.ny.0 == "party" { "party" } else if self.ny.1 <= 10.5 { "ten" } else { "count" };
            if stage != self.ny_was { if stage == "ten" { self.peek("newyear", self.ny.1 + 0.6); } else if stage == "party" { self.peek("newyear", 15.0); self.ripple(None, GOLD); } }
            self.ny_was = stage;
        } else { self.ny_was = ""; }
        if let Some(x) = &self.toast { v.push((-1.0, "toast", x.kind)); }
        match ts { "done" => v.push((0.0, "timer", ts)), "run" => v.push((3.0, "timer", ts)), "pause" => v.push((6.0, "timer", ts)), _ => {} }
        match a.1 { "" => {} "ask" => v.push((1.0, "agent", a.1)), "done" => v.push((2.0, "agent", a.1)), _ => v.push((5.0, "agent", a.1)) }
        match fs { "ready" => v.push((2.5, "focus", fs)), "work" | "break" => v.push((3.5, "focus", fs)), "pause" => v.push((6.5, "focus", fs)), _ => {} }
        if call.is_some() { v.push((4.5, "call", "on")); }
        if let Some(m) = &self.music { v.push(if m.playing { (4.0, "music", "play") } else { (7.0, "music", "pause") }); }
        if call.is_none() && self.set.flag("privacy", true) && !(self.now.mic.is_empty() && self.now.cam.is_empty()) { v.push((8.0, "privacy", if self.now.cam.is_empty() { "mic" } else { "cam" })); }
        self.wx = if self.set.flag("weather_idle", true) { self.weather_now() } else { None };
        if self.wx.is_some() && self.peeking() && self.peek.is_some_and(|p| p.0 == "weather") { v.push((9.5, "weather", "on")); }
        if self.set.flag("always", true) { v.push((2.9, "clock", "on")); }
        let full = full_screen(&self.mon) && !self.test;
        win::FULL.store(full, Relaxed);
        if !self.set.flag("enabled", true) || full { v.clear(); }
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.items = v.into_iter().map(|(_, k, s)| (k, s)).collect();
        self.retarget();
    }
    fn state_of(&self, k: &str) -> &'static str { self.items.iter().find(|i| i.0 == k).map(|i| i.1).unwrap_or("") }
    /// Главное, второе (в капле) и третье.
    fn primary(&self) -> (Option<&'static str>, Option<&'static str>, Option<&'static str>) {
        let kinds: Vec<&'static str> = self.items.iter().map(|i| i.0).filter(|k| *k != "toast" || self.toast.is_some()).collect();
        let Some(&k0) = kinds.first() else { return (None, None, None) };
        let first = if k0 == "toast" { k0 } else if let Some(p) = self.peek.filter(|p| self.peeking() && kinds.contains(&p.0)) { p.0 } else if let Some(p) = self.pinned.filter(|p| kinds.contains(p)) { p } else { k0 };
        let mut rest = kinds.into_iter().filter(|k| *k != first && *k != "toast");
        (Some(first), rest.next(), rest.next())
    }
    fn expanded(&self) -> bool { self.hover || self.peeking() }
    fn calling(&self) -> bool { self.state_of("agent") == "ask" || self.state_of("timer") == "done" || self.state_of("focus") == "ready" }
    fn view_size(&self, v: View) -> (f32, f32) {
        if v.kind == "line" || v == view("music", 0) { return size_of(v); }
        let (w, h) = if v.kind == "toast" { toast_size(self.toast.as_ref().map(|t| t.kind).unwrap_or(v.toast)) } else { size_of(v) };
        let grow = (self.k - 1.0) * if h > H { 0.5 } else { 0.9 };
        ((w as f64 * (1.0 + grow)).round_ties_even() as f32, h)
    }
    fn retarget(&mut self) {
        let (first, second, third) = self.primary();
        self.third = third;
        if self.state_of("call").is_empty() { self.call_hidden = false; }
        let mut v = None;
        if let Some(f) = first {
            if !self.shown { self.w.jump(H * 0.6); self.h.jump(H * 0.6); self.alpha.jump(0.0); self.show(true); }
            let line = self.set.flag("line", false) && !self.expanded() && !matches!(f, "toast" | "newyear") && (f != "call" || self.call_hidden) && !self.calling();
            let n = if line { view("line", 0) } else if f == "toast" { View { kind: f, big: 0, toast: self.toast.as_ref().map(|t| t.kind).unwrap_or("") } }
                else if f == "music" && !self.expanded() && self.mini.is_some_and(|t| Instant::now() < t) { view(f, 2) } else { view(f, self.expanded() as u8) };
            v = Some(n);
            let (tw, th) = self.view_size(n);
            if n.kind == "line" || self.view.is_some_and(|v| v.kind == "line") { (self.w.k, self.h.k) = (300.0, 300.0); }
            else if th > self.h.to { (self.w.k, self.h.k) = (340.0, 220.0); } else if th < self.h.to { (self.w.k, self.h.k) = (230.0, 320.0); }
            (self.w.to, self.h.to, self.alpha.to) = (tw, th, 1.0);
            let small = th <= H && n.kind != "line";
            (self.bub_w, self.bub2_w) = (pill_w(second), pill_w(third));
            let b = second.is_some() && small;
            let dot = self.set.flag("privacy", true) && !(self.now.mic.is_empty() && self.now.cam.is_empty()) && f != "call" && !matches!(second, Some("call" | "privacy"));
            self.want = [b, third.is_some() && b, self.wx.is_some() && f != "weather" && small && !dot];
            let right = if b { self.bub_w + GAP } else { 0.0 } + if self.want[1] { self.bub2_w + GAP } else { 0.0 };
            let fits = if self.set.flag("always", true) { tw / 2.0 + right.max(WPILL + GAP) <= WIN.0 / 2.0 - 12.0 } else { tw + WPILL + GAP + right <= WIN.0 - 24.0 };
            self.want[2] &= fits;
            self.place_bubble();
            self.glow.to = (n.big == 1 || self.calling()) as u8 as f32;
        } else {
            (self.alpha.to, self.w.to, self.h.to, self.want, self.glow.to) = (0.0, H, H, [false; 3], 0.0);
            self.place_bubble();
        }
        if v != self.view {
            if v.is_some() { if self.view.is_some() { if self.fade > 0.5 { self.old = self.view; } } else { self.old = None; } self.fade = 0.0; }
            self.view = v;
        }
        if [self.w, self.h, self.bub, self.bub2, self.wbub, self.alpha, self.glow].iter().any(|s| !s.still()) || self.fade < 1.0 { self.go(); }
        self.dirty = true;
    }
    /// Дальше — кадр в кадр с экраном.
    fn go(&mut self) { if !self.fast { self.fast = true; self.last = Instant::now(); } }
    fn swapped(&mut self) -> f32 {
        let Some(s) = &self.swap else { return 1.0 };
        let u = s.0.elapsed().as_secs_f32() / SWAP_T;
        if u >= 1.0 { self.swap = None; return 1.0; }
        u
    }
    fn start_swap(&mut self, q: R, k: &'static str) {
        self.swap = Some((Instant::now(), q, k));
        self.bub.jump(0.0);
        self.bub2.jump(0.0);
        if k == "weather" { self.wbub.jump(0.0); }
        self.go();
    }
    fn place_bubble(&mut self) {
        let fly = self.swapped() < 0.6;
        let wfly = fly && self.swap.is_some_and(|s| s.2 == "weather");
        let (low, b1) = (self.h.x <= H + 3.0, self.bub.x);
        for (s, want, ok) in [(&mut self.bub, self.want[0], !fly && low), (&mut self.bub2, self.want[1], !fly && low && b1 > 0.5), (&mut self.wbub, self.want[2], !wfly && low)] {
            if want { if ok && s.to != 1.0 { (s.k, s.z, s.to) = (220.0, 0.72, 1.0); } } else if s.to != 0.0 { (s.k, s.z, s.to) = (900.0, 1.0, 0.0); }
        }
    }
    /// Волна от плеера: одна на событие. Нажали кнопку на острове — волна уже была, вторая ни к чему.
    fn wave(&mut self) {
        if self.waved.is_some_and(|t| t.elapsed() < Duration::from_millis(2500)) { return; }
        self.waved = Some(Instant::now());
        let c = self.color.unwrap_or(self.fg());
        self.ripple(None, c);
    }
    fn ripple(&mut self, at: Option<(f32, f32)>, c: Col) {
        self.ripples.push((at, Instant::now(), c));
        self.go();
        if self.shown { self.retarget(); }
    }
    fn open_weather(&mut self, at: Option<(f32, f32)>) {
        let (Some(q), true) = (self.small[2], self.wx.is_some()) else { return };
        self.start_swap(q, "weather");
        self.peek("weather", 8.0);
        self.arrange(time::unix());
        self.ripple(at.or(Some((q.cx(), q.cy()))), rgb(0x5ab8ff));
    }
    /// Один шаг движения; возвращает, через сколько следующий (мс).
    fn step(&mut self) -> u64 {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(1.0 / 30.0);
        self.last = now;
        let mut go = false;
        for s in [&mut self.w, &mut self.h, &mut self.bub, &mut self.bub2, &mut self.wbub, &mut self.alpha, &mut self.glow] { go |= s.step(dt); }
        if self.fade < 1.0 { self.fade = (self.fade + dt / 0.32).min(1.0); go = true; }
        self.ripples.retain(|r| r.1.elapsed().as_secs_f32() < 0.8);
        go |= !self.ripples.is_empty();
        if self.swap.is_some() { go = true; if self.swapped() >= 0.6 { self.place_bubble(); } }
        if self.peek.is_some_and(|p| now >= p.1) { self.peek = None; self.retarget(); }
        if (self.want[0] && self.bub.to == 0.0) || (self.want[2] && self.wbub.to == 0.0) || (self.want[1] && self.bub2.to == 0.0) { self.place_bubble(); go |= !self.bub.still() || !self.wbub.still() || !self.bub2.still(); }
        if self.mini.is_some_and(|t| now >= t) { self.mini = None; self.retarget(); }
        if self.view.is_none() && self.alpha.x <= 0.01 && !go { self.fast = false; self.show(false); return 250; }
        self.dirty = true;
        self.fast = go;
        if go { return 0; }
        let k = self.view.map(|v| (v.kind, v.big)).unwrap_or(("", 0));
        let playing = k.0 == "music" && self.music.as_ref().is_some_and(|m| m.playing);
        let (_, second, third) = self.primary();
        if self.calling() || (playing && k.1 == 1) || (k.0 == "newyear" && k.1 == 1) || self.comet.moving() || self.drag.is_some() { 33 }
        else if playing { 66 }
        else if k.0 == "agent" || second == Some("agent") || third == Some("agent") { agents::speed(self.agent.state).min(250) }
        else if k.0 == "call" || second == Some("call") { 50 }
        else { 250 }
    }

    // ---------- мышь ----------
    fn mouse(&self) -> (f32, f32) {
        let mut p = POINT::default();
        unsafe { let _ = GetCursorPos(&mut p); }
        let a = AREA.get();
        ((p.x - a.left) as f32 / self.mon.scale, (p.y - a.top) as f32 / self.mon.scale)
    }
    fn over(&mut self, m: (f32, f32)) -> bool {
        let s = self.shapes();
        if self.view.is_some_and(|v| v.kind == "line") { return r(s.pill.x, 0.0, s.pill.w, s.pill.bottom() + 1.0).has(m); }
        let inside = s.geo.as_ref().is_some_and(|g| unsafe { g.FillContainsPoint(windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F { x: m.0, y: m.1 }, None, 0.25).is_ok_and(|b| b.as_bool()) });
        inside || self.buttons.iter().any(|b| b.1.has(m)) || self.small.iter().flatten().any(|q| q.has(m))
    }
    /// Мимо острова клики должны проходить в окна под ним; заодно — наведение.
    fn pass(&mut self) {
        if !self.shown { return; }
        let m = self.mouse();
        let near = m.0 > -40.0 && m.1 > -40.0 && m.0 < WIN.0 + 40.0 && m.1 < WIN.1 + 40.0;
        self.pass_at = Instant::now() + Duration::from_millis(if near { 15 } else { 60 });
        if self.drag.is_some() || self.menu.is_some() { return; }
        let over = near && self.over(m);
        let held = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0 };
        if self.through != Some(!over) && (!held || self.through.is_none()) {
            self.through = Some(!over);
            unsafe {
                let ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE);
                SetWindowLongW(self.hwnd, GWL_EXSTYLE, if over { ex & !(WS_EX_TRANSPARENT.0 as i32) } else { ex | WS_EX_TRANSPARENT.0 as i32 });
            }
        }
        if !over { self.enter = None; if self.hover && self.leave.is_none() { self.leave = Some(Instant::now() + Duration::from_millis(450)); } return; }
        self.leave = None;
        let arrows = !self.hover && self.view.is_some_and(|v| v.kind == "music" && v.big != 1) && self.buttons.iter().any(|b| b.1.has(m));
        let pill = self.shape.pill.has(m) && !arrows && self.view.is_some_and(|v| v.kind != "line");
        if !pill { self.enter = None; } else if !self.hover && self.enter.is_none() { self.enter = Some(Instant::now() + Duration::from_millis(120)); }
        HOT.store(self.buttons.iter().any(|b| b.1.has(m)) || self.small.iter().flatten().any(|q| q.has(m)), Relaxed);
    }
    fn set_hover(&mut self, on: bool) { if on != self.hover { self.hover = on; if !on { self.peek = None; } self.retarget(); } }
    fn drag_to(&mut self, m: (f32, f32)) {
        let Some((k, _)) = self.drag else { return };
        let Some(b) = self.bars.iter().find(|b| b.0 == k).map(|b| b.1) else { return };
        let f = ((m.0 - b.x) / b.w).clamp(0.0, 1.0);
        self.drag = Some((k, f));
        if k == "vol" { self.audio.set(f); self.volume(); if let Some(t) = &mut self.toast { t.until = Some(Instant::now() + Duration::from_millis(1800)); } }
        self.dirty = true;
    }
    fn down(&mut self, m: (f32, f32)) {
        self.swipe = None;
        let v = self.view.unwrap_or(view("", 0));
        if v.kind == "line" { return self.set_line(false); }
        self.swipe = Some(m);
        if !self.over(m) { return; }
        if self.small[2].is_some_and(|q| q.has(m) && self.wbub.x > 0.5) { return self.open_weather(Some(m)); }
        let (_, second, third) = self.primary();
        for (i, s, k) in [(1, self.bub2.x, third), (0, self.bub.x, second)] {
            if let (Some(q), Some(k), true) = (self.small[i].filter(|q| q.has(m)), k, s > 0.5) {
                self.start_swap(q, k);
                self.pinned = Some(k);
                self.toast = None;
                self.poll();
                let c = self.kind_color(k);
                return self.ripple(Some(m), c);
            }
        }
        let c = self.kind_color(v.kind);
        if let Some(&(n, q)) = self.buttons.iter().find(|b| b.1.has(m)) {
            if self.bars.iter().any(|b| b.0 == n) { self.drag = Some((n, 0.0)); unsafe { SetCapture(self.hwnd); } return self.drag_to(m); }
            if matches!(n, "play" | "prev" | "next") { self.waved = Some(Instant::now()); }
            self.ripple(Some((q.cx(), q.cy())), c);
            return self.press(n);
        }
        self.ripple(Some(m), c);
        if v.kind == "toast" {
            if let Some(t) = self.toast.take() {
                if t.kind == "shot" { if let Some(d) = t.dib { std::thread::spawn(move || { let p = std::env::temp_dir().join("island_screenshot.png"); if crate::pic::save_png(&d, &p).is_ok() { win::open(&p.to_string_lossy()); } }); } }
                else if let (Some(l), "notif") = (t.link, t.kind) { win::open(l); }
            }
            self.poll();
        } else if !self.expanded() { self.hover = true; self.retarget(); }
    }
    fn up(&mut self, m: (f32, f32)) {
        self.swipe = None;
        if self.drag.is_none() { return; }
        self.drag_to(m);
        if let (Some(("seek", f)), Some(s)) = (self.drag, &mut self.music) {
            let t = f as f64 * s.duration;
            (s.position, s.read) = (t, Instant::now());
            media::command(media::Cmd::Seek(t));
        }
        self.drag = None;
        unsafe { let _ = ReleaseCapture(); }
        self.dirty = true;
    }
    fn double(&mut self, m: (f32, f32)) {
        let Some(v) = self.view else { return };
        if matches!(v.kind, "toast" | "line") || self.buttons.iter().any(|b| b.1.has(m)) { return self.down(m); }
        match v.kind {
            "music" => if let Some(s) = &self.music { media::open(s.source, &s.app); },
            "agent" if !self.agent.who.is_empty() => agents::open_app(self.agent.who),
            "weather" => if let Some(w) = &self.wx { win::open(&format!("https://www.google.com/search?q={}", crate::net::enc(&format!("{} {}", self.tr("погода"), w.city)))); },
            _ => {}
        }
    }
    fn press(&mut self, n: &'static str) {
        let now = time::unix();
        match n {
            "shuffle" => if let Some(m) = &self.music { media::command(media::Cmd::Shuffle(!m.shuffle)); },
            "repeat" => if let Some(m) = &self.music { media::command(media::Cmd::Repeat(match m.repeat { 0 => 2, 2 => 1, _ => 0 })); },
            "prev" => media::command(media::Cmd::Prev), "next" => media::command(media::Cmd::Next), "play" => media::command(media::Cmd::Play),
            "c_open" => if let Some(l) = self.call().and_then(|c| c.open) { win::open(l); },
            "c_end" => if let Some(c) = self.call().filter(|_| self.hanging.is_none_or(|t| t.elapsed().as_secs() >= 4)) {
                self.hanging = Some(Instant::now());
                let h = self.hwnd.0 as isize;
                hangup::hang_up(c.exe, move |r| unsafe { let _ = PostMessageW(HWND(h as *mut _), HUNG, WPARAM(r.is_some() as usize), LPARAM(0)); });
            },
            "t_play" | "t_add" | "t_reset" => {
                let (end, left) = (self.st.num("timer", "end").filter(|e| *e > 0.0), self.timer_left(now));
                let ch: [(&str, Value); 2] = match n {
                    "t_play" if end.is_some() => [("left", left.into()), ("end", Value::Null)],
                    "t_play" => [("end", (now + if left > 0.0 { left } else { self.duration() }).into()), ("left", Value::Null)],
                    "t_add" => if let Some(e) = end { [("end", (e + 60.0).into()), ("left", Value::Null)] } else if self.st.num("timer", "left") == Some(0.0) { [("end", (now + 60.0).into()), ("left", Value::Null)] } else { [("left", (left + 60.0).into()), ("end", Value::Null)] },
                    _ => [("end", Value::Null), ("left", Value::Null)],
                };
                self.done_seen = None;
                self.patch("timer", &ch);
                self.poll();
            }
            _ => {
                let end = self.st.num("focus", "end").is_some_and(|e| e > 0.0);
                let left = self.focus_left(now);
                self.ready_until = 0.0;
                if n == "f_play" { self.patch("focus", &if end { [("left", left.into()), ("end", Value::Null)] } else { [("end", (now + left).into()), ("left", Value::Null)] }); }
                else { self.patch("focus", &[("end", Value::Null), ("left", Value::Null), ("mode", "work".into())]); }
                self.focus_was = "";
                self.poll();
            }
        }
        self.dirty = true;
    }
    fn set_line(&mut self, on: bool) {
        self.set.set("line", on.into());
        if !on { self.call_hidden = false; } else if self.view.is_some_and(|v| v.kind == "call") { self.call_hidden = true; }
        self.hover = false;
        self.peek = None;
        self.retarget();
    }
    fn enable(&mut self, on: bool) { self.set.set("enabled", on.into()); self.poll(); }
    fn register(&mut self) {
        if self.set.ro { return; }
        unsafe { let _ = UnregisterHotKey(self.hwnd, 1); }
        self.hot_ok = hotkey(&self.hot).is_some_and(|(m, k)| unsafe { RegisterHotKey(self.hwnd, 1, m, k) }.is_ok());
        if !self.hot_ok { crate::log::line(&format!("остров: горячая клавиша {} не назначена", self.hot)); }
    }
    fn settings(&self) {
        if ipc::alive(ipc::WIDGETS) { std::thread::spawn(|| ipc::send(ipc::WIDGETS, "section island")); return; }
        if let Ok(e) = std::env::current_exe() { win::launch(&e.to_string_lossy(), "--section island"); }
    }
    fn quit_by_user(&mut self) { if !self.set.ro { let _ = std::fs::write(self.set.path.with_file_name("stopped"), ""); } self.quit = true; }
    /// Снимок экрана: остров должен быть на нём виден.
    fn snapped(&mut self) {
        self.shot_key = Some(Instant::now());
        self.snap = Some(Instant::now() + Duration::from_secs_f32(SNAP));
        if self.shown { unsafe { let _ = SetWindowDisplayAffinity(self.hwnd, WDA_NONE); } }
    }

    // ---------- главный цикл ----------
    fn event(&mut self, m: u32, w: usize, l: isize) {
        let at = ((l & 0xffff) as i16 as f32 / self.mon.scale, (l >> 16 & 0xffff) as i16 as f32 / self.mon.scale);
        match m {
            WM_LBUTTONDOWN => self.down(at),
            WM_LBUTTONDBLCLK => self.double(at),
            WM_LBUTTONUP => self.up(at),
            WM_CAPTURECHANGED => { self.drag = None; }
            WM_MOUSEMOVE => {
                if self.drag.is_some() { return self.drag_to(at); }
                if let Some(s) = self.swipe.filter(|_| w & 1 != 0) { let (dx, dy) = (at.0 - s.0, at.1 - s.1); if dy < -18.0 && dy.abs() > dx.abs() { self.swipe = None; self.set_line(true); } }
            }
            WM_MOUSEWHEEL => {
                let n = (w >> 16) as i16 as f32 / 120.0;
                if let Some((v, _)) = self.audio.read() { self.audio.set(v + 0.02 * n); if v + 0.02 * n <= 0.0 { self.audio.set(0.0); } }
                self.volume();
                self.toast("volume", 1.8, Toast::default());
            }
            WM_RBUTTONUP => {
                let line = self.set.flag("line", false);
                self.menu = Some(vec![Menu::Item(self.tr("Настройки…"), false, 1), Menu::Item(self.tr(if line { "Развернуть из линии" } else { "Свернуть в линию" }), false, 2), Menu::Item(self.tr("Выключить остров (включить — в трее)"), false, 3)]);
            }
            win::TRAY => match l as u32 & 0xffff {
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    let keys = if self.hot_ok { title(&self.hot) } else { self.trf("{} — занята, смени в config.json", &[&title(&self.hot)]) };
                    self.menu = Some(vec![Menu::Item(self.tr("Настройки…"), false, 1), Menu::Item(self.tr("Остров включён"), self.set.flag("enabled", true), 4), Menu::Off(self.trf("Спрятать / вернуть: {}", &[&keys])),
                        Menu::Item(self.tr("Запускать с Windows"), crate::autostart::command("DynamicIsland").is_some(), 5), Menu::Line, Menu::Item(self.tr("Выход"), false, 6)]);
                }
                _ => {}
            },
            WM_HOTKEY => { let on = !self.set.flag("enabled", true); self.enable(on); if on { self.toast("island", 1.4, Toast::default()); } }
            WM_DISPLAYCHANGE | WM_DPICHANGED => self.place(),
            WM_CLIPBOARDUPDATE => self.on_clip(),
            HUNG => { self.hanging = None; if w == 0 { crate::log::line("остров: кнопка сброса не найдена — открываю программу"); if let Some(l) = self.call().and_then(|c| c.open) { win::open(l); } } self.dirty = true; }
            WM_NULL => win::tray_icon(self.hwnd, true, icon(), &self.tr("Динамический остров")),
            _ => {}
        }
    }
    fn chosen(&mut self, id: u32) {
        match id {
            1 => self.settings(),
            2 => { let on = !self.set.flag("line", false); self.set_line(on); }
            3 => self.enable(false),
            4 => { let on = !self.set.flag("enabled", true); self.enable(on); }
            5 => {
                let on = crate::autostart::command("DynamicIsland").is_none();
                let e = std::env::current_exe().unwrap_or_default();
                crate::autostart::write("DynamicIsland", on.then(|| format!("\"{}\" --island", e.display())).as_deref());
                std::thread::spawn(move || crate::autostart::quiet("schtasks", &["/Change", "/TN", "DynamicIsland", if on { "/ENABLE" } else { "/DISABLE" }]));
            }
            6 => self.quit_by_user(),
            _ => {}
        }
    }
    fn wait(&self) -> u32 {
        if self.fast && self.shown { return 0; }
        let mut t = self.poll_at.min(self.pass_at.max(if self.shown { self.pass_at } else { self.poll_at }));
        if self.shown { t = t.min(self.frame_at); }
        for x in [self.enter, self.leave, self.snap, self.bg_next].into_iter().flatten().chain(self.bg_more.iter().copied()) { t = t.min(x); }
        t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1
    }
    fn turn(&mut self) {
        while let Some((m, w, l)) = QUEUE.with_borrow_mut(|q| q.pop_front()) { self.event(m, w, l); }
        if KEY.swap(false, Relaxed) { self.snapped(); }
        for c in ipc::take() {
            match c.as_str() { "snap" => self.snapped(), "quit" => self.quit_by_user(), "peek weather" => self.open_weather(None), _ if c.starts_with("style") => { self.checked = None; self.poll(); } _ => {} }
        }
        if let Some(Some((p, l))) = self.glass.take() { self.got_glass(p, l); }
        if let Some(Some(c)) = self.clip.take() { self.got_clip(c); }
        self.on_media();
        let now = Instant::now();
        if self.snap.is_some_and(|t| now >= t) { self.snap = None; self.hide_from_capture(); self.grab(); }
        if MOVED.take() && self.shown && self.acrylic {
            self.bg_every = 700;
            if self.bg_kick.is_none_or(|t| t.elapsed().as_millis() > if self.shots { 200 } else { 40 }) { self.bg_kick = Some(now); self.grab(); }
            self.bg_more = [50, 150, 420].map(|m| now + Duration::from_millis(m)).to_vec();
        }
        if self.bg_next.is_some_and(|t| now >= t) || self.bg_more.iter().any(|t| now >= *t) { self.bg_more.retain(|t| now < *t); self.grab(); }
        if self.enter.is_some_and(|t| now >= t) { self.enter = None; self.set_hover(true); }
        if self.leave.is_some_and(|t| now >= t) { self.leave = None; self.set_hover(false); }
        if now >= self.poll_at { self.poll_at = now + Duration::from_millis(250); self.poll(); }
        if now >= self.pass_at { self.pass(); }
        if !self.shown { return; }
        if self.fast || now >= self.frame_at { let n = self.step(); self.frame_at = Instant::now() + Duration::from_millis(n); }
        if self.dirty { self.dirty = false; if let Err(e) = self.render() { crate::log::line(&format!("остров: кадр: {e}")); } }
    }
}
fn read_weather(v: &Value) -> Weather {
    let n = |k: &str| v[k].as_f64().map(|t| t.round() as i64);
    let on = |v: &Value| v.as_bool().unwrap_or_else(|| v.as_f64().unwrap_or(1.0) != 0.0);
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    Weather { temp: n("temp").unwrap_or(0), feels: n("feels"), hi: n("hi"), lo: n("lo"), code: n("code").unwrap_or(3), day: on(&v["is_day"]), text: s("text"), city: s("city"), updated: v["updated"].as_f64().unwrap_or(0.0),
        hours: v["hours"].as_array().map(|a| a.iter().map(|h| Hour { t: h["t"].as_str().unwrap_or("").into(), temp: h["temp"].as_f64().unwrap_or(0.0).round() as i64, code: h["code"].as_i64().unwrap_or(3), day: on(&h["day"]), pop: h["pop"].as_f64().unwrap_or(0.0) }).collect()).unwrap_or_default() }
}
fn read_clip() -> Option<Clip> {
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    unsafe {
        let has = |f: u32| IsClipboardFormatAvailable(f).is_ok();
        let secret = has(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"))) || has(RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")));
        let kind = if has(8) { 8 } else if has(13) { 13 } else { return None };
        if !(0..8).any(|i| { if i > 0 { std::thread::sleep(Duration::from_millis(15)); } OpenClipboard(None).is_ok() }) { return None; }
        let data = GetClipboardData(kind).ok().and_then(|h| {
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u8;
            if p.is_null() { return None; }
            let v = std::slice::from_raw_parts(p, GlobalSize(g)).to_vec();
            let _ = GlobalUnlock(g);
            Some(v)
        });
        let _ = CloseClipboard();
        let data = data?;
        if kind == 13 {
            let u: Vec<u16> = data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
            let text = String::from_utf16_lossy(&u).split_whitespace().collect::<Vec<_>>().join(" ");
            return (!text.is_empty()).then_some(Clip { dib: None, thumb: None, size: (0, 0), text: text.chars().take(400).collect(), secret });
        }
        if data.len() < 40 { return None; }
        let n = |i: usize| u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
        let (bits, comp, used) = (n(12) >> 16 & 0xffff, n(16), n(32));
        let extra = if n(0) == 40 && comp == 3 { 12 } else { 0 } + 4 * if used > 0 { used } else if bits <= 8 { 1 << bits } else { 0 };
        let mut f = b"BM".to_vec(); // файл BMP = заголовок + то, что лежит в буфере
        for v in [14 + data.len() as u32, 0, 14 + n(0) + extra] { f.extend(v.to_le_bytes()); }
        let size = (n(4), (n(8) as i32).unsigned_abs());
        f.extend(&data);
        let thumb = crate::pic::decode(&f, 240).ok()?;
        Some(Clip { dib: Some(Arc::new(f)), thumb: Some(thumb), size, text: String::new(), secret })
    }
}

pub fn main() -> Result<()> {
    if std::env::args().any(|a| a == "--island-shot") { return test::shots(); }
    unsafe {
        let test = std::env::var("ISLAND_Y").is_ok(); // пробный запуск ниже настоящего острова: ничего не пишет и не мешает
        let _one = CreateMutexW(None, false, if test { w!("LiquidIslandTest") } else { w!("Local\\LiquidDesktop.Island") })?;
        if GetLastError() == ERROR_ALREADY_EXISTS { return Ok(()); }
        if !test { crate::log::start(&crate::report::system(&crate::config::Store::load())); }
        win::dark_menus();
        let mut i = Box::new(Isl::new(test)?);
        i.test = false;
        i.set.ro = test;
        let cls = w!("LiquidDesktopIsland");
        let inst = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: cls, ..Default::default() });
        let (x, w, h) = (0, (WIN.0 * i.mon.scale).round() as i32, (WIN.1 * i.mon.scale).round() as i32);
        i.hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT, cls, &HSTRING::from(i.tr("Динамический остров")), WS_POPUP, x, 0, w, h, None, None, inst, None)?;
        let _ = SetLayeredWindowAttributes(i.hwnd, COLORREF(0), 255, LWA_ALPHA);
        i.s = i.g.surface(Some(i.hwnd), w as u32, h as u32)?;
        HWND_.store(i.hwnd.0 as isize, Relaxed);
        bg::HUB.store(i.hwnd.0 as isize, Relaxed);
        TASKBAR.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
        i.place();
        i.audio.refresh();
        i.volume();
        i.caps = GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0;
        i.layout_was = sense::layout();
        i.sense = sense::start(i.sense_words.clone());
        media::start();
        let _ = windows::Win32::System::DataExchange::AddClipboardFormatListener(i.hwnd);
        if !test {
            watch_keys();
            ipc::listen(crate::island_link::PIPE);
            let _ = std::fs::remove_file(i.set.path.with_file_name("stopped"));
        }
        win::tray_icon(i.hwnd, true, icon(), &i.tr("Динамический остров"));
        let end = std::env::var("ISLAND_SECONDS").ok().and_then(|s| s.parse().ok()).map(|s| Instant::now() + Duration::from_secs(s));
        let p: *mut Isl = &mut *i;
        ME.store(p, Relaxed);
        while !(*p).quit && end.is_none_or(|e| Instant::now() < e) {
            let w = (*p).wait();
            if w == 0 { let t = Instant::now(); if DwmFlush().is_err() || t.elapsed().as_micros() < 1000 { std::thread::sleep(Duration::from_millis(5)); } } else { MsgWaitForMultipleObjectsEx(None, w, QS_ALLINPUT, MWMO_INPUTAVAILABLE); }
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { if m.message == WM_QUIT { (*p).quit = true; } let _ = TranslateMessage(&m); DispatchMessageW(&m); }
            (*p).turn();
            if let Some(v) = (*p).menu.take() { let id = win::menu((*p).hwnd, &v); (*p).chosen(id); }
        }
        ME.store(std::ptr::null_mut(), Relaxed);
        win::tray_icon(i.hwnd, false, HICON::default(), "");
        i.s.free();
        let _ = DestroyWindow(i.hwnd);
        std::mem::forget(i);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys() {
        assert_eq!(hotkey("ctrl+alt+i"), Some((MOD_NOREPEAT | MOD_CONTROL | MOD_ALT, 0x49)));
        assert_eq!(hotkey("Win + F12"), Some((MOD_NOREPEAT | MOD_WIN, 0x7b)));
        assert!(hotkey("ctrl+alt").is_none() && hotkey("ctrl+foo").is_none() && hotkey("f25").is_none());
        assert_eq!(title("ctrl+alt+i"), "Ctrl+Alt+I");
    }
    #[test]
    fn spring() {
        let mut s = Spring::new(0.0, 300.0, 0.84);
        s.to = 100.0;
        let mut top = 0.0f32;
        for _ in 0..200 { s.step(1.0 / 60.0); top = top.max(s.x); }
        assert!(s.still() && top > 100.0 && top < 103.0);
    }
}

#[cfg(test)]
mod wave_tests {
    use super::*;
    fn song(playing: bool) -> media::State { media::State { title: "Песня".into(), artist: "Группа".into(), app: "Spotify".into(), source: "spotify", playing, position: 10.0, duration: 200.0, read: Instant::now(), cover: None, shuffle: false, repeat: 0, can_shuffle: true, can_repeat: true, can_seek: true } }
    #[test]
    fn one_wave_per_press() {
        let mut i = Isl::new(true).unwrap();
        i.view = Some(view("music", 1));
        media::put(Some(song(true)));
        i.on_media();
        i.ripples.clear();
        i.waved = Some(Instant::now()); // нажали ⏸ на острове: волна от кнопки
        for p in [false, true, false] { media::put(Some(song(p))); i.on_media(); }
        assert_eq!(i.ripples.len(), 0);
        i.waved = None; // паузу поставили в самом плеере
        for p in [true, false, true] { media::put(Some(song(p))); i.on_media(); }
        assert_eq!(i.ripples.len(), 1);
    }
}
