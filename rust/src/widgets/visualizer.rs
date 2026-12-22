//! Визуализатор: спектр того, что сейчас играет в Windows. Звук снимается, только пока виджет виден.
use super::*;
use crate::{media, paint::*, spectrum};
use std::sync::Arc;
use std::time::Instant;
#[derive(Default)]
pub struct Visualizer { lv: Vec<f32>, pk: Vec<f32>, max: Vec<f32>, gain: f32, last: Option<Instant>, on: bool, quiet: bool, drawn: (bool, u32), ver: u32, track: String, artist: String, src: Option<Arc<Pic>>, cover: Option<Img>, demo: bool }
fn count(s: &str) -> usize { match s { "circle" => 48, "wave" => 40, "wide" => 44, _ => 16 } }
impl Visualizer {
    /// Показать неподвижный красивый спектр (каталог).
    pub fn demo() -> Visualizer { Visualizer { demo: true, ..Default::default() } }
    fn step(&mut self, raw: &[f32], dt: f32) {
        if self.lv.len() != raw.len() { let n = raw.len(); (self.lv, self.pk, self.max, self.gain) = (vec![0.0; n], vec![0.0; n], vec![0.2; n], 0.6); }
        // басы громче у любой музыки: каждая полоса мерится своим недавним максимумом, плюс общее усиление
        let top = raw.iter().fold(0.0f32, |a, b| a.max(*b));
        if top > 0.05 { self.gain += ((0.9 / top).clamp(0.8, 2.2) - self.gain) * (dt * 1.5).min(1.0); }
        for (i, v) in raw.iter().enumerate() {
            self.max[i] = v.max(self.max[i] * (1.0 - (dt * 0.4).min(0.5)));
            let t = (0.55 * v / self.max[i].max(0.18) * 0.92 + 0.45 * v * self.gain).clamp(0.0, 1.0);
            self.lv[i] += (t - self.lv[i]) * (dt * if t > self.lv[i] { 28.0 } else { 7.0 }).min(1.0);
            self.pk[i] = self.lv[i].max(self.pk[i] - dt * 0.6);
        }
    }
    fn disc(&self, p: &Paint, q: R, rad: f32) {
        if let Some(c) = &self.cover { return p.cover(c, q, rad); }
        p.shade(q, rad, (0.0, q.y), (0.0, q.bottom()), &[(0.0, lighter(p.accent, 1.15)), (1.0, darker(p.accent, 1.5))]);
        let (bw, gap) = (q.w * 0.085, q.w * 0.055);
        for i in 0..5 {
            let h = q.h * (0.15 + 0.4 * self.lv[i * (self.lv.len() - 1) / 4]);
            p.round(r(q.cx() - (5.0 * bw + 4.0 * gap) / 2.0 + i as f32 * (bw + gap), q.cy() - h / 2.0, bw, h), bw / 2.0, [1.0; 4]);
        }
    }
}
impl Widget for Visualizer {
    fn key(&self) -> &'static str { "visualizer" }
    fn title(&self) -> &'static str { "Визуализатор" }
    fn about(&self) -> &'static str { "Спектр музыки, которая играет на компьютере: столбики, круг или волна" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("bars", "Столбики"), ("circle", "Круг"), ("wave", "Волна"), ("wide", "Широкие столбики")] }
    fn size(&self, st: &Store) -> (f32, f32) { match shape(self, st).as_str() { "circle" => grid(2, 2), "wave" | "wide" => grid(4, 1), _ => grid(2, 1) } }
    fn seen(&mut self, on: bool) { if on != self.on { self.on = on; if on { spectrum::acquire(); media::start(); } else { spectrum::release(); } } }
    fn leave(&mut self, _: &mut Store) { self.seen(false); }
    fn every(&self, _: &Store) -> Duration { Duration::from_millis(if self.quiet { 250 } else { 33 }) }
    fn tick(&mut self, st: &mut Store) -> bool {
        let dt = self.last.replace(Instant::now()).map_or(0.03, |t| t.elapsed().as_secs_f32()).min(0.1);
        let n = count(&shape(self, st));
        let raw = if self.on { spectrum::bands(n, 40.0, 11000.0) } else { vec![0.0; n] };
        self.step(&raw, dt);
        let was = self.quiet;
        self.quiet = (!self.on || spectrum::silent()) && self.lv.iter().chain(&self.pk).all(|v| *v < 0.01);
        !(was && self.quiet)
    }
    fn woke(&mut self, _: &mut Store) -> bool {
        let (v, s) = media::get();
        if v == self.ver { return false; }
        self.ver = v;
        let (t, a, c) = s.map(|s| (s.title.clone(), s.artist.clone(), s.cover.clone())).unwrap_or_default();
        let same = match (&c, &self.src) { (Some(a), Some(b)) => Arc::ptr_eq(a, b), (None, None) => true, _ => false };
        if same && t == self.track && a == self.artist { return false; }
        if !same { self.cover = c.as_ref().map(|c| Img::new((**c).clone())); self.src = c; }
        (self.track, self.artist) = (t, a);
        true
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let s = shape(self, st);
        let n = count(&s);
        if self.demo {
            self.lv = (0..n).map(|i| { let x = i as f32 / (n - 1) as f32; (0.25 + 0.55 * (-((x - 0.18) / 0.16).powi(2)).exp() + 0.3 * (-((x - 0.55) / 0.2).powi(2)).exp() + 0.12 * (x * 31.0).sin().powi(2)).clamp(0.05, 0.95) }).collect();
            self.pk = self.lv.clone();
        } else if self.lv.len() != n { self.step(&vec![0.0; n], 0.0); }
        let on = self.demo || (self.on && !spectrum::silent()) || self.lv.iter().any(|v| *v > 0.02);
        self.drawn = (on, self.ver);
        let title = if !self.track.is_empty() { self.track.clone() } else { st.tr(if on { "Звук компьютера" } else { "Ничего не играет" }) };
        let artist = if !self.artist.is_empty() || !self.track.is_empty() { self.artist.clone() } else { st.tr(if on { "спектр того, что играет" } else { "включи музыку или видео" }) };
        let cw = p.chip(&st.tr(if on { "играет" } else { "тишина" }), if on { GREEN } else { GRAY });
        let (a1, a2) = (p.accent, p.accent2);
        if s == "circle" {
            p.text(r(18.0, 14.0, p.card.w - 36.0 - cw, 22.0), &st.tr("Визуализатор"), p.fg, 16.0, Font::Semi, Al::Left);
            let a = r(14.0, 46.0, p.card.w - 28.0, p.card.h - 46.0 - 62.0);
            let (c, rad) = ((a.cx(), a.cy()), a.w.min(a.h) / 2.0);
            let inner = rad * 0.5;
            let m = 2 * n;
            for i in 0..m {
                let v = self.lv[if i < n { i } else { m - 1 - i }];
                let (sn, cs) = (-std::f32::consts::FRAC_PI_2 + 2.0 * std::f32::consts::PI * i as f32 / m as f32).sin_cos();
                let (d0, d1) = (inner + 5.0, inner + 8.0 + v * (rad - inner - 8.0));
                p.line((c.0 + cs * d0, c.1 + sn * d0), (c.0 + cs * d1, c.1 + sn * d1), mix(a2, a1, (1.0 - 2.0 * i as f32 / m as f32).abs()), (std::f32::consts::PI * inner / m as f32).max(2.0), false);
            }
            let k = inner * (1.0 + 0.05 * self.lv[..n / 6].iter().sum::<f32>() / (n / 6) as f32);
            self.disc(p, r(c.0 - k, c.1 - k, 2.0 * k, 2.0 * k), k);
            p.circle(c, k, alpha([1.0; 4], 80.0), 1.2);
            p.text(r(18.0, p.card.h - 58.0, p.card.w - 36.0, 22.0), &title, p.fg, 15.0, Font::Semi, Al::Center);
            return p.text(r(18.0, p.card.h - 36.0, p.card.w - 36.0, 16.0), &artist, p.dim, 11.0, Font::Ui, Al::Center);
        }
        let t = r(14.0, 14.0, p.card.h - 28.0, p.card.h - 28.0);
        let x = t.right() + 16.0;
        let w = p.card.w - 18.0 - x;
        let a = r(x, 86.0, w, p.card.h - 18.0 - 86.0);
        p.text(r(x, 14.0, w - cw, 22.0), &st.tr(if s == "bars" { "Спектр" } else { "Визуализатор" }), p.fg, 16.0, Font::Semi, Al::Left);
        p.text(r(x, 42.0, w, 20.0), &title, p.fg, 14.0, Font::Semi, Al::Left);
        p.text(r(x, 62.0, w, 16.0), &artist, p.dim, 11.0, Font::Ui, Al::Left);
        self.disc(p, t, 22.0);
        if s == "wave" {
            p.line((a.x, a.cy()), (a.right(), a.cy()), p.track, 1.0, false);
            for (k, al) in [(1.0, 210.0), (0.55, 130.0)] {
                let at = |i: usize, s: f32| (a.x + a.w * i as f32 / (n - 1) as f32, a.cy() - s * self.lv[i] * a.h / 2.0 * k);
                let mut v: Vec<[(f32, f32); 3]> = vec![];
                let mut pos = (a.x, a.cy());
                let mut quad = |c: (f32, f32), e: (f32, f32)| { let t = |a: f32, b: f32| a + (b - a) * 2.0 / 3.0; v.push([(t(pos.0, c.0), t(pos.1, c.1)), (t(e.0, c.0), t(e.1, c.1)), e]); pos = e; };
                let mid = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                for (s, order) in [(1.0, (0..n).collect::<Vec<_>>()), (-1.0, (0..n).rev().collect())] {
                    let first = at(order[0], s);
                    quad(first, first);
                    for q in order.windows(2) { let (a, b) = (at(q[0], s), at(q[1], s)); quad(a, mid(a, b)); }
                    let l = at(order[n - 1], s);
                    quad(l, l);
                }
                p.fill_grad(&p.path((a.x, a.cy()), &v, &[], true), (a.x, 0.0), (a.right(), 0.0), &[(0.0, alpha(a1, al)), (1.0, alpha(a2, al))]);
            }
            return;
        }
        let bw = ((w - 3.0 * (n - 1) as f32) / n as f32).max(2.0);
        for (i, v) in self.lv.iter().enumerate() {
            let x = x + i as f32 * (bw + 3.0);
            p.round(r(x, a.y, bw, a.h), bw / 2.0, p.track);
            let h = (v * a.h).max(bw);
            p.shade(r(x, a.bottom() - h, bw, h), bw / 2.0, (0.0, a.bottom()), (0.0, a.y), &[(0.0, a1), (1.0, a2)]);
            if self.pk[i] > v + 0.03 { p.round(r(x, a.bottom() - self.pk[i] * a.h, bw, 2.5), 1.2, a2); }
        }
    }
}
