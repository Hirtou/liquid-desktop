//! Журнал рядом с программой: liquid.log. Без личного: ни ключей, ни адресов с параметрами.
use std::io::Write;
use std::sync::Mutex;
static LAST: Mutex<(String, u32)> = Mutex::new((String::new(), 0));
fn island() -> bool { std::env::args().any(|a| a == "--island") }
pub fn path() -> std::path::PathBuf { std::env::current_exe().unwrap_or_default().with_file_name(if island() { "island.log" } else { "liquid.log" }) }
pub fn line(s: &str) {
    eprintln!("{s}");
    if std::env::args().any(|a| a == "--shot" || a == "--shapes" || a == "--island-shot" || a == "--panes" || a == "--bench") { return; }
    let Ok(mut l) = LAST.lock() else { return };
    if l.0 == s { l.1 += 1; if l.1 > 3 { return; } } else { *l = (s.into(), 0); } // одно и то же подряд — не копим
    let p = path();
    if std::fs::metadata(&p).is_ok_and(|m| m.len() > 1 << 20) { let _ = std::fs::rename(&p, p.with_extension("old.log")); }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let n = crate::widgets::now();
        let _ = writeln!(f, "{:04}-{:02}-{:02} {:02}:{:02}:{:02}  {s}", n.year, n.month, n.day, n.h, n.m, n.s);
    }
}
/// Паника — в журнал, с местом.
pub fn hook() { std::panic::set_hook(Box::new(|i| line(&format!("сбой: {i}")))); }
