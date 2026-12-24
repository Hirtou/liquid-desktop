//! Съёмка роликов: --film план.json. Настоящие виджеты и остров поверх видеофона (кадры BGRA со входа), готовые кадры — на выход.
//! Только в сборке с --features film: демо-песня, демо-звук, ни одного окна на экране.
use crate::{SHADOW, app::*, media, skins::Look, widgets};
use serde_json::Value;
use std::io::{Read, Write};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;

/// Положить картинку BGRA (с готовой прозрачностью) на кадр: левый верх (x, y), общая прозрачность a.
fn put(dst: &mut [u8], w: i32, h: i32, src: &[u8], sw: i32, sh: i32, x: i32, y: i32, a: f32) {
    let a = (a.clamp(0.0, 1.0) * 256.0) as u32;
    if a == 0 { return; }
    let (x0, x1) = (x.max(0), (x + sw).min(w));
    if x1 <= x0 { return; }
    let (y0, y1) = (y.max(0), (y + sh).min(h));
    if y1 <= y0 { return; }
    let part = ((y1 - y0 + 7) / 8) as usize;
    std::thread::scope(|t| for (n, d) in dst[(y0 * w * 4) as usize..(y1 * w * 4) as usize].chunks_mut(part * w as usize * 4).enumerate() { t.spawn(move || for (m, line) in d.chunks_mut(w as usize * 4).enumerate() {
        let j = y0 + (n * part + m) as i32;
        let s = &src[(((j - y) * sw + x0 - x) * 4) as usize..(((j - y) * sw + x1 - x) * 4) as usize];
        let d = &mut line[(x0 * 4) as usize..(x1 * 4) as usize];
        for (d, s) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
            if s[3] == 0 && s[0] == 0 && s[1] == 0 && s[2] == 0 { continue; }
            let q = 255 - (s[3] as u32 * a >> 8);
            for i in 0..3 { d[i] = ((s[i] as u32 * a >> 8) + (d[i] as u32 * q + 127) / 255).min(255) as u8; }
        }
    }); });
}
pub fn run(app: &mut App, plan: &str) -> windows::core::Result<()> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(plan).expect("план")).expect("план");
    let n = |v: &Value, k: &str| v[k].as_f64().unwrap_or(0.0);
    let (w, h, fps, count, step) = (n(&v, "w") as i32, n(&v, "h") as i32, n(&v, "fps"), n(&v, "n") as usize, (n(&v, "bg_every") as usize).max(1));
    app.st.read_only = true;
    let m = &v["music"];
    media::demo(media::State { title: m["title"].as_str().unwrap_or("").into(), artist: m["artist"].as_str().unwrap_or("").into(), app: "Spotify".into(), source: "", playing: m["playing"].as_bool().unwrap_or(true), position: n(m, "at"), duration: n(m, "len"), read: Instant::now(),
        cover: crate::pic::file(m["cover"].as_str().unwrap_or(""), 600).map(std::sync::Arc::new), shuffle: false, repeat: 0, can_shuffle: true, can_repeat: true, can_seek: true });
    let full = RECT { left: 0, top: 0, right: w, bottom: h };
    // живой снег: на каждый кадр [идёт, сугробы, внизу, сила %, мышь x, мышь y] (x < -999 — мыши нет)
    let snow = v["snow"].as_array().cloned().unwrap_or_default();
    if !snow.is_empty() { let mut m = app.mons.remove(0); (m.all, m.work, m.scale) = (full, full, n(&v, "snow_k") as f32); app.mons = vec![m]; }
    let list = v["widgets"].as_array().cloned().unwrap_or_default();
    let mut tex = vec![];
    for q in &list {
        let (key, k) = (q["key"].as_str().unwrap(), n(q, "k") as f32);
        if let Some(s) = q["shape"].as_str() { app.st.set(key, "shape", s.into()); }
        app.add(widgets::all().into_iter().find(|x| x.key() == key).unwrap_or_else(|| panic!("нет виджета {key}")), false)?;
        let i = app.wins.len() - 1;
        let e = &mut app.wins[i];
        (e.scale, e.mon) = (k, full);
        let px = |v: f32| ((v + 2.0 * SHADOW) * k).round() as u32;
        app.g.resize(&mut e.s, px(e.size.0), px(e.size.1))?;
        tex.push(app.g.tex(e.s.content.w, e.s.content.h)?);
        e.w.seen(true);
    }
    // прогрев: картинки, погода и шрифты до первого кадра
    let t = Instant::now();
    while t.elapsed().as_secs_f64() < n(&v, "warm") { for e in &mut app.wins { e.w.tick(&mut app.st); e.w.woke(&mut app.st); e.draw(&app.g, &app.st, &app.look); } std::thread::sleep(Duration::from_millis(60)); }
    media::rewind(n(m, "at"));
    let skins: Vec<(usize, String)> = v["skins"].as_array().map(|a| a.iter().map(|s| (s[0].as_u64().unwrap() as usize, s[1].as_str().unwrap().to_string())).collect()).unwrap_or_default();
    let mut isl = v["island"].is_object().then(|| crate::island::film::Reel::new(&v["island"])).transpose()?;
    let (mut inp, mut out) = (std::io::stdin().lock(), std::io::stdout().lock());
    let mut bg = vec![0u8; (w * h * 4) as usize];
    let (start, mut late) = (Instant::now(), 0);
    for f in 0..count {
        MS.store((f as f64 * 1000.0 / fps) as u64, std::sync::atomic::Ordering::Relaxed);
        media::rewind(n(m, "at") + clock());
        if f % step == 0 { if inp.read_exact(&mut bg).is_err() { break; } }
        for s in &skins { if s.0 == f { app.st.set("app", "skin", s.1.as_str().into()); app.look = Look::read(&app.st); for e in &mut app.wins { e.dirty = true; } if let Some(i) = &mut isl { i.skin(&s.1); } } }
        let k = list.first().map(|q| n(q, "k") as f32).unwrap_or(1.0);
        if f % step == 0 { app.g.feed(&bg, w as u32, h as u32, sigma(app.look.blur) * k)?; }
        let mut frame = bg.clone();
        let mut front = None;
        if let Some(q) = snow.get(f) {
            for (e, l) in app.wins.iter_mut().zip(&list) {
                let c = &l["pos"][f];
                e.covered = f > 0 && c[2].as_f64().unwrap_or(0.0) < 0.5;
                e.pos = (c[0].as_f64().unwrap().round() as i32 - e.s.content.w as i32 / 2, c[1].as_f64().unwrap().round() as i32 - e.s.content.h as i32 / 2);
            }
            let g = |q: &Value, i: usize| q[i].as_f64().unwrap_or(0.0) as f32;
            let was = &snow[f.saturating_sub(1)];
            let on = crate::snow::Parts { fall: g(q, 0) > 0.0, caps: g(q, 1) > 0.0, ground: g(q, 2) > 0.0, power: g(q, 3) / 100.0 };
            let mut sky = std::mem::take(&mut app.snow);
            // до первого кадра прошла минута метели: снег уже лежит
            if f == 0 { sky.reel(app, 3600, crate::snow::Parts { power: 3.0, ..on }, |_| None)?; sky.reel(app, 240, on, |_| None)?; }
            let (back, fr) = sky.reel(app, (60.0 / fps).round() as usize, on, |t| (g(q, 4) > -999.0 && g(was, 4) > -999.0).then(|| (g(was, 4) + (g(q, 4) - g(was, 4)) * t, g(was, 5) + (g(q, 5) - g(was, 5)) * t)))?;
            app.snow = sky;
            put(&mut frame, w, h, &back, w, h, 0, 0, 1.0);
            front = fr;
        }
        for i in 0..app.wins.len() {
            let q = &list[i]["pos"][f];
            let e = &mut app.wins[i];
            // нажатия по плану: [кадр, tap|click|move|up, x, y] в точках виджета
            for c in list[i]["acts"].as_array().into_iter().flatten().filter(|c| c[0].as_u64() == Some(f as u64)) {
                let at = (c[2].as_f64().unwrap_or(0.0) as f32, c[3].as_f64().unwrap_or(0.0) as f32);
                match c[1].as_str().unwrap_or("") {
                    "tap" => { e.w.tap(at, &mut app.st); }
                    "click" => { e.w.click(at, &mut app.st); }
                    "move" => e.w.grab(at, &mut app.st, false),
                    "up" => e.w.grab(at, &mut app.st, true),
                    x => panic!("нажатие {x}"),
                }
                (e.dirty, e.due) = (true, Instant::now());
            }
            if e.w.woke(&mut app.st) { e.dirty = true; }
            if Instant::now() >= e.due { if e.w.tick(&mut app.st) { e.dirty = true; } e.due = Instant::now() + e.w.every(&app.st); }
            let a = q[2].as_f64().unwrap_or(0.0) as f32;
            if a <= 0.0 { continue; }
            let (tw, th) = (tex[i].w as i32, tex[i].h as i32);
            e.pos = (q[0].as_f64().unwrap().round() as i32 - tw / 2, q[1].as_f64().unwrap().round() as i32 - th / 2);
            App::judge(e, &app.g, &app.st, &app.look, true, (0, 0));
            if e.dirty { e.draw(&app.g, &app.st, &app.look); }
            app.g.render_to(&e.s, &mut e.params(&app.look, (0, 0)), &full, &tex[i]);
        }
        for i in 0..app.wins.len() {
            let a = list[i]["pos"][f][2].as_f64().unwrap_or(0.0) as f32;
            if a > 0.0 { let p = app.wins[i].pos; put(&mut frame, w, h, &app.g.read(&tex[i])?, tex[i].w as i32, tex[i].h as i32, p.0, p.1, a); }
        }
        if let Some(px) = front { put(&mut frame, w, h, &px, w, h, 0, 0, 1.0); }
        if let Some(i) = &mut isl { if let Some((px, sw, sh, y)) = i.frame(f, &bg, w, h)? { put(&mut frame, w, h, &px, sw, sh, (w - sw) / 2, y, 1.0); } }
        if out.write_all(&frame).is_err() { break; }
        let due = start + Duration::from_secs_f64((f + 1) as f64 / fps);
        if Instant::now() > due + Duration::from_millis(40) { late += 1; }
    }
    eprintln!("кадров {count}, опоздали {late}, заняло {:.1} с при {:.1}", start.elapsed().as_secs_f64(), count as f64 / fps);
    Ok(())
}
/// Свои часы съёмки (мс от начала ролика): анимации идут ровно, даже если кадры готовятся медленнее.
static MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn clock() -> f64 { MS.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1000.0 }
/// Похоже на музыку: бочка два раза в секунду, середина дышит, верх искрит.
pub fn bands(n: usize) -> Vec<f32> {
    let t = clock();
    (0..n).map(|i| { let x = i as f64 / n as f64;
        let (beat, body) = ((-(t * 2.0 % 1.0) * 6.0).exp(), 0.35 + 0.25 * (x * 9.0 + t * 5.3).sin() * (x * 3.1 - t * 2.2).sin());
        (body + beat * (-x * 4.0).exp() * 0.7 + 0.18 * (t * 13.0 + i as f64 * 7.7).sin().abs() * (0.4 + 0.6 * x)).clamp(0.02, 1.0) as f32 }).collect()
}
