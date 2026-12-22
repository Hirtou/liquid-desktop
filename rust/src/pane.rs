//! Свои окна: каталог, редакторы, раскрытая папка, подсказка. Содержимое рисует Body, мышь и клавиши собирает Ui.
use crate::{app::App, gpu::*, paint::Paint, ui::Ui, win};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind { Window, Dialog, Popup, Tip }
pub trait Body {
    fn name(&self) -> String;
    fn title(&self, app: &App) -> String;
    fn paint(&mut self, ui: &mut Ui, p: &Paint, app: &mut App);
    /// Перед рисованием: то, что само пользуется видеокартой (превью виджетов).
    fn prepare(&mut self, _app: &mut App) {}
    fn closing(&mut self, _app: &mut App) {}
    fn every(&self) -> Option<Duration> { None }
    fn dark(&self, app: &App) -> bool { app.dark_windows() }
    /// Клавиша мимо полей ввода. true — закрыть окно.
    fn key(&mut self, vk: u16, _app: &mut App) -> bool { vk == VK_ESCAPE.0 }
    fn dropped(&mut self, _files: Vec<String>, _app: &mut App) {}
    fn caption(&self) -> f32 { 0.0 }
}
pub struct Pane {
    pub hwnd: HWND, s: Surface, pub size: (f32, f32), pub scale: f32, pub ui: Ui, pub body: Option<Box<dyn Body>>, pub name: String, pub kind: Kind,
    pub dirty: bool, last: Instant, pub born: Instant, pub armed: bool, pub closed: bool, hover: bool,
}
impl Pane {
    /// at — левый верх в экранных точках; None — посередине экрана с курсором.
    pub fn new(app: &App, body: Box<dyn Body>, kind: Kind, size: (f32, f32), min: (f32, f32), at: Option<(i32, i32)>) -> windows::core::Result<Pane> {
        let mut c = POINT::default();
        unsafe { let _ = GetCursorPos(&mut c); }
        let m = at.map(|a| win::monitor_at(&app.mons, a.0 + 10, a.1 + 10)).unwrap_or_else(|| win::monitor_at(&app.mons, c.x, c.y));
        let (k, w) = (m.scale, m.work);
        let px = |v: f32| (v * k).round() as i32;
        let (pw, ph) = (px(size.0).min(w.right - w.left), px(size.1).min(w.bottom - w.top));
        let (x, y) = at.unwrap_or(((w.left + w.right - pw) / 2, (w.top + w.bottom - ph) / 2));
        let hwnd = win::create_pane(&body.title(app), kind, x, y, pw, ph, (px(min.0), px(min.1)))?;
        let s = app.g.surface(Some(hwnd), pw as u32, ph as u32)?;
        let now = Instant::now();
        Ok(Pane { hwnd, s, size: (pw as f32 / k, ph as f32 / k), scale: k, ui: Ui { m: (-1e4, -1e4), hwnd, scale: k, ..Default::default() }, name: body.name(), body: Some(body), kind,
            dirty: true, last: now - Duration::from_secs(1), born: now, armed: false, closed: false, hover: false })
    }
    pub fn event(&mut self, m: u32, w: usize, l: isize, app: &mut App) {
        let at = ((l & 0xffff) as i16 as f32 / self.scale, (l >> 16 & 0xffff) as i16 as f32 / self.scale);
        let u = &mut self.ui;
        match m {
            WM_MOUSEMOVE => {
                if !self.hover {
                    self.hover = true;
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
                    unsafe { let _ = TrackMouseEvent(&mut t); }
                }
                u.m = at;
                // перерисовываем только если под мышью другой элемент или что-то тянут
                if u.over() != u.hot || u.active != 0 || u.down { self.dirty = true; }
                return;
            }
            win::WM_MOUSELEAVE => { self.hover = false; if !u.down { u.m = (-1e4, -1e4); } }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                (u.m, u.down, u.hit, u.dbl) = (at, true, true, m == WM_LBUTTONDBLCLK);
                unsafe { SetCapture(self.hwnd); if self.kind == Kind::Window || self.kind == Kind::Dialog { let _ = SetFocus(self.hwnd); } }
                self.paint(app); // нажатие и отпускание не должны слипнуться в один проход
            }
            WM_LBUTTONUP => { (u.m, u.down, u.up) = (at, false, true); unsafe { let _ = ReleaseCapture(); } self.paint(app); }
            WM_CAPTURECHANGED => if u.down { u.down = false; },
            WM_RBUTTONUP => { (u.m, u.right) = (at, true); self.paint(app); }
            WM_MOUSEWHEEL => u.wheel += (w >> 16) as i16 as f32 / 120.0,
            WM_CHAR => if let Some(c) = char::from_u32(w as u32) { u.chars.push(c) },
            WM_KEYDOWN => {
                if u.focus == 0 { let mut b = self.body.take(); if b.as_mut().is_some_and(|b| b.key(w as u16, app)) { self.closed = true; } self.body = b; } else { u.keys.push(w as u16); }
            }
            WM_KILLFOCUS => u.focus = 0,
            WM_SIZE => {
                if w as u32 == SIZE_MINIMIZED { return; }
                let (pw, ph) = ((l & 0xffff) as u32, (l >> 16 & 0xffff) as u32);
                if pw > 0 && ph > 0 { let _ = app.g.resize(&mut self.s, pw, ph); self.size = (pw as f32 / self.scale, ph as f32 / self.scale); }
            }
            WM_DPICHANGED => { self.scale = (w & 0xffff) as f32 / 96.0; self.ui.scale = self.scale; }
            WM_CLOSE => self.closed = true,
            _ => return,
        }
        self.dirty = true;
    }
    /// Когда рисовать дальше (None — не нужно).
    pub fn due(&self) -> Option<Instant> {
        if self.body.is_none() || unsafe { IsIconic(self.hwnd).as_bool() } { return None; }
        if self.dirty { return Some(self.last + Duration::from_millis(7)); }
        if self.ui.live { return Some(self.last + Duration::from_millis(if self.ui.focus != 0 && self.ui.quiet { 265 } else { 7 })); }
        self.body.as_ref().and_then(|b| b.every()).map(|d| self.last + d)
    }
    pub fn paint(&mut self, app: &mut App) {
        let Some(mut b) = self.body.take() else { return };
        self.last = Instant::now();
        self.dirty = false;
        b.prepare(app);
        let (d, f, look, dark) = (app.g.d2p.clone(), app.g.d2f.clone(), app.look, b.dark(app));
        self.ui.begin();
        app.g.start(&d, &self.s);
        let p = Paint::pane(&d, &f, dark, &look, self.size, self.scale);
        b.paint(&mut self.ui, &p, app);
        if let Err(e) = app.g.finish(&d, &self.s) { crate::log::line(&format!("окно {}: {e}", self.name)); }
        if self.hover && self.kind == Kind::Window { let u = &self.ui; let h = if u.active != 0 { u.active } else { u.over() }; win::cursor(if u.ibeam { win::IBEAM } else if h != 0 && !u.plain.contains(&h) { win::HAND } else { win::ARROW }); }
        self.ui.end();
        self.body = Some(b);
        if self.kind == Kind::Window || self.kind == Kind::Dialog {
            let (k, cap) = (self.scale, self.body.as_ref().unwrap().caption());
            win::set_caption(self.hwnd, (cap * k) as i32, self.ui.solid.iter().filter(|z| z.y < cap).map(|z| RECT { left: (z.x * k) as i32, top: (z.y * k) as i32, right: (z.right() * k) as i32, bottom: (z.bottom() * k) as i32 }).collect());
        }
        for f in std::mem::take(&mut self.ui.later) { f(app); self.dirty = true; }
    }
    /// Что нарисовано — для проверочных снимков.
    pub fn pixels(&self, app: &App) -> Option<(u32, u32, Vec<u8>)> { Some((self.s.content.w, self.s.content.h, app.g.read(&self.s.content).ok()?)) }
    pub fn close(&mut self, app: &mut App) {
        if let Some(mut b) = self.body.take() { b.closing(app); }
        win::forget(self.hwnd);
        self.s.free();
        unsafe { let _ = DestroyWindow(self.hwnd); }
    }
}
