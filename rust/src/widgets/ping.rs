//! Пинг: время TCP-соединения до Google, Cloudflare и Steam раз в 2 с и график за минуту.
use super::*;
use crate::paint::*;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc::*;
use std::time::Instant;
const HOSTS: [(&str, &str); 3] = [("Google", "google.com:443"), ("Cloudflare", "1.1.1.1:443"), ("Steam", "steamcommunity.com:443")];
const SAMPLES: usize = 30;
const BLUE: Col = rgb(0x60a5fa);
type Three = [Option<f32>; 3];
pub struct Ping { ask: Sender<()>, got: Receiver<Three>, busy: bool, asked: Instant, last: Three, history: Vec<Option<f32>>, measured: bool }
fn measure(i: usize, cache: &mut [Option<SocketAddr>; 3]) -> Option<f32> {
    // адрес ищем один раз: иначе в пинг попадёт DNS
    if cache[i].is_none() { cache[i] = HOSTS[i].1.to_socket_addrs().ok()?.find(|a| a.is_ipv4()); }
    let t = Instant::now();
    match TcpStream::connect_timeout(&cache[i]?, Duration::from_secs(2)) {
        Ok(_) => Some(t.elapsed().as_secs_f32() * 1000.0),
        Err(_) => { cache[i] = None; None }
    }
}
fn quality(v: Option<f32>) -> (&'static str, Col) {
    match v { None => ("нет связи", RED), Some(v) if v < 60.0 => ("хороший", GREEN), Some(v) if v < 120.0 => ("средний", AMBER), _ => ("плохой", RED) }
}
impl Ping {
    pub fn new() -> Ping {
        let (ask, rx) = channel::<()>();
        let (tx, got) = channel();
        std::thread::spawn(move || {
            let mut cache = [None; 3];
            while rx.recv().is_ok() { if tx.send(std::array::from_fn(|i| measure(i, &mut cache))).is_err() { break; } }
        });
        Ping { ask, got, busy: false, asked: Instant::now() - Duration::from_secs(9), last: [None; 3], history: vec![None; SAMPLES], measured: false }
    }
}
impl Widget for Ping {
    fn key(&self) -> &'static str { "ping" }
    fn title(&self) -> &'static str { "Пинг" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("full", "С графиком"), ("small", "Только цифра")] }
    fn size(&self, st: &Store) -> (f32, f32) { if shape(self, st) == "small" { grid(1, 1) } else { grid(2, 1) } }
    fn double(&mut self, _: &mut Store) { crate::win::open("ms-settings:network-status"); }
    fn every(&self, _: &Store) -> Duration { if self.busy { Duration::from_millis(150) } else { Duration::from_secs(2).saturating_sub(self.asked.elapsed()) } }
    fn tick(&mut self, _: &mut Store) -> bool {
        let mut new = false;
        if let Ok(v) = self.got.try_recv() {
            self.busy = false; self.measured = true; new = true;
            self.last = v;
            self.history.remove(0);
            self.history.push(v.iter().flatten().copied().reduce(f32::min));
        }
        if !self.busy && self.asked.elapsed() >= Duration::from_secs(2) { self.busy = self.ask.send(()).is_ok(); self.asked = Instant::now(); }
        new
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let best = self.last.iter().flatten().copied().reduce(f32::min);
        let (label, c) = if self.measured { quality(best) } else { ("меряю…", GRAY) };
        let cw = p.chip(&st.tr(label), c);
        p.title(&st.tr("Пинг"), cw);
        let (x0, w, top, bottom) = (18.0, p.card.w - 36.0, 14.0, p.card.h - 14.0);
        let num = |v: Option<f32>| v.map(|v| format!("{v:.0}")).unwrap_or("—".into());
        if shape(self, st) == "small" {
            p.text(r(x0, top + 36.0, w, 50.0), &num(best), p.fg, 40.0, Font::Num, Al::Left);
            p.text(r(x0, top + 84.0, w, 16.0), &st.tr("мс, лучший"), p.dim, 11.0, Font::Ui, Al::Left);
            p.text(r(x0, bottom - 16.0, w, 16.0), &self.last.map(num).join(" · "), p.dim, 11.0, Font::Ui, Al::Left);
            return;
        }
        let col = w / 3.0;
        for (i, v) in self.last.into_iter().enumerate() {
            let x = x0 + i as f32 * col;
            let s = v.map(|v| st.tr("{:.0f} мс").replace("{:.0f}", &format!("{v:.0}"))).unwrap_or("—".into());
            p.text(r(x, top + 30.0, col, 24.0), &s, if v.is_some() { p.fg } else { p.dim }, 20.0, Font::Num, Al::Left);
            p.dot((x + 3.5, top + 62.0), 3.5, if v.is_some() { quality(v).1 } else { p.dim });
            p.text(r(x + 12.0, top + 55.0, col - 12.0, 14.0), HOSTS[i].0, p.dim, 11.0, Font::Ui, Al::Left);
        }
        let g = r(x0, top + 78.0, w, bottom - top - 78.0);
        let max = self.history.iter().flatten().copied().fold(0.0, f32::max);
        let max = (if max > 0.0 { max * 1.2 } else { 100.0 }).max(60.0);
        p.line((g.x, g.bottom() + 0.5), (g.right(), g.bottom() + 0.5), p.dim, 1.0, true);
        let pts: Vec<_> = self.history.iter().enumerate().filter_map(|(i, v)| Some((g.x + g.w * i as f32 / (SAMPLES - 1) as f32, g.bottom() - g.h * v.as_ref()?.min(max) / max))).collect();
        if pts.len() >= 2 {
            let cv: Vec<_> = pts.windows(2).map(|w| { let m = (w[0].0 + w[1].0) / 2.0; [(m, w[0].1), (m, w[1].1), w[1]] }).collect();
            let (a, b) = (pts[0], pts[pts.len() - 1]);
            p.fill_grad(&p.path(a, &cv, &[(b.0, g.bottom()), (a.0, g.bottom())], true), (0.0, g.y), (0.0, g.bottom()), &[(0.0, alpha(BLUE, 90.0)), (1.0, alpha(BLUE, 0.0))]);
            p.stroke(&p.path(a, &cv, &[], false), BLUE, 2.0);
        }
        if self.history.iter().skip_while(|v| v.is_none()).any(|v| v.is_none()) {
            p.text(r(g.x, g.y, g.w, 14.0), &st.tr("были обрывы"), RED, 11.0, Font::Ui, Al::Right);
        }
    }
}
