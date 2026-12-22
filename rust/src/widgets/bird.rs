//! Flappy Bird / Aleteo (мод Sleza): 5 миров, препятствия, бонусы, скины, звук.
use super::{block::{draw_pin, uni}, *};
use crate::paint::*;
use serde_json::{json, Value};
use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;
use std::time::Instant;
const K: &str = "mod_flappy_bird";
const H: f32 = 352.0;
const HEAD: f32 = 38.0;
const FLOOR: f32 = H - 22.0;
const RAD: f32 = 11.0;
const PILLAR: f32 = 46.0;
const WORLDS: [&str; 5] = ["meadow", "wind", "ice", "volcano", "galaxy"];
struct Rule { amp: f32, freq: f32, gap: f32, hazard: Option<Kind>, fire: usize }
const RULES: [Rule; 5] = [Rule { amp: 0.0, freq: 0.0, gap: 0.0, hazard: None, fire: 0 }, Rule { amp: 24.0, freq: 1.3, gap: -4.0, hazard: None, fire: 0 }, Rule { amp: 0.0, freq: 0.0, gap: -2.0, hazard: Some(Kind::Blade), fire: 0 },
    Rule { amp: 0.0, freq: 0.0, gap: -6.0, hazard: None, fire: 2 }, Rule { amp: 28.0, freq: 1.8, gap: -10.0, hazard: Some(Kind::Orb), fire: 3 }];
const LEVELS: [(&str, f32, f32, f32); 3] = [("easy", 95.0, 132.0, 205.0), ("normal", 118.0, 114.0, 190.0), ("hard", 145.0, 100.0, 182.0)]; // скорость, просвет, шаг
const MEDALS: [(i64, &str); 4] = [(50, "platinum"), (35, "gold"), (20, "silver"), (10, "bronze")];
struct Skin { key: &'static str, need: i64, c: (u32, u32), trail: &'static [u32], rise: bool }
const SKINS: [Skin; 10] = [
    Skin { key: "sun", need: 0, c: (0xFFD54A, 0xF59E0B), trail: &[], rise: false }, Skin { key: "mint", need: 15, c: (0x7EE8B5, 0x16A36E), trail: &[0xB6F5D8, 0x5FD3A0], rise: false },
    Skin { key: "sky", need: 40, c: (0x8FD3FF, 0x2F7FE0), trail: &[0xFFFFFF, 0xBFE6FF], rise: false }, Skin { key: "night", need: 80, c: (0xA99BFF, 0x4B3AA8), trail: &[0xE0D9FF, 0xA99BFF], rise: false },
    Skin { key: "rainbow", need: 150, c: (0xFF7AB6, 0x7A5CFF), trail: &[0xFF6B6B, 0xFFD93D, 0x6BCB77, 0x4D96FF, 0xB15CFF], rise: false }, Skin { key: "fire", need: 230, c: (0xFFB547, 0xE8341C), trail: &[0xFF9F1C, 0xFF4D2D, 0xFFD166], rise: true },
    Skin { key: "ice", need: 330, c: (0xE6F7FF, 0x55A9F0), trail: &[0xFFFFFF, 0xCFEFFF, 0x8FD3FF], rise: false }, Skin { key: "gold", need: 450, c: (0xFFF0A0, 0xD49A00), trail: &[0xFFE27A, 0xFFFFFF, 0xFFC400], rise: false },
    Skin { key: "neon", need: 600, c: (0x6CFFF0, 0xB100FF), trail: &[0x00FFE0, 0xFF2BD6], rise: false }, Skin { key: "galaxy", need: 800, c: (0x7AF0FF, 0x3B1B8F), trail: &[0xFFFFFF, 0x9AF0FF, 0xFF9AF0, 0xFFE27A], rise: false }];
struct Look { sky: [u32; 2], night: [u32; 2], ground: [u32; 2], pillar: [u32; 3], edge: u32 }
const LOOKS: [Look; 5] = [
    Look { sky: [0x69B7F5, 0xFFD9B8], night: [0x17163F, 0x563B78], ground: [0x69C58A, 0x2D2257], pillar: [0x78E8DC, 0xD2FFF6, 0x4C78D6], edge: 0xFFFFFF },
    Look { sky: [0x7AD6C4, 0xF6F0B8], night: [0x0F2B3A, 0x2F5A5A], ground: [0x4FA86A, 0x1D3B33], pillar: [0x8CDE78, 0xE8FFC8, 0x38965C], edge: 0xFFFFEB },
    Look { sky: [0x9ED8FF, 0xF2FBFF], night: [0x10264A, 0x3B5F8F], ground: [0xE8F5FF, 0x27406B], pillar: [0xBEECFF, 0xFFFFFF, 0x6EAAE8], edge: 0xFFFFFF },
    Look { sky: [0x7A2E2A, 0xFF9A55], night: [0x2A0F14, 0x7A2A1A], ground: [0x4A2C26, 0x1F100E], pillar: [0x603E3C, 0xA06C5C, 0x2C1A20], edge: 0xFF963C },
    Look { sky: [0x0B0B2E, 0x4B2A7A], night: [0x04041A, 0x2A1A5A], ground: [0x2B1F5C, 0x150F33], pillar: [0xFF78E6, 0xBEAAFF, 0x463CC8], edge: 0xFFD2FF }];
const VOLUMES: [i32; 4] = [10, 25, 50, 100];
const LANGS: [(&str, &str); 4] = [("es", "Español"), ("ru", "Русский"), ("uk", "Українська"), ("en", "English")];
static WORDS: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../assets/bird/words.json")).unwrap_or(Value::Null));

#[derive(Clone, Copy, PartialEq)] enum Kind { Blade, Orb, Fire }
#[derive(Clone, Copy, PartialEq, Debug)] enum State { Ready, Play, Pause, Over }
#[derive(Clone, Copy, PartialEq)] enum Thing { Star, Shield, Slow, Double }
#[derive(Clone, Copy, PartialEq)] enum Ev { Flap, Score(i64), Star, Power(&'static str), Saved, Crash, World(usize), Warn }
struct Pillar { x: f32, cy: f32, amp: f32, gap: f32, phase: f32, world: usize, done: bool, top: f32, bottom: f32 }
struct Hazard { kind: Kind, x: f32, y: f32, r: f32, warn: f32 }
struct Game {
    w: f32, level: usize, start: usize, state: State, x: f32, y: f32, vy: f32, score: i64, stars: i64, passed: usize, shield: bool, slow: f32, double: f32, safe: f32,
    pillars: Vec<Pillar>, items: Vec<(f32, f32, Thing)>, hazards: Vec<Hazard>, events: Vec<(Ev, f32, f32)>, time: f32, scroll: f32, last_gap: f32, spawned: usize, world: usize,
}
impl Game {
    fn new(w: f32, level: usize, start: usize) -> Game { Game { w, level, start, state: State::Ready, x: (w * 0.26).max(56.0), y: H * 0.48, vy: 0.0, score: 0, stars: 0, passed: 0, shield: false, slow: 0.0, double: 0.0, safe: 0.0, pillars: vec![], items: vec![], hazards: vec![], events: vec![], time: 0.0, scroll: 0.0, last_gap: H * 0.48, spawned: 0, world: start } }
    fn world_of(&self, n: usize) -> usize { (self.start + n / 10) % 5 }
    fn say(&mut self, e: Ev, x: f32, y: f32) { self.events.push((e, x, y)); }
    fn flap(&mut self) {
        if self.state == State::Ready { self.state = State::Play; }
        if self.state == State::Play { self.vy = -265.0; self.say(Ev::Flap, self.x, self.y); } else if self.state == State::Pause { self.state = State::Play; }
    }
    fn pause(&mut self) { if self.state == State::Play { self.state = State::Pause; } }
    fn slowed(&self) -> f32 { if self.slow > 0.0 { 0.62 } else { 1.0 } }
    fn speed(&self) -> f32 { (LEVELS[self.level].1 + self.passed.min(30) as f32 * 1.2 + ((self.start * 10 + self.passed) / 50).min(3) as f32 * 8.0) * self.slowed() }
    fn spawn(&mut self, x: f32) {
        let n = self.spawned;
        self.spawned += 1;
        let w = self.world_of(n);
        let rule = &RULES[w];
        let gap = (LEVELS[self.level].2 - self.passed.min(24) as f32 * 0.5 + rule.gap).max(72.0);
        let (lo, hi) = (HEAD + 18.0 + gap / 2.0, FLOOR - 18.0 - gap / 2.0);
        let (reach, prev) = (if rule.amp > 0.0 { 70.0 } else { 85.0 }, self.last_gap);
        let c = uni(lo.max(prev - reach), hi.min(prev + reach));
        self.last_gap = c;
        self.pillars.push(Pillar { x, cy: c, amp: rule.amp.min(c - lo).min(hi - c).max(0.0), gap, phase: uni(0.0, TAU), world: w, done: false, top: c - gap / 2.0, bottom: c + gap / 2.0 });
        if n > 0 {
            if let Some(kind) = rule.hazard.filter(|_| uni(0.0, 1.0) < 0.75) {
                let mid = (prev + c) / 2.0;
                let v: Vec<f32> = [mid - uni(80.0, 105.0), mid + uni(80.0, 105.0)].into_iter().filter(|y| (HEAD + 26.0..=FLOOR - 26.0).contains(y)).collect();
                if !v.is_empty() { self.hazards.push(Hazard { kind, x: x - LEVELS[self.level].3 / 2.0 + PILLAR / 2.0, y: v[rand(v.len())], r: if kind == Kind::Blade { 13.0 } else { 12.0 }, warn: 0.0 }); }
            }
            if rule.fire > 0 && self.spawned % rule.fire == 0 && self.state == State::Play { self.hazards.push(Hazard { kind: Kind::Fire, x: self.w - 16.0, y: self.y, r: 9.0, warn: 1.15 }); self.say(Ev::Warn, self.w - 16.0, self.y); }
        }
        let roll = uni(0.0, 1.0);
        let t = if roll < 0.10 { [Thing::Shield, Thing::Slow, Thing::Double][rand(3)] } else if roll < 0.65 { Thing::Star } else { return };
        self.items.push((x + PILLAR / 2.0, c + uni(-18.0, 18.0), t));
    }
    fn step(&mut self, mut dt: f32) { while dt > 1e-5 && self.state == State::Play { let d = dt.min(1.0 / 120.0); self.part(d); dt -= d; } }
    fn part(&mut self, dt: f32) {
        self.time += dt;
        for v in [&mut self.slow, &mut self.double, &mut self.safe] { *v = (*v - dt).max(0.0); }
        let k = if self.slow > 0.0 { 0.75 } else { 1.0 };
        self.vy = (self.vy + 880.0 * dt * k).min(380.0);
        self.y += self.vy * dt * k;
        let go = self.speed() * dt;
        self.scroll += go;
        for p in &mut self.pillars { p.x -= go; }
        for i in &mut self.items { i.0 -= go; }
        let (sl, y) = (self.slowed(), self.y);
        for h in &mut self.hazards {
            if h.kind != Kind::Fire { h.x -= go; }
            else if h.warn > 0.0 { h.warn -= dt; if h.warn > 0.3 { h.y += (y.max(HEAD + 14.0).min(FLOOR - 14.0) - h.y) * (dt * 8.0).min(1.0); } }
            else { h.x -= go + 110.0 * dt * sl; }
        }
        if self.pillars.is_empty() { self.spawn(self.w + 30.0); }
        while let Some(x) = self.pillars.last().map(|p| p.x + LEVELS[self.level].3).filter(|x| *x < self.w + PILLAR) { self.spawn(x); }
        self.pillars.retain(|p| p.x > -PILLAR - 5.0);
        for p in &mut self.pillars { if p.amp > 0.0 { let o = p.amp * (RULES[p.world].freq * self.time + p.phase).sin(); p.top = p.cy - p.gap / 2.0 + o; p.bottom = p.cy + p.gap / 2.0 + o; } }
        self.hazards.retain(|h| h.x > -30.0);
        for i in 0..self.pillars.len() {
            if self.pillars[i].done || self.pillars[i].x + PILLAR >= self.x - RAD { continue; }
            self.pillars[i].done = true;
            self.passed += 1;
            let n = if self.double > 0.0 { 2 } else { 1 };
            self.score += n;
            self.say(Ev::Score(n), self.x, self.y);
            let w = self.world_of(self.passed);
            if w != self.world { self.world = w; self.say(Ev::World(w), self.w / 2.0, HEAD + 40.0); }
        }
        let (x, y) = (self.x, self.y);
        let mut got = vec![];
        self.items.retain(|i| if (i.0 - x).powi(2) + (i.1 - y).powi(2) < (RAD + 10.0).powi(2) { got.push(i.2); false } else { i.0 >= -20.0 });
        for t in got {
            let e = match t { Thing::Star => { self.stars += 1; Ev::Star } Thing::Shield => { self.shield = true; Ev::Power("shield") } Thing::Slow => { self.slow = 5.0; Ev::Power("slow") } Thing::Double => { self.double = 8.0; Ev::Power("double") } };
            self.say(e, x, y);
        }
        let mut i = 0;
        while i < self.hazards.len() {
            let h = &self.hazards[i];
            let fire = h.kind == Kind::Fire;
            if !(fire && h.warn > 0.0) && (h.x - x).powi(2) + (h.y - y).powi(2) < (h.r + RAD - 3.0).powi(2) {
                let alive = self.hit();
                if !alive { return; }
                if fire { self.hazards.remove(i); continue; }
            }
            i += 1;
        }
        if self.y < HEAD + RAD { self.y = HEAD + RAD; self.vy = 0.0; }
        if self.y > FLOOR - RAD { self.y = FLOOR - RAD; if self.hit() { self.vy = -265.0; } }
        else if self.pillars.iter().any(|p| { let n = self.x.max(p.x).min(p.x + PILLAR); let q = RAD * RAD - (self.x - n).powi(2); q > 0.0 && (self.y - q.sqrt() < p.top || self.y + q.sqrt() > p.bottom) }) { self.hit(); }
    }
    /// Удар. true — уцелел.
    fn hit(&mut self) -> bool {
        if self.state == State::Over { return false; }
        if self.safe > 0.0 { return true; }
        if self.shield { self.shield = false; self.safe = 1.3; self.say(Ev::Saved, self.x, self.y); return true; }
        self.state = State::Over;
        self.say(Ev::Crash, self.x, self.y);
        false
    }
}
struct Dust { x: f32, y: f32, vx: f32, vy: f32, life: f32, col: u32, g: f32, size: f32 }
#[derive(Default)] struct Result_ { record: bool, challenge: bool, unlocked: Vec<&'static str>, world: Option<usize> }
pub struct Bird { g: Game, begun: bool, dust: Vec<Dust>, texts: Vec<(f32, f32, f32, String)>, banner: Option<(String, f32)>, fade: (usize, usize, f32), result: Result_, over_at: Option<Instant>, fanfare: bool, last: Instant, trail: f32, t0: Instant, snd: crate::sound::Sounds, off: bool }
impl Default for Bird {
    fn default() -> Self { Bird { g: Game::new(352.0, 1, 0), begun: false, dust: vec![], texts: vec![], banner: None, fade: (0, 0, 1.0), result: Default::default(), over_at: None, fanfare: false, last: Instant::now(), trail: 0.0, t0: Instant::now(), snd: Default::default(), off: false } }
}
fn lang(st: &Store) -> String { let l = st.str(K, "lang", "auto"); if LANGS.iter().any(|x| x.0 == l) { l } else { st.lang().to_string() } }
fn t(st: &Store, k: &str) -> String { WORDS[lang(st).as_str()][k].as_str().or(WORDS["es"][k].as_str()).unwrap_or(k).to_string() }
fn tf(st: &Store, k: &str, a: &[(&str, String)]) -> String { a.iter().fold(t(st, k), |s, (n, v)| s.replace(&format!("{{{n}}}"), v)) }
fn save(st: &Store) -> Value { st.get(K, "save").filter(|v| v.is_object()).cloned().unwrap_or(json!({})) }
fn stars(st: &Store) -> i64 { save(st)["total_stars"].as_i64().unwrap_or(0) }
fn worlds(st: &Store) -> usize { save(st)["worlds"].as_i64().unwrap_or(1).clamp(1, 5) as usize }
fn skin(st: &Store) -> usize { let n = st.str(K, "skin", "sun"); SKINS.iter().position(|s| s.key == n && stars(st) >= s.need).unwrap_or(0) }
fn world(st: &Store) -> usize { let w = st.num(K, "world").unwrap_or(0.0).max(0.0) as usize; if w < worlds(st) { w } else { 0 } }
fn best(st: &Store, level: usize) -> i64 { save(st)["best"][LEVELS[level].0].as_i64().unwrap_or(0) }
fn day() -> i64 { today() + 719163 }
fn goal(day: i64) -> i64 { 8 + (day * 7) % 13 }
fn dims(st: &Store) -> (f32, f32) { match st.str(K, "shape", "square").as_str() { "tall" => grid(2, 3), "wide" => grid(3, 2), _ => grid(2, 2) } }
fn pinned(st: &Store) -> bool { st.flag(K, "locked", false) }
fn blend(a: u32, b: u32, t: f32) -> Col { mix(rgb(a), rgb(b), t) }
fn quad(a: (f32, f32), m: (f32, f32), b: (f32, f32)) -> [(f32, f32); 3] { [(a.0 + (m.0 - a.0) * 2.0 / 3.0, a.1 + (m.1 - a.1) * 2.0 / 3.0), (b.0 + (m.0 - b.0) * 2.0 / 3.0, b.1 + (m.1 - b.1) * 2.0 / 3.0), b] }
fn hsl(h: f32, s: f32, l: f32) -> Col { let f = |n: f32| { let k = (n + h * 12.0) % 12.0; l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).min(1.0).max(-1.0) }; [f(0.0), f(8.0), f(4.0), 1.0] }
fn label(p: &Paint, q: R, s: &str, px: f32, c: Col, al: Al, shadow: bool) {
    if shadow { p.block(r(q.x, q.y + 1.4, q.w, q.h), s, [0.0, 0.0, 0.0, 90.0 / 255.0 * c[3]], px, Font::Bold, al, true); }
    p.block(q, s, c, px, Font::Bold, al, true);
}
const W: Col = [1.0; 4];
impl Bird {
    fn width(st: &Store) -> f32 { let (w, h) = dims(st); w * H / h }
    fn restart(&mut self, st: &Store) {
        let l = st.str(K, "level", "normal");
        self.g = Game::new(Self::width(st), LEVELS.iter().position(|x| x.0 == l).unwrap_or(1), world(st));
        self.dust.clear(); self.texts.clear(); self.banner = None; self.result = Default::default(); self.over_at = None; self.fanfare = false;
        self.fade = (self.g.world, self.g.world, 1.0);
    }
    /// Для снимков (--shot): игра в заданном мире, все препятствия разом.
    fn demo(&mut self, w: usize) {
        let g = &mut self.g;
        (g.state, g.world, g.time, g.scroll, g.score, g.stars, g.shield, g.double, g.vy) = (State::Play, w, 1.0, 40.0, 17, 5, w == 1, 3.0, -90.0);
        g.pillars = vec![Pillar { x: 190.0, cy: 176.0, amp: RULES[w].amp, gap: 110.0, phase: 0.0, world: w, done: false, top: 121.0, bottom: 231.0 }];
        g.items = vec![(150.0, 100.0, Thing::Star), (150.0, 140.0, Thing::Shield), (150.0, 180.0, Thing::Slow), (150.0, 220.0, Thing::Double)];
        g.hazards = vec![Hazard { kind: Kind::Blade, x: 270.0, y: 120.0, r: 13.0, warn: 0.0 }, Hazard { kind: Kind::Orb, x: 270.0, y: 170.0, r: 12.0, warn: 0.0 }, Hazard { kind: Kind::Fire, x: 270.0, y: 220.0, r: 9.0, warn: 0.0 }, Hazard { kind: Kind::Fire, x: 336.0, y: 260.0, r: 9.0, warn: 1.0 }];
        self.fade = (w, w, 1.0);
    }
    fn play(&mut self, st: &Store, n: &'static str) {
        if !st.flag(K, "sound", true) || st.read_only { return; }
        let f: &[u8] = match n { "flap" => include_bytes!("../../assets/bird/flap.wav"), "score" => include_bytes!("../../assets/bird/score.wav"), "star" => include_bytes!("../../assets/bird/star.wav"), "power" => include_bytes!("../../assets/bird/power.wav"),
            "saved" => include_bytes!("../../assets/bird/saved.wav"), "crash" => include_bytes!("../../assets/bird/crash.wav"), "stage" => include_bytes!("../../assets/bird/stage.wav"), "warn" => include_bytes!("../../assets/bird/warn.wav"), _ => include_bytes!("../../assets/bird/record.wav") };
        self.snd.play(n, f, st.num(K, "volume").unwrap_or(25.0).clamp(0.0, 100.0) as i32);
    }
    fn burst(&mut self, x: f32, y: f32, col: u32, n: usize, power: f32) { for _ in 0..n { let (a, v) = (uni(0.0, TAU), uni(power * 0.3, power)); self.dust.push(Dust { x, y, vx: a.cos() * v, vy: a.sin() * v, life: uni(0.3, 0.8), col, g: 220.0, size: 2.4 }); } }
    fn events(&mut self, st: &mut Store) {
        for (e, x, y) in std::mem::take(&mut self.g.events) {
            let (snd, text) = match e {
                Ev::Flap => { self.burst(x - 10.0, y + 4.0, 0xffffff, 3, 50.0); ("flap", String::new()) }
                Ev::Score(n) => ("score", format!("+{n}")),
                Ev::Star => { self.burst(x, y, 0xFFE27A, 10, 110.0); ("star", "★ +1".into()) }
                Ev::Power(k) => { self.burst(x, y, 0x9AE6FF, 14, 130.0); ("power", t(st, k)) }
                Ev::Saved => { self.burst(x, y, 0x7DD3FC, 18, 150.0); ("saved", t(st, "saved")) }
                Ev::Crash => { self.burst(x, y, SKINS[skin(st)].c.0, 26, 170.0); self.finish(st); ("crash", String::new()) }
                Ev::World(w) => { self.fade = (self.fade.1, w, 0.0); self.banner = Some((tf(st, "banner", &[("n", (w + 1).to_string()), ("name", t(st, &format!("stage_{}", WORLDS[w])))]), 2.4)); ("stage", String::new()) }
                Ev::Warn => ("warn", String::new()),
            };
            self.play(st, snd);
            if !text.is_empty() { self.texts.push((x, y - 18.0, 0.9, text)); }
        }
    }
    fn finish(&mut self, st: &mut Store) {
        let (g, day) = (&self.g, day());
        let mut s = save(st);
        let lv = LEVELS[g.level].0;
        let mut o = Result_ { record: g.score > s["best"][lv].as_i64().unwrap_or(0), challenge: g.score >= goal(day) && s["challenge_day"] != day, ..Default::default() };
        if !s["best"].is_object() { s["best"] = json!({}); }
        if o.record { s["best"][lv] = g.score.into(); }
        let before = s["total_stars"].as_i64().unwrap_or(0);
        let all = before + g.stars + if o.challenge { 10 } else { 0 };
        if o.challenge { s["challenge_day"] = day.into(); }
        s["total_stars"] = all.into();
        s["games"] = (s["games"].as_i64().unwrap_or(0) + 1).into();
        s["points"] = (s["points"].as_i64().unwrap_or(0) + g.score).into();
        o.unlocked = SKINS.iter().filter(|k| before < k.need && k.need <= all).map(|k| k.key).collect();
        let reached = (g.start + g.passed / 10).min(4) + 1;
        if reached > s["worlds"].as_i64().unwrap_or(1).clamp(1, 5) as usize { s["worlds"] = reached.into(); o.world = Some(reached - 1); }
        self.fanfare = o.record || !o.unlocked.is_empty() || o.world.is_some();
        self.result = o;
        self.over_at = Some(Instant::now());
        st.set(K, "save", s);
        st.save();
    }
    fn action(&mut self, st: &Store) {
        if self.g.state == State::Over { if self.over_at.is_some_and(|t| t.elapsed().as_secs_f32() > 0.7) { self.restart(st); } return; }
        self.g.flap();
        self.last = Instant::now();
    }
    fn toggle(&mut self) { match self.g.state { State::Play => self.g.pause(), State::Pause => { self.g.state = State::Play; self.last = Instant::now(); } _ => {} } }
    fn running(&self) -> bool { self.g.state == State::Play || (self.g.state == State::Over && (!self.dust.is_empty() || !self.texts.is_empty() || self.fanfare)) }

    // ---------- рисование (в точках мира: высота 352) ----------
    fn sky(&self, p: &Paint, w: f32) {
        let (a, b, k) = (&LOOKS[self.fade.0], &LOOKS[self.fade.1], self.fade.2);
        let (x, y) = if p.dark { (a.night, b.night) } else { (a.sky, b.sky) };
        p.shade(r(0.0, 0.0, w, H), 0.0, (0.0, 0.0), (0.0, H), &[(0.0, alpha(blend(x[0], y[0], k), 175.0)), (1.0, alpha(blend(x[1], y[1], k), 175.0))]);
        let g = &self.g;
        let wrap = |v: f32, m: f32| v.rem_euclid(m);
        let c = |a: f32| alpha(W, a);
        match if k > 0.5 { self.fade.1 } else { self.fade.0 } {
            0 => for i in 0..7 {
                let (x, y) = (wrap(i as f32 * 97.0 + 30.0 - g.scroll * if p.dark { 0.08 } else { 0.18 }, w + 80.0) - 40.0, 55.0 + (i * 71 % 190) as f32);
                if p.dark { p.dot((x, y), 1.4, c(200.0)); } else if i % 2 == 0 { for (dx, dy, k) in [(0.0, 0.0, 14.0), (15.0, -6.0, 17.0), (31.0, 1.0, 12.0)] { p.oval((x + dx, y + dy), k, k * 0.72, c(120.0)); } }
            },
            1 => {
                for i in 0..9 { let x = wrap(i as f32 * 83.0 - g.scroll * (0.9 + (i % 3) as f32 * 0.3), w + 120.0) - 60.0; p.round(r(x, 60.0 + (i * 53 % 230) as f32, 34.0 + (i % 3) as f32 * 12.0, 2.2), 1.1, c(110.0)); }
                for i in 0..6 { let f = i as f32; p.oval((wrap(f * 131.0 - g.scroll * 0.7 - g.time * 20.0, w + 60.0) - 30.0, 70.0 + wrap(f * 61.0 + (g.time * 2.0 + f).sin() * 14.0, 210.0)), 4.5, 2.2, rgb(0xB7E88C)); }
            }
            2 => for i in 0..16 { let f = i as f32; p.dot((wrap(f * 47.0 - g.scroll * 0.25 + (g.time * 1.5 + f).sin() * 8.0, w + 20.0), wrap(f * 59.0 + g.time * (22.0 + (i % 4) as f32 * 9.0), H - 30.0) + 10.0), 1.6 + (i % 3) as f32 * 0.5, c(220.0)); },
            3 => {
                p.shade(r(0.0, H * 0.5, w, FLOOR - H * 0.5), 0.0, (0.0, H * 0.5), (0.0, FLOOR), &[(0.0, alpha(rgb(0xff7828), 0.0)), (1.0, alpha(rgb(0xff7828), 120.0))]);
                for i in 0..14 { let f = i as f32; p.dot((wrap(f * 61.0 - g.scroll * 0.3, w + 20.0), FLOOR - wrap(f * 47.0 + g.time * (26.0 + (i % 5) as f32 * 8.0), FLOOR - 40.0)), 1.5 + (i % 2) as f32, alpha(rgb(0xffbe5a), 220.0)); }
            }
            _ => {
                for i in 0..26 { let f = i as f32; p.dot((wrap(f * 53.0 - g.scroll * (0.05 + (i % 4) as f32 * 0.05), w + 10.0), 40.0 + (i * 79 % 280) as f32), 1.0 + (i % 3) as f32 * 0.4, c(120.0 + 100.0 * (g.time * 2.0 + f).sin().abs())); }
                let x = wrap(w * 0.78 - g.scroll * 0.04, w + 80.0) - 20.0;
                p.dot((x, 110.0), 22.0, alpha(rgb(0x966eff), 120.0));
                p.put_at(x, 110.0, 1.0, 0.0, || p.stroke(&p.arc(r(-34.0, -8.0, 68.0, 16.0), 0.0, 359.9), alpha(rgb(0xffc8ff), 130.0), 2.0));
            }
        }
    }
    fn pillar(&self, p: &Paint, q: &Pillar) {
        let (l, x) = (&LOOKS[q.world], q.x);
        for (up, y1, y2) in [(true, -14.0, q.top), (false, q.bottom, FLOOR + 14.0)] {
            let b = r(x, y1, PILLAR, (y2 - y1).max(0.0));
            p.shade(b, 13.0, (x, 0.0), (x + PILLAR, 0.0), &[(0.0, alpha(rgb(l.pillar[0]), 235.0)), (0.35, alpha(rgb(l.pillar[1]), 235.0)), (1.0, alpha(rgb(l.pillar[2]), 235.0))]);
            p.frame(b, 13.0, alpha(rgb(l.edge), 190.0), 1.4);
            let (e, s) = if up { (y2, -1.0) } else { (y1, 1.0) };
            match q.world {
                2 => for i in 0..4 { let sx = x + 4.0 + i as f32 * 10.5; p.poly(&[(sx, e), (sx + 9.0, e), (sx + 4.5, e + s * 11.0)], alpha(W, 235.0)); },
                3 => { p.round(r(x + 7.0, e + s * 5.0 - if up { 3.0 } else { 0.0 }, PILLAR - 14.0, 3.0), 1.5, alpha(rgb(0xff8c28), 230.0)); p.dot((x + 14.0, e + s * 22.0), 2.0, alpha(rgb(0xffc850), 160.0)); p.dot((x + 33.0, e + s * 36.0), 2.5, alpha(rgb(0xffc850), 160.0)); }
                _ => p.round(r(x + 7.0, e + if up { -6.0 } else { 3.0 }, PILLAR - 14.0, 3.0), 1.5, alpha(rgb(l.edge), 220.0)),
            }
        }
        if q.amp > 0.0 { let m = (q.top + q.bottom) / 2.0; for s in [-1.0, 1.0] { p.poly(&[(x + 23.0, m + s * 7.0), (x + 28.0, m + s * 2.0), (x + 18.0, m + s * 2.0)], alpha(W, 170.0)); } }
    }
    fn hazard(&self, p: &Paint, h: &Hazard, w: f32) {
        let (x, y, g) = (h.x, h.y, &self.g);
        match h.kind {
            Kind::Blade => p.put_at(x, y, 1.0, g.time * 480.0, || {
                let v: Vec<_> = (0..16).map(|i| { let (k, a) = (if i % 2 == 0 { 15.0 } else { 7.5 }, i as f32 * PI / 8.0); (a.cos() * k, a.sin() * k) }).collect();
                p.poly(&v, alpha(rgb(0xbee4fa), 240.0));
                p.stroke(&p.path(v[0], &[], &v[1..], true), alpha(W, 230.0), 1.2);
                p.dot((0.0, 0.0), 3.5, rgb(0x4678be));
            }),
            Kind::Orb => {
                let k = h.r * (1.0 + 0.14 * (g.time * 7.0 + x * 0.05).sin());
                let c = alpha(rgb(0xffbeff), 230.0);
                for i in 0..8 { let (s, o) = (i as f32 * PI / 4.0 + g.time).sin_cos(); p.line((x + o * k, y + s * k), (x + o * (k + 5.0), y + s * (k + 5.0)), c, 1.6, false); }
                p.dot((x, y), k, alpha(rgb(0xbe3cff), 240.0));
                p.circle((x, y), k, c, 1.6);
                p.dot((x - k * 0.3, y - k * 0.3), k * 0.28, alpha(W, 220.0));
            }
            Kind::Fire if h.warn > 0.0 => {
                p.poly(&[(w - 12.0, y - 13.0), (w - 1.0, y + 9.0), (w - 23.0, y + 9.0)], alpha(rgb(0xff4632), if (g.time * 10.0) as i32 % 2 == 1 { 235.0 } else { 150.0 }));
                label(p, r(w - 26.0, y - 9.0, 28.0, 20.0), "!", 13.0, W, Al::Center, false);
            }
            Kind::Fire => {
                for (i, (dx, k, a)) in [(26.0, 4.0, 70.0), (17.0, 6.0, 110.0), (8.0, 8.0, 160.0)].into_iter().enumerate() { p.oval((x + dx, y), k, k * 0.9, alpha(rgb(0xff821e + ((i as u32 * 20) << 8)), a)); }
                p.dot((x, y), h.r, rgb(0xff5a1e));
                p.circle((x, y), h.r, alpha(rgb(0xffeb96), 230.0), 1.4);
                p.dot((x - 2.0, y - 2.0), 4.0, rgb(0xfff0a0));
            }
        }
    }
    fn item(&self, p: &Paint, i: &(f32, f32, Thing)) {
        let (x, y) = (i.0, i.1 + (self.g.time * 5.0 + i.0 * 0.03).sin() * 1.5);
        if i.2 == Thing::Star {
            let v: Vec<_> = (0..10).map(|n| { let (k, a) = (if n % 2 == 0 { 9.0 } else { 4.0 }, -PI / 2.0 + n as f32 * PI / 5.0); (x + a.cos() * k, y + a.sin() * k) }).collect();
            p.poly(&v, rgb(0xFFD23F));
            p.stroke(&p.path(v[0], &[], &v[1..], true), W, 1.4);
            return;
        }
        let (c, s) = match i.2 { Thing::Shield => (0x38BDF8, "◆"), Thing::Slow => (0xA78BFA, "◷"), _ => (0xFB7185, "×2") };
        p.dot((x, y), 11.0, rgb(c));
        p.circle((x, y), 11.0, W, 1.4);
        label(p, r(x - 12.0, y - 12.0, 24.0, 23.0), s, 12.0, W, Al::Center, false);
    }
    fn bird(&self, p: &Paint, st: &Store, x: f32, y: f32, vy: f32) {
        let (g, s) = (&self.g, &SKINS[skin(st)]);
        if g.safe > 0.0 && (g.time * 10.0) as i32 % 2 == 1 { return; }
        let (light, deep) = if s.key == "rainbow" { (hsl((g.time * 0.6) % 1.0, 0.9, 0.68), hsl((g.time * 0.6 + 0.25) % 1.0, 0.85, 0.5)) } else { (rgb(s.c.0), rgb(s.c.1)) };
        let w = alpha(W, 220.0);
        p.put_at(x, y, 1.0, 0.0, || {
            if s.key == "neon" { let k = 0.5 + 0.5 * (g.time * 6.0).sin(); p.dot((0.0, 0.0), 21.0, alpha(rgb(0xff2bd6), 30.0 + 40.0 * k)); p.circle((0.0, 0.0), 21.0, alpha(rgb(0x00ffe0), 120.0 + 100.0 * k), 2.2); }
            if g.shield { p.dot((0.0, 0.0), 20.0, alpha(rgb(0x7dd3fc), 55.0)); p.circle((0.0, 0.0), 20.0, alpha(rgb(0x7dd3fc), 220.0), 2.0); }
            p.put_at(0.0, 0.0, 1.0, (vy * 0.13).clamp(-25.0, 55.0), || {
                let body = |f: &windows::Win32::Graphics::Direct2D::ID2D1PathGeometry1| { p.fill_grad(f, (0.0, -13.0), (0.0, 13.0), &[(0.0, light), (1.0, deep)]); p.stroke(f, w, 1.4); };
                body(&p.path((-4.0, -11.0), &[quad((-4.0, -11.0), (-3.0, -22.0), (7.0, -19.0)), quad((7.0, -19.0), (1.0, -17.0), (3.0, -11.0))], &[], false));
                body(&p.path((-11.0, -2.0), &[], &[(-21.0, -8.0), (-18.0, 0.0), (-21.0, 7.0), (-11.0, 4.0)], true));
                body(&p.arc(r(-13.5, -12.5, 27.0, 25.0), 0.0, 359.9));
                if s.key == "galaxy" { for c in [(-5.0, 4.0), (1.0, 7.0), (-8.0, -3.0), (3.0, -9.0)] { p.dot(c, 1.1, alpha(W, 230.0)); } }
                let f = if vy < -60.0 { -7.0 } else { 4.0 };
                let wing = p.path((-9.0, 1.0), &[quad((-9.0, 1.0), (-4.0, 1.0 + f * 1.6), (4.0, 2.0)), quad((4.0, 2.0), (-2.0, 8.0), (-9.0, 1.0))], &[], false);
                p.fill(&wing, alpha(W, 190.0));
                p.stroke(&wing, w, 1.4);
                if s.key == "gold" { let v = [(-5.0, -12.0), (-6.0, -21.0), (-2.0, -17.0), (1.0, -23.0), (4.0, -17.0), (8.0, -21.0), (7.0, -12.0)]; p.poly(&v, rgb(0xFFC400)); p.stroke(&p.path(v[0], &[], &v[1..], true), alpha(W, 230.0), 1.0); }
                p.oval((5.5, -4.0), 4.2, 4.6, W);
                let ink = rgb(0x17151F);
                if g.state == State::Over { p.line((3.5, -6.0), (7.5, -2.0), ink, 1.5, false); p.line((3.5, -2.0), (7.5, -6.0), ink, 1.5, false); } else { p.oval((6.8, -3.8), 2.1, 2.3, ink); }
                p.poly(&[(10.0, 0.0), (19.0, 2.5), (10.0, 6.0)], rgb(0xFF7A3D));
            });
        });
    }
    fn panel(&self, p: &Paint, w: f32, h: f32, title: &str, lines: &[(String, bool)]) {
        let bw = (w - 24.0).min(268.0);
        let q = r((w - bw) / 2.0, (H - h) / 2.0 + 8.0, bw, h);
        p.round(q, 18.0, alpha(rgb(0x101126), 205.0));
        p.frame(q, 18.0, alpha(W, 110.0), 1.2);
        label(p, r(q.x, q.y + 8.0, q.w, 30.0), title, 21.0, W, Al::Center, true);
        for (i, (s, hot)) in lines.iter().enumerate() {
            let c = r(q.x + 8.0, q.y + 42.0 + i as f32 * 19.0, q.w - 16.0, 19.0);
            p.text(r(c.x, c.y + 1.4, c.w, c.h), s, [0.0, 0.0, 0.0, 90.0 / 255.0], 12.0, Font::Ui, Al::Center);
            p.text(c, s, rgb(if *hot { 0xFFE27A } else { 0xE4E6F5 }), 12.0, Font::Ui, Al::Center);
        }
    }
}
impl Widget for Bird {
    fn key(&self) -> &'static str { K }
    fn title(&self) -> &'static str { "Flappy Bird" }
    fn about(&self) -> &'static str { "Прыгающая птичка: 5 миров, препятствия, скины, звук и бонусы" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("square", "Квадрат"), ("tall", "Вертикальный"), ("wide", "Альбомный")] }
    fn size(&self, st: &Store) -> (f32, f32) { dims(st) }
    fn every(&self, _: &Store) -> Duration { Duration::from_millis(if !self.begun || self.running() { 16 } else { 3_600_000 }) }
    fn tick(&mut self, st: &mut Store) -> bool {
        if !self.begun || (self.g.state == State::Ready && (self.g.w - Self::width(st)).abs() > 0.5) { self.begun = true; self.restart(st); if let (true, Some(w)) = (st.read_only, st.num(K, "demo")) { self.demo(w as usize); return true; } }
        if st.read_only { return false; }
        let dt = self.last.elapsed().as_secs_f32().min(0.05);
        self.last = Instant::now();
        if self.fanfare && self.over_at.is_some_and(|t| t.elapsed().as_millis() > 500) { self.fanfare = false; self.play(st, "record"); }
        if self.off { self.g.pause(); return true; }
        self.g.step(dt);
        self.events(st);
        if self.g.state == State::Pause { return true; }
        let now = self.t0.elapsed().as_secs_f32();
        let s = &SKINS[skin(st)];
        if !s.trail.is_empty() && self.g.state == State::Play && now - self.trail >= 0.045 {
            self.trail = now;
            let g = &self.g;
            self.dust.push(Dust { x: g.x - 12.0, y: g.y + uni(-4.0, 4.0), vx: -70.0 - g.speed() * 0.3, vy: uni(-14.0, 14.0) - if s.rise { 30.0 } else { 0.0 }, life: uni(0.35, 0.7), col: s.trail[rand(s.trail.len())], g: if s.rise { -40.0 } else { 30.0 }, size: uni(1.8, 3.4) });
        }
        for q in &mut self.dust { q.x += q.vx * dt; q.y += q.vy * dt; q.vy += q.g * dt; q.life -= dt; }
        for q in &mut self.texts { q.1 -= 28.0 * dt; q.2 -= dt; }
        self.dust.retain(|q| q.life > 0.0);
        self.texts.retain(|q| q.2 > 0.0);
        if let Some(b) = &mut self.banner { b.1 -= dt; if b.1 <= 0.0 { self.banner = None; } }
        self.fade.2 = (self.fade.2 + dt / 1.2).min(1.0);
        true
    }
    fn click(&mut self, at: (f32, f32), st: &mut Store) -> Hit {
        let k = dims(st).1 / H;
        let (x, y, w) = (at.0 / k, at.1 / k, self.g.w);
        if x < 0.0 || y < 0.0 || x > w || y > H { return Hit::No; }
        if y < HEAD {
            if (w - 44.0..w - 6.0).contains(&x) { st.set(K, "locked", (!pinned(st)).into()); st.save(); return Hit::Used; }
            if (w - 78.0..w - 44.0).contains(&x) && matches!(self.g.state, State::Play | State::Pause) { self.toggle(); return Hit::Focus; }
            return if pinned(st) { Hit::Used } else { Hit::No };
        }
        self.action(st);
        self.events(st);
        Hit::Focus
    }
    fn key_down(&mut self, vk: u16, st: &mut Store) -> bool {
        if crate::win::REPEAT.load(std::sync::atomic::Ordering::Relaxed) { return false; }
        match vk { 0x20 | 0x26 => { self.action(st); self.events(st); } 0x50 | 0x1b => self.toggle(), _ => return false }
        true
    }
    fn blur(&mut self) { self.g.pause(); }
    fn seen(&mut self, on: bool) { self.off = !on; if !on { self.g.pause(); } }
    fn leave(&mut self, _: &mut Store) { self.g.pause(); }
    fn jelly(&self) -> bool { self.g.state != State::Play }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        let mut v = vec![];
        if matches!(self.g.state, State::Play | State::Pause) { v.push(item(t(st, if self.g.state == State::Pause { "m_continue" } else { "m_pause" }), false, 1)); }
        v.push(item(t(st, if pinned(st) { "m_unpin" } else { "m_pin" }), false, 2));
        v.push(item(t(st, "m_new"), false, 3));
        v.push(Menu::Sub(t(st, "m_level"), LEVELS.iter().enumerate().map(|(n, l)| item(t(st, l.0), n == self.g.level, 10 + n as u32)).collect()));
        v.push(Menu::Sub(t(st, "m_world"), WORLDS.iter().enumerate().map(|(n, w)| { let s = format!("{}. {}", n + 1, t(st, &format!("stage_{w}"))); if n < worlds(st) { item(s, n == world(st), 20 + n as u32) } else { Menu::Off(tf(st, "locked", &[("name", s)])) } }).collect()));
        let all = stars(st);
        v.push(Menu::Sub(t(st, "m_bird"), SKINS.iter().enumerate().map(|(n, k)| { let s = t(st, &format!("skin_{}", k.key)); if all >= k.need { item(s, n == skin(st), 30 + n as u32) } else { Menu::Off(tf(st, "need", &[("name", s), ("n", (k.need - all).to_string())])) } }).collect()));
        let (snd, vol) = (st.flag(K, "sound", true), st.num(K, "volume").unwrap_or(25.0) as i32);
        v.push(Menu::Sub(t(st, "m_sound"), std::iter::once(item(t(st, "m_sound_off"), !snd, 40)).chain(VOLUMES.iter().enumerate().map(|(n, x)| item(format!("{x}%"), snd && *x == vol, 41 + n as u32))).collect()));
        let l = st.str(K, "lang", "auto");
        v.push(Menu::Sub(t(st, "m_lang"), std::iter::once(item(t(st, "auto"), !LANGS.iter().any(|x| x.0 == l), 50)).chain(LANGS.iter().enumerate().map(|(n, x)| item(x.1.to_string(), x.0 == l, 51 + n as u32))).collect()));
        v.push(Menu::Sub(t(st, "m_reset"), vec![item(t(st, "m_reset_yes"), false, 60)]));
        v
    }
    fn command(&mut self, id: u32, st: &mut Store) {
        let mut again = false;
        match id {
            1 => self.toggle(),
            2 => st.set(K, "locked", (!pinned(st)).into()),
            3 => again = true,
            10..=12 => { st.set(K, "level", LEVELS[id as usize - 10].0.into()); again = true; }
            20..=24 => { st.set(K, "world", (id - 20).into()); again = true; }
            30..=39 => st.set(K, "skin", SKINS[id as usize - 30].key.into()),
            40 => st.set(K, "sound", false.into()),
            41..=44 => { st.set(K, "volume", VOLUMES[id as usize - 41].into()); st.set(K, "sound", true.into()); self.play(st, "score"); }
            50 => st.set(K, "lang", "auto".into()),
            51..=54 => st.set(K, "lang", LANGS[id as usize - 51].0.into()),
            60 => { st.set(K, "save", json!({})); st.set(K, "world", 0.into()); again = true; }
            _ => {}
        }
        st.save();
        if again { self.restart(st); }
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let k = p.card.h / H;
        let (g, w) = (&self.g, p.card.w / k);
        p.clip_round(r(0.0, 0.0, p.card.w, p.card.h), 26.0, || p.put_at(0.0, 0.0, k, 0.0, || {
            self.sky(p, w);
            for q in &g.pillars { self.pillar(p, q); }
            for h in &g.hazards { self.hazard(p, h, w); }
            for i in &g.items { self.item(p, i); }
            let n = p.dark as usize;
            p.round(r(0.0, FLOOR, w, H - FLOOR), 0.0, blend(LOOKS[self.fade.0].ground[n], LOOKS[self.fade.1].ground[n], self.fade.2));
            for i in 0..(w / 28.0) as i32 + 2 { p.oval((i as f32 * 28.0 - g.scroll % 28.0, FLOOR + 9.0), 7.0, 3.0, alpha(W, 60.0)); }
            if g.state != State::Ready { self.bird(p, st, g.x, g.y, g.vy); }
            for q in &self.dust { p.dot((q.x, q.y), q.size, alpha(rgb(q.col), 255.0 * (q.life * 2.0).clamp(0.0, 1.0))); }
            for q in &self.texts { label(p, r(q.0 - 60.0, q.1 - 10.0, 120.0, 20.0), &q.3, 13.0, W, Al::Center, true); }
            // шапка
            p.round(r(0.0, 0.0, w, HEAD), 0.0, alpha(rgb(0x0a0c1e), 90.0));
            label(p, r(14.0, 0.0, 90.0, HEAD), &format!("★ {}", g.stars), 14.0, rgb(0xFFE27A), Al::Left, true);
            label(p, r(w / 2.0 - 50.0, 0.0, 100.0, HEAD), &g.score.to_string(), 24.0, W, Al::Center, true);
            if matches!(g.state, State::Play | State::Pause) {
                let (x, y) = (w - 59.0, 19.0);
                if g.state == State::Pause { p.poly(&[(x - 4.0, y - 6.0), (x + 6.0, y), (x - 4.0, y + 6.0)], W); } else { for d in [-4.5, 1.5] { p.round(r(x + d, y - 5.5, 3.0, 11.0), 0.8, W); } }
            } else { label(p, r(w - 142.0, 0.0, 96.0, HEAD), &tf(st, "best_hdr", &[("n", best(st, g.level).to_string())]), 12.0, W, Al::Right, true); }
            draw_pin(p, r(w - 40.0, 4.0, 30.0, 30.0), pinned(st), alpha(rgb(0xededf0), 30.0), alpha(rgb(0xededf0), 140.0));
            let on: Vec<String> = [("slow_short", g.slow), ("x2", g.double)].iter().filter(|x| x.1 > 0.0).map(|x| format!("{} {}s", t(st, x.0), x.1.ceil() as i32)).collect();
            if !on.is_empty() { label(p, r(0.0, HEAD + 3.0, w, 18.0), &on.join(" · "), 12.0, W, Al::Center, true); }
            if let Some((s, life)) = &self.banner { label(p, r(8.0, HEAD + 22.0, w - 16.0, 54.0), s, 20.0, alpha(rgb(0xFFE27A), 255.0 * (life * 1.5).clamp(0.0, 1.0)), Al::Center, true); }
            match g.state {
                State::Ready => {
                    let (s, d) = (save(st), day());
                    let done = s["challenge_day"] == d;
                    self.panel(p, w, 146.0, &t(st, "title"), &[(t(st, "tap"), false), (tf(st, "level_best", &[("level", t(st, LEVELS[g.level].0)), ("best", best(st, g.level).to_string())]), false),
                        (tf(st, "world_line", &[("n", (g.start + 1).to_string()), ("name", t(st, &format!("stage_{}", WORLDS[g.world])))]), false),
                        (if done { t(st, "challenge_done") } else { tf(st, "challenge", &[("n", goal(d).to_string())]) }, done),
                        (tf(st, "games_stars", &[("g", s["games"].as_i64().unwrap_or(0).to_string()), ("s", stars(st).to_string())]), false)]);
                    self.bird(p, st, w / 2.0, 78.0, 0.0);
                }
                State::Pause => self.panel(p, w, 86.0, &t(st, "paused"), &[(t(st, "resume"), false)]),
                State::Over => {
                    let o = &self.result;
                    let mut v = vec![(tf(st, "points_best", &[("s", g.score.to_string()), ("b", best(st, g.level).to_string())]), false), (tf(st, "stars_line", &[("n", g.stars.to_string())]), false),
                        (MEDALS.iter().find(|m| g.score >= m.0).map(|m| tf(st, "medal", &[("m", t(st, m.1))])).unwrap_or_else(|| t(st, "medal_hint")), false)];
                    if o.record { v.push((t(st, "new_record"), true)); }
                    if o.challenge { v.push((tf(st, "challenge_won", &[("n", "10".into())]), true)); }
                    if !o.unlocked.is_empty() { v.push((tf(st, "unlocked", &[("names", o.unlocked.iter().map(|k| t(st, &format!("skin_{k}"))).collect::<Vec<_>>().join(", "))]), true)); }
                    if let Some(w) = o.world { v.push((tf(st, "world_unlocked", &[("name", t(st, &format!("stage_{}", WORLDS[w])))]), true)); }
                    v.push((t(st, "again"), false));
                    self.panel(p, w, 52.0 + 19.0 * v.len() as f32, &t(st, "over"), &v);
                }
                State::Play => {}
            }
        }));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Бот держит птичку у середины просвета: игра должна идти, миры — меняться.
    #[test]
    fn flies() {
        let mut most = 0;
        for _ in 0..12 {
            let mut g = Game::new(352.0, 0, 0);
            g.flap();
            for _ in 0..60 * 240 {
                if g.state != State::Play { break; }
                let want = g.pillars.iter().find(|p| p.x + PILLAR > g.x - RAD).map(|p| (p.top + p.bottom) / 2.0).unwrap_or(H * 0.48);
                if g.y > want + 14.0 && g.vy > 0.0 { g.flap(); }
                g.step(1.0 / 60.0);
            }
            most = most.max(g.passed);
            assert_eq!(g.world, g.world_of(g.passed));
        }
        assert!(most >= 10, "дальше {most} не долетел");
    }
}
