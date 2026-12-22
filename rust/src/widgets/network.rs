//! Сеть: загрузка и отдача сейчас и за минуту.
use super::*;
use crate::paint::*;
use std::collections::VecDeque;
use std::time::Instant;
const N: usize = 60;
#[derive(Default)]
pub struct Network { last: Option<(u64, u64, Instant)>, down: VecDeque<f32>, up: VecDeque<f32> }
pub fn counters() -> (u64, u64) {
    use windows::Win32::NetworkManagement::IpHelper::*;
    unsafe {
        let mut t = std::ptr::null_mut();
        if GetIfTable2(&mut t).is_err() || t.is_null() { return (0, 0); }
        let v = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        // фильтры поверх адаптеров считают то же самое второй раз
        let s = v.iter().filter(|a| a.InterfaceAndOperStatusFlags._bitfield & 2 == 0 && a.Type != 24).fold((0, 0), |s, a| (s.0 + a.InOctets, s.1 + a.OutOctets));
        FreeMibTable(t as _);
        s
    }
}
pub fn speed(st: &Store, v: f32) -> String {
    let b = v * 8.0;
    for (u, k) in [("Гбит/с", 1e9), ("Мбит/с", 1e6), ("Кбит/с", 1e3)] {
        if b >= k { let q = b / k; return if q < 100.0 { format!("{q:.1} {}", st.tr(u)) } else { format!("{q:.0} {}", st.tr(u)) }; }
    }
    st.trf("{:.0f} бит/с", &[&format!("{b:.0}")])
}
fn arrow(p: &Paint, c: (f32, f32), down: bool, col: Col) {
    let (s, d) = (6.0, if down { 1.0 } else { -1.0 });
    p.line((c.0, c.1 - s * d), (c.0, c.1 + s * d), col, 2.4, false);
    p.lines(&[(c.0 - s * 0.75, c.1 + s * d * 0.25), (c.0, c.1 + s * d), (c.0 + s * 0.75, c.1 + s * d * 0.25)], col, 2.4);
}
impl Widget for Network {
    fn key(&self) -> &'static str { "network" }
    fn title(&self) -> &'static str { "Сеть" }
    fn about(&self) -> &'static str { "Скорость загрузки и отдачи, график" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("graph", "С графиком"), ("numbers", "Только цифры")] }
    fn size(&self, st: &Store) -> (f32, f32) { if shape(self, st) == "numbers" { grid(1, 1) } else { grid(2, 1) } }
    fn double(&mut self, _: &mut Store) { crate::win::open("ms-settings:network-status"); }
    fn tick(&mut self, _: &mut Store) -> bool {
        self.down.resize(N, 0.0);
        self.up.resize(N, 0.0);
        let (now, (d, u)) = (Instant::now(), counters());
        if let Some((a, b, t)) = self.last {
            let s = now.duration_since(t).as_secs_f32().max(0.05);
            for (q, v) in [(&mut self.down, d.saturating_sub(a)), (&mut self.up, u.saturating_sub(b))] { q.pop_front(); q.push_back(v as f32 / s); }
        }
        self.last = Some((d, u, now));
        true
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (x, top, w, bottom) = (18.0, 14.0, p.card.w - 36.0, p.card.h - 14.0);
        p.text(r(x, top, w, 20.0), &st.tr("Сеть"), p.fg, 15.0, Font::Semi, Al::Left);
        let dim = alpha(p.fg, 130.0);
        let upc = if st.str("app", "skin", "liquid") == "liquid" { rgb(0x34c77b) } else { p.accent2 };
        let last = |q: &VecDeque<f32>| speed(st, q.back().copied().unwrap_or(0.0));
        let rows = [(p.accent, &self.down, true, "загрузка"), (upc, &self.up, false, "отдача")];
        if shape(self, st) == "numbers" {
            for (i, (c, v, down, name)) in rows.into_iter().enumerate() {
                let y = top + 34.0 + i as f32 * 50.0;
                arrow(p, (x + 7.0, y + 13.0), down, c);
                p.text(r(x + 22.0, y, w - 22.0, 26.0), &last(v), p.fg, 20.0, Font::Semi, Al::Left);
                p.text(r(x + 22.0, y + 25.0, w - 22.0, 14.0), &st.tr(name), dim, 11.0, Font::Ui, Al::Left);
            }
            return;
        }
        for (i, (c, v, down, _)) in rows.into_iter().enumerate() {
            let (x, y) = (x + i as f32 * w / 2.0, top + 30.0);
            arrow(p, (x + 7.0, y + 11.0), down, c);
            p.text(r(x + 20.0, y, w / 2.0 - 20.0, 22.0), &last(v), p.fg, 17.0, Font::Semi, Al::Left);
        }
        let g = r(x, top + 62.0, w, bottom - top - 62.0);
        let peak = self.down.iter().chain(&self.up).copied().fold(1.0, f32::max);
        p.line((g.x, g.bottom()), (g.right(), g.bottom()), dim, 1.0, true);
        for (c, v) in [(upc, &self.up), (p.accent, &self.down)] {
            let pts: Vec<_> = v.iter().enumerate().map(|(i, v)| (g.x + g.w * i as f32 / (N - 1) as f32, g.bottom() - g.h * v / peak * 0.95)).collect();
            if pts.len() < 2 { continue; }
            let cur: Vec<_> = pts.windows(2).map(|q| { let m = (q[0].0 + q[1].0) / 2.0; [(m, q[0].1), (m, q[1].1), q[1]] }).collect();
            p.fill_grad(&p.path(pts[0], &cur, &[(g.right(), g.bottom()), (g.x, g.bottom())], true), (0.0, g.y), (0.0, g.bottom()), &[(0.0, alpha(c, 90.0)), (1.0, alpha(c, 0.0))]);
            p.stroke(&p.path(pts[0], &cur, &[], false), c, 2.0);
        }
    }
}
