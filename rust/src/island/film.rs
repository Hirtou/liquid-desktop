//! Остров для роликов: настоящий вид и пружины, данные — демо.
use super::*;
pub struct Reel { i: Isl, k: f32, y: i32, on: (usize, usize), hover: Vec<(usize, bool)>, toast: Option<usize>, timer: Option<(usize, f64)> }
impl Reel {
    pub fn new(v: &Value) -> Result<Reel> {
        let n = |k: &str| v[k].as_f64().unwrap_or(0.0);
        let mut i = Isl::new(true)?;
        for (k, x) in [("on_streams", false), ("always", false), ("weather_idle", false), ("agents", false), ("privacy", false), ("newyear", false), ("calls", false)] { i.set.set(k, x.into()); }
        let k = n("k") as f32;
        i.mon.scale = k;
        i.s = i.g.surface(None, (WIN.0 * k) as u32, (WIN.1 * k) as u32)?;
        i.restyle(true);
        i.running = (false, Some(Instant::now() + Duration::from_secs(3600)));
        for k in ["timer", "focus"] { for x in ["end", "left", "done", "duration"] { i.st.unset(k, x); } }
        Ok(Reel { i, k, y: n("y") as i32, on: (n("from") as usize, n("to") as usize), hover: v["hover"].as_array().map(|a| a.iter().map(|h| (h[0].as_u64().unwrap() as usize, h[1] == 1)).collect()).unwrap_or_default(),
            toast: v["volume"].as_u64().map(|v| v as usize), timer: v["timer"].as_array().map(|a| (a[0].as_u64().unwrap() as usize, a[1].as_f64().unwrap())) })
    }
    pub fn skin(&mut self, s: &str) { self.i.st.set("app", "skin", s.into()); self.i.restyle(true); }
    pub fn frame(&mut self, f: usize, bg: &[u8], w: i32, h: i32) -> Result<Option<(Vec<u8>, i32, i32, i32)>> {
        if f < self.on.0 || f >= self.on.1 { return Ok(None); }
        let i = &mut self.i;
        i.on_media();
        i.shown = true;
        if f == self.on.0 { i.last = Instant::now(); i.w.jump(H * 0.6); i.h.jump(H * 0.6); i.alpha.jump(0.0); }
        if let Some((t, sec)) = self.timer { if f == t { i.st.set("timer", "duration", sec.into()); i.st.set("timer", "end", (time::unix() + sec).into()); } }
        if self.toast == Some(f) { i.vol = Some((0.62, false)); i.toast("volume", 1.6, Toast::default()); }
        if let Some(x) = self.hover.iter().rev().find(|x| x.0 <= f) { if x.1 != i.hover { i.set_hover(x.1); } }
        if f % 4 == 0 { // стекло — из фона под островом
            let (sw, sh) = (((WIN.0 * self.k) as i32).min(w), (WIN.1 * self.k) as i32);
            let y = self.y.max(0);
            let px = bg[(y * w * 4) as usize..((y + sh).min(h) * w * 4) as usize].to_vec();
            let p = Pic { w: w as u32, h: (px.len() / 4 / w as usize) as u32, px };
            let x0 = (w - (WIN.0 * self.k) as i32) / 2;
            let s = glass::shrink(&p, x0, 0, (WIN.0 * self.k) as i32, sh, 183, 33);
            let _ = sw;
            let dark = i.dark;
            i.bg = Some(Rc::new(Img::new(glass::frost(s, i.look.blur, i.look.haze, Some(true), dark).0)));
        }
        i.dark = true;
        i.arrange(time::unix());
        i.step();
        i.render()?;
        Ok(Some((i.g.read(&i.s.content)?, i.s.content.w as i32, i.s.content.h as i32, self.y)))
    }
}
