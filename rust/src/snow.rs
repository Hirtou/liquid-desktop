//! Живой снег: ветер с порывами и завихрениями, снежинки падают на виджеты и на низ экрана и там остаются,
//! мышь гонит воздух и сметает сугробы. Окно одно на все мониторы, прямо над столом, клики насквозь; рисует видеокарта.
//! И гирлянда.
use crate::{app::{App, Win}, gpu::{Gpu, Surface}, paint::*, win};
use std::time::{Duration, Instant};
use windows::core::{s, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const FPS: f32 = 60.0;
/// Такт экрана: отдельный поток ждёт вывода кадра и будит программу. Таймер Windows ходит неровно — снег от него дёргался.
mod beat {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
    use windows::Win32::{Foundation::*, Graphics::Dwm::DwmFlush, System::Threading::GetCurrentThreadId, UI::WindowsAndMessaging::{PostThreadMessageW, WM_NULL}};
    static ON: AtomicBool = AtomicBool::new(false);
    pub static FAST: AtomicBool = AtomicBool::new(false); // сгребают снег — каждый кадр экрана
    static AT: AtomicU64 = AtomicU64::new(0); // когда был последний кадр, мкс
    static ONCE: std::sync::OnceLock<(std::thread::Thread, std::time::Instant)> = std::sync::OnceLock::new();
    /// Сколько длится кадр экрана, мкс.
    fn period() -> f32 {
        use windows::Win32::{Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO}, System::Performance::QueryPerformanceFrequency};
        let mut i = DWM_TIMING_INFO { cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
        let mut f = 0i64;
        unsafe { if DwmGetCompositionTimingInfo(HWND::default(), &mut i).is_err() || QueryPerformanceFrequency(&mut f).is_err() { return 16_667.0; } }
        let (p, f) = (i.qpcRefreshPeriod as f32, f as f32);
        (p / f * 1e6).clamp(2_000.0, 40_000.0)
    }
    pub fn run(on: bool) {
        if ON.swap(on, Relaxed) == on { return; }
        if !on { return; }
        let t = ONCE.get_or_init(|| {
            let (main, zero) = (unsafe { GetCurrentThreadId() }, std::time::Instant::now());
            let h = std::thread::spawn(move || { let (mut seen, mut one) = (0, period()); loop {
                if !ON.load(Relaxed) { std::thread::park(); continue; }
                if unsafe { DwmFlush() }.is_err() { std::thread::sleep(std::time::Duration::from_millis(16)); }
                let now = zero.elapsed().as_micros() as u64 + 1;
                // быстрый экран — через ровное число кадров, ближе к 60: 180 Гц — каждый третий. Иначе шаг скачет 11–17 мс
                if now > seen + 1_000_000 { seen = now; one = period(); }
                if now - AT.load(Relaxed) < ((if FAST.load(Relaxed) { 6_000.0 } else { 15_000.0 } / one).round().max(1.0) * one - one / 2.0) as u64 { continue; }
                AT.store(now, Relaxed);
                unsafe { let _ = PostThreadMessageW(main, WM_NULL, WPARAM(0), LPARAM(0)); }
            } });
            (h.thread().clone(), zero)
        });
        t.0.unpark();
    }
    pub fn at() -> u64 { AT.load(Relaxed) }
}
const LEAD: f32 = 0.032;   // через сколько секунд наш кадр виден на экране
const DOWN: f32 = 1.0;     // во сколько раз кадр меньше экрана
const PER_HD: f32 = 340.0; // снежинок на один FullHD
const HAND: f32 = 0.5;     // размер «руки» курсора: 1 — широкая, как было
const CELL: f32 = 3.0;     // шаг сугроба на виджете
const TOP: f32 = 15.0;     // выше сугроб на виджете не бывает (поле окна — 18)
const PAD: f32 = 5.0;      // отступ сугроба от бока карточки
const ROUND: f32 = 26.0;   // угол карточки
const GROUND: f32 = 26.0;  // и внизу экрана
const FLAKE: f32 = 26.0;   // сколько снега (точек²) приносит снежинка
const GRAINS: usize = 4500; // крупинок в воздухе
const MAX: usize = 5000;   // прямоугольников в кадре

struct Rng(u64);
impl Default for Rng { fn default() -> Self { Rng(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7) | 1) } }
impl Rng {
    fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 24) as f32 }
    fn range(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.next() }
}

// ---------- снежинки ----------
#[derive(Clone, Copy, PartialEq)]
enum Kind { Far, Mid, Crystal, Blur, Powder }
#[derive(Clone, Copy)]
struct Bit { kind: Kind, x: f32, y: f32, vx: f32, vy: f32, r: f32, fall: f32, lag: f32, ph: f32, beat: f32, sway: f32, rot: f32, spin: f32, alpha: f32, life: f32, sum: f32, hop: f32, grip: f32, from: usize, age: f32, on: bool }
fn flake(g: &mut Rng, w: f32, h: f32, s: f32, anywhere: bool) -> Bit {
    let l = g.next();
    let (kind, r, fall, alpha, lag) = if l < 0.42 { (Kind::Far, g.range(0.9, 1.6), g.range(26.0, 42.0), g.range(0.4, 0.62), 0.4) }
        else if l < 0.84 { (Kind::Mid, g.range(1.7, 2.9), g.range(46.0, 68.0), g.range(0.7, 0.92), 0.28) }
        else if l < 0.97 { (Kind::Crystal, g.range(4.2, 7.0), g.range(52.0, 80.0), g.range(0.8, 1.0), 0.33) }
        else { (Kind::Blur, g.range(9.0, 15.0), g.range(105.0, 140.0), g.range(0.10, 0.17), 0.5) };
    Bit { kind, x: g.range(-0.08 * w, 1.08 * w), y: if anywhere { g.range(-0.1 * h, h * 0.95) } else { g.range(-60.0, -16.0) * s }, vx: 0.0, vy: fall * s, r: r * s, fall: fall * s, lag, ph: g.range(0.0, 6.283), beat: g.range(1.0, 2.6),
        sway: g.range(8.0, 26.0) * s, rot: g.range(0.0, 6.283), spin: g.range(-0.9, 0.9), alpha, life: f32::MAX, sum: FLAKE, hop: 0.0, grip: 1.0, from: usize::MAX, age: 9.0, on: true }
}
/// Крупинка: sum — сколько снега (точек²) в ней. Размер, вес, парусность, прыгучесть и сцепление у каждой свои.
fn powder(g: &mut Rng, at: (f32, f32), v: (f32, f32), sum: f32, s: f32) -> Bit {
    let m = g.next(); // 0 — пушинка, 1 — плотный комочек
    Bit { kind: Kind::Powder, x: at.0, y: at.1, vx: v.0, vy: v.1, r: (sum / 3.1).sqrt().clamp(0.7, 5.5) * g.range(0.9, 1.15) * s, fall: (150.0 + 330.0 * m + 9.0 * sum.min(40.0)) * s, lag: 0.3 + 0.4 * m + (sum * 0.02).min(0.8), ph: g.range(0.0, 6.283), beat: g.range(2.0, 6.0), sway: 22.0 * (1.0 - m) * s,
        rot: g.range(0.0, 6.283), spin: g.range(-2.0, 2.0), alpha: g.range(0.85, 1.0), life: g.range(14.0, 20.0), sum: sum / LOOSE, hop: 0.05 + 0.3 * m * g.next(), grip: g.range(0.35, 1.0), from: usize::MAX, age: 0.0, on: true }
}
/// Во сколько раз крупинки рисуются просторнее, чем снег лежал: с наплывом на стекло, наложением и таянием видно ровно столько, сколько сняли.
const LOOSE: f32 = 2.6;
const BORN: f32 = 0.09; // за сколько секунд крупинка вырастает из сугроба
fn smooth(k: f32) -> f32 { let k = k.clamp(0.0, 1.0); k * k * (3.0 - 2.0 * k) }
/// Проявляется, живёт, мягко тает.
fn soft_life(b: &Bit) -> f32 { smooth(b.age / BORN) * smooth(b.life / 0.55) }
/// Крупинка, сбитая курсором с виджета: летит вслед за ним и сразу падает, а не висит.
fn shed_bit(g: &mut Rng, at: (f32, f32), v: (f32, f32), speed: f32, one: f32, s: f32, own: usize, front: bool) -> Bit {
    let f = if g.next() < 0.7 { g.range(0.55, 0.9) } else { g.range(0.2, 0.6) };
    let up = g.range(0.0, 0.16) * speed.min(1200.0 * s) + g.range(0.0, 30.0) * s;
    let v = (v.0 * f + g.range(-30.0, 30.0) * s, v.1 * f - up);
    let mut b = powder(g, at, v, one, s);
    b.lag = g.range(0.16, 0.3);
    b.life = g.range(1.3, 2.4);
    if front || g.next() < 0.85 { b.from = own; }
    b
}
/// Разбить снятый снег на крупинки случайного размера. Рыхлый снег в воздухе занимает больше места — летит с запасом.
fn crumble(g: &mut Rng, mut sum: f32, mut f: impl FnMut(&mut Rng, f32)) {
    sum *= LOOSE;
    while sum > 0.0 { let one = if g.next() < 0.13 { g.range(18.0, 60.0) } else { 1.6 + 9.0 * g.next().powi(3) }; if sum < one && g.next() > sum / one { return; } sum -= one; f(g, one); }
}
/// Соседние крупинки держатся вместе: летят с общей скоростью, стягиваются в комья, но друг в друга не влезают.
#[derive(Default)]
struct Pack { cells: Vec<[f32; 5]>, used: Vec<u32>, wide: usize }
impl Pack {
    fn step(&mut self, v: &mut [Bit], size: (f32, f32), s: f32, dt: f32) {
        let cell = 13.0 * s;
        let (w, h) = ((size.0 / cell) as usize + 1, (size.1 / cell) as usize + 1);
        if self.wide != w || self.cells.len() != w * h { self.cells = vec![[0.0; 5]; w * h]; self.wide = w; self.used.clear(); }
        for i in self.used.drain(..) { self.cells[i as usize] = [0.0; 5]; }
        let at = |b: &Bit| { let (x, y) = (b.x / cell, b.y / cell); if x >= 0.0 && y >= 0.0 && (x as usize) < w && (y as usize) < h { Some(y as usize * w + x as usize) } else { None } };
        for b in v.iter() {
            let Some(i) = at(b) else { continue };
            let c = &mut self.cells[i];
            if c[0] == 0.0 { self.used.push(i as u32); }
            for (c, q) in c.iter_mut().zip([1.0, b.x, b.y, b.vx, b.vy]) { *c += q * b.sum; }
        }
        for b in v {
            let Some(c) = at(b).map(|i| self.cells[i]) else { continue };
            if c[0] < b.sum * 1.5 { continue; }
            let k = 1.0 / c[0];
            let full = c[0] / (13.0 * 13.0); // какая доля клетки занята снегом
            let glue = (3.5 * dt).min(1.0);
            b.vx += (c[3] * k - b.vx) * glue;
            b.vy += (c[4] * k - b.vy) * glue;
            let pull = if full > 0.4 { -((full - 0.4) * 60.0).min(40.0) } else { 9.0 };
            b.vx += (c[1] * k - b.x) * pull * dt;
            b.vy += (c[2] * k - b.y) * pull * dt;
        }
    }
}
/// Комок воздуха: его гонит мышь или виджет, который тащат.
struct Puff { x: f32, y: f32, vx: f32, vy: f32, r: f32, turn: f32, life: f32 }

/// Струя под днищем виджета: снег гонят снизу вверх, он упирается и расходится влево и вправо от курсора.
#[derive(Default, Clone, Copy)]
struct Jet { x: f32, y: f32, l: f32, r: f32, own: usize, power: f32 }
impl Jet {
    /// Куда и как быстро тянет вбок в точке x; side — куда деваться тому, кто ровно посередине.
    fn pull(&self, x: f32, side: f32, s: f32) -> f32 {
        let d = x - self.x;
        let side = if d.abs() < 1.5 * s { side } else { d.signum() };
        side * self.power * 0.8 * (0.4 + 0.6 * (d.abs() / (18.0 * s)).min(1.0)) / (1.0 + (d / (170.0 * s)).powi(2))
    }
    /// Насколько точка в струе: у днища — 1, ниже — слабее.
    fn grip(&self, x: f32, y: f32, s: f32) -> f32 {
        if self.power < 25.0 * s || x < self.l || x > self.r || y < self.y - 6.0 * s { return 0.0; }
        (1.0 - (y - self.y).max(0.0) / (46.0 * s)).max(0.0)
    }
}
const SWIRL: [(f32, f32, f32, f32); 3] = [(0.0031, 0.0046, 0.33, 20.0), (-0.0094, 0.0071, 0.61, 12.0), (0.019, 0.023, 1.07, 6.0)];
/// Фаза волны в момент t. Время копится сутками: в f32 шаг кадра на большом числе пропадает, поэтому оно f64.
fn wave(w: f64, t: f64) -> f32 { (w * t).rem_euclid(std::f64::consts::TAU) as f32 }
struct Air { wind: f32, ph: [f32; 3], s: f32 }
impl Air {
    /// Скорость воздуха в точке: ветер, завихрения (без сжатия — снег не слипается в кучи) и комки.
    fn at(&self, x: f32, y: f32, puffs: &[Puff]) -> (f32, f32) {
        let (mut u, mut v) = (self.wind, 0.0);
        for ((kx, ky, _, a), ph) in SWIRL.into_iter().zip(self.ph) {
            let c = ((kx * x + ky * y) / self.s + ph).cos() * a * self.s / kx.hypot(ky);
            u += c * ky; v -= c * kx;
        }
        for p in puffs {
            let (dx, dy) = (x - p.x, y - p.y);
            let q = 1.0 - (dx * dx + dy * dy) / (p.r * p.r);
            if q > 0.0 { let q = q * q * p.life.min(1.0); u += (p.vx - dy / p.r * p.turn) * q; v += (p.vy + dx / p.r * p.turn) * q; }
        }
        (u, v)
    }
}

// ---------- сугробы ----------
/// Ссыпать слишком крутые места к соседям.
fn settle(h: &mut [f32], steep: f32) {
    for i in 1..h.len() { let d = h[i - 1] - h[i]; if d.abs() > steep { let m = (d - steep.copysign(d)) * 0.3; h[i - 1] -= m; h[i] += m; } }
}
/// Крупинка коснулась снега: подпрыгнуть или скатиться по склону. false — легла.
fn rolls(b: &mut Bit, h: &[f32], i: usize, y: f32) -> bool {
    if b.kind != Kind::Powder || b.life < 1.0 { return false; }
    if b.vy * b.hop > 22.0 { b.vy *= -b.hop; b.vx *= 0.75; b.y = y - 0.5; return true; }
    let slope = (h[i.saturating_sub(1)] - h[(i + 1).min(h.len() - 1)]) / (2.0 * CELL); // > 0 — вниз вправо
    b.vx = b.vx * (1.0 - 0.25 * b.grip) + slope * 60.0;
    if slope.abs() < 0.45 * b.grip && b.vx.abs() < 30.0 { return false; }
    b.vy = 0.0; b.y = y - 0.5;
    b.life -= 0.02;
    true
}
/// Положить снег горкой; у предела почти не прибавляется.
fn drop_on(h: &mut [f32], lim: impl Fn(usize) -> f32, i: usize, sum: f32) {
    const K: [f32; 9] = [0.03, 0.07, 0.12, 0.17, 0.22, 0.17, 0.12, 0.07, 0.03];
    for (n, k) in K.iter().enumerate() {
        let Some(j) = (i + n).checked_sub(4).filter(|j| *j < h.len()) else { continue };
        h[j] += k * sum * (1.0 - h[j] / lim(j).max(0.1)).clamp(0.0, 1.0);
    }
}
/// Положить крупинку целиком: ничего не пропадает.
fn pile(h: &mut [f32], i: usize, sum: f32) {
    let n = h.len() as i32 - 1;
    for (d, k) in [(-2, 0.1), (-1, 0.22), (0, 0.36), (1, 0.22), (2, 0.1)] { h[(i as i32 + d).clamp(0, n) as usize] += k * sum; }
}
/// Сугроб на виджете.
#[derive(Default)]
pub struct Cap { h: Vec<f32>, shown: Vec<f32>, drawn: f64, hot: f64, touched: bool, pub lag: f32, lim: Vec<f32>, low: Vec<f32>, room: f32, pub last: Option<(Instant, (i32, i32))>, acc: f32 }
impl Cap {
    fn fit(&mut self, wide: f32, g: &mut Rng) {
        let n = ((wide / CELL) as usize).max(8);
        if self.h.len() == n { return; }
        let o = std::mem::take(&mut self.h);
        self.h = (0..n).map(|i| if o.is_empty() { -1.0 } else { o[i * o.len() / n] }).collect();
        // форма случайная: у каждого виджета и каждый раз своя — несколько горбов разной ширины и своя макушка
        let hills: Vec<(f32, f32, f32)> = (0..2 + (g.next() * 4.0) as usize).map(|_| (g.next(), g.range(0.05, 0.22), g.range(0.25, 0.6))).collect();
        let (base, skew, rough) = (g.range(0.5, 0.75), g.range(0.0, 6.283), (g.range(0.04, 0.09), g.range(0.0, 6.283)));
        self.lim = (0..n).map(|i| {
            let x = (i as f32 + 0.5) / n as f32;
            // к краям сходит на нет плавно, у каждого края по-своему
            let (l, rt) = ((i as f32 + 0.5) * CELL, (n as f32 - i as f32 - 0.5) * CELL);
            let side = |d: f32, w: f32| { let k = (d / w).min(1.0); (k * (2.0 - k)).powf(0.7) };
            let edge = side(l, 30.0 + 14.0 * skew.sin()) * side(rt, 30.0 + 14.0 * skew.cos());
            let v = base + hills.iter().map(|(c, w, k)| k * (-((x - c) / w).powi(2)).exp()).sum::<f32>() + 0.05 * (i as f32 * CELL * rough.0 + rough.1).sin();
            TOP * edge * v.min(1.0)
        }).collect();
        for (h, l) in self.h.iter_mut().zip(&self.lim) { if *h < 0.0 { *h = l * 0.55; } } // при запуске снег уже лежит
        // угол карточки скруглён: снег лежит по нему, а не висит над ним
        self.low = (0..n).map(|i| {
            let d = PAD + (i as f32 + 0.5).min(n as f32 - i as f32 - 0.5) * CELL;
            if d < ROUND { ROUND - (ROUND * ROUND - (ROUND - d).powi(2)).sqrt() } else { 0.0 }
        }).collect();
    }
    fn land(&mut self, i: usize, sum: f32) { let (l, m) = (&self.lim, self.room); drop_on(&mut self.h, |j| l[j].min(m), i, sum); }
    /// Выше этого валик перед курсором не держится — пересыпается.
    fn brim(&self, i: usize) -> f32 { (self.lim[i] * 1.7 + 2.0).min(self.room).min(16.0) }
    /// Снять долю снега в ячейке; сколько сняли.
    fn take(&mut self, i: usize, k: f32) -> f32 { let m = self.h[i] * k; self.h[i] -= m; self.touched = true; m }
    /// Пора ли перерисовать виджет. Снег сметают, сыплют или он ещё оседает — каждый кадр: на что ложатся комья, то и видно. Сам растёт — раз в секунду.
    fn stale(&mut self, t: f64) -> bool {
        if std::mem::take(&mut self.touched) { self.hot = t + 0.8; }
        let hot = (0.0..=0.8).contains(&(self.hot - t));
        let off = if self.shown.len() != self.h.len() { self.h.iter().fold(0.0, |m: f32, h| m.max(*h)) } else { self.h.iter().zip(&self.shown).fold(0.0, |m: f32, (a, b)| m.max((a - b).abs())) };
        let far = if hot || off > 0.6 { off > 0.12 && (t - self.drawn).abs() > 0.007 } else { off > 0.3 && (self.shown.len() != self.h.len() || (t - self.drawn).abs() > 1.0) };
        if far {
            // сугроб мягко проседает и нарастает вслед за настоящим, а не прыгает за кадр
            let k = if self.shown.len() != self.h.len() { 1.0 } else { 1.0 - (-((t - self.drawn) as f32).clamp(0.0, 0.02) / 0.045).exp() };
            if k == 1.0 { self.shown = self.h.clone(); } else { for (s, h) in self.shown.iter_mut().zip(&self.h) { *s += (h - *s) * k; } }
            self.drawn = t;
        }
        self.lag = off;
        far
    }
    fn clear(&mut self) -> bool { self.h.clear(); self.lim.clear(); self.low.clear(); !std::mem::take(&mut self.shown).is_empty() }
}
/// Снег внизу одного монитора: x0 и низ — в точках окна снега.
struct Ground { x0: f32, base: f32, step: f32, s: f32, h: Vec<f32>, lim: Vec<f32>, up: f32, wait: f32, bar: Option<f32> } // up — насколько снег выглядывает (0 — ушёл вниз), bar — верх панели задач, если она выехала
struct Spot { i: usize, x0: f32, x1: f32, top: f32, s: f32 } // верх виджета, куда может лечь снег

// ---------- видеокарта ----------
#[repr(C)]
#[derive(Clone, Copy)]
struct Item { a: [f32; 4], b: [f32; 4] }
struct Draw { vs: ID3D11VertexShader, ps: ID3D11PixelShader, buf: ID3D11Buffer, view: ID3D11ShaderResourceView, cb: ID3D11Buffer, blend: ID3D11BlendState }
impl Draw {
    fn new(g: &Gpu) -> Result<Draw> {
        use crate::gpu::{bytes, compile_src};
        use windows::Win32::Graphics::Dxgi::Common::*;
        const SRC: &str = include_str!("snow.hlsl");
        unsafe {
            let (mut vs, mut ps, mut buf, mut view, mut cb, mut blend) = (None, None, None, None, None, None);
            g.dev.CreateVertexShader(bytes(&compile_src(SRC, s!("vs"), s!("vs_5_0"))?), None, Some(&mut vs))?;
            g.dev.CreatePixelShader(bytes(&compile_src(SRC, s!("ps"), s!("ps_5_0"))?), None, Some(&mut ps))?;
            let one = std::mem::size_of::<Item>() as u32;
            g.dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: one * MAX as u32, Usage: D3D11_USAGE_DYNAMIC, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32, MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32, StructureByteStride: one }, None, Some(&mut buf))?;
            let buf = buf.unwrap();
            g.dev.CreateShaderResourceView(&buf, Some(&D3D11_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT_UNKNOWN, ViewDimension: D3D11_SRV_DIMENSION_BUFFER,
                Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D11_BUFFER_SRV { Anonymous1: D3D11_BUFFER_SRV_0 { FirstElement: 0 }, Anonymous2: D3D11_BUFFER_SRV_1 { NumElements: MAX as u32 } } } }), Some(&mut view))?;
            g.dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: 32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb))?;
            let mut d = D3D11_BLEND_DESC::default();
            d.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC { BlendEnable: true.into(), SrcBlend: D3D11_BLEND_ONE, DestBlend: D3D11_BLEND_INV_SRC_ALPHA, BlendOp: D3D11_BLEND_OP_ADD, SrcBlendAlpha: D3D11_BLEND_ONE, DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA, BlendOpAlpha: D3D11_BLEND_OP_ADD, RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8 };
            g.dev.CreateBlendState(&d, Some(&mut blend))?;
            Ok(Draw { vs: vs.unwrap(), ps: ps.unwrap(), buf, view: view.unwrap(), cb: cb.unwrap(), blend: blend.unwrap() })
        }
    }
    fn go(&self, g: &Gpu, to: &ID3D11RenderTargetView, size: (f32, f32), t: f32, fade: f32, v: &[Item]) -> Result<()> {
        let (c, n) = (&g.ctx, v.len().min(MAX));
        unsafe {
            c.ClearRenderTargetView(to, &[0.0; 4]);
            if n == 0 { return Ok(()); }
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            c.Map(&self.buf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut m))?;
            std::ptr::copy_nonoverlapping(v.as_ptr(), m.pData as *mut Item, n);
            c.Unmap(&self.buf, 0);
            c.UpdateSubresource(&self.cb, 0, None, [size.0, size.1, DOWN, t, fade, 0.0, 0.0, 0.0].as_ptr() as _, 0, 0);
            c.OMSetRenderTargets(Some(&[Some(to.clone())]), None);
            c.OMSetBlendState(&self.blend, None, u32::MAX);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: size.0 / DOWN, Height: size.1 / DOWN, MinDepth: 0.0, MaxDepth: 1.0 }]));
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.IASetInputLayout(None);
            c.VSSetShader(&self.vs, None);
            c.PSSetShader(&self.ps, None);
            c.VSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            c.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            c.VSSetShaderResources(0, Some(&[Some(self.view.clone())]));
            c.DrawInstanced(6, n as u32, 0, 0);
            // стекло рисует тем же контекстом — вернуть как было
            c.VSSetShaderResources(0, Some(&[None]));
            c.OMSetBlendState(None, None, u32::MAX);
            c.OMSetRenderTargets(Some(&[None]), None);
        }
        Ok(())
    }
}

// ---------- небо ----------
#[derive(Default)]
pub struct Sky {
    win: Option<(Option<HWND>, Surface, Draw)>, rect: (i32, i32, i32, i32), scale: f32, bits: Vec<Bit>, loose: Vec<Bit>, tick: u64, pub lag: f32, pub redraws: u32, pack: Pack, puffs: Vec<Puff>, ground: Vec<Ground>, items: Vec<Item>, rng: Rng, on: Parts, live: bool, shown: bool, fade: f32, rain: f32,
    front: Option<(Option<HWND>, Surface)>, over_shown: bool,
    t: f64, last: Option<Instant>, mouse: Option<(f32, f32)>, real: Option<(f32, f32)>, vel: (f32, f32), over: ((i32, i32), bool), gust: (f64, f64, f32), slump: f64, calm: f32, power: f32, shift: f32, jet: Jet, pub paused: bool,
}
impl Sky {
    /// Четыре раза в секунду: идёт ли снег, на месте ли окно.
    pub fn check(&mut self, app: &mut App, on: Parts) {
        self.on = on;
        if !on.caps { for w in &mut app.wins { if w.snow.clear() { w.dirty = true; } } }
        if app.game || win::FULL.load(std::sync::atomic::Ordering::Relaxed) { self.live = false; self.loose.clear(); self.hide(); return; }
        self.live = (on.fall || on.caps || on.ground) && !self.paused && open(app);
        if !self.live { return; } // погаснет плавно и спрячется само
        self.build(app, true);
        if self.over_shown { if let Some((Some(h), _)) = &self.front { win::above(*h, &app.wins.iter().filter_map(|w| w.hwnd).collect::<Vec<_>>()); } }
        if self.shown || self.win.is_none() { return; }
        self.shown = true;
        self.last = None;
        if let Some((Some(h), ..)) = &self.win { unsafe { let _ = ShowWindow(*h, SW_SHOWNOACTIVATE); let _ = SetWindowPos(*h, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } }
    }
    fn build(&mut self, app: &App, windowed: bool) {
        let all = |f: fn(&RECT) -> i32| app.mons.iter().map(move |m| f(&m.all));
        let (x0, y0, x1, y1) = (all(|r| r.left).min().unwrap_or(0), all(|r| r.top).min().unwrap_or(0), all(|r| r.right).max().unwrap_or(1), all(|r| r.bottom).max().unwrap_or(1));
        let r = (x0, y0, x1 - x0, y1 - y0);
        if self.win.is_some() && r == self.rect { return; }
        self.close();
        let h = if windowed { let Ok(h) = win::create_over(r.0, r.1, r.2, r.3) else { return }; Some(h) } else { None };
        let px = |v: i32| (v as f32 / DOWN).ceil() as u32;
        let (surf, draw) = match app.g.surface(h, px(r.2), px(r.3)).and_then(|s| Ok((s, Draw::new(&app.g)?))) {
            Ok(v) => v,
            Err(e) => { crate::log::line(&format!("снег: {e}")); if let Some(h) = h { unsafe { let _ = DestroyWindow(h); } } return; }
        };
        if DOWN != 1.0 { let _ = app.g.stretch(&surf, DOWN); }
        let k = app.mons.iter().find(|m| m.all.left == 0 && m.all.top == 0).map(|m| m.scale).unwrap_or(1.0);
        let area: f32 = app.mons.iter().map(|m| ((m.all.right - m.all.left) * (m.all.bottom - m.all.top)) as f32).sum();
        let n = ((PER_HD * area / (1920.0 * 1080.0) / (k * k)) as usize).min(900);
        if r != self.rect || self.bits.is_empty() {
            // заведены с запасом на самый сильный снег, летит только нужная часть
            (self.power, self.calm) = (self.on.power, 0.72);
            let busy = (n as f32 * self.power * self.calm) as usize;
            self.bits = (0..(n as f32 * POWER.1 / 100.0) as usize).map(|i| { let mut b = flake(&mut self.rng, r.2 as f32, r.3 as f32, k, true); b.on = i < busy; b }).collect();
            self.ground = app.mons.iter().map(|m| {
                let step = (6.0 * m.scale).round().max(4.0);
                let n = ((m.all.right - m.all.left) as f32 / step).ceil() as usize + 1;
                let ph: [f32; 3] = std::array::from_fn(|_| self.rng.range(0.0, 6.283));
                let lim: Vec<f32> = (0..n).map(|i| { let x = i as f32 * 6.0; GROUND * (0.6 + 0.22 * (x * 0.0061 + ph[0]).sin() + 0.12 * (x * 0.0173 + ph[1]).sin() + 0.06 * (x * 0.047 + ph[2]).sin()) }).collect();
                Ground { x0: (m.all.left - r.0) as f32, base: (m.work.bottom - r.1) as f32, step, s: m.scale, h: lim.iter().map(|v| v * 0.3).collect(), lim, up: 0.0, wait: 0.0, bar: None }
            }).collect();
        }
        (self.rect, self.scale) = (r, k);
        self.win = Some((h, surf, draw));
    }
    fn hide(&mut self) {
        (self.fade, self.rain) = (0.0, 0.0);
        if std::mem::take(&mut self.shown) { if let Some((Some(h), ..)) = &self.win { unsafe { let _ = ShowWindow(*h, SW_HIDE); } } }
        self.drop_front();
    }
    fn drop_front(&mut self) { self.over_shown = false; win::OVER.store(0, std::sync::atomic::Ordering::Relaxed); if let Some((h, mut s)) = self.front.take() { s.free(); if let Some(h) = h { unsafe { let _ = DestroyWindow(h); } } } }
    /// Убрать окно (сменился экран, сброшена видеокарта).
    pub fn close(&mut self) { self.hide(); if let Some((h, mut s, _)) = self.win.take() { s.free(); if let Some(h) = h { unsafe { let _ = DestroyWindow(h); } } } }
    pub fn due(&self) -> Option<Instant> { self.shown.then(|| self.last.map(|l| l + Duration::from_millis(60)).unwrap_or_else(Instant::now)) }
    pub fn step(&mut self, g: &Gpu, wins: &mut [Win]) {
        let now = Instant::now();
        beat::run(self.shown);
        let Some(due) = self.due() else { return };
        // новый кадр экрана; если рабочий стол замолчал — раз в 60 мс сами
        let tick = beat::at();
        if tick == self.tick && now < due { return; }
        let dt = if self.last.is_none() { 0.0 } else if tick > self.tick && self.tick > 0 { (tick - self.tick) as f32 / 1e6 } else { 0.06 }.min(0.05);
        self.tick = tick;
        self.last = Some(now);
        let mut c = POINT::default();
        unsafe { let _ = GetCursorPos(&mut c); }
        if (c.x, c.y) != self.over.0 { self.over = ((c.x, c.y), on_desk(c)); }
        let m = self.over.1.then_some(((c.x - self.rect.0) as f32, (c.y - self.rect.1) as f32));
        self.bars();
        self.live(dt, m, wins);
        beat::FAST.store(self.vel.0.hypot(self.vel.1) > 60.0 * self.scale || self.loose.len() > 30, std::sync::atomic::Ordering::Relaxed);
        if self.fade <= 0.0 && !self.live { self.hide(); return; }
        self.show(g, wins);
    }
    /// Панель задач выехала — снег под ней уходит вниз, чтобы не просвечивал.
    fn bars(&mut self) {
        let v = win::trays();
        for q in &mut self.ground {
            let (l, wide, base) = (q.x0 as i32 + self.rect.0, (q.step * (q.h.len() - 1) as f32) as i32, q.base as i32 + self.rect.1);
            q.bar = v.iter().find(|b| b.left < l + wide && b.right > l && b.top < base - 3 && b.top > base - 200 && b.bottom > base - 4).map(|b| (b.top - self.rect.1) as f32);
        }
    }
    /// Прожить dt секунд; mouse — курсор, если он над столом.
    fn live(&mut self, dt: f32, mouse: Option<(f32, f32)>, wins: &mut [Win]) {
        if dt <= 0.0 { self.mouse = mouse; return; }
        self.t += dt as f64;
        let to = |v: &mut f32, up: bool, secs: f32| *v = (*v + if up { dt } else { -dt } / secs).clamp(0.0, 1.0);
        to(&mut self.fade, self.live, 0.5);
        to(&mut self.rain, self.on.fall, 1.2);
        for q in &mut self.ground {
            q.wait = if q.bar.is_some() || !self.on.ground { 0.4 } else { (q.wait - dt).max(0.0) };
            to(&mut q.up, q.wait <= 0.0, if q.wait > 0.0 { 0.13 } else { 0.7 });
        }
        let (w, h, s, t) = (self.rect.2 as f32, self.rect.3 as f32, self.scale, self.t);
        // порывы: раз в 12–35 с, 3–6 с, в любую сторону
        let g = &mut self.rng;
        if t > self.gust.0 + self.gust.1 { self.gust = (t + g.range(12.0, 35.0) as f64, g.range(3.0, 6.0) as f64, g.range(70.0, 190.0) * if g.next() < 0.7 { 1.0 } else { -1.0 }); }
        let blow = ((t - self.gust.0) / self.gust.1).clamp(0.0, 1.0) as f32;
        let blow = (blow * std::f32::consts::PI).sin().powi(2) * self.gust.2;
        let air = Air { wind: (10.0 + 14.0 * wave(0.13, t).sin() + 6.0 * wave(0.47, t).sin() + blow) * s, ph: SWIRL.map(|q| wave(q.2 as f64, t)), s };
        // снег то гуще, то реже
        self.calm = 0.72 + 0.22 * wave(0.045, t).sin() + 0.06 * wave(0.21, t).sin();
        // ползунок сдвинули — лишние тают на месте, новые проявляются по всему небу, а не валят полосой сверху
        if self.power != self.on.power { (self.power, self.shift) = (self.on.power, 1.0); }
        self.shift = (self.shift - dt).max(0.0);
        let (busy, shift) = ((self.bits.len() as f32 * 100.0 / POWER.1 * self.power * self.calm) as usize, self.shift > 0.0);

        for p in &mut self.puffs { p.life -= dt * 1.3; p.x += p.vx * 0.35 * dt; p.y += p.vy * 0.35 * dt; p.r += 40.0 * s * dt; let k = 1.0 - 1.6 * dt; p.vx *= k; p.vy *= k; }
        self.puffs.retain(|p| p.life > 0.0);

        let mut spots: Vec<Spot> = vec![];
        for (i, w) in wins.iter_mut().enumerate() {
            if w.covered || !self.on.caps { continue; }
            let (c, k) = (w.card(), w.scale);
            let pad = PAD * k;
            let (x0, x1) = ((c.left - self.rect.0) as f32 + pad, (c.right - self.rect.0) as f32 - pad);
            w.snow.fit((x1 - x0) / k, &mut self.rng);
            // снегопад выключен, а сугробы нужны — понемногу нарастают сами
            if !self.on.fall { let Cap { h, lim, .. } = &mut w.snow; for (h, l) in h.iter_mut().zip(lim.iter()) { *h += (l - *h).max(0.0) * dt / 240.0 * self.on.power; } }
            spots.push(Spot { i, x0, x1, top: (c.top - self.rect.1) as f32, s: k });
        }
        // карточки твёрдые: лево, верх, право, низ, чья
        let walls: Vec<([f32; 4], usize)> = wins.iter().enumerate().filter(|(_, w)| !w.covered).map(|(i, w)| { let c = w.card(); ([(c.left - self.rect.0) as f32, (c.top - self.rect.1) as f32, (c.right - self.rect.0) as f32, (c.bottom - self.rect.1) as f32], i) }).collect();
        for q in &spots {
            // сугроб не лезет на виджет, который стоит прямо над ним
            let room = walls.iter().filter(|(c, i)| *i != q.i && c[0] < q.x1 && c[2] > q.x0 && c[3] <= q.top + 1.0).map(|(c, _)| (q.top - c[3]) / q.s - 3.5).fold(99.0, f32::min).max(2.0);
            let Cap { h, lim, room: was, .. } = &mut wins[q.i].snow;
            *was = room;
            for (h, l) in h.iter_mut().zip(lim.iter()) { let l = l.min(room); if *h > l { *h -= (*h - l) * dt / 45.0; } *h = h.min(room.min(17.0)); }
        }
        self.jet.power *= (-dt / 0.24).exp();
        self.brush(dt, mouse, wins, &spots, &walls);

        // воздух тянет, тяжесть опускает, снежинка планирует из стороны в сторону
        let fly = |b: &mut Bit, puffs: &[Puff]| {
            let (u, v) = air.at(b.x, b.y, puffs);
            let deep = match b.kind { Kind::Far => 0.55, Kind::Mid => 0.85, Kind::Powder => 0.35, _ => 1.1 };
            b.ph += b.beat * dt;
            let (sn, cs) = b.ph.sin_cos();
            let k = (dt / b.lag).min(1.0);
            b.vx += (u * deep + b.sway * cs - b.vx) * k;
            b.vy += (v * deep + b.fall * (1.0 - 0.22 * sn * sn) - b.vy) * k;
            b.x += b.vx * dt; b.y += b.vy * dt;
            b.rot += (b.spin + b.vx / (90.0 * s)) * dt;
        };
        let ground = &mut self.ground;
        // куда-нибудь лёг?
        let mut lands = |b: &mut Bit, was: f32| -> bool {
            for q in &spots {
                if b.x < q.x0 || b.x >= q.x1 || b.vy <= 0.0 { continue; }
                // половина снежинок летит позади этого виджета — достаётся и тем, что стоят под ним
                if b.kind != Kind::Powder && (b.beat * 97.0 + q.i as f32 * 0.618).fract() < 0.5 { continue; }
                let cap = &mut wins[q.i].snow;
                let i = (((b.x - q.x0) / (CELL * q.s)) as usize).min(cap.h.len() - 1);
                if b.from == q.i { continue; } // сметённое с этого виджета сыплется перед ним
                let y = q.top + (cap.low[i] - cap.h[i]) * q.s;
                // ком, влетевший сбоку в верхний угол, ложится на виджет, а не сыплется поверх него
                if b.y >= y && (was < y + 1.0 || (b.kind == Kind::Powder && b.y < q.top + ROUND * q.s)) {
                    if b.kind != Kind::Powder { for d in -3..=3i32 { cap.land((i as i32 + d * 4).clamp(0, cap.h.len() as i32 - 1) as usize, b.sum / CELL / 7.0); } return true; } // ложится широко, а не кучкой
                    // чужой виджет сметённый снег не копит: ударился, отскочил, растаял
                    if was < y + 1.0 { b.y = y - 0.5; b.vy *= if b.life > 0.4 { -0.22 } else { 0.0 }; b.vx *= 0.7; }
                    b.life = b.life.min(0.4);
                    return false;
                }
            }
            for q in ground.iter_mut() {
                let i = (b.x - q.x0) / q.step;
                if i < 0.0 || i as usize >= q.h.len() { continue; }
                let i = i as usize;
                let y = q.base - q.h[i] * q.up * q.s;
                if was < y + 12.0 * q.s && b.y >= y {
                    if rolls(b, &q.h, i, y) { return false; }
                    if b.kind == Kind::Powder { pile(&mut q.h, i, b.sum / 6.0); } else { drop_on(&mut q.h, |j| q.lim[j], i, b.sum * 1.4 / 6.0); } // 1.4 — за дальние, которые летят мимо
                    return true;
                }
            }
            false
        };
        if self.rain > 0.0 {
            for (i, b) in self.bits.iter_mut().enumerate() {
                if !b.on { if i < busy { *b = flake(&mut self.rng, w, h, s, shift); if shift { b.age = 0.0; } } continue; }
                if shift && i >= busy { b.life = b.life.min(0.5); }
                b.age += dt * 0.25; // проявляется за полсекунды
                b.life -= dt;
                if b.life <= 0.0 { b.on = false; continue; }
                let was = b.y;
                fly(b, &self.puffs);
                // дальние и размытые пролетают мимо: первые за виджетами, вторые у самого «стекла»
                let near = matches!(b.kind, Kind::Mid | Kind::Crystal);
                if (near && lands(b, was)) || b.y > h + 20.0 * s || b.x < -0.15 * w || b.x > 1.15 * w { *b = flake(&mut self.rng, w, h, s, false); b.on = i < busy; }
            }
        }
        self.pack.step(&mut self.loose, (w, h), s, dt);
        let (g, mut more, jet) = (&mut self.rng, vec![], self.jet);
        let blow = 1.0 - (-dt / 0.035).exp();
        self.loose.retain_mut(|b| {
            let (px, py) = (b.x, b.y);
            b.life -= dt;
            b.age += dt;
            fly(b, &self.puffs);
            let half = if b.beat.fract() < 0.5 { -1.0 } else { 1.0 };
            let k = if b.from == jet.own { 0.0 } else { jet.grip(b.x, b.y, s) * blow };
            if k > 0.0 {
                let want = jet.pull(b.x, half, s) * (0.6 + 0.4 * b.grip);
                if want * want.signum() > b.vx * want.signum() { b.vx += (want - b.vx) * k; }
                if b.vy < 0.0 { b.vy *= 1.0 - k; }
                b.vy += want.abs() * (0.03 + 0.3 * (b.beat * 7.3).fract()) * k; // струя отлипает от днища, у каждой крупинки по-своему
            }
            for (c, i) in &walls {
                let e = b.r * 0.5;
                if b.from == *i || b.x <= c[0] - e || b.x >= c[2] + e || b.y >= c[3] + e || b.y <= c[1] + ROUND * s { continue; }
                if py >= c[3] + e - 0.5 { // снизу — в днище: разлететься вбок
                    let hit = b.vy.abs();
                    b.y = c[3] + e;
                    // от курсора в обе стороны; без взмаха — куда летел
                    let side = if jet.power > 25.0 * s && *i == jet.own && (b.x - jet.x).abs() > 1.5 * s { (b.x - jet.x).signum() } else if b.vx.abs() > 25.0 * s { b.vx.signum() } else { half };
                    b.vx = b.vx * 0.7 + side * hit * g.range(0.3, 0.8);
                    b.vy = hit * g.range(0.05, 0.35);
                    // крупный ком об днище рассыпается
                    if hit > 240.0 * s && b.sum > 7.0 {
                        let part = b.sum / 4.0;
                        for _ in 0..3 { let v = (b.vx * g.range(0.4, 1.3) + g.range(-0.3, 0.3) * hit, b.vy * g.range(0.5, 2.5)); let mut n = powder(g, (b.x, b.y), v, part * LOOSE, s); (n.from, n.age) = (b.from, 1.0); more.push(n); }
                        b.sum = part; b.r *= 0.5;
                    }
                } else if px <= c[0] - e + 0.5 { b.x = c[0] - e; b.vx *= -0.2; }
                else if px >= c[2] + e - 0.5 { b.x = c[2] + e; b.vx *= -0.2; }
                else { b.from = *i; } // уже внутри (виджет наехал) — сыплется перед ним
            }
            !(b.life <= 0.0 || b.y > h + 20.0 || lands(b, py))
        });
        self.loose.append(&mut more);

        for q in &mut self.ground { settle(&mut q.h, 2.2); for (v, l) in q.h.iter_mut().zip(&q.lim) { *v = if self.on.fall { (*v - 0.006 * dt).max(0.0) } else { *v + (l * 0.7 - *v).max(0.0) * dt / 90.0 }; } }
        self.slide(wins, &spots);
        for q in &spots { let w = &mut wins[q.i]; settle(&mut w.snow.h, 1.9); if w.snow.stale(t) { w.dirty = true; } }
    }
    /// Мышь: гонит воздух, сметает сугробы, роет борозду внизу.
    fn brush(&mut self, dt: f32, mouse: Option<(f32, f32)>, wins: &mut [Win], spots: &[Spot], walls: &[([f32; 4], usize)]) {
        // Курсор рисует сама Windows — сразу, а наш кадр дойдёт до экрана через пару десятков миллисекунд.
        // Поэтому сметаем там, где курсор окажется к показу: иначе снег слетает уже после мыши.
        let real = std::mem::replace(&mut self.real, mouse);
        let Some(m) = mouse else { (self.mouse, self.vel) = (None, (0.0, 0.0)); return };
        let now = real.map(|o| ((m.0 - o.0) / dt, (m.1 - o.1) / dt)).unwrap_or_default();
        let k = (dt / 0.014).min(1.0);
        self.vel = (self.vel.0 + (now.0 - self.vel.0) * k, self.vel.1 + (now.1 - self.vel.1) * k);
        let lead = LEAD * (110.0 * self.scale / (self.vel.0.hypot(self.vel.1) * LEAD).max(1.0)).min(1.0);
        let b = (m.0 + self.vel.0 * lead, m.1 + self.vel.1 * lead);
        let Some(a) = self.mouse else { self.mouse = Some(m); return };
        // курсор тормозит — предсказанное место отъезжает к нему назад; это не взмах
        if (b.0 - a.0) * self.vel.0 + (b.1 - a.1) * self.vel.1 < 0.0 && now.0 * self.vel.0 + now.1 * self.vel.1 >= 0.0 { if now == (0.0, 0.0) { self.mouse = Some(b); } return; }
        self.mouse = Some(b);
        let (dx, dy, s) = (b.0 - a.0, b.1 - a.1, self.scale);
        let far = dx.hypot(dy);
        if far < 1.0 || far > 1500.0 * s { return; }
        let speed = far / dt;
        let v = { let q = self.vel.0.hypot(self.vel.1).max(1.0); let k = (2600.0 * s / q).min(1.0); (self.vel.0 * k, self.vel.1 * k) }; // не быстрее разумного
        if speed > 90.0 * s {
            if self.puffs.len() >= 22 { self.puffs.remove(0); }
            let turn = self.rng.range(-0.5, 0.5) * speed.min(900.0 * s);
            let c = (1200.0 * s / speed).min(1.0) * 0.5;
            self.puffs.push(Puff { x: b.0, y: b.1, vx: v.0 * c, vy: v.1 * c, r: (70.0 + 0.05 * speed / s).min(130.0) * 0.65 * s, turn, life: 1.0 });
        }
        if speed < 10.0 * s { return; }
        // снизу вверх под виджет: дальше днища снегу не пройти — включается струя вбок
        if dy < -0.5 * far && speed > 60.0 * s {
            let over = walls.iter().filter(|(c, _)| b.0 > c[0] && b.0 < c[2] && c[3] <= a.1 + 6.0 * s && c[3] > b.1 - 60.0 * s).max_by(|a, b| a.0[3].total_cmp(&b.0[3]));
            if let Some((c, i)) = over { self.jet = Jet { x: b.0, y: c[3], l: c[0] - 12.0 * s, r: c[2] + 12.0 * s, own: *i, power: (-v.1).clamp(260.0 * s, 950.0 * s).max(self.jet.power) }; }
        }
        let jet = self.jet;
        // летящий снег курсор ведёт перед собой, как лопата
        let reach = 26.0 * HAND.max(0.55) * s;
        let push = 1.0 - (-dt / 0.012).exp();
        for q in &mut self.loose {
            let u = (((q.x - a.0) * dx + (q.y - a.1) * dy) / (far * far)).clamp(0.0, 1.0);
            let d = (q.x - a.0 - dx * u).hypot(q.y - a.1 - dy * u);
            if d < reach { let k = push * (1.0 - (d / reach).powi(2)) * (1.0 - if v.1 < 0.0 { jet.grip(q.x, q.y, s) } else { 0.0 }); q.vx += (v.0 * 0.95 - q.vx) * k; q.vy += (v.1 * 0.95 - q.vy) * k; }
        }
        if self.loose.len() > GRAINS { return; } // в воздухе и так полно — остальное полежит
        let down = dy > 0.3 * far;
        let (l, r) = (a.0.min(b.0), a.0.max(b.0));
        let g = &mut self.rng;
        // куда толкаем и сколько при этом взлетает: медленно сгребаешь — ползёт валик, резко махнул — летит
        let side = if dx.abs() > 0.3 * far { dx.signum() } else { 0.0 };
        let fling = if side == 0.0 { 0.75 } else { (speed / (1600.0 * s)).clamp(0.1, 0.75) };
        for q in spots {
            let mut carry = 0.0;
            let near = 16.0 * HAND * q.s;
            if r + near < q.x0 || l - near > q.x1 { continue; }
            let cap = &mut wins[q.i].snow;
            // над сугробом днище другого виджета, и гонят вверх — валика нет, всё уносит вбок
            let lid = q.top - (cap.room + 3.5) * q.s;
            let jammed = dy < -0.5 * far && jet.grip(b.0, q.top, s) > 0.0 && (jet.y - lid).abs() < 4.0 * q.s;
            let fling = if jammed { 1.0 } else { fling };
            for i in 0..cap.h.len() {
                let x = q.x0 + (i as f32 + 0.5) * CELL * q.s;
                if jammed && cap.h[i] > 0.3 {
                    // струя сдувает и гребень рядом с местом взмаха
                    let d = (x - jet.x).abs() / (75.0 * HAND * q.s);
                    if d < 1.0 {
                        let m = cap.take(i, (1.0 - d * d) * (1.0 - (-dt * 9.0).exp()));
                        let at = q.top + (cap.low[i] - cap.h[i]) * q.s;
                        crumble(g, m * CELL, |g, one| { let y = (at - g.range(0.0, 1.5) * q.s).max(lid + 1.5 * q.s); let side = if g.next() < 0.5 { -1.0 } else { 1.0 }; self.loose.push(shed_bit(g, (x, y), (jet.pull(x, side, s), -20.0 * s), 0.0, one, s, q.i, true)); });
                        cap.touched = true;
                    }
                }
                if x < l - near || x > r + near { continue; }
                // какой кусок взмаха прошёл рядом с этим местом
                let (u, w) = if dx.abs() > 1.0 { let (p, q) = ((x - near - a.0) / dx, (x + near - a.0) / dx); (p.min(q).clamp(0.0, 1.0), p.max(q).clamp(0.0, 1.0)) } else { (0.0, 1.0) };
                let (y0, y1) = ((a.1 + dy * u).min(a.1 + dy * w), (a.1 + dy * u).max(a.1 + dy * w));
                if cap.h[i] < 0.05 || y1 < q.top - (cap.h[i] + 10.0 * HAND) * q.s || y0 > q.top + (cap.low[i] + 14.0 * HAND) * q.s { continue; }
                // где курсор прошёл — чисто сразу; край следа пологий, а не дырой
                let edge = ((l - x).max(x - r).max(0.0) / near).min(1.0);
                let m = cap.take(i, if edge == 0.0 { 0.96 } else { (1.0 - edge * edge) * push });
                carry += m * (1.0 - fling);
                let at = q.top + (cap.low[i] - cap.h[i]) * q.s;
                crumble(g, m * fling * CELL, |g, one| { let y = (at - g.range(0.0, 1.0 + m) * q.s).max(lid + 1.5 * q.s);
                    // большая часть едет комом у курсора, остальное осыпается по пути
                    let x = if side != 0.0 && g.next() < 0.7 { (if side > 0.0 { r } else { l }) + side * g.range(-14.0, 12.0) * HAND * s } else { x + g.range(-2.0, 2.0) * q.s };
                    let half = if g.next() < 0.5 { -1.0 } else { 1.0 };
                    let (v, speed) = if jammed { ((v.0 * 0.4 + jet.pull(x, half, s), -30.0 * s), 0.0) } else { (v, speed) };
                    self.loose.push(shed_bit(g, (x, y), v, speed, one, s, q.i, down)); });
                if jammed { cap.touched = true; }
            }
            if carry <= 0.0 { continue; }
            cap.touched = true;
            // остальное едет валиком перед курсором
            for d in if side == 0.0 { [-1.0, 1.0] } else { [side, 0.0] } {
                if d == 0.0 { continue; }
                let mut left = if side == 0.0 { carry / 2.0 } else { carry };
                let front = if d > 0.0 { r + near * 0.45 } else { l - near * 0.45 };
                let first = ((front - q.x0) / (CELL * q.s)).floor() as i32;
                for n in 0..9 {
                    let i = first + n * d as i32;
                    if i < 0 || i >= cap.h.len() as i32 { break; }
                    let i = i as usize;
                    let put = (left * 0.34).min((cap.brim(i) - cap.h[i]).max(0.0));
                    cap.h[i] += put; left -= put;
                }
                if left < 0.05 { continue; }
                // не поместилось: пересыпается через гребень, а с края виджета сваливается
                let last = cap.h.len() as i32 - 1;
                let over = first < 0 || first > last;
                let i = first.clamp(0, last) as usize;
                let (x, y) = (if over { if d > 0.0 { q.x1 + 3.0 * q.s } else { q.x0 - 3.0 * q.s } } else { front }, q.top + (cap.low[i] - cap.h[i]) * q.s);
                crumble(g, left * CELL, |g, one| { let at = (x + d * g.range(-4.0, 16.0) * q.s, y + g.range(-3.0, 2.0) * q.s); self.loose.push(shed_bit(g, at, v, speed, one, s, q.i, true)); });
            }
        }
        for q in &mut self.ground {
            if q.up < 1.0 { continue; }
            let near = 24.0 * HAND * q.s;
            for i in 0..q.h.len() {
                let x = q.x0 + i as f32 * q.step;
                if x < l - near || x > r + near { continue; }
                let side = ((l - x).max(x - r).max(0.0) / near).min(1.0);
                let keep = ((q.base - b.1) / q.s - 12.0).max(0.0) + side * side * 14.0; // глубже курсора не роем
                if b.1 > q.base + 4.0 * q.s || q.h[i] <= keep { continue; }
                let m = (q.h[i] - keep) * 0.7;
                q.h[i] -= m;
                let at = q.base - q.h[i] * q.s;
                crumble(g, m * 6.0, |g, one| { let f = g.range(0.55, 0.95); let v = (v.0 * f + g.range(-30.0, 30.0) * s, v.1.min(0.0) * f - g.range(40.0, 170.0) * s); let y = at - g.range(1.0, 1.0 + m) * q.s; self.loose.push(powder(g, (x, y), v, one, s)); });
            }
        }
    }
    /// Время от времени тяжёлый сугроб съезжает с края сам.
    fn slide(&mut self, wins: &mut [Win], spots: &[Spot]) {
        if self.t < self.slump { return; }
        let (g, first) = (&mut self.rng, self.slump == 0.0);
        self.slump = self.t + g.range(14.0, 40.0) as f64;
        if first || spots.is_empty() { return; }
        let q = &spots[(g.next() * spots.len() as f32) as usize % spots.len()];
        let cap = &mut wins[q.i].snow;
        let n = cap.h.len();
        if cap.h.iter().sum::<f32>() / n as f32 <= 5.5 { return; }
        let (left, reach) = (g.next() < 0.5, (g.range(20.0, 46.0) / CELL) as usize);
        for j in 0..reach.min(n / 2) {
            let i = if left { j } else { n - 1 - j };
            let m = cap.take(i, 0.85 * (1.0 - (j as f32 / reach as f32).powi(2)));
            crumble(g, m * CELL, |g, one| {
                let (edge, dir) = if left { (q.x0 - PAD * q.s, -1.0) } else { (q.x1 + PAD * q.s, 1.0) };
                let at = (edge + dir * g.range(0.0, 7.0) * q.s, q.top + g.range(0.0, 20.0) * q.s);
                let v = (dir * g.range(5.0, 45.0) * q.s, g.range(-20.0, 90.0) * q.s);
                self.loose.push(powder(g, at, v, one, q.s));
            });
        }
    }
    fn fill(&mut self, front: bool) {
        let (v, rain) = (&mut self.items, self.rain);
        v.clear();
        let bars: Vec<(f32, f32, f32)> = self.ground.iter().filter_map(|q| q.bar.map(|b| (q.x0, q.x0 + q.step * (q.h.len() - 1) as f32, b))).collect();
        let mut add = |b: &Bit, k: f32| {
            if bars.iter().any(|q| b.x >= q.0 && b.x < q.1 && b.y > q.2) { return; } // под панелью задач снега не видно
            let (kind, soft, tilt, a) = match b.kind {
                Kind::Crystal => { let c = (b.ph * 0.55 + b.rot).cos(); (1.0, 0.0, 0.45 + 0.55 * c.abs(), b.alpha * (0.72 + 0.28 * c.abs().powi(6))) } // повернулась плашмя — блеснула
                Kind::Blur => (0.0, 0.95, 1.0, b.alpha),
                Kind::Powder => if b.r > 1.5 { (2.0, (b.fall * 0.37).fract(), 1.0, soft_life(b)) } else { (0.0, 0.4, 1.0, b.alpha * soft_life(b)) },
                Kind::Far => (0.0, 0.7, 1.0, b.alpha),
                Kind::Mid => (0.0, 0.5, 0.86 + 0.14 * b.ph.cos(), b.alpha),
            };
            let born = if b.kind == Kind::Powder { 0.4 + 0.6 * smooth(b.age / BORN) } else { 1.0 };
            v.push(Item { a: [b.x, b.y, b.r * born * if kind < 1.0 && soft > 0.6 { 1.35 } else { 1.0 }, b.rot], b: [kind, a * k, soft, tilt] });
        };
        if front { self.loose.iter().for_each(|b| add(b, 1.0)); return; }
        if rain > 0.0 { for k in [Kind::Far, Kind::Mid, Kind::Crystal, Kind::Blur] { self.bits.iter().filter(|b| b.on && b.kind == k).for_each(|b| add(b, rain * soft_life(b))); } }
        for q in &self.ground {
            if q.up <= 0.0 { continue; }
            let (n, up) = (q.h.len() - 1, q.up * q.up * (3.0 - 2.0 * q.up));
            let y = |i: usize| q.base - (q.h[i.saturating_sub(1)] + 2.0 * q.h[i] + q.h[(i + 1).min(n)]) / 4.0 * q.s * up;
            for i in 0..n { let x = q.x0 + i as f32 * q.step; v.push(Item { a: [x, x + q.step, y(i), y(i + 1)], b: [3.0, q.base, q.s, 0.0] }); }
        }
    }
    fn show(&mut self, g: &Gpu, wins: &[Win]) {
        self.fill(false);
        let (size, t, fade) = ((self.rect.2 as f32, self.rect.3 as f32), (self.t % 3600.0) as f32, self.fade);
        let Some((h, s, d)) = &self.win else { return };
        let r = d.go(g, s.target(), size, t, fade, &self.items).and_then(|_| s.flip());
        if let Err(e) = r { crate::log::line(&format!("снег: {e}")); }
        // крупинки — отдельным окном перед виджетами; готово заранее, чтобы первый взмах не дёрнулся
        let windowed = h.is_some();
        if self.loose.is_empty() {
            if !self.over_shown && (self.front.is_some() || !windowed) { return; }
        }
        if self.front.is_none() {
            let h = if windowed { let Ok(h) = win::create_over(self.rect.0, self.rect.1, self.rect.2, self.rect.3) else { return }; Some(h) } else { None };
            match g.surface(h, (size.0 / DOWN).ceil() as u32, (size.1 / DOWN).ceil() as u32) {
                Ok(s) => { if DOWN != 1.0 { let _ = g.stretch(&s, DOWN); } self.front = Some((h, s)); }
                Err(e) => { crate::log::line(&format!("снег: {e}")); if let Some(h) = h { unsafe { let _ = DestroyWindow(h); } } return; }
            }
        }
        self.fill(true);
        let (Some((h, s)), Some((_, _, d))) = (&self.front, &self.win) else { return };
        let _ = d.go(g, s.target(), size, t, fade, &self.items).and_then(|_| s.flip());
        let need = !self.loose.is_empty();
        if let (Some(h), true) = (h, need != self.over_shown) {
            // сначала место — над виджетами, под программами, — потом показать
            win::OVER.store(h.0 as isize, std::sync::atomic::Ordering::Relaxed);
            if need { win::above(*h, &wins.iter().filter_map(|w| w.hwnd).collect::<Vec<_>>()); }
            unsafe { let _ = ShowWindow(*h, if need { SW_SHOWNOACTIVATE } else { SW_HIDE }); }
        }
        self.over_shown = need;
    }
    /// Сколько где снега: на виджетах, в воздухе, внизу (проверка).
    pub fn mass(&self, wins: &[Win]) -> (Vec<f32>, f32, f32) { (wins.iter().map(|w| w.snow.h.iter().sum::<f32>() * CELL).collect(), self.loose.iter().map(|b| b.sum).sum(), self.ground.iter().map(|q| q.h.iter().sum::<f32>() * 6.0).sum()) }
    /// Для роликов: один кадр ролика (steps тактов по 1/60 с), отдать слои за виджетами и перед ними.
    #[cfg(feature = "film")]
    pub fn reel(&mut self, app: &mut App, steps: usize, on: Parts, mouse: impl Fn(f32) -> Option<(f32, f32)>) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
        (self.on, self.live) = (on, true);
        self.build(app, false);
        if !on.caps { for w in &mut app.wins { if w.snow.clear() { w.dirty = true; } } }
        for i in 0..steps { self.live(1.0 / 60.0, mouse((i + 1) as f32 / steps as f32), &mut app.wins); }
        self.show(&app.g, &[]);
        let back = app.g.read(&self.win.as_ref().ok_or(windows::core::Error::from(E_FAIL))?.1.content)?;
        Ok((back, match &self.front { Some((_, f)) if self.over_shown => Some(app.g.read(&f.content)?), _ => None }))
    }
    /// Без окна: прожить secs секунд с нарисованной мышью и отдать два слоя BGRA — за виджетами и перед ними (проверка --snow).
    pub fn film(&mut self, app: &mut App, secs: f32, on: Parts, bar: bool, mouse: impl Fn(f32) -> Option<(f32, f32)>) -> Result<(u32, u32, Vec<u8>, Vec<u8>)> {
        (self.on, self.live) = (on, true);
        self.build(app, false);
        for i in 0..(secs * 60.0) as usize {
            for q in &mut self.ground { q.bar = bar.then_some(q.base - 48.0); }
            self.live(1.0 / 60.0, mouse(i as f32 / 60.0), &mut app.wins);
            for w in &mut app.wins { self.lag = self.lag.max(w.snow.lag); self.redraws += std::mem::take(&mut w.dirty) as u32; }
        }
        self.show(&app.g, &[]);
        let s = &self.win.as_ref().ok_or(windows::core::Error::from(E_FAIL))?.1;
        let back = app.g.read(&s.content)?;
        let front = match &self.front { Some((_, f)) => app.g.read(&f.content)?, None => vec![0; back.len()] };
        Ok((s.content.w, s.content.h, back, front))
    }
}
/// Что включено в «Темах».
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Parts { pub fall: bool, pub caps: bool, pub ground: bool, /** сила снегопада: 1 — обычная */ pub power: f32 }
/// Пределы ползунка «Сила снегопада», %.
pub const POWER: (f32, f32) = (20.0, 300.0);
/// Курсор над столом или виджетом, а не над чужим окном.
fn on_desk(c: POINT) -> bool {
    unsafe {
        let h = GetAncestor(WindowFromPoint(c), GA_ROOT);
        let mut b = [0u16; 32];
        let n = GetClassNameW(h, &mut b);
        matches!(String::from_utf16_lossy(&b[..n as usize]).as_str(), "Progman" | "WorkerW" | "LiquidDesktopWidget")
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
/// Виджет тащат — с него сыплется снег, а воздух закручивается следом.
pub fn shed(w: &mut Win, sky: &mut Sky, on: bool) {
    if !on { return; }
    let (now, pos) = (Instant::now(), w.pos);
    let Some((t, was)) = w.snow.last.replace((now, pos)) else { return };
    let dt = (now - t).as_secs_f32();
    if dt > 0.3 { return; }
    let dt = dt.max(4e-3);
    let (dx, dy, s) = ((pos.0 - was.0) as f32, (pos.1 - was.1) as f32, w.scale);
    let c = w.card();
    let (x0, y0) = ((c.left - sky.rect.0) as f32, (c.top - sky.rect.1) as f32);
    let v = ((dx / dt).clamp(-1200.0 * s, 1200.0 * s), (dy / dt).clamp(-1200.0 * s, 1200.0 * s));
    if v.0.hypot(v.1) > 120.0 * s {
        if sky.puffs.len() >= 22 { sky.puffs.remove(0); }
        let (wd, hg) = ((c.right - c.left) as f32, (c.bottom - c.top) as f32);
        let turn = sky.rng.range(-0.4, 0.4) * v.0.hypot(v.1);
        sky.puffs.push(Puff { x: x0 + wd / 2.0, y: y0 + hg / 2.0, vx: v.0 * 0.45, vy: v.1 * 0.45, r: wd.max(hg) * 0.75, turn, life: 1.0 });
    }
    let n = w.snow.h.len();
    if n == 0 { return; }
    let full = w.snow.h.iter().sum::<f32>() / n as f32 / TOP;
    w.snow.acc = (w.snow.acc + dx.hypot(dy) / s / 9.0 * full.sqrt()).min(60.0);
    let g = &mut sky.rng;
    while w.snow.acc >= 1.0 {
        w.snow.acc -= 1.0;
        let i = (g.next() * n as f32) as usize % n;
        if w.snow.h[i] < 0.5 { continue; }
        let at = (x0 + (PAD + i as f32 * CELL) * s, y0 + (w.snow.low[i] - w.snow.h[i]) * s - 2.0);
        let mut m = 0.0;
        for j in i.saturating_sub(2)..(i + 3).min(n) { m += w.snow.take(j, 0.2); }
        crumble(g, m * CELL, |g, one| {
            let u = (v.0 * g.range(0.15, 0.5) + g.range(-45.0, 45.0) * s, v.1 * g.range(0.1, 0.3) - g.range(0.0, 130.0) * s);
            let x = at.0 + g.range(-6.0, 6.0) * s;
            sky.loose.push(powder(g, (x, at.1), u, one, s));
        });
    }
    if w.snow.stale(sky.t) { w.dirty = true; }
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
/// Сугроб вдоль верхнего края: высоты — те, что намело. Объём — три слоя: тень на стекле, дальний гребень в тени и ближний на свету.
pub fn cap(p: &Paint, q: R, c: &Cap) {
    let n = c.shown.len();
    if n == 0 || c.low.len() != n || c.shown.iter().all(|v| *v < 0.25) { return; }
    let (x0, top, step) = (q.x + PAD, q.y, (q.w - 2.0 * PAD) / n as f32);
    let at = |v: &[f32], i: i32| if i < 0 || i >= n as i32 { 0.0 } else { v[i as usize] };
    // сгладить: ячейки мельче, чем видно глазу
    let up: Vec<f32> = (0..=n as i32).map(|i| (at(&c.shown, i - 2) + 3.0 * at(&c.shown, i - 1) + 3.0 * at(&c.shown, i) + at(&c.shown, i + 1)) / 8.0).collect();
    let xs = |i: usize| x0 + i as f32 * step;
    let base = |i: usize| { let d = PAD + (i as f32).min((n - i) as f32) * step; top + if d < ROUND { ROUND - (ROUND * ROUND - (ROUND - d).powi(2)).sqrt() } else { 0.0 } };
    let seed = c.lim.iter().sum::<f32>();
    let wave = |x: f32, a: f32, b: f32| 0.5 + 0.3 * (x * a + seed).sin() + 0.2 * (x * b + seed * 1.7).sin();
    // нижняя кромка чуть свисает на стекло, неровно: где снега больше, там тяжелее
    let hang = |i: usize| (up[i] * 0.42).min(5.0) * (0.35 + 0.65 * wave(i as f32 * step, 0.07, 0.19));
    let shape = |hi: &dyn Fn(usize) -> f32, lo: &dyn Fn(usize) -> f32| -> Vec<(f32, f32)> { (0..=n).map(|i| (xs(i), hi(i))).chain((0..=n).rev().map(|i| (xs(i), lo(i)))).collect() };
    for (d, a) in [(3.6, 16.0), (2.4, 24.0), (1.2, 34.0)] { p.poly(&shape(&|i| base(i), &|i| base(i) + hang(i) + d * (up[i] / 3.0).min(1.0)), [0.0, 0.05, 0.13, a / 255.0]); }
    let c3 = |a: f32, b: f32, c: f32, k: f32| [a / 255.0, b / 255.0, c / 255.0, k];
    let back = shape(&|i| base(i) - up[i], &|i| base(i) + hang(i));
    p.fill_grad(&p.path(back[0], &[], &back[1..], true), (0.0, top - TOP), (0.0, top + 6.0), &[(0.0, c3(226.0, 236.0, 250.0, 0.98)), (0.55, c3(196.0, 212.0, 236.0, 0.98)), (1.0, c3(160.0, 182.0, 216.0, 0.96))]);
    // ближний склон: ниже гребня, волнистый — между ними видна тень
    let near = shape(&|i| base(i) - up[i] * (0.6 + 0.34 * wave(i as f32 * step + 40.0, 0.043, 0.11)) + 0.4 * up[i].min(1.0), &|i| base(i) + hang(i) * 0.72 - 0.3 * up[i].min(1.0));
    p.fill_grad(&p.path(near[0], &[], &near[1..], true), (0.0, top - TOP * 0.8), (0.0, top + 5.0), &[(0.0, c3(255.0, 255.0, 255.0, 1.0)), (0.6, c3(244.0, 249.0, 255.0, 1.0)), (1.0, c3(205.0, 220.0, 242.0, 1.0))]);
}
#[cfg(test)]
mod power_test {
    use super::*;
    /// Небо без окон: сколько снега легло вниз за минуту и сколько снежинок летит.
    fn minute(power: f32) -> (f32, usize) {
        let (w, h, n) = (1920.0, 1080.0, 340.0);
        let mut s = Sky { rect: (0, 0, w as i32, h as i32), scale: 1.0, on: Parts { fall: true, caps: false, ground: true, power }, live: true, rng: Rng(12345), power, calm: 0.72, ..Default::default() };
        s.bits = (0..(n * POWER.1 / 100.0) as usize).map(|i| { let mut b = flake(&mut s.rng, w, h, 1.0, true); b.on = (i as f32) < n * power * 0.72; b }).collect();
        s.ground = vec![Ground { x0: 0.0, base: h, step: 6.0, s: 1.0, h: vec![0.0; 321], lim: vec![500.0; 321], up: 1.0, wait: 0.0, bar: None }];
        for _ in 0..3600 { s.live(1.0 / 60.0, None, &mut []); }
        (s.ground[0].h.iter().sum::<f32>() * 6.0, s.bits.iter().filter(|b| b.on).count())
    }
    /// Программа работает неделю без перезапуска, экран 180 Гц: сметённый снег исчезает так же быстро, как после запуска.
    #[test]
    fn sweeps_after_a_week() {
        let swept = |start: f64| {
            let mut sky = Sky { t: start, ..Default::default() };
            let mut c = Cap::default();
            c.fit(300.0, &mut sky.rng);
            c.stale(sky.t);
            for i in 0..c.h.len() { c.take(i, 1.0); }
            for _ in 0..36 { sky.t += (1.0f32 / 180.0) as f64; c.stale(sky.t); } // 0,2 с
            c.shown.iter().fold(0.0, |m: f32, v| m.max(*v))
        };
        let (new, old) = (swept(1.0), swept(7.0 * 86400.0));
        assert!(new < 0.5 && (new - old).abs() < 0.05, "после запуска осталось {new}, через неделю {old}");
    }
    #[test]
    fn stronger_grows_faster() {
        let (low, one, max) = (minute(0.2), minute(1.0), minute(3.0));
        println!("20%: {low:?}, 100%: {one:?}, 300%: {max:?}");
        assert!(one.0 > low.0 * 3.0 && max.0 > one.0 * 2.2 && max.0 < one.0 * 3.8);
    }
    /// Сдвинули ползунок — снега сразу другое число, но без скачка: проявляется и тает.
    #[test]
    fn slider_is_soft() {
        let mut s = Sky { rect: (0, 0, 1920, 1080), scale: 1.0, on: Parts { fall: true, power: 1.0, ..Default::default() }, live: true, rng: Rng(77), power: 1.0, ..Default::default() };
        s.bits = (0..1020).map(|_| flake(&mut s.rng, 1920.0, 1080.0, 1.0, true)).collect();
        let seen = |s: &Sky| s.bits.iter().filter(|b| b.on).map(soft_life).sum::<f32>();
        let run = |s: &mut Sky, secs: f32| { let (mut was, mut jump) = (seen(s), 0.0f32); for _ in 0..(secs * 60.0) as usize { s.live(1.0 / 60.0, None, &mut []); let n = seen(s); jump = jump.max((n - was).abs()); was = n; } (was, jump) };
        run(&mut s, 40.0);
        let base = seen(&s);
        s.on.power = 3.0; let up = run(&mut s, 1.5);
        s.on.power = 0.2; let down = run(&mut s, 1.5);
        println!("было {base}, больше {up:?}, меньше {down:?}");
        assert!(up.0 > base * 2.5 && up.1 < 60.0 && down.0 < base * 0.35 && down.1 < 60.0);
    }
}
