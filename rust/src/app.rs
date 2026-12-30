//! Программа: виджеты на столе, свои окна, меню, мышь и такт рисования.
use crate::{ask, bg, config::Store, gpu::*, icons, log, paint, pane::*, skins::*, snow, ui, widgets::*, win::{self, Menu, Mon, WM_MOUSELEAVE}};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const SHADOW: f32 = 18.0;
const SNAP: i32 = 14;
pub const SCALES: [f32; 6] = [0.75, 0.9, 1.0, 1.15, 1.3, 1.5];
const HOLD: f32 = 0.45; // подержал дольше — едет сам виджет, а не листается

/// Просьбы виджетов к программе: выполняются после того, как виджет закончил своё дело.
pub enum Cmd { Open(&'static str, Kind, (f32, f32), String), Shut(&'static str), Copy(&'static str), Fit(&'static str), Later(ui::Later) }
thread_local! { static CMDS: RefCell<Vec<Cmd>> = RefCell::default(); }
pub fn send(c: Cmd) { CMDS.with_borrow_mut(|v| v.push(c)); }

pub struct Win {
    pub w: Box<dyn Widget>,
    pub hwnd: Option<HWND>,
    pub s: Surface,
    pub pos: (i32, i32),
    pub size: (f32, f32), // карточка
    pub scale: f32,
    pub mon: RECT,
    pub due: Instant,
    pub nudged: bool, // мышь сдвинулась: блик перерисовать, но не чаще экрана
    pub dirty: bool,  // поменялись подписи
    pub stale: bool,  // поменялось что-то кроме подписей (место, свет за курсором)
    pub covered: bool,
    pub hover: Option<(f32, f32)>,
    pub born: Option<Instant>,  // появляется
    pub blink: Option<Instant>, // «Показать где»
    pub dark: bool,
    pub fix: f32,
    probe: Option<Probe>,
    pub snow: snow::Cap,
    jelly: crate::jelly::Jelly,
    mesh: Option<Vec<[f32; 2]>>,
    pub log: crate::diag::Seen,
    bent: bool, // сетка поменялась — показать заново
}
impl Win {
    pub fn card(&self) -> RECT {
        let (m, k) = ((SHADOW * self.scale).round() as i32, self.scale);
        let (x, y) = (self.pos.0 + m, self.pos.1 + m);
        RECT { left: x, top: y, right: x + (self.size.0 * k).round() as i32, bottom: y + (self.size.1 * k).round() as i32 }
    }
    fn fade(&self) -> f32 {
        if let Some(b) = self.blink { let n = (b.elapsed().as_millis() / 180) as u32; return if n < 6 && n % 2 == 0 { 0.75 } else { 0.0 }; }
        self.born.map(|b| 1.0 - (b.elapsed().as_secs_f32() / 0.26).min(1.0)).unwrap_or(0.0)
    }
    pub fn params(&self, look: &Look, o: (i32, i32)) -> Params {
        let h = self.hover.unwrap_or_default();
        let mut p = glass_params(look, self.dark, self.size, self.scale);
        p.win = [(self.pos.0 - o.0) as f32, (self.pos.1 - o.1) as f32, 0.0, 0.0];
        p.mouse = [h.0, h.1, if self.hover.is_some() { if self.dark { 78.0 / 255.0 } else { 120.0 / 255.0 } } else { 0.0 }, 0.0];
        (p.fix[0], p.fix[1]) = (self.fix, self.fade());
        p
    }
    pub fn draw(&mut self, g: &Gpu, st: &Store, look: &Look) {
        let (dark, size, k, cap) = (self.dark, self.size, self.scale, &self.snow);
        let w = &mut self.w;
        let r = g.draw(&self.s, |d| {
            let p = paint::Paint::new(d, &g.d2f, dark, look, size, SHADOW, k);
            w.paint(&p, st);
            if let Some(l) = look.skin.lights { snow::lights(&p, p.card, 26.0, &l); }
            snow::cap(&p, p.card, cap);
        });
        self.log.draw = r.err().map(|e| e.to_string()).unwrap_or_default();
        self.dirty = false;
    }
}
/// Стекло карточки: всё, что зависит только от темы и размера.
pub fn glass_params(look: &Look, dark: bool, size: (f32, f32), scale: f32) -> Params {
    let (t0, t1) = look.tint(dark);
    let (rim, rim_at, rim_w) = look.rim(dark);
    let (glow, mut go) = look.glow();
    go[3] = look.fill;
    let mut p = Params { card: [size.0, size.1, scale, dark as u8 as f32], tint: [t0, t1], rim, rim_at, opt: [look.haze_amount(dark), look.vivid(), rim_w, 0.0], glow, glow_opt: go, fix: [0.0, 0.0, look.clear() as u8 as f32, 0.0], ..Default::default() };
    if let Some(c) = &look.custom {
        p.grad_opt = [1.0 + c.fill.radial as u8 as f32, c.fill.angle.to_radians(), 1.0 + c.rim.radial as u8 as f32, c.rim.angle.to_radians()];
        for (g, col, at) in [(&c.fill, &mut p.fill, &mut p.fill_at), (&c.rim, &mut p.edge, &mut p.edge_at)] {
            for i in 0..6 { let s = g.stops[i.min(g.n.max(1) - 1)]; col[i] = s.0; at[i / 4][i % 4] = s.1 + if i >= g.n { 1e-3 * i as f32 } else { 0.0 }; }
        }
    }
    p
}

pub struct App {
    pub st: Store,
    pub g: Gpu,
    pub look: Look,
    pub mons: Vec<Mon>,
    pub wins: Vec<Win>,
    pub hidden: Vec<Box<dyn Widget>>,
    pub hub: HWND,
    pub panes: Vec<Pane>,
    grab: Option<usize>, // тянут ползунок этого виджета
    drag: Option<Drag>,
    swipe: Option<(usize, i32)>, // листают вбок: кто, откуда
    pub reblur: bool,
    tip: Option<(String, Instant, Option<Pane>)>,
    pub quit: bool,
    clock: (Instant, Instant), // следующее стекло, следующая проверка окон
    pub snow: snow::Sky,
    pub game: bool,
    spawned: i32,
    phase: u32, lit: usize, shine: Instant,
    pub upd: crate::update::Update,
    pub diag: crate::diag::Diag,
    pub started: Instant,
    pub style_no: u32, // растёт с каждой сменой вида: по нему превью знают, что устарели
    pub menu_open: bool,
    pub menu: Option<(HWND, Vec<Menu>, Box<dyn FnOnce(&mut App, u32)>)>, // открыть меню, когда освободимся
}
const GLASS: [(&str, &str); 3] = [("auto", "Авто (по обоям)"), ("light", "Светлое"), ("dark", "Тёмное")];
struct Drag { i: usize, from: POINT, start: (i32, i32), moved: bool, decide: bool, at: Instant }

pub fn sigma(blur: f32) -> f32 { // три прохода «коробкой» радиуса r, как в Python, — почти гаусс с такой сигмой
    ((2.0 * blur + 1.0).powi(2) - 1.0).max(0.0).sqrt() * 0.5
}
fn cursor() -> POINT { let mut p = POINT::default(); unsafe { let _ = GetCursorPos(&mut p); } p }

impl App {
    pub fn new() -> windows::core::Result<App> {
        let st = Store::load();
        let look = Look::read(&st);
        let now = Instant::now();
        Ok(App { look, st, g: Gpu::new()?, mons: win::monitors(), wins: vec![], hidden: vec![], hub: HWND::default(), panes: vec![], grab: None, drag: None, swipe: None, reblur: false, tip: None, quit: false,
            clock: (now, now), snow: Default::default(), game: false, spawned: 0, phase: 0, lit: usize::MAX, shine: now, upd: Default::default(), diag: Default::default(), started: now, style_no: 0, menu_open: false, menu: None })
    }
    /// Тёмные ли свои окна: тема каталога, «Авто» — как приложения Windows.
    pub fn dark_windows(&self) -> bool {
        match self.st.str("app", "theme", "auto").as_str() { "dark" => true, "light" => false, _ => crate::sys::reg_num(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme") == Some(0) }
    }
    fn want_scale(&self, w: &dyn Widget, mon: f32) -> f32 { mon * if w.resizable() { self.st.num(w.key(), "scale").unwrap_or(1.0).clamp(0.5, 2.0) as f32 } else { 1.0 } }
    fn primary(&self) -> Mon { *self.mons.iter().find(|m| m.all.left == 0 && m.all.top == 0).unwrap_or(&self.mons[0]) }

    pub fn add(&mut self, w: Box<dyn Widget>, windowed: bool) -> windows::core::Result<()> {
        let k = w.key();
        let size = w.size(&self.st);
        let p = self.primary();
        let pos = match (self.st.num(k, "x"), self.st.num(k, "y")) {
            (Some(x), Some(y)) => (x as i32, y as i32),
            _ => { // новый — в середину экрана, лесенкой
                let (s, a) = (36 * (self.spawned % 5), p.work);
                if windowed { self.spawned += 1; }
                let (pw, ph) = (((size.0 + 2.0 * SHADOW) * p.scale) as i32, ((size.1 + 2.0 * SHADOW) * p.scale) as i32);
                let at = (((a.left + a.right - pw) / 2 + s).min(a.right - pw).max(a.left), ((a.top + a.bottom - ph) / 2 + s).min(a.bottom - ph).max(a.top));
                if windowed { self.st.set(k, "x", at.0.into()); self.st.set(k, "y", at.1.into()); }
                at
            }
        };
        let m = win::monitor_at(&self.mons, pos.0 + (size.0 / 2.0 + SHADOW) as i32, pos.1 + (size.1 / 2.0 + SHADOW) as i32);
        let scale = self.want_scale(&*w, m.scale);
        let px = |v: f32| ((v + 2.0 * SHADOW) * scale).round() as i32;
        let hwnd = if windowed { let h = win::create(w.title(), pos.0, pos.1, px(size.0), px(size.1))?; if w.takes_files() { win::accept_files(h); } Some(h) } else { None };
        let s = self.g.surface(hwnd, px(size.0) as u32, px(size.1) as u32)?;
        let dark = self.look.dark(&self.st.str(k, "theme", "auto")).unwrap_or(true);
        self.wins.push(Win { w, hwnd, s, pos, size, scale, mon: m.all, due: Instant::now(), dirty: true, nudged: false, stale: true, covered: false, hover: None, born: windowed.then(Instant::now), blink: None, dark, fix: 0.0, probe: None, jelly: Default::default(), mesh: None, bent: false, snow: Default::default(), log: Default::default() });
        if windowed { let i = self.wins.len() - 1; self.keep_on_screen(i, true); }
        Ok(())
    }
    /// Виджет уехал за край (монитор отключили) — вернуть на главный экран.
    fn keep_on_screen(&mut self, i: usize, save: bool) {
        let c = self.wins[i].card();
        let seen = self.mons.iter().any(|m| c.right.min(m.work.right) - c.left.max(m.work.left) >= 48 && c.bottom.min(m.work.bottom) - c.top.max(m.work.top) >= 48);
        if seen { return; }
        let (g, gap) = (self.primary().work, GAP as i32);
        let d = |lo: i32, hi: i32, a: i32, b: i32| (lo + gap - a).max(0) + (hi - gap - b).min(0);
        let p = self.wins[i].pos;
        self.move_to(i, (p.0 + d(g.left, g.right, c.left, c.right), p.1 + d(g.top, g.bottom, c.top, c.bottom)));
        if save { self.keep_pos(i); }
    }
    fn keep_pos(&mut self, i: usize) {
        let (key, pos) = (self.wins[i].w.key(), self.wins[i].pos);
        self.st.set(key, "x", pos.0.into());
        self.st.set(key, "y", pos.1.into());
        self.st.save();
    }
    pub fn move_to(&mut self, i: usize, pos: (i32, i32)) {
        let w = &mut self.wins[i];
        w.pos = pos;
        w.stale = true;
        let c = w.card();
        w.mon = win::monitor_at(&self.mons, (c.left + c.right) / 2, (c.top + c.bottom) / 2).all;
        if let Some(h) = w.hwnd { unsafe { let _ = SetWindowPos(h, None, pos.0, pos.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); } }
    }
    /// «Обновить виджеты» и смена экрана: каждый — на своё сохранённое место.
    pub fn restore(&mut self) {
        self.mons = win::monitors();
        self.g.recapture();
        self.reblur = true;
        for i in 0..self.wins.len() {
            let k = self.wins[i].w.key();
            if let (Some(x), Some(y)) = (self.st.num(k, "x"), self.st.num(k, "y")) { if self.wins[i].pos != (x as i32, y as i32) { self.move_to(i, (x as i32, y as i32)); } }
            self.keep_on_screen(i, false);
            self.refit(i);
            if let Some(h) = self.wins[i].hwnd { unsafe { let _ = ShowWindow(h, SW_SHOWNOACTIVATE); } }
        }
    }
    /// Размер мог поменяться (дело добавили, другой вид, другой масштаб).
    pub fn refit(&mut self, i: usize) {
        let size = self.wins[i].w.size(&self.st);
        let c = self.wins[i].card();
        let m = win::monitor_at(&self.mons, (c.left + c.right) / 2, (c.top + c.bottom) / 2);
        let scale = self.want_scale(&*self.wins[i].w, m.scale);
        let w = &mut self.wins[i];
        w.mon = m.all;
        w.dirty = true;
        if size == w.size && scale == w.scale { return; }
        (w.size, w.scale) = (size, scale);
        let px = |v: f32| ((v + 2.0 * SHADOW) * scale).round() as i32;
        let (pw, ph) = (px(size.0), px(size.1));
        if let Some(h) = w.hwnd { unsafe { let _ = SetWindowPos(h, None, 0, 0, pw, ph, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE); } }
        if let Err(e) = self.g.resize(&mut w.s, pw as u32, ph as u32) { log::line(&format!("поверхность: {e}")); }
        if w.hwnd.is_some() { self.keep_on_screen(i, true); }
    }
    pub fn restyle(&mut self) {
        self.look = Look::read(&self.st);
        self.style_no += 1;
        self.reblur = true;
        for w in &mut self.wins { w.dirty = true; w.probe = None; }
        for p in &mut self.panes { p.dirty = true; }
        crate::island_link::style(&self.st);
    }
    pub fn mon_rects(&self) -> Vec<RECT> { self.mons.iter().map(|m| m.all).collect() }
    pub fn find(&self, key: &str) -> Option<usize> { self.wins.iter().position(|w| w.w.key() == key) }
    /// Сам виджет, на столе он или нет.
    pub fn widget(&mut self, key: &str) -> Option<&mut Box<dyn Widget>> {
        if let Some(i) = self.find(key) { return Some(&mut self.wins[i].w); }
        self.hidden.iter_mut().find(|w| w.key() == key)
    }

    /// Магнит: край карточки липнет к краю экрана и к соседям с ровным зазором.
    fn snap(&self, i: usize, pos: (i32, i32)) -> (i32, i32) {
        let me = &self.wins[i];
        let c0 = me.card();
        let c = RECT { left: c0.left - me.pos.0 + pos.0, right: c0.right - me.pos.0 + pos.0, top: c0.top - me.pos.1 + pos.1, bottom: c0.bottom - me.pos.1 + pos.1 };
        let g = win::monitor_at(&self.mons, (c.left + c.right) / 2, (c.top + c.bottom) / 2);
        let (gap, near, a) = ((GAP * g.scale).round() as i32, (SNAP as f32 * g.scale).round() as i32, g.work);
        let mut xs = vec![a.left + gap - c.left, a.right - gap - c.right];
        let mut ys = vec![a.top + gap - c.top, a.bottom - gap - c.bottom];
        for (j, w) in self.wins.iter().enumerate() {
            if j == i { continue; }
            let o = w.card();
            if o.top - near < c.bottom && c.top < o.bottom + near { xs.extend([o.right + gap - c.left, o.left - gap - c.right, o.left - c.left, o.right - c.right]); }
            if o.left - near < c.right && c.left < o.right + near { ys.extend([o.bottom + gap - c.top, o.top - gap - c.bottom, o.top - c.top, o.bottom - c.bottom]); }
        }
        let best = |v: Vec<i32>| v.into_iter().min_by_key(|d| d.abs()).filter(|d| d.abs() <= near).unwrap_or(0);
        (pos.0 + best(xs), pos.1 + best(ys))
    }

    // ---------- события ----------
    fn event(&mut self, h: HWND, m: u32, w: usize, l: isize) {
        if m == win::TRAY {
            if l as u32 == WM_USER + 5 { crate::update::go(self); } // клик по уведомлению
            else if l as u32 == WM_LBUTTONUP { crate::catalog::open(self, None); } else if l as u32 == WM_RBUTTONUP { self.tray_menu(); }
            return;
        }
        match m {
            WM_CLIPBOARDUPDATE => { for w in &mut self.wins { if w.w.copied() { w.dirty = true; } } return; }
            WM_DISPLAYCHANGE | WM_DPICHANGED if h == self.hub || self.wins.iter().any(|w| w.hwnd == Some(h)) => { self.restore(); return; }
            bg::WAKE => {
                for a in ask::answers() {
                    if let Some(i) = self.find(&a.key) { self.wins[i].w.answer(a.id, a.text, &mut self.st); self.touched(i); }
                    else if a.key == "app" { crate::catalog::answer(self, a.id, a.text); }
                    else if let Some(w) = self.hidden.iter_mut().find(|w| w.key() == a.key) { w.answer(a.id, a.text, &mut self.st); }
                }
                for i in 0..self.wins.len() {
                    if !self.wins[i].w.woke(&mut self.st) { continue; }
                    self.wins[i].dirty = true;
                    if self.wins[i].w.size(&self.st) != self.wins[i].size { self.refit(i); } // устройств стало больше или меньше
                }
                for w in &mut self.hidden { w.woke(&mut self.st); } // его могут показывать в каталоге
                for p in &mut self.panes { p.dirty = true; }
                crate::update::woke(self);
                for c in crate::ipc::take() { crate::ipc::run(self, &c); }
                self.commands();
                return;
            }
            WM_CLOSE if h == self.hub => { self.quit = true; return; }
            _ => {}
        }
        if let Some(n) = self.panes.iter().position(|p| p.hwnd == h) {
            let mut p = self.panes.remove(n);
            if m == WM_DROPFILES { let mut b = p.body.take(); if let Some(b) = &mut b { b.dropped(win::dropped(w), self); } p.body = b; p.dirty = true; } else { p.event(m, w, l, self); }
            self.panes.insert(n.min(self.panes.len()), p);
            self.commands();
            return;
        }
        let Some(i) = self.wins.iter().position(|w| w.hwnd == Some(h)) else { return };
        let k = self.wins[i].scale;
        let at = ((l & 0xffff) as i16 as f32 / k - SHADOW, (l >> 16 & 0xffff) as i16 as f32 / k - SHADOW);
        match m {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                match self.wins[i].w.click(at, &mut self.st) {
                    Hit::No => {
                        if m == WM_LBUTTONDBLCLK { self.wins[i].w.double(&mut self.st); self.touched(i); }
                        unsafe { SetCapture(h); }
                        let decide = self.wins[i].w.swiping(&self.st);
                        let k = self.wins[i].scale;
                        self.wins[i].jelly.grab(((at.0 + SHADOW) * k, (at.1 + SHADOW) * k));
                        self.drag = Some(Drag { i, from: cursor(), start: self.wins[i].pos, moved: false, decide, at: Instant::now() });
                        if self.wins[i].w.press(Some(at)) { self.wins[i].dirty = true; }
                    }
                    Hit::Focus => { unsafe { let _ = SetForegroundWindow(h); let _ = SetFocus(h); SetCapture(h); } self.grab = Some(i); self.touched(i); }
                    Hit::Grab => { unsafe { SetCapture(h); } self.grab = Some(i); self.touched(i); }
                    Hit::Used => self.touched(i),
                }
            }
            WM_MOUSEMOVE => {
                if self.wins[i].hover.is_none() {
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    unsafe { let _ = TrackMouseEvent(&mut t); }
                }
                self.wins[i].hover = Some(at);
                self.wins[i].nudged = true;
                if self.wins[i].w.hover(Some(at)) { self.wins[i].dirty = true; }
                if self.grab == Some(i) { self.wins[i].w.grab(at, &mut self.st, false); self.touched(i); }
                self.dragging();
            }
            WM_MOUSELEAVE => { self.wins[i].hover = None; self.wins[i].stale = true; if self.wins[i].w.hover(None) { self.wins[i].dirty = true; } }
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                let up = m == WM_LBUTTONUP;
                if let Some(i) = self.grab.take() {
                    if up { unsafe { let _ = ReleaseCapture(); } }
                    let end = if up { at } else { self.wins[i].hover.unwrap_or(at) };
                    self.wins[i].w.grab(end, &mut self.st, true);
                    self.touched(i);
                }
                if let Some((i, from)) = self.swipe.take() {
                    if up { unsafe { let _ = ReleaseCapture(); } }
                    let dx = (cursor().x - from) as f32 / self.wins[i].scale;
                    self.wins[i].w.swipe(dx, true, &mut self.st);
                    self.touched(i);
                }
                if let Some(d) = self.drag.take() {
                    let i = d.i;
                    if up { unsafe { let _ = ReleaseCapture(); } }
                    if self.wins[i].w.press(None) { self.wins[i].dirty = true; }
                    if d.moved { self.keep_pos(i); self.refit(i); self.wins[i].snow.last = None; }
                    else if up && self.wins[i].w.tap(at, &mut self.st) { self.touched(i); }
                }
            }
            WM_MOUSEWHEEL => {
                let up = (w >> 16) as i16 > 0;
                if w & 8 != 0 && self.wins[i].w.resizable() { // Ctrl + колесо — размер
                    let now = self.st.num(self.wins[i].w.key(), "scale").unwrap_or(1.0) as f32;
                    let n = (0..6).min_by(|a, b| (SCALES[*a] - now).abs().total_cmp(&(SCALES[*b] - now).abs())).unwrap();
                    let n = if up { (n + 1).min(5) } else { n.saturating_sub(1) };
                    self.set_scale(i, SCALES[n]);
                } else if self.wins[i].w.wheel(up, &mut self.st) { self.touched(i); }
            }
            WM_CHAR => if char::from_u32(w as u32).is_some_and(|c| self.wins[i].w.key_char(c, &mut self.st)) { self.touched(i); },
            WM_KEYDOWN => { win::REPEAT.store(l >> 30 & 1 == 1, std::sync::atomic::Ordering::Relaxed); if self.wins[i].w.key_down(w as u16, &mut self.st) { self.touched(i); } }
            WM_KILLFOCUS => { self.wins[i].w.blur(); self.wins[i].dirty = true; }
            WM_DROPFILES => { let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0; if self.wins[i].w.dropped(win::dropped(w), ctrl, &mut self.st) { self.touched(i); } }
            WM_RBUTTONUP => {
                if let Some(v) = self.wins[i].w.context(at, &self.st) {
                    let key = self.wins[i].w.key();
                    self.menu = Some((h, v, Box::new(move |a, id| if let Some(i) = a.find(key) { a.wins[i].w.command(id, &mut a.st); a.touched(i); })));
                } else { self.widget_menu(i); }
            }
            WM_CLOSE => {} // Alt+F4 по виджету: пропадать без следа он не должен, выключают в каталоге или «Скрыть»
            _ => {}
        }
        self.commands();
    }
    pub fn touched(&mut self, i: usize) { self.wins[i].due = Instant::now(); self.refit(i); for p in &mut self.panes { p.dirty = true; } }
    pub fn set_scale(&mut self, i: usize, k: f32) {
        let key = self.wins[i].w.key();
        self.st.set(key, "scale", ((k * 100.0).round() as f64 / 100.0).into());
        self.st.save();
        self.touched(i);
    }
    /// Выполнить просьбы виджетов.
    pub fn commands(&mut self) {
        for c in CMDS.take() {
            match c {
                Cmd::Open(key, kind, size, title) => {
                    let name = format!("widget:{key}");
                    if let Some(p) = self.panes.iter_mut().find(|p| p.name == name) { if kind == Kind::Popup { p.closed = true; } else { unsafe { let _ = SetForegroundWindow(p.hwnd); } } continue; }
                    let at = if kind == Kind::Popup {
                        self.find(key).map(|i| {
                            let c = self.wins[i].card();
                            let m = win::monitor_at(&self.mons, (c.left + c.right) / 2, (c.top + c.bottom) / 2);
                            let (w, h, g, e) = ((size.0 * m.scale) as i32, (size.1 * m.scale) as i32, m.work, 12);
                            (((c.left + c.right - w) / 2).min(g.right - e - w).max(g.left + e), ((c.top + c.bottom - h) / 2).min(g.bottom - e - h).max(g.top + e))
                        })
                    } else { None };
                    self.open_pane(Box::new(OfWidget(key, title, self.find(key).and_then(|i| self.wins[i].w.pane_every()))), kind, size, (0.0, 0.0), at);
                }
                Cmd::Shut(key) => { let name = format!("widget:{key}"); if let Some(p) = self.panes.iter_mut().find(|p| p.name == name) { p.closed = true; } }
                Cmd::Copy(key) => { self.add_copy(base_of(key), Some(key)); }
                Cmd::Fit(key) => if let Some(i) = self.find(key) { self.touched(i); },
                Cmd::Later(f) => f(self),
            }
        }
    }
    pub fn open_pane(&mut self, b: Box<dyn Body>, kind: Kind, size: (f32, f32), min: (f32, f32), at: Option<(i32, i32)>) {
        match Pane::new(self, b, kind, size, min, at) {
            Ok(mut p) => {
                p.paint(self);
                unsafe { let _ = ShowWindow(p.hwnd, if matches!(kind, Kind::Popup | Kind::Tip) { SW_SHOWNOACTIVATE } else { SW_SHOW }); if matches!(kind, Kind::Window | Kind::Dialog) { let _ = SetForegroundWindow(p.hwnd); } }
                self.panes.push(p);
            }
            Err(e) => log::line(&format!("окно: {e}")),
        }
    }

    fn dragging(&mut self) {
        let p = cursor();
        if let Some((i, from)) = self.swipe {
            let dx = (p.x - from) as f32 / self.wins[i].scale;
            self.wins[i].w.swipe(dx, false, &mut self.st);
            self.wins[i].dirty = true;
            return;
        }
        let Some(d) = &mut self.drag else { return };
        let (dx, dy, i) = (p.x - d.from.x, p.y - d.from.y, d.i);
        if d.decide {
            if dx.abs().max(dy.abs()) < 8 { return; } // ещё не понятно, куда тянут
            d.decide = false;
            if dx.abs() > dy.abs() && d.at.elapsed().as_secs_f32() < HOLD { self.swipe = Some((i, d.from.x)); self.drag = None; return self.dragging(); }
        }
        if self.st.flag("app", "locked", false) { return; }
        if !d.moved && dx.abs() + dy.abs() < 5 { return; }
        if !d.moved { d.moved = true; if self.wins[i].w.press(None) { self.wins[i].dirty = true; } }
        let start = self.drag.as_ref().unwrap().start;
        let mut pos = (start.0 + dx, start.1 + dy);
        let alt = unsafe { GetKeyState(VK_MENU.0 as i32) } < 0;
        if !alt && self.st.flag("app", "snap", true) { let a = self.snap(i, pos); pos = self.snap(i, a); }
        if pos == self.wins[i].pos { return; }
        let was = self.wins[i].pos;
        self.move_to(i, pos);
        if self.st.flag("app", "jelly", true) { let k = self.jelly_kind(); let w = &mut self.wins[i]; w.jelly.moved(k, (pos.0 - was.0) as f32, (pos.1 - was.1) as f32, w.scale); }
        let snow = self.snow_parts().caps;
        snow::shed(&mut self.wins[i], &mut self.snow, snow);
    }
    /// Желе: кому тянуться к мыши, кому успокаиваться.
    fn jellies(&mut self) {
        use crate::jelly::*;
        let on = self.st.flag("app", "jelly", true) && !self.game;
        let kind = self.jelly_kind();
        let c = cursor();
        let held = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
        let drag = self.drag.as_ref().map(|d| d.i);
        for (i, w) in self.wins.iter_mut().enumerate() {
            if w.hwnd.is_none() { continue; }
            let (q, m) = (w.card(), (24.0 * w.scale) as i32);
            let near = c.x > q.left - m && c.x < q.right + m && c.y > q.top - m && c.y < q.bottom + m && w.hover.is_some();
            if !w.jelly.live && !(on && !w.covered && (near || drag == Some(i))) { continue; }
            let input = In { card: ((q.left - w.pos.0) as f32, (q.top - w.pos.1) as f32, (q.right - q.left) as f32, (q.bottom - q.top) as f32), k: w.scale,
                mouse: ((c.x - w.pos.0) as f32, (c.y - w.pos.1) as f32), dragging: drag == Some(i), held, on: on && !w.covered && (near || drag == Some(i)) && w.w.jelly() };
            let was = w.jelly.live;
            match w.jelly.step(kind, &input) {
                Out::Matrix(m) => { if w.mesh.take().is_some() { w.stale = true; } let _ = self.g.bend(&w.s, m); }
                Out::Mesh(v) => { if w.mesh.is_none() { let _ = self.g.bend(&w.s, M::ID); } w.mesh = Some(v); w.bent = true; }
                Out::Still => if was { if w.mesh.take().is_some() { w.stale = true; } let _ = self.g.bend(&w.s, M::ID); }
            }
        }
    }
    fn jelly_kind(&self) -> crate::jelly::Kind { if self.st.str("app", "jelly_engine", "mesh") == "affine" { crate::jelly::Kind::Affine } else { crate::jelly::Kind::Mesh } }
    pub fn dragged(&self) -> Option<usize> { self.drag.as_ref().filter(|d| d.moved).map(|d| d.i) }

    // ---------- меню ----------
    pub fn skin_menu(&self) -> Menu {
        let id = self.look.skin.id;
        Menu::Sub(self.st.tr("Тема"), SKINS.iter().enumerate().map(|(n, s)| Menu::Item(format!("{} — {}", self.st.tr(s.name), self.st.tr(s.sub)), s.id == id, 200 + n as u32)).collect())
    }
    pub fn set_lang(&mut self, l: &str) {
        self.st.set_lang(l);
        for w in &mut self.wins { w.w.tick(&mut self.st); w.due = Instant::now(); }
        crate::wx::refresh_all();
        self.restyle();
        crate::win::tray_text(self.hub, &self.st.tr("Виджеты"));
    }
    pub fn set_skin(&mut self, id: &str) { self.st.set("app", "skin", id.into()); self.st.save(); self.restyle(); }
    fn widget_menu(&mut self, i: usize) {
        let st = &self.st;
        let (key, shapes) = (self.wins[i].w.key(), self.wins[i].w.shapes());
        let mut v = vec![];
        if shapes.len() > 1 {
            let now = shape(&*self.wins[i].w, st);
            v.push(Menu::Sub(st.tr("Вид"), shapes.iter().enumerate().map(|(n, s)| Menu::Item(st.tr(s.1), s.0 == now, 100 + n as u32)).collect()));
        }
        if self.wins[i].w.resizable() {
            let now = st.num(key, "scale").unwrap_or(1.0) as f32;
            let mut s: Vec<Menu> = SCALES.iter().enumerate().map(|(n, k)| Menu::Item(format!("{:.0}%", k * 100.0), (now - k).abs() < 0.01, 400 + n as u32)).collect();
            s.extend([Menu::Line, Menu::Off(st.tr("Ctrl + колесо мыши — плавнее"))]);
            v.push(Menu::Sub(st.tr("Размер"), s));
        }
        v.extend(shift(self.wins[i].w.menu(st), 1000));
        v.push(self.skin_menu());
        let g = st.str(key, "theme", "auto");
        v.push(Menu::Sub(st.tr("Стекло"), GLASS.iter().enumerate().map(|(n, s)| Menu::Item(st.tr(s.1), s.0 == g, 300 + n as u32)).collect()));
        v.push(Menu::Item(st.tr("Скрыть"), false, 1));
        if base_of(key) != key { v.push(Menu::Item(st.tr("Удалить этот виджет"), false, 2)); }
        self.menu = self.wins[i].hwnd.map(|h| (h, v, Box::new(move |a: &mut App, id| a.widget_command(key, id)) as Box<dyn FnOnce(&mut App, u32)>));
    }
    fn widget_command(&mut self, key: &'static str, id: u32) {
        let Some(i) = self.find(key) else { return };
        let shapes = self.wins[i].w.shapes();
        match id {
            1 => return self.toggle(key),
            2 => return self.remove_copy(key),
            100..=199 => { self.st.set(key, "shape", shapes[id as usize - 100].0.into()); self.st.save(); }
            200..=299 => return self.set_skin(SKINS[id as usize - 200].id),
            300..=302 => { self.st.set(key, "theme", GLASS[id as usize - 300].0.into()); self.st.save(); self.wins[i].probe = None; }
            400..=405 => return self.set_scale(i, SCALES[id as usize - 400]),
            1000.. => self.wins[i].w.command(id - 1000, &mut self.st),
            _ => return,
        }
        self.touched(i);
    }
    pub fn hide(&mut self, i: usize) {
        (self.drag, self.grab, self.swipe) = (None, None, None);
        self.wins[i].w.leave(&mut self.st);
        let Win { w, hwnd, mut s, .. } = self.wins.remove(i);
        let name = format!("widget:{}", w.key());
        for p in &mut self.panes { if p.name == name { p.closed = true; } }
        s.free();
        drop(s);
        if let Some(h) = hwnd { unsafe { let _ = DestroyWindow(h); } }
        self.hidden.push(w);
    }
    /// Включить или выключить виджет — решение пользователя, запоминаем.
    pub fn toggle(&mut self, key: &str) {
        log::line(&format!("виджет {key}: {}", if self.find(key).is_some() { "выключают" } else { "включают" }));
        if let Some(i) = self.find(key) {
            self.st.set(key, "visible", false.into());
            self.hide(i);
        } else if let Some(i) = self.hidden.iter().position(|w| w.key() == key) {
            self.st.set(key, "visible", true.into());
            let w = self.hidden.remove(i);
            self.show(w);
            if !self.panes.is_empty() { if let Some(w) = self.wins.last_mut() { w.w.first(&mut self.st); } }
        }
        self.st.save();
        for p in &mut self.panes { p.dirty = true; }
    }
    fn tray_menu(&mut self) {
        let t = |s: &str| self.st.tr(s);
        let mut v = vec![Menu::Item(t("Открыть"), false, 1), self.skin_menu(), Menu::Item(t("Обновить виджеты"), false, 2), Menu::Item(t("Сообщить об ошибке"), false, 3), Menu::Item(t("Папка с логами"), false, 7), Menu::Item(t("Сообщить на GitHub"), false, 4), Menu::Item(t("Поддержать автора"), false, 5)];
        if let Some(u) = self.upd.menu(&self.st) { v.push(Menu::Item(u, false, 6)); }
        v.extend([Menu::Line, Menu::Item(t("Выход"), false, 9)]);
        self.menu = Some((self.hub, v, Box::new(|a, id| a.tray_command(id))));
    }
    fn tray_command(&mut self, id: u32) {
        match id {
            1 => crate::catalog::open(self, None),
            2 => self.restore(),
            3 => crate::report::zip(self),
            4 => crate::report::github(self),
            5 => crate::report::support(),
            6 => crate::update::go(self),
            7 => { let d = log::dir(); let _ = std::fs::create_dir_all(&d); crate::win::open(&d.to_string_lossy()); }
            9 => self.quit = true,
            n @ 200..=299 => self.set_skin(SKINS[n as usize - 200].id),
            _ => {}
        }
    }
    pub fn show(&mut self, w: Box<dyn Widget>) {
        let key = w.key();
        crate::crash::step("создаю виджет", key);
        if let Err(e) = self.add(w, true) { log::line(&format!("виджет {key}: НЕ СОЗДАЛСЯ: {e}")); return; }
        if let Some(w) = self.wins.last() { let c = w.card(); log::line(&format!("виджет {key}: создан, {}x{} @{},{}, масштаб {}", c.right - c.left, c.bottom - c.top, c.left, c.top, w.scale)); }
        if let Some(w) = self.wins.last_mut() { w.w.seen(true); }
        self.frame(false);
        if let Some(h) = self.wins.last().and_then(|w| w.hwnd) { unsafe { let _ = ShowWindow(h, SW_SHOWNOACTIVATE); let _ = SetWindowPos(h, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } }
    }

    // ---------- копии (фото, гифки, папки) ----------
    pub fn copies(&self, base: &str) -> Vec<u32> {
        self.st.get("app", "copies").and_then(|c| c[base].as_array()).map(|a| a.iter().filter_map(|n| n.as_u64()).filter(|n| *n > 1).map(|n| n as u32).collect()).unwrap_or_default()
    }
    fn set_copies(&mut self, base: &str, v: &[u32]) {
        let mut c = self.st.get("app", "copies").cloned().filter(|c| c.is_object()).unwrap_or_else(|| serde_json::json!({}));
        if v.is_empty() { if let Some(m) = c.as_object_mut() { m.shift_remove(base); } } else { c[base] = v.into(); }
        self.st.set("app", "copies", c);
    }
    pub fn add_copy(&mut self, base: &str, near: Option<&str>) {
        let mut nums = self.copies(base);
        let n = nums.iter().copied().max().unwrap_or(1) + 1;
        nums.push(n);
        self.set_copies(base, &nums);
        let Some(w) = copy(base, n) else { return };
        let key = w.key();
        self.st.drop(key);
        let theme = self.st.str(base, "theme", &self.st.str("app", "theme", "auto"));
        self.st.set(key, "theme", theme.into());
        self.st.set(key, "visible", true.into());
        if let Some(i) = near.and_then(|k| self.find(k)).or_else(|| self.find(base)) {
            let (p, c) = (self.wins[i].pos, self.wins[i].card());
            self.st.set(key, "x", (p.0 + c.right - c.left + GAP as i32).into());
            self.st.set(key, "y", p.1.into());
        }
        self.show(w);
        self.st.save();
        for p in &mut self.panes { p.dirty = true; }
    }
    pub fn remove_copy(&mut self, key: &str) {
        let (base, n) = (base_of(key).to_string(), key.rsplit('_').next().and_then(|n| n.parse().ok()).unwrap_or(0));
        if let Some(w) = self.widget(key) { let p = w as *mut Box<dyn Widget>; unsafe { (*p).erased(&mut self.st) } } // виджет и настройки — разные поля App
        if let Some(i) = self.find(key) { self.hide(i); }
        self.hidden.retain(|w| w.key() != key);
        let v: Vec<u32> = self.copies(&base).into_iter().filter(|x| *x != n).collect();
        self.set_copies(&base, &v);
        // что не вернулось на стол, помним дальше: иначе ярлыки потеряются
        if !self.st.get(key, "moved").and_then(|m| m.as_object()).is_some_and(|m| !m.is_empty()) { self.st.drop(key); }
        self.st.save();
        for p in &mut self.panes { p.dirty = true; }
    }

    // ---------- такт ----------
    pub fn snow_on(&self) -> bool { self.st.flag("app", "snow", matches!(self.look.skin.id, "xmas" | "frost")) }
    /// Снегопад, сугробы на виджетах, снег внизу. Пока не трогали — всё как у главного.
    pub fn snow_parts(&self) -> snow::Parts { let on = self.snow_on(); snow::Parts { fall: on, caps: self.st.flag("app", "snow_caps", on), ground: self.st.flag("app", "snow_ground", on), power: self.snow_power() / 100.0 } }
    /// Сила снегопада, %.
    pub fn snow_power(&self) -> f32 { (self.st.num("app", "snow_power").unwrap_or(100.0) as f32).clamp(snow::POWER.0, snow::POWER.1) }
    /// Один такт рисования. glass — пора взять свежий кадр стола.
    pub fn frame(&mut self, glass: bool) {
        let now = Instant::now();
        let calm = now - self.shine >= Duration::from_millis(12);
        if calm && self.wins.iter().any(|w| w.nudged) { self.shine = now; }
        for w in &mut self.wins {
            if now >= w.due && ((!w.covered && !self.game) || w.w.always()) {
                w.dirty |= w.w.tick(&mut self.st);
                w.due = now + w.w.every(&self.st).max(Duration::from_millis(7));
            }
            if w.born.is_some_and(|b| b.elapsed().as_millis() > 300) { w.born = None; w.stale = true; }
            if w.blink.is_some_and(|b| b.elapsed().as_millis() > 1200) { w.blink = None; }
            if w.born.is_some() || w.blink.is_some() { w.stale = true; }
            if w.nudged && calm { w.nudged = false; w.stale = true; }
        }
        if self.look.skin.lights.is_some() { let p = snow::phase(); if p != self.phase { self.phase = p; self.lit = 0; } }
        // гирлянда загорается волной, по три виджета за кадр: все разом — рывок
        for w in self.wins.iter_mut().skip(self.lit).take(3) { w.dirty = true; }
        self.lit = self.lit.saturating_add(3);
        let mut fresh = false;
        if glass || self.reblur {
            fresh = self.g.desktop(&self.mon_rects(), sigma(self.look.blur), self.reblur);
            if fresh { self.reblur = false; }
        }
        let o = self.g.origin();
        for w in &mut self.wins {
            crate::crash::step("кадр виджета", w.w.key());
            if w.covered && w.born.is_none() && w.log.frames > 0 || !(fresh || w.dirty || w.stale || w.bent) { continue; }
            let glass = fresh || w.dirty || w.stale;
            Self::judge(w, &self.g, &self.st, &self.look, fresh, o);
            if w.dirty { w.draw(&self.g, &self.st, &self.look); }
            w.stale = w.probe.as_ref().is_some_and(|p| !p.done); // замер ещё не готов — заглянуть снова
            let mut p = w.params(&self.look, o);
            w.bent = false;
            let r = match &w.mesh { Some(m) => self.g.present_warped(&mut w.s, &mut p, &w.mon, m, glass), None => self.g.present(&w.s, &mut p, &w.mon) };
            match r {
                Ok(()) => { if self.g.has_desk() { w.log.frames = w.log.frames.saturating_add(1); w.log.error.clear(); } }
                Err(e) => { let e = e.to_string(); if w.log.error != e { log::line(&format!("виджет {}: кадр: {e}", w.w.key())); w.log.error = e; } }
            }
        }
    }
    /// Тёмное или светлое стекло над этим местом и хватает ли контраста тексту: редкий замер яркости под виджетом.
    pub fn judge(w: &mut Win, g: &Gpu, st: &Store, look: &Look, fresh: bool, o: (i32, i32)) {
        let set = look.dark(&st.str(w.w.key(), "theme", &st.str("app", "theme", "auto")));
        let clear = look.clear(); // чистое стекло фон не меняет — под фон подстраивается текст, тема лишь сдвигает порог
        if let (Some(d), false) = (set, clear) { if d != w.dark { w.dark = d; w.dirty = true; } }
        if set == Some(true) && look.fill == 0.0 && !clear { w.fix = 0.0; return; } // тёмное живое стекло шейдер сам держит читаемым
        if w.probe.is_none() || (fresh && w.probe.as_ref().is_some_and(|p| p.at.elapsed().as_millis() > 400)) {
            let c = w.card();
            w.probe = g.probe(RECT { left: c.left - o.0, top: c.top - o.1, right: c.right - o.0, bottom: c.bottom - o.1 }, w.probe.take()).or(None);
        }
        let Some(px) = w.probe.as_mut().and_then(|p| p.read(g)) else { return };
        let lum = px.iter().map(|c| c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11).sum::<f32>() / px.len().max(1) as f32;
        if set.is_none() || clear {
            let (up, down) = match set { Some(true) => (0.58, 0.50), Some(false) => (0.46, 0.38), None if clear => (0.54, 0.46), None => (0.40, 0.34) };
            let d = lum < if w.dark { up } else { down };
            if d != w.dark { w.dark = d; w.dirty = true; }
        }
        let f = if clear { 0.0 } else { readable(&px, look, w.dark) };
        if (f - w.fix).abs() > 0.01 { w.fix = f; w.stale = true; }
    }
    pub fn boost(&self) -> bool { self.st.flag("app", "boost_refresh", false) }
    fn check(&mut self) {
        let hw: Vec<HWND> = self.wins.iter().filter_map(|w| w.hwnd).collect();
        win::track_front(&hw);
        let v = if win::FRONT.load(std::sync::atomic::Ordering::Relaxed) { vec![] } else { win::covers() };
        for w in &mut self.wins {
            let c = w.card();
            let was = w.covered;
            w.covered = v.iter().any(|q| q.left <= c.left && q.top <= c.top && q.right >= c.right && q.bottom >= c.bottom);
            if was && !w.covered { w.dirty = true; w.due = Instant::now(); }
            if was != w.covered { w.w.seen(!w.covered); }
        }
        let full = |m: &Mon| v.iter().any(|q| q.left <= m.all.left && q.top <= m.all.top && q.right >= m.all.right && q.bottom >= m.all.bottom);
        win::FULL.store(self.mons.iter().any(|m| m.all.left == 0 && m.all.top == 0 && full(m)), std::sync::atomic::Ordering::Relaxed);
        let game = win::game(&self.mons) && self.st.flag("app", "game_pause", true);
        if game != self.game {
            self.game = game;
            log::line(if game { "игра на весь экран: началась" } else { "игра на весь экран: закончилась" });
            win::tray_text(self.hub, &self.st.tr(if game { "Виджеты — игровой режим: всё на паузе" } else { "Виджеты" }));
            for w in &mut self.wins { w.w.seen(!game && !w.covered); w.due = Instant::now(); }
        }
        let on = self.snow_parts();
        let mut sky = std::mem::take(&mut self.snow);
        sky.check(self, on);
        self.snow = sky;
    }
    fn tips(&mut self) {
        let mut want = None;
        if self.drag.is_none() && self.grab.is_none() && self.swipe.is_none() {
            for w in &self.wins { if let Some(h) = w.hover { want = w.w.tip(h, &self.st); } }
            // свёрнутое окно не перерисовывается и само про ушедшую мышь не узнает
            for p in &mut self.panes { if unsafe { IsIconic(p.hwnd).as_bool() } { p.ui.tip = None; p.ui.m = (-1e4, -1e4); } }
            for p in &self.panes { if let (Some(t), false) = (&p.ui.tip, p.ui.down) { want = Some(t.1.clone()); } }
        }
        if self.tip.as_ref().map(|t| &t.0) != want.as_ref() {
            if let Some((_, _, Some(mut p))) = self.tip.take() { p.close(self); }
            self.tip = want.map(|t| (t, Instant::now(), None));
        }
        if self.tip.as_ref().is_some_and(|t| t.2.is_none() && t.1.elapsed().as_millis() >= 600) {
            let text = self.tip.as_ref().unwrap().0.clone();
            let l = paint::layout(&text, paint::Font::Ui, 12.0, 420.0, true, false);
            let (w, h, c) = (l.w.min(420.0).ceil() + 18.0, l.h.ceil() + 12.0, cursor());
            let m = win::monitor_at(&self.mons, c.x, c.y);
            let (pw, ph) = ((w * m.scale) as i32, (h * m.scale) as i32);
            let y = if c.y + 22 + ph > m.work.bottom { c.y - ph - 8 } else { c.y + 22 };
            if let Ok(mut p) = Pane::new(self, Box::new(TipBody(text)), Kind::Tip, (w, h), (0.0, 0.0), Some(((c.x + 2).min(m.work.right - pw), y))) {
                p.paint(self);
                unsafe { let _ = ShowWindow(p.hwnd, SW_SHOWNOACTIVATE); }
                self.tip.as_mut().unwrap().2 = Some(p);
            }
        }
    }
    /// Свои окна: закрыть ненужные, дорисовать движение.
    pub fn draw_panes(&mut self) {
        let (now, esc) = (Instant::now(), unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) } < 0);
        let down = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0);
        let c = cursor();
        for mut p in std::mem::take(&mut self.panes) {
            if p.kind == Kind::Popup && !p.closed && !self.menu_open { // щёлкнули мимо или Esc — закрыть
                let mut r = RECT::default();
                unsafe { let _ = GetWindowRect(p.hwnd, &mut r); }
                let over = c.x >= r.left && c.x < r.right && c.y >= r.top && c.y < r.bottom;
                if !down { p.armed = true; } else if p.armed && !over && p.ui.active == 0 { p.closed = true; }
                if esc { p.closed = true; }
            }
            if p.closed { p.close(self); continue; }
            if p.due().is_some_and(|d| now >= d) { p.paint(self); }
            self.panes.push(p);
        }
        self.commands();
    }
    /// Сколько можно спать.
    pub fn wait(&self) -> u32 {
        let now = Instant::now();
        let mut next = self.clock.1;
        if (!self.game && self.wins.iter().any(|w| !w.covered)) || (!self.wins.is_empty() && !self.g.has_desk()) { next = next.min(self.clock.0); }
        for w in &self.wins { if let Some(d) = w.jelly.due() { next = next.min(now + d); } }
        for w in &self.wins { if (!w.covered && !self.game) || w.w.always() { next = next.min(w.due); } if w.born.is_some() || w.blink.is_some() { next = next.min(now + Duration::from_millis(8)); } }
        for p in &self.panes { if let Some(d) = p.due() { next = next.min(d); } if p.kind == Kind::Popup { next = next.min(now + Duration::from_millis(30)); } }
        if self.wins.iter().any(|w| w.nudged) { next = next.min(self.shine + Duration::from_millis(12)); }
        if let Some(d) = self.snow.due() { next = next.min(d); }
        if let Some(t) = &self.tip { if t.2.is_none() { next = next.min(t.1 + Duration::from_millis(600)); } }
        next.saturating_duration_since(now).as_micros().div_ceil(1000) as u32
    }
    pub fn turn(&mut self) {
        crate::crash::step("события", "");
        while let Some((h, m, w, l)) = win::next_event() { self.event(h, m, w, l); if self.quit { return; } }
        let hz = if self.boost() { 60.0 } else { self.st.num("app", "glass_hz").unwrap_or(30.0).clamp(5.0, 60.0) };
        let step = Duration::from_secs_f64(1.0 / hz);
        let now = Instant::now();
        if now >= self.clock.1 { crate::crash::step("проверка раз в четверть секунды", ""); self.check(); self.clock.1 = now + Duration::from_millis(250); crate::update::tick(self); crate::island_link::watch(self); crate::diag::tick(self); }
        let g = now >= self.clock.0 && (!self.game || !self.g.has_desk()); // без картинки стола виджет не появится вовсе — первую берём и в игре
        if g { self.clock.0 += step; if now > self.clock.0 { self.clock.0 = now + step; } } // копим срок, а не «от сейчас»: иначе 30 кадров превращаются в 21
        crate::crash::step("снег", "");
        self.jellies();
        let mut sky = std::mem::take(&mut self.snow);
        sky.step(&self.g, &mut self.wins);
        self.snow = sky;
        crate::crash::step("кадр виджетов", "");
        self.frame(g);
        crate::crash::step("рисую окна программы", "");
        self.draw_panes();
        crate::crash::step("команды", "");
        self.tips();
        self.commands();
        if g && self.g.lost() { // драйвер сбросил видеокарту — собрать всё заново
            let Ok(n) = Gpu::new() else { std::thread::sleep(Duration::from_secs(1)); return };
            log::line("видеокарта сброшена — собираю стекло заново");
            self.snow.close();
            self.g = n;
            paint::AGE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            self.reblur = true;
            for w in &mut self.wins {
                w.s.free();
                w.probe = None;
                w.dirty = true;
                let (pw, ph) = (((w.size.0 + 2.0 * SHADOW) * w.scale).round() as u32, ((w.size.1 + 2.0 * SHADOW) * w.scale).round() as u32);
                if let Ok(s) = self.g.surface(w.hwnd, pw, ph) { w.s = s; }
            }
            for p in &mut self.panes { p.closed = true; }
        }
    }
    /// Окно есть, а на экране его нет: собрать картинку заново и поставить на место.
    pub fn heal(&mut self, i: usize) {
        let w = &mut self.wins[i];
        let Some(h) = w.hwnd else { return };
        w.s.free();
        let (pw, ph) = (w.s.content.w, w.s.content.h);
        match self.g.surface(Some(h), pw, ph) { Ok(s) => w.s = s, Err(e) => log::line(&format!("виджет {}: заново не собрался: {e}", w.w.key())) }
        (w.dirty, w.stale, w.probe) = (true, true, None);
        unsafe { let _ = ShowWindow(h, SW_SHOWNOACTIVATE); let _ = SetWindowPos(h, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
    }
    pub fn preview_icon(&self, p: &paint::Paint, key: &str, x: f32, y: f32, s: f32) { icons::tile(p, base_of(key), x, y, s); }
}
pub fn shift(v: Vec<Menu>, by: u32) -> Vec<Menu> { v.into_iter().map(|m| match m { Menu::Item(t, on, id) => Menu::Item(t, on, id + by), Menu::Flag(t, on, id) => Menu::Flag(t, on, id + by), Menu::Sub(t, s) => Menu::Sub(t, shift(s, by)), l => l }).collect() }

/// На сколько притемнить (или высветлить) стекло, чтобы текст читался: контраст ≥ 3.5 на 90% места.
fn readable(px: &[[f32; 3]], look: &Look, dark: bool) -> f32 {
    if px.is_empty() { return 0.0; }
    let (t0, t1) = look.tint(dark);
    let (k, viv) = (look.haze_amount(dark), look.vivid());
    let a = if look.fill > 0.0 { look.fill } else { 1.0 };
    let lin = |v: f32| v * v * (0.55 + 0.45 * v);
    let lum = |c: [f32; 3]| lin(c[0]) * 0.2126 + lin(c[1]) * 0.7152 + lin(c[2]) * 0.0722;
    let fg = if dark { 0.92 } else { 0.0123 };
    let limit = if dark { (fg + 0.05) / 3.5 - 0.05 } else { 3.5 * (fg + 0.05) - 0.05 };
    let glass: Vec<[f32; 3]> = px.iter().map(|c| {
        let g = (c[0] + c[1] + c[2]) / 3.0;
        std::array::from_fn(|i| {
            let t = if look.fill > 0.0 { if dark { [58.0, 58.0, 64.0][i] / 255.0 } else { [232.0, 232.0, 236.0][i] / 255.0 } }
                else if dark { let v = (g + (c[i] - g) * (0.5 + 0.6 * viv)) * (0.8 + 0.15 * viv); v + ([0.12, 0.12, 0.14][i] - v) * k }
                else { let v = g + (c[i] - g) * (1.15 + 0.35 * viv); v + ([0.93, 0.93, 0.95][i] - v) * k };
            (t * (1.0 - t0[3]) + (t0[i] + t1[i]) / 2.0 * t0[3]).clamp(0.0, 1.0)
        })
    }).collect();
    let bad = |t: f32| {
        let to = if dark { 0.05 } else { 0.97 };
        let mut v: Vec<f32> = glass.iter().zip(px).map(|(c, b)| lum(c.map(|x| x + (to - x) * t)) * a + lum(*b) * (1.0 - a)).collect();
        v.sort_by(f32::total_cmp);
        let q = v[((if dark { 0.9 } else { 0.1 }) * (v.len() - 1) as f32).round() as usize];
        if dark { q > limit } else { q < limit }
    };
    if !bad(0.0) { return 0.0; }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..6 { let m = (lo + hi) / 2.0; if bad(m) { lo = m } else { hi = m } }
    hi
}

struct TipBody(String);
impl Body for TipBody {
    fn name(&self) -> String { "tip".into() }
    fn title(&self, _: &App) -> String { String::new() }
    fn dark(&self, _: &App) -> bool { true }
    fn paint(&mut self, _: &mut ui::Ui, p: &paint::Paint, _: &mut App) {
        let q = paint::r(0.5, 0.5, p.card.w - 1.0, p.card.h - 1.0);
        p.round(q, 7.0, paint::rgb(0x23252d));
        p.frame(q, 7.0, paint::rgb(0x4a4d5a), 1.0);
        p.block(paint::r(9.0, 5.0, p.card.w - 14.0, p.card.h), &self.0, paint::rgb(0xf5f6fb), 12.0, paint::Font::Ui, paint::Al::Left, false);
    }
}
/// Окно, которое рисует сам виджет (редактор фото, раскрытая папка).
struct OfWidget(&'static str, String, Option<Duration>);
impl Body for OfWidget {
    fn name(&self) -> String { format!("widget:{}", self.0) }
    fn title(&self, _: &App) -> String { self.1.clone() }
    fn every(&self) -> Option<Duration> { self.2 }
    fn dark(&self, app: &App) -> bool { app.find(self.0).map(|i| app.wins[i].w.pane_dark().unwrap_or(app.wins[i].dark)).unwrap_or(true) }
    fn paint(&mut self, u: &mut ui::Ui, p: &paint::Paint, app: &mut App) {
        let App { wins, st, .. } = app;
        if let Some(w) = wins.iter_mut().find(|w| w.w.key() == self.0) { if w.w.pane(u, p, st) { w.dirty = true; } }
    }
    fn closing(&mut self, app: &mut App) { if let Some(i) = app.find(self.0) { let App { wins, st, .. } = app; wins[i].w.pane_closed(st); app.wins[i].dirty = true; } }
    fn caption(&self) -> f32 { 40.0 }
}
