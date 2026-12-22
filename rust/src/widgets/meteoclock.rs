//! Метеочасы: риски по краю, большие цифры, стрелки поверх, дата и погода.
use super::*;
use crate::paint::*;
use crate::wx;
const K: &str = "meteoclock";
const MONTHS: [&str; 12] = ["янв.", "февр.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сент.", "окт.", "нояб.", "дек."];
#[derive(Default)]
pub struct MeteoClock;
impl Widget for MeteoClock {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Метеочасы" }
    fn about(&self) -> &'static str { "Стрелки, цифры, дата и погода" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("wide", "Широкие"), ("square", "Квадратные")] }
    fn size(&self, st: &Store) -> (f32, f32) { if shape(self, st) == "square" { grid(1, 1) } else { grid(2, 1) } }
    // секундная проходит ~9 px в секунду: при 15 кадрах это 0.6 px — глазу плавно
    fn every(&self, _: &Store) -> Duration { Duration::from_millis(66) }
    fn tick(&mut self, st: &mut Store) -> bool { wx::need(st); true }
    fn double(&mut self, _: &mut Store) { crate::win::open("ms-clock:"); }
    fn menu(&self, st: &Store) -> Vec<Menu> { vec![tz_menu(st, K)] }
    fn command(&mut self, id: u32, st: &mut Store) { tz_command(st, K, id); }
    fn answer(&mut self, _: u32, t: String, st: &mut Store) { tz_answer(st, K, &t); }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (w, h, c) = (p.card.w, p.card.h, (p.card.cx(), p.card.cy()));
        let wide = w > h * 1.3;
        let (n, s) = zoned(st, K);
        for i in 0..60 {
            let (sn, cs) = (i as f32 * 6.0).to_radians().sin_cos();
            let (dx, dy) = (sn, -cs);
            let t = ((w / 2.0 - 12.0) / dx.abs().max(1e-6)).min((h / 2.0 - 12.0) / dy.abs().max(1e-6));
            let big = i % 5 == 0;
            let l = w.min(h) * if big { 0.12 } else { 0.065 };
            p.line((c.0 + dx * t, c.1 + dy * t), (c.0 + dx * (t - l), c.1 + dy * (t - l)), alpha(p.fg, if big { 230.0 } else { 85.0 }), if big { 2.4 } else { 1.4 }, false);
        }
        let px = (h * if wide { 0.5 } else { 0.34 }).floor();
        let (hh, mm) = (format!("{:02}", n.h), format!("{:02}", n.m));
        if wide {
            p.text(r(c.0 - w * 0.46, 0.0, w * 0.4, h), &hh, p.fg, px, Font::Cond, Al::Center);
            p.text(r(c.0 + w * 0.06, 0.0, w * 0.4, h), &mm, p.fg, px, Font::Cond, Al::Center);
        } else {
            p.text(r(0.0, 0.0, w / 2.0 - w * 0.04, h), &hh, p.fg, px, Font::Cond, Al::Right);
            p.text(r(c.0 + w * 0.04, 0.0, w / 2.0, h), &mm, p.fg, px, Font::Cond, Al::Left);
        }
        // дата: «дек. 22-го, вт», день недели — цветом
        let sp = (h * if wide { 0.085 } else { 0.08 }).floor();
        let dim = alpha(p.fg, 150.0);
        let base = |x: f32, y: f32, s: &str, col: Col| p.text(r(x, y - sp * 1.079, 400.0, sp * 1.33), s, col, sp, Font::Semi, Al::Left);
        let (a, b) = (st.trf("{} {}-го, ", &[&st.tr(MONTHS[n.month as usize - 1]), &n.day.to_string()]), st.tr(DAYS[n.wday as usize]));
        let (wa, wb) = (text_w(&a, Font::Semi, sp), text_w(&b, Font::Semi, sp));
        let (x, y) = (c.0 - (wa + wb) / 2.0, h * if wide { 0.25 } else { 0.22 });
        base(x, y, &a, dim);
        base(x + wa, y, &b, p.accent);
        if let Some(d) = wx::shared().data {
            let q = d.now(&st.words);
            let t = format!("{:.0}°", q.temp);
            let t = if wide { format!("{} {t}", super::weather::capital(&q.text)) } else { t };
            let side = sp * 1.7;
            let gap = side * 0.2;
            let x = c.0 - (side + gap + text_w(&t, Font::Semi, sp)) / 2.0;
            crate::icons::weather(p, crate::icons::weather_kind(q.code, q.day), x, h * 0.78 - side / 2.0, side);
            base(x + side + gap, h * 0.78 + sp * 0.35, &t, dim);
        }
        // стрелки: тонкая ножка у центра, дальше широкое тело, мягкая тень
        let q = w.min(h) / 2.0;
        let s = s as f32;
        let m = n.m as f32 + s / 60.0;
        let (body, stem) = if p.dark { (rgb(0xd9d9de), rgb(0x9a9aa2)) } else { (rgb(0x141416), rgb(0x141416)) };
        for (deg, len, w) in [(((n.h % 12) as f32 + m / 60.0) * 30.0, q * 0.55, 8.0), (m * 6.0, q * 0.86, 6.0)] {
            p.put_at(c.0, c.1, 1.0, deg, || {
                let f = q * 0.14;
                p.line((1.2, 2.0 - f), (1.2, 2.0 - len), [0.0, 0.0, 0.0, 70.0 / 255.0], w + 1.0, false);
                p.line((0.0, 0.0), (0.0, -f), stem, 3.2, false);
                p.line((0.0, -f), (0.0, -len), body, w, false);
            });
        }
        p.put_at(c.0, c.1, 1.0, s * 6.0, || p.line((0.0, q * 0.22), (0.0, -q * 0.95), p.accent, 2.2, false));
        p.dot(c, 7.0, p.accent);
        p.dot(c, 3.2, if p.dark { rgb(0x1d1d22) } else { [1.0; 4] });
    }
}
