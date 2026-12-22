//! Клод: пиксельный зверёк показывает, чем занят Claude Code. Состояние пишет хук в claude_status.json.
use super::*;
use crate::{paint::*, sprite};
use serde_json::Value;
use std::time::Instant;
const PX: f32 = 7.0;
/// (состояние, цвет, плашка, что пишет, мс на кадр)
const LOOK: [(&str, u32, &str, &str, u64); 33] = [
    ("idle", 0x9aa0aa, "ждёт", "Жду тебя", 320), ("think", 0xa78bfa, "думает", "Думаю…", 260), ("read", 0x60a5fa, "читает", "Читаю…", 300), ("edit", 0xD97757, "правит", "Правлю…", 130),
    ("run", 0x34d399, "запускает", "Запускаю…", 150), ("web", 0x22d3ee, "в сети", "Ищу в интернете", 240), ("done", 0x4ade80, "готово", "Готово!", 110), ("ask", 0xfb923c, "нужен ответ", "Нужен твой ответ!", 220),
    ("sleep", 0x7c8aa5, "спит", "Сплю… разбуди задачей", 600), ("bored", 0x9aa0aa, "скучает", "Скучаю…", 420), ("greet", 0xfbbf24, "привет", "Привет! Берусь", 170), ("love", 0xf472b6, "рад", "Мне приятно!", 140),
    ("oops", 0xf87171, "ой", "Ой, ошибка — разбираюсь", 110), ("party", 0x4ade80, "ура!", "Большая задача готова!", 110), ("sad", 0x60a5fa, "расстроен", "Опять ошибка… не выходит", 420), ("angry", 0xef4444, "злится", "Да сколько можно!", 120),
    ("shock", 0xfbbf24, "испугался", "Эй, щекотно!", 150), ("tired", 0x7c8aa5, "устал", "Долго работаю, устал", 520), ("yawn", 0x7c8aa5, "зевает", "Ночь на дворе…", 380), ("cool", 0x22d3ee, "крутой", "Сколько всего сделал!", 300),
    ("coffee", 0xc08457, "пьёт кофе", "Утренний кофе", 340), ("dance", 0xe879f9, "танцует", "Классная музыка!", 190), ("dizzy", 0xfbbf24, "кружится", "Голова кружится…", 170), ("wink", 0xf472b6, "подмигивает", "Подмигиваю", 300),
    ("stretch", 0x34d399, "потягивается", "Потягиваюсь", 360), ("worried", 0xfb923c, "переживает", "Лимит почти кончился", 200), ("curious", 0xa78bfa, "любопытно", "Что бы такое сделать?", 340), ("laugh", 0xfbbf24, "смеётся", "Ха-ха, смешно!", 140),
    ("blush", 0xf472b6, "смущается", "Ой, смущаюсь…", 260), ("zen", 0xa78bfa, "медитирует", "Медитирую", 420), ("sneeze", 0x5ab8ff, "чихает", "Апчхи!", 180), ("starstruck", 0xfacc15, "в восторге", "Вот это задача!", 160),
    ("thumbs", 0x4ade80, "класс!", "Быстро справился!", 240),
];
const EMOTIONS: [&str; 25] = ["greet", "love", "blush", "party", "starstruck", "thumbs", "cool", "laugh", "dance", "coffee", "wink", "stretch", "curious", "zen", "sneeze", "shock", "oops", "sad", "angry", "worried", "dizzy", "tired", "yawn", "bored", "sleep"];
fn look(s: &str) -> &'static (&'static str, u32, &'static str, &'static str, u64) { LOOK.iter().find(|l| l.0 == s).unwrap_or(&LOOK[1]) }
fn play(s: &str) -> bool { matches!(s, "coffee" | "dance" | "wink" | "stretch" | "curious" | "laugh" | "zen" | "sneeze") }

#[derive(Default)]
struct Status { state: &'static str, detail: String, time: f64, started: Option<f64>, finished: Option<f64>, failed: f64, fails: i64, edits: i64, counts: [i64; 3], hist: Vec<(&'static str, String, f64)> }
impl Status {
    /// Кривой файл не должен ронять виджет: всё непонятное — как пустое.
    fn read(v: &Value) -> Status {
        let n = |k: &str| v[k].as_f64();
        let known = |s: &str| LOOK.iter().find(|l| l.0 == s).map(|l| l.0);
        Status { state: known(v["state"].as_str().unwrap_or("")).unwrap_or("think"), detail: v["detail"].as_str().unwrap_or("").into(), time: n("time").unwrap_or(0.0), started: n("started").filter(|x| *x != 0.0), finished: n("finished").filter(|x| *x != 0.0),
            failed: n("failed_at").unwrap_or(0.0), fails: v["fails"].as_i64().unwrap_or(0), edits: v["task_edits"].as_i64().unwrap_or(0), counts: ["edit", "run", "read"].map(|k| v["counts"][k].as_i64().unwrap_or(0)),
            hist: v["history"].as_array().into_iter().flatten().filter_map(|h| Some((known(h["s"].as_str().unwrap_or("")).unwrap_or("think"), h["d"].as_str()?.to_string(), h["t"].as_f64()?))).collect() }
    }
    fn took(&self) -> Option<f64> { Some(self.finished? - self.started?) }
    fn working(&self) -> bool { self.started.is_some() && self.finished.is_none() }
}
pub struct Claude {
    s: Status, stamp: Option<std::time::SystemTime>, looked: Option<Instant>,
    frame: i32, next: Instant, force: Option<(&'static str, f64)>, pokes: Vec<f64>,
    mood: f64, music: bool, limit: bool,
    shown: &'static str, since: Instant, born: Instant, key: (i32, [i32; 5], i64), anim: Option<(Vec<sprite::Cell>, Img, i32, i32)>,
}
impl Default for Claude {
    fn default() -> Self {
        let n = Instant::now();
        Claude { s: Status { state: "idle", ..Default::default() }, stamp: None, looked: None, frame: 0, next: n, force: None, pokes: vec![], mood: 0.0, music: false, limit: false, shown: "", since: n, born: n, key: Default::default(), anim: None }
    }
}
const fn tile() -> R { r(14.0, 14.0, 142.0, 142.0) }
impl Claude {
    /// Состояние от хука + эмоции поверх него.
    fn state(&mut self, st: &Store) -> &'static str {
        let now = unix();
        if let Some((n, until)) = self.force { if now < until { return n; } }
        if self.pokes.last().is_some_and(|p| now - p < 2.4) {
            return match self.pokes.iter().filter(|p| now - **p < 6.0).count() { 6.. => "dizzy", 4.. => "shock", 2.. => "blush", _ => "love" };
        }
        let hour = crate::time::now().h;
        if self.s.time == 0.0 { return self.idle(now, hour, st).unwrap_or("idle"); }
        let (s, age) = (self.s.state, now - self.s.time);
        if self.s.fails >= 3 && now - self.s.failed < 6.0 { return if self.s.fails >= 5 { "angry" } else { "sad" }; }
        if s == "oops" { return if age < 4.0 { "oops" } else { "think" }; }
        if s == "think" && self.s.working() && now - self.s.started.unwrap() < 2.5 { return "greet"; }
        if s == "done" && age <= 6.0 {
            let took = self.s.took();
            return if took.is_some_and(|t| t >= 180.0) { "party" } else if self.s.edits >= 30 { "starstruck" } else if self.s.edits >= 15 { "cool" } else if took.is_some_and(|t| t < 45.0) { "thumbs" } else { "done" };
        }
        if s == "ask" { return s; }
        // долгая команда (сборка, тесты) — хук молчит, пока она идёт: это не «сессия закрылась»
        let running = s == "run" && self.s.working() && age < 1800.0;
        if s == "done" || s == "idle" || (age > 600.0 && !running) {
            if age >= 300.0 || hour >= 23 || hour < 7 { return "sleep"; }
            return self.idle(now, hour, st).unwrap_or(if age >= 90.0 { "bored" } else { "idle" });
        }
        self.read_mood(now, st);
        if self.limit && now % 53.0 < 5.0 { return "worried"; }
        if self.s.working() && now - self.s.started.unwrap() > 1800.0 && now % 47.0 < 7.0 { return "tired"; }
        if (1..6).contains(&hour) && now % 61.0 < 5.0 { return "yawn"; }
        s
    }
    /// Чем занят, пока ждёт: играет музыка — танцует; иначе каждые 25 с ненадолго что-то своё (утром — кофе).
    fn idle(&mut self, now: f64, hour: i32, st: &Store) -> Option<&'static str> {
        self.read_mood(now, st);
        let (slot, inside) = ((now / 25.0).floor() as usize, now % 25.0);
        if self.music && inside < 15.0 { return Some("dance"); }
        if inside >= 7.0 { return None; }
        let v = match hour { 7..=10 => ["coffee", "wink", "stretch", "laugh", "curious", "sneeze"], 20..=22 => ["zen", "wink", "stretch", "curious", "zen", "laugh"], _ => ["wink", "stretch", "curious", "laugh", "sneeze", "zen"] };
        Some(v[slot % 6])
    }
    fn read_mood(&mut self, now: f64, _st: &Store) {
        if now - self.mood < 10.0 { return; }
        self.mood = now;
        self.music = crate::media::get().1.is_some_and(|m| m.playing);
    }
    fn forced(&self) -> bool { self.force.is_some_and(|f| unix() < f.1) }
    fn load(&mut self, st: &Store) -> bool {
        let p = st.root.join("claude_status.json");
        let Ok(m) = std::fs::metadata(&p).and_then(|m| m.modified()) else { return false };
        if self.stamp == Some(m) { return false; }
        self.stamp = Some(m);
        match std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok()) { Some(v) => { self.s = Status::read(&v); true } None => false }
    }
    fn motion(&self, s: &str) -> [f64; 5] { sprite::motion(s, self.born.elapsed().as_secs_f64(), self.since.elapsed().as_secs_f64()) }
    /// Сколько идёт задача / за сколько сделал / как давно ждёт.
    fn timing(&self, s: &str, st: &Store) -> String {
        let (t, now) = (|x: &str| st.tr(x), unix());
        if self.forced() {
            return match s {
                "done" | "cool" => t("готово за 4 мин 12 с"), "party" => t("готово за 12 мин 40 с"), "ask" => t("жду тебя 0:42"), "sleep" => t("сплю 7:30"), "bored" => t("жду тебя 2:10"),
                "love" | "dizzy" | "shock" | "blush" => t("погладили"), "greet" => t("новая задача"), "sad" => st.trf("ошибок подряд: {}", &["3"]), "angry" => st.trf("ошибок подряд: {}", &["5"]),
                "starstruck" => st.trf("правок за задачу: {}", &["34"]), "thumbs" => t("готово за 28 с"), "idle" => t("жду новую задачу"), _ if play(s) => t("жду новую задачу"), _ => t("работаю 3:12"),
            };
        }
        let ago = now - self.s.time;
        match (s, self.s.took()) {
            ("sad" | "angry", _) => st.trf("ошибок подряд: {}", &[&self.s.fails.to_string()]),
            _ if play(s) => t("жду новую задачу"),
            ("dizzy" | "shock" | "blush" | "love", _) => t("погладили"),
            ("starstruck", _) | ("cool", Some(_)) => st.trf("правок за задачу: {}", &[&self.s.edits.to_string()]),
            ("thumbs" | "done" | "party", Some(d)) => t("готово за ") + &dur(d, st),
            _ if self.s.time == 0.0 => t("жду новую задачу"),
            ("ask" | "bored", _) => t("жду тебя ") + &clock(ago, st),
            ("sleep", _) => t("сплю ") + &clock(ago, st),
            ("greet", _) => t("новая задача"),
            ("idle", _) => t("жду новую задачу"),
            _ if self.s.working() => t("работаю ") + &clock(now - self.s.started.unwrap(), st),
            _ => String::new(),
        }
    }
}
fn clock(x: f64, st: &Store) -> String { let x = x.max(0.0) as i64; if x < 3600 { format!("{}:{:02}", x / 60, x % 60) } else { st.trf("{} ч {:02d} мин", &[&(x / 3600).to_string(), &format!("{:02}", x % 3600 / 60)]) } }
fn dur(x: f64, st: &Store) -> String { let n = x.max(0.0) as i64; match n { 0..=59 => st.trf("{} с", &[&n.to_string()]), 60..=3599 => st.trf("{} мин {} с", &[&(n / 60).to_string(), &(n % 60).to_string()]), _ => clock(x, st) } }
fn ago(x: f64, st: &Store) -> String { let n = x.max(0.0) as i64; match n { 0..=9 => st.tr("сейчас"), 10..=59 => st.trf("{} с", &[&n.to_string()]), 60..=3599 => st.trf("{} мин", &[&(n / 60).to_string()]), _ => st.trf("{} ч", &[&(n / 3600).to_string()]) } }
impl Widget for Claude {
    fn key(&self) -> &'static str { "claude" }
    fn title(&self) -> &'static str { "Клод" }
    fn about(&self) -> &'static str { "Пиксельный Claude: что он сейчас делает" }
    fn size(&self, _: &Store) -> (f32, f32) { grid(2, 1) }
    fn every(&self, _: &Store) -> Duration { Duration::from_millis(if sprite::big(self.shown) || self.since.elapsed().as_secs_f32() < 0.6 { 33 } else { 100 }) }
    fn tick(&mut self, st: &mut Store) -> bool {
        let mut fresh = false;
        if self.looked.is_none_or(|t| t.elapsed().as_millis() >= 250) { self.looked = Some(Instant::now()); fresh = self.load(st); }
        let s = self.state(st);
        let now = Instant::now();
        if s != self.shown { (self.shown, self.since, self.frame, self.next) = (s, now, 0, now + Duration::from_millis(look(s).4)); fresh = true; }
        else if now >= self.next { self.frame += 1; self.next = now + Duration::from_millis(look(s).4); }
        // сдвинулось меньше чем на полпикселя (дыхание медленное) — не перерисовывать
        let m = self.motion(s);
        let q = 2.0 * PX as f64;
        let key = (self.frame, [m[0] * q, m[1] * q, (m[2] - 1.0) * 12.0 * q, (m[3] - 1.0) * 7.0 * q, m[4] * 2.0].map(|v| v.round() as i32), unix() as i64);
        fresh |= key != self.key;
        self.key = key;
        fresh
    }
    fn click(&mut self, at: (f32, f32), _: &mut Store) -> Hit {
        if !tile().has(at) { return Hit::No; }
        let now = unix();
        self.pokes.retain(|t| now - t < 6.0);
        self.pokes.push(now);
        self.frame = 0;
        Hit::Used
    }
    fn double(&mut self, _: &mut Store) { crate::win::open("claude://") }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        let mut v: Vec<(String, u32)> = EMOTIONS.iter().enumerate().map(|(i, n)| { let t = st.tr(look(n).2); let mut c = t.chars(); (c.next().map(|x| x.to_uppercase().collect::<String>()).unwrap_or_default() + c.as_str(), i as u32) }).collect();
        v.sort();
        vec![Menu::Sub(st.tr("Показать эмоцию"), v.into_iter().map(|(t, i)| item(t, false, i + 1)).collect())]
    }
    fn command(&mut self, id: u32, _: &mut Store) { if let Some(n) = EMOTIONS.get(id as usize - 1) { self.force = Some((n, unix() + 5.0)); } }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let s = self.state(st);
        let (_, color, chip, text, _) = *look(s);
        let (c, t, right, now) = (rgb(color), tile(), p.card.w, unix());
        let (a, b) = if p.dark { (0x3b2a24, 0x271c19) } else { (0xfbefe6, 0xf1dccd) };
        p.shade(t, 22.0, (0.0, t.y), (0.0, t.bottom()), &[(0.0, rgb(a)), (1.0, rgb(b))]);
        p.frame(t, 22.0, alpha([1.0; 4], if p.dark { 30.0 } else { 160.0 }), 1.0);
        // ---- справа: имя, плашка состояния, действие, таймер ----
        let x = t.right() + 16.0;
        let w = right - 16.0 - x;
        p.text(r(x, 14.0, w, 22.0), "Claude", p.fg, 16.0, Font::Semi, Al::Left);
        let chip = layout(&st.tr(chip), Font::Semi, 11.0, 500.0, false, false);
        let cw = chip.w + 24.0;
        let pill = r(right - 16.0 - cw, 15.0, cw, 20.0);
        p.round(pill, 10.0, alpha(c, if p.dark { 55.0 } else { 70.0 }));
        p.put(&chip, pill.x + 19.0, (pill.y + (20.0 - chip.h) / 2.0).round(), if p.dark { lighter(c, 1.4) } else { darker(c, 2.1) });
        let detail = if s == self.s.state && !self.s.detail.is_empty() { self.s.detail.clone() } else { st.tr(text) };
        p.text(r(x, 42.0, w, 20.0), &detail, p.fg, 14.0, Font::Semi, Al::Left);
        p.text(r(x, 62.0, w, 16.0), &self.timing(s, st), p.dim, 11.0, Font::Ui, Al::Left);
        // ---- последние действия ----
        p.line((x, 84.0), (right - 16.0, 84.0), alpha(p.fg, 28.0), 1.0, false);
        let forced = self.forced();
        let sample = [("run", st.tr("Гоняю стресс-тест"), now - 40.0), ("edit", st.tr("Правлю weather.py"), now - 95.0)];
        let hist = if forced { &sample[..] } else { &self.s.hist[..self.s.hist.len().min(2)] };
        for (i, (k, d, t)) in hist.iter().enumerate() {
            let y = 90.0 + i as f32 * 17.0;
            p.dot((x + 3.0, y + 8.0), 3.0, rgb(look(k).1));
            let a = ago(now - t, st);
            let aw = text_w(&a, Font::Ui, 11.0);
            p.text(r(x + 12.0, y, w - 18.0 - aw, 16.0), d, p.dim, 11.0, Font::Ui, Al::Left);
            p.text(r(x, y, w, 16.0), &a, p.dim, 11.0, Font::Ui, Al::Right);
        }
        if hist.is_empty() { p.text(r(x, 90.0, w, 16.0), &st.tr("пока без дел"), p.dim, 11.0, Font::Ui, Al::Left); }
        let n = if forced { [24, 17, 41] } else { self.s.counts };
        for (i, l) in ["правок", "команд", "чтений"].iter().enumerate() {
            let cx = x + i as f32 * w / 3.0;
            p.text(r(cx, p.card.h - 46.0, w / 3.0, 22.0), &n[i].to_string(), p.fg, 18.0, Font::Num, Al::Left);
            p.text(r(cx, p.card.h - 26.0, w / 3.0 - 4.0, 14.0), &st.tr(l), p.dim, 11.0, Font::Ui, Al::Left);
        }
        // ---- персонаж: чуть левее центра, справа место для лупы/терминала/листка ----
        let (ox, oy) = (t.cx() - 8.0 * PX - if matches!(s, "run" | "edit") { PX } else { 0.0 }, t.cy() - 3.0 * PX);
        let [dx, lift, sx, sy, angle] = self.motion(s).map(|v| v as f32);
        let sw = PX * ((10.0 - lift * 1.2) * sx).max(5.0);
        let sh = PX * (1.1 - lift * 0.1).max(0.6);
        p.oval((ox + PX * 6.0 + dx * PX, oy + 7.1 * PX + sh / 2.0), sw / 2.0, sh / 2.0, alpha([0.0; 4], if p.dark { 60.0 } else { 35.0 } * (1.0 - lift * 0.18).max(0.35)));
        let sweat = matches!(s, "think" | "read" | "edit" | "run" | "web") && self.s.working() && now - self.s.started.unwrap() > 600.0;
        let cells = sprite::sprite(s, self.frame, sweat, sprite::new_year());
        if self.anim.as_ref().is_none_or(|a| a.0 != cells) { let (i, c0, r0) = bake(&cells); self.anim = Some((cells, i, c0, r0)); }
        let (_, img, c0, r0) = self.anim.as_ref().unwrap();
        let clip = r(t.x + 6.0, t.y + 6.0, t.w - 12.0, t.h - 12.0);
        // опора — середина ног: от неё растягиваемся, сплющиваемся и наклоняемся
        let foot = (ox + PX * 6.0 + dx * PX, oy + 7.0 * PX - lift * PX);
        p.clip(None, clip, 1.0, None, || p.put_at(foot.0, foot.1, 1.0, angle, || {
            let q = r((ox + *c0 as f32 * PX + dx * PX - foot.0) * sx, (oy + *r0 as f32 * PX - lift * PX - foot.1) * sy, img.w as f32 * sx, img.h as f32 * sy);
            p.image(img, q, None);
        }));
        p.dot((pill.x + 11.5, pill.cy()), 3.5, if s != "idle" && s != "done" && self.frame % 2 == 1 { alpha(c, 110.0) } else { c });
    }
}
/// Клетки -> картинка (по PX точек на клетку): целиком её можно наклонять без щелей между клетками.
pub fn bake(cells: &[sprite::Cell]) -> (Img, i32, i32) {
    let (c0, r0) = (cells.iter().map(|c| c.0).min().unwrap_or(0), cells.iter().map(|c| c.1).min().unwrap_or(0));
    let n = PX as i32;
    let (w, h) = ((cells.iter().map(|c| c.0).max().unwrap_or(0) - c0 + 1) * n, (cells.iter().map(|c| c.1).max().unwrap_or(0) - r0 + 1) * n);
    let mut px = vec![0u8; (w * h * 4) as usize];
    for (c, row, k) in cells {
        for y in 0..n { for x in 0..n { let i = ((((row - r0) * n + y) * w + (c - c0) * n + x) * 4) as usize; px[i..i + 4].copy_from_slice(&[*k as u8, (k >> 8) as u8, (k >> 16) as u8, 255]); } }
    }
    (Img::new(Pic { w: w as u32, h: h as u32, px }), c0, r0)
}
