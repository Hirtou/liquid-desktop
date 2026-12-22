//! Как остров выглядит: форма с каплями, стекло, каждый вид внутри.
use super::*;
use crate::icons;
use crate::skins::{from_hls, hls};
use std::f32::consts::PI;
use Al::*;
use Font::{Num as NUM, Reg as REG, Semi as SEMI, Ui as UI};

fn a(c: Col, k: f32) -> Col { [c[0], c[1], c[2], k.clamp(0.0, 1.0)] }
/// Время с округлением вверх: 1:05 или 1:02:03.
fn mmss(s: f64) -> String {
    let s = s.ceil().max(0.0) as i64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}
fn call_time(since: f64) -> (String, bool) { let s = (time::unix() - since).max(0.0) as i64; (mmss(s as f64), s >= 3600) }
fn light(c: Col) -> f32 { hls([c[0], c[1], c[2]]).1 * 255.0 }
fn clock() -> f32 { thread_local! { static T: Instant = Instant::now(); } T.with(|t| t.elapsed().as_secs_f32()) }
fn cap(s: &str) -> String { let mut c = s.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default() }
/// «вт, 22 дек.» на языке острова.
fn date(lang: &str) -> String {
    let n = time::now();
    let (d, m) = match lang {
        "en" => (["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"], ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]),
        "uk" => (["пн", "вт", "ср", "чт", "пт", "сб", "нд"], ["січ.", "лют.", "бер.", "квіт.", "трав.", "черв.", "лип.", "серп.", "вер.", "жовт.", "лист.", "груд."]),
        "es" => (["lun", "mar", "mié", "jue", "vie", "sáb", "dom"], ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"]),
        _ => (["пн", "вт", "ср", "чт", "пт", "сб", "вс"], ["янв.", "февр.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сент.", "окт.", "нояб.", "дек."]),
    };
    format!("{}, {} {}", d[time::wday(time::today())], n.day, m[n.month as usize - 1])
}
fn twelve() -> bool {
    use windows::Win32::Globalization::*;
    let mut b = [0u16; 80];
    let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_SSHORTTIME, Some(&mut b)) };
    String::from_utf16_lossy(&b[..(n - 1).max(0) as usize]).contains('t')
}
fn hhmm(ap: bool) -> String {
    let n = time::now();
    if ap && twelve() { format!("{}:{:02} {}", (n.h + 11) % 12 + 1, n.m, if n.h < 12 { "AM" } else { "PM" }) } else { format!("{:02}:{:02}", n.h, n.m) }
}

impl Isl {
    pub(super) fn fg(&self) -> Col { if self.dark { rgb(0xf4f4f7) } else { rgb(0x151517) } }
    fn dim(&self) -> Col { if self.dark { alpha(rgb(0xf4f4f7), 135.0) } else { alpha(rgb(0x151517), 140.0) } }
    fn inv(&self) -> Col { if self.dark { rgb(0x0a0a0e) } else { rgb(0xf6f6f8) } }
    fn soft(&self, k: f32) -> Col { if self.dark { alpha([1.0; 4], k) } else { [0.0, 0.0, 0.0, (k * 0.8).floor() / 255.0] } }
    fn px(&self, n: f64) -> f32 { (n * self.k).round_ties_even().max(6.0) as f32 }
    fn t(&self, p: &Paint, q: R, s: &str, c: Col, n: f64, f: Font, al: Al) { if q.w > 1.0 { p.text(q, s, c, self.px(n), f, al); } }
    fn wide(&self, s: &str, n: f64, f: Font) -> f32 { text_w(s, f, self.px(n)) }

    // ---------- форма ----------
    pub(super) fn shapes(&mut self) -> Shape {
        let (w, h) = (self.w.x, self.h.x);
        let (mut b, mut wb, mut b2) = (self.bub.x.max(0.0), self.wbub.x.max(0.0), self.bub2.x.max(0.0));
        if h < H * 0.95 { let f = ((h - H * 0.7) / (H * 0.25)).clamp(0.0, 1.0).powi(2); b *= f; wb *= f; b2 *= f; }
        if h > H + 4.0 { (b, wb, b2) = (0.0, 0.0, 0.0); }
        let u = self.swapped();
        let q = |v: f32, k: f32| (v * k).round() as i32;
        let key = [q(w, 100.0), q(h, 100.0), q(b, 1000.0), q(wb, 1000.0), q(self.bub_w, 1.0), q(b2, 1000.0), q(self.bub2_w, 1.0), q(u, 1000.0)];
        if key == self.shape_key { return self.shape.clone(); }
        self.shape_key = key;
        let grow = |b: f32| if b > 0.02 { (0.3 + 0.7 * b).min(1.0) } else { 0.0 };
        let (k1, k2, kw) = (grow(b), if b > 0.02 { grow(b2) } else { 0.0 }, grow(wb));
        let (gap, gap2, gapw) = (GAP * b, GAP * b2, GAP * wb);
        let side = if kw > 0.0 { gapw + WPILL * kw } else { 0.0 };
        let total = w + if k1 > 0.0 { gap + self.bub_w * k1 } else { 0.0 } + if k2 > 0.0 { gap2 + self.bub2_w * k2 } else { 0.0 } + side;
        let left = if self.set.flag("always", true) { (WIN.0 - w) / 2.0 } else { (WIN.0 - total) / 2.0 + side };
        let lift = ((H * 0.6 - h) / (H * 0.6 - LINE.1)).clamp(0.0, 1.0) * (TOP - 2.0);
        let pill = r(left, TOP - lift, w, h);
        let mid = |x: f32, ww: f32, k: f32| r(x, TOP + (H - H * k) / 2.0, ww * k, H * k);
        let bub = (k1 > 0.0).then(|| mid(pill.right() + gap, self.bub_w, k1));
        let wp = (kw > 0.0).then(|| mid(pill.x - gapw - WPILL * kw, WPILL, kw));
        let bub2 = (k2 > 0.0).then(|| mid(bub.unwrap().right() + gap2, self.bub2_w, k2));
        let blob = self.swap.map(|(_, src, kind)| {
            let e = ease(u);
            let stretch = 1.0 + 0.22 * (PI * (u * 1.2).min(1.0)).sin();
            let card = kind == "weather" || pill.h > H + 4.0;
            let (tw, th) = if card { (pill.w.min((src.w * 1.6).max(2.0 * H)), pill.h.min(H)) } else { (pill.w, pill.h) };
            let (bw, bh) = (src.w + (tw - src.w) * e, src.h + (th - src.h) * e);
            let bw = (bw * stretch).min(bw.max(tw));
            let mut cx = src.cx() + (pill.cx() - src.cx()) * e;
            let cy = src.cy() + (pill.y + th / 2.0 - src.cy()) * e;
            if card { cx = cx.max(pill.x + bw / 2.0); }
            r(cx - bw / 2.0, cy - bh / 2.0, bw, bh)
        });
        // склеиваем: капсула, капли и перемычки между ними
        let look = self.look;
        let p = Paint::new(&self.g.d2, &self.g.d2f, true, &look, WIN, 0.0, 1.0);
        let mut g = p.slab(pill, (h / 2.0).min(30.0));
        let mut bounds = pill;
        let mut add = |x: ID2D1Geometry, q: R| {
            g = p.join(&g, &x, false).into();
            let (x0, y0) = (bounds.x.min(q.x), bounds.y.min(q.y));
            bounds = r(x0, y0, bounds.right().max(q.right()) - x0, bounds.bottom().max(q.bottom()) - y0);
        };
        let neck = |x1: f32, x2: f32, d: f32, gap: f32| {
            let n = H / 2.0 * (1.0 - gap / 7.0).max(0.0) * 0.75;
            (n > 0.6).then(|| {
                let (cy, m) = (TOP + H / 2.0, (x1 + x2) / 2.0);
                let quad = |a: (f32, f32), c: (f32, f32), b: (f32, f32)| [(a.0 + (c.0 - a.0) / 1.5, a.1 + (c.1 - a.1) / 1.5), (b.0 + (c.0 - b.0) / 1.5, b.1 + (c.1 - b.1) / 1.5), b];
                let (a, b, c, e) = ((x1, cy - H / 2.0 * 0.86), (x2, cy - d / 2.0 * 0.86), (x2, cy + d / 2.0 * 0.86), (x1, cy + H / 2.0 * 0.86));
                let g: ID2D1PathGeometry1 = p.path(a, &[quad(a, (m, cy - n), b), [b, c, c], quad(c, (m, cy + n), e)], &[], true);
                g
            })
        };
        if let Some(q) = bub { add(p.slab(q, q.h / 2.0), q); if let Some(n) = neck(pill.right() - 8.0, q.x + 6.0, q.h, gap) { add(n.into(), pill); } }
        if let Some(q) = wp { add(p.slab(q, q.h / 2.0), q); if let Some(n) = neck(pill.x + 8.0, q.right() - 6.0, q.h, gapw) { add(n.into(), pill); } }
        if let Some(q) = bub2 { add(p.slab(q, q.h / 2.0), q); if let Some(n) = neck(bub.unwrap().right() - 8.0, q.x + 6.0, q.h, gap2) { add(n.into(), pill); } }
        if let Some(q) = blob { add(p.slab(q, (q.h / 2.0).min(30.0)), q); }
        self.shape = Shape { pill, bub, wp, bub2, blob, geo: Some(g), bounds };
        self.shape.clone()
    }
    /// Свечение вокруг формы: контур рисует видеокарта в маленькую картинку, размываем сами.
    fn glow_picture(&mut self, s: &Shape) {
        let line = self.view.is_some_and(|v| v.kind == "line");
        if !self.look.has_glow() || line { self.glow_img = None; self.glow_key = None; return; }
        let key = Some((self.shape_key, self.look_key.clone()));
        if key == self.glow_key { return; }
        self.glow_key = key;
        let (w, h) = (275usize, 50usize);
        let Ok(sf) = self.g.surface(None, w as u32, 2 * h as u32) else { return };
        let (d, f) = (self.g.d2p.clone(), self.g.d2f.clone());
        self.g.start(&d, &sf);
        {
            let p = Paint::new(&d, &f, true, &self.look, WIN, 0.0, 0.25);
            let g = s.geo.as_ref().unwrap();
            p.crop(r(0.0, 0.0, WIN.0, WIN.1), || p.stroke_grad(g, (0.0, 0.0), (1.0, 0.0), &[(0.0, [1.0; 4]), (1.0, [1.0; 4])], 2.5));
            p.put_at(0.0, WIN.1, 1.0, 0.0, || p.fill_geo(g, [1.0; 4]));
        }
        if self.g.finish(&d, &sf).is_err() { return; }
        let Ok(px) = self.g.read(&sf.content) else { return };
        let half = |y0: usize| -> Vec<f32> { (0..w * h).map(|i| px[(y0 * w + i) * 4 + 3] as f32 / 255.0).collect() };
        let b = s.bounds;
        self.glow_img = Some(Rc::new(Img::new(glass::glow(&half(0), &half(h), w, h, &self.look, [b.x * 0.25, b.y * 0.25, b.w * 0.25, b.h * 0.25]))));
    }

    // ---------- кадр ----------
    pub(super) fn render(&mut self) -> Result<()> {
        let s = self.shapes();
        self.glow_picture(&s);
        let (d, f) = (self.g.d2.clone(), self.g.d2f.clone());
        let look = self.look;
        // пока форма стоит на месте, стекло с кромкой берём готовым: рисуются только надписи
        let key = (self.shape_key, self.look_key.clone(), self.bg.as_ref().map_or(0, |b| Rc::as_ptr(b) as usize), self.dark);
        self.base_ok = !self.fast && self.view.is_some_and(|v| v.kind != "line");
        if self.base_ok && self.base.as_ref().is_none_or(|b| b.1 != key || (b.0.content.w, b.0.content.h) != (self.s.content.w, self.s.content.h)) {
            let b = match self.base.take() { Some(b) if (b.0.content.w, b.0.content.h) == (self.s.content.w, self.s.content.h) => b.0, _ => self.g.surface(None, self.s.content.w, self.s.content.h)? };
            self.g.start(&d, &b);
            self.chrome(&Paint::new(&d, &f, self.dark, &look, WIN, 0.0, self.mon.scale), &s);
            self.g.finish(&d, &b)?;
            self.base = Some((b, key));
        }
        self.g.start(&d, &self.s);
        {
            let mut p = Paint::new(&d, &f, self.dark, &look, WIN, 0.0, self.mon.scale);
            (p.fg, p.dim) = (self.fg(), self.dim());
            let al = self.alpha.x.clamp(0.0, 1.0);
            (self.buttons, self.bars, self.small) = (vec![], vec![], [None; 3]);
            if al > 0.995 { self.frame(&p, &s); } else if al > 0.01 { p.clip(None, r(0.0, 0.0, WIN.0, WIN.1), al, None, || self.frame(&p, &s)); }
        }
        self.g.finish(&d, &self.s)
    }
    fn chrome(&self, p: &Paint, s: &Shape) {
        let (g, b) = (s.geo.as_ref().unwrap(), s.bounds);
        p.clip(Some(g), r(b.x - 1.0, b.y - 1.0, b.w + 2.0, b.h + 2.0), 1.0, None, || {
            match &self.bg {
                Some(i) if self.acrylic => p.image_at(i, r(0.0, 0.0, WIN.0, WIN.1), None, 1.0),
                _ => {
                    let k = if !self.acrylic { self.look.fill.clamp(0.3, 1.0) } else { let t = self.look.haze.clamp(0.0, 100.0) / 100.0; (if self.dark { 0.45 + 0.52 * t.powf(0.9) } else { 0.40 + 0.55 * t.sqrt() }).max(236.0 / 255.0) };
                    p.round(b, 0.0, a(if self.dark { rgb(0x0a0a0e) } else { rgb(0xf2f2f6) }, k.min(0.98)));
                }
            }
            if let Some(c) = &self.look.custom { p.fill_brush(g, &p.grad_brush(&c.fill, b, crate::skins::FILL_MAX)); }
            else { let (x, y) = self.look.tint(true); if x[3] > 0.0 { p.shade(b, 0.0, (b.x, b.y), (b.right(), b.bottom()), &[(0.0, x), (1.0, y)]); } }
        });
        if let Some(i) = &self.glow_img { p.image_at(i, r(0.0, 0.0, WIN.0, WIN.1), None, 1.0); }
        p.bevel(g, b, 0.6);
        let (c, at, w) = self.look.rim(self.dark);
        if let Some(x) = &self.look.custom { p.stroke_brush(g, &p.grad_brush(&x.rim, b, if self.dark { 0.75 } else { 1.0 }), w); }
        else { let st: Vec<_> = (0..4).map(|i| (at[i], c[i])).collect(); p.stroke_grad(g, (0.0, b.y), (0.0, b.bottom()), &st, w); }
    }
    fn frame(&mut self, p: &Paint, s: &Shape) {
        match &self.base { Some(b) if self.base_ok => p.shot(&b.0.bmp, r(0.0, 0.0, WIN.0, WIN.1), 1.0), _ => self.chrome(p, s) }
        let pill = s.pill;
        let fg = self.fg();
        if self.view.is_some_and(|v| v.kind == "line") && pill.h < H * 0.6 {
            p.round(r(pill.x, 0.0, pill.w, pill.bottom() + 1.0), 0.0, [0.0, 0.0, 0.0, 2.0 / 255.0]);
            let k = 1.0 - ((pill.h - LINE.1) / (H * 0.6 - LINE.1)).clamp(0.0, 1.0);
            p.round(pill, pill.h / 2.0, a(fg, 0.55 * k));
        }
        if !self.ripples.is_empty() {
            p.clip(s.geo.as_ref(), s.bounds, 1.0, None, || for (at, t0, c) in &self.ripples {
                let t = (t0.elapsed().as_secs_f32() / 0.8).min(1.0);
                let at = at.unwrap_or((pill.cx(), pill.y + pill.h.min(60.0) / 2.0));
                let rad = 12.0 + ease(t) * pill.w.max(120.0) * 0.75;
                p.radial(at, rad, at, rad, &[(0.0, a(*c, 0.0)), (0.82, a(*c, 0.20 * (1.0 - t))), (1.0, a(*c, 0.0))]);
            });
        }
        let g = p.slab(pill, (pill.h / 2.0).min(30.0));
        let (out, inn) = (ease(self.fade / 0.35), ease((self.fade - 0.25) / 0.75));
        for (v, al, sc, live) in [(self.old, 1.0 - out, 1.0 - 0.06 * out, false), (self.view, inn, 0.94 + 0.06 * inn, true)] {
            let Some(v) = v else { continue };
            if al <= 0.01 || (v.kind == "toast" && self.toast.is_none()) { continue; }
            let (tw, th) = self.view_size(v);
            let q = r(pill.cx() - tw / 2.0, TOP, tw, th);
            let keep = (!live).then(|| (std::mem::take(&mut self.buttons), std::mem::take(&mut self.bars)));
            p.clip(Some(&g), pill, al, None, || p.put_at(q.cx() * (1.0 - sc), TOP * (1.0 - sc), sc, 0.0, || self.view_in(p, q, v)));
            if let Some(k) = keep { (self.buttons, self.bars) = k; }
        }
        self.privacy_dot(p, pill);
        let (_, second, third) = self.primary();
        if let Some(q) = s.wp.filter(|q| q.w > WPILL * 0.6 && self.wx.is_some()) { self.small[2] = Some(q); p.clip(None, q, ((q.w / WPILL - 0.6) / 0.4).min(1.0), None, || self.wpill(p, q)); }
        for (i, q, k) in [(0, s.bub, second), (1, s.bub2, third)] {
            if let (Some(q), Some(k)) = (q.filter(|q| q.h > H * 0.6), k) { self.small[i] = Some(q); p.clip(None, q, ((q.h / H - 0.6) / 0.4).min(1.0), None, || self.mini(p, q, k)); }
        }
        if let (Some(b), Some((t, src, k))) = (s.blob, self.swap) {
            let f = 1.0 - t.elapsed().as_secs_f32() / SWAP_T / 0.3;
            if f > 0.01 {
                let q = r(b.x, b.cy() - H / 2.0, b.w.min(src.w).max(H), H);
                p.clip(None, q, f, None, || if k == "weather" { self.wpill(p, q) } else { self.mini(p, q, k) });
            }
        }
    }
    pub(super) fn view_in(&mut self, p: &Paint, q: R, v: View) {
        let big = v.big == 1;
        match v.kind { "music" => self.music_view(p, q, v.big), "timer" => self.timer_view(p, q, big), "focus" => self.focus_view(p, q, big), "agent" => self.agent_view(p, q, big), "call" => self.call_view(p, q, big),
            "privacy" => self.privacy_view(p, q), "weather" => self.weather_view(p, q, big), "clock" => self.clock_view(p, q, big), "newyear" => self.newyear_view(p, q, big), "toast" => self.toast_view(p, q, v.toast), _ => {} }
    }
    pub(super) fn kind_color(&self, k: &str) -> Col {
        match k {
            "music" => { let c = self.color.unwrap_or(GREEN); if self.dark && light(c) < 120.0 { lighter(c, 1.7) } else if !self.dark && light(c) > 150.0 { darker(c, 1.9) } else { c } }
            "timer" => if self.state_of("timer") == "done" { RED } else { ORANGE },
            "focus" => if self.state_of("focus") == "break" { GREEN } else { TOMATO },
            "agent" => agents::color(self.agent.who, self.agent.state),
            "call" => self.call().map(|c| rgb(c.color)).unwrap_or(GREEN),
            "privacy" => if self.now.cam.is_empty() { ORANGE } else { GREEN },
            "weather" => rgb(0x5ab8ff),
            "newyear" => GOLD,
            "toast" => match self.toast.as_ref().map(|t| (t.kind, t.color)) { Some(("notif", c)) => rgb(c), Some(("clip" | "device", _)) => self.blue, _ => self.fg() },
            _ => self.fg(),
        }
    }

    // ---------- музыка ----------
    fn eq(&self, p: &Paint, x: f32, cy: f32, playing: bool, h: f32, w: f32) {
        let c = self.kind_color("music");
        let (hh, l, s) = hls([c[0], c[1], c[2]]);
        let c = from_hls(hh, if self.dark { l.max(175.0 / 255.0) } else { l.min(110.0 / 255.0) }, s.max(150.0 / 255.0));
        let c = [c[0], c[1], c[2], 1.0];
        let (h, w, t) = (h + 2.0, w + 0.5, clock());
        for (i, (sp, ph)) in [(7.0, 0.0), (9.5, 1.3), (6.2, 2.1), (8.3, 0.7f32)].into_iter().enumerate() {
            let g = if playing { 4.0 + (h - 4.0) * (t * sp + ph).sin().abs().powf(1.4) } else { 4.0 };
            let q = r(x + i as f32 * (w + 2.5), cy - g / 2.0, w, g);
            p.round(r(q.x - 1.5, q.y - 1.5, q.w + 3.0, q.h + 3.0), w / 2.0 + 1.5, a(c, 0.28));
            p.shade(q, w / 2.0, (0.0, q.y), (0.0, q.bottom()), &[(0.0, lighter(c, 1.25)), (1.0, c)]);
        }
    }
    fn art(&self, p: &Paint, q: R, rad: f32, img: Option<&Rc<Img>>) {
        if let Some(i) = img { p.cover(i, q, rad); p.frame(q, rad, self.soft(40.0), 1.0); return; }
        p.round(q, rad, self.soft(40.0));
        let (x, y, k, c) = (q.cx(), q.cy(), q.w / 24.0, self.fg());
        p.oval((x - 3.0 * k, y + 4.0 * k), 3.0 * k, 2.4 * k, c);
        p.round(r(x - 0.6 * k, y - 7.0 * k, 1.6 * k, 11.0 * k), 0.0, c);
        p.round(r(x - 0.6 * k, y - 7.0 * k, 5.5 * k, 1.8 * k), 0.0, c);
    }
    fn key(&self, p: &Paint, n: &str, c: (f32, f32), col: Col, playing: bool) {
        let (x, y) = c;
        match n {
            "play" if playing => for d in [-6.0, 1.5] { p.round(r(x + d, y - 7.0, 4.5, 14.0), 1.5, col); },
            "play" => p.poly(&[(x - 4.0, y - 8.0), (x + 8.0, y), (x - 4.0, y + 8.0)], col),
            _ => {
                let d = if n == "next" { 1.0 } else { -1.0 };
                p.poly(&[(x - 6.0 * d, y - 7.0), (x + 4.0 * d, y), (x - 6.0 * d, y + 7.0)], col);
                p.round(r(x + 4.0 * d - if d > 0.0 { 0.0 } else { 3.0 }, y - 7.0, 3.0, 14.0), 1.0, col);
            }
        }
    }
    fn mode(&self, p: &Paint, n: &str, c: (f32, f32), col: Col, one: bool) {
        let (x, y) = c;
        if n == "shuffle" {
            for (y0, y1) in [(-4.0, 4.0), (4.0, -4.0)] {
                p.stroke(&p.path((x - 7.0, y + y0), &[[(x - 1.0, y + y0), (x + 1.0, y + y1), (x + 6.0, y + y1)]], &[], false), col, 1.6);
                p.lines(&[(x + 3.5, y + y1 - 2.5), (x + 6.5, y + y1), (x + 3.5, y + y1 + 2.5)], col, 1.6);
            }
            return;
        }
        p.frame(r(x - 7.0, y - 5.0, 14.0, 10.0), 3.5, col, 1.6);
        p.lines(&[(x + 0.5, y - 7.5), (x + 3.0, y - 5.0), (x + 0.5, y - 2.5)], col, 1.6);
        if one { p.dot((x, y + 0.5), 3.6, col); p.text(r(x - 4.0, y - 3.5, 8.0, 8.0), "1", rgb(0x0b2615), 7.0, SEMI, Center); }
    }
    fn arrows(&mut self, p: &Paint, q: R, playing: bool) {
        for (n, dx) in [("prev", -84.0), ("play", -52.0), ("next", -20.0)] {
            let c = (q.right() + dx, q.cy());
            self.buttons.push((n, r(c.0 - 15.0, q.y, 30.0, q.h)));
            p.put_at(c.0, c.1, 0.82, 0.0, || self.key(p, n, (0.0, 0.0), self.fg(), playing));
        }
    }
    fn music_view(&mut self, p: &Paint, q: R, big: u8) {
        let Some(s) = self.music.clone() else { return };
        let (fg, dim) = (self.fg(), self.dim());
        let title = if s.title.is_empty() { "—" } else { &s.title };
        let cover = self.cover.clone();
        if big != 1 {
            self.art(p, r(q.x + 6.0, q.y + 6.0, 24.0, 24.0), 8.0, cover.as_ref());
            self.arrows(p, q, s.playing);
            if big == 0 { return self.eq(p, q.x + 40.0, q.cy(), s.playing, 12.0, 3.0); }
            let (x, w) = (q.x + 40.0, q.w - 40.0 - 46.0 - 96.0);
            let tw = self.wide(title, 13.0, SEMI).min(w);
            self.t(p, r(x, q.y, tw + 1.0, q.h), title, fg, 13.0, SEMI, Left);
            if !s.artist.is_empty() && w - tw > 30.0 { self.t(p, r(x + tw + 6.0, q.y, w - tw - 6.0, q.h), &s.artist, dim, 12.0, UI, Left); }
            return self.eq(p, q.right() - 132.0, q.cy(), s.playing, 12.0, 3.0);
        }
        self.art(p, r(q.x + 16.0, q.y + 16.0, 66.0, 66.0), 16.0, cover.as_ref());
        let (x, w) = (q.x + 98.0, q.w - 98.0 - 54.0);
        self.t(p, r(x, q.y + 22.0, w, 22.0), title, fg, 15.0, SEMI, Left);
        self.t(p, r(x, q.y + 46.0, w, 18.0), &s.artist, dim, 12.0, UI, Left);
        self.eq(p, q.right() - 40.0, q.y + 33.0, s.playing, 16.0, 3.5);
        let (mut pos, dur) = (s.now(), s.duration);
        let bar = r(q.x + 58.0, q.y + 98.0, q.w - 116.0, 5.0);
        let drag = self.drag.filter(|d| d.0 == "seek");
        if dur > 0.0 && s.can_seek {
            self.buttons.push(("seek", r(bar.x - 8.0, bar.y - 11.0, bar.w + 16.0, bar.h + 22.0)));
            self.bars.push(("seek", bar));
            if let Some(d) = drag { pos = d.1 as f64 * dur; }
        }
        self.comet.set(drag.is_some() as u8 as f32);
        comet::draw(p, bar, if dur > 0.0 { (pos / dur) as f32 } else { 0.0 }, fg, self.comet.value(), None);
        self.t(p, r(q.x + 12.0, bar.cy() - 8.0, 40.0, 16.0), &mmss(pos), dim, 11.0, REG, Right);
        self.t(p, r(bar.right() + 6.0, bar.cy() - 8.0, 40.0, 16.0), &mmss(dur), dim, 11.0, REG, Left);
        let (cy, cx) = (q.bottom() - 28.0, q.cx());
        for (n, dx, rad) in [("shuffle", -118.0, 14.0), ("prev", -60.0, 16.0), ("play", 0.0, 21.0), ("next", 60.0, 16.0), ("repeat", 118.0, 14.0)] {
            if (n == "shuffle" && !s.can_shuffle) || (n == "repeat" && !s.can_repeat) { continue; }
            let c = (cx + dx, cy);
            self.buttons.push((n, r(c.0 - rad, c.1 - rad, 2.0 * rad, 2.0 * rad)));
            match n {
                "shuffle" | "repeat" => { let on = if n == "shuffle" { s.shuffle } else { s.repeat > 0 }; self.mode(p, n, c, if on { GREEN } else { dim }, s.repeat == 1 && n == "repeat"); if on { p.dot((c.0, c.1 + 11.0), 1.6, GREEN); } }
                "play" => { p.dot(c, rad, fg); self.key(p, n, c, self.inv(), s.playing); }
                _ => self.key(p, n, c, fg, s.playing),
            }
        }
    }

    // ---------- таймер и фокус ----------
    fn ring(&self, p: &Paint, c: (f32, f32), rad: f32, w: f32, f: f32, col: Col) {
        p.circle(c, rad, a(col, 0.22), w);
        if f >= 0.999 { p.circle(c, rad, col, w); } else if f > 0.0 { p.stroke(&p.turn(c, rad, 0.0, f), col, w); }
    }
    fn timer_look(&self) -> (&'static str, f64, f32, Col) {
        let st = match self.state_of("timer") { "" => "pause", s => s };
        let left = self.timer_left(time::unix());
        if st == "done" { return (st, 0.0, 1.0, a(RED, 0.55 + 0.45 * (clock() * 4.0).sin().abs())); }
        (st, left, (left / self.duration().max(left).max(1.0)) as f32, if st == "run" { ORANGE } else { self.dim() })
    }
    fn focus_look(&self) -> (&'static str, f64, f32, Col) {
        let st = match self.state_of("focus") { "" => "pause", s => s };
        if st == "ready" { return (st, self.focus_len("work"), 1.0, a(TOMATO, 0.55 + 0.45 * (clock() * 3.0).sin().abs())); }
        let left = self.focus_left(time::unix());
        (st, left, (left / self.focus_len(&self.focus_mode())) as f32, match st { "break" => GREEN, "work" => TOMATO, _ => self.dim() })
    }
    fn small_counter(&self, p: &Paint, q: R, f: f32, c: Col, s: &str) {
        self.ring(p, (q.x + 20.0, q.cy()), 9.0, 3.0, f, c);
        self.t(p, r(q.x + 40.0, q.y, q.w - 56.0, q.h), s, c, if s.chars().count() <= 6 { 17.0 } else { 14.0 }, NUM, Right);
    }
    fn big_counter(&mut self, p: &Paint, q: R, label: &str, text: &str, c: Col, f: f32, rc: Col, keys: &[(&'static str, bool)], main: Col) {
        self.ring(p, (q.x + 50.0, q.cy()), 27.0, 5.0, f, rc);
        self.t(p, r(q.x + 96.0, q.y + 18.0, 170.0, 18.0), label, self.dim(), 12.0, UI, Left);
        self.t(p, r(q.x + 94.0, q.y + 36.0, 170.0, 46.0), text, c, if text.chars().count() <= 6 { 34.0 } else { 24.0 }, NUM, Left);
        let xs: &[f32] = if keys.len() == 2 { &[86.0, 38.0] } else { &[130.0, 86.0, 38.0] };
        for ((n, on), dx) in keys.iter().zip(xs) {
            let play = n.ends_with("play");
            let (rad, m) = (if play { 21.0 } else { 17.0 }, (q.right() - dx, q.cy()));
            let b = r(m.0 - rad, m.1 - rad, 2.0 * rad, 2.0 * rad);
            self.buttons.push((n, b));
            p.dot(m, rad, if play { main } else { self.soft(34.0) });
            if play { self.key(p, "play", m, self.inv(), *on); }
            else if n.ends_with("add") { self.t(p, b, "+1", self.fg(), 13.0, NUM, Center); }
            else { for d in [-5.0, 5.0] { p.line((m.0 - 5.0, m.1 - d), (m.0 + 5.0, m.1 + d), self.fg(), 2.2, false); } }
        }
    }
    fn timer_view(&mut self, p: &Paint, q: R, big: bool) {
        let (st, left, f, c) = self.timer_look();
        let text = |s: &str| if st == "done" { self.tr(s) } else { mmss(left) };
        if !big { return self.small_counter(p, q, f, c, &text("Готово")); }
        let label = self.tr(match st { "run" => "Таймер · идёт", "pause" => "Таймер · пауза", _ => "Таймер" });
        let text = text("Время вышло");
        self.big_counter(p, q, &label, &text, if st == "pause" { self.fg() } else { c }, f, c, &[("t_reset", false), ("t_add", false), ("t_play", st == "run")], ORANGE);
    }
    fn focus_view(&mut self, p: &Paint, q: R, big: bool) {
        let (st, left, f, c) = self.focus_look();
        if !big { return self.small_counter(p, q, f, c, &if st == "ready" { self.tr("Пора!") } else { mmss(left) }); }
        let mode = self.tr(match st { "work" => "работа", "break" => "перерыв", "ready" => "перерыв окончен", _ => "пауза" });
        let n = self.focus_today();
        let label = self.trf("Фокус · {}", &[&mode]) + &if n > 0 { self.trf(" · {} за день", &[&n.to_string()]) } else { String::new() };
        let text = if st == "ready" { self.tr("За работу") } else { mmss(left) };
        self.big_counter(p, q, &label, &text, if st == "pause" { self.fg() } else { c }, f, c, &[("f_reset", false), ("f_play", matches!(st, "work" | "break"))], if st == "break" { GREEN } else { TOMATO });
    }

    // ---------- часы и Новый год ----------
    fn clock_view(&self, p: &Paint, q: R, big: bool) {
        let s = hhmm(true);
        if !big { return self.t(p, q, &s, self.fg(), if s.len() <= 5 { 17.0 } else { 14.0 }, NUM, Center); }
        let tw = self.wide(&s, 17.0, NUM);
        self.t(p, r(q.x + 20.0, q.y, tw + 4.0, q.h), &s, self.fg(), 17.0, NUM, Left);
        self.t(p, r(q.x + 30.0 + tw, q.y, q.w - tw - 50.0, q.h), &date(&self.words.lang), self.dim(), 13.0, SEMI, Right);
    }
    fn tree(&self, p: &Paint, c: (f32, f32), s: f32) {
        for (w, y) in [(0.55, -0.55), (0.8, -0.15), (1.0, 0.3)] { p.poly(&[(c.0, c.1 + (y - 0.45) * s), (c.0 + w * s * 0.75, c.1 + (y + 0.25) * s), (c.0 - w * s * 0.75, c.1 + (y + 0.25) * s)], GREEN); }
        p.round(r(c.0 - s * 0.12, c.1 + s * 0.55, s * 0.24, s * 0.3), 0.0, rgb(0x8a5a2b));
        p.dot((c.0, c.1 - s), s * 0.16, GOLD);
    }
    fn fireworks(&self, p: &Paint, q: R, t: f32) {
        const C: [u32; 7] = [0xffcf5a, 0xff5a6e, 0x5ad1ff, 0x7dff8a, 0xffffff, 0xff9f2e, 0xc77dff];
        for j in 0..=(t / 0.45) as u32 {
            let u = t - j as f32 * 0.45;
            if !(0.0..=1.6).contains(&u) { continue; }
            let mut seed = j.wrapping_mul(7919).wrapping_add(13).wrapping_mul(0x9E3779B1) | 1;
            let mut rnd = |a: f32, b: f32| { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; a + (b - a) * (seed as f32 / u32::MAX as f32) };
            let (cx, cy) = (q.x + q.w * rnd(0.1, 0.9), q.y + q.h * rnd(0.2, 0.6));
            let c = C[rnd(0.0, 6.99) as usize];
            let rr = q.w.min(q.h) * rnd(0.35, 0.55) * (1.0 - (-3.5 * u).exp());
            let k = 1.0 - (u - 0.7) / 0.9;
            for i in 0..34 { let (g, sp) = (i as f32 / 34.0 * 2.0 * PI + rnd(-0.1, 0.1), rnd(0.6, 1.0)); p.dot((cx + g.cos() * rr * sp, cy + g.sin() * rr * sp + 14.0 * u * u), 2.2, a(rgb(c), k)); }
        }
    }
    fn newyear_view(&self, p: &Paint, q: R, big: bool) {
        let (ny, t) = (self.ny.0, self.ny.1 as f32);
        let n = time::now();
        let year = if n.month == 12 { n.year + 1 } else { n.year }.to_string();
        let sec = t.ceil().max(0.0) as i32;
        if !big {
            self.tree(p, (q.x + 24.0, q.cy() + 1.0), 9.0);
            return self.t(p, r(q.x + 40.0, q.y, q.w - 52.0, q.h), &if ny == "count" { format!("0:{sec:02}") } else { year }, GOLD, 17.0, NUM, Center);
        }
        if ny == "party" {
            self.fireworks(p, q, t);
            let k = (t / 0.5).min(1.0);
            p.put_at(q.cx(), q.y + 58.0, 0.6 + 0.4 * (1.0 - (-6.0 * k).exp() * (10.0 * k).cos()), 0.0, || self.t(p, r(-150.0, -32.0, 300.0, 64.0), &year, GOLD, 46.0, NUM, Center));
            return self.t(p, r(q.x, q.y + 92.0, q.w, 28.0), &self.tr("С Новым годом!"), self.fg(), 17.0, SEMI, Center);
        }
        self.tree(p, (q.x + 40.0, q.y + 46.0), 15.0);
        self.t(p, r(q.x + 70.0, q.y + 26.0, 200.0, 20.0), &self.tr("До Нового года"), self.dim(), 13.0, SEMI, Left);
        self.t(p, r(q.x + 70.0, q.y + 48.0, 200.0, 22.0), &year, GOLD, 15.0, NUM, Left);
        let ten = sec <= 10;
        let k = if ten { 1.0 + 0.25 * (1.0 - (1.0 - (sec as f32 - t)) / 0.25).max(0.0) } else { 1.0 };
        p.put_at(q.right() - 80.0, q.y + 64.0, k, 0.0, || self.t(p, r(-80.0, -40.0, 160.0, 80.0), &if ten { sec.to_string() } else { format!("0:{sec:02}") }, self.fg(), if ten { 54.0 } else { 40.0 }, NUM, Center));
        let b = r(q.x + 24.0, q.bottom() - 26.0, q.w - 48.0, 5.0);
        p.round(b, 2.5, a(self.fg(), 0.15));
        p.round(r(b.x, b.y, b.w * (1.0 - t / 60.0).clamp(0.0, 1.0), 5.0), 2.5, GOLD);
    }

    // ---------- помощник ----------
    fn agent_view(&self, p: &Paint, q: R, big: bool) {
        let s = &self.agent;
        if s.who.is_empty() { return; }
        let st = match self.state_of("agent") { "" => "think", x => x };
        let (text, ms) = (agents::text(&self.words, st), (clock() * 1000.0) as u64);
        let loud = matches!(st, "ask" | "done" | "oops");
        let c = if loud { agents::color(s.who, st) } else { self.fg() };
        let time = s.started.filter(|_| agents::works(st) && !s.finished).map(|t| mmss(time::unix() - t)).unwrap_or_default();
        let detail = if s.detail == text || loud || st == "greet" { "" } else { &s.detail };
        if !big {
            agents::icon(p, s.who, st, (q.x + 26.0, q.cy() + 0.5), 14.0, ms);
            let w = q.w - 52.0 - if time.is_empty() { 16.0 } else { 52.0 };
            self.t(p, r(q.x + 48.0, q.y, w, q.h), if matches!(st, "read" | "edit" | "run") && !detail.is_empty() { detail } else { &text }, c, 13.0, SEMI, Left);
            if !time.is_empty() { self.t(p, r(q.right() - 64.0, q.y, 50.0, q.h), &time, self.dim(), 13.0, REG, Right); }
            return;
        }
        agents::sprite(p, q.x + 20.0, q.y + 42.0, 4.0, st, false, s.who, ms);
        let (x, w) = (q.x + 124.0, q.w - 144.0);
        self.t(p, r(x, q.y + 18.0, w, 18.0), agents::name(s.who), self.dim(), 12.0, UI, Left);
        if !time.is_empty() { self.t(p, r(x, q.y + 18.0, w, 18.0), &time, self.dim(), 13.0, REG, Right); }
        self.t(p, r(x, q.y + 38.0, w, 26.0), &text, c, 17.0, SEMI, Left);
        self.t(p, r(x, q.y + 66.0, w, 20.0), detail, self.dim(), 12.0, UI, Left);
    }

    // ---------- уведомления ----------
    fn toast_view(&mut self, p: &Paint, q: R, kind: &str) {
        let (fg, dim, blue, cy) = (self.fg(), self.dim(), self.blue, q.cy());
        if kind == "volume" {
            let (level, muted) = self.vol.unwrap_or((0.0, false));
            self.speaker(p, (q.x + 22.0, cy), if muted { 0.0 } else { level }, muted);
            let b = r(q.x + 46.0, cy - 3.0, q.w - 102.0, 6.0);
            self.buttons.push(("vol", r(b.x - 6.0, b.y - 12.0, b.w + 12.0, b.h + 24.0)));
            self.bars.push(("vol", b));
            p.round(b, 3.0, self.soft(46.0));
            if level > 0.0 && !muted { let d = r(b.x, b.y, (b.w * level).max(6.0), b.h); p.shade(d, 3.0, (d.x, 0.0), (d.right(), 0.0), &[(0.0, alpha([1.0; 4], 170.0)), (1.0, fg)]); }
            return self.t(p, r(q.right() - 52.0, q.y, 38.0, q.h), &if muted { "—".into() } else { format!("{}", (level * 100.0).round()) }, if muted { dim } else { fg }, 14.0, NUM, Right);
        }
        let Some(t) = &self.toast else { return };
        let row = |x: f32, w: f32, s: &str, c: Col, al: Al| self.t(p, r(x, q.y, w, q.h), s, c, 13.0, SEMI, al);
        match kind {
            "clip" => {
                if t.img.is_some() { self.art(p, r(q.x + 6.0, q.y + 6.0, 24.0, 24.0), 7.0, t.img.as_ref()); } else { self.clip_icon(p, (q.x + 20.0, cy)); }
                let x = q.x + 42.0;
                let head = if t.img.is_none() { self.tr("Скопировано") } else { self.trf("{} скопирован", &[&t.text]) + &self.tr("а") };
                let hw = self.wide(&head, 13.0, SEMI);
                row(x, hw + 3.0, &head, fg, Left);
                if t.img.is_none() && !t.text.is_empty() { self.t(p, r(x + hw + 10.0, q.y, q.right() - 16.0 - (x + hw + 10.0), q.h), &t.text, dim, 12.0, UI, Left); }
            }
            "caps" => {
                self.caps_icon(p, (q.x + 22.0, cy), self.caps);
                row(q.x + 44.0, 100.0, "Caps Lock", fg, Left);
                row(q.right() - 64.0, 50.0, &self.tr(if self.caps { "вкл" } else { "выкл" }), if self.caps { blue } else { dim }, Right);
            }
            "device" => { self.headphones(p, (q.x + 22.0, cy)); row(q.x + 44.0, q.w - 60.0, &(self.tr("Звук: ") + &t.name), fg, Left); }
            "weather" => {
                self.rain_icon(p, (q.x + 22.0, cy), &t.precip, t.event == "stop");
                let name = self.tr(match t.precip.as_str() { "snow" => "Снег", "storm" => "Гроза", _ => "Дождь" });
                let s = if t.event == "stop" { self.trf("{} закончится к {}", &[&name, &t.at]) } else if t.minutes <= 75.0 { self.trf("{} через {} мин", &[&name, &((t.minutes / 5.0).round_ties_even() * 5.0).max(5.0).to_string()]) } else { self.trf("{} около {}", &[&name, &t.at]) };
                let tw = if t.temp.is_some() { 46.0 } else { 0.0 };
                row(q.x + 44.0, q.w - 58.0 - tw, &s, fg, Left);
                if let Some(d) = t.temp { self.t(p, r(q.right() - 14.0 - tw, q.y, tw, q.h), &format!("{d:+}°"), dim, 13.0, NUM, Right); }
            }
            "layout" => {
                let b = r(q.x + 10.0, cy - 11.0, 42.0, 22.0);
                p.round(b, 8.0, self.soft(40.0));
                self.t(p, b, &t.code, fg, 13.0, NUM, Center);
                row(b.right() + 12.0, q.right() - b.right() - 24.0, &t.name, fg, Left);
            }
            "shot" => {
                let th = q.h - 20.0;
                let tw = t.img.as_ref().map_or(th, |i| (th * i.w as f32 / i.h.max(1) as f32).min(132.0));
                let b = r(q.x + 12.0, q.y + 10.0, tw, th);
                if let Some(i) = &t.img { self.art(p, b, 12.0, Some(i)); p.frame(r(b.x + 0.5, b.y + 0.5, b.w - 1.0, b.h - 1.0), 12.0, self.soft(60.0), 1.0); }
                let (x, w) = (b.right() + 14.0, q.right() - 30.0 - b.right());
                self.t(p, r(x, q.y + 14.0, w, 22.0), &self.tr("Снимок экрана"), fg, 14.0, SEMI, Left);
                self.t(p, r(x, q.y + 36.0, w, 18.0), &format!("{} × {}", t.size.0, t.size.1), dim, 12.0, NUM, Left);
                self.t(p, r(x, q.y + 54.0, w, 18.0), &self.tr("в буфере · нажми, чтобы открыть"), dim, 11.0, UI, Left);
            }
            "notif" => {
                let (col, c) = (rgb(t.color), (q.x + 36.0, cy));
                let disc = r(c.0 - 22.0, c.1 - 22.0, 44.0, 44.0);
                if let Some(i) = &t.img { p.cover(i, disc, 22.0); } else {
                    p.dot(c, 22.0, col);
                    self.t(p, disc, &t.title.chars().next().unwrap_or('?').to_uppercase().collect::<String>(), [1.0; 4], 17.0, NUM, Center);
                }
                p.dot((c.0 + 16.0, c.1 + 16.0), 6.0, col);
                p.circle((c.0 + 16.0, c.1 + 16.0), 6.0, [0.0, 0.0, 0.0, 140.0 / 255.0], 2.0);
                let x = q.x + 70.0;
                let aw = self.wide(&t.app, 11.0, UI) + 4.0;
                self.t(p, r(q.right() - 18.0 - aw, q.y + 13.0, aw, 18.0), &t.app, dim, 11.0, UI, Right);
                self.t(p, r(x, q.y + 13.0, q.right() - 24.0 - aw - x, 20.0), &t.title, fg, 13.0, SEMI, Left);
                self.t(p, r(x, q.y + 35.0, q.right() - 18.0 - x, 20.0), &t.text, dim, 12.0, UI, Left);
            }
            "island" => {
                p.dot((q.x + 22.0, cy), 4.5, GREEN);
                row(q.x + 38.0, q.w - 52.0, &self.tr("Остров включён"), fg, Left);
                self.t(p, r(q.x + 38.0, q.y, q.w - 54.0, q.h), &title(&self.hot), dim, 11.0, UI, Right);
            }
            _ => {}
        }
    }

    // ---------- звонок и микрофон ----------
    fn call_now(&mut self) -> Option<sense::Call> { if let Some(c) = self.call() { self.last_call = Some(c); } self.last_call.clone() }
    fn voice(&self, p: &Paint, x: f32, cy: f32, l: f32, c: Col, n: usize, h: f32) {
        let t = clock();
        for i in 0..n {
            let g = 3.0 + (h - 3.0) * l * (0.45 + 0.55 * (t * (7.0 + i as f32 * 1.7) + i as f32 * 1.1).sin().abs());
            p.round(r(x + i as f32 * 5.5, cy - g / 2.0, 3.0, g), 1.5, if l > 0.04 { c } else { a(c, 0.45) });
        }
    }
    fn call_view(&mut self, p: &Paint, q: R, big: bool) {
        let Some(call) = self.call_now() else { return };
        let c = rgb(call.color);
        self.levels = ((self.now.them * 2.2).min(1.0).max(self.levels.0 * 0.78), (self.now.me * 2.2).min(1.0).max(self.levels.1 * 0.78));
        let (them, me) = self.levels;
        let (text, long) = call_time(call.since);
        let bars = if self.dark { lighter(c, 1.3) } else { c };
        let (m, rad, k, grow) = if big { ((q.x + 50.0, q.cy()), 27.0, 1.7, (0.30, 7.0)) } else { ((q.x + 20.0, q.cy()), 11.0, 0.75, (0.35, 3.5)) };
        if me > 0.05 { p.dot(m, rad + grow.1 * me, a(c, grow.0 * me)); }
        p.dot(m, rad, c);
        self.phone(p, m, [1.0; 4], k, -135.0);
        if !big { self.t(p, r(q.x + 40.0, q.y, 90.0, q.h), &text, self.fg(), 15.0, NUM, Left); return self.voice(p, q.right() - 38.0, q.cy(), them, bars, 4, 14.0); }
        self.t(p, r(q.x + 96.0, q.y + 18.0, 170.0, 18.0), &self.trf("Звонок · {}", &[&call.app]), self.dim(), 12.0, UI, Left);
        self.t(p, r(q.x + 94.0, q.y + 36.0, 150.0, 46.0), &text, self.fg(), if text.len() <= 5 && !long { 34.0 } else { 28.0 }, NUM, Left);
        for (i, (s, l)) in [("ты", me), ("они", them)].into_iter().enumerate() {
            let y = q.y + 38.0 + i as f32 * 24.0;
            self.t(p, r(q.right() - 172.0, y - 8.0, 32.0, 16.0), &self.tr(s), self.dim(), 11.0, UI, Left);
            self.voice(p, q.right() - 138.0, y, l, bars, 5, 16.0);
        }
        let e = r(q.right() - 57.0, q.cy() - 19.0, 38.0, 38.0);
        self.buttons.push(("c_end", e));
        p.dot((e.cx(), e.cy()), 19.0, if self.hanging.is_some_and(|t| t.elapsed().as_secs() < 4) { a(HANGUP, 0.45) } else { HANGUP });
        self.phone(p, (e.cx(), e.cy()), [1.0; 4], 0.95, 0.0);
        if call.open.is_some() {
            let o = r(e.x - 42.0, q.cy() - 17.0, 34.0, 34.0);
            self.buttons.push(("c_open", o));
            let (x, y) = (o.cx(), o.cy());
            p.dot((x, y), 17.0, self.soft(34.0));
            for (u, v) in [((-4.5, 4.5), (4.5, -4.5)), ((-1.5, -4.5), (4.5, -4.5)), ((4.5, -4.5), (4.5, 1.5))] { p.line((x + u.0, y + u.1), (x + v.0, y + v.1), self.fg(), 2.0, false); }
        }
    }
    fn privacy_view(&self, p: &Paint, q: R) {
        let (cam, mic) = (&self.now.cam, &self.now.mic);
        let at = (q.x + 22.0, q.cy());
        if cam.is_empty() { self.mic(p, at, ORANGE); } else { self.cam(p, at, GREEN); }
        let what = self.tr(if cam.is_empty() { "Микрофон" } else if mic.is_empty() { "Камера" } else { "Камера и микрофон" });
        let who = if cam.is_empty() { mic } else { cam };
        self.t(p, r(q.x + 42.0, q.y, q.w - 60.0, q.h), &if who.is_empty() { what } else { format!("{what} · {}", who.join(", ")) }, self.fg(), 13.0, SEMI, Left);
    }
    fn privacy_dot(&self, p: &Paint, pill: R) {
        if !self.set.flag("privacy", true) || (self.now.mic.is_empty() && self.now.cam.is_empty()) { return; }
        if self.view.is_some_and(|v| matches!(v.kind, "privacy" | "call")) || matches!(self.primary().1, Some("privacy" | "call")) { return; }
        let c = (pill.x - 11.0, pill.cy().max(7.0));
        p.dot(c, 6.0, [0.0, 0.0, 0.0, 110.0 / 255.0]);
        p.dot(c, 4.0, if self.now.cam.is_empty() { ORANGE } else { GREEN });
    }

    // ---------- погода ----------
    fn wpill(&self, p: &Paint, q: R) {
        let Some(w) = &self.wx else { return };
        icons::weather(p, icons::weather_kind(w.code, w.day), (q.x + 7.0).round(), (q.cy() - 11.0).round(), 22.0);
        self.t(p, r(q.x + 30.0, q.y, q.w - 36.0, q.h), &format!("{:+}°", w.temp), self.fg(), 13.0, NUM, Center);
    }
    fn weather_view(&self, p: &Paint, q: R, big: bool) {
        let Some(w) = &self.wx else { return };
        let (kind, temp) = (icons::weather_kind(w.code, w.day), format!("{:+}°", w.temp));
        let icon = |k: &str, x: f32, y: f32, s: f32| icons::weather(p, k, x.round(), y.round(), s);
        if !big { icon(kind, q.x + 10.0, q.cy() - 12.0, 24.0); return self.t(p, r(q.x + 38.0, q.y, q.w - 48.0, q.h), &temp, self.fg(), 15.0, NUM, Center); }
        let (x0, top) = (q.x + 22.0, q.y + 14.0);
        icon(kind, x0, top + 2.0, 50.0);
        let tw = self.wide(&temp, 36.0, NUM);
        self.t(p, r(x0 + 60.0, top, tw + 4.0, 54.0), &temp, self.fg(), 36.0, NUM, Left);
        let tx = x0 + 74.0 + tw;
        let ww = q.right() - 22.0 - tx;
        self.t(p, r(tx, top + 6.0, ww, 20.0), &cap(&w.text), self.fg(), 13.0, SEMI, Left);
        let mut bits = vec![];
        if let (Some(h), Some(l)) = (w.hi, w.lo) { bits.push(format!("↑{h:+}° ↓{l:+}°")); }
        if let Some(f) = w.feels.filter(|f| *f != w.temp) { bits.push(self.trf("ощущается {}", &[&format!("{f:+}°")])); }
        self.t(p, r(tx, top + 28.0, ww, 18.0), if bits.is_empty() { w.city.clone() } else { bits.join(" · ") }.as_str(), self.dim(), 11.0, UI, Left);
        if !bits.is_empty() { self.t(p, r(tx, top + 44.0, ww, 16.0), &w.city, self.dim(), 11.0, UI, Left); }
        if w.hours.is_empty() { return; }
        let y = q.y + 82.0;
        let s = r(q.x + 14.0, y - 6.0, q.w - 28.0, q.bottom() - 6.0 - y);
        p.round(s, 18.0, self.soft(16.0));
        let step = s.w / w.hours.len() as f32;
        for (i, h) in w.hours.iter().enumerate() {
            let cx = s.x + step * (i as f32 + 0.5);
            let line = |dy: f32, hh: f32, s: &str, c: Col, n: f64, f: Font| self.t(p, r(cx - 30.0, y + dy, 60.0, hh), s, c, n, f, Center);
            line(0.0, 14.0, &h.t, self.dim(), 10.0, UI);
            icon(icons::weather_kind(h.code, h.day), cx - 11.0, y + 16.0, 22.0);
            line(40.0, 16.0, &format!("{:+}°", h.temp), self.fg(), 12.0, NUM);
            if h.pop > 0.0 { line(56.0, 12.0, &format!("{:.0}%", h.pop), rgb(0x5ab8ff), 9.0, UI); }
        }
    }

    // ---------- капля со вторым делом ----------
    fn mini(&mut self, p: &Paint, q: R, k: &str) {
        let c = (q.cx(), q.cy());
        match k {
            "clock" => {
                let s = hhmm(false);
                let mut n = 13.0;
                while n > 8.0 && self.wide(&s, n, NUM) > q.w - 10.0 { n -= 1.0; }
                self.t(p, q, &s, self.fg(), n, NUM, Center);
            }
            "call" => {
                let call = self.call_now();
                let wide = q.w > q.h + 8.0;
                let m = if wide { (q.x + q.h / 2.0, c.1) } else { c };
                p.dot(m, 11.0, call.as_ref().map(|c| rgb(c.color)).unwrap_or(GREEN));
                self.phone(p, m, [1.0; 4], 0.75, -135.0);
                if let (true, Some(call)) = (wide, call) { let (s, long) = call_time(call.since); self.t(p, r(m.0 + 14.0, q.y, q.right() - m.0 - 20.0, q.h), &s, self.fg(), if long { 12.0 } else { 13.0 }, NUM, Center); }
            }
            "newyear" => self.tree(p, (c.0, c.1 + 1.0), 8.0),
            "weather" => { let w = self.wx.as_ref().map(|w| (w.code, w.day)).unwrap_or((3, true)); icons::weather(p, icons::weather_kind(w.0, w.1), (c.0 - 11.0).round(), (c.1 - 11.0).round(), 22.0); }
            "music" => { let i = r(q.x + 5.0, q.y + 5.0, q.w - 10.0, q.h - 10.0); let img = self.cover.clone(); self.art(p, i, i.w / 2.0, img.as_ref()); }
            "timer" => { let (_, _, f, col) = self.timer_look(); self.ring(p, c, 10.5, 3.0, f, col); }
            "focus" => { let (_, _, f, col) = self.focus_look(); self.ring(p, c, 10.5, 3.0, f, col); }
            "privacy" => if self.now.cam.is_empty() { self.mic(p, (c.0, c.1 + 0.5), ORANGE); } else { self.cam(p, c, GREEN); },
            "agent" => agents::icon(p, self.agent.who, match self.state_of("agent") { "" => "think", s => s }, (c.0, c.1 + 1.0), 11.0, (clock() * 1000.0) as u64),
            _ => {}
        }
    }

    // ---------- значки ----------
    fn phone(&self, p: &Paint, c: (f32, f32), col: Col, k: f32, turn: f32) {
        p.put_at(c.0, c.1, k, turn, || {
            p.stroke_flat(&p.arc(r(-6.5, -6.5, 13.0, 13.0), 30.0, 120.0), col, 3.0);
            for s in [-1.0, 1.0] { p.put_at(s * 5.6, -3.4, 1.0, s * 60.0, || p.round(r(-2.6, -1.6, 5.2, 4.4), 1.6, col)); }
        });
    }
    fn mic(&self, p: &Paint, c: (f32, f32), col: Col) {
        p.round(r(c.0 - 3.2, c.1 - 8.0, 6.4, 11.0), 3.2, col);
        p.stroke(&p.arc(r(c.0 - 6.0, c.1 - 6.0, 12.0, 11.0), 200.0, 140.0), col, 1.7);
        p.line((c.0, c.1 + 5.0), (c.0, c.1 + 8.0), col, 1.7, false);
    }
    fn cam(&self, p: &Paint, c: (f32, f32), col: Col) {
        p.round(r(c.0 - 9.0, c.1 - 5.5, 12.0, 11.0), 3.0, col);
        p.poly(&[(c.0 + 4.0, c.1 - 1.5), (c.0 + 9.0, c.1 - 5.0), (c.0 + 9.0, c.1 + 5.0), (c.0 + 4.0, c.1 + 1.5)], col);
    }
    fn speaker(&self, p: &Paint, c: (f32, f32), level: f32, muted: bool) {
        let fg = self.fg();
        p.poly(&[(-8.0, -3.0), (-4.5, -3.0), (0.5, -7.5), (0.5, 7.5), (-4.5, 3.0), (-8.0, 3.0)].map(|(x, y)| (c.0 + x, c.1 + y)), fg);
        if muted { for d in [-3.5, 3.5] { p.line((c.0 + 4.0, c.1 + d), (c.0 + 11.0, c.1 - d), fg, 1.8, false); } return; }
        for (rad, min) in [(4.5, 0.02), (8.5, 0.5)] { if level > min { p.stroke(&p.arc(r(c.0 + 0.5 - rad, c.1 - rad, 2.0 * rad, 2.0 * rad), -50.0, 100.0), fg, 1.7); } }
    }
    fn clip_icon(&self, p: &Paint, c: (f32, f32)) {
        let b = self.blue;
        p.frame(r(c.0 - 6.5, c.1 - 7.0, 13.0, 15.0), 2.5, b, 1.7);
        let q = r(c.0 - 3.5, c.1 - 9.0, 7.0, 4.0);
        p.round(q, 1.5, b);
        p.frame(q, 1.5, b, 1.7);
        p.line((c.0 - 3.0, c.1 + 0.5), (c.0 - 0.5, c.1 + 3.0), b, 1.7, false);
        p.line((c.0 - 0.5, c.1 + 3.0), (c.0 + 3.5, c.1 - 2.0), b, 1.7, false);
    }
    fn caps_icon(&self, p: &Paint, c: (f32, f32), on: bool) {
        let col = if on { self.blue } else { self.fg() };
        let v = [(0.0, -8.0), (7.0, -1.0), (3.0, -1.0), (3.0, 3.0), (-3.0, 3.0), (-3.0, -1.0), (-7.0, -1.0)].map(|(x, y)| (c.0 + x, c.1 + y));
        let g = p.path(v[0], &[], &v[1..], true);
        if on { p.fill(&g, col); }
        p.stroke(&g, col, 1.7);
        p.line((c.0 - 3.0, c.1 + 7.0), (c.0 + 3.0, c.1 + 7.0), col, 1.7, false);
    }
    fn rain_icon(&self, p: &Paint, c: (f32, f32), kind: &str, clearing: bool) {
        let fg = self.fg();
        let dy = if clearing { 1.0 } else { -2.0 };
        if clearing { p.dot((c.0 + 5.0, c.1 - 5.0), 5.0, YELLOW); }
        p.dot((c.0 - 4.0, c.1 - 1.0 + dy), 5.0, fg);
        p.dot((c.0 + 2.5, c.1 - 3.5 + dy), 6.5, fg);
        p.round(r(c.0 - 9.5, c.1 - 1.0 + dy, 19.0, 6.5), 3.2, fg);
        if clearing { return; }
        let y = c.1 + 7.0;
        match kind {
            "storm" => p.poly(&[(1.0, 0.0), (-3.5, 4.5), (-0.5, 4.5), (-2.0, 8.5), (3.0, 2.8), (0.0, 2.8), (1.5, -2.5)].map(|(a, b)| (c.0 + a, y + b - 2.5)), YELLOW),
            "snow" => for (dx, dy) in [(-5.0, 1.0), (0.0, 3.0), (5.0, 1.0)] { p.dot((c.0 + dx, y + dy), 1.6, fg); },
            _ => for dx in [-5.0, 0.0, 5.0] { p.line((c.0 + dx + 1.0, y), (c.0 + dx - 0.5, y + 4.0), self.blue, 1.8, false); },
        }
    }
    fn headphones(&self, p: &Paint, c: (f32, f32)) {
        p.stroke(&p.arc(r(c.0 - 8.0, c.1 - 8.0, 16.0, 16.0), 0.0, 180.0), self.blue, 1.8);
        for x in [-9.0, 4.5] { p.round(r(c.0 + x, c.1 - 1.0, 4.5, 8.0), 2.0, self.blue); }
    }
}
