//! Солнце: восход и закат там же, где погода, дуга дня.
use super::*;
use crate::paint::*;
use crate::{bg::Slot, wx};
use std::time::Instant;
struct Data { rise: i64, set: i64, day: String, offset: i64, name: String }
#[derive(Default)]
pub struct Sun { slot: Slot<Result<Data, String>>, data: Option<Data>, error: String, epoch: Option<u32>, at: Option<Instant>, minute: i64 }
fn fetch(cfg: &serde_json::Value, w: &crate::config::Words) -> Result<Data, String> {
    let p = wx::resolve(cfg, w)?;
    let v = crate::net::json(&format!("https://api.open-meteo.com/v1/forecast?{}", crate::net::query(&[("latitude", &p.lat.to_string()), ("longitude", &p.lon.to_string()), ("daily", "sunrise,sunset"), ("timezone", "auto"), ("forecast_days", "2")])), 10).map_err(|e| wx::no_link(w, &e))?;
    let d = &v["daily"];
    let t = |k: &str| d[k][0].as_str().and_then(stamp).ok_or_else(|| wx::no_link(w, "?"));
    Ok(Data { rise: t("sunrise")?, set: t("sunset")?, day: d["time"][0].as_str().unwrap_or("").into(), offset: v["utc_offset_seconds"].as_i64().unwrap_or(0), name: p.city })
}
impl Widget for Sun {
    fn key(&self) -> &'static str { "sun" }
    fn title(&self) -> &'static str { "Солнце" }
    fn about(&self) -> &'static str { "Восход, закат и длина дня" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("arc", "Дуга"), ("compact", "Коротко")] }
    fn size(&self, st: &Store) -> (f32, f32) { if shape(self, st) == "compact" { grid(1, 1) } else { grid(2, 1) } }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(5) }
    fn tick(&mut self, st: &mut Store) -> bool {
        let e = wx::shared().epoch;
        let new_day = self.data.as_ref().is_some_and(|d| iso((unix() as i64 + d.offset).div_euclid(86400)) != d.day);
        let retry = (self.data.is_none() || new_day || !self.error.is_empty()) && self.at.is_none_or(|t| t.elapsed().as_secs() >= 60);
        if self.epoch != Some(e) || retry {
            let (cfg, w) = (st.section("weather"), st.words.clone());
            if self.slot.run(move || fetch(&cfg, &w)) { self.epoch = Some(e); self.at = Some(Instant::now()); }
        }
        let m = unix() as i64 / 60;
        std::mem::replace(&mut self.minute, m) != m
    }
    fn woke(&mut self, st: &mut Store) -> bool {
        let r = self.slot.take();
        if self.epoch != Some(wx::shared().epoch) { self.tick(st); }
        match r { Some(Ok(d)) => { self.data = Some(d); self.error.clear(); true } Some(Err(e)) => { self.error = e; true } None => false }
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (x, top, w, bottom) = (18.0, 12.0, p.card.w - 36.0, p.card.h - 12.0);
        let dim = alpha(p.fg, 130.0);
        let compact = shape(self, st) == "compact";
        let name = self.data.as_ref().map(|d| d.name.as_str()).unwrap_or("");
        p.text(r(x, top, w, 22.0), &if compact || name.is_empty() { st.tr("Солнце") } else { st.trf("Солнце · {}", &[name]) }, p.fg, 15.0, Font::Semi, Al::Left);
        let Some(d) = &self.data else {
            p.text(r(x, top, w, bottom - top), &if self.error.is_empty() { st.tr("загрузка…") } else { self.error.clone() }, dim, 13.0, Font::Ui, Al::Center);
            return;
        };
        let hm = |t: i64| format!("{:02}:{:02}", t.rem_euclid(86400) / 3600, t / 60 % 60);
        let min = (d.set - d.rise) / 60;
        let len = st.trf("день {} ч {} мин", &[&(min / 60).to_string(), &(min % 60).to_string()]);
        if compact {
            for (i, (icon, t, s)) in [("sun", d.rise, "восход"), ("moon", d.set, "закат")].into_iter().enumerate() {
                let y = top + 30.0 + i as f32 * 46.0;
                crate::icons::weather(p, icon, x, y + 6.0, 24.0);
                p.text(r(x + 32.0, y, w - 32.0, 28.0), &hm(t), p.fg, 24.0, Font::Num, Al::Left);
                p.text(r(x + 32.0, y + 26.0, w - 32.0, 14.0), &st.tr(s), dim, 11.0, Font::Ui, Al::Left);
            }
            p.text(r(x, bottom - 14.0, w, 14.0), &len, dim, 11.0, Font::Ui, Al::Left);
            return;
        }
        let base = bottom - 34.0;
        let h = bottom - top - 70.0;
        let a = r(x + 20.0, base - h, w - 40.0, 2.0 * h);
        let line = alpha(p.fg, 60.0);
        p.dash(&p.arc(a, 0.0, 180.0), line, 2.0);
        p.line((x, base), (x + w, base), line, 1.0, false);
        let f = (unix() as i64 + d.offset - d.rise) as f32 / (d.set - d.rise).max(1) as f32;
        if f > 0.0 && f < 1.0 {
            p.stroke_grad(&p.arc(a, 180.0, -f * 180.0).into(), (a.x, 0.0), (a.right(), 0.0), &[(0.0, rgb(0xff9f1c)), (1.0, rgb(0xffd54a))], 3.0);
            let (s, c) = (std::f32::consts::PI * (1.0 - f)).sin_cos();
            crate::icons::weather(p, "sun", a.cx() + c * a.w / 2.0 - 13.0, a.cy() - s * a.h / 2.0 - 13.0, 26.0);
        } else { crate::icons::weather(p, "moon", a.cx() - 13.0, base - 40.0, 26.0); }
        for (q, al, s, t) in [(x, Al::Left, "восход", d.rise), (x + w - 120.0, Al::Right, "закат", d.set)] {
            p.text(r(q, base + 4.0, 120.0, 16.0), &hm(t), p.fg, 13.0, Font::Semi, al);
            p.text(r(q, base + 18.0, 120.0, 14.0), &st.tr(s), dim, 10.67, Font::Ui, al);
        }
        p.text(r(x, base + 4.0, w, 16.0), &len, dim, 13.0, Font::Semi, Al::Center);
    }
}
