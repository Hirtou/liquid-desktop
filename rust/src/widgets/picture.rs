//! Общее у «Фото» и «Гифки»: размеры, рамка обрезки, листание, редактор.
use std::time::Instant;
use crate::paint::*;
use super::*;
use crate::{app::{self, Cmd}, pane::Kind, ui::*};
use serde_json::Value;

pub const SIZES: [(u32, u32); 11] = [(1, 1), (2, 1), (1, 2), (2, 2), (3, 1), (3, 2), (4, 1), (4, 2), (2, 3), (3, 3), (4, 3)];
pub const EVERY: [(i64, &str); 5] = [(10, "10 секунд"), (30, "30 секунд"), (60, "1 минута"), (300, "5 минут"), (1800, "30 минут")];
const FLIP: [(&str, &str); 2] = [("click", "Кликом"), ("swipe", "Свайпом влево-вправо")];
const MIN_PART: f32 = 0.12;
pub type Crop = [f32; 4];

pub fn px(c: (u32, u32)) -> (f32, f32) { let f = |n: u32| n as f32 * 170.0 + (n as f32 - 1.0) * GAP; (f(c.0), f(c.1)) }
pub fn cells(st: &Store, key: &str, of: &[(u32, u32)], or: (u32, u32)) -> (u32, u32) {
    let c = (st.num(key, "cols").unwrap_or(or.0 as f64) as u32, st.num(key, "rows").unwrap_or(or.1 as f64) as u32);
    if of.contains(&c) { c } else { or }
}
pub fn set_cells(st: &mut Store, key: &str, c: (u32, u32)) { st.set(key, "cols", c.0.into()); st.set(key, "rows", c.1.into()); }
pub fn sizes_menu(st: &Store, now: (u32, u32), of: &[(u32, u32)]) -> Menu { Menu::Sub(st.tr("Размер по сетке"), of.iter().enumerate().map(|(i, c)| item(format!("{} × {}", c.0, c.1), *c == now, i as u32)).collect()) }
pub fn aspect(c: (u32, u32)) -> f32 { let q = px(c); q.0 / q.1 }
pub fn every(st: &Store, key: &str, or: i64) -> i64 { let v = st.num(key, "every").unwrap_or(or as f64) as i64; if EVERY.iter().any(|e| e.0 == v) { v } else { or } }
pub fn by_swipe(st: &Store, key: &str) -> bool { st.str(key, "flip", "click") == "swipe" }
/// «Менять каждые» (30..) и «Листать» (40..).
pub fn turn_menu(st: &Store, key: &str, or: i64) -> [Menu; 2] {
    let (e, s) = (every(st, key, or), by_swipe(st, key) as usize);
    [Menu::Sub(st.tr("Менять каждые"), EVERY.iter().enumerate().map(|(i, x)| item(st.tr(x.1), x.0 == e, 30 + i as u32)).collect()),
     Menu::Sub(st.tr("Листать"), FLIP.iter().enumerate().map(|(i, x)| item(st.tr(x.1), i == s, 40 + i as u32)).collect())]
}
pub fn turn_command(st: &mut Store, key: &str, id: u32) {
    match id { 30..=34 => st.set(key, "every", EVERY[id as usize - 30].0.into()), 40 | 41 => st.set(key, "flip", FLIP[id as usize - 40].0.into()), _ => return }
    st.save();
}
/// Список путей из настроек: files, а у старых настроек — один file.
pub fn files(st: &Store, key: &str) -> Vec<String> {
    match st.get(key, "files").and_then(|v| v.as_array()) {
        Some(a) if !a.is_empty() => a.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
        _ => st.get(key, "file").and_then(|v| v.as_str()).map(|s| vec![s.to_string()]).unwrap_or_default(),
    }
}
pub fn unique(v: Vec<String>, max: usize) -> Vec<String> { let mut o: Vec<String> = vec![]; for p in v { if !o.contains(&p) && o.len() < max { o.push(p); } } o }
pub fn has_ext(p: &str, ext: &[&str]) -> bool { let l = p.to_lowercase(); ext.iter().any(|e| l.ends_with(e)) }

pub fn fit_rect(w: f32, h: f32, aspect: f32, cx: f32, cy: f32, part: f32) -> Crop {
    let cw = w.min(h * aspect) * part.clamp(MIN_PART, 1.0);
    let (fw, fh) = (cw / w, cw / aspect / h);
    [(cx - fw / 2.0).min(1.0 - fw).max(0.0), (cy - fh / 2.0).min(1.0 - fh).max(0.0), fw, fh]
}
pub fn read_rect(v: Option<&Value>) -> Option<Crop> {
    let a = v?.as_array()?;
    if a.len() != 4 { return None; }
    let mut r = [0.0; 4];
    for (i, x) in a.iter().enumerate() { r[i] = x.as_f64()? as f32; }
    (r[2] > 0.01 && r[3] > 0.01 && r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= 1.001 && r[1] + r[3] <= 1.001).then_some(r)
}
pub fn refit(c: Crop, w: f32, h: f32, a: f32) -> Crop { fit_rect(w, h, a, c[0] + c[2] / 2.0, c[1] + c[3] / 2.0, c[2].max(c[3])) }
/// Кусок картинки под рамкой, подрезанный ровно под стороны места.
pub fn part(w: u32, h: u32, c: Crop, want: f32) -> R {
    let (w, h) = (w as f32, h as f32);
    let q = r(w * c[0], h * c[1], (w * c[2]).max(1.0), (h * c[3]).max(1.0));
    if q.w / q.h > want { let n = q.h * want; r(q.cx() - n / 2.0, q.y, n, q.h) } else { let n = q.w / want; r(q.x, q.cy() - n / 2.0, q.w, n) }
}
pub fn draw_add(p: &Paint, title: &str, hint: &str) {
    let q = p.card;
    let small = q.w.min(q.h) < 200.0;
    let rad = if small { 20.0 } else { 24.0 };
    let c = (q.cx(), q.cy() - if small { 16.0 } else { 24.0 });
    p.dot(c, rad + 7.0, alpha(p.accent, 45.0));
    p.dot(c, rad, p.accent);
    let k = rad * 0.38;
    p.line((c.0 - k, c.1), (c.0 + k, c.1), [1.0; 4], 2.6, false);
    p.line((c.0, c.1 - k), (c.0, c.1 + k), [1.0; 4], 2.6, false);
    let top = c.1 + rad + 10.0;
    p.text(r(q.x + 8.0, top, q.w - 16.0, 20.0), title, p.fg, 14.0, Font::Semi, Al::Center);
    if !hint.is_empty() && q.bottom() - (top + 22.0) >= 16.0 { p.block(r(q.x + 14.0, top + 22.0, q.w - 28.0, q.bottom() - top - 26.0), hint, p.dim, 11.0, Font::Ui, Al::Center, false); }
}
/// Ободок и точки «который из скольких».
pub fn finish(p: &Paint, n: usize, cur: Option<usize>) {
    let q = p.card;
    if n > 1 && n <= 12 {
        let x = q.cx() - (n as f32 * 12.0 - 6.0) / 2.0;
        for i in 0..n {
            let c = (x + i as f32 * 12.0 + 3.0, q.bottom() - 11.0);
            p.dot(c, 3.0, alpha([1.0; 4], if Some(i) == cur { 235.0 } else { 110.0 }));
            p.circle(c, 3.0, [0.0, 0.0, 0.0, 70.0 / 255.0], 1.0);
        }
    }
    p.frame(r(q.x + 0.6, q.y + 0.6, q.w - 1.2, q.h - 1.2), 26.0, alpha([1.0; 4], 110.0), 1.2);
}

/// Сдвиг при листании вбок.
#[derive(Default)]
pub struct Slide { pub x: f32, anim: Option<(f32, f32, Instant, i32)> }
impl Slide {
    pub fn moving(&self) -> bool { self.anim.is_some() }
    pub fn drag(&mut self, dx: f32) { self.anim = None; self.x = dx; }
    pub fn drop(&mut self, dx: f32, w: f32, gap: f32) {
        let step = if dx.abs() > (w * 0.18).min(60.0) { if dx < 0.0 { 1 } else { -1 } } else { 0 };
        self.anim = Some((dx, -step as f32 * (w + gap), Instant::now(), step));
    }
    pub fn go(&mut self, from: f32) { self.x = from; self.anim = Some((from, 0.0, Instant::now(), 0)); }
    /// Some(шаг) — доехали.
    pub fn tick(&mut self, dur: f32) -> Option<i32> {
        let (a, b, t0, step) = self.anim?;
        let t = (t0.elapsed().as_secs_f32() / dur).min(1.0);
        self.x = a + (b - a) * (1.0 - (1.0 - t).powi(3));
        if t < 1.0 { return None; }
        self.anim = None;
        self.x = 0.0;
        Some(step)
    }
}

// ---------- редактор ----------
pub enum Ed { Rect(Crop), Cells((u32, u32)), Speed(i32), Step(i32), Pick, Reset, Done }
pub struct View<'a> { pub title: String, pub pick: String, pub img: Option<&'a Img>, pub size: (f32, f32), pub crop: Crop, pub cells: (u32, u32), pub speed: Option<i32>, pub at: usize, pub n: usize }
#[derive(Default)]
pub struct Editor { pub open: bool, drag: Option<(bool, f32, f32)> } // (за угол?, неподвижный угол либо отступ от рамки)
impl Editor {
    pub fn show(&mut self, key: &'static str, title: String, speed: bool) {
        self.open = true;
        app::send(Cmd::Open(key, Kind::Dialog, (500.0, if speed { 610.0 } else { 576.0 }), title));
    }
    pub fn paint(&mut self, u: &mut Ui, p: &Paint, st: &Store, v: View) -> Option<Ed> {
        let mut out = None;
        let (w, fg, dim) = (p.card.w, rgb(0xe8e9ee), rgb(0x9a9dab));
        p.round(r(0.0, 0.0, w, p.card.h), 0.0, rgb(0x17181d));
        p.text(r(20.0, 0.0, w - 80.0, 40.0), &v.title, fg, 13.0, Font::Semi, Al::Left);
        let x = u.zone(id("ed-x"), r(w - 42.0, 6.0, 30.0, 28.0));
        if x.hot { p.round(r(w - 42.0, 6.0, 30.0, 28.0), 8.0, white(30.0)); }
        for s in [-1.0, 1.0] { p.line((w - 31.0, 20.0 - 4.0 * s), (w - 23.0, 20.0 + 4.0 * s), fg, 1.4, false); }
        if x.click { out = Some(Ed::Done); }

        // ---------- картинка и рамка
        let area = r(20.0, 46.0, 460.0, 300.0);
        let (iw, ih) = v.size;
        if let (Some(img), true) = (v.img, iw > 0.0 && ih > 0.0) {
            let k = ((area.w - 24.0) / iw).min((area.h - 24.0) / ih);
            let q = r(area.cx() - iw * k / 2.0, area.cy() - ih * k / 2.0, iw * k, ih * k);
            p.image(img, q, None);
            let at = |c: Crop| r(q.x + c[0] * q.w, q.y + c[1] * q.h, c[2] * q.w, c[3] * q.h);
            let mut crop = v.crop;
            let c = at(crop);
            let corners = [(c.x, c.y), (c.right(), c.y), (c.x, c.bottom()), (c.right(), c.bottom())];
            let far = |i: usize| (corners[i].0 - u.m.0).abs() + (corners[i].1 - u.m.1).abs();
            let near = (0..4).min_by(|a, b| far(*a).total_cmp(&far(*b))).filter(|i| far(*i) <= 22.0);
            let m = u.m;
            let z = u.zone(id("ed-crop"), area);
            if z.hit {
                self.drag = if let Some(i) = near { let f = corners[3 - i]; Some((true, (f.0 - q.x) / q.w, (f.1 - q.y) / q.h)) } else if c.has(m) { Some((false, m.0 - c.x, m.1 - c.y)) } else { None };
            }
            if !z.held { self.drag = None; }
            crate::win::cursor(if z.hot { match near { Some(0 | 3) => crate::win::NWSE, Some(_) => crate::win::NESW, None if c.has(m) => crate::win::MOVE, _ => crate::win::ARROW } } else { crate::win::ARROW });
            if let Some((corner, ax, ay)) = self.drag {
                let a = aspect(v.cells);
                let (mx, my) = (((m.0 - q.x) / q.w).clamp(0.0, 1.0), ((m.1 - q.y) / q.h).clamp(0.0, 1.0));
                let n = if corner {
                    let (right, down) = (mx >= ax, my >= ay);
                    let (rx, ry) = (if right { 1.0 - ax } else { ax } * iw, if down { 1.0 - ay } else { ay } * ih);
                    let wpx = ((mx - ax).abs() * iw).max((my - ay).abs() * ih * a).max(MIN_PART * iw).min(rx).min(ry * a).max(1.0);
                    let (w, h) = (wpx / iw, wpx / a / ih);
                    [if right { ax } else { ax - w }.max(0.0), if down { ay } else { ay - h }.max(0.0), w, h]
                } else { [((m.0 - ax - q.x) / q.w).min(1.0 - crop[2]).max(0.0), ((m.1 - ay - q.y) / q.h).min(1.0 - crop[3]).max(0.0), crop[2], crop[3]] };
                if n != crop { crop = n; out = Some(Ed::Rect(n)); }
            }
            let c = at(crop);
            let shade = [0.0, 0.0, 0.0, 150.0 / 255.0];
            for s in [r(q.x, q.y, q.w, c.y - q.y), r(q.x, c.bottom(), q.w, q.bottom() - c.bottom()), r(q.x, c.y, c.x - q.x, c.h), r(c.right(), c.y, q.right() - c.right(), c.h)] { if s.w > 0.0 && s.h > 0.0 { p.round(s, 0.0, shade); } }
            for i in [1.0, 2.0] {
                p.line((c.x + c.w * i / 3.0, c.y), (c.x + c.w * i / 3.0, c.bottom()), white(70.0), 1.0, false);
                p.line((c.x, c.y + c.h * i / 3.0), (c.right(), c.y + c.h * i / 3.0), white(70.0), 1.0, false);
            }
            p.frame(c, 0.0, white(230.0), 1.2);
            let n = 20f32.min(c.w / 3.0).min(c.h / 3.0);
            for (x, y, sx, sy) in [(c.x, c.y, 1.0, 1.0), (c.right(), c.y, -1.0, 1.0), (c.x, c.bottom(), 1.0, -1.0), (c.right(), c.bottom(), -1.0, -1.0)] { p.lines(&[(x + sx * n, y), (x, y), (x, y + sy * n)], [1.0; 4], 4.0); }
        }
        // ---------- кнопки
        let btn = |u: &mut Ui, n: &str, q: R, t: &str, main: bool, px: f32| {
            let z = u.zone(id(n), q);
            p.round(q, 10.0, if main { if z.hot { rgb(0x4a7fff) } else { rgb(0x2f6bff) } } else if z.hot { rgb(0x353846) } else { rgb(0x2a2c35) });
            p.text(q, t, if main { [1.0; 4] } else { fg }, px, Font::Ui, Al::Center);
            z.click
        };
        let mut y = 358.0;
        if v.n > 1 {
            if btn(u, "ed-prev", r(w / 2.0 - 97.0, y, 42.0, 32.0), "‹", false, 18.0) { out = Some(Ed::Step(-1)); }
            if btn(u, "ed-next", r(w / 2.0 + 55.0, y, 42.0, 32.0), "›", false, 18.0) { out = Some(Ed::Step(1)); }
            p.text(r(w / 2.0 - 50.0, y, 100.0, 32.0), &st.trf("{} из {}", &[&(v.at + 1).to_string(), &v.n.to_string()]), dim, 12.0, Font::Ui, Al::Center);
        }
        y += 42.0;
        p.text(r(20.0, y, w - 40.0, 18.0), &st.tr("Тяни за углы рамки или двигай её — что в рамке, то и на виджете"), dim, 12.0, Font::Ui, Al::Center);
        y += 30.0;
        p.text(r(20.0, y, 200.0, 18.0), &st.tr("Размер"), fg, 13.0, Font::Ui, Al::Left);
        y += 24.0;
        for (i, c) in SIZES.iter().enumerate() {
            let q = r(20.0 + i as f32 * 42.0, y, 39.0, 28.0);
            let z = u.zone(idn("ed-size", i), q);
            let on = *c == v.cells;
            p.round(q, 9.0, if on { rgb(0x2f6bff) } else if z.hot { rgb(0x353846) } else { rgb(0x2a2c35) });
            p.text(q, &format!("{}×{}", c.0, c.1), if on { [1.0; 4] } else { fg }, 12.0, Font::Ui, Al::Center);
            if z.click && !on { out = Some(Ed::Cells(*c)); }
        }
        y += 40.0;
        if let Some(s) = v.speed {
            p.text(r(20.0, y, 90.0, 24.0), &st.tr("Скорость"), fg, 13.0, Font::Ui, Al::Left);
            if let (Some(n), _) = u.slider(p, id("ed-speed"), r(116.0, y, 304.0, 24.0), s as f32, 25.0, 300.0) { out = Some(Ed::Speed(n as i32)); }
            p.text(r(430.0, y, 50.0, 24.0), &format!("{s}%"), dim, 12.0, Font::Ui, Al::Right);
        }
        let y = p.card.h - 52.0;
        let wide = |t: &str| text_w(t, Font::Ui, 13.0) + 32.0;
        let (a, b, c) = (v.pick, st.tr("Сбросить"), st.tr("Готово"));
        if btn(u, "ed-pick", r(20.0, y, wide(&a), 34.0), &a, false, 13.0) { out = Some(Ed::Pick); }
        if btn(u, "ed-reset", r(30.0 + wide(&a), y, wide(&b), 34.0), &b, false, 13.0) { out = Some(Ed::Reset); }
        if btn(u, "ed-done", r(w - 20.0 - wide(&c), y, wide(&c), 34.0), &c, true, 13.0) { out = Some(Ed::Done); }
        out
    }
}
