//! Редактор своей темы: свечение, заливка, рамка, акцент; палитра, градиенты, пипетка.
use crate::{app::*, config::Store, kit::*, page_themes::*, paint::*, pane::*, skins::*, ui::*, win};
use std::cell::Cell;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;

thread_local! { static PICKED: Cell<Option<Col>> = const { Cell::new(None) }; }
pub struct Editor { pub spec: Spec, target: usize, sel: usize, glow_i: usize, circle: bool, hsv: (f32, f32, f32), since: Option<Instant>, drag: bool }

fn hsv(h: f32, s: f32, v: f32) -> Col {
    let f = |n: f32| { let k = (n + h * 6.0) % 6.0; v - v * s * k.min(4.0 - k).clamp(0.0, 1.0) };
    [f(5.0), f(3.0), f(1.0), 1.0]
}
fn to_hsv(c: Col) -> (f32, f32, f32) {
    let (a, b) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let d = a - b;
    if d < 1e-4 { return (-1.0, 0.0, a); }
    let h = if a == c[0] { ((c[1] - c[2]) / d).rem_euclid(6.0) } else if a == c[1] { (c[2] - c[0]) / d + 2.0 } else { (c[0] - c[1]) / d + 4.0 };
    (h / 6.0, d / a, a)
}
fn checker(p: &Paint, q: R, rad: f32) {
    p.clip_round(q, rad, || {
        p.round(q, 0.0, [1.0; 4]);
        for y in 0..(q.h / 6.0).ceil() as i32 { for x in 0..(q.w / 6.0).ceil() as i32 { if (x + y) % 2 == 1 { p.round(r(q.x + x as f32 * 6.0, q.y + y as f32 * 6.0, 6.0, 6.0), 0.0, rgb(0xd6d6dc)); } } }
    });
}
fn outline(p: &Paint) -> Col { if p.dark { white(70.0) } else { [0.0, 0.0, 0.0, 50.0 / 255.0] } }
fn knob(p: &Paint, c: (f32, f32), col: Col) {
    p.circle(c, 9.0, [0.0, 0.0, 0.0, 0.35], 3.0);
    p.dot(c, 8.0, [col[0], col[1], col[2], 1.0]);
    p.circle(c, 8.0, [1.0; 4], 2.5);
}
fn caption(p: &Paint, x: f32, y: f32, t: &str) { p.text(r(x, y, 300.0, 16.0), t, p.dim, 12.0, Font::Semi, Al::Left); }
fn stops(c: &Grad) -> Vec<(f32, Col)> { c.stops[..c.n].iter().map(|s| (s.1, s.0)).collect() }
/// Карточка-образец с кольцом, часами и кнопкой.
pub fn mini(p: &Paint, app: &App, q: R, l: &Look, big: bool) {
    let Some(c) = &l.custom else { return };
    let rad = if big { 22.0 } else { 18.0 };
    glow(p, q, rad, l, if big { 7.0 } else { 3.0 }, 0.8);
    let g = p.slab(q, rad);
    p.round(q, rad, if c.dark() { alpha(rgb(0x12131a), 200.0) } else { alpha(rgb(0x282c36), 150.0) });
    fill_spec(p, &g, q, &c.fill, FILL_MAX);
    p.bevel(&g, q, 0.7 * q.h / 102.0);
    rim_spec(p, q, rad, &c.rim, if c.glow { 1.8 } else { 1.2 });
    let (a, b) = (solid(l.accent), solid(l.accent2));
    let k = q.h / 102.0;
    let (o, rr) = ((q.x + 50.0 * k, q.cy()), 30.0 * k);
    p.circle(o, rr, white(40.0), 7.0 * k);
    p.ring(o, rr, 250.0 / 360.0, a, b, 7.0 * k);
    let x = q.x + 96.0 * k;
    p.text(r(x, q.y + 12.0 * k, 140.0 * k, 40.0 * k), "07:30", rgb(0xf5f6fb), (30.0 * k).floor(), Font::Num, Al::Left);
    let b_ = r(x + 2.0 * k, q.y + 58.0 * k, 92.0 * k, 26.0 * k);
    p.shade(b_, b_.h / 2.0, (b_.x, b_.y), (b_.right(), b_.y), &[(0.0, a), (1.0, b)]);
    p.bevel(&p.slab(b_, b_.h / 2.0), b_, 0.35 * k);
    p.text(b_, &app.st.tr("кнопка"), ink(a), (12.0 * k).floor(), Font::Semi, Al::Center);
}
fn ink(c: Col) -> Col { if (c[0].max(c[1]).max(c[2]) + c[0].min(c[1]).min(c[2])) / 2.0 < 170.0 / 255.0 { [1.0; 4] } else { rgb(0x141418) } }
impl Editor {
    pub fn new(st: &Store) -> Editor {
        let mut e = Editor { spec: Spec::read(st.get("app", "custom_skin")), target: 0, sel: 0, glow_i: 0, circle: false, hsv: (0.0, 0.0, 1.0), since: None, drag: false };
        e.sync();
        e
    }
    fn grad(&mut self) -> &mut Grad { match self.target { 0 => &mut self.spec.fill, 1 => &mut self.spec.rim, _ => &mut self.spec.accent } }
    fn color(&mut self) -> Col { if self.target == 3 { self.spec.colors[self.glow_i] } else { let i = self.sel; self.grad().stops[i].0 } }
    /// Палитру — под выбранный цвет.
    fn sync(&mut self) { let (h, s, v) = to_hsv(self.color()); self.hsv = (if h < 0.0 { self.hsv.0 } else { h }, s, v); }
    fn put(&mut self, c: Col, keep: bool) {
        if self.target == 3 { let i = self.glow_i; self.spec.colors[i] = c; } else { let i = self.sel; self.grad().stops[i].0 = c; }
        self.since = Some(Instant::now());
        if !keep { self.sync(); }
    }
    /// Записать, когда рука остановилась. true — ещё ждём.
    pub fn commit(&mut self, app: &mut App) -> bool {
        if let Some(c) = PICKED.take() { let a = self.color()[3]; self.put([c[0], c[1], c[2], a], false); }
        let Some(t) = self.since else { return false };
        if t.elapsed() < Duration::from_millis(350) { return true; }
        self.since = None;
        let mut s = self.spec;
        for g in [&mut s.fill, &mut s.rim, &mut s.accent] { let n = g.n; g.stops[..n].sort_by(|a, b| a.1.total_cmp(&b.1)); }
        app.st.set("app", "custom_skin", s.json());
        app.st.save();
        app.restyle();
        false
    }
    fn swatch(&self, u: &mut Ui, p: &Paint, i: u64, q: R, c: Col, on: bool) -> bool {
        let z = u.zone(i, q);
        let b = r(q.x + 3.0, q.y + 3.0, q.w - 6.0, q.h - 6.0);
        checker(p, b, 7.0);
        p.round(b, 7.0, c);
        p.frame(b, 7.0, outline(p), 1.0);
        if on { p.frame(r(q.x + 1.0, q.y + 1.0, q.w - 2.0, q.h - 2.0), 9.0, p.accent, 2.2); }
        z.click
    }
    /// Рисует карточку редактора, возвращает низ.
    pub fn paint(&mut self, u: &mut Ui, p: &Paint, app: &mut App, q: R, look: &Look) -> f32 {
        let tr = |s: &str| app.st.tr(s);
        let touch = |e: &mut Editor| e.since = Some(Instant::now());
        u.card(p, id("ed"), q.x, q.y, q.w, |u, q| {
            let (x0, w0) = (q.x + 4.0, q.w - 8.0);
            p.text(r(x0, q.y + 2.0, 400.0, 22.0), &tr("Кастомная тема"), p.fg, 16.0, Font::Semi, Al::Left);
            let t = tr("Сбросить");
            let rw = Ui::pill_w(&t);
            let z = u.pill(p, id("ed-reset"), r(x0 + w0 - rw, q.y + 4.0, rw, 32.0), &t, false);
            u.hint(id("ed-reset"), z, &tr("Вернуть серую тему по умолчанию"));
            if z.click { self.spec = Spec::base(); (self.sel, self.glow_i) = (0, 0); touch(self); self.sync(); }
            let mut y = note(p, x0, q.y + 26.0, w0 - rw - 20.0, &tr("Свои цвета рамки, заливки и акцента — одним цветом или переходом. Свечение вокруг виджетов можно выключить или раскрасить: слева и справа, сверху и снизу или крестом.")) + 4.0;
            // образец
            let b = r(x0, y, 330.0, 200.0);
            p.shade(b, 18.0, (b.x, b.y), (b.right(), b.bottom()), &[(0.0, rgb(0x1e2234)), (1.0, rgb(0x0c0e16))]);
            p.clip_round(b, 18.0, || { let c = (b.x + b.w * 0.75, b.y + 40.0); p.radial(c, 198.0, c, 198.0, &[(0.0, alpha(rgb(0x5a6ec8), 40.0)), (1.0, alpha(rgb(0x5a6ec8), 0.0))]); });
            mini(p, app, r(b.x + 32.0, b.y + 44.0, 266.0, 112.0), look, true);
            // режим и что красим
            let (x, mut yy, mw) = (x0 + 354.0, y, w0 - 354.0);
            caption(p, x, yy, &tr("Режим"));
            let o = [tr("Со свечением"), tr("Без свечения")];
            if let Some(n) = u.seg(p, id("ed-mode"), x, yy + 24.0, mw, &o, !self.spec.glow as usize, true) { self.spec.glow = n == 0; if n == 1 && self.target == 3 { self.target = 0; self.sel = 0; } touch(self); self.sync(); }
            yy += 68.0;
            if self.spec.glow {
                caption(p, x, yy, &tr("Свечение"));
                let o = [tr("Горизонтально"), tr("Вертикально"), tr("Крест")];
                if let Some(n) = u.seg(p, id("ed-lay"), x, yy + 24.0, mw, &o, self.spec.layout as usize, true) { self.spec.layout = n as u8; self.glow_i = self.glow_i.min(if n == 2 { 3 } else { 1 }); touch(self); self.sync(); }
                yy += 66.0;
                let t = tr("Размер свечения");
                let tw = text_w(&t, Font::Ui, 12.0) + 10.0;
                p.text(r(x, yy, tw, 20.0), &t, p.dim, 12.0, Font::Ui, Al::Left);
                if let (Some(n), _) = u.slider(p, id("ed-size"), r(x + tw, yy, 200.0f32.min(mw - tw - 44.0), 20.0), self.spec.glow_size, 0.0, 100.0) { self.spec.glow_size = n; touch(self); }
                p.text(r(x + tw + 210.0f32.min(mw - tw - 34.0), yy, 40.0, 20.0), &format!("{}%", self.spec.glow_size as i64), p.dim, 12.0, Font::Ui, Al::Left);
                yy += 32.0;
            }
            caption(p, x, yy, &tr("Что красим"));
            yy += 24.0;
            for (n, name) in ["Заливка", "Рамка", "Акцент", "Свечение"].into_iter().enumerate().take(if self.spec.glow { 4 } else { 3 }) {
                let q = r(x + n as f32 * 102.0, yy, 92.0, 82.0);
                let z = u.zone(idn("ed-t", n), q);
                let b = r(q.x + 1.0, q.y + 1.0, 90.0, 80.0);
                p.round(b, 16.0, white(if p.dark { if z.hot { 26.0 } else { 14.0 } } else if z.hot { 190.0 } else { 140.0 }));
                if self.target == n { p.frame(b, 16.0, p.accent, 2.0); } else { p.frame(b, 16.0, outline(p), 1.0); }
                let s = r(q.x + 12.0, q.y + 12.0, 68.0, 34.0);
                checker(p, s, 10.0);
                match n {
                    3 => { let k = if self.spec.layout == 2 { 4 } else { 2 }; let v: Vec<_> = (0..k).map(|i| (i as f32 / (k - 1) as f32, self.spec.colors[i])).collect(); p.shade(s, 10.0, (s.x, s.y), if self.spec.layout == 1 { (s.x, s.bottom()) } else { (s.right(), s.y) }, &v); }
                    _ => fill_spec(p, &p.slab(s, 10.0), s, [&self.spec.fill, &self.spec.rim, &self.spec.accent][n], 1.0),
                }
                p.frame(s, 10.0, outline(p), 1.0);
                p.text(r(q.x, q.y + 52.0, 92.0, 22.0), &tr(name), p.fg, 12.0, Font::Semi, Al::Center);
                if z.click { self.target = n; self.sel = 0; self.sync(); }
            }
            y = (y + 200.0).max(yy + 82.0) + 14.0;
            // ---------- палитра ----------
            let is_glow = self.target == 3;
            let ph = 16.0 + if is_glow { 64.0 + 14.0 } else { 62.0 + 14.0 } + 42.0 + 270.0 + 18.0;
            let b = r(x0 + 0.5, y + 0.5, w0 - 1.0, ph - 1.0);
            p.round(b, 18.0, white(if p.dark { 10.0 } else { 120.0 }));
            p.frame(b, 18.0, if p.dark { white(22.0) } else { [0.0, 0.0, 0.0, 18.0 / 255.0] }, 1.0);
            let (x, w) = (x0 + 18.0, w0 - 36.0);
            let mut yy = y + 16.0;
            if is_glow {
                let names: &[&str] = match self.spec.layout { 0 => &["Слева", "Справа"], 1 => &["Сверху", "Снизу"], _ => &["Сверху", "Справа", "Снизу", "Слева"] };
                for (n, t) in names.iter().enumerate() {
                    let qx = x + n as f32 * 64.0;
                    if self.swatch(u, p, idn("ed-g", n), r(qx + 3.0, yy, 44.0, 44.0), self.spec.colors[n], n == self.glow_i) { self.glow_i = n; self.sync(); }
                    p.text(r(qx - 5.0, yy + 48.0, 60.0, 14.0), &tr(t), p.dim, 11.0, Font::Ui, Al::Center);
                }
                yy += 78.0;
            } else {
                self.bar(u, p, r(x, yy, w, 46.0));
                for (t, al) in [("0", Al::Left), ("100", Al::Right)] { p.text(r(x + 6.0, yy + 48.0, w - 12.0, 14.0), t, p.dim, 11.0, Font::Ui, al); }
                p.text(r(x + 40.0, yy + 48.0, w - 80.0, 14.0), &tr("точки можно тащить, новая — кнопкой «+»"), p.dim, 11.0, Font::Ui, Al::Center);
                yy += 76.0;
            }
            let o = [tr("Квадрат"), tr("Круг")];
            if let Some(n) = u.seg(p, id("ed-shape"), x, yy, 200.0, &o, self.circle as usize, true) { self.circle = n == 1; }
            self.picker(u, p, x, yy + 42.0);
            let line = |x: f32| p.round(r(x, yy, 1.0, 310.0), 0.0, alpha(rgb(0x80808c), 60.0));
            line(x + 226.0);
            // HEX и каналы
            let cx = x + 253.0;
            let c = self.color();
            caption(p, cx, yy, "HEX");
            if let Some(s) = u.edit(p, id("ed-hex"), r(cx, yy + 24.0, 124.0, 34.0), &hex_rgba(c).to_uppercase(), "", false) { self.typed(&s); }
            if pipette(u, p, r(cx + 132.0, yy + 23.0, 36.0, 36.0), &tr("Пипетка: взять цвет с экрана")) { let h = u.hwnd; u.defer(move |a| pick_screen(a, h)); }
            for (n, name) in ["R", "G", "B", "A"].into_iter().enumerate() {
                let fx = cx + n as f32 * 56.0;
                p.text(r(fx, yy + 72.0, 50.0, 16.0), name, p.dim, 12.0, Font::Semi, Al::Center);
                let k = if n < 3 { 255.0 } else { 100.0 };
                if let Some(v) = u.edit(p, idn("ed-ch", n), r(fx, yy + 92.0, 50.0, 34.0), &format!("{}", (c[n] * k).round() as i64), "", false).and_then(|s| s.trim().parse::<f32>().ok()) { let mut c = c; c[n] = (v / k).clamp(0.0, 1.0); self.put(c, false); }
            }
            let s = r(cx + 3.0, yy + 145.0, 212.0, 50.0);
            checker(p, s, 7.0);
            p.round(s, 7.0, self.color());
            p.frame(s, 7.0, outline(p), 1.0);
            if !is_glow { line(cx + 243.0); self.points(u, p, app, r(cx + 270.0, yy, x + w - cx - 270.0, 300.0)); }
            y + ph + 6.0
        })
    }
    fn typed(&mut self, s: &str) { let h = s.trim().trim_start_matches('#'); if matches!(h.len(), 6 | 8) && h.chars().all(|c| c.is_ascii_hexdigit()) { self.put(rgba(h), false); } }
    fn bar(&mut self, u: &mut Ui, p: &Paint, q: R) {
        let b = r(q.x + 10.0, q.y + 8.0, q.w - 20.0, 30.0);
        checker(p, b, 15.0);
        let mut v = stops(self.grad());
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        p.shade(b, 15.0, (b.x, b.y), (b.right(), b.y), &v);
        p.frame(b, 15.0, outline(p), 1.0);
        let i = id("ed-bar");
        let z = u.zone(i, q);
        let n = self.grad().n;
        let at = |s: f32| b.x + s * b.w;
        if z.hit {
            let near = (0..n).min_by(|a, c| (at(self.grad().stops[*a].1) - u.m.0).abs().total_cmp(&(at(self.grad().stops[*c].1) - u.m.0).abs())).unwrap_or(0);
            self.drag = (at(self.grad().stops[near].1) - u.m.0).abs() <= 12.0;
            if self.drag { self.sel = near; self.sync(); }
        } else if u.active == i && u.down && self.drag {
            let t = (((u.m.0 - b.x) / b.w).clamp(0.0, 1.0) * 100.0).round() / 100.0;
            let s = self.sel;
            if self.grad().stops[s].1 != t { self.grad().stops[s].1 = t; self.since = Some(Instant::now()); }
        } else if self.drag && !u.down { self.drag = false; self.sort(); }
        for k in 0..n {
            let s = self.grad().stops[k];
            let q = r(at(s.1) - 7.0, q.y + 3.0, 14.0, 40.0);
            if k == self.sel { p.round(r(q.x - 4.0, q.y - 3.0, 22.0, 46.0), 11.0, if p.dark { white(120.0) } else { [0.0, 0.0, 0.0, 0.2] }); }
            p.round(q, 7.0, [1.0; 4]);
            p.frame(q, 7.0, rgb(0x1e1e24), 2.2);
            p.round(r(q.x + 3.0, q.y + 3.0, 8.0, 34.0), 4.0, [s.0[0], s.0[1], s.0[2], 1.0]);
        }
    }
    fn sort(&mut self) {
        let s = self.sel;
        let g = self.grad();
        let n = g.n;
        let mut v: Vec<(usize, _)> = g.stops[..n].iter().copied().enumerate().collect();
        v.sort_by(|a, b| a.1.1.total_cmp(&b.1.1));
        for (k, x) in v.iter().enumerate() { g.stops[k] = x.1; }
        self.sel = v.iter().position(|x| x.0 == s).unwrap_or(0);
        self.since = Some(Instant::now());
    }
    fn picker(&mut self, u: &mut Ui, p: &Paint, x: f32, y: f32) {
        let area = r(x + 1.0, y + 1.0, 198.0, 198.0);
        let (b1, b2) = (r(x + 1.0, y + 214.0, 198.0, 18.0), r(x + 1.0, y + 246.0, 198.0, 18.0));
        let grow = |q: R| r(q.x, q.y - 6.0, q.w, q.h + 12.0);
        let mut moved = false;
        let mut a = self.color()[3];
        let hold = |u: &mut Ui, i: u64, q: R| { let z = u.zone(i, q); z.hit || (u.active == i && u.down) };
        if hold(u, id("ed-area"), area) {
            moved = true;
            if self.circle {
                let (dx, dy) = (u.m.0 - area.cx(), area.cy() - u.m.1);
                (self.hsv.0, self.hsv.1) = ((dy.atan2(dx) / std::f32::consts::TAU).rem_euclid(1.0), (dx.hypot(dy) / 99.0).clamp(0.0, 1.0));
            } else { (self.hsv.1, self.hsv.2) = (((u.m.0 - area.x) / area.w).clamp(0.0, 1.0), (1.0 - (u.m.1 - area.y) / area.h).clamp(0.0, 1.0)); }
        }
        if hold(u, id("ed-b1"), grow(b1)) { moved = true; let t = ((u.m.0 - b1.x) / b1.w).clamp(0.0, 1.0); if self.circle { self.hsv.2 = t; } else { self.hsv.0 = t.min(0.9999); } }
        if hold(u, id("ed-b2"), grow(b2)) { moved = true; a = ((u.m.0 - b2.x) / b2.w).clamp(0.0, 1.0); }
        let (h, s, v) = self.hsv;
        let full = hsv(h, s, v);
        if moved { self.put([full[0], full[1], full[2], a], true); u.live = true; }
        let clear = |c: Col| [c[0], c[1], c[2], 0.0];
        let at;
        if self.circle {
            let c = (area.cx(), area.cy());
            for i in 0..72 { // веер по кругу
                let (t0, t1) = (i as f32 / 72.0, (i as f32 + 1.35) / 72.0);
                let e = |t: f32| { let (s, k) = (t * std::f32::consts::TAU).sin_cos(); (c.0 + k * 99.0, c.1 - s * 99.0) };
                let col = hsv((i as f32 + 0.5) / 72.0, 1.0, 1.0);
                p.fill_grad(&p.path(c, &[], &[e(t0), e(t1)], true), c, e((i as f32 + 0.5) / 72.0), &[(0.0, [1.0; 4]), (1.0, col)]);
            }
            if v < 1.0 { p.dot(c, 99.0, [0.0, 0.0, 0.0, 1.0 - v]); }
            p.circle(c, 99.0, outline(p), 1.0);
            let t = h * std::f32::consts::TAU;
            at = (c.0 + t.cos() * s * 99.0, c.1 - t.sin() * s * 99.0);
            p.shade(b1, 9.0, (b1.x, b1.y), (b1.right(), b1.y), &[(0.0, [0.0, 0.0, 0.0, 1.0]), (1.0, hsv(h, s, 1.0))]);
        } else {
            p.round(area, 12.0, hsv(h, 1.0, 1.0));
            p.shade(area, 12.0, (area.x, area.y), (area.right(), area.y), &[(0.0, [1.0; 4]), (1.0, clear([1.0; 4]))]);
            p.shade(area, 12.0, (area.x, area.y), (area.x, area.bottom()), &[(0.0, [0.0; 4]), (1.0, [0.0, 0.0, 0.0, 1.0])]);
            p.frame(area, 12.0, outline(p), 1.0);
            at = (area.x + s * area.w, area.y + (1.0 - v) * area.h);
            p.shade(b1, 9.0, (b1.x, b1.y), (b1.right(), b1.y), &(0..7).map(|i| (i as f32 / 6.0, hsv(i as f32 / 6.0 % 1.0, 1.0, 1.0))).collect::<Vec<_>>());
        }
        p.frame(b1, 9.0, outline(p), 1.0);
        knob(p, at, full);
        let kx = |b: R, t: f32| ((b.x + t * b.w).clamp(b.x + 9.0, b.right() - 9.0), b.cy());
        knob(p, kx(b1, if self.circle { v } else { h }), if self.circle { full } else { hsv(h, 1.0, 1.0) });
        checker(p, b2, 9.0);
        p.shade(b2, 9.0, (b2.x, b2.y), (b2.right(), b2.y), &[(0.0, clear(full)), (1.0, full)]);
        p.frame(b2, 9.0, outline(p), 1.0);
        knob(p, kx(b2, a), full);
    }
    /// Переход: вид, угол, точки.
    fn points(&mut self, u: &mut Ui, p: &Paint, app: &App, q: R) {
        let tr = |s: &str| app.st.tr(s);
        caption(p, q.x, q.y, &tr("Переход"));
        let o = [tr("Линейный"), tr("Радиальный")];
        let kw = Ui::seg_w(&o).min(q.w - 104.0);
        let now = self.grad().radial as usize;
        if let Some(n) = u.seg(p, id("ed-kind"), q.x, q.y + 26.0, kw, &o, now, true) { self.grad().radial = n == 1; self.since = Some(Instant::now()); }
        if !self.grad().radial {
            let c = (q.x + kw + 26.0, q.y + 42.0);
            let z = u.zone(id("ed-dial"), r(c.0 - 18.0, c.1 - 18.0, 36.0, 36.0));
            let mut a = self.grad().angle;
            if z.hit || (u.active == id("ed-dial") && u.down) { a = (u.m.0 - c.0).atan2(c.1 - u.m.1).to_degrees().round().rem_euclid(360.0); }
            p.dot(c, 15.0, white(if p.dark { 20.0 } else { 160.0 }));
            p.circle(c, 15.0, p.accent, 2.0);
            let (s, k) = a.to_radians().sin_cos();
            p.dot((c.0 + s * 10.0, c.1 - k * 10.0), 3.5, p.accent);
            if let Some(v) = u.edit(p, id("ed-angle"), r(c.0 + 26.0, q.y + 25.0, 50.0, 34.0), &format!("{}", a as i64), "", false).and_then(|s| s.trim().parse::<f32>().ok()) { a = v.rem_euclid(360.0); }
            if a != self.grad().angle { self.grad().angle = a; self.since = Some(Instant::now()); }
        }
        let y = q.y + 76.0;
        let t = tr("Точки");
        caption(p, q.x, y + 7.0, &t);
        let c = (q.x + text_w(&t, Font::Semi, 12.0) + 25.0, y + 15.0);
        let n = self.grad().n;
        let z = if n < 6 { u.zone(id("ed-plus"), r(c.0 - 15.0, y, 30.0, 30.0)) } else { Zone::default() };
        u.hint(id("ed-plus"), z, &tr("Добавить точку"));
        p.clip(None, r(c.0 - 16.0, y - 1.0, 32.0, 32.0), if n < 6 { 1.0 } else { 0.35 }, None, || {
            let b = if z.hot { p.accent } else { darker(p.accent, 1.12) };
            p.dot(c, 14.0, b);
            p.line((c.0, c.1 - 6.0), (c.0, c.1 + 6.0), ink(b), 2.2, false);
            p.line((c.0 - 6.0, c.1), (c.0 + 6.0, c.1), ink(b), 2.2, false);
        });
        if z.click { // в самый широкий промежуток
            self.sort();
            let g = *self.grad();
            let e: Vec<f32> = std::iter::once(0.0).chain(g.stops[..n].iter().map(|s| s.1)).chain(std::iter::once(1.0)).collect();
            let at = e.windows(2).max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0]))).map(|w| (w[0] + w[1]) / 2.0).unwrap_or(0.5);
            let g2 = self.grad();
            g2.stops[n] = (g.at(at), at);
            g2.n += 1;
            self.sel = n;
            self.sort();
            self.sync();
        }
        let mut gone = None;
        for k in 0..self.grad().n {
            let y = y + 40.0 + k as f32 * 38.0;
            let s = self.grad().stops[k];
            if self.swatch(u, p, idn("ed-s", k), r(q.x, y, 30.0, 30.0), s.0, k == self.sel) { self.sel = k; self.sync(); }
            if let Some(t) = u.edit(p, idn("ed-sh", k), r(q.x + 38.0, y - 2.0, 104.0, 34.0), &hex_rgba(s.0).to_uppercase(), "", false) { self.sel = k; self.typed(&t); }
            if let Some(v) = u.edit(p, idn("ed-sa", k), r(q.x + 148.0, y - 2.0, 50.0, 34.0), &format!("{}", (s.1 * 100.0).round() as i64), "", false).and_then(|s| s.trim().parse::<f32>().ok()) { self.grad().stops[k].1 = (v / 100.0).clamp(0.0, 1.0); self.since = Some(Instant::now()); }
            if self.grad().n > 2 {
                let c = (q.x + 214.0, y + 15.0);
                let z = u.zone(idn("ed-sx", k), r(c.0 - 10.0, c.1 - 10.0, 20.0, 20.0));
                u.hint(idn("ed-sx", k), z, &tr("Убрать точку"));
                let col = if z.hot { p.fg } else { p.dim };
                p.line((c.0 - 4.0, c.1 - 4.0), (c.0 + 4.0, c.1 + 4.0), col, 1.5, false);
                p.line((c.0 - 4.0, c.1 + 4.0), (c.0 + 4.0, c.1 - 4.0), col, 1.5, false);
                if z.click { gone = Some(k); }
            }
        }
        if let Some(k) = gone { let g = self.grad(); for i in k..g.n - 1 { g.stops[i] = g.stops[i + 1]; } g.n -= 1; let n = g.n; self.sel = self.sel.min(n - 1); self.since = Some(Instant::now()); self.sync(); }
    }
}
fn pipette(u: &mut Ui, p: &Paint, q: R, tip: &str) -> bool {
    let i = id("ed-pip");
    let z = u.zone(i, q);
    u.hint(i, z, tip);
    let b = r(q.x + 1.0, q.y + 1.0, 34.0, 34.0);
    p.round(b, 9.0, white(if p.dark { if z.hot { 30.0 } else { 12.0 } } else { 150.0 }));
    p.frame(b, 9.0, p.accent, 1.4);
    p.put_at(q.cx(), q.cy(), 1.0, 45.0, || {
        p.frame(r(-3.0, -11.0, 6.0, 7.0), 2.5, p.fg, 1.6);
        p.line((-5.0, -4.0), (5.0, -4.0), p.fg, 1.6, false);
        p.frame(r(-2.0, -4.0, 4.0, 11.0), 1.5, p.fg, 1.6);
        p.line((0.0, 7.0), (0.0, 10.0), p.fg, 1.6, false);
    });
    z.click
}
/// Снимок экрана на весь экран, под мышью — увеличенный цвет; щелчок берёт его.
struct Screen { img: Img, from: HWND, at: (i32, i32) }
fn pick_screen(app: &mut App, h: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe { let _ = ShowWindow(h, SW_HIDE); for _ in 0..4 { let _ = windows::Win32::Graphics::Dwm::DwmFlush(); } }
    let c = { let mut c = Default::default(); unsafe { let _ = GetCursorPos(&mut c); } c };
    let m = win::monitor_at(&app.mons, c.x, c.y);
    let Some(px) = win::grab(m.all) else { unsafe { let _ = ShowWindow(h, SW_SHOW); } return };
    let size = ((m.all.right - m.all.left) as f32 / m.scale, (m.all.bottom - m.all.top) as f32 / m.scale);
    app.open_pane(Box::new(Screen { img: Img::new(px), from: h, at: (m.all.left, m.all.top) }), Kind::Popup, size, (0.0, 0.0), Some((m.all.left, m.all.top)));
}
impl Body for Screen {
    fn name(&self) -> String { "pipette".into() }
    fn title(&self, _: &App) -> String { String::new() }
    fn every(&self) -> Option<Duration> { Some(Duration::from_millis(16)) }
    fn closing(&mut self, _: &mut App) { unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(self.from, windows::Win32::UI::WindowsAndMessaging::SW_SHOW); } win::front(self.from); }
    fn paint(&mut self, u: &mut Ui, p: &Paint, _: &mut App) {
        let _ = self.at;
        p.image(&self.img, p.card, None);
        let z = u.zone(id("screen"), p.card);
        if !p.card.has(u.m) { return; }
        let (x, y) = (((u.m.0 * u.scale) as usize).min(self.img.w as usize - 1), ((u.m.1 * u.scale) as usize).min(self.img.h as usize - 1));
        let i = (y * self.img.w as usize + x) * 4;
        let c = [self.img.px[i + 2] as f32 / 255.0, self.img.px[i + 1] as f32 / 255.0, self.img.px[i] as f32 / 255.0, 1.0];
        let o = (if u.m.0 + 70.0 > p.card.w { u.m.0 - 40.0 } else { u.m.0 + 40.0 }, if u.m.1 + 70.0 > p.card.h { u.m.1 - 40.0 } else { u.m.1 + 40.0 });
        p.dot(o, 22.0, c);
        p.circle(o, 22.0, [1.0; 4], 3.0);
        if z.click { PICKED.set(Some(c)); win::close(u.hwnd); }
    }
}
