//! Список дел: клик — галочка, снизу поле, Enter — добавить.
use super::*;
use crate::paint::*;
use serde_json::{json, Value};
use std::time::Instant;
#[derive(Default)]
pub struct Todo { input: String, focus: Option<Instant>, rows: Vec<R>, field: Option<R>, caret: bool }
const K: &str = "todo";
const LIMIT: usize = 12;
fn items(st: &Store) -> Vec<(String, bool)> {
    match st.get(K, "items").and_then(|v| v.as_array()) {
        Some(a) => a.iter().map(|i| (i["text"].as_str().unwrap_or("").into(), i["done"].as_bool().unwrap_or(false))).collect(),
        None => vec![(st.tr("Попить воды"), false), (st.tr("Сделать зарядку"), true)],
    }
}
fn put(st: &mut Store, v: &[(String, bool)]) {
    st.set(K, "items", Value::Array(v.iter().map(|(t, d)| json!({"text": t, "done": d})).collect()));
    st.save();
}
fn cols(t: &Todo, st: &Store) -> u32 { match shape(t, st).as_str() { "wide" => 3, "xwide" => 4, _ => 2 } }
fn line(s: &str, w: f32) -> Line { layout_own(s, Font::Ui, 14.0, w - 36.0 - 30.0, true, false) }
impl Widget for Todo {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Дела" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("normal", "Обычный"), ("wide", "Широкий"), ("xwide", "Очень широкий")] }
    fn size(&self, st: &Store) -> (f32, f32) {
        let c = cols(self, st);
        let w = grid(c, 1).0;
        let list: f32 = items(st).iter().map(|i| line(&i.0, w).h.max(20.0) + 4.0).sum();
        grid(c, rows_for(14.0 + 22.0 + 6.0 + list + 2.0 + 30.0 + 14.0))
    }
    fn every(&self, _: &Store) -> Duration { if self.focus.is_some() { Duration::from_millis(530) } else { Duration::from_secs(3600) } }
    fn tick(&mut self, _: &mut Store) -> bool { self.caret = !self.caret; self.focus.is_some() }
    fn blur(&mut self) { self.focus = None; }
    fn click(&mut self, at: (f32, f32), st: &mut Store) -> Hit {
        if self.field.is_some_and(|f| f.has(at)) { self.focus = Some(Instant::now()); self.caret = true; return Hit::Focus; }
        if let Some(i) = self.rows.iter().position(|q| q.has(at)) {
            let mut v = items(st);
            if let Some(it) = v.get_mut(i) { it.1 = !it.1; }
            put(st, &v);
            return Hit::Used;
        }
        Hit::No
    }
    fn key_char(&mut self, c: char, st: &mut Store) -> bool {
        match c {
            '\r' => {
                let t = self.input.trim().to_string();
                let mut v = items(st);
                if !t.is_empty() && v.len() < LIMIT { v.push((t, false)); put(st, &v); self.input.clear(); }
            }
            '\u{8}' => { self.input.pop(); }
            '\u{1b}' => { self.input.clear(); self.focus = None; }
            '\u{16}' => self.input.push_str(&crate::win::clipboard_text().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ")),
            c if !c.is_control() => self.input.push(c),
            _ => return false,
        }
        self.caret = true;
        true
    }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        vec![item(st.tr("Убрать выполненные"), false, 1), item(st.tr("Очистить всё"), false, 2)]
    }
    fn command(&mut self, id: u32, st: &mut Store) {
        let v: Vec<_> = if id == 1 { items(st).into_iter().filter(|i| !i.1).collect() } else { vec![] };
        put(st, &v);
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let v = items(st);
        let done = v.iter().filter(|i| i.1).count();
        let c = if !v.is_empty() && done == v.len() { GREEN } else { p.accent };
        let cw = p.chip(&st.trf("{} из {}", &[&done.to_string(), &v.len().to_string()]), c);
        p.title(&st.tr("Дела"), cw);
        self.rows.clear();
        let mut y = 42.0;
        for (t, d) in &v {
            let l = line(t, p.card.w);
            let h = l.h.max(20.0);
            let m = (28.0, y + 10.0);
            if *d {
                p.dot(m, 10.0, p.accent);
                p.stroke(&p.path((m.0 - 4.0, m.1 + 0.3), &[], &[(m.0 - 1.2, m.1 + 3.2), (m.0 + 4.2, m.1 - 3.0)], false), [1.0; 4], 2.0);
                p.strike(&l, t.encode_utf16().count());
            } else {
                p.circle(m, 9.0, p.dim, 2.0);
            }
            p.put(&l, 48.0, y + (h - l.h) / 2.0, if *d { p.dim } else { p.fg });
            self.rows.push(r(18.0, y, p.card.w - 36.0, h));
            y += h + 4.0;
        }
        let f = r(18.0, y, p.card.w - 36.0, 31.0);
        self.field = (v.len() < LIMIT).then_some(f);
        p.round(f, 10.0, alpha([1.0; 4], if p.dark { 24.0 } else { 110.0 }));
        let inner = r(f.x + 12.0, f.y, f.w - 24.0, f.h);
        if self.input.is_empty() && self.focus.is_none() {
            p.text(inner, &st.tr("Новое дело — Enter"), p.dim, 13.0, Font::Ui, Al::Left);
        } else {
            // длинный текст — видно конец, где печатают
            let mut s = self.input.as_str();
            let mut l = layout(s, Font::Ui, 13.0, 4000.0, false, false);
            while l.w > inner.w - 3.0 {
                s = &s[s.chars().next().map(char::len_utf8).unwrap_or(1)..];
                l = layout(s, Font::Ui, 13.0, 4000.0, false, false);
            }
            p.put(&l, inner.x, f.y + (f.h - l.h) / 2.0, p.fg);
            if self.focus.is_some() && self.caret { p.line((inner.x + l.w + 1.0, f.y + 7.0), (inner.x + l.w + 1.0, f.bottom() - 7.0), p.fg, 1.2, false); }
        }
    }
}
