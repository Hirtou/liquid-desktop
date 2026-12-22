//! Погода: сейчас, подробности, по часам и на три дня.
use super::*;
use crate::paint::*;
use crate::wx;
use serde_json::{json, Value};
const K: &str = "weather";
const WIND: [&str; 8] = ["С", "СВ", "В", "ЮВ", "Ю", "ЮЗ", "З", "СЗ"];
#[derive(Default)]
pub struct Weather { version: u32, source: String, places: crate::bg::Slot<Option<Vec<wx::Place>>>, found: Vec<wx::Place>, want: Option<&'static str> }
pub fn capital(s: &str) -> String { let mut c = s.chars(); c.next().map(|a| a.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default() }
fn city(st: &Store) -> String { st.str(K, "city", &st.tr("Москва")) }
fn ask_key(st: &Store, source: &'static str) {
    let help = if source == "yandex" { "Ключ API Яндекс Погоды (берётся в кабинете разработчика:\nyandex.ru/pogoda/b2b/console). Пусто — убрать ключ." } else { "Ключ API OpenWeatherMap (бесплатный: home.openweathermap.org/api_keys;\nновый ключ начинает работать не сразу, бывает до пары часов). Пусто — убрать ключ." };
    let (id, name) = if source == "yandex" { (20, st.tr("Яндекс Погода")) } else { (21, "OpenWeatherMap".into()) };
    crate::ask::text(K, id, &name, &st.tr(help), &st.str(K, wx::key_field(source).unwrap(), ""), true);
}
impl Widget for Weather {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Погода" }
    fn about(&self) -> &'static str { "Сейчас и на 3 дня (нужен интернет)" }
    fn size(&self, _: &Store) -> (f32, f32) { grid(2, 2) }
    fn always(&self) -> bool { true } // острову нужна свежая сводка, даже когда виджет закрыт окном
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(5) }
    fn tick(&mut self, st: &mut Store) -> bool { wx::need(st); false }
    fn woke(&mut self, st: &mut Store) -> bool {
        if let Some(v) = self.places.take() {
            let v = v.unwrap_or_default();
            if v.is_empty() { crate::ask::info(&st.tr("Погода"), &st.tr("Не нашёл такого места. Попробуй по-другому или латиницей.")); }
            else { crate::ask::pick(K, 11, &st.tr("Погода"), &st.tr("Какое именно?"), v.iter().map(|p| format!("{} — {}", p.city, p.region)).collect()); self.found = v; }
        }
        wx::need(st);
        let v = wx::shared().version;
        std::mem::replace(&mut self.version, v) != v
    }
    fn double(&mut self, st: &mut Store) {
        let cfg = st.section(K);
        let q = cfg["lat"].as_f64().zip(cfg["lon"].as_f64()).map(|(a, b)| (format!("{a:.4}"), format!("{b:.4}")));
        crate::win::open(&match (wx::current_source(&cfg), q) {
            ("metno", Some((a, b))) => format!("https://www.yr.no/en/forecast/daily-table/{a},{b}"),
            ("yandex", Some((a, b))) => format!("https://yandex.ru/pogoda/?lat={a}&lon={b}"),
            ("owm", Some((a, b))) => format!("https://openweathermap.org/weathermap?basemap=map&cities=true&layer=temperature&lat={a}&lon={b}&zoom=10"),
            _ => format!("https://www.google.com/search?q={}+{}", crate::net::enc(&st.tr("погода")), crate::net::enc(&city(st))),
        });
    }
    fn tip(&self, at: (f32, f32), _: &Store) -> Option<String> { (at.1 > 322.0 && !self.source.is_empty()).then(|| self.source.clone()) }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        let cur = wx::current_source(&st.section(K));
        let mut v: Vec<Menu> = wx::SOURCES.iter().enumerate().map(|(i, s)| item(st.tr(s.1) + &if wx::key_field(s.0).is_some() { st.tr(" (свой ключ)") } else { String::new() }, s.0 == cur, 2 + i as u32)).collect();
        v.push(Menu::Line);
        v.push(item(st.trf("Ключ: {}…", &[&st.tr("Яндекс Погода")]), false, 20));
        v.push(item(st.trf("Ключ: {}…", &["OpenWeatherMap"]), false, 21));
        vec![item(st.tr("Город или село…"), false, 1), Menu::Sub(st.tr("Откуда погода"), v), item(st.tr("Обновить"), false, 9)]
    }
    fn command(&mut self, id: u32, st: &mut Store) {
        match id {
            1 => crate::ask::text(K, 10, &st.tr("Погода"), &st.tr("Город или село:"), &city(st), false),
            2..=6 => {
                let s = wx::SOURCES[id as usize - 2].0;
                if wx::key_field(s).is_some_and(|f| !wx::valid_key(&st.str(K, f, ""))) { self.want = Some(s); ask_key(st, s); return; }
                st.set(K, "source", s.into());
                st.save();
                wx::refresh_all();
            }
            20 => ask_key(st, "yandex"),
            21 => ask_key(st, "owm"),
            _ => wx::refresh_all(),
        }
    }
    fn answer(&mut self, id: u32, t: String, st: &mut Store) {
        let t = t.trim().to_string();
        match id {
            10 if !t.is_empty() => { let lang = st.words.lang.clone(); self.places.run(move || wx::find_places(&t, &lang).ok()); return; }
            11 => {
                let Some(p) = self.found.iter().find(|p| format!("{} — {}", p.city, p.region) == t) else { return };
                for (k, v) in [("city", Value::from(p.city.as_str())), ("lat", json!(p.lat)), ("lon", json!(p.lon))] { st.set(K, k, v); }
            }
            20 | 21 => {
                let s = if id == 20 { "yandex" } else { "owm" };
                if !t.is_empty() && !wx::valid_key(&t) {
                    crate::ask::info(&st.tr("Погода"), &st.tr("Это не похоже на ключ: ключ — одна строка без пробелов.\nСкопируй сам ключ из кабинета, а не пример кода."));
                    return;
                }
                let want = self.want.take();
                if t.is_empty() { if st.str(K, "source", "") == s { st.set(K, "source", "auto".into()); } } else if want == Some(s) { st.set(K, "source", s.into()); }
                st.set(K, wx::key_field(s).unwrap(), if t.is_empty() { Value::Null } else { t.into() });
            }
            _ => return,
        }
        st.save();
        wx::refresh_all();
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let s = wx::shared();
        let cw = p.chip(&st.tr(if !s.error.is_empty() { "нет сети" } else if s.data.is_none() { "загрузка" } else { "сейчас" }), if !s.error.is_empty() { RED } else if s.data.is_none() { GRAY } else { GREEN });
        let w = p.card.w - 36.0;
        let info = |s: &str| p.text(r(150.0, 50.0, p.card.w - 168.0, 18.0), s, p.fg, 13.0, Font::Semi, Al::Right);
        let Some(d) = &s.data else {
            p.title(&city(st), cw);
            info(&if s.error.is_empty() { st.tr("загрузка…") } else { s.error.clone() });
            return;
        };
        let now = d.now(&st.words);
        p.title(&d.name, cw);
        crate::icons::weather(p, crate::icons::weather_kind(now.code, now.day), 18.0, 39.0, 52.0);
        p.text(r(72.0, 43.0, 100.0, 48.0), &format!("{:+.0}°", now.temp), p.fg, 36.0, Font::Light, Al::Left);
        info(&if s.error.is_empty() { capital(&now.text) } else { s.error.clone() });
        if let Some((a, b)) = d.sun() { p.text(r(130.0, 67.0, p.card.w - 148.0, 16.0), &st.trf("восход {} · закат {}", &[a, b]), p.dim, 11.0, Font::Ui, Al::Right); }
        // подробности: две строки по три
        let c = &d.cur;
        let day = |k: &str| d.daily[k][0].as_f64();
        let mut v: Vec<(&str, String)> = vec![];
        if let Some(f) = d.feels() { v.push(("ощущается", format!("{f:+.0}°"))); }
        if let Some(q) = c["pressure_msl"].as_f64() { v.push(("давление", st.trf("{:.0f} мм", &[&format!("{:.0}", q * 0.750062)]))); }
        let mut wind = if now.wind < 0.5 { st.tr("штиль") } else { st.trf("{:.0f} м/с", &[&format!("{:.0}", now.wind)]) };
        if let (true, Some(a)) = (now.wind >= 0.5, c["wind_direction_10m"].as_f64()) { wind = format!("{} {wind}", st.tr(WIND[((a + 22.5) / 45.0) as usize % 8])); }
        if let Some(g) = c["wind_gusts_10m"].as_f64().filter(|g| *g >= now.wind + 2.0) { wind += &st.trf(", до {:.0f}", &[&format!("{g:.0}")]); }
        v.push(("ветер", wind));
        if let Some(q) = day("precipitation_probability_max") { v.push(("осадки", format!("{q:.0}%"))); }
        if let Some(u) = day("uv_index_max") { v.push(("УФ", format!("{u:.0} · {}", st.tr(if u < 3.0 { "низкий" } else if u < 6.0 { "средний" } else { "высокий" })))); }
        if let Some(q) = now.visibility.filter(|v| *v < 8.0) { v.insert(0, ("видимость", st.trf("{:.0f} км", &[&format!("{q:.0}")]))); }
        if let Some(h) = now.humidity { v.insert(3.min(v.len()), ("влажность", format!("{h:.0}%"))); }
        for (i, (a, b)) in v.iter().take(6).enumerate() {
            let (x, y) = (18.0 + (i % 3) as f32 * 108.7, 98.0 + (i / 3) as f32 * 35.0);
            p.text(r(x, y, 102.0, 14.0), &st.tr(a), p.dim, 10.0, Font::Ui, Al::Left);
            p.text(r(x, y + 14.0, 104.0, 18.0), b, p.fg, 13.0, Font::Semi, Al::Left);
        }
        // шесть точек через два часа
        let h = &d.hourly;
        for k in 0..6 {
            let i = d.hour().unwrap_or(0) + 2 + 2 * k;
            let Some(t) = h["time"][i].as_str().and_then(|t| t.get(11..16)) else { break };
            let x = 18.0 + 53.67 * k as f32;
            let pop = h["precipitation_probability"][i].as_f64().filter(|v| *v >= 1.0);
            let y = if pop.is_some() { [183.0, 200.0, 220.0] } else { [187.0, 210.0, 232.0] };
            p.text(r(x - 3.0, y[0] - 8.0, 53.67, 16.0), t, p.dim, 10.0, Font::Ui, Al::Center);
            crate::icons::weather(p, crate::icons::weather_kind(h["weather_code"][i].as_f64().unwrap_or(3.0) as i64, h["is_day"][i].as_f64().unwrap_or(1.0) != 0.0), x + 13.8, y[1] - 10.0, 20.0);
            p.text(r(x - 3.0, y[2] - 9.0, 53.67, 18.0), &format!("{:+.0}°", h["temperature_2m"][i].as_f64().unwrap_or(0.0) + d.bias()), p.fg, 12.0, Font::Semi, Al::Center);
            if let Some(v) = pop { p.text(r(x - 3.0, 228.0, 53.67, 16.0), &format!("{v:.0}%"), rgb(0x5ab8ff), 10.0, Font::Ui, Al::Center); }
        }
        let q = &d.daily;
        for i in 1..4 {
            let Some(n) = q["time"][i].as_str().and_then(from_iso) else { break };
            let x = 18.0 + 107.33 * (i - 1) as f32;
            p.text(r(x, 260.0, 101.33, 18.0), &st.tr(DAYS[wday(n)]), p.dim, 12.0, Font::Ui, Al::Center);
            crate::icons::weather(p, crate::icons::weather_kind(q["weather_code"][i].as_f64().unwrap_or(3.0) as i64, true), x + 38.67, 277.0, 24.0);
            let t = |k: &str| q[k][i].as_f64().unwrap_or(0.0);
            p.text(r(x, 301.0, 101.33, 18.0), &format!("{:+.0}° / {:+.0}°", t("temperature_2m_max"), t("temperature_2m_min")), p.dim, 12.0, Font::Ui, Al::Center);
        }
        p.text(r(18.0, 324.0, w, 16.0), &now.source, p.dim, 10.0, Font::Ui, Al::Left);
        self.source = now.source;
    }
}
