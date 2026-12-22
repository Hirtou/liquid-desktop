//! Прогресс: сколько прошло от года (кольцо), дня, недели и месяца.
use super::*;
use crate::paint::*;
#[derive(Default)]
pub struct Progress { last: Now }
const YEAR: Col = rgb(0xfbbf24);
fn leap(y: i32) -> bool { y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) }
fn days(y: i32, m: i32) -> i32 { match m { 2 => 28 + leap(y) as i32, 4 | 6 | 9 | 11 => 30, _ => 31 } }
/// Доли дня, недели, месяца, года и сколько дней осталось.
fn fractions(n: Now) -> (f32, f32, f32, f32, i32) {
    let day = (n.h * 3600 + n.m * 60 + n.s) as f32 / 86400.0;
    let number: i32 = (1..n.month).map(|m| days(n.year, m)).sum::<i32>() + n.day;
    let total = 365 + leap(n.year) as i32;
    (day, (n.wday as f32 + day) / 7.0, ((n.day - 1) as f32 + day) / days(n.year, n.month) as f32, ((number - 1) as f32 + day) / total as f32, total - number)
}
impl Widget for Progress {
    fn key(&self) -> &'static str { "progress" }
    fn title(&self) -> &'static str { "Прогресс" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("full", "Полный"), ("ring", "Кольцо")] }
    fn size(&self, st: &Store) -> (f32, f32) { if shape(self, st) == "ring" { grid(1, 1) } else { grid(2, 1) } }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(60 - now().s.min(59) as u64) }
    fn tick(&mut self, _: &mut Store) -> bool { let n = Now { s: 0, ..now() }; std::mem::replace(&mut self.last, n) != n }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let n = now();
        let (day, week, month, year, left) = fractions(n);
        let side = p.card.h - 28.0;
        let (c, rad) = ((14.0 + side / 2.0, 14.0 + side / 2.0), side / 2.0 - 10.0);
        p.ring(c, rad, year, YEAR, rgb(0xff8a3d), 12.0);
        p.text(r(c.0 - rad, c.1 - rad * 0.36, 2.0 * rad, rad * 0.55), &format!("{:.0}%", year * 100.0), p.fg, (rad * 0.5).floor(), Font::Num, Al::Center);
        p.text(r(c.0 - rad, c.1 + rad * 0.22, 2.0 * rad, 16.0), &n.year.to_string(), p.dim, 11.0, Font::Ui, Al::Center);
        if shape(self, st) == "ring" { return; }
        let x = 14.0 + side + 16.0;
        let w = p.card.w - 16.0 - x;
        let cw = p.chip(&st.trf("ещё {} дн", &[&left.to_string()]), YEAR);
        p.text(r(x, 14.0, w - cw - 6.0, 22.0), &st.tr("Прогресс"), p.fg, 16.0, Font::Semi, Al::Left);
        for (i, (name, f, col)) in [("День", day, 0x60a5fa), ("Неделя", week, 0xa78bfa), ("Месяц", month, 0xf472b6)].into_iter().enumerate() {
            let y = 46.0 + i as f32 * 36.0;
            p.text(r(x, y, w, 16.0), &st.tr(name), p.fg, 12.0, Font::Ui, Al::Left);
            p.text(r(x, y, w, 16.0), &format!("{:.0}%", f * 100.0), p.dim, 12.0, Font::Ui, Al::Right);
            p.bar(r(x, y + 19.0, w, 6.0), f, rgb(col));
        }
    }
}
