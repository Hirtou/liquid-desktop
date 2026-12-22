//! Луна: фаза, освещённость, сколько до полнолуния. Без интернета.
use super::*;
use crate::paint::*;
const MONTH: f64 = 29.530588853;
const PHASES: [(f64, &str); 9] = [(1.0, "Новолуние"), (6.4, "Растущий серп"), (8.4, "Первая четверть"), (13.8, "Растущая луна"), (15.8, "Полнолуние"), (21.1, "Убывающая луна"), (23.1, "Последняя четверть"), (28.5, "Убывающий серп"), (99.0, "Новолуние")];
#[derive(Default)]
pub struct Moon { pic: Option<(i64, bool, Img)> }
fn age() -> f64 { ((unix() - 947182440.0) / 86400.0).rem_euclid(MONTH) } // новолуние 6 января 2000, 18:14 UTC
fn picture(age: f64, n: u32, dark: bool) -> Pic {
    let th = 2.0 * std::f64::consts::PI * age / MONTH;
    let k = th.cos() as f32;
    let mut px = vec![0u8; (n * n * 4) as usize];
    for i in 0..n * n {
        let (x, y) = (((i % n) as f32 + 0.5) / n as f32 * 2.0 - 1.0, ((i / n) as f32 + 0.5) / n as f32 * 2.0 - 1.0);
        let d2 = x * x + y * y;
        let s = (1.0 - y * y).max(0.0).sqrt();
        let lit = if th < std::f64::consts::PI { x >= k * s } else { x <= -k * s }; // растущая — свет справа
        let c = if lit { [242.0, 238.0, 226.0] } else if dark { [58.0, 60.0, 70.0] } else { [150.0, 152.0, 160.0f32] };
        let a = ((1.0 - d2.sqrt()) * n as f32 / 2.0 + 0.5).clamp(0.0, 1.0);
        let m = (1.05 - d2 * 0.35).clamp(0.0, 1.0) * a;
        for j in 0..3 { px[(i * 4) as usize + j] = (c[2 - j] * m).round() as u8; }
        px[(i * 4) as usize + 3] = (a * 255.0).round() as u8;
    }
    Pic { w: n, h: n, px }
}
impl Widget for Moon {
    fn key(&self) -> &'static str { "moon" }
    fn title(&self) -> &'static str { "Луна" }
    fn about(&self) -> &'static str { "Фаза луны и сколько до полнолуния" }
    fn size(&self, _: &Store) -> (f32, f32) { grid(1, 1) }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(600) }
    fn tick(&mut self, _: &mut Store) -> bool { true }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (x, top, w, bottom, size) = (16.0, 14.0, p.card.w - 32.0, p.card.h - 14.0, 72.0);
        let a = age();
        let id = (a * 100.0).round() as i64;
        if self.pic.as_ref().is_none_or(|q| (q.0, q.1) != (id, p.dark)) { self.pic = Some((id, p.dark, Img::new(picture(a, 144, p.dark)))); }
        p.image(&self.pic.as_ref().unwrap().2, r(x + w - size, top, size, size), None);
        p.text(r(x, top, w, 20.0), &st.tr("Луна"), p.fg, 15.0, Font::Semi, Al::Left);
        let light = (1.0 - (2.0 * std::f64::consts::PI * a / MONTH).cos()) / 2.0;
        p.text(r(x, top + 26.0, w - size, 32.0), &format!("{:.0}%", light * 100.0), p.fg, 26.0, Font::Num, Al::Left);
        p.text(r(x, top + 56.0, w - size, 14.0), &st.tr("освещена"), p.dim, 11.0, Font::Ui, Al::Left);
        p.text(r(x, bottom - 38.0, w, 18.0), &st.tr(PHASES.iter().find(|q| a < q.0).unwrap().1), p.fg, 13.0, Font::Semi, Al::Left);
        let full = (MONTH / 2.0 - a).rem_euclid(MONTH);
        let s = if full < 0.5 || a > MONTH - 0.5 || a < 0.5 { st.tr("сегодня") }
            else if a < MONTH / 2.0 { st.trf("до полнолуния {:.0f} дн", &[&format!("{full:.0}")]) } else { st.trf("до новолуния {:.0f} дн", &[&format!("{:.0}", MONTH - a)]) };
        p.text(r(x, bottom - 18.0, w, 16.0), &s, p.dim, 11.0, Font::Ui, Al::Left);
    }
}
