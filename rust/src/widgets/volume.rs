//! Громкость Windows: ползунок, колесо, «без звука», устройство.
use super::*;
use crate::audio::Audio;
use crate::paint::*;
#[derive(Default)]
pub struct Volume { a: Audio, v: f32, muted: bool, slide: bool, polls: u32 }
const TRACK: R = r(174.0, 140.0, 158.0, 8.0);
impl Volume {
    fn put(&mut self, v: f32) { self.v = v.clamp(0.0, 1.0); if self.v > 0.0 { self.muted = false; } self.a.set(self.v); }
}
impl Widget for Volume {
    fn key(&self) -> &'static str { "volume" }
    fn title(&self) -> &'static str { "Громкость" }
    fn about(&self) -> &'static str { "Звук Windows: ползунок, колесо, без звука" }
    fn size(&self, _: &Store) -> (f32, f32) { grid(2, 1) }
    fn double(&mut self, _: &mut Store) { crate::win::open("ms-settings:sound"); }
    fn tick(&mut self, _: &mut Store) -> bool {
        if self.polls % 30 == 0 || !self.a.ready() { self.a.refresh(); }
        self.polls += 1;
        let Some((v, m)) = self.a.read() else { return self.polls == 1 };
        if self.slide || ((v - self.v).abs() <= 0.004 && m == self.muted) { return false; }
        (self.v, self.muted) = (v, m);
        true
    }
    fn click(&mut self, at: (f32, f32), st: &mut Store) -> Hit {
        if r(14.0, 14.0, 142.0, 142.0).has(at) { self.a.toggle(); self.muted = !self.muted; return Hit::Used; }
        if r(TRACK.x - 8.0, TRACK.y - 12.0, TRACK.w + 16.0, TRACK.h + 24.0).has(at) { self.slide = true; self.grab(at, st, false); return Hit::Grab; }
        Hit::No
    }
    fn grab(&mut self, at: (f32, f32), _: &mut Store, end: bool) { self.put((at.0 - TRACK.x) / TRACK.w); if end { self.slide = false; } }
    fn wheel(&mut self, up: bool, _: &mut Store) -> bool { self.put(self.v + if up { 0.02 } else { -0.02 }); true }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let pct = (self.v * 100.0).round();
        let t = r(14.0, 14.0, p.card.h - 28.0, p.card.h - 28.0);
        let (a, b) = if self.muted { (0x6b7280, 0x3f4552) } else { (0x7c5cff, 0x4338ca) };
        p.shade(t, 22.0, (0.0, t.y), (0.0, t.bottom()), &[(0.0, rgb(a)), (1.0, rgb(b))]);
        speaker(p, (t.cx(), t.cy()), t.w * 0.5, self.v, self.muted);
        let x = t.right() + 16.0;
        let w = p.card.w - 18.0 - x;
        let (s, c) = if !self.a.ready() { ("нет устройства", GRAY) } else if self.muted { ("без звука", RED) } else { (if pct < 25.0 { "тихо" } else if pct > 75.0 { "громко" } else { "средне" }, GREEN) };
        let cw = p.chip(&st.tr(s), c);
        p.text(r(x, 14.0, w - cw, 22.0), &st.tr("Звук"), p.fg, 16.0, Font::Semi, Al::Left);
        p.text(r(x, 42.0, w, 46.0), &format!("{pct}%"), if self.muted { p.dim } else { p.fg }, 38.0, Font::Num, Al::Left);
        p.text(r(x, 88.0, w, 16.0), &self.a.name, p.dim, 11.0, Font::Ui, Al::Left);
        p.bar(TRACK, self.v, if self.muted { GRAY } else { p.accent });
        let k = (TRACK.x + TRACK.w * self.v, TRACK.cy());
        p.dot(k, 9.0, [1.0; 4]);
        p.circle(k, 9.0, [0.0, 0.0, 0.0, 40.0 / 255.0], 1.0);
    }
}
pub fn speaker(p: &Paint, c: (f32, f32), s: f32, v: f32, muted: bool) {
    let (h, w) = (s / 2.0, [1.0; 4]);
    let g = p.path((c.0 - h * 0.9, c.1 - h * 0.32), &[], &[(-0.42, -0.32), (0.08, -0.78), (0.08, 0.78), (-0.42, 0.32), (-0.9, 0.32)].map(|(a, b): (f32, f32)| (c.0 + a * h, c.1 + b * h)), true);
    p.fill(&g, w);
    p.stroke(&g, w, 2.0);
    if muted {
        p.line((c.0 + h * 0.35, c.1 - h * 0.3), (c.0 + h * 0.95, c.1 + h * 0.3), w, s * 0.09, false);
        p.line((c.0 + h * 0.95, c.1 - h * 0.3), (c.0 + h * 0.35, c.1 + h * 0.3), w, s * 0.09, false);
        return;
    }
    for i in 0..(v > 0.0) as usize + (v > 0.5) as usize {
        let d = h * (0.55 + i as f32 * 0.42);
        p.stroke(&p.arc(r(c.0 + h * 0.08 - d, c.1 - d, 2.0 * d, 2.0 * d), -45.0, 90.0), w, s * 0.09);
    }
}
