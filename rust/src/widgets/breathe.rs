//! Дыхание: минута спокойного дыхания.
use super::*;
use crate::paint::*;
use std::time::Instant;
const PHASES: [(f32, &str); 3] = [(4.0, "Вдох"), (4.0, "Пауза"), (7.0, "Выдох")];
const SESSION: f32 = 60.0;
#[derive(Default)]
pub struct Breathe { from: Option<Instant> }
fn breath(t: f32) -> (&'static str, f32, f32) {
    let mut t = t % 15.0;
    for (i, (sec, name)) in PHASES.iter().enumerate() {
        if t < *sec {
            let e = (1.0 - (std::f32::consts::PI * t / sec).cos()) / 2.0;
            return (name, [e, 1.0, 1.0 - e][i], sec - t);
        }
        t -= sec;
    }
    ("Выдох", 0.0, 0.0)
}
impl Widget for Breathe {
    fn key(&self) -> &'static str { "breathe" }
    fn title(&self) -> &'static str { "Дыхание" }
    fn about(&self) -> &'static str { "Минута спокойного дыхания: клик — начать" }
    fn size(&self, _: &Store) -> (f32, f32) { grid(1, 1) }
    fn every(&self, _: &Store) -> Duration { Duration::from_millis(if self.from.is_some() { 33 } else { 1000 }) }
    fn tick(&mut self, _: &mut Store) -> bool {
        if self.from.is_some_and(|t| t.elapsed().as_secs_f32() >= SESSION) { self.from = None; return true; }
        self.from.is_some()
    }
    fn tap(&mut self, _: (f32, f32), _: &mut Store) -> bool { self.from = if self.from.is_none() { Some(Instant::now()) } else { None }; true }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let q = p.card.w * 0.27;
        let c = (p.card.cx(), 14.0 + q);
        let t = self.from.map(|t| t.elapsed().as_secs_f32().min(SESSION));
        let (name, size, big) = match t { None => (st.tr("дыхание"), 0.0, "1:00".into()), Some(t) => { let (n, s, l) = breath(t); (st.tr(n).to_lowercase(), s, (l.ceil() as i32).to_string()) } };
        p.ring(c, q, size, rgb(0x2dd4bf), GREEN, 11.0);
        p.text(r(c.0 - q, c.1 - q * 0.4, 2.0 * q, q * 0.6), &big, p.fg, (q * 0.5).floor(), Font::Num, Al::Center);
        p.text(r(c.0 - q, c.1 + q * 0.22, 2.0 * q, 18.0), &name, p.dim, 12.0, Font::Ui, Al::Center);
        let y = p.card.h - 26.0;
        p.round_button((c.0, y), 19.0, if t.is_some() { "stop" } else { "play" }, Some(p.accent));
        if let Some(t) = t {
            let left = (SESSION - t) / SESSION;
            p.bar(r(16.0, y - 2.0, c.0 - 45.0, 4.0), left, rgb(0x2dd4bf));
            p.text(r(c.0 + 29.0, y - 8.0, p.card.w - 16.0 - c.0 - 29.0, 16.0), &format!("{} {}", (left * SESSION).ceil(), st.tr("с")), p.dim, 11.0, Font::Ui, Al::Right);
        }
    }
}
