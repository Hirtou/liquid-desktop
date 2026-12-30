//! Журналы: папка logs рядом с программой, widgets.txt и island.txt — открываются Блокнотом. Без личного: ни ключей, ни адресов с параметрами.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
static LAST: Mutex<(String, u32)> = Mutex::new((String::new(), 0));
const BIG: u64 = 1 << 20;
fn island() -> bool { std::env::args().any(|a| a == "--island") }
fn exe(name: &str) -> PathBuf { std::env::current_exe().unwrap_or_default().with_file_name(name) }
/// Папка logs рядом с программой; у сборки из исходников (target/release) — в главной папке проекта.
pub fn dir() -> PathBuf { home(&exe("")).join("logs") }
fn home(d: &Path) -> PathBuf {
    match d.ancestors().nth(2) { Some(r) if d.ends_with("target/release") && r.join("Cargo.toml").exists() => r.into(), _ => d.into() }
}
pub fn of(name: &str) -> PathBuf { dir().join(format!("{name}.txt")) }
/// Прошлый журнал: widgets.txt -> widgets-old.txt.
pub fn old(p: &Path) -> PathBuf { p.with_file_name(format!("{}-old.txt", p.file_stem().unwrap_or_default().to_string_lossy())) }
pub fn path() -> PathBuf { of(if island() { "island" } else { "widgets" }) }
fn silent() -> bool { std::env::args().any(|a| ["--shot", "--shapes", "--island-shot", "--panes", "--bench", "--film", "--snow"].contains(&a.as_str())) }
/// Дописать как есть. Новый файл начинается с метки UTF-8: без неё старый Блокнот показывает кракозябры.
fn add(p: &Path, text: &str) {
    if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
    if std::fs::metadata(p).is_ok_and(|m| m.len() > BIG) { let _ = std::fs::rename(p, old(p)); }
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) else { return };
    let new = f.metadata().is_ok_and(|m| m.len() == 0);
    let _ = f.write_all(format!("{}{}", if new { "\u{feff}" } else { "" }, text.replace("\r\n", "\n").replace('\n', "\r\n")).as_bytes());
}
fn stamp() -> String { let n = crate::widgets::now(); format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", n.year, n.month, n.day, n.h, n.m, n.s) }
pub fn line(s: &str) {
    eprintln!("{s}");
    if silent() { return; }
    let Ok(mut l) = LAST.lock() else { return };
    if l.0 == s { l.1 += 1; if l.1 > 3 { return; } } else { *l = (s.into(), 0); } // одно и то же подряд — не копим
    add(&path(), &format!("{}  {s}\n", stamp()));
}
/// Запуск: журнал прошлых версий (liquid.log, island.log) — в новую папку, затем версия программы и компьютер.
pub fn start(about: &str) {
    if silent() { return; }
    let (p, was) = (path(), exe(if island() { "island.log" } else { "liquid.log" }));
    if let Ok(b) = std::fs::read(&was) {
        add(&p, &String::from_utf8_lossy(&b));
        if p.exists() { let _ = std::fs::remove_file(&was); }
        let _ = std::fs::remove_file(was.with_extension("old.log"));
    }
    let cut = std::fs::read(&p).is_ok_and(|b| crate::crash::cut(&String::from_utf8_lossy(&b)));
    add(&p, &format!("\n=== {} · запуск: {} ===\n{}\n", stamp(), if island() { "остров" } else { "виджеты" }, about.trim_end()));
    if cut { crate::crash::past(); }
}
/// Паника — в журнал, с местом.
pub fn hook() { std::panic::set_hook(Box::new(|i| line(&format!("сбой: {i}")))); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn main_folder() {
        let r = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(home(&r.join("target/release")), r);
        assert_eq!(home(&r.join("target/public/release")), r.join("target/public/release"));
        assert_eq!(home(Path::new("C:/Programs/LiquidDesktop")), Path::new("C:/Programs/LiquidDesktop"));
    }
    #[test]
    fn folder() {
        let _ = std::fs::remove_dir_all(dir());
        std::fs::write(exe("liquid.log"), "2026-12-24 01:00:00  старая запись\n").unwrap();
        start(&crate::report::system(&crate::config::Store::load()));
        line("погода: проверка");
        let b = std::fs::read(of("widgets")).unwrap();
        let t = String::from_utf8(b).unwrap();
        eprintln!("{t}");
        assert!(t.starts_with("\u{feff}2026-12-24 01:00:00  старая запись\r\n"));
        assert_eq!(t.matches('\u{feff}').count(), 1);
        assert_eq!(t.matches('\n').count(), t.matches("\r\n").count());
        assert!(t.contains("запуск: виджеты ===") && t.contains("Liquid Desktop ") && t.contains("GPU: ") && t.contains("screen #0") && t.trim_end().ends_with("погода: проверка"));
        assert!(!exe("liquid.log").exists());
        std::fs::write(of("widgets"), vec![b'x'; BIG as usize + 1]).unwrap();
        line("после большого");
        assert!(old(&of("widgets")).ends_with("widgets-old.txt") && old(&of("widgets")).exists() && std::fs::metadata(of("widgets")).unwrap().len() < 200);
        std::fs::remove_dir_all(dir()).unwrap();
    }
}
