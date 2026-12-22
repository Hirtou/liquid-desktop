//! Гифка: своя, с размером, скоростью и обрезкой. Кадры читаются по одному, когда пришло их время.
use std::time::Instant;
use crate::paint::*;
use super::{picture::*, *};
use crate::{app::{self, Cmd}, ask, pic::Anim};

const EXTS: [&str; 2] = [".gif", ".webp"];
pub struct Gif { key: &'static str, path: Option<String>, anim: Option<Anim>, img: Option<Img>, next: Instant, turned: Instant, slide: Slide, ed: Editor }
impl Gif {
    pub fn new(key: &'static str) -> Gif { let n = Instant::now(); Gif { key, path: None, anim: None, img: None, next: n, turned: n, slide: Slide::default(), ed: Editor::default() } }
    fn cells(&self, st: &Store) -> (u32, u32) { cells(st, self.key, &SIZES, (2, 2)) }
    fn speed(&self, st: &Store) -> i32 { (st.num(self.key, "speed").unwrap_or(100.0) as i32).clamp(25, 300) }
    fn frame(&self) -> (f32, f32) { self.img.as_ref().map(|i| (i.w as f32, i.h as f32)).unwrap_or((1.0, 1.0)) }
    fn crop(&self, st: &Store) -> Crop { let (w, h) = self.frame(); read_rect(st.get(self.key, "rect")).unwrap_or_else(|| fit_rect(w, h, aspect(self.cells(st)), 0.5, 0.5, 1.0)) }
    fn now(&self, st: &Store) -> Option<String> { st.get(self.key, "file").and_then(|v| v.as_str()).map(String::from) }
    fn real(&self, st: &Store) -> Vec<String> { files(st, self.key).into_iter().filter(|f| std::path::Path::new(f).is_file()).collect() }
    fn load(&mut self, st: &Store) {
        self.path = self.now(st);
        (self.anim, self.img) = (self.path.as_ref().and_then(|p| Anim::open(p)), None);
        self.step(st);
    }
    fn step(&mut self, st: &Store) {
        let Some(a) = &mut self.anim else { return };
        let Some((pic, ms)) = a.next() else { self.anim = None; crate::log::line("гифка не читается"); return };
        self.img = Some(Img::new(pic));
        let now = Instant::now();
        let d = Duration::from_millis((ms as f32 * 100.0 / self.speed(st) as f32) as u64).max(Duration::from_millis(10));
        self.next = if self.next + d < now { now + d } else { self.next + d }; // копим срок: скорость не плывёт
    }
    fn show(&mut self, path: Option<String>, st: &mut Store) {
        let mut rects = st.get(self.key, "rects").cloned().filter(|v| v.is_object()).unwrap_or_else(|| serde_json::json!({}));
        if let (Some(c), Some(q)) = (self.now(st), st.get(self.key, "rect").filter(|v| v.is_array())) { rects[c.as_str()] = q.clone(); }
        let old = path.as_ref().and_then(|p| rects.get(p.as_str())).filter(|v| v.is_array()).cloned();
        match old { Some(q) => st.set(self.key, "rect", q), None => st.unset(self.key, "rect") }
        let all = files(st, self.key);
        rects.as_object_mut().unwrap().retain(|k, _| all.contains(k) || Some(k) == path.as_ref());
        st.set(self.key, "rects", rects);
        match path { Some(p) => st.set(self.key, "file", p.into()), None => st.unset(self.key, "file") }
        st.save();
        self.load(st);
    }
    fn go(&mut self, d: i64, st: &mut Store) {
        let v = self.real(st);
        if v.len() < 2 { return; }
        let i = self.now(st).and_then(|c| v.iter().position(|f| *f == c)).map(|i| i as i64).unwrap_or(-1);
        self.show(Some(v[(i + d).rem_euclid(v.len() as i64) as usize].clone()), st);
        self.turned = Instant::now();
    }
    fn set_files(&mut self, v: Vec<String>, show: usize, st: &mut Store) {
        let v = unique(v, 30);
        st.set(self.key, "files", v.clone().into());
        self.show(v.get(show.min(v.len().max(1) - 1)).cloned(), st);
    }
    fn set_size(&mut self, c: (u32, u32), st: &mut Store) {
        let was = self.crop(st);
        set_cells(st, self.key, c);
        if self.img.is_some() { let (w, h) = self.frame(); st.set(self.key, "rect", serde_json::json!(refit(was, w, h, aspect(c)))); } else { st.unset(self.key, "rect"); }
        st.save();
        app::send(Cmd::Fit(self.key));
    }
    fn pick(&self, id: u32, st: &Store) { ask::files(self.key, id, &st.tr("Гифки (можно несколько)"), &st.tr("Гифки"), "*.gif;*.webp", true, false); }
}
impl Widget for Gif {
    fn key(&self) -> &'static str { self.key }
    fn title(&self) -> &'static str { "Гифка" }
    fn about(&self) -> &'static str { "Своя гифка: размер, скорость, обрезка" }
    fn size(&self, st: &Store) -> (f32, f32) { px(self.cells(st)) }
    fn takes_files(&self) -> bool { true }
    fn pane_dark(&self) -> Option<bool> { Some(true) }
    fn every(&self, _st: &Store) -> Duration {
        let d = if self.anim.as_ref().is_some_and(|a| a.len() > 1) { self.next.saturating_duration_since(Instant::now()).min(Duration::from_millis(500)) } else { Duration::from_millis(500) };
        if self.slide.moving() { d.min(Duration::from_millis(16)) } else { d }
    }
    fn tick(&mut self, st: &mut Store) -> bool {
        if self.now(st) != self.path { self.load(st); return true; }
        let mut draw = self.slide.moving();
        if let Some(n) = self.slide.tick(0.22) { if n != 0 { self.go(n as i64, st); self.slide.go(n as f32 * (px(self.cells(st)).0 + 12.0)); } }
        if !self.ed.open && self.turned.elapsed().as_secs() as i64 >= every(st, self.key, 30) { self.turned = Instant::now(); if self.real(st).len() > 1 { self.go(1, st); return true; } }
        if self.anim.as_ref().is_some_and(|a| a.len() > 1) && Instant::now() >= self.next { self.step(st); draw = true; }
        draw
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let Some(img) = &self.img else { draw_add(p, &st.tr("Добавить гифку"), &st.tr("или перетащи сюда")); return };
        let q = p.card;
        p.clip_round(q, 26.0, || p.image(img, r(q.x + self.slide.x, q.y, q.w, q.h), Some(part(img.w, img.h, self.crop(st), q.w / q.h))));
        let v = files(st, self.key);
        finish(p, v.len(), self.now(st).and_then(|c| v.iter().position(|f| *f == c)));
    }
    fn tap(&mut self, _at: (f32, f32), st: &mut Store) -> bool {
        if self.anim.is_none() { self.pick(1, st); } else if !by_swipe(st, self.key) { self.go(1, st); }
        true
    }
    fn swiping(&self, st: &Store) -> bool { by_swipe(st, self.key) && files(st, self.key).len() > 1 }
    fn swipe(&mut self, dx: f32, end: bool, st: &mut Store) { if end { self.slide.drop(dx, px(self.cells(st)).0, 12.0); } else { self.slide.drag(dx); } }
    fn dropped(&mut self, v: Vec<String>, add: bool, st: &mut Store) -> bool {
        let v: Vec<String> = v.into_iter().filter(|p| has_ext(p, &EXTS) && std::path::Path::new(p).is_file()).collect();
        if v.is_empty() { return false; }
        let have = files(st, self.key);
        if add && !have.is_empty() { let n = have.len(); self.set_files([have, v].concat(), n, st); } else { self.set_files(v, 0, st); }
        true
    }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        let (mut v, n) = (vec![sizes_menu(st, self.cells(st), &SIZES)], files(st, self.key).len());
        if self.anim.is_some() { v.push(item(st.tr("Редактор гифки…"), false, 20)); }
        v.push(item(st.tr("Выбрать гифки…"), false, 22));
        if n > 0 { v.push(item(st.tr("Добавить гифки…"), false, 23)); }
        if n > 1 {
            v.extend([item(st.tr("Следующая гифка"), false, 25), item(st.tr("Убрать эту гифку"), false, 26)]);
            v.extend(turn_menu(st, self.key, 30));
        }
        v.push(item(st.tr("Ещё одна гифка"), false, 50));
        v
    }
    fn command(&mut self, id: u32, st: &mut Store) {
        match id {
            0..=10 => self.set_size(SIZES[id as usize], st),
            20 => self.ed.show(self.key, st.tr("Редактор гифки"), true),
            22 => self.pick(3, st),
            23 => self.pick(2, st),
            25 => self.go(1, st),
            26 => {
                let (mut v, cur) = (files(st, self.key), self.now(st));
                let Some(i) = cur.and_then(|c| v.iter().position(|f| *f == c)).filter(|_| v.len() > 1) else { return };
                v.remove(i);
                st.unset(self.key, "rect");
                let n = i % v.len();
                self.set_files(v, n, st);
            }
            50 => app::send(Cmd::Copy(self.key)),
            _ => { turn_command(st, self.key, id); self.turned = Instant::now(); }
        }
    }
    fn answer(&mut self, id: u32, text: String, st: &mut Store) {
        let v: Vec<String> = text.lines().filter(|l| !l.is_empty()).map(String::from).collect();
        if v.is_empty() { return; }
        if id == 2 { let have = files(st, self.key); let n = have.len(); self.set_files([have, v].concat(), n, st); } else { self.set_files(v, 0, st); }
        if id == 3 && self.anim.is_some() { self.ed.show(self.key, st.tr("Редактор гифки"), true); }
    }
    fn pane(&mut self, u: &mut crate::ui::Ui, p: &Paint, st: &mut Store) -> bool {
        let v = self.real(st);
        let at = self.now(st).and_then(|c| v.iter().position(|f| *f == c)).unwrap_or(0);
        let view = View { title: st.tr("Редактор гифки"), pick: st.tr("Выбрать гифку…"), img: self.img.as_ref(), size: self.frame(), crop: self.crop(st), cells: self.cells(st), speed: Some(self.speed(st)), at, n: v.len() };
        match self.ed.paint(u, p, st, view) {
            None => return false,
            Some(Ed::Rect(c)) => st.set(self.key, "rect", serde_json::json!(c)),
            Some(Ed::Cells(c)) => self.set_size(c, st),
            Some(Ed::Speed(n)) => st.set(self.key, "speed", n.into()),
            Some(Ed::Step(d)) => self.go(d as i64, st),
            Some(Ed::Pick) => self.pick(1, st),
            Some(Ed::Reset) => { st.unset(self.key, "rect"); st.set(self.key, "speed", 100.into()); st.save(); }
            Some(Ed::Done) => app::send(Cmd::Shut(self.key)),
        }
        true
    }
    fn pane_every(&self) -> Option<Duration> { Some(Duration::from_millis(40)) }
    fn pane_closed(&mut self, st: &mut Store) { self.ed = Editor::default(); st.save(); self.turned = Instant::now(); }
    fn summary(&self, st: &Store) -> String {
        let n = files(st, self.key).len();
        if n == 0 { return st.tr("Гифки не выбраны"); }
        let few = |a: &str, b: &str, c: &str| format!("{n} {}", if n % 10 == 1 && n % 100 != 11 { a } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) { b } else { c });
        match st.lang() { "en" | "es" => format!("{n} GIF{}", if n == 1 { "" } else { "s" }), "uk" => few("гіфка", "гіфки", "гіфок"), _ => few("гифка", "гифки", "гифок") }
    }
}
