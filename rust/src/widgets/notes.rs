//! Заметки: одно поле, сохраняется само.
use super::*;
use crate::edit::Edit;
use crate::paint::*;
use std::time::Instant;
const K: &str = "notes";
#[derive(Default)]
pub struct Notes { e: Option<Edit>, changed: Option<Instant> }
impl Notes {
    fn edit(&mut self, st: &Store) -> &mut Edit { self.e.get_or_insert_with(|| Edit::new(&st.str(K, "text", ""), true)) }
    fn store(&mut self, st: &mut Store) { if self.changed.take().is_some() { let t = self.edit(st).text(); st.set(K, "text", t.into()); st.save(); } }
}
impl Widget for Notes {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Заметки" }
    fn about(&self) -> &'static str { "Записка, сохраняется сама" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("normal", "Обычные"), ("long", "Длинные"), ("xlong", "Очень длинные")] }
    fn size(&self, st: &Store) -> (f32, f32) { grid(2, match shape(self, st).as_str() { "long" => 3, "xlong" => 4, _ => 2 }) }
    fn always(&self) -> bool { self.changed.is_some() }
    fn every(&self, _: &Store) -> Duration { Duration::from_millis(if self.changed.is_some() { 250 } else { 530 }) }
    fn tick(&mut self, st: &mut Store) -> bool {
        if self.changed.is_some_and(|t| t.elapsed().as_millis() >= 500) { self.store(st); }
        self.edit(st).focus // мигает курсор
    }
    fn click(&mut self, at: (f32, f32), st: &mut Store) -> Hit {
        if at.1 < 44.0 || at.0 < 18.0 || at.0 > 334.0 { return Hit::No; }
        let e = self.edit(st);
        if !e.focus { e.focus(true); }
        e.click(at, false);
        Hit::Focus
    }
    fn grab(&mut self, at: (f32, f32), st: &mut Store, end: bool) { if !end { self.edit(st).click(at, true); } }
    fn wheel(&mut self, up: bool, st: &mut Store) -> bool { self.edit(st).wheel(up) }
    fn key_char(&mut self, c: char, st: &mut Store) -> bool { let ok = self.edit(st).char(c); if ok { self.changed = Some(Instant::now()); } ok }
    fn key_down(&mut self, vk: u16, st: &mut Store) -> bool { let ok = self.edit(st).key(vk); if ok && vk == 0x2E { self.changed = Some(Instant::now()); } ok }
    fn blur(&mut self) { if let Some(e) = &mut self.e { e.focus(false); } }
    fn leave(&mut self, st: &mut Store) { self.store(st); }
    fn paint(&mut self, p: &Paint, st: &Store) {
        p.text(r(18.0, 14.0, p.card.w - 36.0, 22.0), &st.tr("Заметки"), p.fg, 16.0, Font::Semi, Al::Left);
        let q = r(18.0, 42.0, p.card.w - 36.0, p.card.h - 56.0);
        p.round(q, 12.0, if p.dark { alpha([1.0; 4], 20.0) } else { alpha([0.0, 0.0, 0.0, 1.0], 13.0) });
        let (hint, accent) = (st.tr("Пиши здесь…"), p.accent);
        self.edit(st).paint(p, r(q.x + 10.0, q.y + 10.0, q.w - 20.0, q.h - 20.0), 14.0, &hint, accent);
    }
}
