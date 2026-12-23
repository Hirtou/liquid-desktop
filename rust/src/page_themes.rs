//! Раздел «Темы»: список, сцена с островом и виджетами, свечение, снег, вход в редактор своей темы.
use crate::{app::*, kit::*, paint::*, skins::*, theme_editor::Editor, ui::*};
use std::collections::HashMap;
use windows::Win32::Graphics::Direct2D::ID2D1Geometry;

pub struct ThemesPage { sel: String, editor: Editor, open: bool, looks: HashMap<&'static str, Look>, no: u32 }

/// Залить фигуру градиентом своей темы: сам цвет × k.
pub fn fill_spec(p: &Paint, g: &ID2D1Geometry, q: R, c: &Grad, k: f32) {
    let st: Vec<(f32, Col)> = c.stops[..c.n.max(1)].iter().map(|s| (s.1, [s.0[0], s.0[1], s.0[2], s.0[3] * k])).collect();
    p.clip(Some(g), q, 1.0, None, || {
        if c.radial { let rad = (q.w.hypot(q.h) / 2.0).max(1.0); p.radial((q.cx(), q.cy()), rad, (q.cx(), q.cy()), rad, &st); return; }
        let (s, o) = c.angle.to_radians().sin_cos();
        let (dx, dy) = (s, -o);
        let half = ((q.w * dx).abs() + (q.h * dy).abs()) / 2.0;
        p.shade(q, 0.0, (q.cx() - dx * half, q.cy() - dy * half), (q.cx() + dx * half, q.cy() + dy * half), &st);
    });
}
/// Свечение вокруг карточки. spread — размах в точках.
pub fn glow(p: &Paint, q: R, rad: f32, l: &Look, spread: f32, strength: f32) {
    let (c, o) = l.glow();
    if o[0] == 0.0 { return; }
    let (reach, k) = (spread * o[1] * 1.8, (strength * o[2] / 0.55).min(1.0));
    let m = reach + 4.0;
    let out = p.join(&p.slab(r(q.x - m, q.y - m, q.w + 2.0 * m, q.h + 2.0 * m), 0.0), &p.slab(q, rad), true);
    let bounds = r(q.x - m, q.y - m, q.w + 2.0 * m, q.h + 2.0 * m);
    use windows::core::Interface;
    p.clip(Some(&out.cast().unwrap()), bounds, 1.0, None, || {
        const N: usize = 10;
        for i in 0..N { // слои от широкого к узкому: вместе — мягкий спад
            let t = 1.0 - i as f32 / N as f32;
            let w = 2.0 + 2.0 * reach * t;
            let a = k * 0.30 * (1.0 - t * 0.55);
            let g = p.slab(q, rad);
            let f = |c: [f32; 4], n: f32| [c[0], c[1], c[2], c[3] * a * n];
            match o[0] as u32 {
                2 => p.stroke_grad(&g, (q.x, q.y), (q.right(), q.y), &[(0.0, f(c[0], 1.0)), (1.0, f(c[1], 1.0))], w),
                4 => {
                    p.stroke_grad(&g, (q.x, q.y), (q.x, q.bottom()), &[(0.0, f(c[0], 1.0)), (0.5, f(c[0], 0.0)), (0.5, f(c[2], 0.0)), (1.0, f(c[2], 1.0))], w);
                    p.stroke_grad(&g, (q.x, q.y), (q.right(), q.y), &[(0.0, f(c[3], 1.0)), (0.35, f(c[3], 0.0)), (0.65, f(c[1], 0.0)), (1.0, f(c[1], 1.0))], w);
                }
                _ => p.stroke_grad(&g, (q.x, q.y), (q.x, q.bottom()), &[(0.0, f(c[0], 1.0)), (1.0, f(c[1], 1.0))], w),
            }
        }
    });
}
/// Обводка своей темы: кольцо, залитое градиентом (умеет и круговой).
pub fn rim_spec(p: &Paint, q: R, rad: f32, c: &Grad, w: f32) {
    use windows::core::Interface;
    let h = w / 2.0;
    let (a, b) = (r(q.x - h, q.y - h, q.w + w, q.h + w), r(q.x + h, q.y + h, q.w - w, q.h - w));
    let ring = p.join(&p.slab(a, rad + h), &p.slab(b, (rad - h).max(0.0)), true);
    fill_spec(p, &ring.cast().unwrap(), a, c, 1.0);
}
/// Стекло темы, нарисованное красками: для сцены и образцов.
pub fn paint_glass(p: &Paint, q: R, rad: f32, l: &Look, small: bool, light: bool) {
    let dark = !light && l.skin.dark;
    let g = p.slab(q, rad);
    if !small { glow(p, q, rad, l, 6.0, 0.8); }
    p.round(q, rad, if dark { alpha(rgb(0x12131a), 200.0) } else if light { alpha(rgb(0xeceef4), 190.0) } else { alpha(rgb(0x282c36), 150.0) });
    if let Some(c) = &l.custom { fill_spec(p, &g, q, &c.fill, FILL_MAX); }
    else { let (a, b) = l.tint(!light); if a[3] > 0.0 { let k = if a == b { 0.1 } else { 0.0 }; let f = |c: [f32; 4]| [c[0], c[1], c[2], (c[3] + k).min(1.0)]; p.shade(q, rad, (q.x, q.y), (q.right(), q.bottom()), &[(0.0, f(a)), (1.0, f(b))]); } }
    if !small { p.bevel(&g, q, (0.7 * q.h / 102.0).min(0.8)); }
    let has = l.has_glow();
    let w = if small { 1.2 } else if has { 1.8 } else { 1.0 };
    if let Some(c) = &l.custom { rim_spec(p, q, rad, &c.rim, w); }
    else {
        let (c, at, _) = l.rim(true);
        let k = if has { 1.6 } else { 1.0 };
        let st: Vec<(f32, Col)> = (0..4).map(|i| (at[i], [c[i][0], c[i][1], c[i][2], (c[i][3] * k).min(1.0)])).collect();
        p.stroke_grad(&g, (q.x, q.y), (q.x, q.bottom()), &st, w);
    }
    if let Some(c) = &l.skin.lights { if small { p.put_at(q.x, q.y, 0.35, 0.0, || crate::snow::lights(p, r(0.0, 0.0, q.w / 0.35, q.h / 0.35), rad / 0.35, c)); } else { crate::snow::lights(p, q, rad, c); } }
}
impl ThemesPage {
    pub fn new(app: &App) -> ThemesPage { ThemesPage { sel: app.st.str("app", "skin", "liquid"), editor: Editor::new(&app.st), open: false, looks: HashMap::new(), no: u32::MAX } }
    pub fn edit(&mut self) { (self.open, self.sel) = (true, "custom".into()); }
    fn apply(&mut self, u: &mut Ui, sid: &str) { let s = sid.to_string(); u.defer(move |a| if a.st.str("app", "skin", "liquid") != s { a.set_skin(&s); }); }
    pub fn paint(&mut self, u: &mut Ui, p: &Paint, app: &mut App, b: R) {
        if self.no != app.style_no {
            self.no = app.style_no;
            self.looks = SKINS.iter().map(|s| (s.id, Look::of(&app.st, s.id))).collect();
        }
        if self.editor.commit(app) { u.live = true; }
        self.looks.insert("custom", self.looks["liquid"].with(self.editor.spec));
        let cur = app.st.str("app", "skin", "liquid");
        let light = app.st.str("app", "theme", "auto") == "light";
        let c = three(u, p, b, if self.open { 0.0 } else { 350.0 });
        // ---------- список ----------
        let mut pick = None;
        u.scroll(p, id("skins"), r(c.list.x, c.list.y, c.list.w, c.list.h), |u, a| {
            let mut y = group(p, a.x, a.y, &app.st.tr("Темы оформления"));
            for (n, s) in SKINS.iter().enumerate() {
                let (t, sub, now) = (app.st.tr(s.name), app.st.tr(s.sub), app.st.tr("Сейчас"));
                let l = self.looks[s.id];
                let i = idn("skin", n);
                let z = row(u, p, i, a.x, y, a.w - 2.0, Row { now: self.sel == s.id, trail: if cur == s.id { &now } else { "" }, ..Row::new(&t, &sub) }, |p, q| {
                    p.shade(q, 7.0, (q.x, q.y), (q.right(), q.bottom()), &[(0.0, rgb(0x5a4bd0)), (0.55, rgb(0x2a8fbf)), (1.0, rgb(0xd0704a))]);
                    paint_glass(p, r(q.x + 4.0, q.y + 4.0, q.w - 8.0, q.h - 8.0), 4.5, &l, true, false);
                });
                u.hint(i, z, &format!("{t} — {sub}"));
                if z.click { pick = Some(s.id); }
                y += 54.0;
            }
            y
        });
        if let Some(s) = pick { if s != "custom" { self.open = false; } self.sel = s.into(); self.apply(u, s); }
        let m = c.mid;
        let apply = |u: &mut Ui, i: u64, x: f32, y: f32, on: bool| -> bool { // «Применить ко всем»
            let t = app.st.tr(if on { "Применена" } else { "Применить ко всем" });
            let w = (text_w(&app.st.tr("Применить ко всем"), Font::Ui, TEXT).max(text_w(&app.st.tr("Применена"), Font::Ui, TEXT)) + 48.0).ceil();
            let q = r(x - w, y, w, 44.0);
            if on { p.clip(None, q, 0.55, None, || Ui::glass_pill(p, q, false)); p.text(q, &t, p.dim, TEXT, Font::Ui, Al::Center); return false; }
            u.pill(p, i, q, &t, true).click
        };
        if self.open {
            let t = app.st.tr("Готово");
            if u.pill(p, id("done"), r(m.x, m.y, Ui::pill_w(&t), 36.0), &t, false).click { self.open = false; }
            if apply(u, id("apply-c"), m.right(), m.y, cur == "custom") { self.apply(u, "custom"); }
            let look = self.looks["custom"];
            let ed = &mut self.editor;
            u.scroll(p, id("editor"), r(m.x, m.y + 54.0, m.w + 6.0, m.h - 54.0), |u, q| ed.paint(u, p, app, r(q.x, q.y, q.w, 0.0), &look));
            return;
        }
        // ---------- сцена ----------
        let s = *SKINS.iter().find(|s| s.id == self.sel).unwrap_or(&SKINS[0]);
        let l = self.looks[s.id];
        let q = r(m.x, m.y, m.w, m.h - 14.0 - 60.0);
        stage(p, q);
        self.scene(p, app, q, &l, light);
        let y = q.bottom() + 14.0;
        let chip = if l.has_glow() { app.st.tr("Со свечением") } else { String::new() };
        let name = app.st.tr(SKINS.iter().find(|s| s.id == cur).unwrap_or(&SKINS[0]).name);
        head(p, m.x, y, m.w - 230.0, &app.st.tr(s.name), &chip, &app.st.trf("Сейчас: {}", &[&name]));
        if apply(u, id("apply"), m.right(), y + 6.0, cur == s.id) { self.apply(u, s.id); }
        // ---------- справа ----------
        u.scroll(p, id("t-opts"), c.opts, |u, q| {
            let (x, w) = (q.x, q.w);
            let mut y = options(u, p, id("about"), x, q.y, w, &app.st.tr("Тема оформления"), &app.st.tr("Меняет стекло, кромку и цвет кнопок сразу у всех виджетов и у острова. Liquid — как было до тем; «Авто» берёт цвет из обоев."), |_, q| q.y);
            y = options(u, p, id("glow"), x, y, w, &app.st.tr("Размер свечения"), "", |u, q| {
                if s.id == "custom" { return note(p, q.x, q.y, q.w, &app.st.tr("У своей темы — в редакторе")); }
                if !l.has_glow() {
                    let v: Vec<String> = SKINS.iter().filter(|s| s.id != "custom" && self.looks[s.id].has_glow()).chain(std::iter::once(&SKINS[11])).map(|s| app.st.tr(s.name)).collect();
                    return note(p, q.x, q.y, q.w, &app.st.trf("Есть у тем: {}", &[&v.join(", ")]));
                }
                let (n, done) = u.slider(p, id("glow-s"), r(q.x, q.y, q.w - 50.0, 20.0), l.glow_size, 0.0, 100.0);
                if let Some(n) = n {
                    let mut v = app.st.get("app", "glow_sizes").cloned().filter(|v| v.is_object()).unwrap_or_else(|| serde_json::json!({}));
                    v[s.id] = (n as i64).into();
                    app.st.set("app", "glow_sizes", v);
                    app.restyle();
                }
                if done || (n.is_some() && !u.down) { app.st.save(); }
                p.text(r(q.right() - 46.0, q.y, 46.0, 20.0), &format!("{}%", n.unwrap_or(l.glow_size) as i64), p.dim, TEXT, Font::Ui, Al::Right);
                note(p, q.x, q.y + 30.0, q.w, &app.st.tr("Меньше — тонкий ореол у самой кромки, больше — широкое яркое свечение"))
            });
            y = options(u, p, id("snow"), x, y, w, &app.st.tr("Снег"), "", |u, q| {
                let on = app.snow_parts();
                let mut y = q.y;
                let v = [("snow", on.fall, "Идёт снег", "Летит по ветру над обоями"), ("snow_caps", on.caps, "Сугробы на виджетах", "Махни мышью — и снег сметёт, потащи виджет — осыплется"), ("snow_ground", on.ground, "Снег внизу экрана", "Уходит, когда выезжает панель задач")];
                for (n, (key, is, name, about)) in v.iter().enumerate() {
                    let (s, end) = u.row(p, r(q.x, y, q.w, q.h), &app.st.tr(name), &app.st.tr(about), "", 52.0, 30.0);
                    if u.switch(p, idn("snow-s", n), s.x, s.y, *is, true) {
                        for (m, (k, was, ..)) in v.iter().enumerate() { app.st.set("app", k, (if m == n { !was } else { *was }).into()); }
                        let _ = key;
                        app.st.save();
                        app.restyle();
                    }
                    y = end;
                }
                if v.iter().any(|v| v.1) {
                    let was = app.snow_power();
                    p.text(r(q.x, y, q.w - 50.0, 20.0), &app.st.tr("Сила снегопада"), p.fg, TEXT, Font::Ui, Al::Left);
                    let (n, done) = u.slider(p, id("snow-pow"), r(q.x, y + 24.0, q.w, 20.0), was, crate::snow::POWER.0, crate::snow::POWER.1);
                    // у обычной силы ползунок чуть прилипает
                    let n = n.map(|n| if u.down && (n - 100.0).abs() < 6.0 { 100.0 } else { n });
                    if let Some(n) = n { app.st.set("app", "snow_power", (n as i64).into()); }
                    if done || (n.is_some() && !u.down) { app.st.save(); }
                    p.text(r(q.right() - 50.0, y, 50.0, 20.0), &format!("{}%", n.unwrap_or(was) as i64), p.dim, TEXT, Font::Ui, Al::Right);
                    y = note(p, q.x, y + 52.0, q.w, &app.st.tr("Больше снега — быстрее растут сугробы")) + 6.0;
                }
                note(p, q.x, y, q.w, &app.st.tr("С любой темой. В игре и под развёрнутым окном снег стоит"))
            });
            options(u, p, id("custom"), x, y, w, &app.st.tr("Кастомная тема"), &app.st.tr(SKINS[11].sub), |u, q| {
                let mw = (q.w - 24.0).min(250.0);
                crate::theme_editor::mini(p, app, r(q.x + (q.w - mw) / 2.0, q.y + 12.0, mw, 80.0), &self.looks["custom"], false);
                let t = app.st.tr("Открыть редактор");
                if u.pill(p, id("open-ed"), r(q.x, q.y + 114.0, q.w, 36.0), &t, false).click { self.open = true; self.sel = "custom".into(); }
                q.y + 160.0
            }) - 12.0
        });
    }
    fn scene(&self, p: &Paint, app: &App, q: R, l: &Look, light: bool) {
        let (bw, bh) = (440.0, 380.0);
        let s = 1.25f32.min((q.w - 60.0) / bw).min((q.h - 50.0) / bh);
        let (x0, y0) = (q.cx() - bw * s / 2.0, q.cy() - bh * s / 2.0);
        let ink = rgb(if light { 0x151517 } else { 0xf5f6fb });
        let dim = alpha(ink, if light { 150.0 } else { 185.0 });
        let track = if light { alpha(rgb(0x141828), 30.0) } else { white(40.0) };
        let (acc, acc2) = (solid(l.accent), solid(l.accent2));
        let at = |c: R, x: f32, y: f32, w: f32, h: f32| r(c.x + x * s, c.y + y * s, w * s, h * s);
        let i = r(q.cx() - 150.0 * s, y0, 300.0 * s, 44.0 * s);
        paint_glass(p, i, i.h / 2.0, l, false, light);
        p.round(at(i, 7.0, 7.0, 30.0, 30.0), 9.0 * s, rgb(0xb3263a));
        p.text(at(i, 47.0, 5.0, 180.0, 18.0), "Blinding Lights", ink, 13.0 * s, Font::Semi, Al::Left);
        p.text(at(i, 47.0, 22.0, 180.0, 16.0), "The Weeknd", dim, 11.0 * s, Font::Ui, Al::Left);
        for (n, h) in [10.0, 18.0, 13.0, 7.0].into_iter().enumerate() { p.round(r(i.right() - (16.0 + (3 - n) as f32 * 6.0) * s, i.cy() - h * s / 2.0, 3.0 * s, h * s), 1.5 * s, acc2); }
        let top = y0 + 88.0 * s;
        let c = r(x0, top, 280.0 * s, 136.0 * s);
        paint_glass(p, c, 26.0 * s, l, false, light);
        p.text(at(c, 22.0, 22.0, 240.0, 64.0), "14:27", ink, 56.0 * s, Font::Num, Al::Left);
        p.text(at(c, 24.0, 88.0, 240.0, 22.0), &app.st.tr("понедельник"), dim, 14.0 * s, Font::Ui, Al::Left);
        let c = r(x0 + 300.0 * s, top, 136.0 * s, 136.0 * s);
        paint_glass(p, c, 26.0 * s, l, false, light);
        let (o, rad) = ((c.cx(), c.cy()), 38.0 * s);
        p.circle(o, rad, track, 8.0 * s);
        p.ring(o, rad, 0.625, acc, acc2, 8.0 * s);
        p.text(r(o.0 - rad, o.1 - 18.0 * s, 2.0 * rad, 26.0 * s), "5/8", ink, 24.0 * s, Font::Num, Al::Center);
        p.text(r(o.0 - rad, o.1 + 8.0 * s, 2.0 * rad, 16.0 * s), &app.st.tr("стаканов"), dim, 11.0 * s, Font::Ui, Al::Center);
        let c = r(x0 + 160.0 * s, top + 156.0 * s, 280.0 * s, 136.0 * s);
        paint_glass(p, c, 26.0 * s, l, false, light);
        let v = at(c, 16.0, 17.0, 102.0, 102.0);
        p.round(v, 16.0 * s, rgb(0xb3263a));
        p.circle((v.cx(), v.y + 45.0 * s), 29.0 * s, alpha(rgb(0xffd678), 230.0), 2.0 * s);
        p.text(at(c, 132.0, 16.0, 132.0, 22.0), "Blinding Lights", ink, 15.0 * s, Font::Semi, Al::Left);
        p.text(at(c, 132.0, 38.0, 132.0, 18.0), "The Weeknd", dim, 12.0 * s, Font::Ui, Al::Left);
        let b = at(c, 132.0, 98.0, 132.0, 4.0);
        p.round(b, 2.0 * s, track);
        p.shade(r(b.x, b.y, b.w * 0.51, b.h), 2.0 * s, (b.x, b.y), (b.right(), b.y), &[(0.0, acc), (1.0, acc2)]);
        let t = at(c, 132.0, 107.0, 132.0, 16.0);
        p.text(t, "1:42", dim, 11.0 * s, Font::Num, Al::Left);
        p.text(t, "3:20", dim, 11.0 * s, Font::Num, Al::Right);
    }
}
