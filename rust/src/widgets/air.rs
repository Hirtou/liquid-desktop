//! Воздух: индекс качества и пыль там же, где погода (модель Open-Meteo).
use super::*;
use crate::paint::*;
use crate::{bg::Slot, wx};
use std::time::Instant;
type Data = ([f64; 4], String); // AQI, PM2.5, PM10, NO₂; город
#[derive(Default)]
pub struct Air { slot: Slot<Result<Data, String>>, data: Option<Data>, error: String, epoch: Option<u32>, at: Option<Instant> }
fn fetch(cfg: &serde_json::Value, w: &crate::config::Words) -> Result<Data, String> {
    let p = wx::resolve(cfg, w).map_err(|e| if e == w.tr("город не найден") { w.tr("Сначала выбери город в «Погоде»") } else { e })?;
    let v = crate::net::json(&format!("https://air-quality-api.open-meteo.com/v1/air-quality?{}", crate::net::query(&[("latitude", &p.lat.to_string()), ("longitude", &p.lon.to_string()), ("current", "european_aqi,pm2_5,pm10,nitrogen_dioxide"), ("timezone", "auto")])), 10).map_err(|e| wx::no_link(w, &e))?;
    let mut d = [f64::NAN; 4];
    for (i, k) in ["european_aqi", "pm2_5", "pm10", "nitrogen_dioxide"].iter().enumerate() { d[i] = v["current"][*k].as_f64().unwrap_or(f64::NAN); }
    if d[0].is_nan() { return Err(wx::no_link(w, "?")); }
    Ok((d, p.city))
}
impl Widget for Air {
    fn key(&self) -> &'static str { "air" }
    fn title(&self) -> &'static str { "Воздух" }
    fn about(&self) -> &'static str { "Качество воздуха и пыль PM2.5 там же, где погода" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("full", "Полный"), ("ring", "Кольцо")] }
    fn size(&self, st: &Store) -> (f32, f32) { if shape(self, st) == "ring" { grid(1, 1) } else { grid(2, 1) } }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(5) }
    fn tick(&mut self, st: &mut Store) -> bool {
        let e = wx::shared().epoch;
        if self.epoch != Some(e) || self.at.is_none_or(|t| t.elapsed().as_secs() >= if self.error.is_empty() { 1800 } else { 60 }) {
            let (cfg, w) = (st.section("weather"), st.words.clone());
            if self.slot.run(move || fetch(&cfg, &w)) { self.epoch = Some(e); self.at = Some(Instant::now()); }
        }
        false
    }
    fn woke(&mut self, st: &mut Store) -> bool {
        let r = self.slot.take();
        if self.epoch != Some(wx::shared().epoch) { self.tick(st); }
        match r { Some(Ok(d)) => { self.data = Some(d); self.error.clear(); true } Some(Err(e)) => { self.error = e; true } None => false }
    }
    fn menu(&self, st: &Store) -> Vec<Menu> { vec![item(st.tr("Обновить"), false, 1)] }
    fn command(&mut self, _: u32, st: &mut Store) { self.at = None; self.tick(st); }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let d = self.data.as_ref().map(|d| d.0).unwrap_or([f64::NAN; 4]);
        let val = |v: f64| if v.is_nan() { "—".to_string() } else { format!("{v:.0}") };
        let (name, col) = if d[0].is_nan() { ("нет данных", GRAY) } else {
            [(20.0, "чистый", 0x4ade80), (40.0, "хороший", 0xa3e635), (60.0, "средний", 0xfbbf24), (80.0, "плохой", 0xfb923c), (100.0, "очень плохой", 0xf87171), (1e9, "опасный", 0xc084fc)].into_iter().find(|l| d[0] <= l.0).map(|l| (l.1, rgb(l.2))).unwrap()
        };
        let (c, q, tile) = p.ring_tile();
        p.gauge(c, q, if d[0].is_nan() { 0.0 } else { (d[0] / 100.0) as f32 }, col, 12.0);
        p.ring_label(c, q, &val(d[0]), "AQI");
        if shape(self, st) == "ring" { return; }
        let x = tile.right() + 16.0;
        let w = p.card.w - 16.0 - x;
        let cw = p.chip(&st.tr(name), col);
        p.text(r(x, 14.0, w - cw - 6.0, 22.0), &st.tr("Воздух"), p.fg, 16.0, Font::Semi, Al::Left);
        let city = st.str("weather", "city", self.data.as_ref().map(|d| d.1.as_str()).unwrap_or(&st.tr("Москва")));
        p.text(r(x, 40.0, w, 18.0), if self.error.is_empty() { &city } else { &self.error }, if self.error.is_empty() { p.fg } else { RED }, 13.0, Font::Semi, Al::Left);
        p.text(r(x, 60.0, w, 16.0), &st.tr("мкг/м³, модель Open-Meteo"), p.dim, 11.0, Font::Ui, Al::Left);
        for (i, s) in ["PM2.5", "PM10", "NO₂"].into_iter().enumerate() {
            let cx = x + i as f32 * w / 3.0;
            p.text(r(cx, p.card.h - 56.0, w / 3.0, 26.0), &val(d[i + 1]), p.fg, 22.0, Font::Num, Al::Left);
            p.text(r(cx, p.card.h - 30.0, w / 3.0, 14.0), s, p.dim, 11.0, Font::Ui, Al::Left);
        }
    }
}
