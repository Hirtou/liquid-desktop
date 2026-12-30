//! Значки погоды и виджетов: всё рисуется линиями в квадрате 100×100.
use crate::paint::*;
const SUN: (Col, Col) = (rgb(0xFFD54A), rgb(0xFFA62B));
const MOON: (Col, Col) = (rgb(0xFFE38A), rgb(0xF7B733));
const W: Col = [1.0; 4];

pub fn weather_kind(code: i64, day: bool) -> &'static str {
    match code {
        0 => if day { "sun" } else { "moon" },
        1 | 2 => if day { "sun_cloud" } else { "moon_cloud" },
        45 | 48 => "fog",
        51..=57 => "drizzle",
        61..=67 | 80..=82 => "rain",
        71..=77 | 85 | 86 => "snow",
        95.. => "storm",
        _ => "cloud",
    }
}
fn sun(p: &Paint, x: f32, y: f32, q: f32) {
    for i in 0..8 {
        let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        p.line((x + c * q * 1.35, y + s * q * 1.35), (x + c * q * 1.7, y + s * q * 1.7), SUN.1, q * 0.16, false);
    }
    p.radial((x, y), q, (x - q * 0.3, y - q * 0.3), q * 1.3, &[(0.0, SUN.0), (1.0, SUN.1)]);
}
fn sparkle(p: &Paint, x: f32, y: f32, s: f32, c: Col) {
    // четыре вогнутые дуги: квадратичная кривая через центр
    let k = |v: f32| v / 3.0;
    p.fill(&p.path((x, y - s), &[
        [(x, y - k(s)), (x + k(s), y), (x + s, y)], [(x + k(s), y), (x, y + k(s)), (x, y + s)],
        [(x, y + k(s)), (x - k(s), y), (x - s, y)], [(x - k(s), y), (x, y - k(s)), (x, y - s)]], &[], true), c);
}
fn moon(p: &Paint, x: f32, y: f32, q: f32, stars: bool) {
    let g = p.join(&p.disc((x, y), q, q), &p.disc((x + q * 0.55, y - q * 0.45), q * 0.85, q * 0.85), true);
    p.fill_grad(&g, (x - q, y - q), (x + q, y + q), &[(0.0, MOON.0), (1.0, MOON.1)]);
    if stars { for (sx, sy, s) in [(x + q * 0.95, y - q * 0.9, q * 0.32), (x + q * 1.35, y - q * 0.2, q * 0.2)] { sparkle(p, sx, sy, s, MOON.0); } }
}
fn cloud(p: &Paint, x: f32, y: f32, w: f32, dark: bool) {
    let h = w * 0.5;
    let a = p.join(&p.slab(r(x, y - h * 0.62, w, h * 0.62), h * 0.31), &p.disc((x + w * 0.32, y - h * 0.62), w * 0.2, w * 0.2), false);
    let g = p.join(&a, &p.disc((x + w * 0.6, y - h * 0.7), w * 0.27, w * 0.27), false);
    let (t, b) = if dark { (rgb(0xB9C2D0), rgb(0x7D889B)) } else { (rgb(0xFFFFFF), rgb(0xC9D3E3)) };
    p.fill_grad(&g, (0.0, y - h * 1.3), (0.0, y), &[(0.0, t), (1.0, b)]);
    p.stroke(&g, [0.0, 0.0, 0.0, 22.0 / 255.0], w * 0.012);
}
fn drops(p: &Paint, xs: &[f32], y: f32, len: f32) { for x in xs { p.line((*x, y), (x - len * 0.35, y + len), rgb(0x47A3FF), 6.0, false); } }

/// Значок погоды в квадрате со стороной size.
pub fn weather(p: &Paint, kind: &str, x: f32, y: f32, size: f32) {
    p.put_at(x, y, size / 100.0, 0.0, || match kind {
        "sun" => sun(p, 50.0, 50.0, 22.0),
        "moon" => moon(p, 44.0, 54.0, 28.0, true),
        "sun_cloud" => { sun(p, 38.0, 38.0, 17.0); cloud(p, 22.0, 82.0, 70.0, false); }
        "moon_cloud" => { moon(p, 38.0, 40.0, 20.0, false); cloud(p, 22.0, 82.0, 70.0, false); }
        "fog" => {
            cloud(p, 14.0, 58.0, 72.0, false);
            for (i, (a, b)) in [(18.0, 70.0), (28.0, 84.0)].into_iter().enumerate() { let y = 70.0 + i as f32 * 13.0; p.line((a, y), (b, y), rgb(0xAEB8C8), 6.0, false); }
        }
        "rain" => { cloud(p, 12.0, 62.0, 76.0, true); drops(p, &[36.0, 54.0, 72.0], 70.0, 18.0); }
        "drizzle" => { cloud(p, 12.0, 62.0, 76.0, false); drops(p, &[40.0, 62.0], 70.0, 11.0); }
        "snow" => {
            cloud(p, 12.0, 60.0, 76.0, false);
            for (i, x) in [34.0, 52.0, 70.0f32].into_iter().enumerate() {
                let (s, y) = (7.0, 76.0 + (i % 2) as f32 * 8.4);
                for k in 0..3 { let (b, a) = (k as f32 * std::f32::consts::FRAC_PI_3).sin_cos(); p.line((x - a * s, y - b * s), (x + a * s, y + b * s), rgb(0x8CC4FF), s * 0.28, false); }
            }
        }
        "storm" => {
            cloud(p, 12.0, 60.0, 76.0, true);
            p.poly(&[(0.15, 0.0), (0.65, 0.0), (0.45, 0.42), (0.8, 0.42), (0.2, 1.1), (0.35, 0.58), (0.0, 0.58)].map(|(a, b)| (42.0 + a * 34.0, 58.0 + b * 34.0)), rgb(0xFFC93C));
            drops(p, &[30.0, 76.0], 70.0, 12.0);
        }
        _ => cloud(p, 10.0, 76.0, 80.0, false),
    });
}

const TILES: [(&str, u32, u32); 39] = [
    ("meteoclock", 0x3B4152, 0x1E2230), ("clock", 0x5B8CFF, 0x2F5BEA), ("analog", 0xF2F4F8, 0xC9D0DC), ("system", 0x36C08E, 0x159A6B), ("notes", 0xFFD25E, 0xF5A623),
    ("weather", 0x5AB8FF, 0x2C7BEA), ("calendar", 0xFFFFFF, 0xE7EAF0), ("network", 0x8A6CFF, 0x5B3FE0), ("photo", 0xFF8A7A, 0xE5486B), ("gif", 0xB58CFF, 0x6D3FE0),
    ("folder", 0x5AC8FA, 0x2F7BEA), ("timer", 0xFF8F5A, 0xF2542D), ("todo", 0x4CD3A5, 0x1FA37A), ("worldclock", 0x3EC7E0, 0x1F86C9), ("sun", 0xFFB547, 0xFF7A2F),
    ("currency", 0x5ED39B, 0x22A06B), ("player", 0x2A2D36, 0x121318), ("claude", 0xF4EEE6, 0xE6DCCF), ("countdown", 0xFF8A5C, 0xE5486B), ("water", 0x36D1FF, 0x2F6BFF),
    ("gpu", 0x8BD12F, 0x4F8A10), ("ping", 0x5AB8FF, 0x2C7BEA), ("battery", 0x5EE08A, 0x1FA34A), ("focus", 0xFF8A7A, 0xE5486B), ("moon", 0x3B4152, 0x1E2230), ("quick", 0xFFC93C, 0xF5A623),
    ("tools", 0x4A5366, 0x1F2430), ("visualizer", 0xC084FC, 0x5B3FD6), ("lyrics", 0x2A2D36, 0x121318), ("progress", 0xFFC93C, 0xF2842D), ("stopwatch", 0xFF6B6B, 0xD92D4A),
    ("calc", 0x4B5263, 0x262A36), ("processes", 0x60A5FA, 0x2F5BEA), ("clipboard", 0xA78BFA, 0x6D4AE8), ("habits", 0x4ADE80, 0x159A6B), ("air", 0x7DD3FC, 0x2AA3C9),
    ("volume", 0x7C5CFF, 0x4338CA), ("dice", 0xF87171, 0xC92A3E), ("breathe", 0x2DD4BF, 0x0E8F83),
];
/// Значок виджета для каталога: плитка с градиентом и белым рисунком.
pub fn tile(p: &Paint, name: &str, x: f32, y: f32, size: f32) {
    if let Some(i) = name.strip_prefix("mod_") {
        let (a, b, l) = if i == "block_blast" { (0x6fd0ff, 0x6438e0, "Б") } else { (0x69b7f5, 0x7a3cf0, "F") };
        let q = r(x, y, size, size);
        p.shade(q, size * 0.26, (x, y), (x, y + size), &[(0.0, rgb(a)), (1.0, rgb(b))]);
        return p.text(q, l, [1.0; 4], size * 0.55, Font::Semi, Al::Center);
    }
    let name = name.split('_').next().unwrap_or(name); // photo_2 -> photo
    let (a, b) = TILES.iter().find(|t| t.0 == name).map(|t| (rgb(t.1), rgb(t.2))).unwrap_or((rgb(0x9aa3b5), rgb(0x6b7489)));
    p.put_at(x, y, size / 100.0, 0.0, || {
        let q = r(0.0, 0.0, 100.0, 100.0);
        p.shade(q, 26.0, (0.0, 0.0), (0.0, 100.0), &[(0.0, a), (1.0, b)]);
        p.shade(q, 26.0, (0.0, 0.0), (0.0, 50.0), &[(0.0, alpha(W, 60.0)), (1.0, alpha(W, 0.0))]);
        glyph(p, name);
    });
}
fn glyph(p: &Paint, name: &str) {
    let ln = |a: (f32, f32), b: (f32, f32), c: Col, w: f32| p.line(a, b, c, w, false);
    let bx = |x: f32, y: f32, w: f32, h: f32, q: f32, c: Col| p.round(r(x, y, w, h), q, c);
    match name {
        "clock" | "meteoclock" | "analog" => {
            let ink = if name == "analog" { rgb(0x20232c) } else { W };
            if name == "meteoclock" {
                for i in 0..12 { let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_6).sin_cos(); ln((50.0 + s * 26.0, 50.0 - c * 26.0), (50.0 + s * 32.0, 50.0 - c * 32.0), alpha(W, 150.0), 3.0); }
            } else { p.circle((50.0, 50.0), 28.0, ink, 5.0); }
            ln((50.0, 50.0), (50.0, 32.0), ink, 6.0);
            ln((50.0, 50.0), (63.0, 57.0), ink, 6.0);
            ln((50.0, 58.0), (42.0, 26.0), rgb(0x2f6bff), 3.0);
            p.dot((50.0, 50.0), 4.5, rgb(0x2f6bff));
        }
        "system" => for (i, h) in [22.0, 38.0, 30.0, 48.0].into_iter().enumerate() { bx(24.0 + i as f32 * 14.0, 74.0 - h, 9.0, h, 4.0, W); },
        "notes" => {
            bx(27.0, 22.0, 46.0, 56.0, 8.0, W);
            for (i, w) in [30.0, 30.0, 20.0].into_iter().enumerate() { let y = 38.0 + i as f32 * 11.0; ln((35.0, y), (35.0 + w, y), rgb(0xF5A623), 4.5); }
        }
        "weather" => { sun(p, 40.0, 40.0, 13.0); cloud(p, 24.0, 78.0, 60.0, false); }
        "calendar" => {
            p.clip_round(r(0.0, 0.0, 100.0, 100.0), 26.0, || bx(0.0, 0.0, 100.0, 34.0, 0.0, rgb(0xFF4D4F)));
            p.text(r(0.0, 36.0, 100.0, 56.0), "2", rgb(0x20232c), 42.0, Font::Bold, Al::Center);
        }
        "network" => {
            ln((38.0, 72.0), (38.0, 28.0), W, 7.0);
            p.lines(&[(26.0, 40.0), (38.0, 28.0), (50.0, 40.0)], W, 7.0);
            ln((62.0, 28.0), (62.0, 72.0), W, 7.0);
            p.lines(&[(50.0, 60.0), (62.0, 72.0), (74.0, 60.0)], W, 7.0);
        }
        "timer" => {
            p.circle((50.0, 54.0), 26.0, alpha(W, 90.0), 7.0);
            p.stroke(&p.arc(r(24.0, 28.0, 52.0, 52.0), 90.0, -250.0), W, 7.0);
            ln((44.0, 16.0), (56.0, 16.0), W, 7.0);
            ln((50.0, 54.0), (50.0, 40.0), W, 5.0);
        }
        "todo" => for i in 0..3 {
            let y = 30.0 + i as f32 * 20.0;
            p.lines(&[(22.0, y), (27.0, y + 5.0), (35.0, y - 4.0)], W, 6.0);
            ln((44.0, y), (76.0, y), W, 6.0);
        },
        "worldclock" => {
            p.circle((50.0, 50.0), 27.0, W, 5.0);
            p.stroke_grad(&p.disc((50.0, 50.0), 12.0, 27.0), (0.0, 0.0), (1.0, 1.0), &[(0.0, W), (1.0, W)], 5.0);
            ln((23.0, 50.0), (77.0, 50.0), W, 5.0);
            p.stroke(&p.arc(r(27.0, 20.0, 46.0, 22.0), 200.0, 140.0), W, 5.0);
            p.stroke(&p.arc(r(27.0, 58.0, 46.0, 22.0), 20.0, 140.0), W, 5.0);
        }
        "sun" => {
            ln((16.0, 70.0), (84.0, 70.0), W, 5.0);
            p.fill(&p.arc(r(32.0, 50.0, 36.0, 36.0), 0.0, 180.0), W);
            for a in [30.0, 60.0, 90.0, 120.0, 150.0f32] { let (s, c) = a.to_radians().sin_cos(); ln((50.0 + c * 25.0, 66.0 - s * 25.0), (50.0 + c * 34.0, 66.0 - s * 34.0), W, 5.0); }
        }
        "countdown" => {
            ln((30.0, 22.0), (70.0, 22.0), W, 6.0);
            ln((30.0, 78.0), (70.0, 78.0), W, 6.0);
            p.lines(&[(35.0, 22.0), (35.0, 32.0), (50.0, 50.0), (35.0, 68.0), (35.0, 78.0)], W, 6.0);
            p.lines(&[(65.0, 22.0), (65.0, 32.0), (50.0, 50.0), (65.0, 68.0), (65.0, 78.0)], W, 6.0);
            p.poly(&[(40.0, 72.0), (60.0, 72.0), (50.0, 60.0)], W);
        }
        "gpu" => {
            for i in 0..3 { let o = 34.0 + i as f32 * 16.0; ln((o, 18.0), (o, 28.0), W, 5.0); ln((o, 72.0), (o, 82.0), W, 5.0); ln((18.0, o), (28.0, o), W, 5.0); ln((72.0, o), (82.0, o), W, 5.0); }
            bx(28.0, 28.0, 44.0, 44.0, 8.0, W);
            bx(40.0, 40.0, 20.0, 20.0, 4.0, rgb(0x4F8A10));
        }
        "battery" => {
            p.frame(r(22.0, 34.0, 50.0, 32.0), 9.0, W, 5.0);
            bx(75.0, 43.0, 5.0, 14.0, 2.5, W);
            bx(29.0, 41.0, 24.0, 18.0, 4.0, W);
        }
        "ping" => for (i, h) in [18.0, 32.0, 46.0, 60.0].into_iter().enumerate() { bx(22.0 + i as f32 * 15.0, 78.0 - h, 10.0, h, 3.0, W); },
        "focus" => {
            p.oval((50.0, 56.0), 28.0, 25.0, W);
            for a in [-130.0, -90.0, -50.0f32] { let (s, c) = a.to_radians().sin_cos(); p.poly(&[(45.0, 33.0), (55.0, 33.0), (50.0 + c * 16.0, 33.0 + s * 16.0)], rgb(0x22a06b)); }
        }
        "moon" => p.fill(&p.join(&p.disc((50.0, 50.0), 28.0, 28.0), &p.disc((64.0, 40.0), 24.0, 24.0), true), rgb(0xf2eee2)),
        "quick" => p.poly(&[(56.0, 16.0), (28.0, 56.0), (48.0, 56.0), (42.0, 84.0), (72.0, 42.0), (52.0, 42.0)], W),
        "visualizer" => for (i, h) in [26.0, 48.0, 64.0, 40.0, 56.0, 30.0].into_iter().enumerate() { bx(18.0 + i as f32 * 11.5, 50.0 - h / 2.0, 7.0, h, 3.5, W); },
        "tools" => {
            p.frame(r(18.0, 22.0, 64.0, 56.0), 10.0, W, 6.0);
            ln((18.0, 36.0), (82.0, 36.0), W, 6.0);
            p.lines(&[(32.0, 46.0), (44.0, 55.0), (32.0, 64.0)], W, 6.0);
            ln((50.0, 66.0), (66.0, 66.0), W, 6.0);
        }
        "water" => p.fill(&p.path((50.0, 18.0), &[[(72.0, 42.0), (74.0, 56.0), (70.0, 66.0)], [(64.0, 82.0), (36.0, 82.0), (30.0, 66.0)], [(26.0, 56.0), (28.0, 42.0), (50.0, 18.0)]], &[], true), W),
        "claude" => {
            let cell = |c: i32, q: i32, col: Col| bx(8.0 + c as f32 * 7.0, 25.5 + q as f32 * 7.0, 7.4, 7.4, 0.0, col);
            let orange = rgb(0xD97757);
            for q in 0..5 { for c in 2..10 { cell(c, q, orange); } }
            for q in [2, 3] { for c in [0, 1, 10, 11] { cell(c, q, orange); } }
            for q in [5, 6] { for c in [2, 4, 7, 9] { cell(c, q, orange); } }
            for c in [3, 8] { cell(c, 1, rgb(0x16161a)); }
        }
        "lyrics" => {
            let g = rgb(0x1ED760);
            for (y, w, c) in [(30.0, 46.0, alpha(W, 90.0)), (46.0, 60.0, g), (62.0, 40.0, alpha(W, 90.0))] { bx(20.0, y, w, 9.0, 4.5, c); }
            p.dot((76.0, 72.0), 7.0, g);
            ln((82.0, 72.0), (82.0, 50.0), g, 3.0);
        }
        "player" => {
            p.dot((50.0, 50.0), 30.0, rgb(0x1ED760));
            p.dot((50.0, 50.0), 7.0, rgb(0x121318));
            for q in [14.0, 21.0] { p.circle((50.0, 50.0), q, [0.0, 0.0, 0.0, 70.0 / 255.0], 2.5); }
        }
        "currency" => p.text(r(0.0, 0.0, 100.0, 100.0), "$", W, 54.0, Font::Bold, Al::Center),
        "gif" => { bx(16.0, 28.0, 68.0, 44.0, 10.0, W); p.text(r(16.0, 28.0, 68.0, 44.0), "GIF", rgb(0x6D3FE0), 27.0, Font::Bold, Al::Center); }
        "photo" => {
            bx(20.0, 26.0, 60.0, 48.0, 8.0, W);
            p.poly(&[(26.0, 68.0), (44.0, 46.0), (56.0, 60.0), (63.0, 52.0), (74.0, 68.0)], rgb(0xE5486B));
            p.dot((64.0, 38.0), 6.0, rgb(0xFFC93C));
        }
        "folder" => {
            bx(20.0, 20.0, 60.0, 60.0, 16.0, alpha(W, 70.0));
            for (i, c) in [0xFFFFFF, 0xFFD25E, 0xFF8A7A, 0x7CF0B8].into_iter().enumerate() { bx(28.0 + (i % 2) as f32 * 24.0, 28.0 + (i / 2) as f32 * 24.0, 20.0, 20.0, 6.0, rgb(c)); }
        }
        "progress" => for (i, w) in [46.0, 30.0, 54.0].into_iter().enumerate() { let y = 30.0 + i as f32 * 16.0; bx(22.0, y, 56.0, 9.0, 4.5, alpha(W, 70.0)); bx(22.0, y, w, 9.0, 4.5, W); },
        "stopwatch" => {
            p.circle((50.0, 56.0), 25.0, W, 6.0);
            for (a, b) in [((50.0, 56.0), (50.0, 41.0)), ((42.0, 21.0), (58.0, 21.0)), ((50.0, 21.0), (50.0, 30.0))] { ln(a, b, W, 6.0); }
        }
        "calc" => {
            bx(24.0, 20.0, 52.0, 16.0, 4.0, W);
            for i in 0..9 { bx(24.0 + (i % 3) as f32 * 19.0, 42.0 + (i / 3) as f32 * 13.0, 14.0, 9.0, 3.0, if i % 3 == 2 { rgb(0xff9f0a) } else { W }); }
        }
        "processes" => for (i, w) in [48.0, 36.0, 26.0].into_iter().enumerate() { let y = 34.0 + i as f32 * 16.0; p.dot((26.0, y), 4.5, W); bx(36.0, y - 4.0, w, 8.0, 4.0, W); },
        "clipboard" => {
            let c = rgb(0x6D4AE8);
            bx(27.0, 24.0, 46.0, 56.0, 8.0, W);
            bx(39.0, 18.0, 22.0, 13.0, 4.0, c);
            for (i, w) in [28.0, 28.0, 18.0].into_iter().enumerate() { let y = 44.0 + i as f32 * 11.0; ln((36.0, y), (36.0 + w, y), c, 4.0); }
        }
        "habits" => { p.circle((50.0, 50.0), 28.0, W, 6.0); p.lines(&[(38.0, 51.0), (47.0, 60.0), (63.0, 41.0)], W, 7.0); }
        "air" => {
            for (y, x) in [(36.0, 62.0), (50.0, 72.0), (64.0, 54.0)] { ln((22.0, y), (x, y), W, 6.5); }
            for (x, y) in [(56.0, 24.0), (66.0, 38.0), (48.0, 64.0)] { p.stroke(&p.arc(r(x, y, 12.0, 12.0), -90.0, 180.0), W, 6.5); }
        }
        "volume" => {
            let g = p.path((24.0, 42.0), &[], &[(35.0, 42.0), (50.0, 28.0), (50.0, 72.0), (35.0, 58.0), (24.0, 58.0)], true);
            p.fill(&g, W);
            p.stroke(&g, W, 3.0);
            p.stroke(&p.arc(r(44.0, 38.0, 24.0, 24.0), -50.0, 100.0), W, 5.5);
            p.stroke(&p.arc(r(40.0, 28.0, 44.0, 44.0), -48.0, 96.0), W, 5.5);
        }
        "dice" => { bx(24.0, 24.0, 52.0, 52.0, 12.0, W); for v in [37.0, 50.0, 63.0] { p.dot((v, v), 5.5, rgb(0xC92A3E)); } }
        "breathe" => { p.circle((50.0, 50.0), 30.0, alpha(W, 90.0), 5.0); p.circle((50.0, 50.0), 21.0, alpha(W, 170.0), 5.0); p.dot((50.0, 50.0), 11.0, W); }
        _ => {}
    }
}
