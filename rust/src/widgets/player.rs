//! Плеер: обложка, трек, кнопки, перемотка-комета, волна под музыку, сердечко и «Дальше» из Spotify.
use super::*;
use crate::{bg::Slot, comet, media, media::{Cmd, State}, paint::*, spectrum, spotify::Spotify};
use std::sync::Arc;
const N: usize = 28;
const ON: Col = rgb(0x1ed760);
type Song = (String, String);
#[derive(Default)]
pub struct Player {
    s: Option<Arc<State>>, ver: u32, src: Option<Arc<Pic>>, cover: Option<Img>, color: Col, song: Option<Song>, api: Option<Spotify>, logged: bool,
    id: Option<String>, liked: Option<bool>, next: Option<Song>, likes: Slot<(Song, Option<(String, bool)>)>, nexts: Slot<(Song, Option<Song>)>, login: Slot<Result<(), String>>,
    hits: Vec<(&'static str, R)>, bar: R, morph: comet::Morph, seek: Option<f32>, on: bool, seen: bool, wave: [f32; N], band: [f32; N], peak: f32,
}
impl Player {
    fn api(&mut self, st: &Store) -> Spotify { self.api.get_or_insert_with(|| Spotify { path: st.root.join("config.json"), w: st.words.clone() }).clone() }
    fn ask(&mut self, st: &Store) { // в любимых ли и что дальше
        let (api, Some(song)) = (self.api(st), self.song.clone()) else { return };
        if !self.logged || st.read_only { return; }
        let (a, k) = (api.clone(), song.clone());
        self.likes.run(move || {
            let r = (|| { let (id, name) = a.current()?.ok_or("")?; let (n, t) = (name.to_lowercase(), k.0.to_lowercase());
                if n == t || n.starts_with(&t.chars().take(12).collect::<String>()) { Ok(Some((id.clone(), a.liked(&id)?))) } else { Ok::<_, String>(None) } })();
            (k, r.unwrap_or_else(|e| { if !e.is_empty() { crate::log::line(&format!("сердечко: {e}")); } None }))
        });
        self.nexts.run(move || { let r = if api.can_queue() { api.up_next() } else { Ok(None) }; (song, r.unwrap_or_else(|e| { crate::log::line(&format!("дальше: {e}")); None })) });
    }
    fn heart(&mut self, st: &mut Store) {
        let api = self.api(st);
        if api.client().is_empty() {
            let t = st.tr("Чтобы ставить лайки, нужен вход в Spotify (один раз, в браузере).\n\n1. Открой developer.spotify.com/dashboard и войди своим аккаунтом Spotify.\n2. Create app: имя любое, Redirect URI:  ")
                + crate::spotify::REDIRECT + &st.tr(",  API: Web API.\n3. Скопируй Client ID приложения и вставь сюда:");
            return crate::ask::text("player", 1, &st.tr("Spotify — любимые треки"), &t, "", false);
        }
        if !self.logged { return self.enter(st); }
        let (Some(id), Some(song)) = (self.id.clone(), self.song.clone()) else { return self.ask(st) };
        let on = !self.liked.unwrap_or(false);
        self.liked = Some(on);
        self.likes.run(move || { let r = api.set_liked(&id, on); if let Err(e) = &r { crate::log::line(&format!("сердечко: {e}")); crate::ask::info("Spotify", &api.w.trf("Не получилось поставить лайк: {}", &[e])); } (song, Some((id, on == r.is_ok()))) });
    }
    fn enter(&mut self, st: &Store) { let a = self.api(st); self.login = Slot::default(); self.login.run(move || a.login()); } // прошлый вход мог остаться без ответа
    fn leave(&mut self, st: &Store) { self.api(st).logout(); self.logged = false; (self.id, self.liked, self.next) = (None, None, None); }
    fn frac(&self, x: f32) -> f32 { ((x - self.bar.x) / self.bar.w.max(1.0)).clamp(0.0, 1.0) }
    fn send(&mut self, c: Cmd) { media::command(c); (self.ver, self.s) = media::get(); }
}
impl Widget for Player {
    fn key(&self) -> &'static str { "player" }
    fn title(&self) -> &'static str { "Плеер" }
    fn about(&self) -> &'static str { "Spotify, YouTube Music, Яндекс Музыка, SoundCloud: обложка, трек, кнопки" }
    fn size(&self, _: &Store) -> (f32, f32) { grid(2, 1) }
    fn double(&mut self, _: &mut Store) { match &self.s { Some(s) => media::open(s.source, &s.app), None => media::open("spotify", "") } }
    fn seen(&mut self, on: bool) { self.seen = on; if on { media::start(); } else if self.on { self.on = false; spectrum::release(); } }
    fn leave(&mut self, _: &mut Store) { self.seen(false); }
    fn every(&self, _: &Store) -> Duration {
        let play = self.s.as_ref().is_some_and(|s| s.playing);
        Duration::from_millis(if self.morph.moving() { 16 } else if (play && self.seen) || self.wave.iter().any(|v| *v > 0.0) { 66 } else { 1000 })
    }
    fn tick(&mut self, st: &mut Store) -> bool {
        if self.api.is_none() { self.logged = self.api(st).logged(); }
        let live = self.seen && self.s.as_ref().is_some_and(|s| s.playing);
        if live != self.on { self.on = live; if live { spectrum::acquire() } else { spectrum::release() } }
        let raw = if live { spectrum::bands(N, 50.0, 6000.0) } else { vec![0.0; N] };
        self.peak = raw.iter().fold(self.peak * 0.995, |a, b| a.max(*b)).max(0.12);
        let mut any = false;
        for i in 0..N { // каждая полоска — от своего максимума: высокие частоты всегда тише
            self.band[i] = raw[i].max(self.band[i] * 0.995);
            let k = (0.5 * self.band[i] + 0.5 * self.peak).max(0.08);
            let v = ((raw[i] - 0.02) / (k - 0.02)).clamp(0.0, 1.0).powf(1.5).max(self.wave[i] * 0.82);
            any |= self.wave[i] > 0.0 || v > 0.0;
            self.wave[i] = if !live && v < 0.01 { 0.0 } else { v };
        }
        live || any || self.morph.moving()
    }
    fn woke(&mut self, st: &mut Store) -> bool {
        let mut dirty = false;
        if let Some((k, r)) = self.likes.take() { if Some(&k) == self.song.as_ref() { (self.id, self.liked) = r.map_or((None, None), |r| (Some(r.0), Some(r.1))); dirty = true; } else { self.ask(st); } }
        if let Some((k, r)) = self.nexts.take() { if Some(&k) == self.song.as_ref() { self.next = r; dirty = true; } else { self.ask(st); } }
        match self.login.take() {
            Some(Err(e)) => { crate::log::line(&format!("вход в Spotify: {e}")); crate::ask::info("Spotify", &st.trf("Войти не получилось: {}", &[&e])) }
            Some(Ok(())) => { self.logged = true; self.ask(st); }
            None => {}
        }
        let (v, s) = media::get();
        if v == self.ver { return dirty; }
        if self.ver == 0 { self.logged = self.api(st).logged(); }
        self.ver = v;
        let c = s.as_ref().and_then(|s| s.cover.clone());
        if match (&c, &self.src) { (Some(a), Some(b)) => !Arc::ptr_eq(a, b), (None, None) => false, _ => true } {
            self.cover = c.as_ref().map(|c| Img::new((**c).clone()));
            self.color = c.as_ref().map_or([0.0; 4], |c| c.accent());
            self.src = c;
        }
        let song = s.as_ref().map(|s| (s.title.clone(), s.artist.clone()));
        let other = s.as_ref().map(|s| s.source) != self.s.as_ref().map(|s| s.source);
        self.s = s;
        if song != self.song || other {
            (self.song, self.id, self.liked, self.next) = (song, None, None, None);
            if self.s.as_ref().is_some_and(|s| s.source == "spotify") { self.ask(st); }
        }
        true
    }
    fn click(&mut self, at: (f32, f32), st: &mut Store) -> Hit {
        let Some(name) = self.hits.iter().rev().find(|h| h.1.has(at)).map(|h| h.0) else { return Hit::No };
        let s = self.s.clone();
        match name {
            "like" => self.heart(st),
            "seek" => { self.seek = Some(self.frac(at.0)); self.morph.set(1.0); return Hit::Grab; }
            "shuffle" => self.send(Cmd::Shuffle(!s.unwrap().shuffle)),
            "repeat" => self.send(Cmd::Repeat(match s.unwrap().repeat { 0 => 2, 2 => 1, _ => 0 })),
            "play" => self.send(Cmd::Play),
            "next" => self.send(Cmd::Next),
            "prev" => self.send(Cmd::Prev),
            _ => media::open(name, "yandex.music"),
        }
        Hit::Used
    }
    fn grab(&mut self, at: (f32, f32), _: &mut Store, end: bool) {
        if self.seek.is_none() { return; }
        self.seek = Some(self.frac(at.0));
        if !end { return; }
        let f = self.seek.take().unwrap();
        self.morph.set(0.0);
        if let Some(d) = self.s.as_ref().map(|s| s.duration).filter(|d| *d > 0.0) { self.send(Cmd::Seek(f as f64 * d)); }
    }
    fn menu(&self, st: &Store) -> Vec<Menu> { vec![item(st.tr(if self.logged { "Spotify: выйти (сердечко)" } else { "Spotify: войти (для сердечка)" }), false, 1)] }
    fn command(&mut self, id: u32, st: &mut Store) { // 2 и 3 — войти и выйти из настроек
        if id == 3 || (id != 2 && self.logged) { self.leave(st); } else if id == 2 { self.enter(st); } else { self.heart(st); }
    }
    fn answer(&mut self, id: u32, t: String, st: &mut Store) {
        if id == 2 { // ключ из настроек: вход привязан к приложению, с другим ключом он не годится
            let api = self.api(st);
            if api.client() != t { self.leave(st); api.store(&[("client_id", if t.is_empty() { serde_json::Value::Null } else { t.into() })]); }
            return;
        }
        if !t.trim().is_empty() { self.api(st).store(&[("client_id", t.trim().into())]); self.enter(st); }
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        self.hits.clear();
        let Some(s) = self.s.clone() else {
            p.text(r(0.0, 18.0, p.card.w, 20.0), &st.tr("Сейчас ничего не играет"), p.fg, 15.0, Font::Semi, Al::Center);
            let v = [("spotify", "Spotify".to_string(), ON, 0x0b2615), ("ytmusic", "YouTube Music".into(), rgb(0xff0033), 0xffffff), ("yandex", st.tr("Яндекс Музыка"), rgb(0xffdb4d), 0x1c1a00), ("soundcloud", "SoundCloud".into(), rgb(0xff5500), 0xffffff)];
            let ws: Vec<f32> = v.iter().map(|x| text_w(&x.1, Font::Semi, 12.0) + 22.0).collect();
            let one = ws.iter().sum::<f32>() + 18.0 <= p.card.w - 28.0;
            let rows: &[std::ops::Range<usize>] = if one { &[0..4] } else { &[0..2, 2..4] };
            let mut y = p.card.h - 16.0 - rows.len() as f32 * 38.0 + 8.0;
            for q in rows {
                let mut x = p.card.cx() - (ws[q.clone()].iter().sum::<f32>() + 6.0 * (q.len() - 1) as f32) / 2.0;
                for i in q.clone() {
                    let b = r(x, y, ws[i], 30.0);
                    p.round(b, 15.0, v[i].2);
                    p.text(b, &v[i].1, rgb(v[i].3), 12.0, Font::Semi, Al::Center);
                    self.hits.push((v[i].0, b));
                    x += ws[i] + 6.0;
                }
                y += 38.0;
            }
            return;
        };
        if self.cover.is_some() { p.shade(p.card, 26.0, (0.0, 0.0), (p.card.w, 0.0), &[(0.0, alpha(self.color, if p.dark { 110.0 } else { 80.0 })), (0.75, alpha(self.color, 0.0))]); }
        let side = p.card.h - 32.0;
        let c = r(16.0, 16.0, side, side);
        if let Some(i) = &self.cover { p.cover(i, c, 14.0); p.frame(c, 14.0, alpha([1.0; 4], 60.0), 1.0); } else { p.round(c, 14.0, [0.5, 0.5, 0.55, 70.0 / 255.0]); }
        let x = c.right() + 16.0;
        let w = p.card.w - 16.0 - x;
        let mut tw = w;
        if s.source == "spotify" {
            let (hx, hy) = (x + w - 12.0, 25.0);
            self.hits.push(("like", r(hx - 12.0, hy - 12.0, 24.0, 24.0)));
            let g = p.path((hx, hy + 7.0), &[[(hx - 11.0, hy - 1.0), (hx - 7.0, hy - 10.0), (hx, hy - 4.5)], [(hx + 7.0, hy - 10.0), (hx + 11.0, hy - 1.0), (hx, hy + 7.0)]], &[], true);
            match self.liked { Some(true) => p.fill(&g, ON), l => p.stroke(&g, if l.is_some() { p.fg } else { p.dim }, 1.7) }
            tw -= 30.0;
        }
        p.text(r(x, 14.0, tw, 22.0), if s.title.is_empty() { "—" } else { &s.title }, p.fg, 15.0, Font::Semi, Al::Left);
        p.text(r(x, 36.0, w, 18.0), &s.artist, p.dim, 12.0, Font::Ui, Al::Left);
        let mut top = 58.0;
        if let Some((a, b)) = &self.next {
            p.text(r(x, 55.0, w, 14.0), &st.trf("Дальше: {}", &[&if b.is_empty() { a.clone() } else { format!("{a} — {b}") }]), p.dim, 11.0, Font::Ui, Al::Left);
            top = 72.0;
        }
        let (step, half, mid) = (w / N as f32, (86.0 - top) / 2.0, (86.0 + top) / 2.0);
        let (bw, wc) = ((step * 0.5).max(1.5), alpha(if self.cover.is_some() { self.color } else { p.fg }, 140.0));
        for (i, v) in self.wave.iter().enumerate() { let h = v * half; if h >= 0.6 { p.round(r(x + i as f32 * step + (step - bw) / 2.0, mid - h, bw, 2.0 * h), bw / 2.0, wc); } }
        self.bar = r(x, 90.0, w, 4.0);
        if s.duration > 0.0 && s.can_seek { self.hits.push(("seek", r(x - 4.0, 82.0, w + 8.0, 20.0))); }
        let pos = self.seek.map_or(s.now(), |f| f as f64 * s.duration);
        comet::draw(p, self.bar, if s.duration > 0.0 { (pos / s.duration) as f32 } else { 0.0 }, p.fg, self.morph.value(), None);
        p.text(r(x, 98.0, 60.0, 14.0), &media::mmss(pos), p.dim, 10.0, Font::Ui, Al::Left);
        p.text(r(x + w - 60.0, 98.0, 60.0, 14.0), &media::mmss(s.duration), p.dim, 10.0, Font::Ui, Al::Right);
        let (cy, cx) = (p.card.h - 26.0, x + w / 2.0);
        for (name, dx, rad) in [("shuffle", -70.0, 11.0), ("prev", -38.0, 14.0), ("play", 0.0, 19.0), ("next", 38.0, 14.0), ("repeat", 70.0, 11.0)] {
            if (name == "shuffle" && !s.can_shuffle) || (name == "repeat" && !s.can_repeat) { continue; }
            let c = (cx + dx, cy);
            self.hits.push((name, r(c.0 - rad, cy - rad, 2.0 * rad, 2.0 * rad)));
            match name {
                "play" => { p.dot(c, rad, p.fg); button(p, name, c, if p.dark { rgb(0x151517) } else { [1.0; 4] }, s.playing); }
                "shuffle" | "repeat" => {
                    let on = if name == "shuffle" { s.shuffle } else { s.repeat > 0 };
                    mode(p, name, c, if on { ON } else { p.dim }, s.repeat == 1);
                    if on { p.dot((c.0, cy + rad + 2.0), 1.6, ON); }
                }
                _ => button(p, name, c, p.fg, s.playing),
            }
        }
    }
}
/// ⏮ ⏯ ⏭
pub fn button(p: &Paint, name: &str, (x, y): (f32, f32), c: Col, playing: bool) {
    if name == "play" {
        if playing { for d in [-6.0, 1.5] { p.round(r(x + d, y - 7.0, 4.5, 14.0), 1.5, c); } } else { p.poly(&[(x - 4.0, y - 8.0), (x + 8.0, y), (x - 4.0, y + 8.0)], c); }
        return;
    }
    let d = if name == "next" { 1.0 } else { -1.0 };
    p.poly(&[(x - 6.0 * d, y - 7.0), (x + 4.0 * d, y), (x - 6.0 * d, y + 7.0)], c);
    p.round(r(x + 4.0 * d - if d > 0.0 { 0.0 } else { 3.0 }, y - 7.0, 3.0, 14.0), 1.0, c);
}
/// 🔀 🔁
pub fn mode(p: &Paint, name: &str, (x, y): (f32, f32), c: Col, one: bool) {
    if name == "shuffle" {
        for d in [4.0, -4.0] {
            p.stroke(&p.path((x - 7.0, y - d), &[[(x - 1.0, y - d), (x + 1.0, y + d), (x + 6.0, y + d)]], &[], false), c, 1.6);
            p.lines(&[(x + 3.5, y + d - 2.5), (x + 6.5, y + d), (x + 3.5, y + d + 2.5)], c, 1.6);
        }
        return;
    }
    p.frame(r(x - 7.8, y - 5.8, 15.6, 11.6), 4.3, c, 1.6);
    p.lines(&[(x + 0.5, y - 7.5), (x + 3.0, y - 5.0), (x + 0.5, y - 2.5)], c, 1.6);
    if one { p.dot((x, y + 0.5), 3.6, c); p.text(r(x - 4.0, y - 3.5, 8.0, 8.0), "1", rgb(0x0b2615), 7.0, Font::Semi, Al::Center); }
}
