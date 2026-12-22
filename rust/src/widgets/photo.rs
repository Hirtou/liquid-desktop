//! Фото: одно, несколько или папка-слайдшоу. Картинки читает фоновый поток сразу уменьшенными под размер виджета.
use std::time::Instant;
use crate::paint::*;
use super::{picture::*, *};
use crate::{app::{self, Cmd}, ask, bg::Slot, pic};

const EXTS: [&str; 6] = [".jpg", ".jpeg", ".png", ".webp", ".bmp", ".gif"];
const MASK: &str = "*.jpg;*.jpeg;*.png;*.webp;*.bmp;*.gif";
const FADE: f32 = 0.45;
struct Shot { path: String, side: u32, size: (f32, f32), img: Option<Img> } // side — длинная сторона; None — не открылось
type Got = (String, u32, Option<((u32, u32), Pic)>);
pub struct Photo { key: &'static str, list: Vec<String>, read: Option<Instant>, index: i64, have: Vec<Shot>, load: Slot<Got>, shown: Option<String>, from: Option<(String, Instant)>, turned: Instant, slide: Slide, ed: Editor }
impl Photo {
    pub fn new(key: &'static str) -> Photo { Photo { key, list: vec![], read: None, index: 0, have: vec![], load: Slot::default(), shown: None, from: None, turned: Instant::now(), slide: Slide::default(), ed: Editor::default() } }
    fn cells(&self, st: &Store) -> (u32, u32) { cells(st, self.key, &SIZES, (2, 1)) }
    fn folder(&self, st: &Store) -> Option<String> { Some(st.str(self.key, "folder", "")).filter(|f| !f.is_empty()) }
    fn scan(&mut self, st: &Store) {
        self.read = Some(Instant::now());
        self.list = match self.folder(st).filter(|f| std::path::Path::new(f).is_dir()) {
            Some(f) => { let mut v: Vec<String> = std::fs::read_dir(f).map(|d| d.flatten().map(|e| e.path().to_string_lossy().into_owned()).filter(|p| has_ext(p, &EXTS)).collect()).unwrap_or_default(); v.sort(); v }
            None => files(st, self.key).into_iter().filter(|p| std::path::Path::new(p).is_file()).collect(),
        };
    }
    fn at(&self, d: i64) -> Option<String> { if self.list.is_empty() { None } else { Some(self.list[(self.index + d).rem_euclid(self.list.len() as i64) as usize].clone()) } }
    fn saved(&self, st: &Store, path: &str) -> Option<Crop> { read_rect(st.get(self.key, "rects").and_then(|r| r.get(path))) }
    fn crop(&self, st: &Store, path: &str, size: (f32, f32)) -> Crop { self.saved(st, path).unwrap_or_else(|| fit_rect(size.0, size.1, aspect(self.cells(st)), 0.5, 0.5, 1.0)) }
    fn shot(&self, path: &str) -> Option<&Shot> { self.have.iter().find(|s| s.path == path) }
    /// Дочитать то, чего не хватает: нынешнее фото, потом соседние.
    fn fetch(&mut self, st: &Store) {
        if self.load.busy() { return; }
        let near = if self.list.len() > 1 { vec![0, 1, -1] } else { vec![0] };
        let c = self.cells(st);
        for path in near.into_iter().filter_map(|d| self.at(d)) {
            let part = self.saved(st, &path).map(|r| r[2].max(r[3])).unwrap_or(1.0);
            let min = if self.ed.open { 1200 } else { 0 };
            let ok = self.shot(&path).is_some_and(|s| s.img.is_none() || { let need = need(s.size, c, part).max(min).min(2560); s.side as f32 >= need.min(s.size.0.max(s.size.1) as u32) as f32 * 0.98 });
            if ok { continue; }
            self.load.run(move || {
                let got = pic::size(&path).and_then(|z| { let side = need((z.0 as f32, z.1 as f32), c, part).max(min).min(2560); pic::file(&path, side).map(|p| (z, p)) });
                (path, 0, got)
            });
            return;
        }
    }
    fn go(&mut self, d: i64) { if self.list.len() > 1 { self.index += d; self.turned = Instant::now(); } }
    fn set_files(&mut self, v: Vec<String>, show: usize, st: &mut Store) {
        st.unset(self.key, "folder");
        st.unset(self.key, "file");
        st.set(self.key, "files", unique(v, 50).into());
        st.save();
        self.index = show as i64;
        self.scan(st);
    }
    fn set_folder(&mut self, f: String, st: &mut Store) {
        st.unset(self.key, "files");
        st.unset(self.key, "file");
        st.set(self.key, "folder", f.into());
        st.save();
        self.index = 0;
        self.scan(st);
    }
    fn set_rect(&mut self, path: &str, c: Option<Crop>, st: &mut Store) {
        let mut m = st.get(self.key, "rects").cloned().filter(|v| v.is_object()).unwrap_or_else(|| serde_json::json!({}));
        match c { Some(c) => m[path] = serde_json::json!(c), None => { m.as_object_mut().unwrap().shift_remove(path); } }
        st.set(self.key, "rects", m);
    }
    fn set_size(&mut self, c: (u32, u32), st: &mut Store) {
        set_cells(st, self.key, c);
        let paths: Vec<String> = st.get(self.key, "rects").and_then(|v| v.as_object()).map(|m| m.keys().cloned().collect()).unwrap_or_default();
        for p in paths { let n = pic::size(&p).map(|z| { let z = (z.0 as f32, z.1 as f32); refit(self.crop(st, &p, z), z.0, z.1, aspect(c)) }); self.set_rect(&p, n, st); }
        st.save();
        app::send(Cmd::Fit(self.key));
    }
    fn pick(&self, id: u32, st: &Store) { ask::files(self.key, id, &st.tr("Фото (можно несколько)"), &st.tr("Картинки"), MASK, true, false); }
}
/// Какой длинной стороны хватит, чтобы вырезанный кусок был вдвое чётче виджета.
fn need(size: (f32, f32), c: (u32, u32), part: f32) -> u32 {
    let q = px(c);
    let k = (q.0 / size.0).max(q.1 / size.1) * 2.0 / part.max(0.05);
    (size.0.max(size.1) * k.min(1.0)).ceil().max(1.0) as u32
}
impl Widget for Photo {
    fn key(&self) -> &'static str { self.key }
    fn title(&self) -> &'static str { "Фото" }
    fn about(&self) -> &'static str { "Одно или несколько фото, папка-слайдшоу" }
    fn size(&self, st: &Store) -> (f32, f32) { px(self.cells(st)) }
    fn takes_files(&self) -> bool { true }
    fn pane_dark(&self) -> Option<bool> { Some(true) }
    fn every(&self, _st: &Store) -> Duration { Duration::from_millis(if self.slide.moving() || self.from.is_some() { 16 } else { 250 }) }
    fn tick(&mut self, st: &mut Store) -> bool {
        if self.read.is_none_or(|t| t.elapsed().as_secs() >= 3) { let was = self.list.clone(); self.scan(st); if was != self.list { self.fetch(st); return true; } }
        let mut draw = self.slide.moving();
        if let Some(n) = self.slide.tick(0.28) { if n != 0 { self.go(n as i64); self.shown = self.at(0); } }
        if !self.ed.open && self.turned.elapsed().as_secs() as i64 >= every(st, self.key, 60) { self.turned = Instant::now(); self.go(1); }
        let now = self.at(0);
        if now != self.shown && now.as_ref().is_none_or(|p| self.shot(p).is_some()) {
            self.from = self.shown.take().filter(|p| self.shot(p).is_some_and(|s| s.img.is_some())).map(|p| (p, Instant::now()));
            self.shown = now;
            draw = true;
        }
        if let Some(f) = &self.from { draw = true; if f.1.elapsed().as_secs_f32() >= FADE { self.from = None; } }
        self.fetch(st);
        draw
    }
    fn woke(&mut self, st: &mut Store) -> bool {
        let Some((path, _, got)) = self.load.take() else { return false };
        self.have.retain(|s| s.path != path);
        self.have.push(match got { Some((z, p)) => Shot { side: p.w.max(p.h), path, size: (z.0 as f32, z.1 as f32), img: Some(Img::new(p)) }, None => Shot { path, side: 0, size: (0.0, 0.0), img: None } });
        let keep: Vec<String> = [self.at(0), self.at(1), self.at(-1), self.shown.clone(), self.from.as_ref().map(|f| f.0.clone())].into_iter().flatten().collect();
        self.have.retain(|s| keep.contains(&s.path));
        self.tick(st);
        true
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        if self.list.is_empty() { draw_add(p, &st.tr("Добавить фото"), &st.tr("или перетащи сюда")); return; }
        let q = p.card;
        let put = |path: &Option<String>, dx: f32, a: f32| {
            let Some(s) = path.as_ref().and_then(|x| self.shot(x)) else { return };
            let Some(img) = &s.img else { return };
            p.image_at(img, r(q.x + dx, q.y, q.w, q.h), Some(part(img.w, img.h, self.crop(st, &s.path, s.size), q.w / q.h)), a);
        };
        p.clip_round(q, 26.0, || {
            if self.slide.x != 0.0 {
                let side = if self.slide.x < 0.0 { 1.0 } else { -1.0 };
                put(&self.at(0), self.slide.x, 1.0);
                put(&self.at(side as i64), self.slide.x + side * (q.w + 12.0), 1.0);
            } else if let Some((old, t)) = &self.from {
                let t = (t.elapsed().as_secs_f32() / FADE).min(1.0);
                put(&Some(old.clone()), 0.0, 1.0);
                put(&self.shown, 0.0, t * t * (3.0 - 2.0 * t));
            } else { put(&self.shown, 0.0, 1.0); }
        });
        let n = self.list.len();
        finish(p, n, Some(self.index.rem_euclid(n as i64) as usize));
    }
    fn tap(&mut self, _at: (f32, f32), st: &mut Store) -> bool {
        if self.list.is_empty() { self.pick(1, st); } else if !by_swipe(st, self.key) { self.go(1); self.fetch(st); }
        true
    }
    fn swiping(&self, st: &Store) -> bool { by_swipe(st, self.key) && self.list.len() > 1 }
    fn swipe(&mut self, dx: f32, end: bool, st: &mut Store) { self.from = None; if end { self.slide.drop(dx, px(self.cells(st)).0, 0.0); } else { self.slide.drag(dx); } }
    fn dropped(&mut self, v: Vec<String>, add: bool, st: &mut Store) -> bool {
        if v.len() == 1 && std::path::Path::new(&v[0]).is_dir() { self.set_folder(v[0].clone(), st); return true; }
        let v: Vec<String> = v.into_iter().filter(|p| has_ext(p, &EXTS) && std::path::Path::new(p).is_file()).collect();
        if v.is_empty() { return false; }
        let have = files(st, self.key);
        if add && !have.is_empty() && self.folder(st).is_none() { let n = have.len(); self.set_files([have, v].concat(), n, st); } else { self.set_files(v, 0, st); }
        true
    }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        let mut v = vec![sizes_menu(st, self.cells(st), &SIZES)];
        let has = !self.list.is_empty();
        if has { v.push(item(st.tr("Редактор фото…"), false, 20)); v.push(item(st.tr("Открыть фото"), false, 21)); }
        v.push(item(st.tr("Выбрать фото…"), false, 22));
        if !files(st, self.key).is_empty() { v.push(item(st.tr("Добавить фото…"), false, 23)); }
        v.push(item(st.tr("Выбрать папку (слайдшоу)…"), false, 24));
        if self.list.len() > 1 {
            v.push(item(st.tr("Следующее фото"), false, 25));
            if self.folder(st).is_none() { v.push(item(st.tr("Убрать это фото"), false, 26)); }
            v.extend(turn_menu(st, self.key, 60));
        }
        v.push(item(st.tr("Ещё одна фоторамка"), false, 50));
        v
    }
    fn command(&mut self, id: u32, st: &mut Store) {
        match id {
            0..=10 => self.set_size(SIZES[id as usize], st),
            20 => { self.ed.show(self.key, st.tr("Редактор фото"), false); self.fetch(st); }
            21 => if let Some(p) = self.at(0) { crate::win::open(&p); },
            22 | 23 => self.pick(id - 21, st),
            24 => ask::files(self.key, 3, &st.tr("Папка с фото"), "", "", false, true),
            25 => self.go(1),
            26 => if let (Some(gone), true) = (self.at(0), self.list.len() > 1) { let v: Vec<String> = files(st, self.key).into_iter().filter(|f| *f != gone).collect(); let n = self.index.rem_euclid(v.len().max(1) as i64) as usize; self.set_files(v, n, st); },
            50 => app::send(Cmd::Copy(self.key)),
            _ => { turn_command(st, self.key, id); self.turned = Instant::now(); }
        }
    }
    fn answer(&mut self, id: u32, text: String, st: &mut Store) {
        let v: Vec<String> = text.lines().filter(|l| !l.is_empty()).map(String::from).collect();
        if v.is_empty() { return; }
        match id { 1 => self.set_files(v, 0, st), 2 => { let have = files(st, self.key); let n = have.len(); self.set_files([have, v].concat(), n, st); } _ => self.set_folder(v[0].clone(), st) }
        self.fetch(st);
    }
    fn pane(&mut self, u: &mut crate::ui::Ui, p: &Paint, st: &mut Store) -> bool {
        let path = self.at(0).unwrap_or_default();
        let s = self.have.iter().find(|s| s.path == path);
        let size = s.map(|s| s.size).unwrap_or_default();
        let n = self.list.len();
        let v = View { title: st.tr("Редактор фото"), pick: st.tr("Выбрать фото…"), img: s.and_then(|s| s.img.as_ref()), size, crop: self.crop(st, &path, (size.0.max(1.0), size.1.max(1.0))), cells: self.cells(st), speed: None, at: self.index.rem_euclid(n.max(1) as i64) as usize, n };
        match self.ed.paint(u, p, st, v) {
            None => return false,
            Some(Ed::Rect(c)) => self.set_rect(&path, Some(c), st),
            Some(Ed::Cells(c)) => self.set_size(c, st),
            Some(Ed::Step(d)) => { self.go(d as i64); self.fetch(st); }
            Some(Ed::Pick) => self.pick(1, st),
            Some(Ed::Reset) => { self.set_rect(&path, None, st); st.save(); }
            Some(Ed::Done) => app::send(Cmd::Shut(self.key)),
            Some(Ed::Speed(_)) => {}
        }
        true
    }
    fn pane_closed(&mut self, st: &mut Store) { self.ed = Editor::default(); st.save(); self.turned = Instant::now(); }
    fn summary(&self, st: &Store) -> String {
        if let Some(f) = self.folder(st) {
            let n = std::fs::read_dir(&f).map(|d| d.flatten().filter(|e| has_ext(&e.path().to_string_lossy(), &EXTS)).count()).unwrap_or(0);
            let name = f.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(&f).to_string();
            return st.trf("Папка «{}» · {} фото", &[&name, &n.to_string()]);
        }
        match files(st, self.key).len() { 0 => st.tr("Фото не выбраны"), n => st.trf("{} фото", &[&n.to_string()]) }
    }
}
