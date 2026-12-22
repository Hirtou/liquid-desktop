//! Раздел «Моды»: встроенные (желе и игры) и каталог из репозитория автора.
use crate::{app::*, bg::Slot, config::Store, icons, kit::*, net, paint::*, ui::*};
use serde_json::Value;

const INDEX: &str = "https://raw.githubusercontent.com/Hirtou/liquid-desktop/main/mods/index.json";
pub struct Mod { pub id: &'static str, pub key: &'static str, name: [&'static str; 2], ver: &'static str, author: &'static str, desc: [&'static str; 4] } // подписи: ru, en, uk, es
pub const BUILTIN: [Mod; 3] = [
    Mod { id: "jelly", key: "", name: ["Желе", "Jelly"], ver: "", author: "velzevul02", desc: ["Виджеты пружинят, как желе: тянутся к курсору, проминаются от нажатия и колышутся, когда их тащишь", "Widgets wobble like jelly: they reach for the cursor, squish when pressed and jiggle when dragged", "", ""] },
    Mod { id: "block_blast", key: "mod_block_blast", name: ["Блокбаст", "Block Blast"], ver: "1.0.2", author: "velzevul02", desc: ["Головоломка: ставь фигуры и взрывай линии", "Puzzle: place pieces and blast lines", "", ""] },
    Mod { id: "flappy_bird", key: "mod_flappy_bird", name: ["Flappy Bird", "Aleteo"], ver: "2.0.0", author: "Sleza", desc: ["Прыгающая птичка: 5 миров, препятствия, скины, звук и бонусы", "Flappy bird game: 5 worlds, obstacles, skins, sound and power-ups", "Пташка, що стрибає: 5 світів, перешкоди, скіни, звук і бонуси", "Pajarito que salta: 5 mundos, obstáculos, skins, sonido y poderes"] },
];
impl Mod {
    pub fn name(&self, st: &Store) -> &'static str { self.name[!matches!(st.lang(), "ru" | "uk") as usize] }
    pub fn desc(&self, st: &Store) -> &'static str { let n = match st.lang() { "ru" => 0, "en" => 1, "uk" => 2, _ => 3 }; let d = self.desc[n]; if d.is_empty() { self.desc[if n == 2 { 0 } else { 1 }] } else { d } }
    pub fn on(&self, st: &Store) -> bool { if self.id == "jelly" { st.flag("app", "jelly", true) } else { st.get("mods", "enabled").and_then(|v| v.as_array()).is_some_and(|v| v.iter().any(|m| m == self.id)) } }
    fn set(&self, app: &mut App, on: bool) {
        if self.id == "jelly" { app.st.set("app", "jelly", on.into()); app.st.save(); return; }
        let mut v: Vec<Value> = app.st.get("mods", "enabled").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        v.retain(|m| m != self.id);
        if on { v.push(self.id.into()); }
        app.st.set("mods", "enabled", v.into());
        app.st.save();
        let was = app.st.flag(self.key, "visible", false);
        match app.find(self.key) { Some(i) if !on => { app.hide(i); app.st.set(self.key, "visible", was.into()); app.st.save(); } None if on && was => app.toggle(self.key), _ => {} } // включат снова — вернётся на место
    }
}
/// Виджет-игра доступен, только пока его мод включён.
pub fn enabled(st: &Store, key: &str) -> bool { BUILTIN.iter().find(|m| m.key == key).is_none_or(|m| m.on(st)) }

pub struct ModsPage { sel: usize, slot: Slot<Result<Vec<(String, String, String)>, String>>, online: Option<Vec<(String, String, String)>>, status: String, asked: bool, pub live: Stage }
impl ModsPage {
    pub fn new() -> ModsPage { ModsPage { sel: 0, slot: Slot::default(), online: None, status: String::new(), asked: false, live: Stage::default() } }
    pub fn prepare(&mut self, app: &mut App, k: f32, dark: bool) { let key = BUILTIN[self.sel].key; if !key.is_empty() { self.live.prepare(app, key, 600.0, 440.0, 1.0, k, dark); } }
    pub fn dropped(&mut self, _files: Vec<String>, _app: &mut App) {}
    fn ask(&mut self) {
        self.slot.run(|| net::json(INDEX, 20).map(|v| v["mods"].as_array().map(|a| a.iter().filter_map(|m| {
            let s = |k: &str| m[k].as_str().map(String::from);
            Some((s("name")?, s("version")?, s("author")?)).filter(|_| !BUILTIN.iter().any(|b| m["id"] == b.id))
        }).collect()).unwrap_or_default()));
    }
    pub fn paint(&mut self, u: &mut Ui, p: &Paint, app: &mut App, b: R) {
        if !self.asked && !app.st.read_only { self.asked = true; self.ask(); }
        match self.slot.take() { Some(Ok(v)) => { self.online = Some(v); self.status = app.st.tr("Список свежий"); } Some(Err(e)) if e == "404" => self.online = Some(vec![]), Some(Err(e)) => self.status = app.st.trf("нет связи ({})", &[&e]), None => {} }
        let c = three(u, p, b, 350.0);
        let l = c.list;
        u.scroll(p, id("mods"), l, |u, a| {
            let mut y = group(p, a.x, a.y, &app.st.tr("Каталог"));
            match &self.online {
                Some(v) if !v.is_empty() => for (n, m) in v.iter().enumerate() { row(u, p, idn("mc", n), a.x, y, a.w - 2.0, Row::new(&m.0, &format!("{} · {}", m.1, m.2)), |p, q| icons::tile(p, "mod", q.x, q.y, 22.0)); u.plain.push(idn("mc", n)); y += 54.0; },
                v => { p.text(r(a.x + 12.0, y, 240.0, 20.0), &app.st.tr(if v.is_some() { "Пока пусто." } else { "Загружаю…" }), p.dim, 13.0, Font::Ui, Al::Left); y += 28.0; }
            }
            y = group(p, a.x, y, &app.st.tr("Встроенные моды"));
            for (n, m) in BUILTIN.iter().enumerate() {
                let sub = if m.ver.is_empty() { format!("{} · {}", app.st.tr("мод"), m.author) } else { format!("{} · {}", m.ver, m.author) };
                let z = row(u, p, idn("mb", n), a.x, y, a.w - 2.0, Row { now: self.sel == n, on: m.on(&app.st), ..Row::new(m.name(&app.st), &sub) }, |p, q| icon(p, m, &app.st, q));
                u.hint(idn("mb", n), z, m.desc(&app.st));
                if z.click { self.sel = n; }
                y += 54.0;
            }
            y
        });
        let m = &BUILTIN[self.sel];
        let d = c.mid;
        let desc = m.desc(&app.st);
        let dh = layout(desc, Font::Ui, 13.0, d.w, true, false).h;
        let bottom = 38.0 + dh + 12.0 + 62.0 + 10.0 + 34.0;
        let q = r(d.x, d.y, d.w, d.h - bottom - 12.0);
        if m.key.is_empty() || self.live.wh().is_none() { stage(p, q); badge(p, q.x + 16.0, q.y + 14.0, &app.st.tr("Превью")); scene(p, m, app, q); }
        else { stage(p, q); let k = (q.w / 600.0).min(q.h / 440.0).min(1.0); self.live.paint(u, p, r(q.cx() - 300.0 * k, q.cy() - 220.0 * k, 600.0 * k, 440.0 * k), 18.0); }
        let mut y = head(p, d.x, q.bottom() + 12.0, d.w, m.name(&app.st), &app.st.tr("Встроен"), desc) + 12.0;
        // плитки
        let mut x = d.x;
        let green = rgb(if p.dark { 0x5fd394 } else { 0x1f9a55 });
        for (v, t) in [(m.ver, "Версия"), (m.author, "Автор")] {
            if v.is_empty() { continue; }
            let w = (text_w(v, Font::Semi, 18.0) + 30.0).max(130.0).ceil();
            tile(p, r(x, y, w, 62.0), 20.0, false, 0.8);
            p.text(r(x + 14.0, y + 9.0, w - 20.0, 25.0), v, p.fg, 18.0, Font::Semi, Al::Left);
            p.text(r(x + 14.0, y + 35.0, w - 20.0, 16.0), &app.st.tr(t), p.dim, 12.0, Font::Ui, Al::Left);
            x += w + 10.0;
        }
        let q = r(x, y, d.right() - x, 62.0);
        tile(p, q, 20.0, false, 0.8);
        shield(p, r(q.x + 14.0, q.y + 20.0, 22.0, 22.0), green);
        p.text(r(q.x + 46.0, q.y + 13.0, q.w - 60.0, 19.0), &app.st.tr("Встроен"), p.fg, 14.0, Font::Ui, Al::Left);
        p.crop(r(q.x, q.y, q.w - 8.0, 60.0), || { p.block(r(q.x + 46.0, q.y + 33.0, q.w - 60.0, 26.0), &app.st.tr("Встроен в Liquid Desktop — включается сразу, без перезапуска"), p.dim, 12.0, Font::Ui, Al::Left, false); });
        y += 72.0;
        if m.id == "jelly" {
            let now = (app.st.str("app", "jelly_engine", "mesh") != "affine") as usize;
            let q = r(d.x, y + 1.0, 130.0, 32.0);
            if let Some(n) = u.seg(p, id("jelly-v"), q.x, q.y, q.w, &["0.1".into(), "0.2".into()], now, true) { app.st.set("app", "jelly_engine", ["affine", "mesh"][n].into()); app.st.save(); }
            if q.has(u.m) { u.hint(id("jelly-v"), Zone { hot: true, ..Default::default() }, &app.st.tr("Версия желе.\n0.1 — обновление автора: вся карточка мягко тянется и перекашивается; в 2–3 раза легче и плавнее.\n0.2 — край выпирает бугром прямо к курсору; заметнее, но тяжелее для процессора.")); }
        }
        let on = m.on(&app.st);
        let t = app.st.tr(if on { "Включён" } else { "Выключен" });
        p.text(r(d.right() - 272.0, y, 210.0, 34.0), &t, p.dim, 13.0, Font::Ui, Al::Right);
        if u.switch(p, id("mod-on"), d.right() - 52.0, y + 2.0, on, true) { let n = self.sel; u.defer(move |a| BUILTIN[n].set(a, !on)); }
        // ---------- справа ----------
        let o = c.opts;
        options(u, p, id("mcat"), o.x, o.y, o.w - 6.0, &app.st.tr("Каталог модов"), "", |u, q| {
            let mut y = q.y;
            if !self.status.is_empty() { y = note(p, q.x, y, q.w, &self.status); }
            let i = id("m-refresh");
            let b = r(q.x, y, q.w, 52.0);
            tile(p, b, 14.0, b.has(u.m), 0.0);
            let z = row(u, p, i, q.x, y, q.w, Row::new(&app.st.tr("Проверить моды"), &app.st.tr("Свежий список с GitHub")), refresh_icon);
            u.hint(i, z, &app.st.tr("Загрузить свежий список модов с GitHub Liquid Desktop"));
            if z.click { self.status = app.st.tr("Загружаю…"); self.ask(); }
            note(p, q.x, y + 62.0, q.w, &app.st.tr("Моды сообщества написаны на Python — в этой версии работают только встроенные, их переписали вместе с программой."))
        });
        let s = app.st.tr("Дополнения от сообщества. Каждый мод проверил автор Liquid Desktop, скачивается он только с GitHub проекта, и каждый файл сверяется с проверенным. Свой мод или идею — присылай автору.");
        let h = layout(&s, Font::Ui, 12.0, o.w - 64.0, true, false).h;
        let q = r(o.x, o.bottom() - h - 26.0, o.w - 6.0, h + 24.0);
        panel(p, q, false);
        shield(p, r(q.x + 14.0, q.y + 12.0, 20.0, 20.0), green);
        note(p, q.x + 44.0, q.y + 12.0, q.w - 58.0, &s);
    }
}
pub fn icon(p: &Paint, m: &Mod, st: &Store, q: R) {
    let (a, b) = match m.id { "block_blast" => (0x6fd0ff, 0x6438e0), "flappy_bird" => (0x69b7f5, 0x7a3cf0), _ => (0xff7ad9, 0x8b5cff) };
    p.shade(q, q.w * 0.26, (q.x, q.y), (q.x, q.bottom()), &[(0.0, rgb(a)), (1.0, rgb(b))]);
    p.text(q, &m.name(st).chars().take(1).collect::<String>(), [1.0; 4], q.w * 0.55, Font::Semi, Al::Center);
}
fn shield(p: &Paint, q: R, c: Col) {
    let s = q.w / 24.0;
    let a = |x: f32, y: f32| (q.x + x * s, q.y + y * s);
    p.stroke(&p.path(a(12.0, 21.0), &[[a(8.0, 19.0), a(5.0, 15.5), a(5.0, 11.0)]], &[a(5.0, 6.0), a(12.0, 3.0), a(19.0, 6.0), a(19.0, 11.0)], false), c, 1.8 * s);
    p.stroke(&p.path(a(19.0, 11.0), &[[a(19.0, 15.5), a(16.0, 19.0), a(12.0, 21.0)]], &[], false), c, 1.8 * s);
    p.lines(&[a(9.0, 12.0), a(11.0, 14.0), a(15.0, 10.0)], c, 1.8 * s);
}
fn refresh_icon(p: &Paint, q: R) {
    let s = q.w / 24.0;
    let c = bright(p, 1.5);
    p.stroke(&p.arc(r(q.x + 4.0 * s, q.y + 4.0 * s, 16.0 * s, 16.0 * s), 45.0, 290.0), c, 1.7 * s);
    p.lines(&[(q.x + 20.0 * s, q.y + 4.0 * s), (q.x + 20.0 * s, q.y + 9.0 * s), (q.x + 15.0 * s, q.y + 9.0 * s)], c, 1.7 * s);
}
fn scene(p: &Paint, m: &Mod, app: &App, q: R) {
    let c0 = (q.cx(), q.cy());
    match m.id {
        "block_blast" => {
            const MAP: [&str; 8] = ["........", "..yy....", "..y...rr", "bb....rr", "b..gg...", "b..gg.cc", "pp....cc", "ppp.yyyy"];
            let col = |k: char| match k { 'r' => 0xe5484d, 'b' => 0x2f6bff, 'y' => 0xf5c84c, 'g' => 0x34c76f, 'p' => 0x9b6bff, _ => 0x36c6ff };
            let cell = ((q.h - 96.0) / 8.0 - 3.0).clamp(14.0, 28.0);
            let bw = 8.0 * cell + 37.0;
            let c = r(c0.0 - (bw + 148.0) / 2.0, c0.1 + 8.0 - (bw + 36.0) / 2.0, bw + 148.0, bw + 36.0);
            glass_card(p, c, 30.0);
            let b = r(c.x + 18.0, c.y + 18.0, bw, bw);
            p.round(b, 16.0, if p.dark { alpha(rgb(0x0a0c18), 140.0) } else { alpha(rgb(0x1e223c), 40.0) });
            let block = |x: f32, y: f32, s: f32, k: u32| { p.round(r(x, y, s, s), s * 0.22, rgb(k)); p.round(r(x + 2.0, y + 1.5, s - 4.0, 2.5), 1.0, white(70.0)); };
            for (j, l) in MAP.iter().enumerate() { for (i, k) in l.chars().enumerate() {
                let (x, y) = (b.x + 8.0 + i as f32 * (cell + 3.0), b.y + 8.0 + j as f32 * (cell + 3.0));
                if k == '.' { p.round(r(x, y, cell, cell), cell * 0.22, if p.dark { white(16.0) } else { [0.0, 0.0, 0.0, 14.0 / 255.0] }); } else { block(x, y, cell, col(k)); }
            } }
            let (s, mut y) = (cell * 0.55, b.y + 10.0);
            for (v, k) in [(&["xxx", ".x."][..], 0x9b6bff), (&["xx", "xx"], 0x34c76f), (&["xxxx"], 0x36c6ff)] {
                for (j, l) in v.iter().enumerate() { for (i, _) in l.chars().enumerate().filter(|c| c.1 == 'x') { block(b.right() + 22.0 + i as f32 * (s + 2.0), y + j as f32 * (s + 2.0), s, k); } }
                y += v.len() as f32 * (s + 2.0) + cell * 0.9;
            }
        }
        "flappy_bird" => {
            let h = 250f32.min(q.h - 70.0);
            let c = r(c0.0 - 210.0, c0.1 + 8.0 - h / 2.0, 420.0, h);
            glass_card(p, c, 30.0);
            let s = r(c.x + 14.0, c.y + 14.0, 392.0, h - 28.0);
            p.clip_round(s, 18.0, || {
                p.shade(s, 0.0, (s.x, s.y), (s.x, s.bottom()), &[(0.0, rgb(0x4aa3e8)), (1.0, rgb(0x9fd8ff))]);
                for (x, y, k) in [(0.2, 0.25, 16.0), (0.27, 0.22, 20.0), (0.7, 0.18, 14.0), (0.76, 0.2, 18.0)] { p.oval((s.x + s.w * x, s.y + s.h * y), k, k * 0.7, white(150.0)); }
                let g = s.bottom() - 22.0;
                p.round(r(s.x, g, s.w, 22.0), 0.0, rgb(0x7ccf5a));
                for (x, y) in [(0.55, 0.42), (0.85, 0.6)] {
                    let (x, y, k) = (s.x + s.w * x, s.y + s.h * y, rgb(0x4fbf5a));
                    p.round(r(x, s.y, 34.0, y - 38.0 - s.y), 0.0, k);
                    p.round(r(x, y + 38.0, 34.0, g - y - 38.0), 0.0, k);
                    for y in [y - 50.0, y + 38.0] { p.round(r(x - 4.0, y, 42.0, 12.0), 0.0, darker(k, 1.15)); }
                }
                let b = (s.x + s.w * 0.28, s.y + s.h * 0.5);
                p.oval(b, 17.0, 13.0, rgb(0xf5c84c));
                p.poly(&[(b.0 + 13.0, b.1 - 2.0), (b.0 + 25.0, b.1 + 2.0), (b.0 + 13.0, b.1 + 6.0)], rgb(0xf08a3c));
                p.dot((b.0 + 7.0, b.1 - 5.0), 5.0, [1.0; 4]);
                p.dot((b.0 + 8.5, b.1 - 5.0), 2.2, rgb(0x222222));
                p.oval((b.0 - 6.0, b.1 + 3.0), 7.0, 4.0, white(170.0));
            });
        }
        _ => {
            let c = r(c0.0 - 145.0, c0.1 + 8.0 - 85.0, 230.0, 170.0);
            let (rad, k, x, cy) = (28.0, 22.0, c.right(), c.cy());
            let g = p.path((c.x + rad, c.y), &[], &[], false);
            let _ = g;
            // правый край выпирает к курсору
            let qd = |a: (f32, f32), m: (f32, f32), b: (f32, f32)| [(a.0 + (m.0 - a.0) * 2.0 / 3.0, a.1 + (m.1 - a.1) * 2.0 / 3.0), (b.0 + (m.0 - b.0) * 2.0 / 3.0, b.1 + (m.1 - b.1) * 2.0 / 3.0), b];
            let ln = |a: (f32, f32), b: (f32, f32)| [a, b, b];
            let v = [ln((c.x + rad, c.y), (x - rad, c.y)), [(x + k * 0.35, c.y), (x + k, cy - 50.0), (x + k, cy)], [(x + k, cy + 50.0), (x + k * 0.35, c.bottom()), (x - rad, c.bottom())], ln((x - rad, c.bottom()), (c.x + rad, c.bottom())),
                qd((c.x + rad, c.bottom()), (c.x, c.bottom()), (c.x, c.bottom() - rad)), ln((c.x, c.bottom() - rad), (c.x, c.y + rad)), qd((c.x, c.y + rad), (c.x, c.y), (c.x + rad, c.y))];
            let g = p.path((c.x + rad, c.y), &v, &[], true);
            use windows::core::Interface;
            p.fill(&g, if p.dark { alpha(rgb(0x1c1e28), 175.0) } else { alpha(rgb(0xfafafc), 170.0) });
            p.bevel(&g.cast().unwrap(), c, 0.8);
            p.stroke(&g, white(if p.dark { 60.0 } else { 170.0 }), 1.0);
            for (i, o) in [12.0, 22.0].into_iter().enumerate() { let i = i as f32; p.stroke(&p.arc(r(x + k * 0.75 + o - 20.0, cy - 22.0 - i * 6.0, 20.0, 44.0 + i * 12.0), -50.0, 100.0), white(if p.dark { 70.0 } else { 120.0 }), 2.0); }
            let t = (x + k + 54.0, cy - 4.0);
            let a: Vec<_> = [(0.0, 0.0), (0.0, 22.0), (6.0, 17.0), (10.0, 26.0), (14.0, 24.0), (10.0, 16.0), (17.0, 16.0)].iter().map(|d| (t.0 + d.0, t.1 + d.1)).collect();
            p.poly(&a, [1.0; 4]);
            p.stroke(&p.path(a[0], &[], &a[1..], true), [0.0, 0.0, 0.0, 160.0 / 255.0], 1.2);
            icon(p, m, &app.st, r(c.cx() - 32.0, c.cy() - 32.0, 64.0, 64.0));
        }
    }
}
