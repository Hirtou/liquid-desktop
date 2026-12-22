//! Слова песни: текущая строка крупно и заливается по мере пения, соседние — меньше и бледнее.
use super::*;
use crate::{bg::Slot, lrc, lrc::Lyrics, media, media::State, paint::*};
use std::sync::Arc;
use std::time::Instant;
const LEAD: f64 = 0.25;
const BIG: f32 = 21.0;
const DOTS: f32 = 30.0;
type Song = (String, String);
type Found = Result<Option<Lyrics>, String>;
#[derive(Default, PartialEq)]
enum Status { #[default] Idle, Loading, Ok, None, Error }
#[derive(Default)]
pub struct Words {
    s: Option<Arc<State>>, ver: u32, src: Option<Arc<Pic>>, cover: Option<Img>, color: Col, song: Option<Song>, l: Lyrics, status: Status, slot: Slot<(Song, Found)>, again: Option<Instant>,
    lines: Vec<(f32, f32, Option<Line>)>, width: f32, i: i32, off: f32, to: f32, last: Option<Instant>, times: (i32, Vec<(f64, f64, u32, u32)>), drawn: (i32, i32, i32),
}
fn pause(s: &str) -> bool { matches!(s.trim(), "" | "♪") }
impl Words {
    fn load(&mut self, st: &Store) {
        let (Some(song), Some(s)) = (self.song.clone(), &self.s) else { return };
        let (root, dur, w) = (st.root.clone(), s.duration, !st.read_only);
        self.status = Status::Loading;
        self.slot.run(move || { let r = lrc::find(&root, w, &song.1, &song.0, dur); (song, r) });
    }
    fn lay(&mut self, width: f32) {
        if self.width == width { return; }
        self.width = width;
        let mut y = DOTS + 12.0;
        self.lines = self.l.lines().iter().map(|t| {
            let l = (!pause(t)).then(|| layout(t, Font::Semi, BIG, width, true, false));
            let h = l.as_ref().map_or(DOTS, |l| l.h);
            let q = (y, h, l);
            y += h + 12.0;
            q
        }).collect();
    }
    fn anchor(&self, i: i32) -> f32 { self.lines.get(i as usize).filter(|_| i >= 0).map_or(DOTS / 2.0, |l| l.0 + l.1 / 2.0) }
    fn pos(&self) -> f64 { self.s.as_ref().map_or(0.0, |s| s.now()) + LEAD }
    fn dots(&self) -> bool { self.status == Status::Ok && !self.lines.is_empty() && (self.i < 0 || self.lines.get(self.i as usize).is_some_and(|l| l.2.is_none())) }
    fn sync(&mut self, wide: f32) {
        if self.status != Status::Ok { return; }
        self.lay(wide);
        let pos = self.pos();
        let i = if !self.l.synced.is_empty() { self.l.synced.partition_point(|l| l.0 <= pos) as i32 - 1 } else {
            let (n, d) = (self.l.plain.len() as f64, self.s.as_ref().map_or(0.0, |s| s.duration));
            if d > 0.0 { (pos / d * n).min(n - 1.0) as i32 } else { 0 }
        };
        if i != self.i {
            let jump = (i - self.i).abs() > 3; // перемотали — без долгой прокрутки
            self.i = i;
            self.to = self.anchor(i);
            if jump { self.off = self.to; }
        }
    }
    /// Докуда спета строка: в знаках utf-16, дробное — внутри слова.
    fn sung(&mut self) -> Option<f32> {
        if self.l.synced.is_empty() || self.i < 0 { return None; }
        if self.times.0 != self.i { self.times = (self.i, lrc::times(&self.l, self.i as usize)); }
        let pos = self.pos();
        for (s, e, a, b) in &self.times.1 {
            if pos < *s { return Some(*a as f32); }
            if pos < *e { return Some(*a as f32 + (b - a) as f32 * ((pos - s) / (e - s).max(0.01)) as f32); }
        }
        Some(self.l.synced[self.i as usize].1.encode_utf16().count() as f32)
    }
}
fn wide(w: &Words, st: &Store) -> f32 { w.size(st).0 - 40.0 }
impl Widget for Words {
    fn key(&self) -> &'static str { "lyrics" }
    fn title(&self) -> &'static str { "Слова песни" }
    fn about(&self) -> &'static str { "Текст того, что играет сейчас" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("tall", "Высокий"), ("wide", "Широкий")] }
    fn size(&self, st: &Store) -> (f32, f32) { if shape(self, st) == "wide" { grid(2, 1) } else { grid(2, 2) } }
    fn double(&mut self, _: &mut Store) { match &self.s { Some(s) => media::open(s.source, &s.app), None => media::open("spotify", "") } }
    fn seen(&mut self, on: bool) { if on { media::start(); } }
    fn every(&self, _: &Store) -> Duration {
        let play = self.status == Status::Ok && self.s.as_ref().is_some_and(|s| s.playing);
        Duration::from_millis(if (self.to - self.off).abs() > 0.3 { 16 } else if play { 33 } else { 1000 })
    }
    fn tick(&mut self, st: &mut Store) -> bool {
        if self.again.is_some_and(|t| Instant::now() >= t) { self.again = None; if self.status == Status::Error { self.load(st); return true; } }
        self.sync(wide(self, st));
        let dt = self.last.replace(Instant::now()).map_or(0.0, |t| t.elapsed().as_secs_f32()).min(0.05);
        let d = self.to - self.off;
        self.off = if d.abs() > 0.3 { self.off + d * (1.0 - (-dt * 9.0).exp()) } else { self.to };
        if self.status != Status::Ok { return false; }
        let key = (self.i, (self.off * 10.0) as i32, self.sung().map_or(-1, |v| (v * 100.0) as i32));
        let same = key == self.drawn;
        self.drawn = key;
        !same || (self.dots() && self.s.as_ref().is_some_and(|s| s.playing))
    }
    fn woke(&mut self, st: &mut Store) -> bool {
        let mut dirty = false;
        if let Some((song, r)) = self.slot.take() {
            if Some(&song) == self.song.as_ref() {
                dirty = true;
                (self.i, self.width) = (-9, 0.0);
                self.times.0 = -9;
                match r {
                    Ok(Some(l)) => (self.l, self.status) = (l, Status::Ok),
                    Ok(None) => self.status = Status::None,
                    Err(_) => { self.status = Status::Error; self.again = Some(Instant::now() + Duration::from_secs(15)); }
                }
                self.sync(wide(self, st));
            } else { self.load(st); } // пока искали, песня сменилась
        }
        let (v, s) = media::get();
        if v == self.ver { return dirty; }
        self.ver = v;
        let c = s.as_ref().and_then(|s| s.cover.clone());
        if match (&c, &self.src) { (Some(a), Some(b)) => !Arc::ptr_eq(a, b), (None, None) => false, _ => true } {
            self.cover = c.as_ref().map(|c| Img::new((**c).clone()));
            self.color = c.as_ref().map_or([0.0; 4], |c| c.accent());
            self.src = c;
        }
        let song = s.as_ref().map(|s| (s.title.clone(), s.artist.clone()));
        self.s = s;
        if song.is_some() && song != self.song {
            (self.song, self.l, self.i, self.off, self.to, self.width) = (song, Lyrics::default(), -9, DOTS / 2.0, DOTS / 2.0, 0.0);
            self.lines.clear();
            self.load(st);
        }
        true
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let body = r(20.0, 58.0, p.card.w - 40.0, p.card.h - 68.0);
        self.sync(body.w);
        if self.cover.is_some() && self.s.is_some() { p.shade(p.card, 26.0, (0.0, 0.0), (0.0, p.card.h), &[(0.0, alpha(self.color, if p.dark { 110.0 } else { 80.0 })), (0.75, alpha(self.color, 0.0))]); }
        let dim = alpha(p.fg, 130.0);
        if let Some(s) = &self.s {
            let c = r(18.0, 14.0, 32.0, 32.0);
            if let Some(i) = &self.cover { p.cover(i, c, 8.0) } else { p.round(c, 8.0, [0.5, 0.5, 0.55, 70.0 / 255.0]) }
            p.text(r(60.0, 13.0, p.card.w - 78.0, 18.0), if s.title.is_empty() { "—" } else { &s.title }, p.fg, 13.0, Font::Semi, Al::Left);
            p.text(r(60.0, 30.0, p.card.w - 78.0, 16.0), &s.artist, dim, 11.0, Font::Ui, Al::Left);
        }
        let msg = if self.s.is_none() { "Сейчас ничего не играет" } else { match self.status { Status::Loading => "Ищу слова…", Status::Error => "Нет связи с базой текстов", Status::None => "Слов к этой песне не нашлось", _ if self.l.instrumental && self.lines.is_empty() => "Без слов", _ => "" } };
        if !msg.is_empty() { return p.text(body, &st.tr(msg), dim, 15.0, Font::Semi, Al::Center); }
        let sung = self.sung();
        let shift = body.h * 0.36 - self.off;
        let k = [0.0, 0.0, 0.0, 1.0];
        let mask = [(0.0, [0.0; 4]), (26.0 / body.h, k), (1.0 - 54.0 / body.h, k), (1.0, [0.0; 4])];
        p.clip(None, body, 1.0, Some(&mask), || {
            if self.dots() {
                let play = self.s.as_ref().is_some_and(|s| s.playing);
                for i in 0..3 {
                    let ph = if play { ((unix() % 3000.0) as f32 * 2.2 - i as f32 * 0.45).rem_euclid(3.0) } else { 1.0 };
                    let v = (1.0 - (ph - 1.0).abs()).max(0.0);
                    p.dot((body.x + 14.0 + i as f32 * 18.0, body.y + self.anchor(self.i) + shift), 4.5 + 1.8 * v, alpha(p.fg, 90.0 + 165.0 * v));
                }
            }
            for (i, (top, h, l)) in self.lines.iter().enumerate() {
                let (Some(l), y) = (l, top + shift) else { continue };
                if y + h < -10.0 || y > body.h + 10.0 { continue; }
                let near = (1.0 - (top + h / 2.0 - self.off).abs() / 70.0).max(0.0);
                let dimc = alpha(p.fg, if (i as i32) < self.i { 80.0 } else { 125.0 });
                p.put_at(body.x, body.y + y + h / 2.0, (15.0 + 6.0 * near) / BIG, 0.0, || {
                    let y = -h / 2.0;
                    let Some(f) = sung.filter(|_| i as i32 == self.i) else { return p.put(l, 0.0, y, if i as i32 == self.i { p.fg } else { dimc }) };
                    for (a, n, ry, rh) in l.rows() {
                        let w = l.pos_of(a + n - 1).0.max(1.0) + 40.0;
                        let q = r(0.0, y + ry, body.w, rh);
                        let c = if f >= (a + n) as f32 { p.fg } else if f <= a as f32 { dimc } else {
                            let j = f as u32;
                            let g = l.span(j, 1).first().copied().unwrap_or_default();
                            let (x0, x1) = (g.x, g.right());
                            let e = (x0 + (x1 - x0) * (f - j as f32)) / w;
                            p.clip(None, q, 1.0, None, || p.put_grad(l, 0.0, y, (0.0, 0.0), (w, 0.0), &[(0.0, p.fg), ((e - 8.0 / w).max(0.0), p.fg), ((e + 8.0 / w).min(1.0), dimc), (1.0, dimc)]));
                            continue;
                        };
                        p.clip(None, q, 1.0, None, || p.put(l, 0.0, y, c));
                    }
                });
            }
        });
    }
}
