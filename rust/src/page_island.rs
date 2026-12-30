//! Раздел «Остров»: что показывать, как выглядит, программа острова.
use crate::{agents, app::*, icons, island_link as link, kit::*, paint::*, ui::*};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const EVENTS: [(&str, &str, &str, &str); 5] = [
    ("weather_idle", "Погода", "Пилюля слева от острова", "Маленькая пилюля с погодой слева от острова; клик — по часам."),
    ("calls", "Звонки", "Discord, Telegram, Zoom", "Discord, Telegram, Zoom…: время звонка, кто говорит, кнопка «сбросить»."),
    ("notifications", "Уведомления", "От кого и первая строка", "Telegram, Discord и другие: от кого и первая строка."),
    ("privacy", "Микрофон", "Точка, пока он пишет", "Оранжевая точка, пока какая-то программа пишет с микрофона."),
    ("layout_toast", "Раскладка", "Когда меняешь язык ввода", "Короткое «RU · Русский», когда меняешь язык ввода."),
];
const ABOUT: &str = "Остров показывает, чем занят помощник: думает, правит файл, ждёт твоего ответа. Хук передаёт только это — без текста разговора и содержимого файлов.";
const HOW: &str = "Остров берёт их из уведомлений Windows. Telegram туда сам не пишет — включи в нём: Настройки → Уведомления и звуки → Использовать уведомления Windows. В Discord: Настройки → Уведомления → Включить уведомления на рабочем столе.";
const LOOK: [(&str, f64); 3] = [("blur", 6.0), ("haze", 50.0), ("fill", 62.0)];
#[derive(Default)]
pub struct IslandPage {
    sel: String, cfg: Map<String, Value>, at: Option<Instant>, found: bool, program: bool, running: bool, note: String, until: Option<Instant>,
    agents: Vec<(bool, bool)>, err: HashMap<&'static str, String>, keys: bool, sizes: Value, pics: HashMap<String, Option<Img>>,
}
impl IslandPage {
    pub fn new(_app: &App) -> IslandPage { IslandPage { sel: "calls".into(), ..Default::default() } }
    fn load(&mut self, app: &App) {
        if self.at.is_some_and(|t| t.elapsed() < Duration::from_millis(900)) { return; }
        self.at = Some(Instant::now());
        self.found = link::folder(&app.st).is_some();
        self.cfg = link::read(&app.st);
        self.running = link::running();
        if self.until.is_none_or(|t| Instant::now() > t) { self.program = link::program(&app.st); self.note = if self.program && !self.running { app.st.tr("запустится с Windows") } else { String::new() }; }
        self.agents = agents::ORDER.iter().map(|a| (agents::installed(a.0), agents::connected(a.0))).collect();
        if self.sizes.is_null() { self.sizes = std::fs::read(app.st.root.join("island_previews/sizes.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(json!({})); }
    }
    fn put(&mut self, app: &App, k: &str, v: Value) { link::put(&app.st, k, v); self.at = None; self.load(app); }
    fn flag(&self, k: &str, or: bool) -> bool { self.cfg.get(k).and_then(|v| v.as_bool()).unwrap_or(or) }
    fn follow(&self) -> bool { self.flag("follow_widgets", true) }
    /// Стекло острова: своё или как у виджетов.
    fn look(&self, app: &App) -> Map<String, Value> {
        let src = if self.follow() { app.st.section("app") } else { self.cfg.get("look").cloned().unwrap_or(json!({})) };
        let mut m = Map::new();
        let g = |k: &str, d: Value| src.get(k).filter(|v| !v.is_null()).cloned().unwrap_or(d);
        m.insert("acrylic".into(), g("acrylic", true.into()));
        for (k, d) in LOOK { m.insert(k.into(), g(k, (d as i64).into())); }
        m.insert("theme".into(), g("theme", "dark".into()));
        m
    }
    fn put_look(&mut self, app: &App, k: &str, v: Value) { if self.follow() { return; } let mut l = self.look(app); l.insert(k.into(), v); self.put(app, "look", Value::Object(l)); }
    /// Поле «горячая клавиша» ждёт сочетание.
    pub fn key(&mut self, vk: u16, app: &App) -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        if !self.keys { return false; }
        if vk == VK_ESCAPE.0 { self.keys = false; return true; }
        let name = match vk { 0x30..=0x39 | 0x41..=0x5a => (vk as u8 as char).to_ascii_lowercase().to_string(), 0x70..=0x87 => format!("f{}", vk - 0x6f), _ => return true };
        let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        let mods: Vec<&str> = [("ctrl", held(VK_CONTROL)), ("alt", held(VK_MENU)), ("shift", held(VK_SHIFT)), ("win", held(VK_LWIN) || held(VK_RWIN))].iter().filter(|m| m.1).map(|m| m.0).collect();
        if !mods.is_empty() { self.put(app, "hotkey", format!("{}+{name}", mods.join("+")).into()); self.keys = false; }
        true
    }
    fn pretty(&self) -> String {
        let k = self.cfg.get("hotkey").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("ctrl+alt+i").to_lowercase();
        k.split('+').map(|k| if k.chars().count() == 1 || (k.starts_with('f') && k[1..].chars().all(|c| c.is_ascii_digit())) { k.to_uppercase() } else { let mut c = k.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect::<Vec<_>>().join(" + ")
    }
    fn agent_state(&self, app: &App, n: usize, long: bool) -> String {
        let a = agents::ORDER[n].0;
        if let Some(e) = self.err.get(a) { return e.clone(); }
        let (have, on) = self.agents.get(n).copied().unwrap_or((false, false));
        app.st.tr(if !have { "не установлен" } else if !on { "установлен" } else { match a { "codex" if long => "подключён — в Codex один раз подтверди хук командой /hooks", "antigravity" if long => "подключён — с новой задачи (не видно — перезапусти Antigravity)", _ => "подключён" } })
    }
    fn item(&mut self, u: &mut Ui, p: &Paint, x: f32, y: f32, key: &str, t: &str, sub: &str, on: bool, live: bool, tip: &str) -> bool {
        let i = id(key) ^ id("isl");
        let z = row(u, p, i, x, y, 262.0, Row { now: self.sel == key, h: Some(52.0), ..Row::new(t, "") }, |p, q| tile_of(p, key, q));
        // подпись короче строки: справа тумблер
        if u.visible(r(x, y, 262.0, 52.0)) { let _ = sub; }
        u.hint(i, z, tip);
        if z.click { self.sel = key.into(); }
        let mut c = false;
        p.clip(None, r(x, y, 262.0, 52.0), if live { 1.0 } else { 0.45 }, None, || c = u.switch(p, i ^ 7, x + 202.0, y + 11.0, on, live));
        c
    }
    pub fn paint(&mut self, u: &mut Ui, p: &Paint, app: &mut App, b: R) {
        self.load(app);
        if !self.found { p.text(r(b.x, b.y, b.w, 20.0), &app.st.tr("Динамический остров не найден рядом с виджетами."), p.dim, TEXT, Font::Ui, Al::Left); return; }
        let c = three(u, p, b, 350.0);
        let (mut title, mut desc, mut chip, mut item_on) = (String::new(), String::new(), String::new(), true);
        u.scroll(p, id("isl-list"), r(c.list.x, c.list.y, c.list.w, c.list.h), |u, a| {
            let mut y = group(p, a.x, a.y, &app.st.tr("Что показывать на острове")) - 4.0;
            y = group(p, a.x, y, &app.st.tr("События"));
            let mut go = |s: &mut Self, u: &mut Ui, y: f32, key: &str, t: String, sub: String, on: bool, live: bool, tip: String, about: String, state: Option<String>| {
                let click = s.item(u, p, a.x, y, key, "", &sub, on, live, &tip);
                p.text(r(a.x + 44.0, y + 7.0, 152.0, 20.0), &t, p.fg, 14.0, Font::Ui, Al::Left);
                p.text(r(a.x + 44.0, y + 27.0, 152.0, 18.0), &sub, p.dim, 11.0, Font::Ui, Al::Left);
                if s.sel == key { (title, desc, item_on) = (t, about, on); chip = state.unwrap_or_else(|| app.st.tr(if on { "Показывается" } else { "Выключено" })); }
                click
            };
            for (k, t, s, tip) in EVENTS {
                let on = self.flag(k, true);
                let tip = app.st.tr(tip);
                let about = if k == "notifications" { format!("{tip} {}", app.st.tr(HOW)) } else { tip.clone() };
                if go(self, u, y, k, app.st.tr(t), app.st.tr(s), on, true, tip, about, None) { self.put(app, k, (!on).into()); }
                y += 54.0;
            }
            y = group(p, a.x, y, &app.st.tr("AI-помощники"));
            let on = self.flag("agents", true);
            let (tip, about) = (app.st.tr("Выкл — помощники на острове не появляются (подключение остаётся)."), app.st.tr(ABOUT));
            if go(self, u, y, "agents", app.st.tr("Все помощники"), app.st.tr("Показывать на острове"), on, true, tip.clone(), format!("{tip} {about}"), None) { self.put(app, "agents", (!on).into()); }
            y += 54.0;
            for (n, (k, t)) in agents::ORDER.into_iter().enumerate() {
                let (have, on) = self.agents[n];
                let tip = app.st.tr("Вкл — в настройки помощника добавятся хуки (прежний файл сохранится копией рядом).\nВыкл — наши хуки убираются, чужие остаются.");
                let (s, long) = (self.agent_state(app, n, false), self.agent_state(app, n, true));
                if go(self, u, y, k, t.into(), s, on, have || on, tip.clone(), format!("{about} {}", tip.replace('\n', " ")), Some(long)) {
                    let done = if on { agents::disconnect(k) } else { agents::connect(k) };
                    if done.is_err() { self.err.insert(k, app.st.tr("не вышло: файл настроек помощника не читается")); } else { self.err.remove(k); }
                    self.at = None;
                }
                y += 54.0;
            }
            y
        });
        // ---------- середина ----------
        let m = c.mid;
        let (fill, line) = tile_cols(p, false);
        let bar = |y: f32, h: f32| { let q = r(m.x + 0.5, y + 0.5, m.w - 1.0, h - 1.0); p.round(q, 20.0, fill); p.bevel(&p.slab(q, 20.0), q, 0.8); p.frame(q, 20.0, line, 1.0); };
        bar(m.y, 54.0);
        let t = app.st.tr("Показывать остров");
        p.text(r(m.x + 18.0, m.y, 300.0, 54.0), &t, p.fg, 15.0, Font::Semi, Al::Left);
        p.text(r(m.x + 30.0 + text_w(&t, Font::Semi, 15.0), m.y, 200.0, 54.0), &self.pretty(), p.dim, TEXT, Font::Ui, Al::Left);
        let on = self.flag("enabled", true);
        if u.switch(p, id("isl-on"), m.right() - 68.0, m.y + 12.0, on, self.program) { self.put(app, "enabled", (!on).into()); }
        let dh = layout(&desc, Font::Ui, 13.0, m.w, true, false).h;
        let bottom = 38.0 + dh + 12.0 + 52.0;
        let q = r(m.x, m.y + 66.0, m.w, (m.h - 66.0 - 12.0 - bottom).max(200.0));
        self.scene(p, app, q, on && self.program, item_on);
        let y = head(p, m.x, q.bottom() + 12.0, m.w, &title, &chip, &desc) + 12.0;
        bar(y, 52.0);
        p.text(r(m.x + 18.0, y, 200.0, 52.0), &app.st.tr("Язык"), p.fg, TEXT, Font::Ui, Al::Left);
        let names: Vec<String> = std::iter::once(app.st.tr("Авто")).chain(crate::catalog::LANGS.iter().map(|l| l.1.to_string())).collect();
        let now = self.cfg.get("lang").and_then(|v| v.as_str()).and_then(|l| crate::catalog::LANGS.iter().position(|x| x.0 == l)).map(|n| n + 1).unwrap_or(0);
        let w = Ui::seg_w(&names).min(m.w - 100.0);
        if let Some(n) = u.seg(p, id("isl-lang"), m.right() - 16.0 - w, y + 10.0, w, &names, now, true) { self.put(app, "lang", if n == 0 { Value::Null } else { crate::catalog::LANGS[n - 1].0.into() }); }
        // ---------- справа ----------
        u.scroll(p, id("isl-opts"), c.opts, |u, q| {
            let (x, w) = (q.x, q.w);
            let tr = |s: &str| app.st.tr(s);
            let mut y = options(u, p, id("i1"), x, q.y, w, &tr("Программа"), &tr("Всё применяется сразу — остров подхватывает изменения сам."), |u, q| {
                let (s, y) = u.row(p, q, &tr("Динамический остров"), "", &tr("Выкл — остров закрывается и больше не запускается с Windows: остаются только виджеты.\nВкл — запускается сейчас и снова с Windows."), 52.0, 30.0);
                if u.switch(p, id("isl-prog"), s.x, s.y, self.program, true) {
                    self.program = !self.program;
                    link::set_program(&app.st, self.program);
                    self.note = tr(if self.program { "запускается…" } else { "выключен — остались только виджеты" });
                    self.until = Some(Instant::now() + Duration::from_secs(6));
                }
                if self.note.is_empty() { y } else { note(p, q.x, y - 4.0, q.w, &self.note) }
            });
            y = options(u, p, id("i2"), x, y, w, &tr("Вид"), "", |u, q| {
                let mut y = q.y;
                for (k, t, def, tip) in [
                    ("always", "Всегда показывать", true, "Время всегда в центре острова, наведёшь — и дата; музыка и другие дела — каплями справа, клик по капле — в центр. Выкл — остров прячется, пока нечего показать."),
                    ("line", "Линия", false, "Свёрнутый остров — тонкая полоска вверху экрана. Смахни остров вверх — свернётся в линию, нажми на линию — раскроется. Звонки, уведомления и вопросы помощника всё равно показываются целиком."),
                    ("on_streams", "Видно в стримах", false, "Обычно остров прячется от снимков экрана — так живой акрил видит, что под ним;\nпри PrtSc и Win+Shift+S он показывается сам.\nВключи, чтобы остров было видно в демонстрации экрана Discord, OBS и записи экрана.\nТогда стекло берётся из окна под островом (обновляется чуть реже)."),
                ] {
                    let (s, ny) = u.row(p, r(q.x, y, q.w, 0.0), &tr(t), "", &tr(tip), 52.0, 30.0);
                    let on = self.flag(k, def);
                    if u.switch(p, id(k), s.x, s.y, on, true) { self.put(app, k, (!on).into()); }
                    y = ny;
                }
                y
            });
            y = options(u, p, id("i3"), x, y, w, &tr("Стекло"), "", |u, q| {
                let follow = self.follow();
                let l = self.look(app);
                let (s, mut y) = u.row(p, q, &tr("Как у виджетов"), "", &tr("Брать акрил, размытие, замутнение и тему из раздела «Виджеты».\nВыключи — и настраивай остров отдельно."), 52.0, 30.0);
                if u.switch(p, id("follow"), s.x, s.y, follow, true) { if follow && !self.cfg.contains_key("look") { self.put(app, "look", Value::Object(l.clone())); } self.put(app, "follow_widgets", (!follow).into()); }
                let acr = l["acrylic"].as_bool().unwrap_or(true);
                let (s, ny) = u.row(p, r(q.x, y, q.w, 0.0), &tr("Акрил"), "", &tr("Вкл — под островом размыто то, что за ним. Выкл — простая капсула («Заливка»)."), 52.0, 30.0);
                y = ny;
                if u.switch(p, id("i-acr"), s.x, s.y, acr, !follow) { self.put_look(app, "acrylic", (!acr).into()); }
                for (k, t, lo, hi, unit, tip) in [("blur", "Размытие", 0.0, 10.0, "", "0 — почти чётко, 10 — сплошные мягкие пятна."), ("haze", "Замутнение", -50.0, 100.0, "%", "0 — прозрачнее, 100 — почти сплошное стекло.\nВ минусе — сочные, яркие цвета под стеклом."), ("fill", "Заливка", 20.0, 100.0, "%", "Плотность капсулы без акрила. 100% — сплошная.")] {
                    let live = !follow && (k != "fill" || !acr);
                    let v = l[k].as_f64().unwrap_or(0.0) as f32;
                    if let Some(n) = slider_row(u, p, id(k) ^ 3, r(q.x, y, q.w, 0.0), &tr(t), &tr(tip), v, lo, hi, unit, live) { self.put_look(app, k, (n as i64).into()); }
                    y += 52.0;
                }
                p.text(r(q.x, y, q.w, 18.0), &tr("Тема"), p.fg, TEXT, Font::Ui, Al::Left);
                let names = [tr("Авто"), tr("Тёмная"), tr("Светлая")];
                let now = ["auto", "dark", "light"].iter().position(|t| l["theme"] == *t).unwrap_or(1);
                p.clip(None, r(q.x, y, q.w, 60.0), if follow { 0.45 } else { 1.0 }, None, || if let Some(n) = u.seg(p, id("i-theme"), q.x, y + 24.0, q.w, &names, now, !follow) { self.put_look(app, "theme", ["auto", "dark", "light"][n].into()); });
                y + 66.0
            });
            y = options(u, p, id("i4"), x, y, w, &tr("Размер текста"), "", |u, q| {
                let v = self.cfg.get("font_scale").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32;
                if let Some(n) = slider_row(u, p, id("i-font"), r(q.x, q.y - 22.0, q.w, 0.0), "", &tr("Крупнее текст — капсула чуть шире, чтобы всё влезало."), v, 80.0, 140.0, "%", true) { let n = (n / 5.0).round() as i64 * 5; if n != v as i64 { self.put(app, "font_scale", n.into()); } }
                q.y + 30.0
            });
            options(u, p, id("i5"), x, y, w, &tr("Горячая клавиша"), "", |u, q| {
                let (s, y) = u.row(p, q, &tr("Спрятать / вернуть"), "", &tr("Спрятать / вернуть остров. Щёлкни по полю и нажми новое сочетание: Ctrl, Alt, Shift или Win и латинская буква, цифра или F1–F24."), 150.0, 32.0);
                let z = u.zone(id("i-hot"), s);
                if z.hit { self.keys = true; u.focus = 0; } else if u.hit && !z.held { self.keys = false; }
                p.round(s, 10.0, if p.dark { white(24.0) } else { alpha(rgb(0x141828), 14.0) });
                if self.keys { p.frame(r(s.x + 0.5, s.y + 0.5, s.w - 1.0, s.h - 1.0), 10.0, p.accent, 1.0); }
                p.text(r(s.x + 10.0, s.y, s.w - 20.0, s.h), &if self.keys { "…".into() } else { self.pretty() }, p.fg, 13.0, Font::Ui, Al::Left);
                note(p, q.x, y, q.w, &tr("Сочетание не срабатывает — значит, оно занято другой программой: выбери другое."))
            }) - 12.0
        });
    }
    fn scene(&mut self, p: &Paint, app: &App, q: R, shown: bool, item: bool) {
        stage(p, q);
        p.clip_round(q, 18.0, || p.round(r(q.x, q.y, q.w, 6.0), 0.0, if p.dark { [0.0, 0.0, 0.0, 60.0 / 255.0] } else { white(120.0) }));
        let look = self.look(app);
        let dark = match look["theme"].as_str() { Some("light") => false, Some("dark") => true, _ => p.dark };
        let key = if self.sel == "agents" { "claude" } else { self.sel.as_str() };
        let s = &self.sizes[key];
        let kinds: Vec<(&str, f32, f32)> = ["small", "big"].into_iter().filter_map(|k| Some((k, s[k][0].as_f64()? as f32, s[k][1].as_f64()? as f32))).collect();
        if kinds.is_empty() { return; }
        let total = kinds.iter().map(|k| k.1).sum::<f32>() + 48.0 * (kinds.len() - 1) as f32;
        let tall = kinds.iter().map(|k| k.2).fold(0.0, f32::max);
        let k = 1.3f32.min((q.w - 48.0) / total);
        let mut x = q.cx() - total * k / 2.0;
        let y0 = q.y + (q.h - tall * k) / 2.0 - 12.0;
        for (kind, w, h) in &kinds {
            let c = r(x, y0 + (tall - h) * k / 2.0, w * k, h * k);
            let lang = app.st.lang().to_string();
            let pic = [lang.as_str(), "ru"].into_iter().map(|l| format!("{key}_{l}_{}_{kind}.png", if dark { "dark" } else { "light" })).find(|n| self.pics.entry(n.clone()).or_insert_with(|| crate::pic::file(&app.st.root.join("island_previews").join(n).to_string_lossy(), 2000).map(Img::new)).is_some());
            p.clip(None, r(c.x - 4.0, c.y - 4.0, c.w + 8.0, c.h + 8.0), if shown { 1.0 } else { 0.4 }, None, || {
                capsule(p, app, c, dark);
                if let Some(i) = pic.as_ref().and_then(|n| self.pics[n].as_ref()) { p.image_at(i, c, None, if item { 1.0 } else { 0.45 }); }
            });
            let t = app.st.tr(if kinds.len() < 2 { "Так выглядит на острове" } else if *kind == "small" { "Свёрнутый" } else { "Развёрнутый" });
            p.text(r(c.x - 20.0, c.bottom() + 12.0, c.w + 40.0, 18.0), &t, if p.dark { white(200.0) } else { alpha(rgb(0x1e1e28), 190.0) }, 12.0, Font::Ui, Al::Center);
            x += w * k + 48.0;
        }
    }
}
fn capsule(p: &Paint, app: &App, q: R, dark: bool) {
    let rad = (q.h / 2.0).min(30.0);
    p.round(q, rad, if dark { alpha(rgb(0x0a0a0e), 215.0) } else { alpha(rgb(0xf2f2f6), 225.0) });
    let l = app.look;
    let g = p.slab(q, rad);
    if let Some(c) = &l.custom { crate::page_themes::fill_spec(p, &g, q, &c.fill, crate::skins::FILL_MAX); } else { let (a, b) = l.tint(dark); if a[3] > 0.0 { p.shade(q, rad, (q.x, q.y), (q.right(), q.bottom()), &[(0.0, a), (1.0, b)]); } }
    p.bevel(&g, q, 0.6);
    let (c, at, w) = l.rim(dark);
    p.stroke_grad(&g, (q.x, q.y), (q.x, q.bottom()), &(0..4).map(|i| (at[i], c[i])).collect::<Vec<_>>(), w);
}
/// Подпись слева, число справа, ползунок под ними.
fn slider_row(u: &mut Ui, p: &Paint, i: u64, q: R, t: &str, tip: &str, v: f32, lo: f32, hi: f32, unit: &str, live: bool) -> Option<f32> {
    let mut out = None;
    p.clip(None, r(q.x - 2.0, q.y, q.w + 4.0, 46.0), if live { 1.0 } else { 0.45 }, None, || {
        p.text(r(q.x, q.y, q.w, 18.0), t, p.fg, TEXT, Font::Ui, Al::Left);
        if live { out = u.slider(p, i, r(q.x, q.y + 22.0, q.w - if t.is_empty() { 50.0 } else { 0.0 }, 20.0), v, lo, hi).0; } else { let z = Ui { m: (-1e4, -1e4), ..Default::default() }; let mut z = z; z.slider(p, i, r(q.x, q.y + 22.0, q.w, 20.0), v, lo, hi); }
        p.text(if t.is_empty() { r(q.x, q.y + 22.0, q.w, 20.0) } else { r(q.x, q.y, q.w, 18.0) }, &format!("{}{unit}", out.unwrap_or(v) as i64), p.dim, TEXT, Font::Ui, Al::Right);
    });
    let hot = r(q.x, q.y, q.w, 44.0).has(u.m);
    if hot && !tip.is_empty() { u.hint(i, Zone { hot: true, ..Default::default() }, tip); }
    out
}
fn tile_of(p: &Paint, key: &str, q: R) {
    match key { "weather_idle" => return icons::tile(p, "weather", q.x, q.y, 22.0), "claude" => return icons::tile(p, "claude", q.x, q.y, 22.0), _ => {} }
    let (a, b) = match key { "calls" => (0x4cd964, 0x1fa34a), "notifications" => (0x5ab8ff, 0x2c7bea), "privacy" => (0xffa24c, 0xf2742d), "layout_toast" => (0x8a6cff, 0x5b3fe0), "agents" => (0xc084fc, 0x5b3fd6), "codex" => (0x4b5263, 0x262a36), _ => (0x5ed39b, 0x22a06b) };
    p.shade(q, q.w * 0.26, (q.x, q.y), (q.x, q.bottom()), &[(0.0, rgb(a)), (1.0, rgb(b))]);
    let (w, c) = (q.w, [1.0; 4]);
    let at = |x: f32, y: f32| (q.x + w * x, q.y + w * y);
    // квадратичная кривая через кубическую
    let quad = |a: (f32, f32), m: (f32, f32), b: (f32, f32)| [(a.0 + (m.0 - a.0) * 2.0 / 3.0, a.1 + (m.1 - a.1) * 2.0 / 3.0), (b.0 + (m.0 - b.0) * 2.0 / 3.0, b.1 + (m.1 - b.1) * 2.0 / 3.0), b];
    match key {
        "calls" => p.stroke(&p.path(at(0.22, 0.62), &[quad(at(0.22, 0.62), at(0.5, 0.28), at(0.78, 0.62))], &[], false), c, w * 0.16),
        "notifications" => {
            p.fill(&p.path(at(0.22, 0.68), &[quad(at(0.22, 0.68), at(0.3, 0.58), at(0.3, 0.45)), [at(0.3, 0.18), at(0.7, 0.18), at(0.7, 0.45)], quad(at(0.7, 0.45), at(0.7, 0.58), at(0.78, 0.68))], &[], true), c);
            p.dot(at(0.5, 0.76), w * 0.08, c);
        }
        "privacy" => { p.round(r(q.x + w * 0.38, q.y + w * 0.18, w * 0.24, w * 0.42), w * 0.12, c); p.stroke(&p.arc(r(q.x + w * 0.27, q.y + w * 0.3, w * 0.46, w * 0.42), 0.0, 180.0), c, w * 0.07); p.line(at(0.5, 0.72), at(0.5, 0.84), c, w * 0.07, false); }
        "layout_toast" => { p.frame(r(q.x + w * 0.16, q.y + w * 0.3, w * 0.68, w * 0.42), w * 0.08, c, w * 0.07); for i in 0..4 { p.round(r(q.x + w * (0.25 + i as f32 * 0.14), q.y + w * 0.4, w * 0.07, w * 0.07), 0.0, c); } p.round(r(q.x + w * 0.32, q.y + w * 0.56, w * 0.36, w * 0.07), 0.0, c); }
        _ => { let s = 0.34; let m = at(0.5, 0.5); let v = [at(0.5, 0.5 - s), at(0.5 + s, 0.5), at(0.5, 0.5 + s), at(0.5 - s, 0.5), at(0.5, 0.5 - s)]; p.fill(&p.path(v[0], &[quad(v[0], m, v[1]), quad(v[1], m, v[2]), quad(v[2], m, v[3]), quad(v[3], m, v[4])], &[], true), c); }
    }
}
