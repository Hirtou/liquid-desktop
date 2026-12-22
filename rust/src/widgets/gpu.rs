//! Видеокарта: загрузка, температура, память, мощность, вентилятор — раз в 2 с в фоне.
use super::*;
use crate::{bg::Slot, card::Data, paint::*};
#[derive(Default)]
pub struct Gpu { d: Option<Option<Data>>, slot: Slot<Option<Data>> }
impl Widget for Gpu {
    fn key(&self) -> &'static str { "gpu" }
    fn title(&self) -> &'static str { "Видеокарта" }
    fn about(&self) -> &'static str { "Загрузка, температура и память GPU" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("full", "Полный"), ("ring", "Кольцо")] }
    fn size(&self, st: &Store) -> (f32, f32) { if shape(self, st) == "ring" { grid(1, 1) } else { grid(2, 1) } }
    fn double(&mut self, _: &mut Store) { crate::win::open("taskmgr.exe"); }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(2) }
    fn tick(&mut self, st: &mut Store) -> bool { self.slot.run(crate::card::read); self.woke(st) }
    fn woke(&mut self, _: &mut Store) -> bool {
        let Some(n) = self.slot.take() else { return false };
        let n = Some(n);
        if self.d == n { return false; }
        self.d = n;
        true
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let Some(Some(d)) = &self.d else { return p.text(p.card, &st.tr(if self.d.is_some() { "видеокарта не отвечает" } else { "загрузка…" }), p.dim, 12.0, Font::Ui, Al::Center) };
        let ring = shape(self, st) == "ring";
        let side = if ring { p.card.h - 28.0 } else { p.card.h - 56.0 };
        let t = r(14.0, p.card.cy() - side / 2.0, side, side);
        let (c, rad, load) = ((t.cx(), t.cy()), side / 2.0 - 10.0, d.load.unwrap_or(0.0));
        p.gauge(c, rad, load as f32 / 100.0, rgb(match d.vendor { "amd" => 0xed1c24, "intel" => 0x0f7ddb, _ => 0x76b900 }), 12.0);
        p.text(r(c.0 - rad, c.1 - rad * 0.45, 2.0 * rad, rad * 0.6), &format!("{load:.0}%"), p.fg, (rad * 0.55).floor(), Font::Num, Al::Center);
        p.text(r(c.0 - rad, c.1 + rad * 0.2, 2.0 * rad, 16.0), &d.temp.filter(|_| ring).map_or("GPU".into(), |t| format!("{t:.0}°")), p.dim, 11.0, Font::Ui, Al::Center);
        if ring { return; }
        let x = t.right() + 16.0;
        let w = p.card.w - 16.0 - x;
        let temp = d.temp.unwrap_or(0.0);
        let (s, col) = if temp >= 80.0 { ("горячая", RED) } else if temp >= 65.0 { ("тёплая", AMBER) } else { ("холодная", GREEN) };
        let cw = p.chip(&st.tr(s), col);
        p.text(r(x, 14.0, w - cw - 6.0, 22.0), &st.tr("Видеокарта"), p.fg, 16.0, Font::Semi, Al::Left);
        p.text(r(x, 36.0, w, 16.0), &d.name, p.dim, 11.0, Font::Ui, Al::Left);
        let bar = |y: f32, s: String, f: f64, c: Col| { p.text(r(x, y, w, 16.0), &s, p.fg, 12.0, Font::Ui, Al::Left); p.bar(r(x, y + 19.0, w, 6.0), (f as f32).max(0.001), c); };
        bar(58.0, d.temp.map_or(st.tr("Температура —"), |t| st.trf("Температура {:.0f}°", &[&format!("{t:.0}")])), temp / 100.0, col);
        let (mem, total) = (d.mem.unwrap_or(0.0), d.total.unwrap_or(1.0));
        bar(90.0, st.trf("Память {:.1f}/{:.0f} ГБ", &[&format!("{:.1}", mem / 1024.0), &format!("{:.0}", total / 1024.0)]), mem / total, rgb(0x60a5fa));
        let pct = |v: Option<f64>| v.map_or("—".into(), |v| format!("{v:.0}%"));
        let power = d.power.map_or_else(|| pct(d.power_pct), |v| st.trf("{:.0f} Вт", &[&format!("{v:.0}")]));
        let fan = d.rpm.map_or_else(|| pct(d.fan), |v| st.trf("{:.0f} об/мин", &[&format!("{v:.0}")]));
        for (i, (v, l)) in [(power, "мощность"), (fan, "вентилятор")].iter().enumerate() {
            let x = x + i as f32 * w / 2.0;
            p.text(r(x, p.card.h - 40.0, w / 2.0, 20.0), v, p.fg, 16.0, Font::Num, Al::Left);
            p.text(r(x, p.card.h - 22.0, w / 2.0, 14.0), &st.tr(l), p.dim, 11.0, Font::Ui, Al::Left);
        }
    }
}
