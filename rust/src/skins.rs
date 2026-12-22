//! Темы оформления — те же числа, что в skins.py.
use crate::config::Store;

pub type Rgb = [f32; 3];
pub fn hex(s: &str) -> Rgb {
    let v = u32::from_str_radix(s.trim_start_matches('#').get(..6).unwrap_or("ffffff"), 16).unwrap_or(0xffffff);
    [(v >> 16 & 255) as f32 / 255.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]
}

#[derive(Clone, Copy)]
pub enum Rim { White, Two(&'static str, &'static str, f32, f32), Top(&'static str, f32, f32) }
#[derive(Clone, Copy)]
pub struct Skin {
    pub id: &'static str,
    pub name: &'static str,
    pub sub: &'static str,
    pub lights: Option<[&'static str; 4]>,
    tint: Option<(&'static str, &'static str, f32)>, // цвет сверху слева, снизу справа, сила
    light_tint: Option<(&'static str, f32)>,
    blur: Option<f32>,
    haze: Option<f32>,
    rim: Rim,
    glow: Option<(&'static str, &'static str)>,
    accent: (&'static str, &'static str),
    pub dark: bool,
    floor: Option<(f32, f32)>,
}
const fn skin(id: &'static str, name: &'static str, sub: &'static str) -> Skin {
    Skin { id, name, sub, lights: None, tint: None, light_tint: None, blur: None, haze: None, rim: Rim::White, glow: None, accent: ("#2f6bff", "#36c6ff"), dark: false, floor: None }
}
pub const SKINS: [Skin; 12] = [
    skin("liquid", "Liquid", "прозрачное, чёткое"),
    Skin { tint: Some(("#ffffff", "#ffffff", 0.14)), light_tint: Some(("#ffffff", 0.6)), blur: Some(5.0), haze: Some(-50.0), rim: Rim::Top("#ffffff", 1.0, 1.0),
           accent: ("#3d7cff", "#6fb4ff"), dark: true, floor: Some((5.0, -50.0)), ..skin("acrylic", "Иней", "матовое, светлое") },
    Skin { tint: Some(("#0b3d22", "#0b3d22", 0.55)), blur: Some(4.0), haze: Some(-10.0), rim: Rim::Two("#ffd36b", "#d8323f", 0.85, 1.2),
           accent: ("#e8384f", "#ffc94d"), dark: true, lights: Some(["#ff3b4e", "#ffc94d", "#3fdc7a", "#4aa8ff"]), ..skin("xmas", "Ёлка", "гирлянда по краю") },
    Skin { tint: Some(("#1f5590", "#0a1a38", 0.50)), blur: Some(5.0), haze: Some(-20.0), rim: Rim::Two("#ffffff", "#7cc8ff", 0.9, 1.2),
           accent: ("#4fb8ff", "#c8ecff"), dark: true, lights: Some(["#eaf7ff", "#6cc2ff", "#ffffff", "#a99bff"]), ..skin("frost", "Мороз", "ледяное, холодная гирлянда") },
    Skin { tint: Some(("#0b1020", "#0b1020", 0.55)), blur: Some(6.0), haze: Some(30.0), rim: Rim::Two("#9ab8ff", "#9ab8ff", 0.55, 1.0),
           accent: ("#5fa8ff", "#9fd0ff"), dark: true, ..skin("night", "Ночь", "плотное, холодное") },
    Skin { tint: Some(("#0d0820", "#0d0820", 0.42)), blur: Some(4.0), haze: Some(20.0), rim: Rim::Two("#4fe8ff", "#d76bff", 0.9, 1.4),
           glow: Some(("#38dcff", "#c45cff")), accent: ("#38dcff", "#c45cff"), dark: true, ..skin("neon", "Неон", "светящаяся кромка") },
    Skin { tint: Some(("#ff7a3d", "#c2367a", 0.40)), blur: Some(2.0), haze: Some(-10.0), rim: Rim::Two("#ffc49a", "#ffc49a", 0.8, 1.0),
           accent: ("#ff7f50", "#ffc15c"), dark: true, ..skin("sunset", "Закат", "тёплый градиент") },
    Skin { tint: Some(("#ff8fb8", "#ff8fb8", 0.30)), blur: Some(2.0), haze: Some(-20.0), rim: Rim::Two("#ffd0e2", "#ffd0e2", 0.8, 1.0),
           accent: ("#ff5f9a", "#ffa3c4"), ..skin("sakura", "Сакура", "розовый оттенок") },
    Skin { tint: Some(("#2f6b3a", "#2f6b3a", 0.38)), blur: Some(5.0), haze: Some(10.0), rim: Rim::Two("#bff5c8", "#bff5c8", 0.6, 1.0),
           accent: ("#3fcf7f", "#9df0b8"), ..skin("forest", "Лес", "зелёное, матовое") },
    Skin { tint: Some(("#1c1c20", "#1c1c20", 0.86)), blur: Some(0.0), haze: Some(0.0), rim: Rim::Two("#ffffff", "#ffffff", 0.18, 1.0),
           accent: ("#8c8c96", "#c4c4cc"), dark: true, ..skin("minimal", "Минимал", "без размытия, плоское") },
    Skin { blur: Some(3.0), haze: Some(0.0), ..skin("auto", "Авто", "цвет из обоев") },
    skin("custom", "Кастомная", "свои цвета и свечение"),
];

// ---------- своя тема ----------
/// Градиент до 6 цветов: (цвет с прозрачностью, место 0..1).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Grad { pub radial: bool, pub angle: f32, pub n: usize, pub stops: [([f32; 4], f32); 6] }
pub fn rgba(s: &str) -> [f32; 4] {
    let h = s.trim_start_matches('#');
    let b = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("ff"), 16).unwrap_or(255) as f32 / 255.0;
    if h.len() == 8 { [b(0), b(2), b(4), b(6)] } else if h.len() == 6 { [b(0), b(2), b(4), 1.0] } else { [1.0; 4] }
}
pub fn hex_rgba(c: [f32; 4]) -> String { let b = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8; format!("#{:02x}{:02x}{:02x}{:02x}", b(c[0]), b(c[1]), b(c[2]), b(c[3])) }
impl Grad {
    pub fn new(kind: &str, angle: f32, stops: &[(&str, f32)]) -> Grad {
        let mut g = Grad { radial: kind == "radial", angle, n: stops.len().min(6), stops: [([1.0; 4], 0.0); 6] };
        for (a, b) in g.stops.iter_mut().zip(stops) { *a = (rgba(b.0), b.1 / 100.0); }
        g
    }
    fn read(v: Option<&serde_json::Value>, or: Grad) -> Grad {
        let Some(v) = v else { return or };
        let mut st: Vec<([f32; 4], f32)> = v["stops"].as_array().map(|a| a.iter().filter_map(|s| Some((rgba(s[0].as_str()?), s[1].as_f64()?.clamp(0.0, 100.0) as f32 / 100.0))).collect()).unwrap_or_default();
        if st.is_empty() { return or; }
        st.sort_by(|a, b| a.1.total_cmp(&b.1));
        if st.len() > 6 { st = (0..6).map(|i| st[(i as f32 * (st.len() - 1) as f32 / 5.0).round() as usize]).collect(); }
        let mut g = Grad { radial: v["kind"] == "radial", angle: v["angle"].as_f64().unwrap_or(90.0).rem_euclid(360.0) as f32, n: st.len(), stops: [([1.0; 4], 0.0); 6] };
        g.stops[..st.len()].copy_from_slice(&st);
        g
    }
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({ "kind": if self.radial { "radial" } else { "linear" }, "angle": self.angle.round() as i64, "stops": self.stops[..self.n].iter().map(|s| serde_json::json!([hex_rgba(s.0), (s.1 * 100.0).round() as i64])).collect::<Vec<_>>() })
    }
    pub fn at(&self, t: f32) -> [f32; 4] {
        let s = &self.stops[..self.n.max(1)];
        if t <= s[0].1 { return s[0].0; }
        for w in s.windows(2) { if t < w[1].1 { let k = (t - w[0].1) / (w[1].1 - w[0].1).max(1e-4); return std::array::from_fn(|i| w[0].0[i] + (w[1].0[i] - w[0].0[i]) * k); } }
        s[s.len() - 1].0
    }
    /// Место точки (от середины) на градиенте прямоугольника w×h.
    pub fn t(&self, x: f32, y: f32, w: f32, h: f32) -> f32 {
        if self.radial { return (x.hypot(y) / (w.hypot(h) / 2.0).max(1.0)).clamp(0.0, 1.0); }
        let (s, c) = self.angle.to_radians().sin_cos();
        let (dx, dy) = (s, -c);
        ((x * dx + y * dy) / ((w * dx).abs() + (h * dy).abs()).max(1e-3) + 0.5).clamp(0.0, 1.0)
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spec { pub glow: bool, pub layout: u8, pub glow_size: f32, pub colors: [[f32; 4]; 4], pub fill: Grad, pub rim: Grad, pub accent: Grad }
pub const LAYOUTS: [&str; 3] = ["horizontal", "vertical", "cross"];
impl Spec {
    pub fn base() -> Spec {
        Spec { glow: true, layout: 0, glow_size: 50.0, colors: [rgba("#c8c8d2ff"), rgba("#8a8a96ff"), rgba("#c8c8d2ff"), rgba("#8a8a96ff")], fill: Grad::new("linear", 135.0, &[("#3a3a42d0", 0.0), ("#24242ad0", 100.0)]),
            rim: Grad::new("linear", 180.0, &[("#e6e6eeff", 0.0), ("#9a9aa6ff", 100.0)]), accent: Grad::new("linear", 90.0, &[("#8c8c96ff", 0.0), ("#c4c4ccff", 100.0)]) }
    }
    pub fn read(v: Option<&serde_json::Value>) -> Spec {
        let b = Spec::base();
        let Some(v) = v else { return b };
        let mut colors = b.colors;
        if let Some(a) = v["glow_colors"].as_array() { for (i, c) in colors.iter_mut().enumerate() { *c = a.get(i).and_then(|x| x.as_str()).map(rgba).unwrap_or([1.0; 4]); } }
        Spec { glow: v["glow"].as_bool().unwrap_or(true), layout: LAYOUTS.iter().position(|l| v["layout"] == *l).unwrap_or(0) as u8, glow_size: v["glow_size"].as_f64().unwrap_or(50.0).clamp(0.0, 100.0) as f32, colors,
            fill: Grad::read(v.get("fill"), b.fill), rim: Grad::read(v.get("rim"), b.rim), accent: Grad::read(v.get("accent"), b.accent) }
    }
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({ "glow": self.glow, "layout": LAYOUTS[self.layout as usize], "glow_size": self.glow_size.round() as i64, "glow_colors": self.colors.map(hex_rgba), "fill": self.fill.json(), "rim": self.rim.json(), "accent": self.accent.json() })
    }
    pub fn dark(&self) -> bool {
        let s = &self.fill.stops[..self.fill.n];
        s.iter().map(|c| (c.0[0].max(c.0[1]).max(c.0[2]) + c.0[0].min(c.0[1]).min(c.0[2])) / 2.0).sum::<f32>() / (s.len() as f32) < 0.55
    }
}
pub const FILL_MAX: f32 = 0.42;

pub fn hls(c: Rgb) -> (f32, f32, f32) {
    let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let (l, d) = ((hi + lo) / 2.0, hi - lo);
    if d < 1e-6 { return (0.0, l, 0.0); }
    let s = if l <= 0.5 { d / (hi + lo) } else { d / (2.0 - hi - lo) };
    let h = if c[0] == hi { (c[1] - c[2]) / d } else if c[1] == hi { 2.0 + (c[2] - c[0]) / d } else { 4.0 + (c[0] - c[1]) / d };
    ((h / 6.0).rem_euclid(1.0), l, s)
}
pub fn from_hls(h: f32, l: f32, s: f32) -> Rgb {
    let m2 = if l <= 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let m1 = 2.0 * l - m2;
    [h + 1.0 / 3.0, h, h - 1.0 / 3.0].map(|h| { let h = h.rem_euclid(1.0); if h < 1.0 / 6.0 { m1 + (m2 - m1) * h * 6.0 } else if h < 0.5 { m2 } else if h < 2.0 / 3.0 { m1 + (m2 - m1) * (2.0 / 3.0 - h) * 6.0 } else { m1 } })
}
pub fn wallpaper_path() -> Option<String> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let mut b = [0u16; 520];
    unsafe { let _ = SystemParametersInfoW(SPI_GETDESKWALLPAPER, 520, Some(b.as_mut_ptr() as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)); }
    let s = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]);
    if !s.is_empty() && std::path::Path::new(&s).exists() { return Some(s); }
    let c = format!(r"{}\Microsoft\Windows\Themes\TranscodedWallpaper", std::env::var("APPDATA").unwrap_or_default());
    std::path::Path::new(&c).exists().then_some(c)
}
/// Цвета темы «Авто» из обоев: заливка, акцент, второй акцент.
fn from_wallpaper() -> Option<(Rgb, Rgb, Rgb)> {
    thread_local! { static C: std::cell::RefCell<Option<((String, Option<std::time::SystemTime>), Option<(Rgb, Rgb, Rgb)>)>> = const { std::cell::RefCell::new(None) }; }
    let path = wallpaper_path()?;
    let key = (path.clone(), std::fs::metadata(&path).and_then(|m| m.modified()).ok());
    if let Some(v) = C.with_borrow(|c| c.as_ref().filter(|c| c.0 == key).map(|c| c.1)) { return v; }
    let v = crate::pic::file(&path, 64).map(|p| {
        let mut s = [0.0f32; 3];
        for c in p.px.chunks_exact(4) { for i in 0..3 { s[i] += c[2 - i] as f32; } }
        let (h, _, sat) = hls(s.map(|v| v / (p.w * p.h) as f32 / 255.0));
        (from_hls(h, 0.30, (sat * 1.8 + 0.2).min(1.0)), from_hls(h, 0.58, 0.85), from_hls(h, 0.75, 0.9))
    });
    C.set(Some((key, v)));
    v
}

/// Всё, что нужно стеклу и рисованию от темы и ползунков.
#[derive(Clone, Copy)]
pub struct Look {
    pub skin: Skin,
    pub blur: f32,
    pub haze: f32,
    pub accent: Rgb,
    pub accent2: Rgb,
    pub custom: Option<Spec>,
    auto: Option<Rgb>,
    pub glow_size: f32,
    pub fill: f32, // «Акрил» выключен — плотность изморози, иначе 0
}
impl Look {
    pub fn read(st: &Store) -> Look {
        let id = st.str("app", "skin", "liquid");
        let s = *SKINS.iter().find(|s| s.id == id).unwrap_or(&SKINS[0]);
        let mut blur = st.num("app", "blur").unwrap_or(6.0) as f32;
        let mut haze = st.num("app", "haze").unwrap_or(50.0) as f32;
        if let Some(b) = s.blur { blur = (b + blur - 6.0).clamp(0.0, 10.0); }
        if let Some(h) = s.haze { haze = (h + haze - 50.0).clamp(-50.0, 100.0); }
        if let Some((b, h)) = s.floor { blur = blur.max(b); haze = haze.max(h); }
        let mut l = Look { skin: s, blur, haze, accent: hex(s.accent.0), accent2: hex(s.accent.1), custom: None, auto: None, fill: if st.flag("app", "acrylic", true) { 0.0 } else { st.num("app", "fill").unwrap_or(62.0) as f32 / 100.0 },
            glow_size: st.get("app", "glow_sizes").and_then(|v| v[s.id].as_f64()).unwrap_or(50.0).clamp(0.0, 100.0) as f32 };
        if s.id == "auto" { if let Some((t, a, b)) = from_wallpaper() { (l.auto, l.accent, l.accent2) = (Some(t), a, b); } }
        if s.id == "custom" { l = l.with(Spec::read(st.get("app", "custom_skin"))); }
        l
    }
    pub fn with(mut self, c: Spec) -> Look {
        self.skin = SKINS[11];
        let (a, b) = (c.accent.stops[0].0, c.accent.stops[c.accent.n.max(1) - 1].0);
        (self.accent, self.accent2, self.glow_size) = ([a[0], a[1], a[2]], [b[0], b[1], b[2]], c.glow_size);
        self.skin.dark = c.dark();
        self.custom = Some(c);
        self
    }
    /// Без темы — для рисования, которому она не нужна (снег).
    pub fn plain() -> Look { let s = SKINS[0]; Look { skin: s, blur: 0.0, haze: 0.0, accent: hex(s.accent.0), accent2: hex(s.accent.1), custom: None, auto: None, glow_size: 50.0, fill: 0.0 } }
    /// Та же настройка размытия, другая тема — для картинок выбора.
    pub fn of(st: &Store, id: &str) -> Look {
        let mut s = Store::view(st);
        s.set("app", "skin", id.into());
        Look::read(&s)
    }
    /// Тёмное ли стекло; None — решает яркость того, что под виджетом.
    pub fn dark(&self, theme: &str) -> Option<bool> {
        match theme { "light" => Some(false), "dark" => Some(true), _ if self.skin.dark => Some(true), _ => None }
    }
    /// Доля дымки и сочность цветов (haze_amount, juice).
    pub fn haze_amount(&self, dark: bool) -> f32 {
        let t = self.haze.clamp(0.0, 100.0) / 100.0;
        if dark { 0.95 * t.powf(0.9) } else { 0.97 * t.sqrt() }
    }
    /// Чистое стекло: цвета обоев проходят как есть, без насыщения и притемнения.
    pub fn clear(&self) -> bool { self.skin.id == "liquid" && self.fill == 0.0 && self.custom.is_none() }
    pub fn vivid(&self) -> f32 { (self.haze / -50.0).clamp(0.0, 1.0) }
    pub fn tint(&self, dark: bool) -> ([f32; 4], [f32; 4]) {
        if let Some(c) = &self.custom { // средняя плотность заливки (точный цвет считает шейдер)
            let k = (0..100).map(|i| c.fill.at(c.fill.t((i % 10) as f32 - 4.5, (i / 10) as f32 - 4.5, 10.0, 10.0))[3]).sum::<f32>() / 100.0 * FILL_MAX;
            return ([0.0, 0.0, 0.0, k], [0.0, 0.0, 0.0, k]);
        }
        if let (Some(a), "auto") = (self.auto, self.skin.id) { let t = [a[0], a[1], a[2], 0.40]; return (t, t); }
        let (a, b, k) = match (dark, self.skin.light_tint, self.skin.tint) {
            (false, Some((c, k)), _) => (c, c, k),
            (_, _, Some(t)) => t,
            _ => return ([0.0; 4], [0.0; 4]),
        };
        let (a, b) = (hex(a), hex(b));
        ([a[0], a[1], a[2], k], [b[0], b[1], b[2], k])
    }
    /// Обводка: 4 точки градиента сверху вниз (цвет + прозрачность), их места и толщина.
    pub fn rim(&self, dark: bool) -> ([[f32; 4]; 4], [f32; 4], f32) {
        let c = |c: Rgb, a: f32| [c[0], c[1], c[2], (a / 255.0).min(1.0)];
        let base = if dark { 0.55 } else { 1.0 };
        if self.skin.id == "auto" {
            let l = crate::paint::lighter([self.accent[0], self.accent[1], self.accent[2], 1.0], 1.3);
            let (l, a) = ([l[0], l[1], l[2]], base * 1.6 * 0.8);
            return ([c(l, 150.0 * a), c(l, 90.0 * a), c(l, 90.0 * a), c(l, 130.0 * a)], [0.0, 0.5, 0.5, 1.0], 1.0);
        }
        if let Some(x) = &self.custom { return ([[0.0; 4]; 4], [0.0, 0.3, 0.6, 1.0], if x.glow { 1.4 } else { 1.1 }); }
        match self.skin.rim {
            Rim::Top(h, s, w) => {
                let h = hex(h);
                ([c(h, 100.0 * s), c(h, 46.0 * s), c(h, 16.0 * s), c(h, 8.0 * s)], [0.0, 0.12, 0.5, 1.0], w)
            }
            Rim::White => {
                let w = [1.0; 3];
                ([c(w, 150.0 * base), c(w, 45.0 * base), c(w, 45.0 * base), c(w, 130.0 * base)], [0.0, 0.5, 0.5, 1.0], 1.0)
            }
            Rim::Two(t, b, s, w) => {
                let (t, b, a) = (hex(t), hex(b), base * 1.6 * s);
                let m = [(t[0] + b[0]) / 2.0, (t[1] + b[1]) / 2.0, (t[2] + b[2]) / 2.0];
                ([c(t, 150.0 * a), c(m, 90.0 * a), c(m, 90.0 * a), c(b, 130.0 * a)], [0.0, 0.5, 0.5, 1.0], w)
            }
        }
    }
    /// Свечение: цвета, (вид раскладки, размах, сила). Вид 0 — нет, 1 — сверху вниз ровно, 2 — вбок, 3 — вниз, 4 — крестом.
    pub fn glow(&self) -> ([[f32; 4]; 4], [f32; 4]) {
        let s = self.glow_size / 100.0;
        let o = |kind: f32| [kind, 0.4 + 1.2 * s, (0.55 * (0.6 + 0.8 * s)).min(1.0), 0.0];
        if let Some(c) = &self.custom { return if c.glow { (c.colors, o(2.0 + c.layout as f32)) } else { ([[0.0; 4]; 4], [0.0; 4]) }; }
        match self.skin.glow {
            Some((a, b)) => { let f = |c: &str| { let c = hex(c); [c[0], c[1], c[2], 1.0] }; ([f(a), f(b), [0.0; 4], [0.0; 4]], o(1.0)) }
            None => ([[0.0; 4]; 4], [0.0; 4]),
        }
    }
    pub fn has_glow(&self) -> bool { self.glow().1[0] > 0.0 }
}
