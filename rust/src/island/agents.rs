//! Помощники на острове: что сейчас делает Claude Code, Codex или Antigravity (файлы состояния пишут хуки) и их фигурки.
use crate::config::Words;
use crate::paint::*;
use serde_json::Value;
use std::path::PathBuf;
use std::time::SystemTime;

pub const NAMES: [(&str, &str); 3] = [("claude", "Claude"), ("codex", "Codex"), ("antigravity", "Antigravity")];
const WORK: [&str; 6] = ["think", "read", "edit", "run", "web", "greet"];
pub fn works(s: &str) -> bool { WORK.contains(&s) }
pub fn name(a: &str) -> &'static str { NAMES.iter().find(|n| n.0 == a).map(|n| n.1).unwrap_or("Claude") }
pub fn speed(s: &str) -> u64 {
    match s { "idle" => 320, "think" => 260, "read" => 300, "edit" => 130, "run" => 150, "web" => 240, "done" => 110, "ask" => 220, "sleep" => 600, "bored" => 420, "greet" => 170, "love" => 140, "oops" => 110, "party" => 110, _ => 300 }
}
pub fn text(w: &Words, s: &str) -> String {
    w.tr(match s {
        "think" => "Думаю…", "done" => "Готово!", "ask" => "Нужен твой ответ!", "web" => "Ищу в интернете", "read" => "Читаю…", "edit" => "Правлю…", "run" => "Запускаю…",
        "greet" => "Привет! Берусь", "oops" => "Ой, ошибка — разбираюсь", "party" => "Большая задача готова!", "sleep" => "Сплю… разбуди задачей", "bored" => "Скучаю…", "love" => "Мне приятно!", _ => "Жду тебя",
    })
}
pub fn color(a: &str, s: &str) -> Col {
    match s { "ask" => rgb(0xffd60a), "done" => rgb(0x30d158), "oops" => rgb(0xff453a), _ => match a { "codex" => rgb(CODEX), "antigravity" => rgb(AGY.0), _ => rgb(BODY) } }
}
/// Файл состояния, перечитывается только когда изменился.
#[derive(Default)]
pub struct Agents { cache: [(Option<SystemTime>, Value); 3] }
#[derive(Clone, Default)]
pub struct Now { pub who: &'static str, pub state: &'static str, pub detail: String, pub started: Option<f64>, pub finished: bool }
fn state(s: &Value, now: f64) -> Option<&'static str> {
    let st = s["state"].as_str().unwrap_or("idle");
    let age = now - s["time"].as_f64().unwrap_or(0.0);
    if age > 600.0 { return None; }
    match st {
        "ask" => Some("ask"),
        "done" => (age <= 8.0).then_some("done"),
        "oops" => Some(if age < 4.0 { "oops" } else { "think" }),
        "think" if s["started"].as_f64().is_some_and(|t| t > 0.0 && now - t < 2.5) && !truthy(&s["finished"]) => Some("greet"),
        _ => WORK.iter().find(|w| **w == st).copied(),
    }
}
fn truthy(v: &Value) -> bool { !(v.is_null() || *v == false || v.as_f64() == Some(0.0)) }
impl Agents {
    pub fn pick(&mut self, dir: &PathBuf, now: f64) -> Option<Now> {
        let mut best: Option<((i32, f64), Now)> = None;
        for (i, (a, _)) in NAMES.iter().enumerate() {
            let p = dir.join(format!("{a}_status.json"));
            let Ok(m) = std::fs::metadata(&p).and_then(|m| m.modified()) else { continue };
            if self.cache[i].0 != Some(m) {
                if let Some(v) = std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok()) { self.cache[i] = (Some(m), v); }
            }
            let s = &self.cache[i].1;
            let Some(st) = state(s, now) else { continue };
            let key = (match st { "ask" => 0, "done" => 1, "oops" => 2, _ => 3 }, -s["time"].as_f64().unwrap_or(0.0));
            if best.as_ref().is_none_or(|b| key < b.0) {
                best = Some((key, Now { who: a, state: st, detail: s["detail"].as_str().unwrap_or("").into(), started: s["started"].as_f64().filter(|t| *t > 0.0), finished: truthy(&s["finished"]) }));
            }
        }
        best.map(|b| b.1)
    }
}
pub fn open_app(a: &str) {
    use windows::Win32::System::Registry::*;
    let mut k = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, &windows::core::HSTRING::from(a), 0, KEY_READ, &mut k) }.is_ok() {
        unsafe { let _ = RegCloseKey(k); }
        crate::win::open(&format!("{a}://"));
    }
}

// ---------- фигурки ----------
const BODY: u32 = 0xD97757;
const EYE: u32 = 0x16161a;
const GRAY_: u32 = 0x9aa0aa;
const GREEN: u32 = 0x4ade80;
const YELLOW: u32 = 0xffd23f;
const CODEX: u32 = 0xd5dbe5;
const AGY: (u32, u32, u32, u32) = (0x9fb6ff, 0x7a6cf2, 0xf2c85b, 0x7fe3ff);
type Cells = Vec<(i32, i32, u32)>;
pub fn cells(st: &str, f: i32, who: &str) -> Cells {
    let (mut dx, mut dy) = (0, 0);
    match st {
        "done" | "party" => dy = [0, -1, -2, -3, -2, -1, 0, 0][(f % 8) as usize],
        "love" => dy = [0, -1, -1, 0][(f % 4) as usize],
        "oops" => dx = [0, 1, 0, -1][(f % 4) as usize],
        _ if who == "antigravity" && st != "sleep" => dy = [0, 0, -1, -1][(f / 2 % 4) as usize],
        _ => {}
    }
    let mut v: Cells = Vec::with_capacity(120);
    let mut put = |c: i32, r: i32, k: u32| v.push((c + dx, r + dy, k));
    let up = f % 2;
    let arms = |put: &mut dyn FnMut(i32, i32, u32), col: u32| {
        let (mut l, mut r) = (vec![(0, 2), (1, 2), (0, 3), (1, 3)], vec![(10, 2), (11, 2), (10, 3), (11, 3)]);
        match st {
            "edit" => { l = vec![(0, 2 - up), (1, 2 - up), (0, 3 - up), (1, 3 - up)]; r = vec![(10, 1 + up), (11, 1 + up), (10, 2 + up), (11, 2 + up)]; }
            "ask" | "greet" => r = if up == 1 { vec![(10, 2), (11, 1), (11, 0)] } else { vec![(10, 2), (11, 2), (11, 1)] },
            "party" => { l = vec![(1, 1), (0, 0), (1, 2)]; r = vec![(10, 1), (11, 0), (10, 2)]; }
            _ => {}
        }
        for (c, y) in l.into_iter().chain(r) { put(c, y, col); }
    };
    let mut cols = (3, 8);
    match who {
        "codex" => {
            for c in 2..10 { for r in 0..5 { put(c, r, CODEX); } }
            arms(&mut put, CODEX);
            for (i, c) in [3, 8].into_iter().enumerate() {
                put(c, 5, CODEX);
                if !(matches!(st, "run" | "edit") && (i as i32 + f) % 2 == 0) { put(c, 6, CODEX); }
            }
        }
        "antigravity" => {
            for c in 2..10 { for r in 0..5 { if !matches!((c, r), (2 | 9, 0 | 4)) { put(c, r, if r < 2 { AGY.0 } else { AGY.1 }); } } }
            for c in 0..12 { put(c, 3, AGY.2); }
            if st != "sleep" { put(6, 5, AGY.3); if up == 1 { put(5, 5, AGY.3); put(6, 6, AGY.3); } }
            cols = (4, 7);
        }
        _ => {
            for c in 2..10 { for r in 0..5 { put(c, r, BODY); } }
            arms(&mut put, BODY);
            for (i, c) in [2, 4, 7, 9].into_iter().enumerate() {
                put(c, 5, BODY);
                if !((matches!(st, "run" | "edit") || (st == "idle" && matches!(f % 12, 5 | 6))) && (i as i32 + f) % 2 == 0) { put(c, 6, BODY); }
            }
        }
    }
    let (a, b) = cols; // глаза
    match st {
        "sleep" => for c in [a, a + 1, b - 1, b] { put(c, 1, EYE); },
        "greet" | "love" | "party" => for c in [a, b] { put(c - 1, 1, EYE); put(c, 0, EYE); put(c + 1, 1, EYE); },
        "oops" => for c in [a, b] { for (x, y) in [(c - 1, 0), (c + 1, 0), (c, 1), (c - 1, 2), (c + 1, 2)] { put(x, y, EYE); } },
        _ => {
            let blink = matches!(st, "idle" | "think" | "web" | "bored") && f % 14 == 0;
            let ex = if matches!(st, "read" | "run") { 1 } else if st == "bored" { [-1, 0, 1, 0][(f / 3 % 4) as usize] } else { 0 };
            let ey = if st == "think" && f % 4 < 2 { 0 } else { 1 };
            if !blink { put(a + ex, ey, EYE); put(b + ex, ey, EYE); }
        }
    }
    if who == "codex" && !matches!(st, "sleep" | "oops") {
        let fast = matches!(st, "think" | "edit" | "run" | "web");
        if (if fast { up == 1 } else { f % 6 < 4 }) || matches!(st, "ask" | "greet" | "love" | "party" | "done") { put(5, 3, GREEN); put(6, 3, GREEN); }
    }
    match st { // что в руках и вокруг
        "think" => for i in 0..f % 4 { put(10 + i * 2, -2 - i, GRAY_); },
        "read" => { for (c, r) in [(13, -1), (14, -1), (15, 0), (15, 1), (14, 2), (13, 2), (12, 1), (12, 0)] { put(c, r + up, GRAY_); } put(12, 3 + up, GRAY_); }
        "run" => {
            for c in 13..20 { for r in -2..4 { put(c, r, 0x1d2027); } }
            for (c, r) in [(14, -1), (15, 0), (14, 1)] { put(c, r, GREEN); }
            if up == 1 { put(17, 1, GREEN); put(18, 1, GREEN); }
        }
        "web" => { for (c, r) in [(8, -1), (8, -2), (9, -3), (10, -3)] { put(c, r, GRAY_); } if up == 1 { put(12, -4, GRAY_); put(12, -2, GRAY_); } }
        "edit" => {
            for c in 13..19 { for r in -2..4 { put(c, r, if c == 13 || c == 18 || r == -2 || r == 3 { 0xc3c8d2 } else { 0xf4f5f8 }); } }
            for i in 0..f % 5 { for c in 14..14 + if i % 2 == 0 { 4 } else { 3 } { put(c, -1 + i, GRAY_); } }
        }
        "done" => if f % 4 < 2 { for (c, r) in [(0, -2), (11, -3), (13, 0)] { put(c, r - dy, YELLOW); } },
        "ask" => if f % 4 != 3 { for r in [-7, -6, -5, -3] { put(5, r - dy, YELLOW); } },
        "greet" => if up == 1 { for (c, r) in [(13, -1), (12, -2), (14, -2), (13, -3)] { put(c, r, YELLOW); } },
        "oops" => { let t = f % 4; put(11, -1 + t, 0x5ab8ff); put(11, t, 0x5ab8ff); }
        "sleep" => { let t = f % 4; let (x, y) = (12 + t / 2, -1 - t); for c in 0..5 { put(x + c, y, GRAY_); put(x + c, y + 4, GRAY_); } for (c, r) in [(3, 1), (2, 2), (1, 3)] { put(x + c, y + r, GRAY_); } }
        "bored" => for i in 0..f / 2 % 4 { put(11 + i * 2, -2, GRAY_); },
        "love" => for i in 0..2 { let t = (f + i * 2) % 4; for (c, r) in [(0, 0), (2, 0), (0, 1), (1, 1), (2, 1), (1, 2)] { put(11 + i * 4 + c, -1 - t + r - dy, 0xff5a7a); } },
        "party" => for i in 0..12 { put((i * 7 + 3) % 22 - 5, (f * 2 + i * 5) % 14 - 8 - dy, [0xffd23f, 0xff5a7a, 0x4ade80, 0x60a5fa, 0xa78bfa, 0xfb923c][(i % 6) as usize]); },
        _ => {}
    }
    v
}
/// ms — часы для движения; body — только сама фигурка, без предметов.
pub fn sprite(p: &Paint, x0: f32, y0: f32, px: f32, st: &str, body: bool, who: &str, ms: u64) {
    for (c, r, k) in cells(st, (ms / speed(st)) as i32, who) {
        if body && !((0..=11).contains(&c) && (-1..=6).contains(&r)) { continue; }
        p.round(crate::paint::r(x0 + c as f32 * px, y0 + r as f32 * px, px + 0.3, px + 0.3), 0.0, rgb(k));
    }
}
pub fn icon(p: &Paint, who: &str, st: &str, c: (f32, f32), size: f32, ms: u64) {
    let px = size / 7.0;
    sprite(p, c.0 - 6.0 * px, c.1 - 3.5 * px, px, st, true, who, ms);
}
