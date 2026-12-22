//! Поле ввода: курсор, выделение, копировать/вставить, отмена. Одно на все виджеты и настройки.
use crate::paint::*;
use std::time::Instant;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Default)]
pub struct Edit {
    t: Vec<u16>, at: usize, mark: usize, back: Vec<(Vec<u16>, usize)>, scroll: f32, follow: bool,
    pub many: bool, pub focus: bool, pub secret: bool, pub max: usize, born: Option<Instant>, area: Option<(R, f32)>,
}
impl Edit {
    pub fn new(s: &str, many: bool) -> Edit { let mut e = Edit { many, ..Default::default() }; e.set(s); e }
    pub fn text(&self) -> String { String::from_utf16_lossy(&self.t) }
    pub fn is_empty(&self) -> bool { self.t.is_empty() }
    pub fn set(&mut self, s: &str) { self.t = s.encode_utf16().collect(); self.at = self.t.len(); self.mark = self.at; self.back.clear(); }
    pub fn focus(&mut self, on: bool) { self.focus = on; self.blink(); if !on { self.mark = self.at; } }
    fn blink(&mut self) { self.born = Some(Instant::now()); self.follow = true; }
    fn sel(&self) -> (usize, usize) { (self.at.min(self.mark), self.at.max(self.mark)) }
    fn keep(&mut self) { if self.back.len() > 100 { self.back.remove(0); } self.back.push((self.t.clone(), self.at)); }
    fn cut(&mut self) -> bool { let (a, b) = self.sel(); self.t.drain(a..b); self.at = a; self.mark = a; a != b }
    pub fn insert(&mut self, s: &str) {
        self.keep();
        self.cut();
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        let s = if self.many { s } else { s.replace(['\n', '\t'], " ") };
        for u in s.encode_utf16() {
            if self.max > 0 && self.t.len() >= self.max { break; }
            self.t.insert(self.at, u);
            self.at += 1;
        }
        self.mark = self.at;
        self.blink();
    }
    fn step(&self, i: usize, fwd: bool) -> usize { // не застревать внутри эмодзи
        let n = if fwd { (i + 1).min(self.t.len()) } else { i.saturating_sub(1) };
        if self.t.get(n).is_some_and(|u| (0xDC00..0xE000).contains(u)) { if fwd { n + 1 } else { n.saturating_sub(1) } } else { n }
    }
    fn word(&self, mut i: usize, fwd: bool) -> usize {
        let sp = |u: u16| char::from_u32(u as u32).is_some_and(|c| !c.is_alphanumeric());
        if fwd {
            while i < self.t.len() && !sp(self.t[i]) { i += 1; }
            while i < self.t.len() && sp(self.t[i]) { i += 1; }
        } else {
            while i > 0 && sp(self.t[i - 1]) { i -= 1; }
            while i > 0 && !sp(self.t[i - 1]) { i -= 1; }
        }
        i
    }
    /// WM_CHAR. Enter и Esc в однострочном поле — дело владельца.
    pub fn char(&mut self, c: char) -> bool {
        match c {
            '\u{1}' => { self.mark = 0; self.at = self.t.len(); }
            '\u{3}' | '\u{18}' => {
                let (a, b) = self.sel();
                if a == b || self.secret { return false; }
                crate::win::set_clipboard(&String::from_utf16_lossy(&self.t[a..b]));
                if c == '\u{18}' { self.keep(); self.cut(); }
            }
            '\u{16}' => { let s = crate::win::clipboard_text().unwrap_or_default(); if !s.is_empty() { self.insert(&s); } }
            '\u{1a}' => if let Some((t, at)) = self.back.pop() { self.t = t; self.at = at; self.mark = at; },
            '\u{8}' => { self.keep(); if !self.cut() { let a = self.step(self.at, false); self.t.drain(a..self.at); self.at = a; self.mark = a; } }
            '\r' if self.many => self.insert("\n"),
            c if !c.is_control() => self.insert(&c.to_string()),
            _ => return false,
        }
        self.blink();
        true
    }
    /// WM_KEYDOWN: стрелки, Home/End, Delete.
    pub fn key(&mut self, vk: u16) -> bool {
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        let (ctrl, shift) = (down(VK_CONTROL), down(VK_SHIFT));
        let to = match VIRTUAL_KEY(vk) {
            VK_LEFT if ctrl => self.word(self.at, false),
            VK_RIGHT if ctrl => self.word(self.at, true),
            VK_LEFT if !shift && self.at != self.mark => self.sel().0,
            VK_RIGHT if !shift && self.at != self.mark => self.sel().1,
            VK_LEFT => self.step(self.at, false),
            VK_RIGHT => self.step(self.at, true),
            VK_UP if self.many => self.line(-1.0),
            VK_DOWN if self.many => self.line(1.0),
            VK_HOME if self.many && !ctrl => self.t[..self.at].iter().rposition(|c| *c == 10).map(|i| i + 1).unwrap_or(0),
            VK_END if self.many && !ctrl => self.t[self.at..].iter().position(|c| *c == 10).map(|i| i + self.at).unwrap_or(self.t.len()),
            VK_HOME => 0,
            VK_END => self.t.len(),
            VK_DELETE => { self.keep(); if !self.cut() { let b = self.step(self.at, true); self.t.drain(self.at..b); } self.blink(); return true; }
            _ => return false,
        };
        self.at = to;
        if !shift { self.mark = to; }
        self.blink();
        true
    }
    fn line(&self, d: f32) -> usize {
        let Some((q, px)) = self.area else { return self.at };
        let l = layout(&self.text(), Font::Ui, px, q.w, true, false);
        let (x, y, h) = l.pos_of(self.at as u32);
        (l.hit(x, y + h / 2.0 + d * h) as usize).min(self.t.len())
    }
    pub fn click(&mut self, p: (f32, f32), drag: bool) {
        let Some((q, px)) = self.area else { return };
        let l = layout(&self.shown(), Font::Ui, px, if self.many { q.w } else { 1e5 }, self.many, false);
        let (x, y) = if self.many { (p.0 - q.x, p.1 - q.y + self.scroll) } else { (p.0 - q.x + self.scroll, 1.0) };
        self.at = (l.hit(x, y) as usize).min(self.t.len());
        if !drag { self.mark = self.at; }
        self.blink();
    }
    pub fn wheel(&mut self, up: bool) -> bool {
        let Some((q, px)) = self.area else { return false };
        if !self.many { return false; }
        let max = (layout(&self.text(), Font::Ui, px, q.w, true, false).h - q.h).max(0.0);
        let s = (self.scroll + if up { -40.0 } else { 40.0 }).clamp(0.0, max);
        std::mem::replace(&mut self.scroll, s) != s
    }
    fn shown(&self) -> String { if self.secret { "•".repeat(self.t.len()) } else { self.text() } }
    pub fn paint(&mut self, p: &Paint, q: R, px: f32, hint: &str, accent: Col) {
        self.area = Some((q, px));
        if self.t.is_empty() && !hint.is_empty() {
            if self.many { p.block(q, hint, p.dim, px, Font::Ui, Al::Left, false); } else { p.text(q, hint, p.dim, px, Font::Ui, Al::Left); }
        }
        let l = layout(&self.shown(), Font::Ui, px, if self.many { q.w } else { 1e5 }, self.many, false);
        let (cx, cy, ch) = l.pos_of(self.at as u32);
        let follow = std::mem::take(&mut self.follow) && self.focus;
        if self.many {
            if follow { self.scroll = self.scroll.min(cy).max(cy + ch - q.h); }
            self.scroll = self.scroll.clamp(0.0, (l.h - q.h).max(0.0));
        } else {
            if follow { self.scroll = self.scroll.min(cx).max(cx - q.w + 2.0); }
            self.scroll = self.scroll.clamp(0.0, (l.w - q.w + 2.0).max(0.0));
        }
        let (x, y) = if self.many { (q.x, q.y - self.scroll) } else { (q.x - self.scroll, q.y + (q.h - l.h) / 2.0) };
        p.clip(None, r(q.x - 1.0, q.y, q.w + 2.0, q.h), 1.0, None, || {
            let (a, b) = self.sel();
            if self.focus && a != b { for s in l.span(a as u32, (b - a) as u32) { p.round(r(x + s.x, y + s.y, s.w, s.h), 2.0, alpha(accent, 110.0)); } }
            p.put(&l, x, y, p.fg);
            if self.focus && self.born.is_none_or(|b| b.elapsed().as_millis() / 530 % 2 == 0) {
                p.line((x + cx + 0.5, y + cy + 1.0), (x + cx + 0.5, y + cy + ch - 1.0), p.fg, 1.3, false);
            }
        });
    }
}
