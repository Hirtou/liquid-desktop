//! Кнопки, тумблеры, ползунки, списки — для каталога, редакторов и окошек. Рисуем и разбираем мышь за один проход:
//! кто под курсором — известно с прошлого прохода, поэтому верхний элемент всегда главнее нижнего.
use crate::{edit::Edit, paint::*, app::App};
use std::collections::HashMap;
use std::time::Instant;

pub fn id(s: &str) -> u64 { s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) }
pub fn idn(s: &str, n: usize) -> u64 { (id(s) ^ (n as u64 + 1)).wrapping_mul(0x100000001b3) }
pub type Later = Box<dyn FnOnce(&mut App)>;

#[derive(Clone, Copy, Default)]
pub struct Zone { pub hot: bool, pub held: bool, pub click: bool, pub hit: bool }
#[derive(Default)]
pub struct Ui {
    pub m: (f32, f32), pub down: bool, pub hit: bool, pub up: bool, pub dbl: bool, pub right: bool, pub wheel: f32,
    pub keys: Vec<u16>, pub chars: Vec<char>,
    pub hot: u64, pub active: u64, pub focus: u64,
    pub zones: Vec<(u64, R)>, pub clip: Vec<R>,
    pub anim: HashMap<u64, (f32, f32, Instant)>, pub mem: HashMap<u64, f32>, pub springs: HashMap<u64, [f32; 4]>, pub edits: HashMap<u64, Edit>,
    /// Что-то ещё движется — нужен следующий кадр.
    pub live: bool, pub quiet: bool, // quiet — движется только мигающий курсор
    pub tip: Option<(u64, String)>,
    /// Дела, которые нельзя делать посреди рисования: выполнятся сразу после.
    pub later: Vec<Later>,
    pub solid: Vec<R>, // занятые места шапки: за них окно не таскается
    pub last: Option<Instant>, pub dt: f32,
    pub hwnd: windows::Win32::Foundation::HWND, pub scale: f32,
    pub plain: Vec<u64>, // места, которые не нажимаются: только подсказка
    pub ibeam: bool, // под мышью поле ввода
}
impl Ui {
    pub fn over(&self) -> u64 { self.zones.iter().rev().find(|z| z.1.has(self.m)).map(|z| z.0).unwrap_or(0) }
    pub fn begin(&mut self) {
        self.hot = if self.active != 0 { let a = self.active; if self.zones.iter().any(|z| z.0 == a && z.1.has(self.m)) { a } else { 0 } } else { self.over() };
        self.zones.clear();
        self.solid.clear();
        self.plain.clear();
        self.live = false;
        self.tip = None;
        self.ibeam = false;
        let now = Instant::now();
        self.dt = self.last.map(|t| (now - t).as_secs_f32().min(1.0 / 30.0)).unwrap_or(0.0);
        self.last = Some(now);
        if self.hit { self.focus = 0; }
    }
    pub fn end(&mut self) {
        if self.up || !self.down { self.active = 0; }
        if self.focus == 0 { for e in self.edits.values_mut() { if e.focus { e.focus(false); } } }
        (self.hit, self.up, self.dbl, self.right, self.wheel) = (false, false, false, false, 0.0);
        self.keys.clear();
        self.chars.clear();
        self.quiet = !self.live;
        if self.focus != 0 { self.live = true; }
    }
    pub fn defer(&mut self, f: impl FnOnce(&mut App) + 'static) { self.later.push(Box::new(f)); }
    fn seen(&self, q: R) -> R {
        self.clip.iter().fold(q, |a, b| { let (x, y) = (a.x.max(b.x), a.y.max(b.y)); r(x, y, (a.right().min(b.right()) - x).max(0.0), (a.bottom().min(b.bottom()) - y).max(0.0)) })
    }
    pub fn visible(&self, q: R) -> bool { let s = self.seen(q); s.w > 0.0 && s.h > 0.0 }
    pub fn zone(&mut self, id: u64, q: R) -> Zone {
        let q = self.seen(q);
        self.zones.push((id, q));
        self.solid.push(q);
        let hot = self.hot == id && q.has(self.m);
        let hit = hot && self.hit;
        if hit { self.active = id; }
        Zone { hot, held: self.active == id && self.down, click: hot && self.up && self.active == id, hit }
    }
    pub fn hint(&mut self, id: u64, z: Zone, text: &str) { if z.hot && !text.is_empty() { self.tip = Some((id, text.to_string())); } }

    // ---------- движение ----------
    /// Плавно к цели за dur секунд (замедляясь к концу).
    pub fn ease(&mut self, id: u64, to: f32, dur: f32) -> f32 {
        let now = Instant::now();
        let a = self.anim.entry(id).or_insert((to, to, now));
        let at = |a: &(f32, f32, Instant)| { let t = ((now - a.2).as_secs_f32() / dur).min(1.0); a.0 + (a.1 - a.0) * (1.0 - (1.0 - t).powi(3)) };
        if a.1 != to { *a = (at(a), to, now); }
        if (now - a.2).as_secs_f32() < dur && a.0 != a.1 { self.live = true; }
        at(a)
    }
    pub fn jump(&mut self, id: u64, v: f32) { self.anim.insert(id, (v, v, Instant::now())); }
    /// Отсчёт 0..1 с первого вызова: для появления страниц.
    pub fn since(&mut self, id: u64, dur: f32) -> f32 {
        let now = Instant::now();
        let a = self.anim.entry(id).or_insert((0.0, 1.0, now));
        let t = ((now - a.2).as_secs_f32() / dur).min(1.0);
        if t < 1.0 { self.live = true; }
        t
    }
    pub fn restart(&mut self, id: u64) { self.anim.remove(&id); }
    fn spring(&mut self, id: u64, to: f32, k: f32, zeta: f32) -> f32 {
        let dt = self.dt / 4.0;
        let s = self.springs.entry(id).or_insert([to, 0.0, to, k]);
        if s[2] != to { s[2] = to; s[3] = k; }
        let (k, w) = (s[3], s[3].sqrt());
        for _ in 0..4 { s[1] += (-k * (s[0] - s[2]) - 2.0 * zeta * w * s[1]) * dt; s[0] += s[1] * dt; }
        if (s[0] - s[2]).abs() > 0.05 || s[1].abs() > 0.5 { self.live = true; } else { s[0] = s[2]; s[1] = 0.0; }
        s[0]
    }

    // ---------- элементы ----------
    /// Цвета стеклянной кнопки: рамка и заливка (ctl_colors).
    pub fn ctl(p: &Paint, hot: bool) -> (Col, Col) {
        if p.dark { (white(60.0), white(if hot { 45.0 } else { 25.0 })) } else { (alpha(rgb(0x141828), 22.0), alpha(rgb(0x141828), if hot { 22.0 } else { 12.0 })) }
    }
    pub fn glass_pill(p: &Paint, q: R, hot: bool) {
        let (line, fill) = Self::ctl(p, hot);
        let q = r(q.x + 0.5, q.y + 0.5, q.w - 1.0, q.h - 1.0);
        p.round(q, q.h / 2.0, fill);
        p.bevel(&p.slab(q, q.h / 2.0), q, 0.45);
        p.frame(q, q.h / 2.0, line, 1.0);
    }
    pub fn pill_w(text: &str) -> f32 { (text_w(text, Font::Ui, TEXT) + 36.0).ceil() }
    pub fn pill(&mut self, p: &Paint, id: u64, q: R, text: &str, accent: bool) -> Zone {
        let z = self.zone(id, q);
        if accent { p.round(q, q.h / 2.0, if z.hot { lighter(p.accent, 1.12) } else { p.accent }); } else { Self::glass_pill(p, q, z.hot); }
        p.text(r(q.x + 8.0, q.y, q.w - 16.0, q.h), text, if accent { [1.0; 4] } else { p.fg }, TEXT, Font::Ui, Al::Center);
        z
    }
    pub fn switch(&mut self, p: &Paint, id: u64, x: f32, y: f32, on: bool, enabled: bool) -> bool {
        let q = r(x, y, 52.0, 30.0);
        let z = if enabled { self.zone(id, q) } else { Zone::default() };
        let c = self.ease(id ^ 1, on as u8 as f32, 0.26);
        let t = self.spring(id ^ 2, on as u8 as f32 * 100.0, 420.0, 0.62) / 100.0;
        let press = self.ease(id ^ 3, z.held as u8 as f32, 0.14);
        let a = if enabled { 1.0 } else { 0.4 };
        let fade = |c: Col| [c[0], c[1], c[2], c[3] * a];
        let off = if p.dark { white(46.0) } else { alpha([0.0, 0.0, 0.0, 1.0], 40.0) };
        let q = r(x + 1.0, y + 1.0, 50.0, 28.0);
        p.round(q, 14.0, fade(mix(off, p.accent, c)));
        let d = q.h - 6.0;
        let w = d + (4.0 * t * (1.0 - t)).max(0.0) * 9.0 + press * 6.0;
        let (lo, hi) = (q.x + 3.0, q.right() - 3.0 - w);
        let kx = (lo + (hi - lo) * t).clamp(lo - 2.0, hi + 2.0);
        p.round(r(kx, q.y + 4.2, w, d), d / 2.0, fade([0.0, 0.0, 0.0, 45.0 / 255.0]));
        p.round(r(kx, q.y + 3.0, w, d), d / 2.0, fade([1.0; 4]));
        z.click
    }
    pub fn seg_w(opts: &[String]) -> f32 { let c = opts.iter().map(|t| text_w(t, Font::Ui, TEXT)).fold(0.0, f32::max) + 26.0; (c * opts.len() as f32).floor() + 4.0 }
    /// Переключатель с перетекающей каплей. Не влез в ширину max — ячейки уже.
    pub fn seg(&mut self, p: &Paint, id: u64, x: f32, y: f32, max: f32, opts: &[String], now: usize, enabled: bool) -> Option<usize> {
        let full = Self::seg_w(opts).min(max);
        let cell = (full - 4.0) / opts.len() as f32;
        let q = r(x, y, full, 32.0);
        let z = if enabled { self.zone(id, q) } else { Zone::default() };
        let (line, fill) = Self::ctl(p, false);
        let b = r(q.x + 0.5, q.y + 0.5, q.w - 1.0, q.h - 1.0);
        p.round(b, b.h / 2.0, fill);
        p.bevel(&p.slab(b, b.h / 2.0), b, 0.45);
        p.frame(b, b.h / 2.0, line, 1.0);
        let h = b.h - 4.0;
        let at = |i: usize| r(x + 2.0 + i as f32 * cell, y + 2.0, cell, h);
        let under = if z.hot { Some((((self.m.0 - x - 2.0) / cell) as usize).min(opts.len() - 1)) } else { None };
        if let Some(u) = under { if u != now { p.round(at(u), h / 2.0, if p.dark { white(30.0) } else { white(120.0) }); } }
        let words = |c: Col| for (i, t) in opts.iter().enumerate() { let a = at(i); p.text(r(a.x + 3.0, a.y, a.w - 6.0, a.h), t, c, TEXT, Font::Ui, Al::Center); };
        words(p.fg);
        if now < opts.len() {
            let (g0, g1) = (2.0 + now as f32 * cell, 2.0 + (now + 1) as f32 * cell);
            let right = self.springs.get(&(id ^ 5)).is_some_and(|s| g0 > s[2]);
            let (k0, k1) = if right { (260.0, 700.0) } else { (700.0, 260.0) };
            let (mut l, mut rr) = (self.spring(id ^ 5, g0, k0, 0.62).max(2.0), self.spring(id ^ 6, g1, k1, 0.62).min(full - 2.0));
            if rr - l < h { l = l.min(full - 2.0 - h); rr = rr.max(l + h); }
            let w = (rr - l).max(h);
            let st = (w / cell - 1.0).max(0.0);
            let dh = h * (1.0 - 0.22 * st).max(0.72);
            let drop = r(x + l, y + 2.0 + (h - dh) / 2.0, w, dh);
            p.round(drop, dh / 2.0, lighter(p.accent, 1.0 + st.min(1.0) * 0.18));
            p.clip_round(drop, dh / 2.0, || words([1.0; 4]));
        }
        under.filter(|u| z.click && *u != now)
    }
    /// Ползунок: новое значение, пока тянут. Второе — отпустили.
    pub fn slider(&mut self, p: &Paint, id: u64, q: R, v: f32, lo: f32, hi: f32) -> (Option<f32>, bool) {
        let z = self.zone(id, q);
        let was = self.active == id && self.up;
        let mut v = v;
        let mut out = None;
        if self.active == id && (self.down || self.up) {
            let n = lo + ((self.m.0 - q.x - 8.0) / (q.w - 16.0)).clamp(0.0, 1.0) * (hi - lo);
            let n = if hi - lo >= 5.0 { n.round() } else { n };
            if n != v { out = Some(n); v = n; }
        } else if z.hot && self.wheel != 0.0 {
            let step = if hi - lo > 50.0 { 5.0 } else if hi - lo >= 5.0 { 1.0 } else { (hi - lo) / 20.0 };
            v = (v + self.wheel.signum() * step).clamp(lo, hi);
            self.wheel = 0.0;
            out = Some(v);
        }
        let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
        let (x, cy) = (q.x + 8.0 + t * (q.w - 16.0), q.cy());
        p.round(r(q.x, cy - 2.0, q.w, 4.0), 2.0, if p.dark { white(45.0) } else { alpha(rgb(0x141828), 30.0) });
        p.round(r(q.x, cy - 2.0, x - q.x, 4.0), 2.0, p.accent);
        p.dot((x, cy + 0.8), 8.4, [0.0, 0.0, 0.0, 0.18]);
        p.dot((x, cy), 8.0, [1.0; 4]);
        (out, was)
    }
    /// Поле ввода. Some — текст поменяли.
    pub fn edit(&mut self, p: &Paint, id: u64, q: R, now: &str, hint: &str, secret: bool) -> Option<String> {
        let z = self.zone(id, q);
        self.ibeam |= z.hot || z.held;
        let mut e = self.edits.remove(&id).unwrap_or_else(|| { let mut e = Edit::new(now, false); e.secret = secret; e });
        if !e.focus && e.text() != now { e.set(now); }
        if z.hit { self.focus = id; if !e.focus { e.focus(true); } e.click(self.m, false); }
        else if self.active == id && self.down { e.click(self.m, true); }
        if self.focus != id && e.focus { e.focus(false); }
        let was = e.text();
        if self.focus == id {
            if !e.focus { e.focus(true); }
            for k in std::mem::take(&mut self.keys) { e.key(k); }
            for c in std::mem::take(&mut self.chars) { if c == '\r' || c == '\u{1b}' { self.focus = 0; } else { e.char(c); } }
        }
        p.round(q, 10.0, if p.dark { white(24.0) } else { alpha(rgb(0x141828), 14.0) });
        if e.focus { p.frame(r(q.x + 0.5, q.y + 0.5, q.w - 1.0, q.h - 1.0), 10.0, alpha(p.accent, 200.0), 1.0); }
        let mid = hint.is_empty() && q.w < 130.0; // поле числа или цвета: текст по центру, без крестика
        let clear = !was.is_empty() && !secret && q.w > 120.0 && !mid;
        let pad = if mid { ((q.w - text_w(&e.text(), Font::Ui, 13.0)) / 2.0).max(8.0) } else { 10.0 };
        e.paint(p, r(q.x + pad, q.y, q.w - pad * 2.0 + if mid { 3.0 } else { 0.0 } - if clear { 18.0 } else { 0.0 }, q.h), 13.0, hint, p.accent);
        if clear {
            let c = (q.right() - 15.0, q.cy());
            let x = self.zone(id ^ 9, r(c.0 - 10.0, c.1 - 10.0, 20.0, 20.0));
            let col = if x.hot { p.fg } else { p.dim };
            p.line((c.0 - 3.5, c.1 - 3.5), (c.0 + 3.5, c.1 + 3.5), col, 1.4, false);
            p.line((c.0 - 3.5, c.1 + 3.5), (c.0 + 3.5, c.1 - 3.5), col, 1.4, false);
            if x.click { e.set(""); }
        }
        let t = e.text();
        self.edits.insert(id, e);
        (t != was).then_some(t)
    }
    /// Прокручиваемая область: f рисует с переданного места и возвращает, где кончилось.
    pub fn scroll(&mut self, p: &Paint, id: u64, q: R, f: impl FnOnce(&mut Ui, R) -> f32) {
        let inner = self.mem.get(&id).copied().unwrap_or(0.0);
        let max = (inner - q.h).max(0.0);
        let mut to = self.mem.get(&(id ^ 1)).copied().unwrap_or(0.0).min(max);
        if self.wheel != 0.0 && q.has(self.m) && max > 0.0 && (self.active == 0) { to = (to - self.wheel * 90.0).clamp(0.0, max); self.wheel = 0.0; }
        // полоска: тянуть мышью
        let bar = r(q.right() - 6.0, q.y + 4.0, 6.0, q.h - 8.0);
        let (bh, id_bar) = ((q.h / inner.max(1.0) * bar.h).clamp(40.0, bar.h.max(40.0)), id ^ 2);
        if max > 0.0 && self.active == id_bar && self.down { to = ((self.m.1 - bar.y - bh / 2.0) / (bar.h - bh).max(1.0)).clamp(0.0, 1.0) * max; self.jump(id ^ 3, to); }
        self.mem.insert(id ^ 1, to);
        let off = self.ease(id ^ 3, to, 0.2).clamp(0.0, max.max(to));
        self.clip.push(q);
        let top = q.y - off;
        let mut end = top;
        p.crop(q, || end = f(self, r(q.x, top, q.w - 6.0, q.h)));
        self.clip.pop();
        if (end - top - inner).abs() > 0.5 { self.mem.insert(id, end - top); self.live = true; }
        if max > 0.0 {
            let z = self.zone(id_bar, r(bar.x - 3.0, bar.y, 12.0, bar.h));
            p.round(r(bar.x, bar.y + off / max * (bar.h - bh), 6.0, bh), 3.0, alpha(rgb(0x80808c), if z.hot || z.held { 170.0 } else { 110.0 }));
        }
    }
    pub fn scroll_to(&mut self, id: u64, y: f32) { self.mem.insert(id ^ 1, y.max(0.0)); }
    /// Карточка, высота которой известна только после содержимого (берётся с прошлого прохода).
    pub fn card(&mut self, p: &Paint, id: u64, x: f32, y: f32, w: f32, f: impl FnOnce(&mut Ui, R) -> f32) -> f32 {
        let h = self.mem.get(&id).copied().unwrap_or(60.0);
        let q = r(x, y, w, h);
        let hot = self.seen(q).has(self.m) && self.active == 0;
        if self.visible(q) { panel(p, q, hot); }
        let end = f(self, r(x + 16.0, y + 12.0, w - 32.0, 0.0));
        let n = end - y + 14.0;
        if (n - h).abs() > 0.5 { self.mem.insert(id, n); self.live = true; }
        y + n
    }
    /// Строка настроек: слева подпись и пояснение, справа место под элемент шириной cw. Возвращает (место, низ, зона подсказки).
    pub fn row(&mut self, p: &Paint, q: R, text: &str, note: &str, tip: &str, cw: f32, ch: f32) -> (R, f32) {
        let w = q.w - cw - 10.0;
        let a = layout(text, Font::Ui, TEXT, w, true, false);
        let b = if note.is_empty() { None } else { Some(layout(note, Font::Ui, 11.0, w, true, false)) };
        let th = a.h + b.as_ref().map(|b| b.h + 1.0).unwrap_or(0.0);
        let h = th.max(ch);
        if !tip.is_empty() { let i = id(text) ^ id("tip"); let z = self.zone(i, r(q.x, q.y, q.w, h)); self.plain.push(i); self.hint(i, z, tip); }
        let y = q.y + (h - th) / 2.0;
        p.put(&a, q.x, y, p.fg);
        if let Some(b) = b { p.put(&b, q.x, y + a.h + 1.0, p.dim); }
        (r(q.right() - cw, q.y + (h - ch) / 2.0, cw, ch), q.y + h + 10.0)
    }
}
pub const TEXT: f32 = 12.0; // Segoe UI 9 pt
pub fn white(a: f32) -> Col { [1.0, 1.0, 1.0, a / 255.0] }
/// Цвета плиток каталога: заливка (обычная / под мышью) и рамка.
pub fn card_cols(p: &Paint, hot: bool) -> (Col, Col) {
    if p.dark { (white(if hot { 34.0 } else { 20.0 }), white(38.0)) } else { (alpha([1.0; 4], if hot { 238.0 } else { 228.0 }), [1.0; 4]) }
}
pub fn tile_cols(p: &Paint, hot: bool) -> (Col, Col) {
    if p.dark { card_cols(p, hot) } else { (alpha(rgb(0x141828), if hot { 18.0 } else { 10.0 }), alpha(rgb(0x141828), 14.0)) }
}
pub fn panel(p: &Paint, q: R, hot: bool) {
    let (fill, line) = card_cols(p, hot);
    let q = r(q.x + 0.5, q.y + 0.5, q.w - 1.0, q.h - 1.0);
    p.round(q, 20.0, fill);
    p.bevel(&p.slab(q, 20.0), q, 0.8);
    p.frame(q, 20.0, line, 1.0);
}
pub fn tile(p: &Paint, q: R, rad: f32, hot: bool, k: f32) {
    let (fill, line) = tile_cols(p, hot);
    let q = r(q.x + 0.5, q.y + 0.5, q.w - 1.0, q.h - 1.0);
    p.round(q, rad, fill);
    if k > 0.0 { p.bevel(&p.slab(q, rad), q, k); }
    p.frame(q, rad, line, 1.0);
}
