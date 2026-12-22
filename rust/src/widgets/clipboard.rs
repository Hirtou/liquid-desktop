//! Буфер обмена: последние тексты, клик — скопировать снова. Только в памяти, на диск не пишется;
//! помеченное менеджерами паролей как секретное не запоминается.
use super::*;
use crate::paint::*;
use std::time::Instant;
#[derive(Default)]
pub struct Clipboard { items: Vec<(String, f64)>, rows: Vec<R>, copied: Option<Instant> }
const K: &str = "clipboard";
fn ago(st: &Store, sec: f64) -> String {
    let s = sec.max(0.0) as i64;
    let (t, v) = if s < 10 { return st.tr("сейчас") } else if s < 60 { ("{} с", s) } else if s < 3600 { ("{} мин", s / 60) } else { ("{} ч", s / 3600) };
    st.trf(t, &[&v.to_string()])
}
impl Widget for Clipboard {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Буфер" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("full", "Полный"), ("tall", "Высокий")] }
    fn size(&self, st: &Store) -> (f32, f32) { if shape(self, st) == "tall" { grid(2, 2) } else { grid(2, 1) } }
    fn every(&self, _: &Store) -> Duration { if self.copied.is_some() { Duration::from_millis(1500) } else { Duration::from_secs(30) } }
    fn tick(&mut self, _: &mut Store) -> bool {
        if self.copied.is_some_and(|t| t.elapsed().as_millis() >= 1400) { self.copied = None; return true; }
        !self.items.is_empty()
    }
    fn copied(&mut self) -> bool {
        let Some(t) = crate::win::clipboard_text() else { return false };
        if t.trim().is_empty() || t.len() > 400_000 { return false; }
        self.items.retain(|i| i.0 != t);
        self.items.insert(0, (t, unix()));
        self.items.truncate(20);
        true
    }
    fn click(&mut self, at: (f32, f32), _: &mut Store) -> Hit {
        let Some(i) = self.rows.iter().position(|q| q.has(at)) else { return Hit::No };
        if crate::win::set_clipboard(&self.items[i].0) { self.copied = Some(Instant::now()); }
        Hit::Used
    }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        vec![super::flag(st.tr("Скрывать текст"), st.flag(K, "hide", false), 1), item(st.tr("Очистить"), false, 2)]
    }
    fn command(&mut self, id: u32, st: &mut Store) {
        if id == 1 { let v = !st.flag(K, "hide", false); st.set(K, "hide", v.into()); st.save(); } else { self.items.clear(); }
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let cw = if self.copied.is_some() { p.chip(&st.tr("скопировано"), GREEN) } else { p.chip(&st.tr("только в памяти"), GRAY) };
        p.title(&st.tr("Буфер"), cw);
        self.rows.clear();
        let w = p.card.w - 36.0;
        let room = ((p.card.h - 12.0 - 44.0) / 27.0) as usize;
        for (i, (t, at)) in self.items.iter().take(room).enumerate() {
            let q = r(12.0, 44.0 + i as f32 * 27.0, w + 12.0, 24.0);
            self.rows.push(q);
            p.round(q, 9.0, alpha([1.0; 4], if p.dark { 16.0 } else { 90.0 }));
            let mut line = t.chars().take(400).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
            if st.flag(K, "hide", false) {
                line = format!("{}  {}", "•".repeat(line.chars().count().min(14)), st.trf("{} симв.", &[&t.chars().count().to_string()]));
            }
            p.text(r(q.x + 10.0, q.y, q.w - 68.0, q.h), &line, p.fg, 12.0, Font::Ui, Al::Left);
            p.text(r(q.x, q.y, q.w - 10.0, q.h), &ago(st, unix() - at), p.dim, 11.0, Font::Ui, Al::Right);
        }
        if self.items.is_empty() {
            p.put(&layout(&st.tr("Скопируй текст — он появится здесь.\nНа диск не сохраняется."), Font::Ui, 12.0, w, true, false), 18.0, 50.0, p.dim);
        }
    }
}
