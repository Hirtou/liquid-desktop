//! Вода за день: кольцо, «+ стакан», неделя столбиками.
use super::*;
use crate::paint::*;
use serde_json::{json, Map, Value};
#[derive(Default)]
pub struct Water { day: i64 }
const K: &str = "water";
const ML: f64 = 250.0;
fn count(st: &Store, d: i64) -> i64 { st.get(K, "days").and_then(|v| v[iso(d)].as_i64()).unwrap_or(0) }
fn goal(st: &Store) -> i64 { st.num(K, "goal").unwrap_or(8.0).max(1.0) as i64 }
fn add(st: &mut Store, n: i64) {
    let t = today();
    let v = (count(st, t) + n).clamp(0, 30);
    let m: Map<String, Value> = (0..14).rev().map(|i| (iso(t - i), if i == 0 { v } else { count(st, t - i) })).filter(|x| x.1 > 0).map(|(k, v)| (k, json!(v))).collect();
    st.set(K, "days", Value::Object(m));
    st.save();
}
fn g(v: f64) -> String { format!("{v}") }
const MINUS: R = r(172.0, 84.0, 34.0, 30.0);
const PLUS: R = r(214.0, 84.0, 96.0, 30.0);
impl Widget for Water {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Вода" }
    fn about(&self) -> &'static str { "Сколько выпил за день, график недели" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("full", "Полный"), ("ring", "Кольцо")] }
    fn size(&self, st: &Store) -> (f32, f32) { if shape(self, st) == "ring" { grid(1, 1) } else { grid(2, 1) } }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(30) }
    fn tick(&mut self, _: &mut Store) -> bool { let d = today(); std::mem::replace(&mut self.day, d) != d }
    fn click(&mut self, at: (f32, f32), st: &mut Store) -> Hit {
        if shape(self, st) == "ring" { if r(14.0, 14.0, 142.0, 142.0).has(at) { add(st, 1); return Hit::Used; } }
        else if MINUS.has(at) { add(st, -1); return Hit::Used; } else if PLUS.has(at) { add(st, 1); return Hit::Used; }
        Hit::No
    }
    fn wheel(&mut self, up: bool, st: &mut Store) -> bool { add(st, if up { 1 } else { -1 }); true }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        vec![Menu::Sub(st.tr("Норма в день"), [6, 8, 10, 12].map(|n| item(st.trf("{} стаканов ({:g} л)", &[&n.to_string(), &g(n as f64 * ML / 1000.0)]), goal(st) == n, n as u32)).into())]
    }
    fn command(&mut self, id: u32, st: &mut Store) { st.set(K, "goal", json!(id)); st.save(); }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (now, goal) = (today(), goal(st));
        let n = count(st, now);
        let (c, q, tile) = p.ring_tile();
        p.ring(c, q, (n as f32 / goal as f32).min(1.0), p.accent2, p.accent, 12.0);
        let (x, y, s) = (c.0, c.1 - q * 0.64, q * 0.19); // капля
        p.fill(&p.path((x, y), &[[(x + s * 1.2, y + s * 1.2), (x + s, y + s * 2.4), (x, y + s * 2.4)], [(x - s, y + s * 2.4), (x - s * 1.2, y + s * 1.2), (x, y)]], &[], true), p.accent2);
        p.text(r(c.0 - q, c.1 - q * 0.12, 2.0 * q, q * 0.55), &format!("{n}/{goal}"), p.fg, (q * 0.5).floor(), Font::Num, Al::Center);
        p.text(r(c.0 - q, c.1 + q * 0.42, 2.0 * q, 16.0), &st.tr("стаканов"), p.dim, 11.0, Font::Ui, Al::Center);
        if shape(self, st) == "ring" { return; }
        let x = tile.right() + 16.0;
        let w = p.card.w - 16.0 - x;
        let done = n >= goal;
        let cw = p.chip(&st.tr(if done { "норма есть" } else { "пей воду" }), if done { GREEN } else { p.accent });
        p.text(r(x, 14.0, w - cw, 22.0), &st.tr("Вода"), p.fg, 16.0, Font::Semi, Al::Left);
        p.text(r(x, 40.0, w, 20.0), &st.trf("{:g} л из {:g} л", &[&g(n as f64 * ML / 1000.0), &g(goal as f64 * ML / 1000.0)]), p.fg, 14.0, Font::Semi, Al::Left);
        let rest = ((goal - n).max(0) * ML as i64).to_string();
        p.text(r(x, 60.0, w, 16.0), &if done { st.tr("на сегодня всё") } else { st.trf("ещё {} мл · стакан {} мл", &[&rest, "250"]) }, p.dim, 11.0, Font::Ui, Al::Left);
        p.round(MINUS, 15.0, alpha([1.0; 4], if p.dark { 30.0 } else { 140.0 }));
        p.frame(MINUS, 15.0, alpha([1.0; 4], if p.dark { 60.0 } else { 170.0 }), 1.0);
        p.line((MINUS.cx() - 6.0, MINUS.cy()), (MINUS.cx() + 6.0, MINUS.cy()), p.fg, 2.2, false);
        p.round(PLUS, 15.0, p.accent);
        p.text(PLUS, &st.tr("+ стакан"), [1.0; 4], 11.0, Font::Semi, Al::Center);
        let (top, bottom, bw) = (MINUS.bottom() + 6.0, p.card.h - 8.0, w / 7.0);
        for i in 0..7 {
            let d = now - 6 + i;
            let h = ((bottom - top - 14.0) * (count(st, d) as f32 / goal as f32).min(1.0)).max(3.0);
            let bx = x + i as f32 * bw;
            p.round(r(bx + bw * 0.22, bottom - 14.0 - h, bw * 0.56, h), 2.5, if i == 6 { p.accent } else { alpha(p.fg, 70.0) });
            p.text(r(bx, bottom - 12.0, bw, 12.0), &st.tr(DAYS[wday(d)]), p.dim, 9.0, Font::Ui, Al::Center);
        }
    }
}
