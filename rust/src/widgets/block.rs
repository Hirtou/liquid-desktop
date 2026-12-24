//! «Блокбаст» (мод velzevul02): ставь фигуры, взрывай линии.
use super::*;
use crate::paint::*;
use serde_json::{json, Value};
use std::time::Instant;
const K: &str = "mod_block_blast";
const N: usize = 8;
const OVER: f32 = 3.0; // сколько видно итог до новой игры
const PAL: [(u32, u32); 7] = [(0xff7a95, 0xe0245e), (0xffbf5e, 0xf2742d), (0xffe770, 0xeaa800), (0x6af0b4, 0x0f9d68), (0x6fd0ff, 0x1c6fe0), (0xb39bff, 0x6438e0), (0xff86e6, 0xbd22a4)];
const SHAPES: [&str; 33] = ["X", "XX", "X/X", "XXX", "X/X/X", "XXXX", "X/X/X/X", "XXXXX", "X/X/X/X/X", "XX/XX", "XXX/XXX/XXX", "XXX/XXX", "XX/XX/XX", "X./XX", ".X/XX", "XX/X.", "XX/.X",
    "X../X../XXX", "..X/..X/XXX", "XXX/X../X..", "XXX/..X/..X", "X./X./XX", ".X/.X/XX", "XX/X./X.", "XX/.X/.X", "XXX/.X.", ".X./XXX", "X./XX/X.", ".X/XX/.X", ".XX/XX.", "XX./.XX", "X./XX/.X", ".X/XX/X."];
type Cell = (i32, i32);
fn cells(s: usize) -> Vec<Cell> { SHAPES[s].split('/').enumerate().flat_map(|(r, l)| l.char_indices().filter(|c| c.1 == 'X').map(move |(c, _)| (r as i32, c as i32))).collect() }
fn size_of(c: &[Cell]) -> (f32, f32) { (c.iter().map(|c| c.0).max().unwrap_or(0) as f32 + 1.0, c.iter().map(|c| c.1).max().unwrap_or(0) as f32 + 1.0) }
fn weight(s: usize) -> f32 { match cells(s).len() { 1 => 0.5, 2 | 5 => 2.0, 3 | 4 => 3.0, 6 => 1.5, _ => 1.0 } }
fn out(t: f32) -> f32 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3) }
fn back(t: f32) -> f32 { let t = t.clamp(0.0, 1.0) - 1.0; 1.0 + 2.7 * t.powi(3) + 1.7 * t * t }
pub fn uni(a: f32, b: f32) -> f32 { a + (b - a) * rand(1 << 24) as f32 / (1u32 << 24) as f32 }
struct Part { x: f32, y: f32, vx: f32, vy: f32, t0: f32, life: f32, col: usize, size: f32, spin: f32 }
struct Float { s: String, x: f32, y: f32, t0: f32, px: f32, col: Col }
pub struct Block {
    t: Instant, last: f32, begun: bool, grid: [[i8; N]; N], pieces: [Option<(usize, usize)>; 3], spawn: [f32; 3], score: i64, shown: f32, combo: i64, over: Option<f32>,
    pop: Vec<(usize, usize, f32)>, fading: Vec<(usize, usize, usize, f32)>, parts: Vec<Part>, floats: Vec<Float>, shake: (f32, f32), flash: (f32, usize), drag: Option<(usize, (f32, f32), f32)>, ret: Option<(usize, (f32, f32, f32), f32)>,
}
impl Default for Block {
    fn default() -> Self { Block { t: Instant::now(), last: 0.0, begun: false, grid: [[-1; N]; N], pieces: [None; 3], spawn: [0.0; 3], score: 0, shown: 0.0, combo: 0, over: None, pop: vec![], fading: vec![], parts: vec![], floats: vec![], shake: (-9.0, 0.0), flash: (-9.0, 0), drag: None, ret: None } }
}
const CARD: (f32, f32) = (352.0, 534.0);
fn board() -> R { let c = (CARD.0 - 32.0) / N as f32; r(16.0, 68.0, c * N as f32, c * N as f32) }
fn slot(i: usize) -> R { let b = board(); let top = b.bottom() + 12.0; r(b.x + i as f32 * b.w / 3.0, top, b.w / 3.0, CARD.1 - 12.0 - top) }
fn tray() -> f32 { ((slot(0).w + 6.0) / 5.0).min(23.0) }
fn pin() -> R { r(CARD.0 - 46.0, 16.0, 30.0, 30.0) }
fn grow(q: R, x: f32, y: f32) -> R { r(q.x - x, q.y - y, q.w + 2.0 * x, q.h + 2.0 * y) }
/// Кнопка «закрепить» — общая с птичкой.
pub fn draw_pin(p: &Paint, q: R, on: bool, off: Col, ink: Col) {
    p.dot((q.cx(), q.cy()), q.w / 2.0, if on { rgb(0xffc93c) } else { off });
    let c = if on { rgb(0x3a2a00) } else { ink };
    p.put_at(q.cx(), q.cy(), 1.0, if on { 0.0 } else { 35.0 }, || {
        p.line((0.0, 1.0), (0.0, 9.0), c, 2.2, false);
        p.round(r(-5.0, -9.0, 10.0, 6.0), 2.0, c); p.round(r(-3.0, -4.0, 6.0, 6.0), 1.5, c); p.round(r(-6.5, 1.2, 13.0, 2.4), 1.2, c);
    });
}
fn block(p: &Paint, c: (f32, f32), half: f32, col: usize) {
    let s = half * 2.0;
    let q = r(c.0 - half + s / 20.0, c.1 - half + s / 20.0, s * 0.9, s * 0.9);
    let (a, b) = PAL[col];
    p.shade(q, s * 0.24, (q.x, q.y), (q.x, q.bottom()), &[(0.0, rgb(a)), (1.0, rgb(b))]);
    p.frame(q, s * 0.24, alpha([1.0; 4], 80.0), s / 20.0);
    let h = r(q.x + s * 0.08, q.y + s * 0.06, q.w - s * 0.16, q.h * 0.46);
    p.shade(h, s * 0.168, (q.x, q.y), (q.x, q.cy()), &[(0.0, alpha([1.0; 4], 120.0)), (1.0, alpha([1.0; 4], 0.0))]);
}
fn fade(p: &Paint, a: f32, q: R, f: impl FnOnce()) { if a >= 0.999 { f() } else if a > 0.0 { p.clip(None, q, a, None, f) } }
impl Block {
    #[cfg(not(feature = "film"))]
    fn now(&self) -> f32 { self.t.elapsed().as_secs_f32() }
    #[cfg(feature = "film")]
    fn now(&self) -> f32 { crate::film::clock() as f32 }
    fn fits(&self, c: &[Cell], r0: i32, c0: i32) -> bool { c.iter().all(|(r, k)| { let (r, k) = (r0 + r, c0 + k); (0..N as i32).contains(&r) && (0..N as i32).contains(&k) && self.grid[r as usize][k as usize] < 0 }) }
    fn anywhere(&self, s: usize) -> bool { let c = cells(s); (0..N as i32).any(|r| (0..N as i32).any(|k| self.fits(&c, r, k))) }
    fn deal(&mut self) {
        let all: f32 = (0..SHAPES.len()).map(weight).sum();
        let one = || { let mut v = uni(0.0, all); (0..SHAPES.len()).find(|s| { v -= weight(*s); v <= 0.0 }).unwrap_or(0) };
        let mut v = [0; 3];
        for _ in 0..40 { v = [one(), one(), one()]; if v.iter().any(|s| self.anywhere(*s)) { break; } }
        let mut cols: Vec<usize> = (0..PAL.len()).collect();
        let now = self.now();
        for i in 0..3 { let c = cols.swap_remove(rand(cols.len())); self.pieces[i] = Some((v[i], c)); self.spawn[i] = now + i as f32 * 0.09; }
        #[cfg(feature = "film")] // в ролике после чистки всегда одни и те же фигуры: склейка двух съёмок
        { self.pieces = [Some((13, 3)), Some((9, 1)), Some((3, 4))]; }
    }
    fn load(&mut self, st: &mut Store) {
        self.begun = true;
        let ok = (|| {
            let b = st.get(K, "bb")?.clone();
            let g: Vec<i64> = b["g"].as_array()?.iter().filter_map(|v| v.as_i64()).collect();
            if g.len() != N * N || b["p"].as_array()?.len() != 3 { return None; }
            for (i, v) in g.iter().enumerate() { self.grid[i / N][i % N] = (*v).clamp(-1, PAL.len() as i64 - 1) as i8; }
            for i in 0..3 { self.pieces[i] = match &b["p"][i] { Value::Null => None, p => Some((p[0].as_u64().filter(|s| *s < SHAPES.len() as u64)? as usize, p[1].as_u64().filter(|c| *c < PAL.len() as u64)? as usize)) }; }
            self.score = b["s"].as_i64()?;
            self.combo = b["c"].as_i64().unwrap_or(0);
            Some(())
        })();
        if ok.is_none() { self.fresh(); return; }
        self.shown = self.score as f32;
        if self.pieces.iter().all(|p| p.is_none()) { self.deal(); }
        self.check(st, true);
    }
    fn fresh(&mut self) { let t = self.t; *self = Block { t, last: t.elapsed().as_secs_f32(), begun: true, ..Default::default() }; self.deal(); }
    fn save(&self, st: &mut Store) {
        let g: Vec<i8> = self.grid.iter().flatten().copied().collect();
        st.set(K, "bb", json!({ "g": g, "p": self.pieces.map(|p| p.map(|p| [p.0, p.1])), "s": self.score, "c": self.combo }));
        st.save();
    }
    fn best(st: &Store) -> i64 { st.num(K, "best").unwrap_or(0.0) as i64 }
    fn check(&mut self, st: &mut Store, at_once: bool) {
        if self.over.is_some() || !self.pieces.iter().any(|p| p.is_some()) || self.pieces.iter().flatten().any(|p| self.anywhere(p.0)) { return; }
        self.over = Some(self.now() + if at_once { 0.0 } else { 0.7 });
        if self.score > Self::best(st) { st.set(K, "best", self.score.into()); st.save(); }
    }
    fn full(&self, add: &[(usize, usize)]) -> Vec<(usize, usize)> { // клетки заполненных линий; add — если бы стояли ещё и эти
        let on = |r: usize, c: usize| self.grid[r][c] >= 0 || add.contains(&(r, c));
        let mut v = vec![];
        for i in 0..N { if (0..N).all(|c| on(i, c)) { v.extend((0..N).map(|c| (i, c))); } if (0..N).all(|r| on(r, i)) { v.extend((0..N).map(|r| (r, i))); } }
        v
    }
    fn put(&mut self, i: usize, r0: i32, c0: i32, st: &mut Store) {
        let Some((shape, col)) = self.pieces[i].take() else { return };
        let (c, now) = (cells(shape), self.now());
        for (r, k) in &c { let (r, k) = ((r0 + r) as usize, (c0 + k) as usize); self.grid[r][k] = col as i8; self.pop.push((r, k, now)); }
        let mut clear = self.full(&[]);
        let lines = (clear.len() / N) as i64;
        let mut gain = c.len() as i64;
        let b = board();
        let cell = b.w / N as f32;
        if lines > 0 {
            clear.sort(); clear.dedup();
            let (h, w) = size_of(&c);
            let at = (r0 as f32 + h / 2.0, c0 as f32 + w / 2.0);
            for (r, k) in clear {
                let v = self.grid[r][k].max(0) as usize;
                let t0 = now + (r as f32 + 0.5 - at.0).hypot(k as f32 + 0.5 - at.1) * 0.035;
                self.fading.push((r, k, v, t0));
                self.grid[r][k] = -1;
                self.pop.retain(|p| (p.0, p.1) != (r, k));
                for _ in 0..4 {
                    let (a, s) = (uni(0.0, std::f32::consts::TAU), uni(90.0, 300.0));
                    self.parts.push(Part { x: b.x + (k as f32 + 0.5) * cell, y: b.y + (r as f32 + 0.5) * cell, vx: a.cos() * s, vy: a.sin() * s - 60.0, t0, life: uni(0.5, 0.95), col: v, size: uni(3.0, 6.5), spin: uni(-6.0, 6.0) });
                }
            }
            self.combo += 1;
            gain += (10.0 * (lines * lines) as f32 * (1.0 + 0.5 * (self.combo - 1) as f32)) as i64;
            self.shake = (now, (3.0 + 2.0 * lines as f32).min(9.0));
            self.flash = (now, col);
            let (x, y) = (b.cx(), b.y + b.h * 0.4);
            let mut say = |s: String, dy: f32, dt: f32, px: f32, col: Col| self.floats.push(Float { s, x, y: y + dy, t0: now + dt, px, col });
            say(format!("+{gain}"), 0.0, 0.0, if lines < 3 { 30.0 } else { 38.0 }, rgb(PAL[col].0));
            if self.combo > 1 { say(format!("{} ×{}", st.tr("Комбо"), self.combo), -38.0, 0.08, 22.0, rgb(0xffd86b)); }
            if lines >= 3 { say(st.tr("Отлично!"), 40.0, 0.12, 22.0, [1.0; 4]); }
            if self.grid.iter().flatten().all(|v| *v < 0) { gain += 120; say(format!("{} +120", st.tr("Полная очистка!")), 74.0, 0.25, 20.0, rgb(0x6af0b4)); }
        } else { self.combo = 0; }
        self.score += gain;
        if self.score > Self::best(st) { st.set(K, "best", self.score.into()); }
        if self.pieces.iter().all(|p| p.is_none()) { self.deal(); }
        self.check(st, false);
        self.save(st);
    }
    fn held(&self) -> Option<(f32, f32, f32)> { // левый верх поднятой фигуры и её масштаб
        let (i, at, t0) = self.drag?;
        let (h, w) = size_of(&cells(self.pieces[i]?.0));
        let cell = board().w / N as f32;
        let k = tray() / cell + (1.0 - tray() / cell) * out((self.now() - t0) / 0.14);
        Some((at.0 - w * cell * k / 2.0, at.1 - h * cell * k - 16.0 * k, k))
    }
    fn target(&self) -> Option<(i32, i32)> {
        let c = cells(self.pieces[self.drag?.0]?.0);
        let (x, y, _) = self.held()?;
        let (b, cell) = (board(), board().w / N as f32);
        let (cc, cr) = ((x - b.x) / cell, (y - b.y) / cell);
        let (mut best, mut bd) = (None, 1.25);
        for r in cr.floor() as i32 - 1..cr.floor() as i32 + 3 { for k in cc.floor() as i32 - 1..cc.floor() as i32 + 3 {
            let d = (r as f32 - cr).powi(2) + (k as f32 - cc).powi(2);
            if d < bd && self.fits(&c, r, k) { best = Some((r, k)); bd = d; }
        } }
        best
    }
    fn moving(&self, now: f32) -> bool {
        self.drag.is_some() || self.ret.is_some() || !self.fading.is_empty() || !self.parts.is_empty() || !self.floats.is_empty() || (self.score as f32 - self.shown).abs() > 0.5 || now - self.shake.0 < 0.5 || now - self.flash.0 < 0.5
            || self.over.is_some_and(|t| now < t + 0.6) || self.spawn.iter().any(|s| now < s + 0.45) || self.pop.iter().any(|p| now - p.2 < 0.3)
    }
    fn piece(&self, p: &Paint, c: &[Cell], col: usize, x: f32, y: f32, cell: f32, a: f32) {
        let (h, w) = size_of(c);
        fade(p, a, r(x - 4.0, y - 4.0, w * cell + 8.0, h * cell + 8.0), || for (r, k) in c { block(p, (x + (*k as f32 + 0.5) * cell, y + (*r as f32 + 0.5) * cell), cell / 2.0, col); });
    }
}
impl Widget for Block {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Блокбаст" }
    fn about(&self) -> &'static str { "Головоломка: ставь фигуры и взрывай линии" }
    fn size(&self, _: &Store) -> (f32, f32) { grid(2, 3) }
    fn every(&self, _: &Store) -> Duration { Duration::from_millis(if !self.begun || self.moving(self.now()) { 16 } else if self.over.is_some() { 100 } else { 3_600_000 }) }
    fn tick(&mut self, st: &mut Store) -> bool {
        if !self.begun { self.load(st); }
        let now = self.now();
        let dt = (now - self.last).clamp(0.001, 0.05);
        self.last = now;
        if self.over.is_some_and(|t| now > t + OVER) { self.fresh(); self.save(st); return true; }
        self.shown += (self.score as f32 - self.shown) * 0.22;
        if (self.score as f32 - self.shown).abs() < 0.6 { self.shown = self.score as f32; }
        self.fading.retain(|f| now - f.3 < 0.5);
        self.parts.retain(|q| now - q.t0 < q.life);
        for q in self.parts.iter_mut().filter(|q| now >= q.t0) { q.x += q.vx * dt; q.y += q.vy * dt; q.vy += 760.0 * dt; q.vx *= 0.985; }
        self.floats.retain(|f| now - f.t0 < 1.1);
        self.pop.retain(|q| now - q.2 < 0.3);
        if self.ret.is_some_and(|q| now - q.2 > 0.2) { self.ret = None; }
        true
    }
    fn click(&mut self, at: (f32, f32), st: &mut Store) -> Hit {
        let now = self.now();
        if grow(pin(), 4.0, 4.0).has(at) { let on = st.flag(K, "locked", false); st.set(K, "locked", (!on).into()); st.save(); return Hit::Used; }
        if let Some(t) = self.over { if now > t + 0.4 { self.fresh(); self.save(st); } return Hit::Used; }
        for i in 0..3 { if self.pieces[i].is_some() && now >= self.spawn[i] + 0.2 && grow(slot(i), 2.0, 6.0).has(at) { self.drag = Some((i, at, now)); return Hit::Grab; } }
        if st.flag(K, "locked", false) { Hit::Used } else { Hit::No }
    }
    fn grab(&mut self, at: (f32, f32), st: &mut Store, end: bool) {
        if let Some(d) = &mut self.drag { d.1 = at; }
        if !end { return; }
        let (to, from) = (self.target(), self.held());
        let Some(d) = self.drag.take() else { return };
        match to { Some((r, c)) => self.put(d.0, r, c, st), None => self.ret = from.map(|f| (d.0, f, self.now())) }
    }
    fn menu(&self, st: &Store) -> Vec<Menu> { vec![item(st.tr(if st.flag(K, "locked", false) { "Открепить" } else { "Закрепить" }), false, 1), item(st.tr("Новая игра"), false, 2)] }
    fn command(&mut self, id: u32, st: &mut Store) { if id == 1 { let on = st.flag(K, "locked", false); st.set(K, "locked", (!on).into()); st.save(); } else { self.fresh(); self.save(st); } }
    fn jelly(&self) -> bool { self.drag.is_none() && self.ret.is_none() }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (now, b) = (self.now(), board());
        let cell = b.w / N as f32;
        let w = p.card.w;
        p.text(r(18.0, 12.0, 150.0, 14.0), &st.tr("Блокбаст").to_uppercase(), p.dim, 11.0, Font::Semi, Al::Left);
        p.text(r(18.0, 24.0, 190.0, 38.0), &format!("{}", self.shown.round() as i64), p.fg, 32.0, Font::Num, Al::Left);
        p.text(r(w - 206.0, 12.0, 150.0, 14.0), &st.tr("Рекорд").to_uppercase(), p.dim, 11.0, Font::Semi, Al::Right);
        p.text(r(w - 206.0, 28.0, 150.0, 28.0), &Self::best(st).max(self.score).to_string(), rgb(0xffc93c), 22.0, Font::Num, Al::Right);
        draw_pin(p, pin(), st.flag(K, "locked", false), p.track, p.dim);
        let s = now - self.shake.0;
        let sh = if s < 0.45 { (s * 70.0).sin() * self.shake.1 * (1.0 - s / 0.45).powi(2) } else { 0.0 };
        let ghost = self.target().and_then(|t| { let (s, col) = self.pieces[self.drag?.0]?; Some((cells(s).iter().map(|c| ((t.0 + c.0) as usize, (t.1 + c.1) as usize)).collect::<Vec<_>>(), col)) });
        let hot = ghost.as_ref().map(|g| self.full(&g.0)).unwrap_or_default();
        let over = self.over.map(|t| ((now - t) / 0.5).clamp(0.0, 1.0)).unwrap_or(0.0);
        let mid = |r: usize, c: usize| (b.x + (c as f32 + 0.5) * cell, b.y + (r as f32 + 0.5) * cell);
        p.put_at(sh, -sh * 0.4, 1.0, 0.0, || {
            p.round(grow(b, 5.0, 5.0), 16.0, alpha(p.fg, 16.0));
            for r0 in 0..N { for c in 0..N { p.round(r(b.x + c as f32 * cell + 2.0, b.y + r0 as f32 * cell + 2.0, cell - 4.0, cell - 4.0), cell * 0.2, p.track); } }
            fade(p, 1.0 - 0.55 * over, grow(b, 5.0, 5.0), || for r0 in 0..N { for c in 0..N {
                let v = self.grid[r0][c];
                if v < 0 { continue; }
                let is_hot = hot.contains(&(r0, c));
                let mut k = self.pop.iter().find(|q| (q.0, q.1) == (r0, c)).map(|q| 0.78 + 0.22 * back((now - q.2) / 0.28)).unwrap_or(1.0);
                if is_hot { k = 1.0 + 0.04 * (now * 14.0).sin(); }
                let (m, h) = (mid(r0, c), cell / 2.0 * k);
                block(p, m, h, v as usize);
                if is_hot { p.round(r(m.0 - h + 2.0, m.1 - h + 2.0, h * 2.0 - 4.0, h * 2.0 - 4.0), cell * 0.2, alpha([1.0; 4], 255.0 * (0.35 + 0.15 * (now * 14.0).sin()))); }
            } });
            if let Some((g, col)) = &ghost { fade(p, 0.5, b, || for (r0, c) in g { block(p, mid(*r0, *c), cell / 2.0, *col); }); }
            for (r0, c, v, t0) in &self.fading {
                let (a, m) = ((now - t0) / 0.4, mid(*r0, *c));
                if a < 0.0 { block(p, m, cell / 2.0, *v); continue; }
                if a >= 1.0 { continue; }
                let k = (1.0 + 0.25 * ((a * 2.2).min(1.0) * std::f32::consts::PI).sin()) * (1.0 - out(a).powf(1.4) * 0.98);
                let h = cell / 2.0 * k;
                p.put_at(m.0, m.1, 1.0, a * 120.0, || {
                    fade(p, 1.0 - a * 0.7, r(-h, -h, h * 2.0, h * 2.0), || block(p, (0.0, 0.0), h, *v));
                    p.round(r(-h + 2.0, -h + 2.0, (h * 2.0 - 4.0).max(0.0), (h * 2.0 - 4.0).max(0.0)), cell * 0.2, alpha([1.0; 4], 255.0 * (0.9 - a * 1.6).max(0.0)));
                });
            }
        });
        for q in &self.parts {
            let a = (now - q.t0) / q.life;
            if !(0.0..1.0).contains(&a) { continue; }
            let s = q.size * (1.0 - 0.5 * a);
            p.put_at(q.x + sh, q.y, 1.0, a * q.spin * 60.0, || p.round(r(-s, -s, s * 2.0, s * 2.0), s * 0.4, alpha(rgb(PAL[q.col].0), 255.0 * (1.0 - a * a))));
        }
        let f = now - self.flash.0;
        if f < 0.4 { p.round(grow(b, 5.0, 5.0), 16.0, alpha(rgb(PAL[self.flash.1].0), 255.0 * 0.22 * (1.0 - f / 0.4))); }
        let tc = tray();
        for i in 0..3 {
            let Some((s, col)) = self.pieces[i] else { continue };
            if self.drag.is_some_and(|d| d.0 == i) || now < self.spawn[i] { continue; }
            let c = cells(s);
            let (h, w) = size_of(&c);
            let q = slot(i);
            let place = |k: f32| (q.cx() - w * tc * k / 2.0, q.cy() - h * tc * k / 2.0);
            if let Some((_, from, t0)) = self.ret.filter(|x| x.0 == i) {
                let (a, to, big) = (out((now - t0) / 0.2), place(1.0), cell * from.2);
                self.piece(p, &c, col, from.0 + (to.0 - from.0) * a, from.1 + (to.1 - from.1) * a, big + (tc - big) * a, 1.0);
                continue;
            }
            let k = back((now - self.spawn[i]) / 0.4).max(0.01);
            let to = place(k);
            self.piece(p, &c, col, to.0, to.1 + (1.0 - k.min(1.0)) * 40.0, tc * k, (k * 1.4).min(1.0));
        }
        if let (Some(d), Some((x, y, k))) = (self.drag, self.held()) { if let Some((s, col)) = self.pieces[d.0] { self.piece(p, &cells(s), col, x, y, cell * k, 1.0); } }
        for f in &self.floats {
            let a = now - f.t0;
            if !(0.0..1.0).contains(&a) { continue; }
            let (al, k) = (((1.0 - a) * 2.2).min(1.0), if a < 0.33 { 1.0 + 0.35 * ((a * 3.0).min(1.0) * std::f32::consts::PI).sin() } else { 1.0 });
            p.put_at(f.x + sh, f.y - 46.0 * out(a), k, 0.0, || {
                p.text(r(-150.0, -22.0, 300.0, 44.0), &f.s, [0.0, 0.0, 0.0, al * 90.0 / 255.0], f.px, Font::Num, Al::Center);
                p.text(r(-150.0, -23.5, 300.0, 44.0), &f.s, alpha(f.col, 255.0 * al), f.px, Font::Num, Al::Center);
            });
        }
        if over > 0.0 {
            let q = r(b.cx() - 110.0, b.cy() - 64.0, 220.0, 128.0);
            p.clip(None, q, over, None, || {
                let best = Self::best(st);
                p.round(q, 22.0, alpha(rgb(0x0f1016), 240.0));
                p.text(r(q.x, q.y + 12.0, q.w, 24.0), &st.tr("Вы проиграли!"), [1.0; 4], 18.0, Font::Semi, Al::Center);
                p.text(r(q.x, q.y + 38.0, q.w, 40.0), &self.score.to_string(), rgb(0xffc93c), 34.0, Font::Num, Al::Center);
                let t = if self.score >= best && self.score > 0 { st.tr("Новый рекорд!") } else { format!("{}: {best}", st.tr("Рекорд")) };
                p.text(r(q.x, q.y + 80.0, q.w, 16.0), &t, alpha([1.0; 4], 150.0), 12.0, Font::Ui, Al::Center);
                p.text(r(q.x, q.y + 100.0, q.w, 18.0), &st.tr("Новая игра сейчас начнётся…"), [1.0; 4], 12.0, Font::Semi, Al::Center);
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lines() {
        let mut g = Block::default();
        for c in 0..7 { g.grid[3][c] = 1; }
        assert!(g.full(&[]).is_empty());
        assert_eq!(g.full(&[(3, 7)]).len(), 8);
        assert!(!g.fits(&cells(1), 3, 6) && g.fits(&cells(0), 3, 7));
        g.deal();
        assert!(g.pieces.iter().all(|p| p.is_some()));
    }
}
