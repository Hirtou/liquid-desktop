//! Заряд: мышь, наушники, клавиатура, геймпад — сколько осталось у каждого.
use super::*;
use crate::{battery::{self, Dev, Kind}, bg::Slot, paint::*};
use std::{collections::HashMap, time::Instant};
const ROW: f32 = 36.0;
const MOST: usize = 8;
#[derive(Default)]
pub struct Battery { slot: Slot<Vec<Dev>>, at: Option<Instant>, list: Option<Vec<Dev>>, was: HashMap<String, u8>, told: String }
fn label(k: Kind) -> &'static str {
    match k { Kind::Mouse => "Мышь", Kind::Keyboard => "Клавиатура", Kind::Head => "Наушники", Kind::Pad => "Геймпад", Kind::Laptop => "Ноутбук", Kind::Phone => "Телефон", Kind::Other => "Устройство" }
}
fn color(d: &Dev) -> Col { match d.pct { None => GRAY, Some(_) if d.charging => GREEN, Some(v) if v <= 20 => RED, Some(v) if v <= 40 => AMBER, _ => GREEN } }
fn icon(p: &Paint, k: Kind, c: (f32, f32), col: Col) {
    let (x, y) = c;
    let ln = |a: (f32, f32), b: (f32, f32), w: f32| p.line((x + a.0, y + a.1), (x + b.0, y + b.1), col, w, false);
    let fr = |a: f32, b: f32, w: f32, h: f32, q: f32| p.frame(r(x + a, y + b, w, h), q, col, 1.8);
    match k {
        Kind::Mouse => { fr(-5.5, -8.0, 11.0, 16.0, 5.5); ln((0.0, -4.5), (0.0, -1.5), 1.8); }
        Kind::Keyboard => { fr(-9.0, -5.5, 18.0, 11.0, 3.0); for i in [-5.0, 0.0, 5.0] { p.dot((x + i, y - 1.6), 1.1, col); } ln((-4.0, 2.2), (4.0, 2.2), 1.8); }
        Kind::Head => { p.stroke(&p.arc(r(x - 7.0, y - 7.5, 14.0, 14.0), 0.0, 180.0), col, 1.8); for i in [-8.5, 4.5] { p.round(r(x + i, y - 0.5, 4.0, 8.0), 2.0, col); } }
        Kind::Pad => { fr(-9.0, -5.5, 18.0, 11.0, 5.5); ln((-6.0, 0.0), (-2.0, 0.0), 1.8); ln((-4.0, -2.0), (-4.0, 2.0), 1.8); p.dot((x + 3.0, y + 1.5), 1.2, col); p.dot((x + 5.5, y - 1.3), 1.2, col); }
        Kind::Laptop => { fr(-7.0, -6.5, 14.0, 10.0, 2.0); ln((-9.0, 6.5), (9.0, 6.5), 2.0); }
        Kind::Phone => { fr(-4.5, -8.0, 9.0, 16.0, 2.5); ln((-1.2, 5.2), (1.2, 5.2), 1.6); }
        Kind::Other => { fr(-8.0, -4.5, 14.0, 9.0, 2.5); p.round(r(x + 7.0, y - 2.0, 2.0, 4.0), 1.0, col); p.round(r(x - 5.5, y - 2.0, 6.0, 4.0), 1.0, col); }
    }
}
fn bolt(p: &Paint, x: f32, y: f32, c: Col) { p.fill(&p.path((x + 1.0, y - 6.0), &[], &[(x - 3.5, y + 1.0), (x - 0.4, y + 1.0), (x - 1.0, y + 6.0), (x + 3.5, y - 1.2), (x + 0.4, y - 1.2)], true), c); }
impl Battery {
    /// Кого показываем: сперва те, у кого заряд известен, самый разряженный — первым.
    fn shown(&self) -> Vec<&Dev> { let mut v: Vec<_> = self.list.iter().flatten().collect(); v.sort_by_key(|d| d.pct.map_or(200, |p| p as u32)); v.truncate(MOST); v }
    fn name(&self, d: &Dev, st: &Store) -> String { if d.name.is_empty() { st.tr(label(d.kind)) } else { d.name.clone() } }
    fn value(&self, d: &Dev, st: &Store) -> String {
        match d.pct {
            Some(v) => format!("{}{v}%", if d.rough { "≈" } else { "" }),
            None => self.was.get(&d.id).map(|v| st.trf("спит · {}%", &[&v.to_string()])).unwrap_or_else(|| st.tr("спит")),
        }
    }
}
#[cfg(not(feature = "public"))]
fn sample() -> Option<Vec<Dev>> { // образец для снимков: LIQUID_BATTERY=сколько устройств
    let n: usize = std::env::var("LIQUID_BATTERY").ok()?.parse().ok()?;
    let d = |id: &str, name: &str, kind, pct, charging, rough| Dev { id: id.into(), name: name.into(), kind, pct, charging, rough };
    Some([d("a", "Galaxy Buds2 Pro", Kind::Head, Some(18), false, false), d("b", "AJAZZ NearLink", Kind::Mouse, Some(90), false, false), d("c", "", Kind::Pad, Some(65), false, true), d("d", "", Kind::Mouse, None, false, false), d("e", "MX Keys", Kind::Keyboard, Some(35), true, false), d("f", "", Kind::Laptop, Some(72), true, false), d("g", "Pixel 9", Kind::Phone, Some(51), false, false), d("h", "Speaker", Kind::Other, Some(100), false, false)].into_iter().take(n).collect())
}
impl Widget for Battery {
    fn key(&self) -> &'static str { "battery" }
    fn title(&self) -> &'static str { "Заряд" }
    fn about(&self) -> &'static str { "Сколько заряда у мыши, наушников, клавиатуры и геймпада. Видит Bluetooth, геймпады Xbox и приёмники AJAZZ, Compx и Logitech" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("full", "Список"), ("small", "Самый разряженный")] }
    fn size(&self, st: &Store) -> (f32, f32) { if shape(self, st) == "small" { grid(1, 1) } else { grid(2, rows_for(48.0 + self.list.as_ref().map_or(1, |l| l.len().clamp(1, MOST)) as f32 * ROW + 10.0)) } }
    fn double(&mut self, _: &mut Store) { crate::win::open("ms-settings:bluetooth"); }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(if self.list.is_none() { 1 } else { 5 }) }
    fn tick(&mut self, _: &mut Store) -> bool {
        #[cfg(not(feature = "public"))]
        if let Some(v) = sample() { let new = self.list.as_ref() != Some(&v); self.list = Some(v); return new; }
        if self.at.is_none_or(|t| t.elapsed().as_secs() >= 45) && self.slot.run(battery::read) { self.at = Some(Instant::now()); }
        false
    }
    fn woke(&mut self, _: &mut Store) -> bool {
        let Some(v) = self.slot.take() else { return false };
        for d in &v { if let Some(p) = d.pct { self.was.insert(d.id.clone(), p); } }
        // в журнал — только сколько и каких, без имён
        let told = v.iter().map(|d| format!("{} {}", label(d.kind), d.pct.map_or("спит".into(), |p| format!("{p}%")))).collect::<Vec<_>>().join(", ");
        let kinds: String = v.iter().map(|d| format!("{}{} ", d.id.get(..2).unwrap_or(""), d.pct.is_some())).collect();
        if kinds != self.told { crate::log::line(&format!("заряд: {}", if told.is_empty() { "устройств не видно" } else { &told })); self.told = kinds; }
        let new = self.list.as_ref() != Some(&v);
        self.list = Some(v);
        new
    }
    fn tip(&self, _: (f32, f32), st: &Store) -> Option<String> { self.list.as_ref().filter(|l| l.is_empty()).map(|_| st.tr("Видно устройства Bluetooth, геймпады Xbox и приёмники 2,4 ГГц AJAZZ, Compx и Logitech")) }
    fn menu(&self, st: &Store) -> Vec<Menu> { vec![item(st.tr("Проверить сейчас"), false, 1)] }
    fn command(&mut self, id: u32, _: &mut Store) { if id == 1 { self.at = None; } }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let v = self.shown();
        let low = v.iter().filter(|d| d.pct.is_some_and(|p| p <= 20) && !d.charging).count();
        let awake = v.iter().any(|d| d.pct.is_some());
        if shape(self, st) == "small" {
            p.title(&st.tr("Заряд"), 0.0);
            let c = (p.card.w / 2.0, 92.0);
            let Some(d) = v.first() else { p.block(r(18.0, 60.0, p.card.w - 36.0, 80.0), &st.tr(if self.list.is_none() { "Смотрю…" } else { "Устройств не видно" }), p.dim, 13.0, Font::Ui, Al::Center, false); return };
            p.gauge(c, 36.0, d.pct.unwrap_or(0) as f32 / 100.0, color(d), 7.0);
            icon(p, d.kind, (c.0, c.1 - 11.0), p.fg);
            p.text(r(c.0 - 32.0, c.1 + 1.0, 64.0, 20.0), &d.pct.map_or("—".into(), |v| format!("{v}%")), p.fg, 17.0, Font::Num, Al::Center);
            p.text(r(12.0, p.card.h - 32.0, p.card.w - 24.0, 16.0), &self.name(d, st), p.dim, 11.0, Font::Ui, Al::Center);
            return;
        }
        let cw = match (&self.list, low) {
            (None, _) => p.chip(&st.tr("смотрю…"), GRAY), (Some(l), _) if l.is_empty() => 0.0,
            (_, 0) => if awake { p.chip(&st.tr("хватает"), GREEN) } else { p.chip(&st.tr("спят"), GRAY) }, _ => p.chip(&st.tr("пора зарядить"), RED),
        };
        p.title(&st.tr("Заряд"), cw);
        let (x, w) = (18.0, p.card.w - 36.0);
        if v.is_empty() {
            if self.list.is_some() { p.block(r(x, 56.0, w, 90.0), &st.tr("Беспроводных устройств не видно. Подключи наушники, мышь или геймпад — заряд появится сам."), p.dim, 13.0, Font::Ui, Al::Left, false); }
            return;
        }
        for (i, d) in v.iter().enumerate() {
            let y = 46.0 + i as f32 * ROW;
            let c = color(d);
            p.dot((x + 14.0, y + 15.0), 14.0, alpha(c, if p.dark { 45.0 } else { 60.0 }));
            icon(p, d.kind, (x + 14.0, y + 15.0), if d.pct.is_some() { p.fg } else { p.dim });
            let val = self.value(d, st);
            let (f, px) = if d.pct.is_some() { (Font::Num, 16.0) } else { (Font::Ui, 12.0) };
            let vw = text_w(&val, f, px).ceil() + 2.0;
            p.text(r(x + w - vw, y + 2.0, vw, 18.0), &val, if d.pct.is_some() { p.fg } else { p.dim }, px, f, Al::Right);
            if d.charging { bolt(p, x + w - vw - 9.0, y + 11.0, GREEN); }
            p.text(r(x + 38.0, y + 2.0, w - 38.0 - vw - if d.charging { 20.0 } else { 8.0 }, 18.0), &self.name(d, st), if d.pct.is_some() { p.fg } else { p.dim }, 13.0, Font::Ui, Al::Left);
            p.bar(r(x + 38.0, y + 23.0, w - 38.0, 5.0), d.pct.unwrap_or(0) as f32 / 100.0, c);
        }
    }
}
