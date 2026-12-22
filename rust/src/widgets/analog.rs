//! Стрелочные часы: плавная секундная стрелка.
use super::*;
use crate::paint::*;
pub struct Analog;
const K: &str = "analog";
impl Widget for Analog {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Циферблат" }
    fn about(&self) -> &'static str { "Стрелочные часы, плавная секундная" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("classic", "Классика"), ("minimal", "Минимал")] }
    fn size(&self, _: &Store) -> (f32, f32) { grid(1, 1) }
    fn every(&self, _: &Store) -> Duration { Duration::from_millis(33) }
    fn tick(&mut self, _: &mut Store) -> bool { true }
    fn double(&mut self, _: &mut Store) { crate::win::open("ms-clock:"); }
    fn menu(&self, st: &Store) -> Vec<Menu> { vec![tz_menu(st, K)] }
    fn command(&mut self, id: u32, st: &mut Store) { tz_command(st, K, id); }
    fn answer(&mut self, _: u32, t: String, st: &mut Store) { tz_answer(st, K, &t); }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let c = (p.card.cx(), p.card.cy());
        let q = p.card.w.min(p.card.h) / 2.0 - 14.0;
        let at = |deg: f32, len: f32| { let (s, k) = deg.to_radians().sin_cos(); (c.0 + s * len, c.1 - k * len) };
        if shape(self, st) == "minimal" {
            for i in 0..12 { let big = i % 3 == 0; p.dot(at(i as f32 * 30.0, q - 6.0), if big { 4.5 } else { 3.0 }, alpha(p.fg, if big { 255.0 } else { 150.0 })); }
        } else {
            for i in 0..60 {
                let big = i % 5 == 0;
                let a = i as f32 * 6.0;
                p.line(at(a, q - if big { 12.0 } else { 6.0 }), at(a, q), alpha(p.fg, if big { 230.0 } else { 80.0 }), if big { 2.4 } else { 1.2 }, false);
            }
            for (n, a) in [("12", 0.0), ("3", 90.0), ("6", 180.0), ("9", 270.0)] {
                let o = at(a, q * 0.7);
                p.text(r(o.0 - 20.0, o.1 - 14.0, 40.0, 28.0), n, p.fg, (q * 0.24).floor(), Font::Num, Al::Center);
            }
        }
        hands(p, c, q, zoned(st, K), 1.0);
    }
}
/// Стрелки с тенью; k — толщина (у метеочасов крупнее).
pub fn hands(p: &Paint, c: (f32, f32), q: f32, (n, s): (Now, f64), k: f32) {
    let s = s as f32;
    let m = n.m as f32 + s / 60.0;
    let h = (n.h % 12) as f32 + m / 60.0;
    let hand = |deg: f32, len: f32, w: f32, col: Col, tail: f32| p.put_at(c.0, c.1, 1.0, deg, || {
        p.line((1.2, tail + 2.0), (1.2, -len + 2.0), [0.0, 0.0, 0.0, 70.0 / 255.0], w + 1.0, false);
        p.line((0.0, tail), (0.0, -len), col, w, false);
    });
    hand(h * 30.0, q * 0.5, 6.0 * k, p.fg, 0.0);
    hand(m * 6.0, q * 0.78, 4.0 * k, p.fg, 0.0);
    hand(s * 6.0, q * 0.9, 1.8 * k, p.accent, q * 0.18);
    p.dot(c, 6.0, p.accent);
    p.dot(c, 2.6, if p.dark { rgb(0x1d1d22) } else { [1.0; 4] });
}
