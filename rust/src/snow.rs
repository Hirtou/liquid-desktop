//! Снег, сугробы и гирлянда. Падающий снег — одно окно на все мониторы прямо над столом, клики насквозь;
//! кадр вдвое меньше экрана растягивает система: так DWM читает вчетверо меньше.
use crate::{app::{App, Win}, gpu::{Gpu, Surface}, paint::*, win};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const FPS: f32 = 24.0;
const GROW: f32 = 90.0; // за столько секунд сугроб вырастает целиком
const DOWN: f32 = 2.0;

struct Rng(u64);
impl Default for Rng { fn default() -> Self { Rng(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7) | 1) } }
impl Rng {
    fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 24) as f32 }
    fn range(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.next() }
}
struct Flake { x: f32, y: f32, r: f32, v: f32, sway: f32, freq: f32, ph: f32, alpha: f32, near: bool }
struct Chunk { x: f32, y: f32, vx: f32, vy: f32, r: f32, life: f32, full: f32 }
fn flake(g: &mut Rng, w: f32, h: f32, s: f32, anywhere: bool) -> Flake {
    // три слоя: дальние мелкие и медленные, средние, ближние крупные с ореолом
    let l = g.next();
    let (r, v, alpha, near) = if l < 0.55 { (g.range(0.9, 1.6), g.range(28.0, 48.0), g.range(0.45, 0.65), false) }
        else if l < 0.88 { (g.range(1.6, 2.4), g.range(50.0, 75.0), g.range(0.65, 0.85), false) }
        else { (g.range(2.6, 3.8), g.range(80.0, 115.0), g.range(0.8, 0.95), true) };
    Flake { x: g.range(0.0, w), y: if anywhere { g.range(-h, h) } else { g.range(-40.0, -6.0) * s }, r: r * s, v: v * s, sway: g.range(6.0, 22.0) * s, freq: g.range(0.4, 1.1), ph: g.range(0.0, 6.283), alpha, near }
}

/// Сугроб на виджете.
#[derive(Default)]
pub struct Cap { pub level: f32, pub last: Option<(Instant, (i32, i32))>, acc: f32 }
impl Cap { fn set(&mut self, v: f32) -> bool { let was = (self.level * 10.0).round(); self.level = v; was != (v * 10.0).round() } }

#[derive(Default)]
pub struct Sky { win: Option<(HWND, Surface)>, rect: (i32, i32, i32, i32), scale: f32, flakes: Vec<Flake>, chunks: Vec<Chunk>, rng: Rng, fall: bool, shown: bool, t: f32, last: Option<Instant>, grown: Option<Instant>, pub paused: bool }
impl Sky {
    /// Четыре раза в секунду: идёт ли снег, растут ли сугробы.
    pub fn check(&mut self, app: &mut App, on: bool) {
        self.fall = on && !self.paused && !app.game && !win::FULL.load(std::sync::atomic::Ordering::Relaxed) && open(app);
        if self.grown.is_none_or(|t| t.elapsed().as_secs_f32() >= 1.0) {
            self.grown = Some(Instant::now());
            for w in &mut app.wins {
                let to = if !on { 0.0 } else if app.game || w.covered { continue } else { (w.snow.level + 1.0 / GROW).min(1.0) };
                if to != w.snow.level && w.snow.set(to) { w.dirty = true; }
            }
        }
        if !(self.fall || !self.chunks.is_empty()) { self.hide(); return; }
        let (x0, y0) = (app.mons.iter().map(|m| m.all.left).min().unwrap_or(0), app.mons.iter().map(|m| m.all.top).min().unwrap_or(0));
        let (x1, y1) = (app.mons.iter().map(|m| m.all.right).max().unwrap_or(1), app.mons.iter().map(|m| m.all.bottom).max().unwrap_or(1));
        let r = (x0, y0, x1 - x0, y1 - y0);
        if self.win.is_none() || r != self.rect {
            self.close();
            let k = app.mons.iter().find(|m| m.all.left == 0 && m.all.top == 0).map(|m| m.scale).unwrap_or(1.0);
            let Ok(h) = win::create_over(r.0, r.1, r.2, r.3) else { return };
            let px = |v: i32| (v as f32 / DOWN).ceil() as u32;
            let s = match app.g.surface(Some(h), px(r.2), px(r.3)) { Ok(s) => s, Err(e) => { crate::log::line(&format!("снег: {e}")); unsafe { let _ = DestroyWindow(h); } return; } };
            let _ = app.g.stretch(&s, DOWN);
            let area: f32 = app.mons.iter().map(|m| ((m.all.right - m.all.left) * (m.all.bottom - m.all.top)) as f32).sum();
            let n = ((150.0 * area / (1920.0 * 1080.0)) as usize).min(450); // на один FullHD — 150
            (self.rect, self.scale) = (r, k);
            self.flakes = (0..n).map(|_| flake(&mut self.rng, r.2 as f32, r.3 as f32, k, true)).collect();
            self.win = Some((h, s));
        }
        if !self.shown { self.shown = true; self.last = None; if let Some((h, _)) = &self.win { unsafe { let _ = ShowWindow(*h, SW_SHOWNOACTIVATE); let _ = SetWindowPos(*h, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } } }
    }
    fn hide(&mut self) { if std::mem::take(&mut self.shown) { if let Some((h, _)) = &self.win { unsafe { let _ = ShowWindow(*h, SW_HIDE); } } } }
    /// Убрать окно (сменился экран, сброшена видеокарта).
    pub fn close(&mut self) { self.hide(); if let Some((h, mut s)) = self.win.take() { s.free(); unsafe { let _ = DestroyWindow(h); } } }
    pub fn due(&self) -> Option<Instant> { self.shown.then(|| self.last.map(|l| l + Duration::from_secs_f32(1.0 / FPS)).unwrap_or_else(Instant::now)) }
    pub fn step(&mut self, g: &Gpu) {
        let now = Instant::now();
        if self.due().is_none_or(|d| now < d) { return; }
        let dt = self.last.map(|l| (now - l).as_secs_f32().min(0.1)).unwrap_or(0.0);
        self.last = Some(now);
        self.t += dt;
        let (w, h, s, t) = (self.rect.2 as f32, self.rect.3 as f32, self.scale, self.t);
        let wind = (10.0 + 14.0 * (t * 0.13).sin() + 6.0 * (t * 0.47).sin()) * s; // медленные порывы вбок
        if self.fall {
            for f in &mut self.flakes {
                f.y += f.v * dt;
                f.x += wind * dt * (f.v / (60.0 * s));
                if f.y > h + 10.0 * s || f.x < -40.0 * s || f.x > w + 40.0 * s { *f = flake(&mut self.rng, w, h, s, false); if f.x > w * 0.85 { f.x -= w * 0.3; } }
            }
        }
        for c in &mut self.chunks { c.vy += 950.0 * s * dt; c.vx *= 1.0 - 1.5 * dt; c.x += c.vx * dt; c.y += c.vy * dt; c.life -= dt; }
        self.chunks.retain(|c| c.life > 0.0 && c.y < h + 20.0);
        let Some((_, surf)) = &self.win else { return };
        g.start(&g.d2p, surf);
        let p = Paint::pane(&g.d2p, &g.d2f, true, &crate::skins::Look::plain(), (w, h), 1.0 / DOWN);
        if self.fall {
            for f in &self.flakes {
                let c = (f.x + f.sway * (t * f.freq + f.ph).sin(), f.y);
                if f.near { p.dot(c, f.r * 2.2, [1.0, 1.0, 1.0, f.alpha * 0.16]); }
                p.dot(c, f.r, [1.0, 1.0, 1.0, f.alpha]);
            }
        }
        for c in &self.chunks { p.oval((c.x, c.y), c.r, c.r * 0.9, [1.0, 1.0, 1.0, 0.95 * (c.life / c.full).clamp(0.0, 1.0).sqrt()]); }
        let _ = g.finish(&g.d2p, surf);
    }
}
/// Виден ли стол: окна не закрывают почти все мониторы.
fn open(app: &App) -> bool {
    let (mut all, mut hid) = (0.0f64, 0.0f64);
    let v = if win::FRONT.load(std::sync::atomic::Ordering::Relaxed) { vec![] } else { win::covers() };
    for m in &app.mons {
        let r = m.all;
        all += ((r.right - r.left) as f64) * (r.bottom - r.top) as f64;
        hid += v.iter().map(|q| (q.right.min(r.right) - q.left.max(r.left)).max(0) as f64 * (q.bottom.min(r.bottom) - q.top.max(r.top)).max(0) as f64).fold(0.0, f64::max);
    }
    hid < 0.9 * all
}
/// Виджет тащат — с него сыплется снег, сугроб понемногу тает.
pub fn shed(w: &mut Win, sky: &mut Sky, on: bool) {
    if !on { return; }
    let (now, pos) = (Instant::now(), w.pos);
    let Some((t, was)) = w.snow.last.replace((now, pos)) else { return };
    let dt = (now - t).as_secs_f32();
    if dt > 0.3 { return; }
    let dt = dt.max(1e-3);
    let (dx, dy) = ((pos.0 - was.0) as f32, (pos.1 - was.1) as f32);
    let (dist, lvl) = (dx.hypot(dy) / w.scale, w.snow.level);
    w.snow.acc += dist / 18.0 * lvl.max(0.25);
    let n = w.snow.acc as usize;
    if n == 0 { return; }
    w.snow.acc -= n as f32;
    let (c, r0, g) = (w.card(), 26.0 * w.scale * 0.6, &mut sky.rng);
    let (x, y, wide, s) = (c.left as f32 + r0 - sky.rect.0 as f32, (c.top - sky.rect.1) as f32, ((c.right - c.left) as f32 - 2.0 * r0).max(1.0), w.scale);
    for _ in 0..n.min(40) {
        let life = g.range(0.9, 1.6);
        sky.chunks.push(Chunk { x: x + g.range(0.0, wide), y: y + g.range(-4.0, 3.0) * s, vx: dx / dt * g.range(0.15, 0.45) + g.range(-45.0, 45.0) * s, vy: dy / dt * g.range(0.1, 0.3) + g.range(-110.0, 10.0) * s, r: g.range(1.3, 3.4) * s, life, full: life });
    }
    let extra = sky.chunks.len().saturating_sub(900);
    sky.chunks.drain(..extra);
    if w.snow.set((lvl - dist / 2500.0).max(0.0)) { w.dirty = true; }
}

// ---------- гирлянда ----------
/// Какие лампочки горят сейчас: меняется раз в 0.7 с, у всех виджетов вместе.
pub fn phase() -> u32 { (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0) / 700 % 2) as u32 }
/// Точка контура скруглённого прямоугольника: s — путь от левого края по часовой стрелке.
fn rim(q: R, r: f32, mut s: f32) -> (f32, f32) {
    let (a, w, h) = (std::f32::consts::FRAC_PI_2 * r, q.w - 2.0 * r, q.h - 2.0 * r);
    let arc = |cx: f32, cy: f32, from: f32, s: f32| { let t = from + s / r; (cx + r * t.cos(), cy + r * t.sin()) };
    let pi = std::f32::consts::PI;
    for side in 0..4 {
        if s < a { return match side { 0 => arc(q.x + r, q.y + r, pi, s), 1 => arc(q.right() - r, q.y + r, -pi / 2.0, s), 2 => arc(q.right() - r, q.bottom() - r, 0.0, s), _ => arc(q.x + r, q.bottom() - r, pi / 2.0, s) }; }
        s -= a;
        let l = if side % 2 == 0 { w } else { h };
        if s < l { return match side { 0 => (q.x + r + s, q.y), 1 => (q.right(), q.y + r + s), 2 => (q.right() - r - s, q.bottom()), _ => (q.x, q.bottom() - r - s) }; }
        s -= l;
    }
    (q.x, q.y + r)
}
pub fn lights(p: &Paint, q: R, rad: f32, pal: &[&str; 4]) {
    let len = 2.0 * (q.w + q.h) - 8.0 * rad + std::f32::consts::TAU * rad;
    let n = ((len / 30.0) as u32 / 2 * 2).max(8);
    let ph = phase();
    // у огонька цвет и «горит» зависят только от i % 4 — хватает четырёх кистей на всю гирлянду
    let col: [Col; 4] = std::array::from_fn(|k| crate::skins::rgba(pal[k]));
    let halo: [_; 4] = std::array::from_fn(|k| p.radial_brush((0.0, 0.0), 10.0, &[(0.0, alpha(col[k], if (k as u32 + ph) % 2 == 0 { 150.0 } else { 30.0 })), (1.0, alpha(col[k], 0.0))]));
    for i in 0..n {
        let (c, k) = (rim(q, rad, (i as f32 + 0.5) / n as f32 * len), i as usize % 4);
        let on = (i + ph) % 2 == 0;
        p.halo(&halo[k], c, 10.0);
        p.dot(c, 3.2, if on { lighter(col[k], 1.5) } else { alpha(darker(col[k], 1.7), 170.0) });
        if on { p.dot(c, 1.2, alpha([1.0; 4], 200.0)); }
    }
}
/// Сугроб вдоль верхнего края.
pub fn cap(p: &Paint, q: R, rad: f32, level: f32) {
    let level = (level.min(1.0) * 10.0).round() / 10.0;
    if level <= 0.0 { return; }
    let mut g = Rng((q.w as u64).wrapping_mul(0x9E3779B97F4A7C15) | 1);
    for _ in 0..8 { g.next(); }
    let (x0, x1, top) = (q.x + rad * 0.7, q.right() - rad * 0.7, q.y);
    let ph: [f32; 3] = std::array::from_fn(|_| g.range(0.0, 6.283));
    let fr = [g.range(0.018, 0.03), g.range(0.045, 0.07), g.range(0.11, 0.16)];
    let edge = |x: f32, k: f32| (std::f32::consts::PI * ((x - x0) / (x1 - x0).max(1.0)).clamp(0.0, 1.0)).sin().max(0.0).powf(k);
    let high = |x: f32| 9.0 * level * edge(x, 0.45) * (1.0 + 0.35 * (x * fr[0] + ph[0]).sin() + 0.2 * (x * fr[1] + ph[1]).sin() + 0.1 * (x * fr[2] + ph[2]).sin());
    let hang = |x: f32| 2.2 * (level * 1.5).min(1.0) * edge(x, 0.8) * (1.0 + 0.5 * (x * 0.09 + ph[2]).sin());
    let n = (((x1 - x0) / 4.0) as usize).max(16);
    let xs: Vec<f32> = (0..=n).map(|i| x0 + (x1 - x0) * i as f32 / n as f32).collect();
    let v: Vec<(f32, f32)> = xs.iter().map(|x| (*x, top - high(*x))).chain(xs.iter().rev().map(|x| (*x, top + hang(*x)))).collect();
    let low: Vec<(f32, f32)> = v.iter().map(|a| (a.0, a.1 + 1.6)).collect();
    p.poly(&low, [0.0, 20.0 / 255.0, 40.0 / 255.0, 45.0 / 255.0]);
    let (a, b) = (alpha([1.0; 4], 250.0), [214.0 / 255.0, 228.0 / 255.0, 244.0 / 255.0, 245.0 / 255.0]);
    let grad = [(0.0, a), (1.0, b)];
    p.fill_grad(&p.path(v[0], &[], &v[1..], true), (0.0, top - 9.0), (0.0, top + 3.0), &grad);
    if level > 0.6 { for _ in 0..(((x1 - x0) / 90.0) as usize).max(2) {
        let (x, r) = (g.range(x0 + 20.0, x1 - 20.0), g.range(1.6, 2.6));
        p.oval((x, top + hang(x) + r * 0.6), r, r * 1.15, b);
    } }
}
