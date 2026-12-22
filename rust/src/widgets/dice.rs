//! Кубик и монетка: клик — бросок.
use super::*;
use crate::paint::*;
use std::time::Instant;
const K: &str = "dice";
const PIPS: [&[(u8, u8)]; 6] = [&[(1, 1)], &[(0, 0), (2, 2)], &[(0, 0), (1, 1), (2, 2)], &[(0, 0), (2, 0), (0, 2), (2, 2)], &[(0, 0), (2, 0), (1, 1), (0, 2), (2, 2)], &[(0, 0), (2, 0), (0, 1), (2, 1), (0, 2), (2, 2)]];
#[derive(Default)]
pub struct Dice { value: usize, left: i32, step: Option<Instant>, history: Vec<usize>, begun: bool }
fn coin(st: &Store) -> bool { st.str(K, "mode", "dice") == "coin" }
fn throw(st: &Store) -> usize { if coin(st) { rand(2) } else { 1 + rand(6) } }
impl Widget for Dice {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Кубик" }
    fn about(&self) -> &'static str { "Кубик или монетка: клик — бросок" }
    fn size(&self, _: &Store) -> (f32, f32) { grid(1, 1) }
    fn every(&self, _: &Store) -> Duration { Duration::from_millis(if self.left > 0 { 55 } else { 3_600_000 }) }
    fn tick(&mut self, st: &mut Store) -> bool {
        if !self.begun { self.begun = true; self.value = throw(st); return true; }
        if self.left <= 0 || self.step.is_some_and(|t| t.elapsed().as_millis() < 50) { return false; }
        self.step = Some(Instant::now());
        self.left -= 1;
        self.value = if coin(st) && self.left > 0 { 1 - self.value.min(1) } else { throw(st) }; // чередование кадрами не решает исход
        if self.left == 0 { self.history.insert(0, self.value); self.history.truncate(4); }
        true
    }
    fn tap(&mut self, _: (f32, f32), _: &mut Store) -> bool { self.left = 11; self.step = None; true }
    fn menu(&self, st: &Store) -> Vec<Menu> { vec![Menu::Sub(st.tr("Что бросать"), vec![item(st.tr("Кубик"), !coin(st), 1), item(st.tr("Монетка"), coin(st), 2)])] }
    fn command(&mut self, id: u32, st: &mut Store) {
        st.set(K, "mode", if id == 2 { "coin" } else { "dice" }.into());
        st.save();
        *self = Dice { value: throw(st), begun: true, ..Default::default() };
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (x, top, w, bottom) = (16.0, 14.0, p.card.w - 32.0, p.card.h - 14.0);
        let side = 60.0;
        let b = r(x + w - side + if self.left > 0 { (self.left % 3 - 1) as f32 * 3.0 } else { 0.0 }, top, side, side);
        let coin = coin(st);
        let name = |v: usize| if coin { st.tr(if v > 0 { "Орёл" } else { "Решка" }) } else { v.to_string() };
        if coin {
            let c = (b.cx(), b.cy());
            let k = if self.left > 0 { ((self.left % 4 - 2).abs() as f32 / 2.0).max(0.15) } else { 1.0 };
            let g = p.disc(c, side / 2.0 * k, side / 2.0);
            p.fill_grad(&p.join(&g, &g, false), (0.0, b.y), (0.0, b.bottom()), &[(0.0, rgb(0xffd86b)), (1.0, rgb(0xe09a1f))]);
            p.stroke_grad(&g, (0.0, 0.0), (1.0, 0.0), &[(0.0, rgb(0xb97a10)), (1.0, rgb(0xb97a10))], 2.0);
            if self.left == 0 {
                p.circle(c, side / 2.0 - 7.0, [120.0 / 255.0, 75.0 / 255.0, 0.0, 150.0 / 255.0], 2.0);
                p.text(b, &st.tr(if self.value > 0 { "О" } else { "Р" }), rgb(0x7a4b00), 28.0, Font::Num, Al::Center);
            }
        } else {
            let v = self.value.clamp(1, 6);
            p.shade(b, 18.0, (0.0, b.y), (0.0, b.bottom()), &[(0.0, [1.0; 4]), (1.0, rgb(0xd6dae3))]);
            p.frame(b, 18.0, alpha([1.0; 4], 170.0), 1.0);
            for (cx, cy) in PIPS[v - 1] { p.dot((b.x + side / 4.0 * (*cx as f32 + 1.0), b.y + side / 4.0 * (*cy as f32 + 1.0)), if v == 1 { 7.5 } else { 6.0 }, if v == 1 { rgb(0xe5484d) } else { rgb(0x20232c) }); }
        }
        let room = w - side - 6.0;
        p.text(r(x, top, room, 20.0), &st.tr(if coin { "Монетка" } else { "Кубик" }), p.fg, 15.0, Font::Semi, Al::Left);
        let v = if self.left > 0 { "…".into() } else { name(self.value) };
        p.text(r(x, top + 26.0, room + 4.0, 32.0), &v, p.fg, fit_px(&[&v], Font::Num, 26.0, 16.0, room), Font::Num, Al::Left);
        p.text(r(x, top + 56.0, w - side, 14.0), &st.tr(if coin { "50 на 50" } else { "из 6" }), p.dim, 11.0, Font::Ui, Al::Left);
        let h = if self.history.is_empty() { st.tr("ещё не бросали") } else { self.history.iter().map(|v| name(*v)).collect::<Vec<_>>().join(" · ") };
        p.text(r(x, bottom - 38.0, w, 18.0), &h, p.fg, 13.0, Font::Semi, Al::Left);
        p.text(r(x, bottom - 18.0, w, 16.0), &st.tr("клик — бросок"), p.dim, 11.0, Font::Ui, Al::Left);
    }
}
