//! Настройки → «Ключи API»: каждый вписывает свои ключи Spotify, Яндекс Погоды и OpenWeatherMap.
//! Ключи на экране всегда точками: окно могут показывать на стриме.
use crate::{app::*, kit::*, paint::*, spotify, ui::*, win, wx};
use std::time::Instant;
struct Site { key: &'static str, id: u32, name: &'static str, what: &'static str, hint: &'static str, url: &'static str }
const SITES: [Site; 3] = [
    Site { key: "player", id: 2, name: "Spotify", what: "Лайки и «Дальше» в плеере. Создай приложение на сайте Spotify, вставь в него адрес возврата и скопируй оттуда Client ID (не Secret).", hint: "Client ID", url: "https://developer.spotify.com/dashboard" },
    Site { key: "weather", id: 20, name: "Яндекс Погода", what: "Погода от Яндекса. Ключ берётся в кабинете разработчика.", hint: "Ключ API", url: "https://yandex.ru/pogoda/b2b/console" },
    Site { key: "weather", id: 21, name: "OpenWeatherMap", what: "Бесплатный ключ. Новый начинает работать не сразу, бывает до пары часов.", hint: "Ключ API", url: "https://home.openweathermap.org/api_keys" },
];
#[derive(Default)]
pub struct KeysPage { saved: [String; 3], draft: [String; 3], logged: bool, at: Option<Instant>, copied: bool }
/// Похоже ли на ключ. Пустой — можно: так ключ убирают.
fn fits(n: usize, k: &str) -> bool { k.is_empty() || if n == 0 { k.len() == 32 && k.bytes().all(|b| b.is_ascii_hexdigit()) } else { wx::valid_key(k) } }
/// Ключ отдаём самому виджету — он знает, что с ним делать; виджет может быть и выключен.
fn with(app: &mut App, key: &str, f: impl FnOnce(&mut dyn crate::widgets::Widget, &mut crate::config::Store)) {
    if let Some(i) = app.find(key) { f(&mut *app.wins[i].w, &mut app.st); app.touched(i); }
    else if let Some(w) = app.hidden.iter_mut().find(|w| w.key() == key) { f(&mut **w, &mut app.st); }
}
impl KeysPage {
    /// Вход в Spotify и меню виджетов меняют ключи мимо этой страницы — перечитываем раз в секунду.
    fn read(&mut self, app: &App) {
        if self.at.is_some_and(|t| t.elapsed().as_millis() < 1000) { return; }
        self.at = Some(Instant::now());
        let api = spotify::Spotify { path: app.st.root.join("config.json"), w: app.st.words.clone() };
        self.logged = api.logged();
        let now = [api.client(), app.st.str("weather", "yandex_key", ""), app.st.str("weather", "owm_key", "")];
        for (n, k) in now.into_iter().enumerate() {
            if self.draft[n] == self.saved[n] { self.draft[n] = k.clone(); }
            self.saved[n] = k;
        }
    }
    pub fn paint(&mut self, u: &mut Ui, p: &Paint, app: &mut App, q: R) -> f32 {
        self.read(app);
        let mut y = q.y;
        for (n, s) in SITES.iter().enumerate() {
            let tr = |t: &str| app.st.tr(t);
            if n > 0 { p.line((q.x, y + 2.0), (q.right(), y + 2.0), alpha(p.fg, 26.0), 1.0, false); y += 16.0; }
            let (has, changed) = (!self.saved[n].is_empty(), self.draft[n] != self.saved[n]);
            let ok = fits(n, &self.draft[n]);
            p.text(r(q.x, y, q.w, 18.0), &tr(s.name), p.fg, 13.0, Font::Semi, Al::Left);
            let state = tr(if changed { "не сохранено" } else if n == 0 && has && self.logged { "вход выполнен" } else if has { "свой ключ вписан" } else { "ключа нет" });
            p.text(r(q.x, y, q.w, 18.0), &state, if has && !changed { if p.dark { GREEN } else { darker(GREEN, 1.6) } } else { p.dim }, TEXT, Font::Ui, Al::Right);
            y = note(p, q.x, y + 21.0, q.w, &tr(s.what)) - 2.0;
            if let Some(t) = u.edit(p, idn("api-key", n), r(q.x, y, q.w, 32.0), &self.draft[n], &tr(s.hint), true) { self.draft[n] = t.trim().to_string(); }
            y += 42.0;
            if !ok { y = note(p, q.x, y, q.w, &tr(if n == 0 { "Это не похоже на Client ID: в нём 32 знака, цифры и буквы от a до f." } else { "Это не похоже на ключ: ключ — одна строка без пробелов." })); }
            // кнопки в строку, не влезла — на следующую
            let mut b: Vec<(&str, String, bool)> = vec![];
            if changed && ok { b.push(("save", tr("Сохранить"), true)); }
            if changed { b.push(("undo", tr("Отмена"), false)); }
            if !changed && n == 0 && has { b.push(if self.logged { ("out", tr("Выйти из Spotify"), false) } else { ("in", tr("Войти в Spotify"), true) }); }
            if !changed && has { b.push(("del", tr("Убрать ключ"), false)); }
            b.push(("get", tr("Где взять"), false));
            if n == 0 { b.push(("copy", tr(if self.copied { "Адрес скопирован" } else { "Скопировать адрес возврата" }), false)); }
            let mut x = q.x;
            for (what, t, main) in b {
                let w = Ui::pill_w(&t).min(q.w);
                if x > q.x && x + w > q.right() { x = q.x; y += 40.0; }
                if u.pill(p, idn(what, n + 40), r(x, y, w, 32.0), &t, main).click { self.go(u, n, what); }
                x += w + 8.0;
            }
            y += 46.0;
        }
        y - 4.0
    }
    fn go(&mut self, u: &mut Ui, n: usize, what: &str) {
        let s = &SITES[n];
        match what {
            "get" => { win::open(s.url); }
            "copy" => self.copied = win::set_clipboard(spotify::REDIRECT),
            "undo" => self.draft[n] = self.saved[n].clone(),
            "in" => u.defer(|a| with(a, "player", |w, st| w.command(2, st))),
            "out" => { self.at = None; u.defer(|a| with(a, "player", |w, st| w.command(3, st))); }
            _ => {
                if what == "del" { self.draft[n].clear(); }
                let (new, t) = (self.saved[n].is_empty(), self.draft[n].clone());
                self.saved[n] = t.clone();
                self.at = None;
                u.defer(move |a| {
                    // вписали новый ключ погоды — значит, погоду хотят оттуда
                    if new && n > 0 { a.st.set("weather", "source", if n == 1 { "yandex" } else { "owm" }.into()); }
                    with(a, s.key, |w, st| w.answer(s.id, t, st));
                });
            }
        }
        u.live = true;
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn looks_like_key() {
        assert!(super::fits(0, "") && super::fits(0, "0123456789abcdef0123456789abcdef"));
        assert!(!super::fits(0, "0123456789abcdef") && !super::fits(0, "https://open.spotify.com/user/abc"));
        assert!(super::fits(2, "any-key-1") && !super::fits(1, "ключ с пробелом"));
    }
    /// Вписать, поменять и убрать ключ — через сами виджеты, на своей временной папке.
    #[test]
    fn keys_reach_widgets() {
        let get = |k: &str| crate::widgets::all().into_iter().find(|w| w.key() == k).unwrap();
        let d = std::env::temp_dir().join(format!("liquid-keys-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("config.json"), r#"{"spotify":{"client_id":"old","refresh_token":"r"},"todo":{"a":1}}"#).unwrap();
        let mut st = crate::config::Store::load();
        st.root = d.clone();
        st.read_only = true; // state.json не пишем
        let api = crate::spotify::Spotify { path: d.join("config.json"), w: st.words.clone() };
        let mut p = get("player");
        p.answer(2, "old".into(), &mut st);
        assert!(api.logged(), "тот же ключ — вход остаётся");
        p.answer(2, "new".into(), &mut st);
        assert!(api.client() == "new" && !api.logged());
        p.answer(2, String::new(), &mut st);
        assert_eq!(api.client(), "");
        assert!(std::fs::read_to_string(d.join("config.json")).unwrap().contains("todo"), "чужое в файле цело");
        let mut w = get("weather");
        st.set("weather", "source", "owm".into());
        w.answer(21, "k1".into(), &mut st);
        assert_eq!(crate::wx::current_source(&st.section("weather")), "owm");
        w.answer(21, String::new(), &mut st);
        assert!(st.str("weather", "owm_key", "").is_empty() && st.str("weather", "source", "") == "auto");
        std::fs::remove_file(d.join("config.json")).unwrap();
        let _ = std::fs::remove_dir(d);
    }
}
