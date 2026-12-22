//! Курсы валют (open.er-api.com): сколько стоит доллар, евро… в твоей валюте; стрелка — к вчера.
use super::*;
use crate::bg::Slot;
use crate::paint::*;
use serde_json::{json, Map, Value};
use std::time::Instant;
const K: &str = "currency";
const MONEY: [(&str, &str, u32); 5] = [("USD", "$", 0x2fbf71), ("EUR", "€", 0x2f6bff), ("RUB", "₽", 0x6c5ce7), ("CNY", "¥", 0xff5a5f), ("KZT", "₸", 0x16a3c9)];
const UP: Col = rgb(0x2fbf71);
const DOWN: Col = rgb(0xff5a5f);
#[derive(Default)]
pub struct Currency { slot: Slot<(String, Result<Map<String, Value>, String>)>, error: String, at: Option<Instant> }
fn base(st: &Store) -> String { st.str(K, "base", "USD") }
fn watch(base: &str) -> [&'static str; 4] { match base { "KZT" => ["USD", "EUR", "RUB", "CNY"], "RUB" => ["USD", "EUR", "CNY", "KZT"], _ => ["EUR", "RUB", "KZT", "CNY"] } }
fn money(v: f64) -> String {
    if v >= 1000.0 { return thousands(&format!("{v:.0}"), " "); }
    if v >= 1.0 { return format!("{v:.2}"); }
    if v < 0.0001 { return format!("{v:.1e}"); }
    let n = (1 - v.log10().floor() as i32).max(2) as usize; // две значащие цифры
    let s = format!("{v:.n$}");
    s.trim_end_matches('0').trim_end_matches('.').into()
}
impl Currency {
    fn load(&mut self, st: &Store) {
        let b = base(st);
        if self.slot.run(move || {
            let r = crate::net::json(&format!("https://open.er-api.com/v6/latest/{b}"), 10).and_then(|v| match (&v["result"], &v["rates"]) { (Value::String(s), Value::Object(m)) if s == "success" => Ok(m.clone()), _ => Err("?".into()) });
            (b, r)
        }) { self.at = Some(Instant::now()); }
    }
}
impl Widget for Currency {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Курсы валют" }
    fn about(&self) -> &'static str { "Доллар, евро, рубль, юань — к вчера" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("list", "Список"), ("two", "Две валюты"), ("one", "Одна крупно")] }
    fn size(&self, st: &Store) -> (f32, f32) { match shape(self, st).as_str() { "two" => grid(2, 1), "one" => grid(1, 1), _ => grid(2, 2) } }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(5) }
    fn tick(&mut self, st: &mut Store) -> bool { if self.at.is_none_or(|t| t.elapsed().as_secs() >= if self.error.is_empty() { 3600 } else { 300 }) { self.load(st); } false }
    fn woke(&mut self, st: &mut Store) -> bool {
        let Some((b, r)) = self.slot.take() else { return false };
        match r {
            Err(e) => { self.error = st.trf("нет связи ({})", &[&e]); }
            Ok(m) => {
                self.error.clear();
                let rates: Map<String, Value> = watch(&b).iter().filter_map(|c| m.get(*c)?.as_f64().filter(|v| *v > 0.0).map(|v| (c.to_string(), json!(1.0 / v)))).collect();
                let mut all = st.get(K, "history").cloned().unwrap_or_else(|| json!({}));
                let day = iso(today());
                let h = &mut all[&b];
                if !h.is_object() { *h = json!({}); }
                if h["day"] != day.as_str() { h["prev"] = if h["now"].is_object() { h["now"].clone() } else { rates.clone().into() }; h["day"] = day.into(); }
                h["now"] = rates.into();
                st.set(K, "history", all);
                st.save();
            }
        }
        true
    }
    fn double(&mut self, _: &mut Store) { crate::win::open("https://www.google.com/finance/markets/currencies"); }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        let b = base(st);
        vec![Menu::Sub(st.tr("Моя валюта"), [("$  USD", "USD"), ("₽  RUB", "RUB"), ("₸  KZT", "KZT")].into_iter().enumerate().map(|(i, x)| item(x.0, x.1 == b, 1 + i as u32)).collect()), item(st.tr("Обновить"), false, 9)]
    }
    fn command(&mut self, id: u32, st: &mut Store) {
        if id < 9 { st.set(K, "base", ["USD", "RUB", "KZT"][(id as usize - 1).min(2)].into()); st.save(); }
        self.load(st);
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (x, top, w, bottom) = (18.0, 12.0, p.card.w - 36.0, p.card.h - 10.0);
        let dim = alpha(p.fg, 130.0);
        let (sh, b) = (shape(self, st), base(st));
        let one = sh == "one";
        p.text(r(x, top, w, 22.0), &st.tr(if one { "Курс" } else { "Курсы валют" }), p.fg, 15.0, Font::Semi, Al::Left);
        p.text(r(x, top, w, 22.0), &st.trf("в {}", &[&b]), dim, 15.0, Font::Semi, Al::Right);
        let none = Value::Null;
        let h = st.get(K, "history").map(|h| &h[&b]).unwrap_or(&none);
        if h["now"].as_object().is_none_or(|m| m.is_empty()) {
            p.text(r(x, top, w, bottom - top), &if self.error.is_empty() { st.tr("загрузка…") } else { self.error.clone() }, dim, 15.0, Font::Semi, Al::Center);
            return;
        }
        let row = |c: &str| { let v = h["now"][c].as_f64()?; let old = h["prev"][c].as_f64().filter(|o| *o > 0.0).unwrap_or(v); Some((v, (v - old) / old * 100.0)) };
        let look = |c: &str| MONEY.iter().find(|m| m.0 == c).map(|m| (m.1, rgb(m.2))).unwrap();
        let tri = |x: f32, y: f32, up: bool| p.poly(&if up { [(x, y + 4.0), (x + 8.0, y + 4.0), (x + 4.0, y - 3.0)] } else { [(x, y - 3.0), (x + 8.0, y - 3.0), (x + 4.0, y + 4.0)] }, if up { UP } else { DOWN });
        if one {
            let Some((c, (v, d))) = watch(&b).iter().find_map(|c| Some((*c, row(c)?))) else { return };
            let ((sym, col), y) = (look(c), top + 34.0);
            p.dot((x + 16.0, y + 16.0), 16.0, col);
            p.text(r(x, y, 32.0, 32.0), sym, [1.0; 4], 17.0, Font::Semi, Al::Center);
            p.text(r(x + 42.0, y, w - 42.0, 32.0), c, p.fg, 15.0, Font::Semi, Al::Left);
            p.text(r(x, y + 38.0, w, 40.0), &money(v), p.fg, 34.0, Font::Num, Al::Left);
            if d.abs() >= 0.05 {
                tri(x, y + 89.0, d > 0.0);
                p.text(r(x + 12.0, y + 80.0, w - 12.0, 18.0), &st.trf("{:.1f}% к вчера", &[&format!("{:.1}", d.abs())]), if d > 0.0 { UP } else { DOWN }, 12.0, Font::Ui, Al::Left);
            } else { p.text(r(x, y + 80.0, w, 18.0), &st.tr("как вчера"), dim, 12.0, Font::Ui, Al::Left); }
            return;
        }
        let n = if sh == "two" { 2 } else { 4 };
        let step = ((bottom - top - 32.0) / n as f32).max(40.0);
        for (i, c) in watch(&b).iter().take(n).enumerate() {
            let Some((v, d)) = row(c) else { continue };
            let ((sym, col), y) = (look(c), top + 32.0 + i as f32 * step + (step - 34.0) / 2.0);
            p.dot((x + 14.0, y + 17.0), 14.0, col);
            p.text(r(x, y + 3.0, 28.0, 28.0), sym, [1.0; 4], 15.0, Font::Semi, Al::Center);
            p.text(r(x + 38.0, y, 80.0, 34.0), c, p.fg, 14.0, Font::Semi, Al::Left);
            p.text(r(x, y, w - 64.0, 34.0), &money(v), p.fg, 20.0, Font::Num, Al::Right);
            if d.abs() >= 0.05 {
                tri(x + w - 54.0, y + 17.0, d > 0.0);
                p.text(r(x + w - 44.0, y, 46.0, 34.0), &format!("{:.1}%", d.abs()), if d > 0.0 { UP } else { DOWN }, 11.0, Font::Ui, Al::Left);
            }
        }
    }
}
