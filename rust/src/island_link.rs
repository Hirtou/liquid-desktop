//! Остров — отдельная программа: сообщить ей о новой теме, включить, выключить, следить, что она запущена.
use crate::{app::App, autostart, config::Store, ipc};
use serde_json::{Map, Value};
use std::cell::Cell;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const PIPE: &str = "DynamicIsland-Fluid";
const RUN: &str = "DynamicIsland";
/// Папка острова рядом с папкой виджетов.
pub fn folder(st: &Store) -> Option<PathBuf> { let p = st.root.parent()?; ["остров", "dynamic-island"].iter().map(|n| p.join(n)).find(|p| p.is_dir()) }
pub fn read(st: &Store) -> Map<String, Value> { folder(st).and_then(|f| std::fs::read_to_string(f.join("config.json")).ok()).and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok()).unwrap_or_default() }
/// Поменять одну настройку острова; Null — убрать. Остров подхватывает файл сам.
pub fn put(st: &Store, key: &str, v: Value) {
    if st.read_only { return; }
    let Some(f) = folder(st) else { return };
    let mut m = read(st);
    if v.is_null() { m.shift_remove(key); } else { m.insert(key.into(), v); }
    let (p, tmp) = (f.join("config.json"), f.join("config.json.widgets.tmp"));
    if std::fs::write(&tmp, serde_json::to_string_pretty(&m).unwrap_or_default()).is_err() { return; }
    for i in 0..8 { if std::fs::rename(&tmp, &p).is_ok() { return; } std::thread::sleep(Duration::from_millis(30 * (i + 1))); }
}
pub fn running() -> bool { ipc::alive(PIPE) }
/// Работает или запустится сам.
pub fn program(st: &Store) -> bool { running() || (autostart::command(RUN).is_some() && folder(st).is_some_and(|f| !f.join("stopped").exists())) }
/// Чем запускать: записанная команда; нет — остров на Rust, он в этой же программе.
fn launcher() -> Option<(String, String)> {
    let own = std::env::current_exe().ok()?;
    let cmd = autostart::command(RUN).unwrap_or_default();
    let c = cmd.trim();
    if let Some(r) = c.strip_prefix('"') { let (exe, rest) = r.split_once('"')?; return Some((exe.into(), rest.trim().into())); }
    own.is_file().then(|| (own.to_string_lossy().into_owned(), "--island".into()))
}
pub fn set_program(st: &Store, on: bool) {
    let Some(f) = folder(st) else { return };
    let stopped = f.join("stopped");
    if on {
        let _ = std::fs::remove_file(&stopped);
        let l = launcher().or_else(|| read(st).get("launch").and_then(|v| v.as_str()).and_then(|s| s.split_once('|')).map(|(a, b)| (a.to_string(), b.to_string())));
        if let Some((exe, args)) = l { autostart::write(RUN, Some(&format!("\"{exe}\" {args}").trim().to_string())); if !running() { crate::win::launch(&exe, &args); } }
    } else {
        if let Some((exe, args)) = launcher() { put(st, "launch", format!("{exe}|{args}").into()); } // чем запускать, когда включат обратно
        autostart::write(RUN, None);
        let _ = std::fs::write(&stopped, "");
        std::thread::spawn(|| ipc::send(PIPE, "quit"));
    }
    std::thread::spawn(move || autostart::quiet("schtasks", &["/Change", "/TN", RUN, if on { "/ENABLE" } else { "/DISABLE" }]));
}
/// Тема и стекло поменялись: остров берёт их из общих настроек.
pub fn style(st: &Store) {
    if st.read_only { return; }
    let a = st.section("app");
    let m: Map<String, Value> = ["skin", "custom_skin", "glow_sizes", "blur", "haze", "fill", "acrylic", "theme"].iter().filter_map(|k| Some((k.to_string(), a.get(k)?.clone()))).collect();
    std::thread::spawn(move || { ipc::send(PIPE, &format!("style {}", Value::Object(m))); });
}
thread_local! { static NEXT: Cell<Option<Instant>> = const { Cell::new(None) }; static MISS: Cell<u32> = const { Cell::new(0) }; }
/// Остров упал — поднять: две пропавшие проверки подряд, и только если его не выключали.
pub fn watch(app: &mut App) {
    let now = Instant::now();
    match NEXT.get() { None => { NEXT.set(Some(now + Duration::from_secs(15))); return; } Some(t) if now < t => return, _ => NEXT.set(Some(now + Duration::from_secs(30))) }
    if app.st.read_only || running() || autostart::command(RUN).is_none() || folder(&app.st).is_none_or(|f| f.join("stopped").exists()) { MISS.set(0); return; }
    MISS.set(MISS.get() + 1);
    if MISS.get() < 2 { return; }
    MISS.set(0);
    crate::log::line("остров не отвечает — запускаю");
    if let Some((exe, args)) = launcher() { crate::win::launch(&exe, &args); }
}
