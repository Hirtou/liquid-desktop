//! Liquid Desktop на Rust. Без параметров — виджеты на рабочем столе.
//! --shot папка — нарисовать виджеты в файлы, окон не показывать; --bench секунд — замер нагрузки, тоже без окон.
#![windows_subsystem = "windows"]
mod ask;
mod audio;
mod battery;
mod bg;
mod comet;
mod config;
mod crash;
mod diag;
mod spotify;
mod spectrum;
mod media;
mod crypt;
mod card;
mod edit;
#[cfg(feature = "film")]
mod film;
mod gpu;
mod icons;
mod log;
mod lrc;
mod net;
mod paint;
mod pic;
mod skins;
mod widgets;
mod wx;
mod sprite;
mod time;
mod win;
mod app;
mod agents;
mod autostart;
mod catalog;
mod jelly;
mod kit;
mod page_island;
mod page_keys;
mod page_mods;
mod page_themes;
mod page_weather;
mod theme_editor;
mod ipc;
mod island;
mod island_link;
mod pane;
mod report;
mod shellicon;
mod snow;
mod sound;
mod sys;
mod ui;
mod update;

use app::*;
use gpu::*;
use skins::*;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static APP: AtomicPtr<App> = AtomicPtr::new(std::ptr::null_mut());
static BUSY: AtomicBool = AtomicBool::new(false);
/// Один проход программы. Его же зовёт таймер, пока Windows крутит свой цикл (открыто меню, окно тянут за край).
fn pump() {
    let a = APP.load(Relaxed);
    if a.is_null() || BUSY.swap(true, Relaxed) { return; }
    unsafe { (*a).turn() }
    BUSY.store(false, Relaxed);
}
fn run(app: *mut App) {
    APP.store(app, Relaxed);
    win::PUMP.store(pump as fn() as usize, Relaxed);
    loop {
        unsafe {
            let wait = (*app).wait();
            if wait > 0 { MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE); }
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT { return; }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            pump();
            // меню открываем, когда программа ничем не занята: виджеты под ним продолжают жить
            let menu = (*app).menu.take();
            if let Some((h, v, f)) = menu { (*app).menu_open = true; let id = win::menu(h, &v); (*app).menu_open = false; if id > 0 { f(&mut *app, id); (*app).commands(); } }
            if (*app).quit { return; }
        }
    }
}

fn cpu() -> f64 {
    let (mut a, mut b, mut k, mut u) = Default::default();
    unsafe { let _ = GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u); }
    let f = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7;
    f(k) + f(u)
}

/// Снимки разделов каталога без показа окна: --panes ПАПКА [раздел…].
fn panes(app: &mut App, dir: &str) -> windows::core::Result<()> {
    app.st.read_only = true;
    for w in widgets::all() { if app.st.flag(w.key(), "visible", false) { app.add(w, false)?; } else { app.hidden.push(w); } }
    #[cfg(feature = "film")]
    if std::env::var_os("FILM_UPD").is_some() { app.upd.demo(); }
    #[cfg(feature = "film")]
    if let Some(k) = std::env::var("FILM_SCALE").ok().and_then(|s| s.parse().ok()) { for m in &mut app.mons { m.scale = k; } }
    let (dark, names): (Vec<String>, Vec<String>) = std::env::args().skip_while(|a| a != "--panes").skip(2).partition(|a| a == "light");
    if !dark.is_empty() { app.st.set("app", "theme", "light".into()); app.look = Look::read(&app.st); }
    for n in names {
        let (sec, sub) = n.split_once(':').unwrap_or((&n, ""));
        if !sub.is_empty() { match sec { "widgets" => app.st.set("app", "catalog_pick", sub.into()), "settings" => app.st.set("app", "settings_pick", sub.parse::<i64>().unwrap_or(0).into()), "skin" => app.st.set("app", "skin", sub.into()), _ => {} } app.look = Look::read(&app.st); }
        let (body, size) = if sec == "set" { catalog::set_body(app, sub) } else { catalog::body(app, if sec == "skin" { "themes" } else { sec }) };
        let mut p = pane::Pane::new(app, body, pane::Kind::Window, size, size, None)?;
        let t = Instant::now();
        while t.elapsed().as_millis() < 1600 { p.paint(app); std::thread::sleep(Duration::from_millis(60)); for w in app.wins.iter_mut() { w.w.woke(&mut app.st); } for w in &mut app.hidden { w.woke(&mut app.st); } }
        if let Some((w, h, px)) = p.pixels(app) {
            let mut out = format!("P6 {w} {h} 255\n").into_bytes();
            for c in px.chunks_exact(4) { out.extend([c[2], c[1], c[0]]); }
            std::fs::write(format!("{dir}/{}.ppm", n.replace(':', "_")), out).unwrap();
        }
        // для ролика: ползунок «Сила снегопада» по шагам и щелчок «Сугробы на виджетах»
        #[cfg(feature = "film")]
        if std::env::var_os("FILM_POW").is_some() {
            let save = |p: &mut pane::Pane, app: &mut App, n: String| if let Some((w, h, px)) = p.pixels(app) { let mut out = format!("P6 {w} {h} 255\n").into_bytes(); for c in px.chunks_exact(4) { out.extend([c[2], c[1], c[0]]); } std::fs::write(format!("{dir}/{n}.ppm"), out).unwrap(); };
            for k in (20..=300).step_by(4) { app.st.set("app", "snow_power", (k as i64).into()); for _ in 0..3 { p.paint(app); } save(&mut p, app, format!("pow_{k:03}")); }
            for (on, name) in [(false, "off"), (true, "on")] {
                app.st.set("app", "snow_caps", on.into());
                let t = Instant::now();
                for i in 0..16 { p.paint(app); save(&mut p, app, format!("{name}_{i:02}")); while t.elapsed().as_millis() < (i + 1) * 25 { std::thread::sleep(Duration::from_millis(1)); } }
                for _ in 0..8 { p.paint(app); std::thread::sleep(Duration::from_millis(30)); }
                save(&mut p, app, format!("{name}_99"));
            }
        }
        println!("{n}: {:.1} мс на кадр", { let t = Instant::now(); for _ in 0..20 { p.paint(app); } t.elapsed().as_secs_f64() * 50.0 });
        p.close(app);
    }
    Ok(())
}
/// Снег без окон: --snow ПАПКА — взмах вверх под верхний виджет, бросок вбок и сдув снизу экрана; сколько снега где — в вывод.
fn snowy(app: &mut App, dir: &str) -> windows::core::Result<()> {
    app.st.read_only = true;
    for w in widgets::all() { if app.st.flag(w.key(), "visible", false) { app.add(w, false)?; } }
    let mut sky = snow::Sky::default();
    let (x0, y0) = (app.mons.iter().map(|m| m.all.left).min().unwrap_or(0), app.mons.iter().map(|m| m.all.top).min().unwrap_or(0));
    let at = |app: &App, k: &str| app.wins.iter().position(|w| w.w.key() == k).map(|i| { let c = app.wins[i].card(); [(c.left - x0) as f32, (c.top - y0) as f32, (c.right - x0) as f32, (c.bottom - y0) as f32] }).unwrap_or([400.0, 400.0, 740.0, 570.0]);
    let (up, side, low) = (at(app, "ping"), at(app, "clipboard"), (app.mons[0].work.bottom - y0) as f32);
    println!("взмах вверх: {up:?}, бросок: {side:?}");
    // имя, сколько прожить, что делает мышь
    for (n, secs, how) in [("0_rest", 20.0, 0), ("0_top", 0.4, 6), ("0_top_b", 0.1, 0), ("0_side", 0.4, 7), ("0_side_b", 0.1, 0), ("1_up", 0.10, 1), ("1_up_b", 0.10, 0), ("1_up_c", 0.3, 0), ("1_up_d", 3.0, 0), ("2_throw", 0.16, 2), ("2_throw_b", 0.15, 0), ("2_throw_c", 0.4, 0), ("2_throw_d", 4.0, 0), ("3_later", 25.0, 0), ("4_ground", 0.5, 3), ("4_ground_b", 0.35, 0), ("5_bar", 0.5, 4), ("6_nofall", 3.0, 5)] {
        let t = Instant::now();
        let (w, h, px, front) = sky.film(app, secs, snow::Parts { fall: how != 5, caps: true, ground: true, power: app.snow_power() / 100.0 }, how == 4, |t| match how {
            1 => Some(((up[0] + up[2]) / 2.0 + 60.0 * t, up[1] + 60.0 - 1000.0 * t)),
            6 => Some(((up[0] + up[2]) / 2.0, up[1] - 24.0 - 1500.0 * (0.2 - t).max(0.0))),
            7 => Some((up[0] - 10.0 - 1500.0 * (0.2 - t).max(0.0), up[1] - 3.0)),
            2 => Some((side[0] + 10.0 + 2000.0 * t, side[1] - 2.0 - 500.0 * t)),
            3 => Some((300.0 + 1100.0 * t, low - 8.0 - 260.0 * t)), _ => None })?;
        let (caps, air, floor) = sky.mass(&app.wins);
        let of = |k: &str| app.wins.iter().position(|w| w.w.key() == k).map(|i| caps[i] as i32).unwrap_or(-1);
        println!("{n:11} видно в воздухе {:.0} точек²", front.chunks_exact(4).map(|c| c[3] as f32 / 255.0).sum::<f32>());
        println!("{n:11} отстаёт на {:.2} точки, перерисовок {} | {:.2} мс/такт | пинг {} буфер {} спектр {} | все виджеты {:.0} воздух {air:.0} низ {floor:.0} | вместе {:.0}", std::mem::take(&mut sky.lag), std::mem::take(&mut sky.redraws), t.elapsed().as_secs_f64() * 1000.0 / (secs * 60.0) as f64, of("ping"), of("clipboard"), of("visualizer"), caps.iter().sum::<f32>(), caps.iter().sum::<f32>() + air + floor);
        let mut bg: Vec<[f32; 3]> = (0..w * h).map(|i| { let y = (i / w) as f32 / h as f32; [40.0 + 60.0 * y, 62.0 + 70.0 * y, 105.0 + 60.0 * y] }).collect();
        let mut lay = |px: &[u8], pw: u32, at: (i32, i32)| for (i, c) in px.chunks_exact(4).enumerate() {
            if c[3] == 0 { continue; }
            let (x, y) = (i as i32 % pw as i32 + at.0, i as i32 / pw as i32 + at.1);
            if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { continue; }
            let b = &mut bg[(y as u32 * w + x as u32) as usize];
            for k in 0..3 { b[k] = c[2 - k] as f32 + b[k] * (1.0 - c[3] as f32 / 255.0); }
        };
        lay(&px, w, (0, 0));
        for v in &mut app.wins {
            v.draw(&app.g, &app.st, &app.look);
            let r = v.card();
            let glass: Vec<u8> = [70, 45, 35, 170].repeat(((r.right - r.left) * (r.bottom - r.top)) as usize);
            lay(&glass, (r.right - r.left) as u32, (r.left - x0, r.top - y0));
            lay(&app.g.read(&v.s.content)?, v.s.content.w, (v.pos.0 - x0, v.pos.1 - y0));
        }
        lay(&front, w, (0, 0));
        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
        for b in bg { out.extend(b.map(|v| v.min(255.0) as u8)); }
        std::fs::write(format!("{dir}/{n}.ppm"), out).unwrap();
    }
    Ok(())
}
/// Все виджеты во всех видах, без стекла, на ровном фоне: --shapes ПАПКА [ключи…] — для сверки с версией на Python.
fn shapes(app: &mut App, dir: &str) -> windows::core::Result<()> {
    app.st.read_only = true;
    let mut want: Vec<String> = std::env::args().skip_while(|a| a != "--shapes").skip(2).collect();
    let light = want.iter().any(|a| a == "light");
    if let Some(s) = want.iter().find_map(|a| a.strip_prefix("skin:")) { app.set_skin(s); }
    want.retain(|a| a != "light" && !a.starts_with("skin:"));
    let bg = if light { [200u32, 208, 222] } else { [90, 105, 135] };
    let mut v: Vec<(Box<dyn widgets::Widget>, &'static str)> = vec![];
    for w in widgets::all() {
        if !want.is_empty() && !want.iter().any(|k| k == w.key()) { continue; }
        let (k, n) = (w.key(), w.shapes());
        if n.is_empty() { v.push((w, "")); } else { for s in n { v.push((widgets::all().into_iter().find(|x| x.key() == k).unwrap(), s.0)); } }
    }
    let k = 1.0;
    let draw = |app: &mut App, w: &mut Box<dyn widgets::Widget>, s: &str| -> windows::core::Result<(u32, u32, Vec<u8>)> {
        if !s.is_empty() { app.st.set(w.key(), "shape", s.into()); }
        let z = w.size(&app.st);
        let sf = app.g.surface(None, (z.0 * k) as u32, (z.1 * k) as u32)?;
        let (d, f) = (app.g.d2.clone(), app.g.d2f.clone());
        app.g.start(&d, &sf);
        w.paint(&paint::Paint::new(&d, &f, !light, &app.look, z, 0.0, k), &app.st);
        app.g.finish(&d, &sf)?;
        Ok((sf.content.w, sf.content.h, app.g.read(&sf.content)?))
    };
    for (w, _) in &mut v { w.seen(true); }
    for _ in 0..10 { for (w, s) in &mut v { let _ = draw(app, w, s)?; w.tick(&mut app.st); w.woke(&mut app.st); } std::thread::sleep(Duration::from_millis(500)); }
    for (w, s) in &mut v {
        let (a, b, px) = draw(app, w, s)?;
        let mut out = format!("P6 {a} {b} 255\n").into_bytes();
        for c in px.chunks_exact(4) { let q = 255 - c[3] as u32; out.extend([(2, bg[0]), (1, bg[1]), (0, bg[2])].map(|(i, b)| (c[i] as u32 + b * q / 255).min(255) as u8)); }
        std::fs::write(format!("{dir}/{}_{s}.ppm", w.key()), out).unwrap();
    }
    Ok(())
}
/// Проверка без окон: --shot и --bench.
fn offline(app: &mut App, shot: Option<String>, bench: Option<f64>) -> windows::core::Result<()> {
    app.st.read_only = true;
    for w in widgets::all() { app.add(w, false)?; }
    app.g.keep = shot.is_some();
    let t = Instant::now();
    while t.elapsed().as_secs() < 5 && app.g.frames == 0 { app.g.desktop(&app.mon_rects(), sigma(app.look.blur), false); std::thread::sleep(Duration::from_millis(10)); }
    app.g.keep = false;
    let o = app.g.origin();
    if let Some(dir) = shot {
        let t = Instant::now();
        for w in &mut app.wins { w.draw(&app.g, &app.st, &app.look); } // первый проход: виджеты просят значки и картинки
        while t.elapsed().as_secs() < 5 { for w in &mut app.wins { w.w.woke(&mut app.st); if Instant::now() >= w.due { w.w.tick(&mut app.st); w.due = Instant::now() + w.w.every(&app.st); } } std::thread::sleep(Duration::from_millis(50)); }
        let Some(full) = &app.g.full else { eprintln!("нет кадра стола"); return Ok(()) };
        let (bg, bw, bh) = (app.g.read(full)?, full.w as i32, full.h as i32);
        for id in std::iter::once(app.look.skin.id).chain(std::env::args().skip_while(|a| a != "--skins").skip(1).filter_map(|a| SKINS.iter().find(|s| s.id == a).map(|s| s.id))).collect::<Vec<_>>() {
            app.st.set("app", "skin", id.into());
            app.look = Look::read(&app.st);
            app.g.desktop(&app.mon_rects(), sigma(app.look.blur), true);
            for n in 0..2 { for w in &mut app.wins { App::judge(w, &app.g, &app.st, &app.look, true, o); } app.g.flush(); std::thread::sleep(Duration::from_millis(60 * (1 - n))); }
            for w in &mut app.wins {
                w.draw(&app.g, &app.st, &app.look);
                let t = app.g.tex(w.s.content.w, w.s.content.h)?;
                app.g.render_to(&w.s, &mut w.params(&app.look, o), &w.mon, &t);
                let px = app.g.read(&t)?;
                let mut out = format!("P6 {} {} 255\n", t.w, t.h).into_bytes();
                for (n, c) in px.chunks_exact(4).enumerate() {
                    let (x, y) = (n as i32 % t.w as i32 + w.pos.0 - o.0, n as i32 / t.w as i32 + w.pos.1 - o.1);
                    let b = ((y.clamp(0, bh - 1) * bw + x.clamp(0, bw - 1)) * 4) as usize;
                    out.extend([2, 1, 0].map(|i| (c[i] as u32 + bg[b + i] as u32 * (255 - c[3] as u32) / 255).min(255) as u8));
                }
                std::fs::write(format!("{dir}/{id}_{}.ppm", w.w.key()), out).unwrap();
                let mut wall = format!("P6 {} {} 255\n", t.w, t.h).into_bytes(); // что под виджетом — сверять цвета
                for n in 0..(t.w * t.h) as i32 {
                    let (x, y) = (n % t.w as i32 + w.pos.0 - o.0, n / t.w as i32 + w.pos.1 - o.1);
                    let b = ((y.clamp(0, bh - 1) * bw + x.clamp(0, bw - 1)) * 4) as usize;
                    wall.extend([bg[b + 2], bg[b + 1], bg[b]]);
                }
                std::fs::write(format!("{dir}/wall_{}.ppm", w.w.key()), wall).unwrap();
            }
        }
    }
    if let Some(sec) = bench {
        let n = 16; // столько виджетов у пользователя
        let tex: Vec<Tex> = app.wins.iter().map(|w| app.g.tex(w.s.content.w, w.s.content.h)).collect::<Result<_, _>>()?;
        for w in &mut app.wins { w.draw(&app.g, &app.st, &app.look); }
        let (t, c, f0, mut n_f, mut draws) = (Instant::now(), cpu(), app.g.frames, 0, 0);
        let mut due = Instant::now();
        while t.elapsed().as_secs_f64() < sec {
            for w in &mut app.wins {
                if Instant::now() >= w.due { if w.w.tick(&mut app.st) { w.draw(&app.g, &app.st, &app.look); draws += 1; } w.due = Instant::now() + w.w.every(&app.st).max(Duration::from_millis(15)); }
            }
            app.g.desktop(&app.mon_rects(), sigma(app.look.blur), true); // худший случай: фон меняется каждый кадр
            for i in 0..n { let w = &app.wins[i % app.wins.len()]; app.g.render_to(&w.s, &mut w.params(&app.look, o), &w.mon, &tex[i % app.wins.len()]); }
            app.g.flush();
            n_f += 1;
            due += Duration::from_secs_f64(1.0 / 30.0);
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
        }
        let e = t.elapsed().as_secs_f64();
        let s = format!("{n} виджетов, {:.1} тактов/с, кадров стола {:.1}/с, перерисовок подписей {:.1}/с, процессор {:.1}% ядра\n", n_f as f64 / e, (app.g.frames - f0) as f64 / e, draws as f64 / e, (cpu() - c) / e * 100.0);
        eprint!("{s}");
    }
    Ok(())
}

/// Не запустилось — причина в журнале: своего окна с ошибкой у программы нет.
fn main() {
    if let Err(e) = go() {
        log::start(&report::system(&config::Store::load()));
        log::line(&format!("программа НЕ ЗАПУСТИЛАСЬ: {e}"));
        std::process::exit(1);
    }
    // Всё уже сохранено. Обычный выход освобождал бы картинки, когда Direct3D уже выгружен, — сбой 0x87a на закрытии
    use std::io::Write;
    let _ = (std::io::stdout().flush(), std::io::stderr().flush());
    unsafe { let _ = TerminateProcess(GetCurrentProcess(), 0); }
}
fn go() -> windows::core::Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        log::hook();
        crash::hook();
        #[cfg(not(feature = "public"))]
        crash::test();
        let arg = |n: &str| std::env::args().skip_while(|a| a != n).nth(1);
        let (shot, bench) = (arg("--shot"), arg("--bench").and_then(|v| v.parse().ok()));
        if let Some(a) = arg("--hook") { let e: Vec<String> = std::env::args().collect(); agents::hook(&a, e.last().map(|s| s.as_str()).unwrap_or("")); return Ok(()); }
        if std::env::args().any(|a| a == "--island" || a == "--island-shot") { return island::main(); }
        if std::env::args().any(|a| a == "--cleanup") { agents::cleanup(); widgets::folder::release_all(&mut config::Store::load()); return Ok(()); } // зовёт деинсталлятор
        let mut app = App::new()?;
        #[cfg(feature = "film")]
        if let Some(p) = arg("--film") { return film::run(&mut app, &p); }
        if let Some(d) = arg("--panes") { return panes(&mut app, &d); }
        if let Some(d) = arg("--snow") { return snowy(&mut app, &d); }
        if let Some(d) = arg("--shapes") { return shapes(&mut app, &d); }
        if shot.is_some() || bench.is_some() { return offline(&mut app, shot, bench); }
        let _one = CreateMutexW(None, false, windows::core::w!("LiquidDesktopRust"))?;
        let (quiet, section) = (std::env::args().any(|a| a == "--tray"), arg("--section"));
        if GetLastError() == ERROR_ALREADY_EXISTS { // уже запущена: попросить её открыть окно
            if !quiet { let _ = AllowSetForegroundWindow(u32::MAX); ipc::send(ipc::WIDGETS, &section.map(|s| format!("section {s}")).unwrap_or("show".into())); }
            return Ok(());
        }
        log::start(&report::system(&app.st));
        log::line(&format!("рисую на: {}", app.g.about()));
        log::line(&report::shell());
        win::dark_menus();
        app.hub = win::create("Liquid Desktop", 0, 0, 0, 0)?;
        bg::HUB.store(app.hub.0 as isize, std::sync::atomic::Ordering::Relaxed);
        win::tray(app.hub, true);
        let _ = AddClipboardFormatListener(app.hub);
        let mut v = widgets::all();
        for base in widgets::COPYABLE { for n in app.copies(base) { v.extend(widgets::copy(base, n)); } }
        let off: Vec<&str> = v.iter().map(|w| w.key()).filter(|k| app.st.flag(k, "visible", widgets::base_of(k) != *k) && !page_mods::enabled(&app.st, k)).collect();
        log::line(&format!("включены: {}", { let on: Vec<&str> = v.iter().map(|w| w.key()).filter(|k| app.st.flag(k, "visible", widgets::base_of(k) != *k) && !off.contains(k)).collect(); if on.is_empty() { "ни одного".into() } else { on.join(", ") } }));
        if !off.is_empty() { log::line(&format!("включены, но их мод выключен: {}", off.join(", "))); }
        for w in v { if app.st.flag(w.key(), "visible", widgets::base_of(w.key()) != w.key()) && page_mods::enabled(&app.st, w.key()) { app.show(w); } else { app.hidden.push(w); } }
        crash::step("запуск", "");
        ipc::listen(ipc::WIDGETS);
        autostart::adopt();
        agents::adopt();
        if !quiet { catalog::open(&mut app, section.as_deref()); } // как обычная программа: запустили сами — открыть окно
        run(&mut app);
        for w in &mut app.wins { w.w.leave(&mut app.st); }
        log::line("выход");
        win::tray(app.hub, false);
    }
    Ok(())
}
