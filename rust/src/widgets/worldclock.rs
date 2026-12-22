//! Мировое время: до пяти городов, разница, день и ночь.
use super::*;
use crate::paint::*;
use serde_json::json;
#[derive(Default)]
pub struct World { minute: i64 }
const K: &str = "worldclock";
fn list(st: &Store) -> Vec<String> {
    let v: Vec<String> = st.get(K, "cities").and_then(|v| v.as_array()).map(|v| v.iter().filter_map(|x| x.as_str()).filter(|x| cities().any(|c| c.0 == *x)).take(5).map(String::from).collect()).unwrap_or_default();
    if v.is_empty() { ["Москва", "Лондон", "Нью-Йорк", "Токио"].map(String::from).to_vec() } else { v }
}
fn hours(st: &Store, d: i32) -> String {
    if d.abs() < 36 { return st.tr("как у тебя"); }
    let h = d.abs() as f64 / 3600.0;
    st.trf("{}{:g} ч", &[if d > 0 { "+" } else { "−" }, &h.to_string()])
}
impl Widget for World {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Мировое время" }
    fn about(&self) -> &'static str { "Города, разница во времени, день/ночь" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("list", "Список"), ("tiles", "Плитки")] }
    fn size(&self, st: &Store) -> (f32, f32) {
        let n = list(st).len();
        grid(2, rows_for(if shape(self, st) == "tiles" { 44.0 + 60.0 * n.div_ceil(2) as f32 } else { 50.0 + 44.0 * n as f32 }))
    }
    fn tick(&mut self, _: &mut Store) -> bool { let m = unix() as i64 / 60; std::mem::replace(&mut self.minute, m) != m }
    fn double(&mut self, _: &mut Store) { crate::win::open("ms-clock:"); }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        let v = list(st);
        vec![Menu::Sub(st.tr("Города"), cities().enumerate().map(|(i, c)| item(st.tr(c.0), v.iter().any(|x| x == c.0), 1 + i as u32)).collect())]
    }
    fn command(&mut self, id: u32, st: &mut Store) {
        let (mut v, Some(c)) = (list(st), cities().nth(id as usize - 1)) else { return };
        if let Some(i) = v.iter().position(|x| x == c.0) { if v.len() > 1 { v.remove(i); } } else if v.len() < 5 { v.push(c.0.into()); }
        st.set(K, "cities", json!(v));
        st.save();
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (x, top, w, bottom) = (18.0, 12.0, p.card.w - 36.0, p.card.h - 10.0);
        let dim = alpha(p.fg, 130.0);
        p.text(r(x, top, w, 22.0), &st.tr("Мировое время"), p.fg, 15.0, Font::Semi, Al::Left);
        let (v, here, u) = (list(st), local_offset(), unix() as i64);
        let tiles = shape(self, st) == "tiles";
        let rows = if tiles { v.len().div_ceil(2) } else { v.len() };
        let low = if tiles { 60.0 } else { 44.0f32 };
        let step = low.max((bottom - top - 32.0) / rows as f32);
        for (i, city) in v.iter().enumerate() {
            let off = offset_of(city).unwrap_or(here);
            let t = split(u + off as i64);
            let icon = if (7..19).contains(&t.h) { "sun" } else { "moon" };
            let time = format!("{:02}:{:02}", t.h, t.m);
            if tiles {
                let w = (w - 10.0) / 2.0;
                let b = r(x + (i % 2) as f32 * (w + 10.0), top + 32.0 + (i / 2) as f32 * step, w, step - 8.0);
                p.round(b, 12.0, alpha(p.fg, 18.0));
                let b = r(b.x + 10.0, b.y + 3.0, b.w - 20.0, b.h - 6.0);
                p.text(r(b.x, b.y, b.w - 20.0, 18.0), &st.tr(city), p.fg, 14.0, Font::Semi, Al::Left);
                crate::icons::weather(p, icon, b.right() - 18.0, b.y + 1.0, 18.0);
                let q = r(b.x, b.bottom() - 26.0, b.w, 26.0);
                p.text(q, &time, p.fg, 22.0, Font::Num, Al::Left);
                p.text(q, &hours(st, off - here), dim, 11.0, Font::Ui, Al::Right);
                continue;
            }
            let y = top + 32.0 + i as f32 * step + (step - 44.0) / 2.0;
            crate::icons::weather(p, icon, x, y + 8.0, 24.0);
            p.text(r(x + 34.0, y + 3.0, 170.0, 20.0), &st.tr(city), p.fg, 14.0, Font::Semi, Al::Left);
            let day = ((u + off as i64).div_euclid(86400) - today()).signum();
            let when = match day { 0 => String::new(), 1 => st.tr(" · завтра"), _ => st.tr(" · вчера") };
            p.text(r(x + 34.0, y + 21.0, 190.0, 16.0), &(hours(st, off - here) + &when), dim, 11.0, Font::Ui, Al::Left);
            p.text(r(x, y, w, 40.0), &time, p.fg, 24.0, Font::Num, Al::Right);
        }
    }
}
