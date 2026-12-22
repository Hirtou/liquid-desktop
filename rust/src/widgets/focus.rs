//! Фокус (помидор): работа, перерыв, счёт за день.
use super::*;
use crate::paint::*;
use serde_json::{json, Value};
pub struct Focus;
const K: &str = "focus";
const PRESETS: [(&str, f64, f64); 2] = [("25/5", 25.0, 5.0), ("50/10", 50.0, 10.0)];
fn work(st: &Store) -> bool { st.str(K, "mode", "work") == "work" }
fn length(st: &Store, work: bool) -> f64 { let n = st.str(K, "preset", "25/5"); let p = PRESETS.iter().find(|p| p.0 == n).unwrap_or(&PRESETS[0]); if work { p.1 * 60.0 } else { p.2 * 60.0 } }
fn end(st: &Store) -> Option<f64> { st.num(K, "end").filter(|v| *v > 0.0) }
fn left(st: &Store) -> f64 { end(st).map(|e| (e - unix()).max(0.0)).unwrap_or_else(|| st.num(K, "left").unwrap_or(length(st, work(st)))) }
fn done(st: &Store) -> i64 { st.get(K, "done").filter(|d| d["day"] == iso(today()).as_str()).and_then(|d| d["count"].as_i64()).unwrap_or(0) }
/// Слово по числу: 1 помидор, 2 помидора, 5 помидоров.
pub fn plural<'a>(n: i64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let n = n.abs();
    if n % 10 == 1 && n % 100 != 11 { one } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) { few } else { many }
}
impl Widget for Focus {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Фокус" }
    fn about(&self) -> &'static str { "Помидор 25/5: работа, перерыв, счёт за день" }
    fn size(&self, _: &Store) -> (f32, f32) { grid(1, 1) }
    fn always(&self) -> bool { true }
    fn tick(&mut self, st: &mut Store) -> bool {
        if end(st).is_some() && left(st) <= 0.0 {
            if work(st) {
                let n = done(st) + 1;
                st.set(K, "done", json!({"day": iso(today()), "count": n}));
                st.set(K, "mode", "break".into());
                st.set(K, "end", json!(unix() + length(st, false)));
            } else { st.set(K, "mode", "work".into()); st.set(K, "end", Value::Null); st.set(K, "left", Value::Null); }
            st.save();
            return true;
        }
        end(st).is_some()
    }
    fn tap(&mut self, _: (f32, f32), st: &mut Store) -> bool {
        let l = left(st);
        if end(st).is_some() { st.set(K, "left", json!(l)); st.set(K, "end", Value::Null); } else { st.set(K, "end", json!(unix() + l)); st.set(K, "left", Value::Null); }
        st.save();
        true
    }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        let cur = st.str(K, "preset", "25/5");
        vec![item(st.tr("Сбросить"), false, 1), Menu::Sub(st.tr("Время"), PRESETS.iter().enumerate().map(|(i, p)| item(st.trf("{} мин", &[p.0]), p.0 == cur, 10 + i as u32)).collect())]
    }
    fn command(&mut self, id: u32, st: &mut Store) {
        if id >= 10 { st.set(K, "preset", PRESETS[(id as usize - 10).min(1)].0.into()); }
        for k in ["end", "left"] { st.set(K, k, Value::Null); }
        st.set(K, "mode", "work".into());
        st.save();
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (w, l) = (work(st), left(st));
        let q = p.card.w * 0.33;
        let c = (p.card.cx(), 16.0 + q);
        let (a, b) = if w { (rgb(0xff6b5a), rgb(0xe5486b)) } else { (GREEN, rgb(0x22a06b)) };
        p.ring(c, q, (l / length(st, w)) as f32, a, b, 11.0);
        if w { for d in [-138.0, -90.0, -42.0f32] {
            let (s, k) = d.to_radians().sin_cos();
            p.poly(&[(c.0 - 4.5, c.1 - q + 2.0), (c.0 + 4.5, c.1 - q + 2.0), (c.0 + k * 14.0, c.1 - q + s * 14.0 + 2.0)], GREEN);
        } }
        let s = (l + 0.999) as i64;
        p.text(r(c.0 - q, c.1 - q * 0.4, 2.0 * q, q * 0.6), &format!("{}:{:02}", s / 60, s % 60), p.fg, (q * 0.5).floor(), Font::Num, Al::Center);
        let state = if end(st).is_some() { if w { "фокус" } else { "перерыв" } } else if st.num(K, "left").is_some() { "пауза" } else { "нажми" };
        p.text(r(c.0 - q, c.1 + q * 0.2, 2.0 * q, 16.0), &st.tr(state), p.dim, 11.0, Font::Ui, Al::Center);
        let n = done(st);
        p.text(r(4.0, p.card.h - 26.0, p.card.w - 8.0, 16.0), &st.trf("{} {} сегодня", &[&n.to_string(), &st.tr(plural(n, "помидор", "помидора", "помидоров"))]), p.dim, 11.0, Font::Ui, Al::Center);
    }
}
