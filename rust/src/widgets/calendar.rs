//! Календарь: месяц, неделя или один сегодняшний день.
use super::*;
use crate::paint::*;
const MONTHS: [&str; 12] = ["Январь", "Февраль", "Март", "Апрель", "Май", "Июнь", "Июль", "Август", "Сентябрь", "Октябрь", "Ноябрь", "Декабрь"];
const LONG: [&str; 7] = ["Понедельник", "Вторник", "Среда", "Четверг", "Пятница", "Суббота", "Воскресенье"];
#[derive(Default)]
pub struct Calendar { day: i64, offset: i32 }
fn cell(p: &Paint, q: R, day: i32, now: bool, px: f32, c: Col) {
    if now { p.dot((q.cx(), q.cy()), (q.w.min(q.h) - 4.0) / 2.0, p.accent); }
    p.text(q, &day.to_string(), if now { [1.0; 4] } else { c }, px, if now { Font::Bold } else { Font::Ui }, Al::Center);
}
impl Widget for Calendar {
    fn key(&self) -> &'static str { "calendar" }
    fn title(&self) -> &'static str { "Календарь" }
    fn about(&self) -> &'static str { "Месяц, сегодня — синим" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("month", "Месяц"), ("week", "Неделя"), ("today", "Сегодня")] }
    fn size(&self, st: &Store) -> (f32, f32) { match shape(self, st).as_str() { "week" => grid(2, 1), "today" => grid(1, 1), _ => grid(2, 2) } }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(30) }
    fn tick(&mut self, _: &mut Store) -> bool { let d = today(); std::mem::replace(&mut self.day, d) != d }
    fn wheel(&mut self, up: bool, st: &mut Store) -> bool { if shape(self, st) != "month" { return false; } self.offset += if up { -1 } else { 1 }; true }
    fn click(&mut self, at: (f32, f32), _: &mut Store) -> Hit { if self.offset != 0 && at.1 < 40.0 { self.offset = 0; Hit::Used } else { Hit::No } }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (x, top, w, bottom) = (18.0, 14.0, p.card.w - 36.0, p.card.h - 16.0);
        let (dim, red) = (alpha(p.fg, 130.0), alpha(RED, 210.0));
        let now = today();
        let (ty, tm, td) = date_of(now);
        let cw = w / 7.0;
        match shape(self, st).as_str() {
            "today" => {
                let d = wday(now);
                let h = bottom - top;
                p.text(r(x, top, w, 22.0), &st.tr(LONG[d]), if d >= 5 { red } else { p.accent }, 16.0, Font::Semi, Al::Left);
                p.text(r(x, top + 18.0, w, h - 44.0), &td.to_string(), p.fg, (h * 0.58).floor(), Font::Num, Al::Left);
                p.text(r(x, bottom - 22.0, w, 22.0), &format!("{} {ty}", st.tr(MONTHS[tm as usize - 1])), dim, 13.0, Font::Ui, Al::Left);
            }
            "week" => {
                p.text(r(x, top, w, 22.0), &st.tr(MONTHS[tm as usize - 1]), p.fg, 15.0, Font::Semi, Al::Left);
                p.text(r(x, top, w, 22.0), &ty.to_string(), dim, 15.0, Font::Semi, Al::Right);
                for i in 0..7 {
                    let day = now - wday(now) as i64 + i as i64;
                    let cx = x + i as f32 * cw;
                    p.text(r(cx, top + 30.0, cw, 16.0), &st.tr(DAYS[i]), if i >= 5 { red } else { dim }, 11.0, Font::Semi, Al::Center);
                    cell(p, r(cx, top + 48.0, cw, bottom - top - 48.0), date_of(day).2, day == now, 15.0, if i >= 5 { red } else { p.fg });
                }
            }
            _ => {
                let m = ty * 12 + tm - 1 + self.offset;
                let (y, m) = (m.div_euclid(12), m.rem_euclid(12) + 1);
                p.text(r(x, top, w, 24.0), &st.tr(MONTHS[m as usize - 1]), p.fg, 17.0, Font::Semi, Al::Left);
                p.text(r(x, top, w, 24.0), &y.to_string(), if self.offset != 0 { p.accent } else { dim }, 17.0, Font::Semi, Al::Right);
                let top = top + 34.0;
                for (i, d) in DAYS.iter().enumerate() { p.text(r(x + i as f32 * cw, top, cw, 18.0), &st.tr(d), if i >= 5 { red } else { dim }, 11.0, Font::Semi, Al::Center); }
                let first = days(y, m, 1);
                let n = days(if m == 12 { y + 1 } else { y }, m % 12 + 1, 1) - first;
                let shift = wday(first) as i64;
                let rh = (bottom - top - 22.0) / ((shift + n + 6) / 7).max(5) as f32;
                for d in 0..n {
                    let (row, col) = ((shift + d) / 7, (shift + d) % 7);
                    cell(p, r(x + col as f32 * cw, top + 22.0 + row as f32 * rh, cw, rh), d as i32 + 1, first + d == now, 14.0, if col >= 5 { red } else { p.fg });
                }
            }
        }
    }
}
