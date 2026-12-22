//! Раздел «Погода»: поиск места, что сейчас, откуда брать.
use crate::{app::*, bg::Slot, icons, kit::*, paint::*, ui::*, wx::{self, Place}};
use serde_json::Value;

#[derive(Default)]
pub struct WeatherPage { query: String, status: String, found: Vec<Place>, slot: Slot<Result<Vec<Place>, String>> }
/// Последняя скачанная погода для выбранного места, если она свежая.
pub fn snapshot(app: &App) -> Option<Value> {
    let v: Value = serde_json::from_slice(&std::fs::read(app.st.root.join("weather_now.json")).ok()?).ok()?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs_f64();
    (now - v["updated"].as_f64()? < 7200.0 && v["city"].as_str() == app.st.get("weather", "city").and_then(|c| c.as_str()) && v["temp"].is_number()).then_some(v)
}
fn deg(v: &Value) -> String { format!("{}°", v.as_f64().unwrap_or(0.0).round() as i64).replace('-', "−") }
fn cap(s: &str) -> String { let mut c = s.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }
fn pin(p: &Paint, q: R, strong: bool) {
    p.round(q, 7.0, if strong { p.accent } else { alpha(rgb(0x80808c), 60.0) });
    let (x, y) = (q.cx(), q.cy());
    let c = if strong { [1.0; 4] } else { lighter(p.accent, 1.5) };
    p.stroke(&p.path((x, y + 6.5), &[[(x - 7.0, y - 0.5), (x - 5.0, y - 7.5), (x, y - 7.5)], [(x + 5.0, y - 7.5), (x + 7.0, y - 0.5), (x, y + 6.5)]], &[], true), c, 1.6);
    p.circle((x, y - 2.5), 2.0, c, 1.6);
}
impl WeatherPage {
    fn search(&mut self, app: &App) {
        let q = self.query.trim().to_string();
        if q.is_empty() || self.slot.busy() { return; }
        self.status = app.st.tr("ищу…");
        let lang = app.st.lang().to_string();
        self.slot.run(move || wx::find_places(&q, &lang));
    }
    pub fn paint(&mut self, u: &mut Ui, p: &Paint, app: &mut App, b: R) {
        match self.slot.take() {
            Some(Ok(v)) => { self.status = app.st.tr(if v.is_empty() { "город не найден" } else { "Выбери своё:" }); self.found = v; self.found.truncate(6); }
            Some(Err(e)) => { self.status = app.st.trf("нет связи ({})", &[&e]); self.found.clear(); }
            None => {}
        }
        let c = three(u, p, b, 350.0);
        let snap = snapshot(app);
        let city = app.st.str("weather", "city", "");
        let shown = if city.is_empty() { app.st.tr("не выбрано") } else { city.clone() };
        let cfg = app.st.section("weather");
        let source = wx::current_source(&cfg);
        // ---------- место ----------
        let l = c.list;
        p.text(r(l.x + 4.0, l.y, 250.0, 16.0), &app.st.tr("Город или село"), p.dim, 12.0, Font::Ui, Al::Left);
        let find = app.st.tr("Найти");
        let fw = Ui::pill_w(&find);
        let enter = u.focus == id("place") && u.chars.contains(&'\r');
        if let Some(s) = u.edit(p, id("place"), r(l.x, l.y + 24.0, 256.0 - fw, 36.0), &self.query, &app.st.tr("Город или село"), false) { self.query = s; }
        let z = u.pill(p, id("find"), r(l.x + 262.0 - fw, l.y + 24.0, fw, 36.0), &find, false);
        u.hint(id("find"), z, &app.st.tr("Искать место по названию"));
        if z.click || enter { self.search(app); }
        let mut y = l.y + 68.0;
        if !self.status.is_empty() { y = note(p, l.x + 4.0, y, 250.0, &self.status); } else { y += 24.0; } // строка статуса занимает место и пустая
        if !self.found.is_empty() {
            y = group(p, l.x, y, &app.st.tr("Найдено"));
            let mut pick = None;
            for (n, f) in self.found.iter().enumerate() {
                let i = idn("found", n);
                let z = row(u, p, i, l.x, y, 262.0, Row::new(&f.city, &f.region), |p, q| pin(p, q, false));
                u.hint(i, z, &[f.city.as_str(), f.region.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "));
                if z.click { pick = Some(n); }
                y += row_h(&f.region) + 2.0;
            }
            if let Some(n) = pick {
                let f = self.found.swap_remove(n);
                self.found.clear();
                self.query.clear();
                self.status = app.st.trf("{} — обновляю погоду…", &[&f.city]);
                for (k, v) in [("city", Value::from(f.city)), ("lat", f.lat.into()), ("lon", f.lon.into())] { app.st.set("weather", k, v); }
                app.st.save();
                wx::refresh_all();
                wx::need(&app.st);
            }
        }
        y = group(p, l.x, y, &app.st.tr("Выбрано"));
        let t = snap.as_ref().map(|s| deg(&s["temp"])).unwrap_or_default();
        row(u, p, id("chosen"), l.x, y, 262.0, Row { trail: &t, now: true, ..Row::new(&shown, "") }, |p, q| pin(p, q, true));
        u.plain.push(id("chosen"));
        let s = app.st.tr("Для виджетов «Погода», «Метеочасы», «Солнце» и пилюли погоды в острове.");
        let h = layout(&s, Font::Ui, 12.0, 250.0, true, false).h;
        note(p, l.x + 6.0, l.bottom() - h - 4.0, 250.0, &s);
        // ---------- середина ----------
        let m = c.mid;
        let q = r(m.x, m.y, m.w, 352.0);
        stage(p, q);
        self.scene(p, app, q, snap.as_ref(), &city);
        let name = wx::SOURCES.iter().find(|s| s.0 == source).map(|s| app.st.tr(s.1)).unwrap_or_default();
        let (chip, desc) = match &snap {
            Some(s) => {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                let min = ((now - s["updated"].as_f64().unwrap_or(now)) / 60.0) as i64;
                (app.st.tr("Сейчас"), format!("{name}  ·  {}", if min < 1 { app.st.tr("обновлено только что") } else { app.st.trf("обновлено {} мин назад", &[&min.to_string()]) }))
            }
            None => (String::new(), name),
        };
        let y = head(p, m.x, q.bottom() + 12.0, m.w, &shown, &chip, &desc) + 12.0;
        if let Some(s) = &snap { self.now(p, app, r(m.x, y, m.w, 120.0), s); }
        // ---------- откуда ----------
        u.scroll(p, id("w-opts"), c.opts, |u, q| options(u, p, id("sources"), q.x, q.y, q.w, &app.st.tr("Откуда погода"), &app.st.tr("Сайты с ключом (Яндекс, OpenWeatherMap) — ключ вписывается в меню виджета «Погода» (правый клик)."), |u, q| {
            let mut y = q.y;
            for (n, (sid, title)) in wx::SOURCES.iter().enumerate() {
                let key = wx::key_field(sid);
                let own = key.is_some_and(|k| wx::valid_key(cfg[k].as_str().unwrap_or("")));
                let sub = app.st.tr(if key.is_none() { "без ключа" } else if own { "свой ключ вписан" } else { "нужен свой ключ" });
                let live = key.is_none() || own;
                if source_card(u, p, app, idn("src", n), r(q.x, y, q.w, 64.0), sid, &app.st.tr(title), &sub, source == *sid, live) && source != *sid {
                    app.st.set("weather", "source", (*sid).into());
                    app.st.save();
                    self.status = app.st.tr("обновляю погоду…");
                    wx::refresh_all();
                    wx::need(&app.st);
                }
                y += 72.0;
            }
            y + 2.0
        }) - 12.0);
    }
    fn scene(&self, p: &Paint, app: &App, q: R, snap: Option<&Value>, city: &str) {
        let tr = |s: &str| app.st.tr(s);
        badge(p, q.x + 18.0, q.y + 16.0, &tr("На ваших обоях"));
        let cx = q.cx();
        let Some(s) = snap else {
            let c = r(cx - 176.0, q.cy() - 70.0, 352.0, 140.0);
            glass_card(p, c, 26.0);
            p.text(r(c.x + 24.0, c.y + 26.0, 304.0, 44.0), &tr("Погоды пока нет"), p.fg, 20.0, Font::Semi, Al::Center);
            p.block(r(c.x + 24.0, c.y + 70.0, 304.0, 52.0), &tr(if city.is_empty() { "Выбери место слева — погода подтянется сама." } else { "Виджеты ещё не скачали погоду для этого места." }), p.dim, 13.0, Font::Ui, Al::Center, false);
            return;
        };
        let day = s["is_day"].as_f64().unwrap_or(1.0) != 0.0;
        let kind = icons::weather_kind(s["code"].as_i64().unwrap_or(3), day);
        let (temp, cond) = (deg(&s["temp"]), cap(s["text"].as_str().unwrap_or("")));
        // пилюля острова
        let cw = text_w(city, Font::Ui, 13.0).min(150.0) + 1.0;
        let dw = text_w(&cond, Font::Ui, 13.0).min(130.0) + 1.0;
        let tw = text_w(&temp, Font::Num, 17.0);
        let w = 124.0 + cw + dw + tw;
        let b = r(cx - w / 2.0, q.y + 16.0, w, 40.0);
        p.round(b, 20.0, rgb(0x0b0b0d));
        p.frame(b, 20.0, white(26.0), 1.0);
        p.dot((b.x + 20.0, b.y + 20.0), 13.0, alpha(rgb(0x36c6ff), 46.0));
        icons::weather(p, kind, b.x + 10.0, b.y + 10.0, 20.0);
        let light = alpha(rgb(0xededf0), 205.0);
        p.text(r(b.x + 44.0, b.y, cw, 40.0), city, light, 13.0, Font::Ui, Al::Left);
        let x = b.right() - 14.0 - tw;
        p.text(r(x, b.y, tw + 2.0, 40.0), &temp, rgb(0xededf0), 17.0, Font::Num, Al::Left);
        p.text(r(x - 10.0 - dw, b.y, dw, 40.0), &cond, light, 13.0, Font::Ui, Al::Left);
        tag(p, cx, b.bottom() + 6.0, &tr("Остров"));
        // виджет
        let c = r(cx - 176.0, q.y + 116.0, 352.0, 170.0);
        glass_card(p, c, 26.0);
        let t = r(c.x + 16.0, c.y + 16.0, 138.0, 138.0);
        let range = (s["hi"].is_number() && s["lo"].is_number()).then(|| (deg(&s["hi"]), deg(&s["lo"])));
        p.round(t, 20.0, rgb(if day { 0x5b6b86 } else { 0x2e364e }));
        icons::weather(p, kind, t.cx() - 48.0, t.cy() - 52.0, 96.0);
        if let Some((a, b)) = &range {
            let band = r(t.x, t.bottom() - 32.0, t.w, 32.0);
            p.clip_round(t, 20.0, || p.round(band, 0.0, alpha(rgb(0x0f121c), 90.0)));
            p.text(band, &format!("{a}  /  {b}"), white(230.0), 13.0, Font::Num, Al::Center);
        }
        let x = t.right() + 14.0;
        let cw = c.right() - 16.0 - x;
        let chip = r(x, c.y + 16.0, (text_w(&cond, Font::Ui, 11.0) + 26.0).min(cw), 20.0);
        p.round(chip, 10.0, alpha(rgb(0x36c6ff), 40.0));
        p.dot((chip.x + 11.0, chip.cy()), 3.0, rgb(0x36c6ff));
        p.text(r(chip.x + 19.0, chip.y, chip.w - 24.0, 20.0), &cond, if p.dark { rgb(0x9fe2ff) } else { rgb(0x50aadc) }, 11.0, Font::Ui, Al::Left);
        p.text(r(x, chip.bottom() + 6.0, cw, 18.0), city, p.dim, 13.0, Font::Ui, Al::Left);
        p.text(r(x, chip.bottom() + 22.0, cw, 54.0), &temp, p.fg, 48.0, Font::Num, Al::Left);
        let mut sx = x;
        for (v, t) in self.stats(app, s, true) {
            let w = text_w(&v, Font::Num, 15.0).max(text_w(&t, Font::Ui, 11.0));
            if sx + w > c.right() - 12.0 { break; }
            p.text(r(sx, c.bottom() - 52.0, w + 2.0, 20.0), &v, p.fg, 15.0, Font::Num, Al::Left);
            p.text(r(sx, c.bottom() - 32.0, w + 2.0, 16.0), &t, p.dim, 11.0, Font::Ui, Al::Left);
            sx += w + 14.0;
        }
        tag(p, cx, c.bottom() + 8.0, &tr("Виджет «Погода», 2×1"));
    }
    fn stats(&self, app: &App, s: &Value, small: bool) -> Vec<(String, String)> {
        let mut v = vec![];
        let t = |a: &str, b: &str| app.st.tr(if small { a } else { b });
        if s["feels"].is_number() { v.push((deg(&s["feels"]), t("ощущ.", "Ощущается"))); }
        if let Some(w) = s["wind"].as_f64() { v.push((app.st.trf("{} м/с", &[&format!("{}", w.round() as i64)]), t("ветер", "Ветер"))); }
        if !small && s["hi"].is_number() && s["lo"].is_number() { v.push((format!("{} / {}", deg(&s["hi"]), deg(&s["lo"])), t("", "Днём / ночью"))); }
        if let Some(n) = s["rain"].as_f64() { v.push((format!("{}%", n.round() as i64), t("осадки", "Осадки"))); }
        v
    }
    fn now(&self, p: &Paint, app: &App, q: R, s: &Value) {
        let (fill, line) = tile_cols(p, false);
        p.round(q, 22.0, fill);
        p.frame(q, 22.0, line, 1.0);
        let b = r(q.x + 20.0, q.y + 18.0, 84.0, 84.0);
        p.round(b, 22.0, alpha(rgb(0x36c6ff), 36.0));
        icons::weather(p, icons::weather_kind(s["code"].as_i64().unwrap_or(3), s["is_day"].as_f64().unwrap_or(1.0) != 0.0), b.cx() - 29.0, b.cy() - 29.0, 58.0);
        let v = self.stats(app, s, false);
        let mut n = v.len();
        while n > 0 && q.w - 20.0 - n as f32 * 122.0 + 10.0 < 104.0 + 230.0 { n -= 1; }
        let mut x = q.right() - 20.0 - n as f32 * 122.0 + 10.0;
        let right = if n > 0 { x - 16.0 } else { q.right() - 20.0 };
        for (a, t) in v.iter().take(n) {
            let c = r(x, q.y + 18.0, 112.0, 84.0);
            p.round(c, 18.0, fill);
            p.frame(c, 18.0, line, 1.0);
            p.text(r(c.x + 14.0, c.y + 12.0, 92.0, 32.0), a, p.fg, 22.0, Font::Num, Al::Left);
            p.text(r(c.x + 14.0, c.y + 48.0, 92.0, 22.0), t, p.dim, 12.0, Font::Ui, Al::Left);
            x += 122.0;
        }
        let x = b.right() + 20.0;
        p.text(r(x, b.y - 8.0, right - x, 70.0), &deg(&s["temp"]), p.fg, 60.0, Font::Num, Al::Left);
        p.text(r(x, b.y + 62.0, right - x, 22.0), &cap(s["text"].as_str().unwrap_or("")), p.dim, 15.0, Font::Ui, Al::Left);
    }
}
fn source_card(u: &mut Ui, p: &Paint, app: &App, i: u64, q: R, sid: &str, title: &str, sub: &str, on: bool, live: bool) -> bool {
    let z = if live { u.zone(i, q) } else { Zone::default() };
    u.hint(i, z, &app.st.tr("Брать погоду из этого источника"));
    p.clip(None, q, if live { 1.0 } else { 0.45 }, None, || {
        let b = r(q.x + 1.0, q.y + 1.0, q.w - 2.0, q.h - 2.0);
        if on { p.round(b, 18.0, alpha(p.accent, if p.dark { 46.0 } else { 36.0 })); p.frame(b, 18.0, p.accent, 2.0); } else { let (f, l) = tile_cols(p, z.hot); p.round(b, 18.0, f); p.frame(b, 18.0, l, 1.0); }
        let t = r(q.x + 12.0, q.y + 13.0, 38.0, 38.0);
        p.round(t, 12.0, if on { p.accent } else { alpha(rgb(0x80808c), 50.0) });
        let c = if on { [1.0; 4] } else if p.dark { lighter(p.accent, 1.6) } else { p.accent };
        let (x, y) = (t.cx(), t.cy());
        let ln = |a: f32, b: f32, d: f32, e: f32| p.line((x + a, y + b), (x + d, y + e), c, 1.7, false);
        match sid {
            "auto" => { ln(0.0, -1.0, 0.0, 8.0); ln(-4.0, 8.0, 4.0, 8.0); p.circle((x, y - 3.0), 2.0, c, 1.7); let a = r(x - 7.0, y - 10.0, 14.0, 14.0); p.stroke(&p.arc(a, -50.0, 100.0), c, 1.7); p.stroke(&p.arc(a, 130.0, 100.0), c, 1.7); }
            "yandex" | "owm" => { p.circle((x - 3.5, y - 3.5), 4.0, c, 1.7); ln(-0.6, -0.6, 7.0, 7.0); ln(4.0, 4.0, 6.5, 1.5); }
            _ => { p.circle((x, y), 8.0, c, 1.7); ln(-8.0, 0.0, 8.0, 0.0); p.stroke(&p.arc(r(x - 3.5, y - 8.0, 7.0, 16.0), 0.0, 359.9), c, 1.7); }
        }
        p.text(r(q.x + 62.0, q.y + 11.0, q.w - 102.0, 22.0), title, p.fg, 14.0, Font::Semi, Al::Left);
        p.text(r(q.x + 62.0, q.y + 33.0, q.w - 102.0, 18.0), sub, p.dim, 12.0, Font::Ui, Al::Left);
        let k = (q.right() - 24.0, q.cy());
        if on { p.dot(k, 10.0, p.accent); p.lines(&[(k.0 - 4.5, k.1), (k.0 - 1.0, k.1 + 3.5), (k.0 + 4.5, k.1 - 3.0)], [1.0; 4], 2.2); } else { p.circle(k, 8.0, p.dim, 1.6); }
    });
    z.click
}
