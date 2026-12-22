//! Полоска перемотки: конец пройденного круглый, за ним след света, как хвост кометы; тянут — стягивается в точку.
use crate::paint::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;
pub struct Morph { from: f32, to: f32, at: Option<Instant> }
impl Default for Morph { fn default() -> Self { Morph { from: 0.0, to: 0.0, at: None } } }
impl Morph {
    pub fn set(&mut self, to: f32) { if to != self.to { (self.from, self.to, self.at) = (self.value(), to, Some(Instant::now())); } }
    pub fn value(&self) -> f32 {
        let t = self.at.map_or(1.0, |a| (a.elapsed().as_secs_f32() / 0.2).min(1.0));
        self.from + (self.to - self.from) * (1.0 - (1.0 - t).powi(3))
    }
    pub fn moving(&self) -> bool { self.at.is_some_and(|a| a.elapsed().as_secs_f32() < 0.25) }
}
thread_local! { static TAILS: RefCell<HashMap<(i32, i32, [u8; 3], i32), Rc<Img>>> = RefCell::default(); }
/// След (вершина справа): у головы света почти нет, пик в ~4 толщинах позади, к ~32 гаснет; полуширина растёт клином.
fn tail(len: i32, t: f32, c: Col, a: f32) -> Rc<Img> {
    let key = (len, (t * 10.0) as i32, [0, 1, 2].map(|i| (c[i] * 255.0).round() as u8), (a * 100.0).round() as i32);
    TAILS.with_borrow_mut(|m| {
        if m.len() > 64 { m.clear(); }
        m.entry(key).or_insert_with(|| {
            let reach = 0.5 * t + 0.14 * len as f32;
            let (w, h) = (len.max(1) as usize, ((2.0 * (reach * 2.2 + t)) as usize).max(1));
            let mut px = vec![0u8; w * h * 4];
            for x in 0..w {
                let d = (w - 1 - x) as f32;
                let half = 0.5 * t + 0.14 * d;
                let along = 0.68 * (1.0 - (-d / (1.2 * t)).exp()) * (-(d - 3.5 * t).max(0.0) / (9.0 * t)).exp() * ((len as f32 - d) / (3.0 * t)).clamp(0.0, 1.0);
                for y in 0..h {
                    let v = (a * along * (-0.693 * ((y as f32 - (h - 1) as f32 / 2.0) / half).powi(2)).exp()).clamp(0.0, 1.0);
                    let i = (y * w + x) * 4;
                    for k in 0..3 { px[i + k] = (v * c[2 - k] * 255.0).round() as u8; }
                    px[i + 3] = (v * 255.0).round() as u8;
                }
            }
            Rc::new(Img::new(Pic { w: w as u32, h: h as u32, px }))
        }).clone()
    })
}
/// frac — пройдено, m — 0 комета, 1 точка, glow — цвет света.
pub fn draw(p: &Paint, bar: R, frac: f32, fg: Col, m: f32, glow: Option<Col>) {
    let (h, rr, frac, m) = (bar.h, bar.h / 2.0, frac.clamp(0.0, 1.0), m.clamp(0.0, 1.0));
    let c = |a: f32| [fg[0], fg[1], fg[2], a];
    let (hx, cy) = (bar.x + rr + (bar.w - h) * frac, bar.cy());
    p.round(bar, rr, c(0.18));
    let g = glow.unwrap_or(fg);
    let light = (g[0].max(g[1]).max(g[2]) + g[0].min(g[1]).min(g[2])) / 2.0;
    let a = (1.0 - m) * if light < 0.5 { 0.5 } else { 1.0 };
    let len = (32.0 * h).min((hx - bar.x).max(0.0) + 2.0 * h);
    if len > 4.0 && a > 0.01 {
        let i = tail(len.round() as i32, h, g, a);
        p.image(&i, r(hx + rr - len, cy - i.h as f32 / 2.0, len, i.h as f32), None);
    }
    let w = hx + rr - bar.x;
    let (k0, k1) = ((1.0 - 12.0 * h / w.max(1.0)).max(0.0), (1.0 - 5.0 * h / w.max(1.0)).max(0.0));
    p.shade(r(bar.x, bar.y, w, h), rr, (bar.x, 0.0), (bar.x + w, 0.0), &[(0.0, c(0.66 + 0.34 * m)), (k0, c(0.66 + 0.34 * m)), (k1, c(0.9 + 0.1 * m)), (1.0, c(1.0))]);
    if m > 0.0 { p.dot((hx, cy), rr + (6.5 - rr) * m, fg); }
}
