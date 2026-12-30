//! Общие части страниц каталога: три колонки, строки списка, сцена, заголовки, живые превью виджетов.
use crate::{app::*, gpu::*, icons, paint::*, skins, ui::*, widgets::*};
use std::time::Instant;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

/// Внутренние места колонок страницы.
pub struct Cols { pub list: R, pub mid: R, pub opts: R }
pub fn three(u: &Ui, p: &Paint, b: R, opts: f32) -> Cols {
    let l = r(b.x, b.y, 284.0, b.h);
    let m = r(b.x + 298.0, b.y, b.w - 298.0 - if opts > 0.0 { opts + 14.0 } else { 0.0 }, b.h);
    for q in [l, m] { panel(p, q, q.has(u.m)); }
    Cols { list: r(l.x + 9.0, l.y + 10.0, 270.0, l.h - 20.0), mid: r(m.x + 19.0, m.y + 16.0, m.w - 38.0, m.h - 32.0), opts: r(b.right() - opts, b.y, opts, b.h) }
}
pub fn bright(p: &Paint, k: f32) -> Col { if p.dark { lighter(p.accent, k) } else { p.accent } }
/// Подпись группы в списке; возвращает низ.
pub fn group(p: &Paint, x: f32, y: f32, t: &str) -> f32 { p.text(r(x + 13.0, y + 10.0, 240.0, 16.0), t, p.dim, 12.0, Font::Semi, Al::Left); y + 32.0 }
pub struct Row<'a> { pub title: &'a str, pub sub: &'a str, pub trail: &'a str, pub on: bool, pub now: bool, /** высота, если подпись рисует сам хозяин */ pub h: Option<f32> }
impl<'a> Row<'a> { pub fn new(title: &'a str, sub: &'a str) -> Row<'a> { Row { title, sub, trail: "", on: false, now: false, h: None } } }
pub fn row_h(sub: &str) -> f32 { if sub.is_empty() { 40.0 } else { 52.0 } }
pub fn row(u: &mut Ui, p: &Paint, id: u64, x: f32, y: f32, w: f32, o: Row, icon: impl FnOnce(&Paint, R)) -> Zone {
    let h = o.h.unwrap_or_else(|| row_h(o.sub));
    let q = r(x + 0.5, y + 0.5, w - 1.0, h - 1.0);
    let z = u.zone(id, r(x, y, w, h));
    if !u.visible(q) { return z; }
    if o.now { p.round(q, 12.0, alpha(p.accent, if p.dark { 70.0 } else { 55.0 })); } else if z.hot { p.round(q, 12.0, tile_cols(p, false).0); }
    icon(p, r(x + 12.0, y + (h - 22.0) / 2.0, 22.0, 22.0));
    let tx = x + 44.0;
    let right = if !o.trail.is_empty() { text_w(o.trail, Font::Ui, 11.0) + 18.0 } else if o.on { 26.0 } else { 10.0 };
    let tw = x + w - right - tx;
    if o.sub.is_empty() { p.text(r(tx, y, tw, h), o.title, p.fg, 14.0, Font::Ui, Al::Left); }
    else {
        p.text(r(tx, y + 7.0, tw, 20.0), o.title, p.fg, 14.0, Font::Ui, Al::Left);
        p.text(r(tx, y + 27.0, tw, 18.0), o.sub, p.dim, 11.0, Font::Ui, Al::Left);
    }
    if !o.trail.is_empty() { p.text(r(x + w - right, y, right - 10.0, h), o.trail, bright(p, 1.4), 11.0, Font::Ui, Al::Right); }
    else if o.on { p.dot((x + w - 18.0, y + h / 2.0), 4.0, bright(p, 1.3)); }
    z
}
/// Заголовок под сценой: имя, метка с точкой, описание. Возвращает низ.
pub fn head(p: &Paint, x: f32, y: f32, w: f32, title: &str, chip: &str, desc: &str) -> f32 {
    let l = layout(title, Font::Semi, 22.0, w, false, true);
    p.put(&l, x, y + (32.0 - l.h) / 2.0, p.fg);
    if !chip.is_empty() {
        let cx = x + l.w.min(w) + 12.0;
        p.dot((cx + 2.0, y + 16.5), 2.6, lighter(p.accent, 1.3));
        p.text(r(cx + 9.0, y, 200.0, 32.0), chip, p.fg, TEXT, Font::Ui, Al::Left);
    }
    if desc.is_empty() { return y + 32.0; }
    y + 38.0 + p.block(r(x, y + 38.0, w, 60.0), desc, p.dim, 13.0, Font::Ui, Al::Left, false)
}
pub fn title(p: &Paint, q: R, t: &str) -> f32 { p.text(r(q.x, q.y, q.w, 19.0), t, p.fg, 14.0, Font::Semi, Al::Left); q.y + 29.0 }
/// Серая строка с переносом; возвращает низ вместе с отступом.
pub fn note(p: &Paint, x: f32, y: f32, w: f32, t: &str) -> f32 { y + p.block(r(x, y, w, 400.0), t, p.dim, 12.0, Font::Ui, Al::Left, false) + 10.0 }
pub fn options(u: &mut Ui, p: &Paint, id: u64, x: f32, y: f32, w: f32, t: &str, sub: &str, f: impl FnOnce(&mut Ui, R) -> f32) -> f32 {
    u.card(p, id, x, y, w, |u, q| {
        let mut y = title(p, q, t);
        if !sub.is_empty() { y = note(p, q.x, y, q.w, sub); }
        f(u, r(q.x, y, q.w, 0.0)) - 10.0
    }) + 12.0
}
/// Цветная плитка со значком-рисунком для строк списка.
pub fn tile_icon(p: &Paint, q: R, color: u32, glyph: &str) {
    p.round(q, 6.0, rgb(color));
    let (c, w) = ((q.cx(), q.cy()), [1.0; 4]);
    match glyph {
        "power" => { p.stroke(&p.turn((c.0, c.1 + 1.0), 5.5, 30.0, 300.0 / 360.0), w, 1.6); p.line((c.0, c.1 - 6.5), (c.0, c.1 - 0.5), w, 1.6, false); }
        "grid" => for dx in [0.0, 1.0] { for dy in [0.0, 1.0] { p.frame(r(c.0 - 6.6 + dx * 7.6, c.1 - 6.6 + dy * 7.6, 5.6, 5.6), 1.4, w, 1.6); } },
        "key" => { p.circle((c.0 - 3.4, c.1), 3.4, w, 1.6); p.line((c.0, c.1), (c.0 + 7.0, c.1), w, 1.6, false); p.line((c.0 + 6.2, c.1), (c.0 + 6.2, c.1 + 3.6), w, 1.6, false); p.line((c.0 + 3.2, c.1), (c.0 + 3.2, c.1 + 2.8), w, 1.6, false); }
        "gear" => { for i in 0..8 { let a = i as f32 * std::f32::consts::FRAC_PI_4; p.line((c.0 + a.cos() * 4.6, c.1 + a.sin() * 4.6), (c.0 + a.cos() * 6.6, c.1 + a.sin() * 6.6), w, 1.6, false); } p.circle(c, 4.4, w, 1.6); p.circle(c, 1.6, w, 1.6); }
        _ => p.stroke(&p.path((c.0, c.1 - 7.0), &[[(c.0 + 6.0, c.1 - 0.5), (c.0 + 5.0, c.1 + 6.5), (c.0, c.1 + 6.5)], [(c.0 - 5.0, c.1 + 6.5), (c.0 - 6.0, c.1 - 0.5), (c.0, c.1 - 7.0)]], &[], true), w, 1.6),
    }
}
/// Цветной фон сцены — «чьи-то обои».
pub fn stage(p: &Paint, q: R) {
    p.clip_round(q, 18.0, || {
        p.round(q, 0.0, rgb(if p.dark { 0x221e3a } else { 0xe8e4f0 }));
        let b = if p.dark { [(0.18, 0.30, 0xf26b4d), (0.80, 0.25, 0x4d8cff), (0.55, 0.90, 0xbe5af2)] } else { [(0.15, 0.25, 0xff8c6b), (0.85, 0.30, 0x5ab2ff), (0.55, 0.90, 0xfacc4d)] };
        let rad = q.w.max(q.h) * 0.42;
        for (x, y, c) in b { let at = (q.x + q.w * x, q.y + q.h * y); p.radial(at, rad, at, rad, &[(0.0, alpha(rgb(c), 210.0)), (1.0, alpha(rgb(c), 0.0))]); }
    });
}
pub fn glass_card(p: &Paint, q: R, rad: f32) {
    p.round(q, rad, if p.dark { alpha(rgb(0x1c1e28), 175.0) } else { alpha(rgb(0xfafafc), 170.0) });
    p.bevel(&p.slab(q, rad), q, 0.8);
    p.frame(q, rad, white(if p.dark { 60.0 } else { 170.0 }), 1.0);
}
/// Подпись-плашка на сцене.
pub fn tag(p: &Paint, cx: f32, y: f32, t: &str) { let w = text_w(t, Font::Ui, 11.0) + 18.0; let q = r(cx - w / 2.0, y, w, 20.0); p.round(q, 10.0, [0.0, 0.0, 0.0, 72.0 / 255.0]); p.text(q, t, white(220.0), 11.0, Font::Ui, Al::Center); }
pub fn badge(p: &Paint, x: f32, y: f32, t: &str) { let w = text_w(t, Font::Ui, 12.0) + 20.0; let q = r(x, y, w, 24.0); p.round(q, 12.0, [0.0, 0.0, 0.0, 72.0 / 255.0]); p.text(q, t, white(220.0), 12.0, Font::Ui, Al::Center); }
pub fn icon_chip_w(t: &str) -> f32 { (text_w(t, Font::Ui, 13.0) + 52.0).floor() }
pub fn icon_chip(u: &mut Ui, p: &Paint, id: u64, q: R, key: &str, t: &str) -> bool {
    let z = u.zone(id, q);
    if u.visible(q) {
        tile(p, q, q.h / 2.0, z.hot, 0.45);
        icons::tile(p, base_of(key), q.x + 10.0, q.y + 8.0, 18.0);
        p.text(r(q.x + 34.0, q.y, q.w - 44.0, q.h), t, p.fg, 13.0, Font::Ui, Al::Left);
    }
    z.click
}
/// Оранжевое предупреждение. Возвращает высоту.
pub fn warn(p: &Paint, x: f32, y: f32, t: &str) -> f32 {
    let c = rgb(0xff6b3d);
    let q = r(x + 0.5, y + 0.5, text_w(t, Font::Semi, 12.0) + 43.0, 25.0);
    p.round(q, 12.5, alpha(c, if p.dark { 46.0 } else { 38.0 }));
    p.frame(q, 12.5, alpha(c, 150.0), 1.0);
    let (cx, cy) = (x + 16.0, q.cy() + 0.5);
    p.poly(&[(cx, cy - 6.5), (cx + 7.0, cy + 5.5), (cx - 7.0, cy + 5.5)], c);
    p.line((cx, cy - 2.6), (cx, cy + 1.2), rgb(0x1b1c22), 1.6, false);
    p.dot((cx, cy + 3.6), 0.9, rgb(0x1b1c22));
    p.text(r(x + 29.0, y, q.w, 26.0), t, if p.dark { lighter(c, 1.25) } else { darker(c, 1.5) }, 12.0, Font::Semi, Al::Left);
    26.0
}

// ---------- живые превью ----------
struct Shot { bmp: ID2D1Bitmap1, _tex: Tex, wh: (f32, f32), s: f32 }
#[derive(Default)]
pub struct Stage {
    pub key: String, scene: Option<(Scene, (u32, u32, bool, u32))>, now: Option<Shot>, old: Option<Shot>, at: Option<Instant>, no: u32,
    turn: Option<Instant>, // пошла смена виджета
    due: Option<Instant>,
}
fn scene_colors(l: &skins::Look) -> [Col; 3] {
    let (a, b) = (solid(l.accent), solid(l.accent2));
    let t = l.tint(true).0;
    let light = |c: Col| (c[0].max(c[1]).max(c[2]) + c[0].min(c[1]).min(c[2])) / 2.0;
    let c = if t[3] > 0.0 && l.custom.is_none() { [t[0], t[1], t[2], 1.0] } else { darker(a, 1.4) };
    [a, b, if light(c) > 200.0 / 255.0 || light(c) < 30.0 / 255.0 { lighter(b, 1.15) } else { c }]
}
impl Stage {
    /// Нарисовать виджет key в свежую картинку w×h (не чаще раза в секунду, если ничего не поменялось).
    pub fn prepare(&mut self, app: &mut App, key: &str, w: f32, h: f32, cap: f32, k: f32, dark: bool) {
        if self.key != key {
            self.release(app);
            if !self.key.is_empty() { self.old = self.now.take(); self.turn = Some(Instant::now()); }
            self.key = key.into();
            self.at = None;
            self.due = None;
            if let Some(w) = app.hidden.iter_mut().find(|w| w.key() == key) { w.seen(true); }
        }
        let App { wins, hidden, g, st, look, style_no, .. } = app;
        let live = wins.iter().position(|w| w.w.key() == key);
        let v: &mut Box<dyn Widget> = match live { Some(i) => &mut wins[i].w, None => match hidden.iter_mut().find(|w| w.key() == key) { Some(w) => w, None => { self.now = None; return } } };
        if live.is_none() && self.due.is_none_or(|d| Instant::now() >= d) { v.tick(st); self.due = Some(Instant::now() + v.every(st).max(std::time::Duration::from_millis(200))); }
        if self.no == *style_no && self.at.is_some_and(|t| t.elapsed().as_millis() < 900) { return; }
        (self.no, self.at) = (*style_no, Some(Instant::now()));
        let px = |v: f32| (v * k).round() as u32;
        let sk = (px(w), px(h), dark, *style_no);
        if self.scene.as_ref().is_none_or(|s| s.1 != sk) {
            let c = scene_colors(look);
            let set: [(f32, f32, Col); 3] = if dark { [(0.18, 0.30, c[0]), (0.80, 0.25, c[1]), (0.55, 0.85, c[2])] } else { [(0.15, 0.25, c[0]), (0.85, 0.30, c[1]), (0.55, 0.90, c[2])] };
            self.scene = g.scene(sk.0, sk.1, sigma(look.blur), |u, v| {
                let mut o = if dark { [0.10 + 0.12 * v, 0.10 + 0.06 * u, 0.20 + 0.10 * (1.0 - u)] } else { [0.93 - 0.08 * v, 0.88 + 0.06 * u, 0.92 + 0.05 * v] };
                for (x, y, c) in set { let a = 0.85 * (-((u - x) / 0.22).powi(2) - ((v - y) / 0.30).powi(2)).exp(); for i in 0..3 { o[i] = o[i] * (1.0 - a) + c[i] * a; } }
                o
            }).ok().map(|s| (s, sk));
        }
        let Some((sc, _)) = &self.scene else { return };
        let wh = v.size(st);
        let (fw, fh) = (wh.0 + 2.0 * SHADOW, wh.1 + 2.0 * SHADOW);
        let s = ((w - 10.0) / fw).min((h - 6.0) / fh).min(cap);
        let (tw, th) = ((fw * s * k).ceil() as u32, (fh * s * k).ceil() as u32);
        let d = look.dark(&st.str(key, "theme", &st.str("app", "theme", "auto"))).unwrap_or(dark);
        let mut make = || -> windows::core::Result<Shot> {
            let (mut surf, tex) = (g.surface(None, tw, th)?, g.tex(tw, th)?);
            g.draw(&surf, |c| {
                let p = Paint::new(c, &g.d2f, d, look, wh, SHADOW, s * k);
                v.paint(&p, st);
                if let Some(l) = look.skin.lights { crate::snow::lights(&p, p.card, 26.0, &l); }
            })?;
            let mut gp = glass_params(look, d, wh, s * k);
            gp.win = [((w - fw * s) / 2.0 * k).round(), ((h - fh * s) / 2.0 * k).round(), 0.0, 0.0];
            g.glass_on(sc, &surf, &mut gp, &tex);
            surf.free();
            Ok(Shot { bmp: g.bitmap(&tex, false)?, _tex: tex, wh: (fw, fh), s })
        };
        match make() { Ok(n) => self.now = Some(n), Err(e) => crate::log::line(&format!("превью {key}: {e}")) }
    }
    /// Скрытый виджет больше не показываем: пусть перестанет слушать звук и сеть.
    pub fn release(&mut self, app: &mut App) { let k = &self.key; if let Some(w) = app.hidden.iter_mut().find(|w| w.key() == k) { w.seen(false); } }
    pub fn stale(&mut self) { self.at = None; }
    /// Размер карточки в точках.
    pub fn wh(&self) -> Option<(f32, f32)> { self.now.as_ref().map(|s| (s.wh.0 - 2.0 * SHADOW, s.wh.1 - 2.0 * SHADOW)) }
    pub fn paint(&self, u: &mut Ui, p: &Paint, q: R, rad: f32) {
        if let Some((s, _)) = &self.scene { p.clip_round(q, rad, || p.shot(&s.bmp, q, 1.0)); }
        let draw = |s: &Option<Shot>, k: f32, a: f32| if let (Some(s), true) = (s, a > 0.01) {
            let (w, h) = (s.wh.0 * s.s * k, s.wh.1 * s.s * k);
            let (x, y) = if k == 1.0 { (((q.cx() - w / 2.0) * u.scale).round() / u.scale, ((q.cy() - h / 2.0) * u.scale).round() / u.scale) } else { (q.cx() - w / 2.0, q.cy() - h / 2.0) };
            p.shot(&s.bmp, r(x, y, w, h), a);
        };
        let k = self.turn.map(|t| t.elapsed().as_secs_f32() / 0.56).unwrap_or(1.0);
        if k >= 1.0 { draw(&self.now, 1.0, 1.0); return; }
        let out = (k / 0.32).min(1.0);
        draw(&self.old, 1.0 - 0.08 * out, 1.0 - out);
        let t = ((k - 0.14) / 0.86).max(0.0);
        let b = { let (s, x) = (1.9, t - 1.0); x * x * ((s + 1.0) * x + s) + 1.0 }; // с отскоком
        draw(&self.now, 0.86 + 0.14 * b, (t * 2.6).min(1.0));
        u.live = true;
    }
}
