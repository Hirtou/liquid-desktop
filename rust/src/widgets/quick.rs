//! Быстрые кнопки: блокировка, экран, ножницы, корзина, параметры.
use super::*;
use crate::paint::*;
const B: [(&str, &str, u32); 5] = [("lock", "Блок", 0x2f6bff), ("screen", "Экран", 0x3c4a63), ("snip", "Ножницы", 0xe5486b), ("bin", "Корзина", 0x16a3c9), ("settings", "Параметры", 0x6b7280)];
#[derive(Default)]
pub struct Quick;
fn go(name: &str) {
    use windows::Win32::Foundation::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    match name {
        "lock" => unsafe { let _ = windows::Win32::System::Shutdown::LockWorkStation(); },
        "screen" => unsafe { let _ = PostMessageW(HWND_BROADCAST, WM_SYSCOMMAND, WPARAM(0xF170), LPARAM(2)); }, // SC_MONITORPOWER; мышь или клавиша включат
        "snip" => crate::win::open("ms-screenclip:"),
        "bin" => crate::win::open("shell:RecycleBinFolder"),
        _ => crate::win::open("ms-settings:"),
    }
}
fn tile(i: usize) -> R {
    let col = 320.0 / 5.0; // карточка 352 без полей по 16
    r(16.0 + col * i as f32 + (col - 52.0) / 2.0, 60.0, 52.0, 52.0)
}
impl Widget for Quick {
    fn key(&self) -> &'static str { "quick" }
    fn title(&self) -> &'static str { "Быстрые кнопки" }
    fn about(&self) -> &'static str { "Блок, выключить экран, ножницы, корзина, параметры" }
    fn size(&self, _: &Store) -> (f32, f32) { grid(2, 1) }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(3600) }
    fn click(&mut self, at: (f32, f32), _: &mut Store) -> Hit {
        for (i, b) in B.iter().enumerate() { let q = tile(i); if r(q.x - 4.0, q.y - 4.0, q.w + 8.0, q.h + 26.0).has(at) { go(b.0); return Hit::Used; } }
        Hit::No
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        p.text(r(16.0, 14.0, p.card.w - 32.0, 20.0), &st.tr("Быстрые кнопки"), p.fg, 15.0, Font::Semi, Al::Left);
        let names: Vec<String> = B.iter().map(|b| st.tr(b.1)).collect();
        let px = fit_px(&names.iter().map(|s| s.as_str()).collect::<Vec<_>>(), Font::Ui, 11.0, 7.0, 56.0);
        for (i, b) in B.iter().enumerate() {
            let q = tile(i);
            p.round(q, q.w * 0.28, rgb(b.2));
            glyph(p, b.0, q.cx(), q.cy(), q.w * 0.42);
            p.text(r(q.cx() - 31.0, q.bottom() + 4.0, 62.0, 16.0), &names[i], alpha(p.fg, 150.0), px, Font::Ui, Al::Center);
        }
    }
}
fn glyph(p: &Paint, name: &str, x: f32, y: f32, s: f32) {
    let (h, w, c) = (s / 2.0, s * 0.12, [1.0; 4]);
    let ln = |a: (f32, f32), b: (f32, f32)| p.line((x + a.0 * h, y + a.1 * h), (x + b.0 * h, y + b.1 * h), c, w, false);
    match name {
        "lock" => {
            p.stroke(&p.arc(r(x - h * 0.55, y - h, h * 1.1, h * 1.2), 0.0, 180.0), c, w);
            ln((-0.55, -0.4), (-0.55, -0.1));
            ln((0.55, -0.4), (0.55, -0.1));
            p.round(r(x - h * 0.85, y - h * 0.15, h * 1.7, h * 1.15), h * 0.2, c);
        }
        "screen" => {
            p.frame(r(x - h, y - h * 0.75, 2.0 * h, h * 1.3), h * 0.15, c, w);
            ln((-0.4, 0.9), (0.4, 0.9));
            p.fill(&p.join(&p.disc((x, y - h * 0.1), h * 0.35, h * 0.35), &p.disc((x + h * 0.18, y - h * 0.22), h * 0.3, h * 0.3), true), c);
        }
        "snip" => {
            for d in [-0.45, 0.45] { p.circle((x + d * h, y + h * 0.55), h * 0.28, c, w); }
            ln((-0.25, 0.35), (0.55, -0.9));
            ln((0.25, 0.35), (-0.55, -0.9));
        }
        "bin" => {
            ln((-1.0, -0.6), (1.0, -0.6));
            ln((-0.3, -0.85), (0.3, -0.85));
            p.lines(&[(-0.75, -0.45), (-0.55, 1.0), (0.55, 1.0), (0.75, -0.45)].map(|(a, b): (f32, f32)| (x + a * h, y + b * h)), c, w);
            for d in [-0.25, 0.25] { ln((d, -0.2), (d, 0.7)); }
        }
        _ => {
            for k in 0..8 { let (s, q) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos(); ln((q * 0.6, s * 0.6), (q * 0.98, s * 0.98)); }
            p.circle((x, y), h * 0.62, c, w);
            p.circle((x, y), h * 0.22, c, w);
        }
    }
}
