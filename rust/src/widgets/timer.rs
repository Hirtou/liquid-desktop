//! Таймер с кольцом: старт/пауза, +1 минута, сброс; колесо — минуты; в конце — звук и мигание.
use super::*;
use crate::paint::*;
use serde_json::{json, Value};
use std::time::Instant;
#[derive(Default)]
pub struct Timer { done: Option<Instant>, seen: (i64, bool, i64) }
const K: &str = "timer";
const PRESETS: [u32; 8] = [1, 3, 5, 10, 15, 25, 45, 60];
fn duration(st: &Store) -> f64 { st.num(K, "duration").unwrap_or(300.0) }
fn end(st: &Store) -> Option<f64> { st.num(K, "end").filter(|v| *v > 0.0) }
fn remaining(st: &Store) -> f64 { end(st).map(|e| (e - unix()).max(0.0)).unwrap_or_else(|| st.num(K, "left").unwrap_or(duration(st))) }
fn frac(st: &Store) -> f64 {
    let left = remaining(st);
    let total = if end(st).is_some() { duration(st).max(left) } else { duration(st) };
    if total > 0.0 { left / total } else { 0.0 }
}
impl Timer {
    fn put(&mut self, st: &mut Store, end: Value, left: Value) {
        st.set(K, "end", end); st.set(K, "left", left); st.save();
        self.done = None;
    }
    fn add(&mut self, st: &mut Store, min: f64) {
        if let Some(e) = end(st) { self.put(st, json!(e + min * 60.0), Value::Null); return; }
        st.set(K, "duration", json!((duration(st) + min * 60.0).clamp(5.0, 86400.0)));
        self.put(st, Value::Null, Value::Null);
    }
}
impl Widget for Timer {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Таймер" }
    fn size(&self, _: &Store) -> (f32, f32) { grid(1, 1) }
    fn always(&self) -> bool { true }
    fn every(&self, st: &Store) -> Duration { Duration::from_millis(if self.done.is_some() { 33 } else if end(st).is_some() { 100 } else { 1000 }) }
    fn tick(&mut self, st: &mut Store) -> bool {
        if end(st).is_some() && remaining(st) <= 0.0 {
            self.put(st, Value::Null, json!(0));
            self.done = Some(Instant::now());
            use windows::Win32::Media::Audio::*;
            let _ = unsafe { PlaySoundW(windows::core::w!("SystemExclamation"), None, SND_ALIAS | SND_ASYNC) };
        }
        if self.done.is_some_and(|t| t.elapsed().as_secs() >= 12) { self.put(st, Value::Null, Value::Null); }
        let seen = (remaining(st).ceil() as i64, end(st).is_some(), (frac(st) * 1440.0) as i64);
        std::mem::replace(&mut self.seen, seen) != seen || self.done.is_some()
    }
    fn click(&mut self, at: (f32, f32), st: &mut Store) -> Hit {
        let y = 144.0;
        for (i, dx, rad) in [(0, -48.0, 16.0), (1, 0.0, 19.0), (2, 48.0, 16.0)] {
            if (at.0 - 85.0 - dx).hypot(at.1 - y) > rad { continue; }
            match i {
                0 => self.put(st, Value::Null, Value::Null),
                1 if end(st).is_some() => { let l = remaining(st); self.put(st, Value::Null, json!(l)) }
                1 => { let l = remaining(st); self.put(st, json!(unix() + if l > 0.0 { l } else { duration(st) }), Value::Null) }
                _ => self.add(st, 1.0),
            }
            return Hit::Used;
        }
        Hit::No
    }
    fn wheel(&mut self, up: bool, st: &mut Store) -> bool { self.add(st, if up { 1.0 } else { -1.0 }); true }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        let mut v: Vec<Menu> = PRESETS.iter().map(|m| item(st.trf("{} мин", &[&m.to_string()]), duration(st) == *m as f64 * 60.0, *m)).collect();
        v.extend([Menu::Line, item(st.tr("Своё время…"), false, 900)]);
        vec![Menu::Sub(st.tr("Время"), v)]
    }
    fn answer(&mut self, _: u32, text: String, st: &mut Store) {
        if text.trim().is_empty() { return; }
        let v: Vec<Option<f64>> = text.trim().split(':').map(|x| x.trim().replace(',', ".").parse().ok()).collect();
        let sec = match v[..] { [Some(m)] => m * 60.0, [Some(m), Some(s)] => m * 60.0 + s, [Some(h), Some(m), Some(s)] => h * 3600.0 + m * 60.0 + s, _ => 0.0 };
        if !(5.0..=86400.0).contains(&sec) { crate::ask::info(&st.tr("Таймер"), &st.tr("Не понял время. Напиши минуты (7) или мин:сек (2:30).")); return; }
        st.set(K, "duration", json!(sec.round() as i64));
        self.put(st, Value::Null, Value::Null);
    }
    fn command(&mut self, id: u32, st: &mut Store) {
        if id == 900 {
            let d = duration(st) as i64;
            crate::ask::text(K, 1, &st.tr("Таймер"), &st.tr("Сколько? Минуты или мин:сек — например 7 или 2:30"), &if d % 60 != 0 { format!("{}:{:02}", d / 60, d % 60) } else { (d / 60).to_string() }, false); return; }
        st.set(K, "duration", json!(id * 60)); self.put(st, Value::Null, Value::Null); }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let rad = p.card.w * 0.27;
        let c = (p.card.cx(), 14.0 + rad);
        let left = remaining(st);
        if let Some(t) = self.done {
            p.circle(c, rad, alpha(RED, 110.0 + 145.0 * (0.5 + 0.5 * (t.elapsed().as_secs_f32() * 8.0).sin())), 11.0);
        } else {
            p.ring(c, rad, frac(st) as f32, p.accent2, p.accent, 11.0);
        }
        let s = left.max(0.0).ceil() as i64;
        let s = if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) };
        p.text(r(c.0 - rad, c.1 - rad * 0.4, 2.0 * rad, rad * 0.6), &s, p.fg, (rad * 0.5).floor(), Font::Num, Al::Center);
        let state = st.tr(if self.done.is_some() { "готово!" } else if end(st).is_some() { "идёт" } else if st.get(K, "left").is_some() { "пауза" } else { "таймер" });
        // длинное слово (исп. «temporizador») мельче, чтобы не залезало на кольцо
        let px = [12.0, 11.0, 10.0, 9.0].into_iter().find(|px| layout(&state, Font::Ui, *px, 500.0, false, false).w <= rad * 1.45).unwrap_or(9.0);
        p.text(r(c.0 - rad * 0.73, c.1 + rad * 0.22, rad * 1.46, 18.0), &state, p.dim, px, Font::Ui, Al::Center);
        let y = p.card.h - 26.0;
        for (name, dx, q) in [("reset", -48.0, 16.0), ("play", 0.0, 19.0), ("plus", 48.0, 16.0)] {
            let main = name == "play";
            p.round_button((c.0 + dx, y), q, if main && end(st).is_some() { "pause" } else { name }, main.then_some(p.accent));
        }
    }
}
