//! Часы: время и дата.
use super::*;
use crate::paint::*;
const LONG: [&str; 7] = ["понедельник", "вторник", "среда", "четверг", "пятница", "суббота", "воскресенье"];
const MONTHS: [&str; 12] = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
#[derive(Default)]
pub struct Clock { last: Now }
impl Widget for Clock {
    fn key(&self) -> &'static str { "clock" }
    fn title(&self) -> &'static str { "Часы" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("full", "С секундами"), ("big", "Крупные"), ("time", "Только время")] }
    fn size(&self, _: &Store) -> (f32, f32) { grid(2, 1) }
    fn double(&mut self, _: &mut Store) { crate::win::open("ms-clock:"); }
    fn menu(&self, st: &Store) -> Vec<Menu> { vec![tz_menu(st, "clock")] }
    fn command(&mut self, id: u32, st: &mut Store) { tz_command(st, "clock", id); self.last = Now::default(); }
    fn answer(&mut self, _: u32, t: String, st: &mut Store) { tz_answer(st, "clock", &t); self.last = Now::default(); }
    fn every(&self, _: &Store) -> Duration {
        // ровно к смене секунды, а не «раз в секунду примерно»
        Duration::from_secs_f64(1.003 - unix().fract())
    }
    fn tick(&mut self, st: &mut Store) -> bool {
        let mut n = zoned(st, "clock").0;
        if shape(self, st) != "full" { n.s = 0; }
        std::mem::replace(&mut self.last, n) != n
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (n, sh) = (zoned(st, "clock").0, shape(self, st));
        let (px, font, date) = match sh.as_str() { "big" => (78.0, Font::Semi, true), "time" => (60.0, Font::Light, false), _ => (52.0, Font::Light, true) };
        let s = if sh == "full" { format!("{:02}:{:02}:{:02}", n.h, n.m, n.s) } else { format!("{:02}:{:02}", n.h, n.m) };
        // секунды меряем нулями: иначе строка дёргалась бы вбок каждую секунду
        let wide = if sh == "full" { format!("{}:00", &s[..5]) } else { s.clone() };
        let (l, w) = (layout(&s, font, px, 400.0, false, false), layout(&wide, font, px, 400.0, false, false).w);
        // поля 12 и 16, остаток высоты строки делят поровну — как раскладка в версии на Python
        let all = p.card.h - 28.0;
        let row = if date { l.h.max(all / 2.0) } else { all };
        let y = 12.0 + (row - l.h) / 2.0;
        p.put(&l, p.card.cx() - w / 2.0, y, p.fg);
        if date {
            let d = format!("{}, {} {}", st.tr(LONG[n.wday as usize]), n.day, st.tr(MONTHS[n.month as usize - 1]));
            p.text(r(18.0, 12.0 + row, p.card.w - 36.0, all - row), &d, p.dim, 15.0, Font::Ui, Al::Center);
        }
    }
}
