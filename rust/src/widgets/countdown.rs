//! Отсчёт до события; без своего события — до Нового года.
use super::*;
use super::focus::plural;
use crate::paint::*;
use serde_json::Value;
pub struct Countdown;
const K: &str = "countdown";
const MONTHS: [&str; 12] = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
// узор снега — тот же, что в версии на Python
const FLAKES: [(f32, f32, f32, f32); 34] = [(0.3948, 0.0435, 2.51, 172.0), (0.058, 0.4567, 1.52, 114.0), (0.4182, 0.2166, 1.05, 99.0), (0.5655, 0.8527, 1.0, 198.0), (0.3967, 0.8786, 1.88, 105.0), (0.1332, 0.3772, 1.85, 101.0), (0.5603, 0.6138, 1.87, 120.0), (0.6389, 0.3352, 1.89, 116.0), (0.619, 0.4468, 1.86, 106.0), (0.4656, 0.8311, 2.22, 199.0), (0.7944, 0.6291, 1.41, 182.0), (0.3002, 0.4456, 1.04, 152.0), (0.2879, 0.8822, 2.14, 177.0), (0.165, 0.3079, 1.77, 120.0), (0.962, 0.0699, 1.62, 215.0), (0.3502, 0.447, 1.48, 170.0), (0.0936, 0.2429, 1.02, 206.0), (0.7015, 0.5824, 1.0, 106.0), (0.3858, 0.6018, 1.38, 204.0), (0.3555, 0.5498, 2.5, 95.0), (0.7682, 0.1164, 1.0, 216.0), (0.9168, 0.4469, 1.58, 153.0), (0.5494, 0.795, 1.66, 132.0), (0.2784, 0.3738, 2.37, 200.0), (0.3804, 0.2077, 2.06, 181.0), (0.232, 0.21, 1.2, 111.0), (0.1823, 0.2537, 2.31, 214.0), (0.3693, 0.5097, 1.61, 127.0), (0.5155, 0.5558, 2.07, 122.0), (0.871, 0.8567, 1.68, 103.0), (0.3941, 0.4334, 1.58, 190.0), (0.0673, 0.1879, 1.01, 192.0), (0.6007, 0.0921, 1.09, 131.0), (0.9489, 0.5524, 1.81, 128.0)];
const STARS: [(f32, f32, f32); 5] = [(0.1563, 0.2089, 5.13), (0.6075, 0.6724, 5.81), (0.4793, 0.1515, 5.46), (0.8823, 0.3778, 4.94), (0.2153, 0.5448, 6.22)];
fn event(st: &Store) -> (String, i64, i64, bool) {
    let now = today();
    if let Some(d) = from_iso(&st.str(K, "date", "")) { return (st.str(K, "name", &st.tr("Событие")), d, from_iso(&st.str(K, "start", "")).unwrap_or(now), false); }
    let y = date_of(now).0;
    (st.tr("Новый год"), days(y + 1, 1, 1), days(y, 1, 1), true)
}
fn snow(p: &Paint, t: R) {
    p.clip_round(t, 22.0, || {
        for (x, y, s, a) in FLAKES { p.dot((t.x + x * t.w, t.y + y * t.h), s, alpha([1.0; 4], a)); }
        for (x, y, s) in STARS {
            let c = (t.x + x * t.w, t.y + y * t.h);
            for k in 0..3 { let (b, a) = (k as f32 * std::f32::consts::FRAC_PI_3).sin_cos(); p.line((c.0 - a * s, c.1 - b * s), (c.0 + a * s, c.1 + b * s), alpha([1.0; 4], 200.0), 1.3, false); }
        }
        let y = t.bottom() - t.h * 0.06;
        let w = t.w / 4.0;
        let v: Vec<_> = (0..4).map(|i| { let (x, up) = (t.x + i as f32 * w, t.h * if i % 2 == 1 { 0.04 } else { 0.025 }); [(x + w * 0.3, y - up), (x + w * 0.7, y - up), (x + w, y)] }).collect();
        p.fill(&p.path((t.x, y), &v, &[(t.right(), t.bottom()), (t.x, t.bottom())], true), alpha([1.0; 4], 235.0));
    });
}
impl Widget for Countdown {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Отсчёт" }
    fn about(&self) -> &'static str { "Сколько дней до события" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("full", "Полный"), ("tile", "Плитка")] }
    fn size(&self, st: &Store) -> (f32, f32) { if shape(self, st) == "tile" { grid(1, 1) } else { grid(2, 1) } }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(60 - now().s.min(59) as u64) }
    fn tick(&mut self, _: &mut Store) -> bool { true }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        let mut v = vec![item(st.tr("Своё событие…"), false, 1)];
        if st.get(K, "date").is_some() { v.push(item(st.tr("Вернуть Новый год"), false, 2)); }
        v
    }
    fn command(&mut self, id: u32, st: &mut Store) {
        if id == 1 { crate::ask::text(K, 1, &st.tr("Отсчёт"), &st.tr("Что ждём?"), &st.str(K, "name", &st.tr("День рождения")), false); return; }
        for k in ["name", "date", "date_text", "start"] { st.set(K, k, Value::Null); }
        st.save();
    }
    fn answer(&mut self, id: u32, t: String, st: &mut Store) {
        let t = t.trim();
        if id == 1 {
            if t.is_empty() { return; }
            st.set(K, "asked", t.into()); // название ждёт даты
            crate::ask::text(K, 2, &st.tr("Отсчёт"), &st.tr("Когда? (ДД.ММ.ГГГГ)"), &st.str(K, "date_text", ""), false);
            return;
        }
        let v: Vec<i32> = t.split('.').filter_map(|x| x.parse().ok()).collect();
        let day = match v[..] { [d, m, y] if (1..=12).contains(&m) && (1000..=9999).contains(&y) => Some(days(y, m, d)).filter(|n| date_of(*n) == (y, m, d)), _ => None };
        let Some(day) = day else { crate::ask::info(&st.tr("Отсчёт"), &st.tr("Дата в виде 25.12.2026")); return };
        let name = st.str(K, "asked", "");
        for (k, v) in [("name", name.into()), ("date", iso(day).into()), ("date_text", t.into()), ("start", iso(today()).into()), ("asked", Value::Null)] { st.set(K, k, v); }
        st.save();
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (name, target, start, ny) = event(st);
        let (c1, c2, ac) = if ny { (rgb(0x22a06b), rgb(0x0b5a55), rgb(0xffcf5a)) } else { (rgb(0xff8a5c), rgb(0xe5486b), rgb(0xff8a5c)) };
        let (n, t0) = (now(), today());
        let left = target - t0;
        let hours = (left * 24 - n.h as i64 - if n.m > 0 || n.s > 0 { 1 } else { 0 }).max(0);
        let word = |n: i64, a, b, c| st.tr(plural(n, a, b, c));
        let t = r(14.0, 14.0, p.card.h - 28.0, p.card.h - 28.0);
        p.shade(t, 22.0, (t.x, t.y), (t.right(), t.bottom()), &[(0.0, c1), (1.0, c2)]);
        if ny { snow(p, t); }
        let w1 = [1.0; 4];
        p.text(r(t.x, t.y - 12.0, t.w, t.h), &left.abs().to_string(), w1, (t.h * if left < 1000 { 0.44 } else { 0.32 }).floor(), Font::Num, Al::Center);
        let label = if left == 0 { st.tr("сегодня!") } else { word(left, "день", "дня", "дней") + &if left < 0 { st.tr(" назад") } else { String::new() } };
        p.text(r(t.x, t.bottom() - 40.0, t.w, 20.0), &label, w1, 13.0, Font::Semi, Al::Center);
        if shape(self, st) == "tile" { p.text(r(t.x + 12.0, t.y + 10.0, t.w - 24.0, 18.0), &name, w1, 12.0, Font::Semi, Al::Center); return; }
        let x = t.right() + 16.0;
        let w = p.card.w - 16.0 - x;
        let cw = p.chip(&st.tr(if left == 0 { "сегодня!" } else if left < 0 { "прошло" } else { "осталось" }), ac);
        p.text(r(x, 14.0, w - cw - 8.0, 22.0), &name, p.fg, 16.0, Font::Semi, Al::Left);
        let (y, m, d) = date_of(target);
        p.text(r(x, 38.0, w, 18.0), &format!("{d} {} {y}, {}", st.tr(MONTHS[m as usize - 1]), st.tr(DAYS[wday(target)])), p.dim, 12.0, Font::Ui, Al::Left);
        let k = ((t0 - start) as f32 / (target - start).max(1) as f32).clamp(0.0, 1.0);
        p.round(r(x, 68.0, w, 6.0), 3.0, alpha(p.fg, 35.0));
        p.shade(r(x, 68.0, (w * k).max(6.0), 6.0), 3.0, (x, 0.0), (x + w, 0.0), &[(0.0, c1), (1.0, if ny { ac } else { c2 })]);
        p.text(r(x, 78.0, w, 16.0), &st.trf("пройдено {:.0f}%", &[&format!("{:.0}", k * 100.0)]), p.dim, 12.0, Font::Ui, Al::Left);
        let weeks = left.max(0) / 7;
        for (i, (v, s)) in [(weeks, word(weeks, "неделя", "недели", "недель")), (hours, word(hours, "час", "часа", "часов"))].into_iter().enumerate() {
            let cx = x + i as f32 * w / 2.0;
            p.text(r(cx, p.card.h - 46.0, w / 2.0, 22.0), &thousands(&v.to_string(), " "), p.fg, 18.0, Font::Num, Al::Left);
            p.text(r(cx, p.card.h - 26.0, w / 2.0, 14.0), &s, p.dim, 12.0, Font::Ui, Al::Left);
        }
    }
}
