//! Привычки: неделя кружками, серия дней подряд.
use super::*;
use crate::paint::*;
use serde_json::{json, Value};
const K: &str = "habits";
const COLORS: [u32; 8] = [0x4ade80, 0x60a5fa, 0xfbbf24, 0xf472b6, 0xa78bfa, 0x22d3ee, 0xfb923c, 0xf87171];
#[derive(Default)]
pub struct Habits { first: usize, room: usize, day: i64 }
fn items(st: &Store) -> Vec<Value> { st.get(K, "items").and_then(|v| v.as_array()).cloned().unwrap_or_else(|| ["Зарядка", "Чтение", "Прогулка"].map(|n| json!({"name": n, "days": []})).to_vec()) }
fn has(v: &Value, day: &str) -> bool { v["days"].as_array().is_some_and(|d| d.iter().any(|x| x == day)) }
fn name(v: &Value) -> &str { v["name"].as_str().unwrap_or("") }
fn streak(v: &Value, today: i64) -> i32 {
    let mut d = if has(v, &iso(today)) { today } else { today - 1 }; // сегодня ещё не отмечено — серия жива
    let mut n = 0;
    while has(v, &iso(d)) { n += 1; d -= 1; }
    n
}
fn put(st: &mut Store, v: Vec<Value>) { st.set(K, "items", json!(v)); st.save(); }
const SX: f32 = 352.0 - 18.0 - (7.0 * 22.0 + 6.0 * 5.0);
impl Widget for Habits {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Привычки" }
    fn about(&self) -> &'static str { "Отмечай каждый день, считает серию" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("full", "Полный"), ("tall", "Высокий")] }
    fn size(&self, st: &Store) -> (f32, f32) { grid(2, if shape(self, st) == "tall" { 2 } else { 1 }) }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(30) }
    fn tick(&mut self, _: &mut Store) -> bool { let d = today(); std::mem::replace(&mut self.day, d) != d }
    fn click(&mut self, at: (f32, f32), st: &mut Store) -> Hit {
        let mut v = items(st);
        for i in self.first..(self.first + self.room).min(v.len()) {
            for j in 0..7 {
                if !r(SX + j as f32 * 27.0 - 2.0, 52.0 + (i - self.first) as f32 * 34.0, 26.0, 28.0).has(at) { continue; }
                let day = iso(today() - 6 + j);
                let mut d: Vec<Value> = v[i]["days"].as_array().cloned().unwrap_or_default();
                if has(&v[i], &day) { d.retain(|x| *x != day.as_str()); } else { d.push(day.into()); let n = d.len(); if n > 400 { d.drain(..n - 400); } }
                v[i]["days"] = json!(d);
                put(st, v);
                return Hit::Used;
            }
        }
        Hit::No
    }
    fn wheel(&mut self, up: bool, st: &mut Store) -> bool {
        let max = items(st).len().saturating_sub(self.room);
        let f = if up { self.first.saturating_sub(1) } else { (self.first + 1).min(max) };
        std::mem::replace(&mut self.first, f) != f
    }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        let v = items(st);
        let mut m = vec![item(st.tr("Добавить привычку…"), false, 1)];
        if !v.is_empty() {
            for (t, id) in [("Переименовать", 100), ("Удалить", 300)] { m.push(Menu::Sub(st.tr(t), v.iter().take(200).enumerate().map(|(i, x)| item(st.tr(name(x)), false, id + i as u32)).collect())); }
        }
        m
    }
    fn command(&mut self, id: u32, st: &mut Store) {
        let mut v = items(st);
        match id {
            1 => crate::ask::text(K, 1, &st.tr("Привычки"), &st.tr("Название:"), "", false),
            100..=299 => if let Some(x) = v.get(id as usize - 100) { crate::ask::text(K, id, &st.tr("Привычки"), &st.tr("Название:"), &st.tr(name(x)), false) },
            300.. => if (id as usize - 300) < v.len() { v.remove(id as usize - 300); put(st, v); },
            _ => {}
        }
    }
    fn answer(&mut self, id: u32, t: String, st: &mut Store) {
        let t: String = t.trim().chars().take(40).collect();
        if t.is_empty() { return; }
        let mut v = items(st);
        if id == 1 { v.push(json!({"name": t, "days": []})); self.first = v.len(); } else if let Some(x) = v.get_mut(id as usize - 100) { x["name"] = t.into(); }
        put(st, v);
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (v, now) = (items(st), today());
        let done = v.iter().filter(|x| has(x, &iso(now))).count();
        let cw = p.chip(&st.trf("сегодня {}/{}", &[&done.to_string(), &v.len().to_string()]), if done > 0 && done == v.len() { GREEN } else { p.accent });
        p.title(&st.tr("Привычки"), cw);
        for j in 0..7 { p.text(r(SX + j as f32 * 27.0 - 2.0, 38.0, 26.0, 12.0), &st.tr(DAYS[wday(now - 6 + j)]), if j == 6 { p.fg } else { p.dim }, 9.0, Font::Ui, Al::Center); }
        self.room = (((p.card.h - 62.0) / 34.0) as usize).max(1);
        self.first = self.first.min(v.len().saturating_sub(self.room));
        if v.len() > self.room {
            let h = self.room as f32 * 34.0 - 8.0;
            let k = h * self.room as f32 / v.len() as f32;
            p.round(r(p.card.w - 9.0, 54.0, 3.0, h), 1.5, p.track);
            p.round(r(p.card.w - 9.0, 54.0 + (h - k) * self.first as f32 / (v.len() - self.room) as f32, 3.0, k), 1.5, p.dim);
        }
        for (i, x) in v.iter().enumerate().skip(self.first).take(self.room) {
            let y = 52.0 + (i - self.first) as f32 * 34.0;
            p.text(r(18.0, y, SX - 26.0, 16.0), &st.tr(name(x)), p.fg, 13.0, Font::Semi, Al::Left);
            let n = streak(x, now);
            p.text(r(18.0, y + 15.0, SX - 26.0, 13.0), &if n > 0 { st.trf("{} дн подряд", &[&n.to_string()]) } else { st.tr("без серии") }, p.dim, 10.0, Font::Ui, Al::Left);
            for j in 0..7 {
                let c = (SX + j as f32 * 27.0 + 11.0, y + 14.0);
                let on = has(x, &iso(now - 6 + j));
                p.dot(c, 11.0, if on { rgb(COLORS[i % 8]) } else { p.track });
                if j == 6 { p.circle(c, 11.0, p.fg, 1.5); }
                if on { p.lines(&[(c.0 - 5.0, c.1), (c.0 - 1.5, c.1 + 3.5), (c.0 + 5.0, c.1 - 4.0)], rgb(0x10131a), 2.0); }
            }
        }
        if v.is_empty() { p.text(r(18.0, 56.0, p.card.w - 36.0, 36.0), &st.tr("Правый клик — добавить привычку"), p.dim, 12.0, Font::Ui, Al::Left); }
    }
}
