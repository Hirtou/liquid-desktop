//! Пиксельный Клод: кадры (клетки) и плавное движение поверх них. Тело — колонки 2..9, строки 0..4.
use std::f64::consts::PI;
pub type Cell = (i32, i32, u32);
pub const BODY: u32 = 0xD97757;
const EYE: u32 = 0x16161a;
const GRAY: u32 = 0x9aa0aa;
const GREEN: u32 = 0x4ade80;
const YELLOW: u32 = 0xffd23f;
const TERM: u32 = 0x1d2027;
const PAPER: u32 = 0xf4f5f8;
const EDGE: u32 = 0xc3c8d2;
const HEART: u32 = 0xff5a7a;
const SWEAT: u32 = 0x5ab8ff;
const BLUSH: u32 = 0xff8fab;
const STAR: u32 = 0xffe066;
const LATE: u32 = 0x3a3f4b;
const HAT: u32 = 0xe5484d;
const CONFETTI: [u32; 6] = [0xffd23f, 0xff5a7a, 0x4ade80, 0x60a5fa, 0xa78bfa, 0xfb923c];
/// Новогодний колпак: с 20 декабря по 10 января.
pub fn new_year() -> bool { let n = crate::time::now(); (n.month == 12 && n.day >= 20) || (n.month == 1 && n.day <= 10) }
pub fn sprite(s: &str, f: i32, sweat: bool, hat: bool) -> Vec<Cell> {
    let mut v: Vec<Cell> = Vec::with_capacity(160);
    let mut many = |l: &[(i32, i32)], dx: i32, dy: i32, c: u32| v.extend(l.iter().map(|p| (p.0 + dx, p.1 + dy, c)));
    let mut rect = |x0: i32, x1: i32, y0: i32, y1: i32, c: u32| { let l: Vec<_> = (x0..x1).flat_map(|x| (y0..y1).map(move |y| (x, y))).collect(); many(&l, 0, 0, c); };
    rect(2, 10, 0, 5, BODY);
    let up = f % 2;
    let mirror = |l: &[(i32, i32)]| l.iter().map(|p| (11 - p.0, p.1)).collect::<Vec<_>>();
    let base = [(0, 2), (1, 2), (0, 3), (1, 3)];
    let (mut left, mut right) = (base.to_vec(), mirror(&base));
    match s { // руки
        "edit" => { left = vec![(0, 2 - up), (1, 2 - up), (0, 3 - up), (1, 3 - up)]; right = vec![(10, 1 + up), (11, 1 + up), (10, 2 + up), (11, 2 + up)]; }
        "ask" | "greet" => right = if up == 1 { vec![(10, 2), (11, 1), (11, 0)] } else { vec![(10, 2), (11, 2), (11, 1)] },
        "party" | "shock" => { left = vec![(1, 1), (0, 0), (1, 2)]; right = mirror(&left); }
        "dance" => { let (u, d) = ([(1, 2), (0, 1), (0, 0)], [(1, 2), (0, 2), (0, 3)]); let a = f % 4 < 2; left = if a { u } else { d }.to_vec(); right = mirror(if a { &d } else { &u }); }
        "stretch" => { left = vec![(1, 1), (1, 0), (1, -1), (1, -2)]; right = mirror(&left); }
        "sad" | "tired" => { left = vec![(1, 2), (1, 3), (0, 3), (0, 4)]; right = mirror(&left); }
        "angry" => { left = vec![(1, 2), (0, 1 + up), (1, 1 + up)]; right = vec![(10, 2), (11, 2 - up), (10, 2 - up)]; }
        "coffee" => right = if f % 8 >= 5 { vec![(10, 2), (11, 2)] } else { vec![(10, 3), (11, 3)] },
        "laugh" => { left = vec![(1, 3), (2, 4)]; right = mirror(&left); }
        "blush" => { left = vec![(1, 3), (2, 4), (3, 4)]; right = mirror(&left); }
        "zen" => { left = vec![(1, 3), (0, 3), (-1, 2)]; right = mirror(&left); }
        "thumbs" => right = vec![(10, 2), (11, 2), (12, 2), (12, 1), (12, 0)],
        "starstruck" => { left = vec![(1, 2), (1, 1)]; right = mirror(&left); }
        "sneeze" if f % 8 >= 5 => right = vec![(10, 2), (11, 2), (12, 2)],
        _ => {}
    }
    many(&left, 0, 0, BODY);
    many(&right, 0, 0, BODY);
    for (i, c) in [2, 4, 7, 9].into_iter().enumerate() { // ножки; бегом — по очереди
        let lift = (matches!(s, "run" | "edit" | "idle") && (i as i32 + f) % 2 == 0 && (s != "idle" || matches!(f % 12, 5 | 6))) || (s == "blush" && c == 9 && f % 4 < 2);
        many(&[(c, 5)], 0, 0, BODY);
        if !lift && s != "zen" { many(&[(c, 6)], 0, 0, BODY); }
    }
    const LINE: [(i32, i32); 4] = [(3, 1), (4, 1), (7, 1), (8, 1)];
    const HAPPY: [(i32, i32); 6] = [(2, 1), (3, 0), (4, 1), (7, 1), (8, 0), (9, 1)];
    const MOUTH: [(i32, i32); 4] = [(5, 3), (6, 3), (5, 4), (6, 4)];
    let mut eye = |l: &[(i32, i32)]| many(l, 0, 0, EYE);
    match s { // глаза и рот
        "sleep" => eye(&LINE),
        "greet" | "love" | "party" | "dance" => eye(&HAPPY),
        "oops" => for c in [3, 8] { eye(&[(c - 1, 0), (c + 1, 0), (c, 1), (c - 1, 2), (c + 1, 2)]); },
        "sad" => eye(&[(3, 2), (8, 2), (4, 1), (7, 1), (5, 3), (6, 3), (4, 4), (7, 4)]),
        "angry" => eye(&[(3, 0), (4, 1), (8, 0), (7, 1), (3, 2), (8, 2), (4, 4), (5, 4), (6, 4), (7, 4)]),
        "shock" => { for c in [3, 7] { eye(&[(c, 0), (c + 1, 0), (c, 1), (c + 1, 1)]); } eye(&MOUTH); }
        "tired" | "yawn" | "stretch" => {
            eye(&LINE);
            if s == "tired" { many(&LINE, 0, 1, LATE); }
            else if (s == "yawn" && matches!(f % 6, 2..=4)) || (s == "stretch" && matches!(f % 6, 1..=3)) { eye(&MOUTH); }
        }
        "cool" => { rect2(&mut many, 2, 10, 1, EYE); many(&LINE, 0, 1, EYE); if f % 8 < 2 { many(&[(3, 1), (7, 1)], 0, 0, PAPER); } rect2(&mut many, 4, 8, 4, EYE); }
        "dizzy" => for c in [3, 8] { eye(&[(c - 1, 0), (c, 0), (c + 1, 0), (c - 1, 1), (c + 1, 1), (c - 1, 2), (c, 2), (c + 1, 2)]); },
        "wink" => { eye(&[(3, 1)]); if f % 6 < 3 { eye(&[(7, 1), (8, 0), (9, 1)]) } else { eye(&[(8, 1)]) } eye(&[(5, 3), (6, 3)]); }
        "worried" => eye(&[(3, 1), (8, 1), (4, 0), (7, 0), (4, 3), (5, 4), (6, 3), (7, 4)]),
        "coffee" => if f % 8 >= 5 { eye(&LINE) } else { eye(&[(3, 1), (8, 1)]) },
        "curious" => { let e = [-1, 0, 1, 0][(f / 2 % 4) as usize]; eye(&[(4 + e, 1), (7 + e, 1)]); }
        "laugh" | "thumbs" => { eye(&HAPPY); eye(if s == "thumbs" { &[(4, 3), (5, 4), (6, 4), (7, 3)] } else if up == 1 { &MOUTH } else { &[(4, 3), (5, 3), (6, 3), (7, 3), (5, 4), (6, 4)] }); }
        "blush" => { eye(&[(3, 2), (8, 2)]); many(&[(2, 3), (9, 3)], 0, 0, BLUSH); many(&[(5, 4), (6, 4)], 0, 0, EYE); }
        "zen" => { for c in [3, 8] { eye(&[(c - 1, 1), (c, 2), (c + 1, 1)]); } eye(&[(5, 4), (6, 4)]); }
        "sneeze" => if f % 8 < 5 { eye(&LINE); if f % 8 >= 3 { eye(&[(5, 3), (6, 3)]); } } else { eye(&[(2, 0), (3, 1), (2, 2), (9, 0), (8, 1), (9, 2)]); eye(&MOUTH); },
        "starstruck" => { for c in [3, 8] { if (f + (c == 8) as i32) % 2 == 0 { many(&[(c, 0), (c - 1, 1), (c, 1), (c + 1, 1), (c, 2)], 0, 0, STAR) } else { many(&[(c, 1)], 0, 0, STAR) } } many(&[(4, 3), (5, 4), (6, 4), (7, 3)], 0, 0, EYE); }
        _ => {
            let e = match s { "read" | "run" => 1, "bored" => [-1, 0, 1, 0][(f / 3 % 4) as usize], _ => 0 };
            let y = !(s == "think" && f % 4 < 2) as i32;
            if !(matches!(s, "idle" | "think" | "web" | "bored") && f % 14 == 13) { eye(&[(3 + e, y), (8 + e, y)]); }
        }
    }
    let t = f % 4;
    match s { // что вокруг
        "think" => for i in 0..t { many(&[(10 + i * 2, -2 - i)], 0, 0, GRAY); },
        "read" => { many(&[(13, -1), (14, -1), (15, 0), (15, 1), (14, 2), (13, 2), (12, 1), (12, 0)], 0, up, GRAY); many(&[(12, 3)], 0, up, GRAY); }
        "run" => { for r in 0..7 { rect2(&mut many, 13, 20, r - 2 , TERM); if r == 5 { break; } } many(&[(14, -1), (15, 0), (14, 1)], 0, 0, GREEN); if up == 1 { many(&[(17, 1), (18, 1)], 0, 0, GREEN); } }
        "web" => { many(&[(8, -1), (8, -2), (9, -3), (10, -3)], 0, 0, GRAY); if up == 1 { many(&[(12, -4), (12, -2)], 0, 0, GRAY); } }
        "edit" => {
            for c in 13..19 { for r in -2..4 { many(&[(c, r)], 0, 0, if c == 13 || c == 18 || r == -2 || r == 3 { EDGE } else { PAPER }); } }
            for i in 0..f % 5 { rect2(&mut many, 14, 14 + if i % 2 == 0 { 4 } else { 3 }, i - 1, GRAY); }
        }
        "done" => if t < 2 { many(&[(0, -2), (11, -3), (13, 0)], 0, 0, YELLOW); },
        "ask" => if t != 3 { many(&[(5, -7), (5, -6), (5, -5), (5, -3)], 0, 0, YELLOW); },
        "sleep" => { let (x, y) = (12 + t / 2, -1 - t); for r in [0, 4] { for c in 0..5 { many(&[(c, r)], x, y, GRAY); } } many(&[(3, 1), (2, 2), (1, 3)], x, y, GRAY); }
        "bored" => for i in 0..f / 2 % 4 { many(&[(11 + i * 2, -2)], 0, 0, GRAY); },
        "greet" => if up == 1 { many(&[(13, -1), (12, -2), (14, -2), (13, -3)], 0, 0, YELLOW); },
        "love" => for i in 0..2 { many(&[(0, 0), (2, 0), (0, 1), (1, 1), (2, 1), (1, 2)], 11 + i * 4, -1 - (f + i * 2) % 4, HEART); },
        "oops" => many(&[(11, -1), (11, 0)], 0, t, SWEAT),
        "party" => for i in 0..12 { many(&[((i * 7 + 3) % 22 - 5, (f * 2 + i * 5) % 14 - 8)], 0, 0, CONFETTI[i as usize % 6]); },
        "sad" => many(&[(2, 3 + f % 3)], 0, 0, SWEAT),
        "angry" => for (d, c) in [(-1, 0), (1, 11)] { let t = f % 3; many(&[(c + d * t, -1 - t), (c + d * t, -2 - t)], 0, 0, GRAY); },
        "shock" => many(&[(12, -4), (12, -3), (12, -2), (12, 0)], 0, 0, YELLOW),
        "tired" | "yawn" => many(&[(0, 0), (1, 0), (2, 0), (1, 1), (0, 2), (1, 2), (2, 2)], 12, -t - 1, GRAY),
        "coffee" => {
            let low = (f % 8 < 5) as i32;
            for r in 1..4 { rect2(&mut many, 12, 15, r + low, PAPER); }
            many(&[(15, 2)], 0, low, PAPER);
            many(&[(13, 2)], 0, low, BODY);
            for i in 0..2 { if (f + i) % 2 != 0 { many(&[(12 + i * 2, -i), (12 + i * 2, -1 - i)], 0, low, GRAY); } }
        }
        "dance" => for (i, c) in [(0, YELLOW), (1, HEART)] { let t = (f + i * 2) % 4; many(&[(1, 0), (1, 1), (1, 2), (0, 2), (2, 0)], if i == 0 { 13 } else { -2 }, if i == 0 { -1 - t } else { -t }, c); },
        "dizzy" => for i in [0, 2, 4] { many(&[[(1, -2), (4, -3), (7, -3), (10, -2), (7, -1), (4, -1)][((f + i) % 6) as usize]], 0, 0, YELLOW); },
        "wink" => if f % 6 < 3 { many(&[(12, -1), (11, -2), (13, -2), (12, -3)], 0, 0, YELLOW); },
        "worried" => many(&[(1, -1 + t), (11, t)], 0, 0, SWEAT),
        "curious" => if f % 6 != 5 { many(&[(0, 0), (1, 0), (2, 0), (2, 1), (1, 2), (1, 4)], 11, -5, YELLOW); },
        "stretch" => if matches!(f % 6, 1 | 2) { many(&[(0, -3), (12, -3)], 0, 0, YELLOW); },
        "laugh" => for (i, (x, y, d)) in [(12, -1, 1), (-1, -1, -1)].into_iter().enumerate() { let t = (f + i as i32 * 2) % 4; many(&[(x + d * t, y - t), (x + d * (t + 1), y - t + 1)], 0, 0, YELLOW); },
        "blush" => if t < 2 { many(&[(0, 0), (2, 0), (0, 1), (1, 1), (2, 1), (1, 2)], 11, -3, HEART); },
        "zen" => for i in [0, 2, 4] { many(&[[(-1, 0), (1, -3), (6, -4), (10, -3), (12, 0), (6, -2)][((f + i) % 6) as usize]], 0, 0, if i > 0 { STAR } else { CONFETTI[4] }); },
        "sneeze" => { let k = f % 8; if k >= 5 { let l = [(12, 2), (14, 1), (13, 4), (16, 3), (15, 0)]; many(&l[..((k - 4) * 2).min(5) as usize], 0, 0, SWEAT); many(&[(12, -4), (12, -3), (12, -2), (12, 0)], 0, 0, YELLOW); } }
        "starstruck" => for (i, (c, r)) in [(-2, -2), (12, -3), (14, 2), (-3, 3), (6, -4)].into_iter().enumerate() { match (f + i as i32) % 3 { 0 => many(&[(0, -1), (-1, 0), (0, 0), (1, 0), (0, 1)], c, r, STAR), 1 => many(&[(c, r)], 0, 0, STAR), _ => {} } },
        "thumbs" => if t < 2 { many(&[(14, -1), (13, -2), (15, -2), (14, -3)], 0, 0, YELLOW); },
        _ => {}
    }
    if hat {
        rect2(&mut many, 2, 10, -1, PAPER);
        for (r, (a, b)) in [(3, 9), (4, 8), (5, 7)].into_iter().enumerate() { rect2(&mut many, a, b, -2 - r as i32, HAT); }
        many(&[(6, -5)], 0, 0, PAPER);
    }
    if sweat && s != "oops" && s != "sleep" && f % 6 < 4 { many(&[(10, -1 + f % 6 / 2)], 0, 0, SWEAT); }
    v
}
fn rect2(many: &mut impl FnMut(&[(i32, i32)], i32, i32, u32), a: i32, b: i32, r: i32, c: u32) { for x in a..b { many(&[(x, r)], 0, 0, c); } }

pub fn big(s: &str) -> bool { matches!(s, "done" | "party" | "love" | "laugh" | "shock" | "dance" | "dizzy" | "oops" | "angry" | "worried" | "sneeze" | "starstruck" | "thumbs" | "blush" | "greet") }
/// Плавная часть: (сдвиг, высота прыжка, растяжение x, y, наклон); since — сколько показано состояние.
pub fn motion(s: &str, t: f64, since: f64) -> [f64; 5] {
    let bump = |x: f64| (PI * x.clamp(0.0, 1.0)).sin();
    let w = |p: f64| (2.0 * PI * t / p).sin();
    let jump = |period: f64, height: f64, air: f64| { // парабола: взлёт — вытягивается, приземление — сплющивается
        let ph = t.rem_euclid(period) / period;
        if ph < air { let u = ph / air; let k = 0.07 * (1.0 - (2.0 * u - 1.0).abs()); [0.0, height * 4.0 * u * (1.0 - u), 1.0 - k * 0.6, 1.0 + k, 0.0] }
        else { let q = bump((ph - air) / (1.0 - air)); [0.0, 0.0, 1.0 + 0.11 * q, 1.0 - 0.13 * q, 0.0] }
    };
    let mut m = match s {
        "done" | "party" => jump(0.88, 3.0, 0.7),
        "love" => jump(0.56, 1.1, 0.6),
        "starstruck" => { let mut j = jump(0.7, 1.4, 0.6); j[4] = 4.0 * w(1.4); j }
        "thumbs" => jump(1.1, 0.8, 0.5),
        "laugh" => { let a = w(0.3).abs(); [0.0, 0.35 * a, 1.0 + 0.04 * a, 1.0 - 0.05 * a, 3.0 * w(0.6)] }
        "shock" => [0.0, 2.4 * (-since * 3.2).exp() * (since * 7.0).cos().abs(), 1.0, 1.0 + 0.08 * (-since * 4.0).exp(), 0.0],
        "dance" => { let a = w(0.76); [0.9 * a, 0.8 * a.abs(), 1.0, 1.0, 7.0 * a] }
        "dizzy" => [0.6 * (2.0 * PI * t / 1.3 + 0.8).sin(), 0.0, 1.0, 1.0, 11.0 * w(1.3)],
        "oops" | "angry" | "worried" => [if s == "angry" { 0.6 } else { 0.4 } * (2.0 * PI * t * 9.0).sin(), 0.0, 1.0, 1.0, 0.0],
        "blush" => [0.0, 0.0, 1.0, 1.0 + 0.02 * w(0.8), 4.0 * w(1.6)],
        "stretch" => { let u = bump(t.rem_euclid(2.2) / 2.2); [0.0, 0.0, 1.0 - 0.04 * u, 1.0 + 0.09 * u, 0.0] }
        "zen" => [0.0, 1.3 + 0.5 * w(3.2), 1.0, 1.0, 0.0],
        "sneeze" => {
            let ph = t.rem_euclid(1.44) / 1.44;
            if ph < 0.6 { let u = (ph / 0.6).powi(2); [0.0, 0.0, 1.0 + 0.03 * u, 1.0 + 0.07 * u, 0.0] } else { let k = bump((ph - 0.6) / 0.4); [-0.9 * k, 0.0, 1.0 + 0.06 * k, 1.0 - 0.08 * k, -6.0 * k] }
        }
        "sleep" => [0.0, 0.0, 1.0 - 0.02 * w(3.6), 1.0 + 0.045 * w(3.6), 0.0],
        "edit" | "run" | "read" | "web" => [0.0, 0.0, 1.0 - 0.01 * w(1.4), 1.0 + 0.022 * w(1.4), 0.0],
        _ => [0.0, 0.0, 1.0 - 0.013 * w(2.6), 1.0 + 0.03 * w(2.6), 0.0],
    };
    if since < 0.6 { let p = 1.0 - 0.14 * (-since * 9.0).exp() * (since * 21.0).cos(); m[2] *= p; m[3] *= p; }
    m
}
#[cfg(test)]
mod tests {
    /// Все кадры всех состояний совпадают с Python (tests/sprite.txt снят со widgets/claude.py): что видно в каждой клетке.
    #[test]
    fn same_as_python() {
        let mut n = 0;
        for l in include_str!("../tests/sprite.txt").lines() {
            let p: Vec<&str> = l.split(' ').collect();
            let (f, sweat, hat): (i32, bool, bool) = (p[1].parse().unwrap(), p[2] == "1", p[3] == "1");
            let mut m = std::collections::BTreeMap::new();
            for (c, r, k) in super::sprite(p[0], f, sweat, hat) { m.insert((c, r), k); }
            let mut h: u64 = 1469598103934665603;
            for ((c, r), k) in m { for x in [c as i64, r as i64, k as i64] { h = (h ^ x as u64).wrapping_mul(1099511628211); } }
            assert_eq!(h.to_string(), p[4], "{l}");
            n += 1;
        }
        assert!(n > 5000);
        for l in include_str!("../tests/motion.txt").lines() {
            let p: Vec<&str> = l.split(' ').collect();
            let v = super::motion(p[0], p[1].parse().unwrap(), p[2].parse().unwrap());
            for i in 0..5 { assert!((v[i] - p[3 + i].parse::<f64>().unwrap()).abs() < 1e-6, "{l} {v:?}"); }
        }
    }
}
