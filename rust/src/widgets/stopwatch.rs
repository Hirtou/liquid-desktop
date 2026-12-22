//! Секундомер: старт/пауза, круги, сброс. Переживает перезапуск.
use super::*;
use crate::paint::*;
use serde_json::{json, Value};
pub struct Stopwatch;
const K: &str = "stopwatch";
fn started(st: &Store) -> Option<f64> { st.num(K, "started") }
fn elapsed(st: &Store) -> f64 { st.num(K, "base").unwrap_or(0.0) + started(st).map(|s| unix() - s).unwrap_or(0.0) }
fn laps(st: &Store) -> Vec<f64> { st.get(K, "laps").and_then(|v| v.as_array()).map(|v| v.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default() }
fn fmt(t: f64) -> String {
    let t = t.max(0.0);
    let s = t as i64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}.{}", s / 60, s % 60, (t * 10.0) as i64 % 10) }
}
fn buttons() -> [(&'static str, f32, f32); 3] { // имя, центр по x, радиус
    let x = 172.0; // правее плитки: 14 + 142 + 16
    let c = x + (352.0 - 16.0 - x) / 2.0;
    [("reset", c - 48.0, 16.0), ("main", c, 19.0), ("lap", c + 48.0, 16.0)]
}
impl Widget for Stopwatch {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Секундомер" }
    fn about(&self) -> &'static str { "Старт, пауза, круги и сброс" }
    fn size(&self, _: &Store) -> (f32, f32) { grid(2, 1) }
    fn every(&self, st: &Store) -> Duration { Duration::from_millis(if started(st).is_some() { 100 } else { 1000 }) }
    fn tick(&mut self, st: &mut Store) -> bool { started(st).is_some() }
    fn click(&mut self, at: (f32, f32), st: &mut Store) -> Hit {
        let y = 144.0;
        let Some((name, ..)) = buttons().into_iter().find(|b| (at.0 - b.1).abs() <= b.2 && (at.1 - y).abs() <= b.2) else { return Hit::No };
        let now = elapsed(st);
        match name {
            "main" if started(st).is_some() => { st.set(K, "base", json!(now)); st.set(K, "started", Value::Null); }
            "main" => st.set(K, "started", json!(unix())),
            "lap" => { let mut v = laps(st); v.insert(0, now); v.truncate(20); st.set(K, "laps", json!(v)); }
            _ => { st.set(K, "base", json!(0.0)); st.set(K, "started", Value::Null); st.set(K, "laps", json!([])); }
        }
        st.save();
        Hit::Used
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (on, now) = (started(st).is_some(), elapsed(st));
        let (c, q, tile) = p.ring_tile();
        p.ring(c, q, (now % 60.0) as f32 / 60.0, p.accent2, p.accent, 11.0);
        let s = now as i64;
        let long = s >= 3600;
        let big = if long { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) };
        p.text(r(c.0 - q, c.1 - q * 0.36, 2.0 * q, q * 0.55), &big, p.fg, (q * if long { 0.36 } else { 0.46 }).floor(), Font::Num, Al::Center);
        p.text(r(c.0 - q, c.1 + q * 0.22, 2.0 * q, 16.0), &format!(".{} {}", (now * 10.0) as i64 % 10, st.tr("с")), p.dim, 11.0, Font::Ui, Al::Center);
        let x = tile.right() + 16.0;
        let w = p.card.w - 16.0 - x;
        let (label, col) = if on { ("идёт", GREEN) } else if now > 0.0 { ("пауза", AMBER) } else { ("готов", GRAY) };
        let cw = p.chip(&st.tr(label), col);
        p.text(r(x, 14.0, w - cw - 6.0, 22.0), &st.tr("Секундомер"), p.fg, 16.0, Font::Semi, Al::Left);
        let v = laps(st);
        for (i, lap) in v.iter().take(3).enumerate() {
            let q = r(x, 42.0 + i as f32 * 17.0, w, 16.0);
            p.text(q, &st.trf("круг {}", &[&(v.len() - i).to_string()]), p.dim, 11.0, Font::Ui, Al::Left);
            p.text(q, &fmt(*lap), p.fg, 12.0, Font::Ui, Al::Right);
        }
        if v.is_empty() { p.text(r(x, 42.0, w, 16.0), &st.tr("кругов нет"), p.dim, 11.0, Font::Ui, Al::Left); }
        for (name, cx, q) in buttons() {
            let g = match name { "main" if on => "pause", "main" => "play", "lap" => "flag", n => n };
            p.round_button((cx, p.card.h - 26.0), q, g, (name == "main").then_some(if on { rgb(0xe5484d) } else { p.accent }));
        }
    }
}
