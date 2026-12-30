//! Каталог: окно программы. Слева список, посередине живой виджет, справа его настройки; остальные разделы — в page_*.rs.
use crate::{app::*, autostart, kit::*, page_island::IslandPage, page_keys::KeysPage, page_mods::ModsPage, page_themes::ThemesPage, page_weather::WeatherPage, paint::*, pane::*, report, icons, ui::*, update, widgets::*, win::{self, Menu}};
use std::cell::Cell;
use std::time::Duration;

const GROUPS: [(&str, &[&str]); 6] = [
    ("Время", &["meteoclock", "analog", "clock", "worldclock", "calendar", "progress", "countdown", "timer", "stopwatch", "sun", "moon"]),
    ("Музыка", &["player", "lyrics", "visualizer", "volume"]),
    ("Погода", &["weather", "air"]),
    ("Система", &["system", "processes", "network", "gpu", "ping", "battery", "claude", "clipboard", "calc", "currency", "quick", "tools"]),
    ("Дела и здоровье", &["water", "habits", "todo", "notes", "focus", "breathe", "dice"]),
    ("Фото и папки", &["photo", "gif", "folder"]),
];
/// Порядок виджетов «как задумано» — для строки «Сейчас на рабочем столе».
const ORDER: &[&str] = &["claude", "player", "lyrics", "visualizer", "meteoclock", "analog", "clock", "worldclock", "weather", "air", "sun", "calendar", "progress", "countdown", "timer", "stopwatch", "water", "habits", "todo",
    "notes", "clipboard", "calc", "system", "processes", "network", "gpu", "ping", "battery", "volume", "currency", "photo", "gif", "folder", "focus", "breathe", "dice", "moon", "quick", "tools"];
const SECTIONS: [(&str, &str, &str); 6] = [
    ("widgets", "Виджеты", "Liquid Acrylic · виджет таскается мышью, правый клик по нему — меню"),
    ("island", "Остров", "Динамический остров вверху экрана: вид, стекло и что на нём показывать"),
    ("weather", "Погода", "Место и сайт погоды — для виджетов погоды и пилюли острова"),
    ("themes", "Темы", "Цвет стекла и кнопок — у всех виджетов и острова сразу"),
    ("mods", "Моды", "Дополнения от сообщества, проверенные автором Liquid Desktop"),
    ("settings", "Настройки", "Запуск, рабочий стол и стекло — для всех виджетов сразу"),
];
pub const LANGS: [(&str, &str); 4] = [("ru", "Русский"), ("en", "English"), ("uk", "Українська"), ("es", "Español")];
const RESTORE: &str = "Виджеты съехали, пропали или зависли (например, после игры) — вернуть их\nна свои места, показать и перерисовать стекло. Ничего не сбрасывается.";
thread_local! { static GO: Cell<Option<usize>> = const { Cell::new(None) }; static TOLD: Cell<bool> = const { Cell::new(false) }; }

pub fn open(app: &mut App, section: Option<&str>) {
    if let Some(n) = section.and_then(|s| SECTIONS.iter().position(|x| x.0 == s)) { GO.set(Some(n)); }
    if let Some(p) = app.panes.iter_mut().find(|p| p.name == "catalog") { p.dirty = true; win::front(p.hwnd); return; }
    let n = |k: &str| app.st.num("catalog", k);
    let size = (n("w").unwrap_or(1411.0).max(1180.0) as f32, n("h").unwrap_or(880.0).max(720.0) as f32);
    let at = match (n("x"), n("y")) {
        (Some(x), Some(y)) if app.mons.iter().any(|m| (x as i32 + 60) < m.work.right && x as i32 + size.0 as i32 - 60 > m.work.left && y as i32 >= m.work.top - 8 && (y as i32) < m.work.bottom - 60) => Some((x as i32, y as i32)),
        _ => None,
    };
    let c = Catalog::new(app);
    app.open_pane(Box::new(c), Kind::Window, size, (1180.0, 720.0), at);
}
pub fn answer(_app: &mut App, _id: u32, _text: String) {}

pub struct Catalog {
    at: usize, from: i32, pick: String, search: String, set_pick: usize, sample: Stage, stage: Stage,
    island: IslandPage, weather: WeatherPage, themes: ThemesPage, mods: ModsPage, keys: KeysPage, hwnd: windows::Win32::Foundation::HWND, k: f32,
}
impl Catalog {
    pub fn new(app: &App) -> Catalog {
        let pick = app.st.str("app", "catalog_pick", "claude");
        let pick = if ORDER.contains(&pick.as_str()) || (pick.starts_with("mod_") && crate::page_mods::enabled(&app.st, &pick)) { pick } else { "claude".into() };
        Catalog { at: GO.take().unwrap_or(0), from: 0, pick, search: String::new(), set_pick: app.st.num("app", "settings_pick").unwrap_or(3.0).clamp(0.0, 4.0) as usize, sample: Stage::default(), stage: Stage::default(),
            island: IslandPage::new(app), weather: WeatherPage::default(), themes: ThemesPage::new(app), mods: ModsPage::new(), keys: KeysPage::default(), hwnd: Default::default(), k: 1.0 }
    }
}
fn norm(s: &str) -> String { s.to_lowercase().replace('ё', "е") }
fn is_on(app: &App, key: &str) -> bool { app.wins.iter().any(|w| base_of(w.w.key()) == key) }
fn info(app: &mut App, key: &str) -> (String, String) {
    let v = app.widget(key).map(|w| (w.title(), w.about())).unwrap_or(("", ""));
    (app.st.tr(v.0), app.st.tr(v.1))
}
/// Фон окна: ровный, чуть подкрашен темой.
pub fn background(p: &Paint, app: &App) {
    let (a, b) = app.look.tint(p.dark);
    let base = if p.dark { [60.0, 59.0, 63.0] } else { [229.0, 231.0, 237.0] };
    let c = |t: [f32; 4]| { let k = t[3] * if p.dark { 0.6 } else { 0.35 }; [base[0] / 255.0 * (1.0 - k) + t[0] * k * 0.5, base[1] / 255.0 * (1.0 - k) + t[1] * k * 0.5, base[2] / 255.0 * (1.0 - k) + t[2] * k * 0.5, 1.0] };
    if !p.dark || a[3] == 0.0 { p.round(p.card, 0.0, [base[0] / 255.0, base[1] / 255.0, base[2] / 255.0, 1.0]); } else { p.shade(p.card, 0.0, (0.0, 0.0), (p.card.w, p.card.h), &[(0.0, c(a)), (1.0, c(b))]); }
}
/// Круглая кнопка шапки: рисунок и, если нужно, подпись.
fn head_button(u: &mut Ui, p: &Paint, id: u64, right: f32, y: f32, kind: &str, label: &str, active: bool, tip: &str) -> (f32, bool) {
    let w = 32.0 + if label.is_empty() { 0.0 } else { text_w(label, Font::Ui, 13.0).floor() + 12.0 };
    let q = r(right - w, y, w, 32.0);
    let z = u.zone(id, q);
    u.hint(id, z, tip);
    let b = r(q.x + 0.5, q.y + 0.5, w - 1.0, 31.0);
    if active { p.round(b, 15.5, if z.hot { lighter(p.accent, 1.12) } else { p.accent }); }
    else {
        p.round(b, 15.5, white(if p.dark { if z.hot { 45.0 } else { 25.0 } } else if z.hot { 190.0 } else { 130.0 }));
        p.bevel(&p.slab(b, 15.5), b, 0.45);
        p.frame(b, 15.5, white(if p.dark { 60.0 } else { 170.0 }), 1.0);
    }
    let c = if active { [1.0; 4] } else { p.fg };
    if !label.is_empty() { p.text(r(q.x + 30.0, q.y, w - 38.0, 31.0), label, c, 13.0, Font::Ui, Al::Left); }
    let a = |x: f32, y: f32| (q.x + x, q.y + y);
    let ln = |x: f32, y: f32, x2: f32, y2: f32, w: f32| p.line(a(x, y), a(x2, y2), c, w, false);
    match kind {
        "min" => ln(11.5, 16.0, 20.5, 16.0, 1.6),
        "max" if win::zoomed(u.hwnd) => { p.frame(r(q.x + 11.5, q.y + 13.5, 7.5, 7.5), 1.5, c, 1.4); p.lines(&[a(14.0, 13.5), a(14.0, 11.0), a(21.0, 11.0), a(21.0, 18.0), a(19.0, 18.0)], c, 1.4); }
        "max" => p.frame(r(q.x + 11.5, q.y + 11.5, 9.0, 9.0), 1.8, c, 1.4),
        "bug" => {
            p.stroke(&p.arc(r(q.x + 12.2, q.y + 13.2, 7.6, 9.4), 0.0, 359.9), c, 1.4);
            ln(16.0, 13.6, 16.0, 22.2, 1.4);
            p.stroke(&p.arc(r(q.x + 14.0, q.y + 9.6, 4.0, 3.6), 0.0, 359.9), c, 1.4);
            ln(14.8, 10.0, 13.2, 8.0, 1.4); ln(17.2, 10.0, 18.8, 8.0, 1.4);
            for (y, d) in [(15.0, -1.2), (18.0, 0.0), (21.0, 1.2)] { ln(12.2, y, 9.4, y + d, 1.4); ln(19.8, y, 22.6, y + d, 1.4); }
        }
        "gear" => {
            let v: Vec<_> = (0..32).map(|i| { let t = i as f32 / 32.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2; let r = if matches!(i % 4, 1 | 2) { 8.2 } else { 6.3 }; a(16.0 + r * t.cos(), 16.0 + r * t.sin()) }).collect();
            p.stroke(&p.path(v[0], &[], &v[1..], true), c, 1.5);
            p.circle(a(16.0, 16.0), 2.6, c, 1.5);
        }
        "heart" => {
            let g = p.path(a(16.0, 22.6), &[[a(9.2, 17.8), a(8.6, 13.6), a(10.6, 11.4)], [a(12.4, 9.5), a(15.0, 10.0), a(16.0, 12.2)], [a(17.0, 10.0), a(19.6, 9.5), a(21.4, 11.4)], [a(23.4, 13.6), a(22.8, 17.8), a(16.0, 22.6)]], &[], true);
            p.fill(&g, alpha(rgb(0xff5c7a), if z.hot { 150.0 } else { 70.0 }));
            p.stroke(&g, rgb(0xff5c7a), 1.5);
        }
        _ => { ln(11.5, 11.5, 20.5, 20.5, 1.6); ln(11.5, 20.5, 20.5, 11.5, 1.6); }
    }
    (q.x, z.click)
}
impl Body for Catalog {
    fn name(&self) -> String { "catalog".into() }
    fn title(&self, app: &App) -> String { app.st.tr("Виджеты") }
    fn caption(&self) -> f32 { 58.0 }
    fn every(&self) -> Option<Duration> { Some(Duration::from_secs(1)) }
    fn prepare(&mut self, app: &mut App) {
        if let Some(n) = GO.take() { self.go(n); }
        let dark = app.dark_windows();
        match self.at {
            0 => self.stage.prepare(app, &self.pick, 600.0, 320.0, 1.0, self.k, dark),
            5 => self.sample.prepare(app, "water", 600.0, 320.0, 1.0, self.k, dark),
            4 => self.mods.prepare(app, self.k, dark),
            _ => {}
        }
    }
    fn dropped(&mut self, files: Vec<String>, app: &mut App) { if self.at == 4 { self.mods.dropped(files, app); } }
    fn key(&mut self, vk: u16, app: &mut App) -> bool { if self.at == 1 && self.island.key(vk, app) { return false; } vk == 27 }
    fn closing(&mut self, app: &mut App) {
        self.stage.release(app);
        self.sample.release(app);
        if !win::zoomed(self.hwnd) && !win::iconic(self.hwnd) && !self.hwnd.is_invalid() {
            let q = win::rect(self.hwnd);
            for (k, v) in [("x", q.left), ("y", q.top), ("w", ((q.right - q.left) as f32 / self.k).round() as i32), ("h", ((q.bottom - q.top) as f32 / self.k).round() as i32)] { app.st.set("catalog", k, v.into()); }
        }
        app.st.set("app", "catalog_pick", self.pick.as_str().into());
        app.st.set("app", "settings_pick", self.set_pick.into());
        app.st.save();
        if !TOLD.replace(true) && !app.quit { win::notify(app.hub, &app.st.tr("Виджеты работают"), &app.st.tr("Окно открывается значком в трее. Выйти совсем — кнопка «Выйти из программы».")); }
    }
    fn paint(&mut self, u: &mut Ui, p: &Paint, app: &mut App) {
        (self.hwnd, self.k) = (u.hwnd, u.scale);
        background(p, app);
        let (w, h) = (p.card.w, p.card.h);
        let t = |s: &str| app.st.tr(s);
        // ---------- шапка ----------
        let names: Vec<String> = SECTIONS.iter().map(|s| t(s.1)).collect();
        let tw = SECTIONS.iter().map(|s| text_w(&t(s.1), Font::Semi, 26.0).max(text_w(&t(s.2), Font::Ui, 12.0))).fold(0.0, f32::max).floor() + 12.0;
        let k = u.since(id("titles"), 0.26);
        let e = 1.0 - (1.0 - k).powi(3);
        p.clip(None, r(0.0, 0.0, w, 82.0), (e * 1.4).min(1.0), None, || {
            let x = 24.0 + (18.0 * self.from as f32 * (1.0 - e)).round();
            p.text(r(x, 18.0, tw, 37.0), &names[self.at], p.fg, 26.0, Font::Semi, Al::Left);
            p.text(r(x, 53.0, tw, 18.0), &t(SECTIONS[self.at].2), p.dim, 12.0, Font::Ui, Al::Left);
        });
        let y = 18.0;
        let (x, close) = head_button(u, p, id("close"), w - 20.0, y, "close", "", false, &t("Закрыть (виджеты продолжат работать, значок — в трее)"));
        let hw = u.hwnd;
        if close { win::close(hw); }
        let t = |s: &str| app.st.tr(s);
        let (x, c) = head_button(u, p, id("max"), x - 14.0, y, "max", "", false, &t("Развернуть"));
        if c { win::maximize(hw); }
        let (x, c) = head_button(u, p, id("min"), x - 14.0, y, "min", "", false, &t("Свернуть"));
        if c { win::minimize(hw); }
        let tight = w < 1750.0 && app.upd.menu(&app.st).is_some(); // кнопке обновления нужно место: соседние — без подписей
        let (x, c) = head_button(u, p, id("bug"), x - 20.0, y, "bug", &if tight { String::new() } else { t("Сообщить о баге") }, false, &format!("{}\n{}", t("Сообщить о баге"), t("Откроет наш Telegram-канал — напиши в комментариях, что случилось.")));
        if c {
            report::telegram();
        }
        let t = |s: &str| app.st.tr(s);
        let (x, c) = head_button(u, p, id("heart"), x - 20.0, y, "heart", &if tight { String::new() } else { t("Поддержать автора") }, false, &format!("{}\n{}", t("Поддержать автора"), t("Откроет страницу проекта на Boosty. Программа бесплатная — это по желанию.")));
        if c { report::support(); }
        let (mut x, c) = head_button(u, p, id("gear"), x - 20.0, y, "gear", "", self.at == 5, &format!("{}\n{}", t("Настройки"), t("Запуск с Windows, игровой режим, магнит, стекло всех виджетов")));
        if c { self.go(5); }
        if let Some(s) = app.upd.menu(&app.st) {
            let pw = Ui::pill_w(&s);
            let z = u.pill(p, id("update"), r(x - 22.0 - pw, y, pw, 32.0), &s, true);
            u.hint(id("update"), z, &t("Вышла новая версия. Скачается и встанет поверх — виджеты и настройки останутся."));
            if z.click { u.defer(update::go); }
            x -= 22.0 + pw;
        }
        let sw = Ui::seg_w(&names[..5]);
        let free = x - 22.0 - 24.0 - tw - sw;
        if let Some(n) = u.seg(p, id("sections"), 24.0 + tw + (free / 2.0).max(0.0), y, sw, &names[..5], self.at, true) { self.go(n); }
        // ---------- раздел ----------
        let k = u.since(id("page"), 0.34);
        let e = 1.0 - (1.0 - k).powi(3);
        let b = r(24.0 + (40.0 * self.from as f32 * (1.0 - e)).round(), 84.0, w - 44.0, h - 106.0);
        p.clip(None, r(0.0, 78.0, w, h - 78.0), if self.from == 0 { 1.0 } else { (e * 1.4).min(1.0) }, None, || match self.at {
            0 => self.widgets(u, p, app, b),
            1 => self.island.paint(u, p, app, b),
            2 => self.weather.paint(u, p, app, b),
            3 => self.themes.paint(u, p, app, b),
            4 => self.mods.paint(u, p, app, b),
            _ => self.settings(u, p, app, b),
        });
        if GO.get().is_some() { u.live = true; }
    }
}
impl Catalog {
    fn go(&mut self, n: usize) {
        if n == self.at { return; }
        self.from = if n > self.at { 1 } else { -1 };
        self.at = n;
        SLIDE.set(true);
    }
    fn widgets(&mut self, u: &mut Ui, p: &Paint, app: &mut App, b: R) {
        let c = three(u, p, r(b.x, b.y, b.w, b.h - 60.0), 350.0);
        // ---------- список ----------
        let l = c.list;
        let hint = app.st.tr("Найти виджет");
        if let Some(s) = u.edit(p, id("search"), r(l.x, l.y, 262.0, 31.0), &self.search, &hint, false) { self.search = s; u.scroll_to(id("list"), 0.0); }
        let q = norm(self.search.trim());
        let mut chosen = None;
        u.scroll(p, id("list"), r(l.x, l.y + 39.0, l.w, l.h - 39.0), |u, a| {
            let (mut y, w) = (a.y, a.w - 6.0);
            let mods: Vec<&str> = crate::page_mods::BUILTIN.iter().filter(|m| !m.key.is_empty() && m.on(&app.st)).map(|m| m.key).collect();
            for (g, items) in GROUPS.iter().map(|g| (g.0, g.1)).chain((!mods.is_empty()).then_some(("Моды", &mods[..]))) {
                let all: Vec<_> = items.iter().map(|k| (*k, info(app, k), is_on(app, k))).collect();
                if !all.iter().any(|i| q.is_empty() || norm(&format!("{} {}", i.1.0, i.1.1)).contains(&q)) { continue; }
                let name = app.st.tr(g).to_uppercase();
                p.text(r(a.x + 12.0, y + 10.0, w - 70.0, 22.0), &name, p.dim, 12.0, Font::Semi, Al::Left);
                let n = format!("{} / {}", all.iter().filter(|i| i.2).count(), all.len());
                let cw = text_w(&n, Font::Semi, 10.0) + 14.0;
                let cq = r(a.x + w - 10.0 - cw, y + 13.0, cw, 16.0);
                p.round(cq, 8.0, tile_cols(p, false).0);
                p.frame(r(cq.x + 0.5, cq.y + 0.5, cq.w - 1.0, 15.0), 7.5, tile_cols(p, false).1, 1.0);
                p.text(cq, &n, p.dim, 10.0, Font::Semi, Al::Center);
                y += 36.0;
                for (k, (title, about), on) in all {
                    if !q.is_empty() && !norm(&format!("{title} {about}")).contains(&q) { continue; }
                    if self.widget_row(u, p, app, k, &title, &about, on, a.x, y, w) { chosen = Some(k); }
                    y += 54.0;
                }
            }
            y
        });
        if let Some(k) = chosen { self.pick = k.into(); u.live = true; }
        // ---------- середина ----------
        let key = self.pick.clone();
        let (m, on) = (c.mid, is_on(app, &key));
        let (title, about) = info(app, &key);
        let inst = app.find(&key);
        let dl = layout(&about, Font::Ui, 13.0, m.w, true, false).h;
        let sh = (m.h - 12.0 - 32.0 - 12.0 - dl - 12.0 - 51.0 - 12.0 - 40.0).min(340.0);
        let mut y = m.y + (m.h - (sh + 32.0 + dl + 51.0 + 40.0 + 48.0)) / 2.0;
        let k = ((sh - 20.0) / 320.0).min((m.w / 600.0).min(1.0));
        self.stage.paint(u, p, r(m.cx() - 300.0 * k, y + sh / 2.0 - 160.0 * k, 600.0 * k, 320.0 * k), 14.0);
        y += sh + 12.0;
        head(p, m.x, y, m.w, &title, &app.st.tr(if on { "На столе" } else { "Не на столе" }), "");
        y += 44.0;
        p.block(r(m.x, y, m.w, dl), &about, p.dim, 13.0, Font::Ui, Al::Left, false);
        y += dl + 12.0;
        let copies = COPYABLE.contains(&key.as_str());
        let mut facts = vec![];
        if let Some(wh) = self.stage.wh().filter(|_| self.stage.key == key) { let n = |v: f32| ((v + GAP) / (CELL + GAP)).round().max(1.0); facts.push((format!("{}×{}", n(wh.0), n(wh.1)), "Размер")); }
        facts.push((app.st.tr(GROUPS.iter().find(|g| g.1.contains(&key.as_str())).map(|g| g.0).unwrap_or("Моды")), "Группа"));
        if copies { facts.push(((app.copies(&key).len() + 1).to_string(), "Копий в наборе")); }
        facts.push((app.wins.len().to_string(), "Всего на столе"));
        let mut x = m.x;
        for (v, cap) in facts {
            let cap = app.st.tr(cap);
            let w = (text_w(&v, Font::Num, 18.0).max(text_w(&cap, Font::Ui, 11.0)) + 30.0).ceil();
            let q = r(x, y, w, 51.0);
            tile(p, q, 18.0, q.has(u.m), 0.8);
            p.text(r(x + 15.0, y + 6.0, w - 20.0, 23.0), &v, p.fg, 18.0, Font::Num, Al::Left);
            p.text(r(x + 15.0, y + 27.0, w - 20.0, 16.0), &cap, p.dim, 11.0, Font::Ui, Al::Left);
            x += w + 10.0;
        }
        y += 63.0;
        let mut x = m.x;
        let mut btn = |u: &mut Ui, app: &App, t: &str, accent: bool, tip: &str| { let t = app.st.tr(t); let w = Ui::pill_w(&t); let z = u.pill(p, id(&t), r(x, y, w, 40.0), &t, accent); if !tip.is_empty() { u.hint(id(&t), z, &app.st.tr(tip)); } x += w + 10.0; z.click };
        if inst.is_none() { if btn(u, app, "Добавить на рабочий стол", true, "") { let k = key.clone(); u.defer(move |a| a.toggle(&k)); self.stage.stale(); } }
        else {
            if btn(u, app, "Показать где", false, "") { if let Some(i) = inst { app.wins[i].blink = Some(std::time::Instant::now()); } }
            if btn(u, app, "Убрать со стола", false, "") { let k = key.clone(); u.defer(move |a| a.toggle(&k)); self.stage.stale(); }
        }
        if copies && btn(u, app, "Набор и копии", false, "Набор: все такие виджеты, добавить ещё один") { let k = key.clone(); u.defer(move |a| open_set(a, &k)); }
        // ---------- правая колонка ----------
        u.scroll(p, id("opts"), c.opts, |u, q| self.options(u, p, app, &key, q));
        // ---------- что на столе ----------
        let y = b.bottom() - 46.0;
        let t = app.st.tr("Сейчас на рабочем столе");
        let lw = text_w(&t, Font::Ui, TEXT);
        p.text(r(b.x, y, lw + 4.0, 46.0), &t, p.dim, TEXT, Font::Ui, Al::Left);
        let t = app.st.tr("Обновить виджеты");
        let pw = Ui::pill_w(&t);
        let z = u.pill(p, id("restore"), r(b.right() - pw, y + 7.0, pw, 32.0), &t, false);
        u.hint(id("restore"), z, &app.st.tr(RESTORE));
        if z.click { u.defer(|a| a.restore()); }
        let q = r(b.x + lw + 8.0, y, b.right() - pw - 8.0 - b.x - lw - 8.0, 46.0);
        let mut v: Vec<&'static str> = app.wins.iter().map(|w| w.w.key()).collect();
        v.sort_by_key(|k| (ORDER.iter().position(|o| *o == base_of(k)).unwrap_or(99), k.len(), *k));
        if v.is_empty() { p.text(q, &app.st.tr("пока пусто — выбери виджет слева и добавь"), p.dim, TEXT, Font::Ui, Al::Left); return; }
        let items: Vec<(&'static str, String)> = v.into_iter().map(|k| { let t = info(app, base_of(k)).0; (k, if k == base_of(k) { t } else { format!("{t} {}", k.rsplit('_').next().unwrap_or("")) }) }).collect();
        let total: f32 = items.iter().map(|i| icon_chip_w(&i.1) + 6.0).sum::<f32>() - 6.0;
        let (sid, max) = (id("strip"), (total - q.w).max(0.0));
        let mut to = u.mem.get(&sid).copied().unwrap_or(0.0).min(max);
        if q.has(u.m) && u.wheel != 0.0 { to = (to - u.wheel * 120.0).clamp(0.0, max); u.wheel = 0.0; }
        u.mem.insert(sid, to);
        let off = u.ease(sid ^ 1, to, 0.2);
        let mut x = q.x - off;
        u.clip.push(q);
        p.crop(q, || for (k, t) in &items {
            let w = icon_chip_w(t);
            if icon_chip(u, p, idn("chip", id(k) as usize), r(x, y + 6.0, w, 34.0), k, t) { self.pick = base_of(k).into(); }
            x += w + 6.0;
        });
        u.clip.pop();
        let bg = if p.dark { let (a, _) = app.look.tint(true); let k = a[3] * 0.6; [0.235 * (1.0 - k) + a[0] * k * 0.5, 0.231 * (1.0 - k) + a[1] * k * 0.5, 0.247 * (1.0 - k) + a[2] * k * 0.5, 1.0] } else { rgb(0xe5e7ed) };
        let none = alpha(bg, 0.0);
        if off > 0.5 { p.shade(r(q.x, y, 40.0, 46.0), 0.0, (q.x, y), (q.x + 40.0, y), &[(0.0, bg), (1.0, none)]); }
        if off < max - 0.5 { p.shade(r(q.right() - 40.0, y, 40.0, 46.0), 0.0, (q.right() - 40.0, y), (q.right(), y), &[(0.0, none), (1.0, bg)]); }
    }
    fn widget_row(&self, u: &mut Ui, p: &Paint, app: &App, key: &str, title: &str, about: &str, on: bool, x: f32, y: f32, w: f32) -> bool {
        let i = id(key) ^ id("row");
        let z = u.zone(i, r(x, y, w, 52.0));
        let q = r(x + 0.5, y + 0.5, w - 1.0, 51.0);
        if !u.visible(q) { return false; }
        u.hint(i, z, about);
        if self.pick == key { p.round(q, 14.0, alpha(p.accent, if p.dark { 70.0 } else { 55.0 })); } else if z.hot { p.round(q, 14.0, tile_cols(p, false).0); }
        icons::tile(p, key, x + 10.0, y + 12.0, 28.0);
        let mut chip = 0.0;
        if on {
            let t = app.st.tr("на столе");
            let cw = text_w(&t, Font::Semi, 10.0) + 14.0;
            let c = r(x + w - cw - 10.0, y + 9.0, cw, 16.0);
            p.round(c, 8.0, alpha(p.accent, if p.dark { 55.0 } else { 40.0 }));
            p.text(c, &t, if p.dark { lighter(p.accent, 1.35) } else { darker(p.accent, 1.1) }, 10.0, Font::Semi, Al::Center);
            chip = cw + 14.0;
        }
        p.text(r(x + 48.0, y + 7.0, w - 58.0 - chip, 20.0), title, p.fg, 14.0, Font::Ui, Al::Left);
        p.text(r(x + 48.0, y + 27.0, w - 60.0, 18.0), about, p.dim, 11.0, Font::Ui, Al::Left);
        z.click
    }
    fn options(&mut self, u: &mut Ui, p: &Paint, app: &mut App, key: &str, q: R) -> f32 {
        let (x, mut y, w) = (q.x, q.y, q.w);
        let inst = app.find(key);
        let tr = |app: &App, s: &str| app.st.tr(s);
        let Some(wd) = app.widget(key) else { return y };
        let (shapes, title_, can, skey) = (wd.shapes(), wd.title(), wd.resizable(), wd.key());
        let swipes = { let App { wins, hidden, st, .. } = app; wins.iter().map(|w| &w.w).chain(hidden.iter()).find(|w| w.key() == key).is_some_and(|w| w.swiping(st)) };
        
        if shapes.len() >= 2 {
            let names: Vec<String> = shapes.iter().map(|s| tr(app, s.1)).collect();
            let now = app.st.str(key, "shape", "");
            let now = shapes.iter().position(|s| s.0 == now).unwrap_or(0);
            y = options(u, p, id("shape"), x, y, w, &tr(app, "Вид"), "", |u, q| {
                if let Some(n) = u.seg(p, idn("shape", id(key) as usize), q.x, q.y, q.w, &names, now, true) { app.st.set(key, "shape", shapes[n].0.into()); app.st.save(); if let Some(i) = inst { app.touched(i); } self.stage.stale(); u.live = true; }
                q.y + 42.0
            });
        }
        if let (Some(i), true) = (inst, can) {
            let names: Vec<String> = SCALES.iter().map(|k| format!("{:.0}", k * 100.0)).collect();
            let s = app.st.num(key, "scale").unwrap_or(1.0) as f32;
            let now = (0..6).min_by(|a, b| (SCALES[*a] - s).abs().total_cmp(&(SCALES[*b] - s).abs())).unwrap();
            y = options(u, p, id("size"), x, y, w, &tr(app, "Размер"), "", |u, q| {
                if let Some(n) = u.seg(p, idn("size", id(key) as usize), q.x, q.y, q.w, &names, now, true) { app.set_scale(i, SCALES[n]); }
                note(p, q.x, q.y + 42.0, q.w, &tr(app, "в процентах · на виджете: Ctrl + колесо мыши"))
            });
        }
        let names = [tr(app, "Авто"), tr(app, "Светлое"), tr(app, "Тёмное")];
        let ids = ["auto", "light", "dark"];
        let now = app.st.str(key, "theme", &app.st.str("app", "theme", "auto"));
        let now = ids.iter().position(|i| *i == now).unwrap_or(0);
        y = options(u, p, id("glass"), x, y, w, &tr(app, "Стекло"), "", |u, q| {
            if let Some(n) = u.seg(p, idn("glass", id(key) as usize), q.x, q.y, q.w, &names, now, true) { app.st.set(key, "theme", ids[n].into()); app.st.save(); if let Some(i) = inst { app.touched(i); app.wins[i].stale = true; } self.stage.stale(); u.live = true; }
            q.y + 42.0
        });
        if let Some(i) = inst {
            let m = app.wins[i].w.menu(&app.st);
            if m.iter().any(|m| !matches!(m, Menu::Line)) { y = options(u, p, id("own"), x, y, w, &tr(app, title_), "", |u, q| self.menu_rows(u, p, app, skey, m, q)); }
        } else { y = note(p, x + 5.0, y, w - 10.0, &tr(app, "Остальные настройки появятся, когда виджет будет на рабочем столе.")) + 2.0; }
        let mut hints = vec!["Перетащи мышью — магнит выровняет по соседям", "Правый клик — меню виджета"];
        if DOUBLE.contains(&key) { hints.push("Двойной клик — открыть то, что показывает"); }
        if swipes { hints.push("Свайп вбок — листать"); }
        if inst.is_some() && can { hints.push("Ctrl + колесо мыши — размер"); }
        y = options(u, p, id("how"), x, y, w, &tr(app, "Как пользоваться"), "", |_, q| {
            let mut y = q.y;
            for h in hints { let l = layout(&tr(app, h), Font::Ui, 12.0, q.w - 14.0, true, false); p.dot((q.x + 3.0, y + 8.5), 2.5, lighter(p.accent, 1.3)); p.put(&l, q.x + 13.0, y, p.fg); y += l.h + 10.0; }
            y
        });
        let Some((g, items)) = GROUPS.iter().find(|g| g.1.contains(&key)) else { return y };
        let mates: Vec<&str> = items.iter().copied().filter(|k| *k != key).take(8).collect();
        if !mates.is_empty() {
            let t = app.st.trf("Ещё в группе «{}»", &[&app.st.tr(g)]);
            y = options(u, p, id("mates"), x, y, w, &t, "", |u, q| {
                for (n, k) in mates.iter().enumerate() {
                    let cw = ((q.w - 6.0) / 2.0).min(150.0);
                    let c = r(q.x + (n % 2) as f32 * (cw + 6.0), q.y + (n / 2) as f32 * 40.0, cw, 34.0);
                    let t = info(app, k).0;
                    if icon_chip(u, p, idn("mate", n), c, k, &t) { self.pick = (*k).into(); u.live = true; }
                }
                q.y + mates.len().div_ceil(2) as f32 * 40.0 + 4.0
            });
        }
        y - 12.0
    }
    /// Меню виджета строками: включатель — тумблер, список — кнопка с меню, дело — кнопка.
    fn menu_rows(&mut self, u: &mut Ui, p: &Paint, app: &mut App, key: &'static str, m: Vec<Menu>, q: R) -> f32 {
        let mut y = q.y;
        fn run(a: &mut App, key: &str, id: u32) { if let Some(i) = a.find(key) { a.wins[i].w.command(id, &mut a.st); a.touched(i); a.style_no += 1; } }
        for (n, m) in m.into_iter().enumerate() {
            let zid = idn(key, n);
            match m {
                Menu::Line => continue,
                Menu::Off(t) => { y = note(p, q.x, y, q.w, &t); continue; }
                Menu::Flag(t, on, c) => { let (s, ny) = u.row(p, r(q.x, y, q.w, 0.0), &t, "", "", 52.0, 30.0); if u.switch(p, zid, s.x, s.y, on, true) { u.defer(move |a| run(a, key, c)); } y = ny; continue; }
                Menu::Item(t, _, c) => if u.pill(p, zid, r(q.x, y, q.w, 32.0), &t, false).click { u.defer(move |a| run(a, key, c)); },
                Menu::Sub(t, v) => if u.pill(p, zid, r(q.x, y, q.w, 32.0), &format!("{t}  ▾"), false).click { app.menu = Some((u.hwnd, v, Box::new(move |a, c| run(a, key, c)))); },
            }
            y += 42.0;
        }
        y
    }

    // ---------- настройки ----------
    fn settings(&mut self, u: &mut Ui, p: &Paint, app: &mut App, b: R) {
        const TABS: [(&str, &str, u32, &str, &str); 5] = [
            ("Запуск и работа", "Windows, игры, стримы", 0x34c759, "power", "Запуск с Windows, игровой режим, стримы и скриншоты."),
            ("Рабочий стол", "Закрепить, магнит", 0x2f6bff, "grid", "Как виджеты стоят на рабочем столе."),
            ("Программа", "Язык, выход", 0x8e8e9a, "gear", "Язык и выход из программы."),
            ("Стекло виджетов", "Тема, акрил, размытие", 0x36c6ff, "drop", "Так выглядят виджеты с текущим стеклом и темой — двигай ползунки справа."),
            ("Ключи API", "Spotify и погода", 0xf5a524, "key", "Свои ключи для Spotify и сайтов погоды. Хранятся только на этом компьютере."),
        ];
        let c = three(u, p, b, (b.w - 298.0 - 14.0 - 637.0).clamp(400.0, 500.0));
        for (n, t) in TABS.iter().enumerate() {
            let (a, s) = (app.st.tr(t.0), app.st.tr(t.1));
            if row(u, p, idn("tab", n), c.list.x, c.list.y + n as f32 * 54.0, 264.0, Row { now: n == self.set_pick, ..Row::new(&a, &s) }, |p, q| tile_icon(p, q, t.2, t.3)).click { self.set_pick = n; }
        }
        let (bug, sup) = (app.st.tr("Сообщить о баге"), app.st.tr("Поддержать автора"));
        let build = app.upd.build().map(|b| app.st.trf("Сборка {}", &[&b])).unwrap_or_else(|| app.st.tr("Запущено из исходников"));
        u.card(p, id("about"), c.list.x, c.list.bottom() - 158.0, 264.0, |u, q| {
            let y = title(p, q, "Liquid Desktop");
            let y = note(p, q.x, y, q.w, &build);
            if u.pill(p, id("a-bug"), r(q.x, y, q.w, 32.0), &bug, false).click { report::telegram(); }
            if u.pill(p, id("a-sup"), r(q.x, y + 42.0, q.w, 32.0), &sup, false).click { report::support(); }
            y + 74.0
        });
        let m = c.mid;
        let k = (m.w / 600.0).min(1.0);
        let h = 340.0 * k + 12.0 + 38.0 + 18.0;
        let y = m.y + (m.h - h) / 2.0;
        self.sample.paint(u, p, r(m.cx() - 300.0 * k, y + 10.0 * k, 600.0 * k, 320.0 * k), 14.0);
        head(p, m.x, y + 340.0 * k + 12.0, m.w, &app.st.tr(TABS[self.set_pick].0), "", &app.st.tr(TABS[self.set_pick].4));
        let n = self.set_pick;
        u.scroll(p, id("set-opts"), c.opts, |u, q| {
            let sub = if n == 3 { app.st.tr("Для всех виджетов разом. Одному виджету — правый клик по нему → «Стекло».") } else { String::new() };
            options(u, p, idn("settings", n), q.x, q.y, q.w, &app.st.tr(TABS[n].0), &sub, |u, q| match n { 0 => self.set_start(u, p, app, q), 1 => self.set_desk(u, p, app, q), 2 => self.set_app(u, p, app, q), 3 => self.set_glass(u, p, app, q), _ => self.keys.paint(u, p, app, q) }) - 12.0
        });
    }
    fn flag_row(u: &mut Ui, p: &Paint, app: &mut App, q: R, key: &'static str, def: bool, name: &str, tip: &str, sub: &str) -> (f32, bool) {
        let on = app.st.flag("app", key, def);
        let (s, y) = u.row(p, q, &app.st.tr(name), &app.st.tr(sub), &app.st.tr(tip), 52.0, 30.0);
        let c = u.switch(p, id(key), s.x, s.y, on, true);
        if c { app.st.set("app", key, (!on).into()); app.st.save(); }
        (y, c)
    }
    fn set_start(&mut self, u: &mut Ui, p: &Paint, app: &mut App, q: R) -> f32 {
        let auto = autostart::state();
        let sub = if auto == Some(false) { "Сейчас с Windows запускается старая версия" } else { "Тихо, значком в трее" };
        let (s, y) = u.row(p, q, &app.st.tr("Запускать с Windows"), &app.st.tr(sub), &app.st.tr("Виджеты сами запускаются при входе в Windows — тихо, значком в трее."), 52.0, 30.0);
        if u.switch(p, id("autostart"), s.x, s.y, auto == Some(true), true) { autostart::set(auto != Some(true)); u.live = true; }
        Self::flag_row(u, p, app, r(q.x, y, q.w, 0.0), "game_pause", true, "Игровой режим", "Пока открыта игра или видео на весь экран, виджеты замирают на всех мониторах:\nне рисуют, не снимают стекло и не опрашивают датчики, пинг и плеер.\nЗакрыл или свернул игру — сразу оживают со свежими данными.\nВыкл — замирают только виджеты на мониторе с игрой, на втором видны пинг и температура.", "В игре и видео на весь экран виджеты замирают").0
    }
    fn set_desk(&mut self, u: &mut Ui, p: &Paint, app: &mut App, q: R) -> f32 {
        let (y, _) = Self::flag_row(u, p, app, q, "locked", false, "Закрепить", "Виджеты не сдвинуть мышью — случайно не уедут.\nКлики, меню, свайп у фото и прокрутка работают как обычно.", "Виджеты не сдвинуть мышью");
        let (y, _) = Self::flag_row(u, p, app, r(q.x, y, q.w, 0.0), "snap", true, "Магнит", "Виджет липнет к краям экрана и к соседним виджетам — ровными рядами.\nВыкл — ставится точно куда отпустил. Разово без магнита — тащить с Alt.", "Липнут к краям экрана и друг к другу");
        let t = app.st.tr("Обновить виджеты");
        let (s, y) = u.row(p, r(q.x, y, q.w, 0.0), &app.st.tr("Съехали или зависли"), &app.st.tr("Вернуть по местам — ничего не сбросится"), &app.st.tr(RESTORE), Ui::pill_w(&t), 32.0);
        if u.pill(p, id("restore2"), s, &t, false).click { u.defer(|a| a.restore()); }
        y
    }
    fn set_app(&mut self, u: &mut Ui, p: &Paint, app: &mut App, q: R) -> f32 {
        let names: Vec<String> = LANGS.iter().map(|l| l.1.to_string()).collect();
        let now = LANGS.iter().position(|l| l.0 == app.st.lang()).unwrap_or(0);
        p.text(r(q.x, q.y, q.w, 18.0), &app.st.tr("Язык"), p.fg, TEXT, Font::Ui, Al::Left);
        if let Some(n) = u.seg(p, id("lang"), q.x, q.y + 24.0, q.w, &names, now, true) { u.defer(move |a| a.set_lang(LANGS[n].0)); }
        let t = app.st.tr("Выйти из программы");
        let (s, y) = u.row(p, r(q.x, q.y + 68.0, q.w, 0.0), &app.st.tr("Закрыть совсем"), &app.st.tr("Виджеты уберутся со стола, значок из трея пропадёт"), &app.st.tr("Закрыть программу совсем: виджеты уберутся с рабочего стола, значок в трее пропадёт."), Ui::pill_w(&t), 32.0);
        if u.pill(p, id("quit"), s, &t, false).click { app.quit = true; }
        y
    }
    fn set_glass(&mut self, u: &mut Ui, p: &Paint, app: &mut App, q: R) -> f32 {
        let names = ["Авто", "Тёмная", "Светлая"].map(|s| app.st.tr(s));
        let ids = ["auto", "dark", "light"];
        let now = app.st.str("app", "theme", "auto");
        let (s, y) = u.row(p, q, &app.st.tr("Тема"), &app.st.tr("Авто — по обоям под каждым виджетом"),
            &app.st.tr("Тема всех виджетов разом.\nАвто — каждый виджет сам по цвету обоев под ним: над светлым — светлое стекло и тёмный текст,\nнад тёмным — тёмное стекло и белый текст.\nТёмная / Светлая — у всех одинаково. Одному виджету — в его меню (правый клик → Стекло)."), Ui::seg_w(&names).min(230.0), 32.0);
        if let Some(n) = u.seg(p, id("theme"), s.x, s.y, s.w, &names, ids.iter().position(|i| *i == now).unwrap_or(0), true) { theme_all(app, ids[n]); u.live = true; }
        let (y, c) = Self::flag_row(u, p, app, r(q.x, y, q.w, 0.0), "acrylic", true, "Акрил", "Вкл — настоящий акрил: под виджетом размыто то, что за ним (и живые обои),\n«Размытие» и «Замутнение» его настраивают; «Заливка» не нужна — стекло сплошное.\nВыкл — простая полупрозрачная изморозь, её плотность — «Заливка».", "Под виджетом размыто то, что за ним");
        if c { app.restyle(); }
        let (mut y, _) = Self::flag_row(u, p, app, r(q.x, y, q.w, 0.0), "boost_refresh", false, "Повышенное обновление", "Вкл — стекло виджетов обновляется вдвое чаще (60 раз в секунду вместо 30),\nпока двигаешь мышь, окна или идут живые обои: плавнее, но больше нагрузки.", "Вдвое чаще: плавнее, но больше нагрузки");
        if app.boost() { y += warn(p, q.x, y, &app.st.tr("Высокая нагрузка: заметно больше процессора и ОЗУ")) + 10.0; }
        for (key, name, lo, hi, def, unit, tip, sub) in [
            ("blur", "Размытие", 0.0, 10.0, 6.0, "", "Насколько размыто то, что под стеклом.\nС акрилом Windows: 0 — без размытия, 1–4 — лёгкое размытие, 5–10 — полный акрил.\nБез него: 0 — видно чётко, 10 — сплошные мягкие пятна.", "0 — чётко, 10 — мягкие пятна"),
            ("haze", "Замутнение", -50.0, 100.0, 50.0, "%", "Сколько серой (тёмное стекло) или молочной (светлое) дымки поверх размытого.\n0 — чистые цвета, 100 — почти сплошная дымка.\nВ минусе — ещё и без приглушения: под стеклом сочные, яркие цвета.", "Дымка поверх цвета; в минусе — сочнее"),
            ("fill", "Заливка", 20.0, 100.0, 62.0, "%", "Насколько плотное стекло у всех виджетов (и живое, и изморозь).\n100% — сплошная плитка, ничего не просвечивает; 20% — почти прозрачное.", "Плотность стекла без акрила"),
        ] {
            let v = app.st.num("app", key).unwrap_or(def) as f32;
            let (s, ny) = u.row(p, r(q.x, y, q.w, 0.0), &app.st.tr(name), &app.st.tr(sub), &app.st.tr(tip), 222.0, 20.0);
            let (n, done) = u.slider(p, id(key), r(s.x, s.y, 170.0, 20.0), v, lo, hi);
            if let Some(n) = n { app.st.set("app", key, (n as i64).into()); app.restyle(); }
            if done || (n.is_some() && !u.down) { app.st.save(); }
            p.text(r(s.x + 176.0, s.y, 46.0, 20.0), &format!("{}{unit}", n.unwrap_or(v) as i64), p.dim, TEXT, Font::Ui, Al::Right);
            y = ny;
        }
        y
    }
}
thread_local! { static SLIDE: Cell<bool> = const { Cell::new(false) }; }
/// У кого двойной клик что-то открывает.
const DOUBLE: &[&str] = &["analog", "battery", "claude", "clock", "currency", "gpu", "lyrics", "meteoclock", "network", "ping", "player", "processes", "system", "volume", "weather", "worldclock"];
/// «Тема» для всех виджетов, копий и окон.
pub fn theme_all(app: &mut App, t: &str) {
    app.st.set("app", "theme", t.into());
    let keys: Vec<&'static str> = app.wins.iter().map(|w| w.w.key()).chain(app.hidden.iter().map(|w| w.key())).collect();
    for k in keys { app.st.set(k, "theme", t.into()); }
    app.st.save();
    app.restyle();
}

// ---------- набор копий ----------
pub fn open_set(app: &mut App, base: &str) {
    let name = format!("set:{base}");
    if let Some(p) = app.panes.iter_mut().find(|p| p.name == name) { win::front(p.hwnd); return; }
    let Some(base) = COPYABLE.iter().find(|b| **b == base) else { return };
    let mut s = SetWindow { base, shots: vec![], k: 1.0, rows: 1 };
    s.rows = s.keys(app).len().div_ceil(3).max(1);
    let h = s.height();
    app.open_pane(Box::new(s), Kind::Window, (812.0, h), (812.0, h.min(420.0)), None);
}
struct SetWindow { base: &'static str, shots: Vec<Stage>, k: f32, rows: usize }
impl SetWindow {
    fn keys(&self, app: &App) -> Vec<String> { std::iter::once(self.base.to_string()).chain(app.copies(self.base).iter().map(|n| format!("{}_{n}", self.base))).chain(std::iter::once(String::new())).collect() }
    fn height(&self) -> f32 { 18.0 + 52.0 + 14.0 + self.rows.min(2) as f32 * 208.0 - 12.0 + 14.0 + 16.0 + 22.0 }
    fn texts(&self) -> [&'static str; 5] {
        match self.base {
            "photo" => ["Фото", "Каждая фоторамка — отдельный виджет: свои фото, размер и место", "Добавить фоторамку", "Ещё один виджет со своими фото", "Правый клик по виджету на столе — его фото, интервал и «Листать: кликом или свайпом»"],
            "gif" => ["Гифки", "Каждая гифка — отдельный виджет: свои гифки, размер и место", "Добавить гифку", "Ещё один виджет со своими гифками", "Правый клик по виджету на столе — его гифки, интервал и «Листать: кликом или свайпом»"],
            _ => ["Папки", "Каждая папка — отдельный виджет: свои ярлыки, размер и место", "Добавить папку", "Ещё одна папка со своими ярлыками", "Перетащи ярлыки и файлы на папку на столе; правый клик — размер, название, добавить"],
        }
    }
}
impl Body for SetWindow {
    fn name(&self) -> String { format!("set:{}", self.base) }
    fn title(&self, app: &App) -> String { app.st.tr(self.texts()[0]) }
    fn caption(&self) -> f32 { 60.0 }
    fn every(&self) -> Option<Duration> { Some(Duration::from_secs(2)) }
    fn closing(&mut self, app: &mut App) { for s in &mut self.shots { s.release(app); } }
    fn prepare(&mut self, app: &mut App) {
        let keys = self.keys(app);
        let n = keys.len() - 1;
        for s in self.shots.iter_mut().skip(n) { s.release(app); }
        self.shots.resize_with(n, Stage::default);
        let dark = app.dark_windows();
        for (s, k) in self.shots.iter_mut().zip(&keys) { s.prepare(app, k, 222.0, 112.0, 0.8, self.k, dark); }
    }
    fn paint(&mut self, u: &mut Ui, p: &Paint, app: &mut App) {
        self.k = u.scale;
        background(p, app);
        let t = self.texts().map(|s| app.st.tr(s));
        let keys = self.keys(app);
        p.text(r(22.0, 18.0, 600.0, 36.0), &t[0], p.fg, 26.0, Font::Semi, Al::Left);
        let on = keys.iter().filter(|k| app.find(k).is_some()).count();
        p.text(r(22.0, 53.0, 700.0, 18.0), &app.st.trf("На рабочем столе {} из {}", &[&on.to_string(), &(keys.len() - 1).to_string()]), p.dim, 12.0, Font::Ui, Al::Left);
        let hw = u.hwnd;
        if head_button(u, p, id("close"), p.card.w - 18.0, 18.0, "close", "", false, &app.st.tr("Закрыть")).1 { win::close(hw); }
        let base = self.base;
        u.scroll(p, id("set"), r(22.0, 84.0, 3.0 * 256.0 - 12.0 + 12.0, p.card.h - 84.0 - 52.0), |u, a| {
            for (n, key) in keys.iter().enumerate() {
                let q = r(a.x + (n % 3) as f32 * 256.0, a.y + (n / 3) as f32 * 208.0, 244.0, 196.0);
                if key.is_empty() { // «добавить ещё»
                    let z = u.zone(id("add"), q);
                    let b = r(q.x + 1.0, q.y + 1.0, q.w - 2.0, q.h - 2.0);
                    p.round(b, 20.0, tile_cols(p, z.hot).0);
                    p.dash(&p.join(&p.slab(b, 20.0), &p.slab(b, 20.0), false), white(if p.dark { 90.0 } else { 210.0 }), 1.4);
                    let (c, rad) = ((q.cx(), q.cy() - 22.0), if z.hot { 26.0 } else { 24.0 });
                    p.dot(c, rad + 8.0, alpha(p.accent, if z.hot { 60.0 } else { 35.0 }));
                    p.dot(c, rad, p.accent);
                    p.line((c.0 - 9.0, c.1), (c.0 + 9.0, c.1), [1.0; 4], 2.6, false);
                    p.line((c.0, c.1 - 9.0), (c.0, c.1 + 9.0), [1.0; 4], 2.6, false);
                    p.text(r(q.x, c.1 + 36.0, q.w, 22.0), &t[2], p.fg, 15.0, Font::Semi, Al::Center);
                    p.block(r(q.x + 16.0, c.1 + 58.0, q.w - 32.0, 34.0), &t[3], p.dim, 12.0, Font::Ui, Al::Center, false);
                    if z.click { u.defer(move |a| a.add_copy(base, None)); }
                    continue;
                }
                let zc = u.zone(idn("card", n), q);
                tile(p, q, 20.0, zc.hot || q.has(u.m), 0.8);
                self.shots[n].paint(u, p, r(q.x + 11.0, q.y + 10.0, 222.0, 112.0), 14.0);
                let on = app.find(key).is_some();
                let y = q.y + 132.0;
                let mut right = q.right() - 14.0 - 52.0;
                let zs = u.switch(p, idn("sw", n), right, y + 11.0, on, true);
                if key != base {
                    right -= 42.0;
                    let z = u.pill(p, idn("del", n), r(right, y + 10.0, 32.0, 32.0), "", false);
                    let c = (right + 16.0, y + 26.0);
                    p.line((c.0 - 4.0, c.1 - 4.0), (c.0 + 4.0, c.1 + 4.0), p.fg, 1.4, false);
                    p.line((c.0 - 4.0, c.1 + 4.0), (c.0 + 4.0, c.1 - 4.0), p.fg, 1.4, false);
                    u.hint(idn("del", n), z, &app.st.tr("Удалить этот виджет"));
                    if z.click { let k = key.clone(); u.defer(move |a| a.remove_copy(&k)); }
                }
                if zs || zc.click { let k = key.clone(); u.defer(move |a| a.toggle(&k)); }
                let (name, w) = (info(app, base).0, right - 10.0 - q.x - 16.0);
                let name = if key == base { name } else { format!("{name} {}", key.rsplit('_').next().unwrap_or("")) };
                icons::tile(p, base, q.x + 16.0, y, 22.0);
                p.text(r(q.x + 46.0, y, w - 30.0, 22.0), &name, p.fg, 15.0, Font::Semi, Al::Left);
                let st = &app.st;
                let s = app.wins.iter().map(|w| &w.w).chain(app.hidden.iter()).find(|w| w.key() == key).map(|w| w.summary(st)).unwrap_or_default();
                p.crop(r(q.x + 16.0, y + 22.0, w, 34.0), || { p.block(r(q.x + 16.0, y + 23.0, w, 34.0), &s, p.dim, 12.0, Font::Ui, Al::Left, false); });
            }
            a.y + keys.len().div_ceil(3) as f32 * 208.0 - 12.0
        });
        p.text(r(22.0, p.card.h - 40.0, p.card.w - 44.0, 18.0), &t[4], p.dim, 12.0, Font::Ui, Al::Left);
    }
}

/// Содержимое окна для проверочного снимка.
pub fn body(app: &App, sec: &str) -> (Box<dyn Body>, (f32, f32)) {
    let ed = sec == "editor";
    if let Some(n) = SECTIONS.iter().position(|x| x.0 == if ed { "themes" } else { sec }) { GO.set(Some(n)); }
    let mut c = Catalog::new(app);
    if ed { c.themes.edit(); }
    (Box::new(c), (1411.0, 880.0))
}
pub fn set_body(app: &App, base: &str) -> (Box<dyn Body>, (f32, f32)) {
    let mut s = SetWindow { base: COPYABLE.iter().find(|b| **b == base).copied().unwrap_or("photo"), shots: vec![], k: 1.0, rows: 1 };
    s.rows = s.keys(app).len().div_ceil(3).max(1);
    let h = s.height();
    (Box::new(s), (812.0, h))
}
