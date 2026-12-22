//! «Желе» (автор мода — velzevul02): карточка пружинит к курсору, проминается от нажатия, колышется, когда её тащишь.
//! 0.1 — вся карточка тянется и перекашивается (готовую картинку искажает сама Windows, почти даром);
//! 0.2 — край выпирает бугром: картинка окна гнётся по сетке на видеокарте.
use std::time::{Duration, Instant};

pub const GRID: usize = 24; // сетка сдвигов для видеокарты
#[derive(Clone, Copy, PartialEq)]
pub enum Kind { Affine, Mesh }
/// Матрица 2×3, как у Windows: x' = x·a + y·c + e.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct M { pub a: f32, pub b: f32, pub c: f32, pub d: f32, pub e: f32, pub f: f32 }
impl M {
    pub const ID: M = M { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    /// Сначала self, потом o.
    fn then(self, o: M) -> M { M { a: self.a * o.a + self.b * o.c, b: self.a * o.b + self.b * o.d, c: self.c * o.a + self.d * o.c, d: self.c * o.b + self.d * o.d, e: self.e * o.a + self.f * o.c + o.e, f: self.e * o.b + self.f * o.d + o.f } }
    fn at(self, x: f32, y: f32) -> (f32, f32) { (x * self.a + y * self.c + self.e, x * self.b + y * self.d + self.f) }
    fn scale(x: f32, y: f32) -> M { M { a: x, d: y, ..M::ID } }
    fn turn(deg: f32) -> M { let (s, c) = deg.to_radians().sin_cos(); M { a: c, b: s, c: -s, d: c, e: 0.0, f: 0.0 } }
    fn shift(x: f32, y: f32) -> M { M { e: x, f: y, ..M::ID } }
}
#[derive(Default)]
pub struct Jelly {
    sides: [[f32; 4]; 4], // правый, левый, низ, верх: 0.2 — бугор и его место, 0.1 — тяга и перекос
    press: [f32; 2], lag: [f32; 4], grab: Option<(f32, f32)>,
    cur: (i32, i32), cur_at: Option<Instant>, at: Option<Instant>,
    pub live: bool,
}
pub struct In { pub card: (f32, f32, f32, f32), pub k: f32, pub mouse: (f32, f32), pub dragging: bool, pub held: bool, pub on: bool } // карточка: x y w h в точках окна
pub enum Out { Still, Matrix(M), Mesh(Vec<[f32; 2]>) }

fn spring(v: &mut [f32], to: f32, k: f32, c: f32, h: f32) { v[1] += (k * (to - v[0]) - c * v[1]) * h; v[0] += v[1] * h; }
fn damp(k: f32, z: f32) -> f32 { 2.0 * z * k.sqrt() }
fn smooth(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

impl Jelly {
    pub fn due(&self) -> Option<Duration> { self.live.then_some(Duration::from_millis(10)) }
    pub fn grab(&mut self, p: (f32, f32)) { self.grab = Some(p); }
    pub fn moved(&mut self, kind: Kind, dx: f32, dy: f32, k: f32) {
        let l = &mut self.lag;
        if kind == Kind::Affine { l[0] -= dx; l[1] -= dy; return; }
        let lim = 22.0 * k;
        for (i, d) in [(0, dx), (1, dy)] { l[i] = lim * ((l[i] - d * 0.6) / lim).tanh(); }
    }
    pub fn reset(&mut self) { *self = Jelly { cur: self.cur, ..Default::default() }; }
    /// near — курсор рядом с окном: стоит считать.
    pub fn step(&mut self, kind: Kind, i: &In) -> Out {
        let now = Instant::now();
        let dt = self.at.map(|t| now.duration_since(t).as_secs_f32()).unwrap_or(0.01).clamp(0.001, 0.05);
        self.at = Some(now);
        let out = match kind { Kind::Affine => self.affine(i, dt), Kind::Mesh => self.mesh(i, dt, now) };
        self.live = !matches!(out, Out::Still);
        if !self.live { self.at = None; if !i.dragging { self.grab = None; } }
        out
    }
    fn affine(&mut self, i: &In, dt: f32) -> Out {
        let (x, y, w, h) = i.card;
        let (k, m, cx, cy, hw, hh) = (i.k, i.mouse, x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
        let near = 26.0 * k;
        let live = i.on && !(i.dragging && i.held);
        // нормаль, вдоль, половины размеров, расстояние от края, место вдоль края
        let s = [((1.0, 0.0), (0.0, 1.0), hw, hh, m.0 - x - w, m.1 - cy), ((-1.0, 0.0), (0.0, 1.0), hw, hh, x - m.0, m.1 - cy),
                 ((0.0, 1.0), (1.0, 0.0), hh, hw, m.1 - y - h, m.0 - cx), ((0.0, -1.0), (1.0, 0.0), hh, hw, y - m.1, m.0 - cx)];
        let to: [(f32, f32); 4] = std::array::from_fn(|n| {
            let (_, _, _, ht, d, e) = s[n];
            let p = if live { smooth(1.0 - d.abs() / near) * (1.0 - (e.abs() - ht).max(0.0) / near).clamp(0.0, 1.0) } else { 0.0 };
            (5.0 * k * p, 4.0 * k * p * (e / ht.max(1.0)).clamp(-1.0, 1.0))
        });
        let press = if i.on && i.dragging && i.held { 0.05 } else { 0.0 };
        let n = (dt / 0.009).ceil().clamp(1.0, 4.0);
        let st = dt / n;
        for _ in 0..n as i32 {
            for (v, t) in self.sides.iter_mut().zip(to) { spring(&mut v[0..2], t.0, 250.0, 18.0, st); spring(&mut v[2..4], t.1, 250.0, 18.0, st); }
            spring(&mut self.press, press, 260.0, 15.0, st);
            for a in 0..2 { let l = &mut self.lag; l[2 + a] += (190.0 * -l[a] - 12.5 * l[2 + a]) * st; l[a] += l[2 + a] * st; }
        }
        let (mut out, mut moving) = (M::ID, false);
        for (v, (t, (n, tan, hn, ht, _, _))) in self.sides.iter_mut().zip(to.into_iter().zip(s)) {
            let (a, b) = (v[0], v[2]);
            if a.abs() < 0.02 && b.abs() < 0.02 && v[1].abs() < 0.05 && v[3].abs() < 0.05 && t == (0.0, 0.0) { *v = [0.0; 4]; continue; }
            moving = true;
            let (al, be) = (a * n.0 / (2.0 * hn) + b * tan.0 / ht, a * n.1 / (2.0 * hn) + b * tan.1 / ht);
            let ga = a * (hn - n.0 * cx - n.1 * cy) / (2.0 * hn) - b * (tan.0 * cx + tan.1 * cy) / ht;
            out = out.then(M { a: 1.0 + n.0 * al, b: n.1 * al, c: n.0 * be, d: 1.0 + n.1 * be, e: n.0 * ga, f: n.1 * ga });
        }
        let (p, l) = (self.press, self.lag);
        let mag = l[0].hypot(l[1]);
        if p[0].abs() < 0.0005 && p[1].abs() < 0.02 && mag < 0.05 && l[2].hypot(l[3]) < 0.5 && press == 0.0 { self.press = [0.0; 2]; self.lag = [0.0; 4]; }
        else {
            moving = true;
            let g = self.grab.unwrap_or((cx, cy));
            let q = p[0].clamp(-0.07, 0.07);
            // порядок как в Qt: последнее преобразование применяется первым
            let mut d = M::shift(-g.0, -g.1);
            if mag > 0.05 {
                let f = (mag.min(20.0 * k) / (130.0 * k)).min(0.12).min(10.0 * k / w.max(h).max(1.0));
                let a = l[1].atan2(l[0]).to_degrees();
                d = d.then(M::turn((l[0] / k * 0.16).clamp(-2.2, 2.2))).then(M::turn(-a)).then(M::scale(1.0 + f, 1.0 / (1.0 + f))).then(M::turn(a));
            }
            out = d.then(M::scale(1.0 + q * 0.45, 1.0 - q)).then(M::shift(g.0, g.1)).then(out);
        }
        if !moving { return Out::Still; }
        let c = [out.at(x, y), out.at(x + w, y), out.at(x, y + h), out.at(x + w, y + h)];
        let far = c.iter().map(|q| (x - q.0).max(q.0 - x - w).max(y - q.1).max(q.1 - y - h)).fold(0.0, f32::max);
        let lim = (crate::app::SHADOW - 4.0) * k;
        if far > lim { let t = lim / far; out = M { a: 1.0 + (out.a - 1.0) * t, b: out.b * t, c: out.c * t, d: 1.0 + (out.d - 1.0) * t, e: out.e * t, f: out.f * t }; }
        Out::Matrix(out)
    }
    fn mesh(&mut self, i: &In, dt: f32, now: Instant) -> Out {
        let (x, y, w, h) = i.card;
        let (k, m) = (i.k, i.mouse);
        let cur = (m.0.round() as i32, m.1.round() as i32);
        if cur != self.cur || self.cur_at.is_none() { self.cur = cur; self.cur_at = Some(now); }
        let live = i.on && !(i.dragging && i.held) && self.cur_at.is_some_and(|t| t.elapsed().as_secs_f32() < 1.2);
        let near = 34.0 * k;
        let s = [(m.0 - x - w, m.1, y, y + h), (x - m.0, m.1, y, y + h), (m.1 - y - h, m.0, x, x + w), (y - m.1, m.0, x, x + w)];
        let to = s.map(|(d, a, a0, a1)| {
            let on = live && a > a0 - near && a < a1 + near && d.abs() < near;
            (if on { 6.0 * k * smooth(1.0 - d.abs() / near) * smooth(1.0 - (a0 - a).max(a - a1).max(0.0) / near) } else { 0.0 }, a.clamp(a0, a1))
        });
        let press = if i.on && i.dragging && i.held { 0.045 } else { 0.0 };
        let n = (dt / 0.004).ceil().max(1.0);
        let st = dt / n;
        for _ in 0..n as i32 {
            for (v, t) in self.sides.iter_mut().zip(to) { spring(&mut v[0..2], t.0, 230.0, damp(230.0, 0.38), st); if t.0 > 0.0 { spring(&mut v[2..4], t.1, 520.0, damp(520.0, 0.95), st); } }
            spring(&mut self.press, press, 320.0, damp(320.0, 0.42), st);
            for a in 0..2 { let l = &mut self.lag; l[2 + a] += (180.0 * -l[a] - damp(180.0, 0.3) * l[2 + a]) * st; l[a] += l[2 + a] * st; }
        }
        for (v, t) in self.sides.iter_mut().zip(to) { if t.0 > 0.0 && v[0].abs() < 0.05 && v[1].abs() < 1.0 { v[2] = t.1; v[3] = 0.0; } }
        let l = self.lag;
        if self.sides.iter().all(|v| v[0].abs() < 0.03 && v[1].abs() < 0.5) && self.press[0].abs() < 0.0005 && self.press[1].abs() < 0.01
            && l[0].abs().max(l[1].abs()) < 0.05 && l[2].abs().max(l[3].abs()) < 0.8 && to.iter().all(|t| t.0 == 0.0) && press == 0.0 {
            self.sides = [[0.0; 4]; 4]; self.press = [0.0; 2]; self.lag = [0.0; 4];
            return Out::Still;
        }
        // сдвиги точек окна
        let g = self.grab.unwrap_or((x + w / 2.0, y + h / 2.0));
        let len = l[0].hypot(l[1]);
        let far = [x, x + w].iter().flat_map(|a| [y, y + h].map(|b| (a - g.0).hypot(b - g.1))).fold(0.0, f32::max);
        let (ww, wh) = (w + 2.0 * x, h + 2.0 * y);
        let mut out = Vec::with_capacity(GRID * GRID);
        for j in 0..GRID { for n in 0..GRID {
            let (vx, vy) = ((ww * (n as f32 + 0.5) / GRID as f32).clamp(x, x + w), (wh * (j as f32 + 0.5) / GRID as f32).clamp(y, y + h));
            let (mut dx, mut dy) = (0.0, 0.0);
            for (n, v) in self.sides.iter().enumerate() {
                if v[0].abs() <= 0.01 { continue; }
                let (t, inside) = if n < 2 { ((vy - v[2]) / (0.55 * h), if n == 0 { x + w - vx } else { vx - x } / (0.55 * w)) } else { ((vx - v[2]) / (0.55 * w), if n == 2 { y + h - vy } else { vy - y } / (0.55 * h)) };
                let d = v[0] * (-t * t * 1.6).exp() * smooth(1.0 - inside);
                match n { 0 => dx += d, 1 => dx -= d, 2 => dy += d, _ => dy -= d }
            }
            dx += (g.0 - vx) * self.press[0];
            dy += (g.1 - vy) * self.press[0];
            if len > 0.01 {
                let (rx, ry) = (vx - g.0, vy - g.1);
                let f = if far > 0.0 { (rx.hypot(ry) / far).powf(1.35) } else { 0.0 };
                let (ux, uy) = (l[0] / len, l[1] / len);
                let q = (ry * ux - rx * uy) * 0.2 * len / (w.max(h) / 2.0) * f;
                dx += l[0] * f + uy * q;
                dy += l[1] * f - ux * q;
            }
            out.push([dx, dy]);
        } }
        Out::Mesh(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn run(kind: Kind) {
        let mut j = Jelly::default();
        let mut i = In { card: (18.0, 18.0, 352.0, 170.0), k: 1.0, mouse: (372.0, 100.0), dragging: false, held: false, on: true };
        let mut top: f32 = 0.0;
        for _ in 0..40 { std::thread::sleep(Duration::from_millis(4)); match j.step(kind, &i) { Out::Matrix(m) => top = top.max(m.at(370.0, 103.0).0 - 370.0), Out::Mesh(v) => top = top.max(v.iter().map(|d| d[0]).fold(0.0, f32::max)), Out::Still => {} } }
        assert!(top > 2.0 && top < 12.0, "край не потянулся: {top}");
        i.mouse = (900.0, 900.0);
        let mut n = 0;
        while !matches!(j.step(kind, &i), Out::Still) { std::thread::sleep(Duration::from_millis(5)); n += 1; assert!(n < 900, "не успокоилось"); }
    }
    #[test] fn affine() { run(Kind::Affine); }
    #[test] fn mesh() { run(Kind::Mesh); }
}
