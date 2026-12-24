//! «Сообщить об ошибке», «Поддержать автора». В отчёте нет имени, почты, ключей и содержимого виджетов.
use crate::{app::App, config::Store, island_link, log, sys, update, win};
use serde_json::{Map, Value};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const REPO: &str = "https://github.com/Hirtou/liquid-desktop";
pub fn support() { win::open("https://boosty.to/liquiddesktop"); }
pub fn telegram() { win::open("https://t.me/Liquid_Desktop"); }

fn windows() -> String {
    let k = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    format!("Windows 10.0.{}", sys::reg_text(windows::Win32::System::Registry::HKEY_LOCAL_MACHINE, k, "CurrentBuildNumber").unwrap_or_default())
}
fn version(st: &Store) -> String { format!("{} (Rust), {}", env!("CARGO_PKG_VERSION"), update::local(st).map(|b| format!("build {b}")).unwrap_or("from source".into())) }
/// Замена без учёта регистра; edge — только целым словом.
fn replace(text: &str, what: &str, with: &str, edge: bool) -> String {
    let low = |c: char| c.to_lowercase().next().unwrap_or(c);
    let (t, w): (Vec<char>, Vec<char>) = (text.chars().collect(), what.chars().map(low).collect());
    if w.is_empty() { return text.into(); }
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    let (mut out, mut i) = (String::with_capacity(text.len()), 0);
    while i < t.len() {
        if i + w.len() <= t.len() && (0..w.len()).all(|n| low(t[i + n]) == w[n]) && !(edge && ((i > 0 && word(t.get(i - 1))) || word(t.get(i + w.len())))) { out.push_str(with); i += w.len(); } else { out.push(t[i]); i += 1; }
    }
    out
}
fn emails(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let ok = |c: char| c.is_alphanumeric() || "_.-".contains(c);
    let (mut cut, mut i): (Vec<(usize, usize)>, usize) = (vec![], 0);
    while i < c.len() {
        if c[i] == '@' {
            let (mut a, mut b) = (i, i + 1);
            while a > 0 && (ok(c[a - 1]) || c[a - 1] == '+') { a -= 1; }
            while b < c.len() && ok(c[b]) { b += 1; }
            if a < i && c[i + 1..b].contains(&'.') { cut.push((a, b)); i = b; continue; }
        }
        i += 1;
    }
    let (mut out, mut at) = (String::new(), 0);
    for (a, b) in cut { out.extend(&c[at..a.max(at)]); out.push_str("<email>"); at = b; }
    out.extend(&c[at..]);
    out
}
fn clean(s: &str) -> String {
    let mut s = s.to_string();
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let home = env("USERPROFILE");
    if home.len() > 3 { s = replace(&s, &home, "~", false); s = replace(&s, &home.replace('\\', "/"), "~", false); s = replace(&s, &home.replace('\\', "\\\\"), "~", false); }
    for (k, to) in [("USERNAME", "<user>"), ("COMPUTERNAME", "<pc>"), ("USERDOMAIN", "<pc>")] { let v = env(k); if v.chars().count() >= 3 { s = replace(&s, &v, to, true); } }
    emails(&s)
}
fn tail(p: &Path, n: u64) -> Option<String> {
    let mut f = std::fs::File::open(p).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(n))).ok()?;
    let mut b = vec![];
    f.read_to_end(&mut b).ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}
fn logs(st: &Store) -> Vec<(&'static str, PathBuf)> {
    let mut v = vec![("widgets", log::of("widgets"))];
    if let Some(f) = island_link::folder(st) { v.push(("island-python", f.join("island.log"))); }
    v.push(("island", log::of("island")));
    v
}
fn last_error(p: &Path, limit: usize) -> String {
    let Some(t) = tail(p, 65536) else { return String::new() };
    let l: Vec<&str> = t.lines().collect();
    let Some(n) = l.iter().rposition(|l| ["сбой:", "упала", "[падение]", "[ошибка]", "Traceback", "Fatal Python error"].iter().any(|m| l.contains(m))) else { return String::new() };
    let mut end = n + 1;
    while end < l.len() && end < n + 40 && !l[end].starts_with("20") && !l[end].starts_with("=== ") { end += 1; }
    let s = clean(&l[n..end].join("\n"));
    let c: Vec<char> = s.trim().chars().collect();
    c[c.len().saturating_sub(limit)..].iter().collect()
}
fn issue(st: &Store, limit: usize) -> String {
    let on: Vec<&str> = st.data.iter().filter(|(_, v)| v["visible"] == true).map(|(k, _)| k.as_str()).collect();
    let mut b = format!("**What happened?**\n\n\n**Steps to reproduce**\n1. \n\n---\nLiquid Desktop {} · {} · language {}\nWidgets on screen: {}\n", version(st), windows(), st.lang(), if on.is_empty() { "none".into() } else { on.join(", ") });
    for (n, p) in logs(st) { let e = last_error(&p, limit); if !e.is_empty() { b += &format!("\n<details><summary>Last error ({n}.txt)</summary>\n\n```\n{e}\n```\n</details>\n"); } }
    let u = format!("{REPO}/issues/new?{}", crate::net::query(&[("title", "Bug: "), ("labels", "bug"), ("body", &b)]));
    if u.len() > 7500 && limit > 200 { issue(st, limit / 2) } else { u }
}
pub fn github(app: &mut App) { win::open(&issue(&app.st, 1800)); }

/// Версия программы, Windows, процессор, видеокарта, экраны: шапка журнала и отчёта.
pub fn system(st: &Store) -> String {
    use windows::Win32::{Graphics::Gdi::*, System::Registry::HKEY_LOCAL_MACHINE, System::SystemInformation::*};
    let mut v = vec![format!("Liquid Desktop {}", version(st)), windows()];
    if let Some(c) = sys::reg_text(HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString") { v.push(format!("CPU: {}", c.trim())); }
    v.push(format!("logical CPUs: {}", std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0)));
    let mut g: Vec<String> = vec![];
    for i in 0.. {
        let mut d = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !unsafe { EnumDisplayDevicesW(None, i, &mut d, 0) }.as_bool() { break; }
        let s = String::from_utf16_lossy(&d.DeviceString).trim_end_matches('\0').to_string();
        if !g.contains(&s) { g.push(s); }
    }
    v.push(format!("GPU: {}", g.join("; ")));
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() { v.push(format!("RAM: {:.1} GB", m.ullTotalPhys as f64 / (1u64 << 30) as f64)); }
    for (n, m) in win::monitors().iter().enumerate() { v.push(format!("screen #{n}: {}x{} @{},{} scale {}", m.all.right - m.all.left, m.all.bottom - m.all.top, m.all.left, m.all.top, m.scale)); }
    clean(&v.join("\n")) + "\n"
}
/// Как настроена оболочка Windows: от этого зависит, увидит ли человек виджеты.
pub fn shell() -> String {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let on = |v: Option<u32>| match v { Some(0) => "выкл", Some(_) => "вкл", None => "?" };
    let dwm = unsafe { windows::Win32::Graphics::Dwm::DwmIsCompositionEnabled() }.map(|b| b.as_bool() as u32).ok();
    let wall = sys::reg_num(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers", "BackgroundType").map(|n| match n { 0 => "картинка", 1 => "цвет", 2 => "слайд-шоу", 3 => "Windows: интересное", _ => "другое" }).unwrap_or("?");
    let icons = sys::reg_num(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "HideIcons").map(|n| (n == 0) as u32).or(Some(1));
    format!("оболочка: композиция {}, прозрачность {}, обои — {wall}, ярлыки {}, удалённый рабочий стол {}", on(dwm), on(sys::reg_num(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency")), on(icons), on(Some(unsafe { GetSystemMetrics(SM_REMOTESESSION) } as u32)))
}
/// Архив без сжатия: заголовки да содержимое.
fn pack(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    fn crc(b: &[u8]) -> u32 { let mut c = !0u32; for x in b { c ^= *x as u32; for _ in 0..8 { c = if c & 1 > 0 { c >> 1 ^ 0xedb88320 } else { c >> 1 }; } } !c }
    let n = crate::widgets::now();
    let (time, date) = ((n.h as u16) << 11 | (n.m as u16) << 5 | n.s as u16 / 2, (n.year as u16 - 1980) << 9 | (n.month as u16) << 5 | n.day as u16);
    let (mut out, mut dir) = (vec![], vec![]);
    for (name, b) in files {
        let mut h = vec![];
        for x in [20u16, 0x800, 0, time, date] { h.extend(x.to_le_bytes()); }
        for x in [crc(b), b.len() as u32, b.len() as u32] { h.extend(x.to_le_bytes()); }
        h.extend((name.len() as u16).to_le_bytes());
        h.extend([0, 0]);
        let at = out.len() as u32;
        out.extend(b"PK\x03\x04"); out.extend(&h); out.extend(name.as_bytes()); out.extend(b);
        dir.extend(b"PK\x01\x02\x14\0"); dir.extend(&h); dir.extend([0u8; 10]); dir.extend(at.to_le_bytes()); dir.extend(name.as_bytes());
    }
    let (at, len, n) = (out.len() as u32, dir.len() as u32, files.len() as u16);
    out.extend(dir);
    out.extend(b"PK\x05\x06\0\0\0\0"); out.extend(n.to_le_bytes()); out.extend(n.to_le_bytes()); out.extend(len.to_le_bytes()); out.extend(at.to_le_bytes()); out.extend([0, 0]);
    out
}
/// Настройки без личного: у виджетов — только место и вид.
fn settings(st: &Store) -> Value {
    let mut m = Map::new();
    for (k, v) in &st.data {
        let Some(o) = v.as_object() else { continue };
        if k == "app" { m.insert(k.clone(), v.clone()); continue; }
        let p: Map<String, Value> = o.iter().filter(|(k, _)| ["visible", "x", "y", "theme", "shape", "scale", "on_top"].contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
        if !p.is_empty() { m.insert(k.clone(), Value::Object(p)); }
    }
    Value::Object(m)
}
pub fn files(app: &App) -> Vec<(String, Vec<u8>)> {
    let mut v = vec![("system.txt".to_string(), system(&app.st).into_bytes())];
    for (n, p) in logs(&app.st) { for (s, p) in [("", p.clone()), ("-old", if n == "island-python" { p.with_extension("old.log") } else { log::old(&p) })] { if let Some(t) = tail(&p, 1 << 20).filter(|t| !t.is_empty()) { v.push((format!("{n}{s}.txt"), clean(&t).into_bytes())); } } }
    v.push(("widgets-settings.json".into(), clean(&serde_json::to_string_pretty(&settings(&app.st)).unwrap_or_default()).into_bytes()));
    let i: Map<String, Value> = island_link::read(&app.st).into_iter().filter(|(k, v)| v.is_boolean() || v.is_number() || ["look", "lang", "hotkey"].contains(&k.as_str())).collect();
    if !i.is_empty() { v.push(("island-settings.json".into(), serde_json::to_string_pretty(&i).unwrap_or_default().into_bytes())); }
    v
}
pub fn zip(app: &mut App) {
    let n = crate::widgets::now();
    let name = format!("LiquidDesktop-report-{:04}{:02}{:02}-{:02}{:02}{:02}.zip", n.year, n.month, n.day, n.h, n.m, n.s);
    let desk = sys::reg_text(windows::Win32::System::Registry::HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders", "Desktop").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(sys::expand("%USERPROFILE%")));
    let p = desk.join(&name);
    if let Err(e) = std::fs::write(&p, pack(&files(app))) { win::notify(app.hub, &app.st.tr("Не удалось собрать отчёт"), &e.to_string()); github(app); return; }
    win::launch("explorer.exe", &format!("/select,\"{}\"", p.display()));
    telegram();
    win::notify(app.hub, &app.st.tr("Отчёт об ошибке готов"), &app.st.trf("Файл {} на рабочем столе. Отправь его в комментарии Telegram-канала и напиши, что случилось.", &[&name]));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cleans() {
        assert_eq!(emails("от a.b+c@mail.ru, и @ник"), "от <email>, и @ник");
        assert_eq!(replace(r"C:\Users\Ivan\x Ivanych", "ivan", "<user>", true), r"C:\Users\<user>\x Ivanych");
        std::fs::write(std::env::temp_dir().join("liquid_pack_test.zip"), pack(&[("system.txt".into(), b"hello".to_vec()), ("b.log".into(), "привет".as_bytes().to_vec())])).unwrap();
    }
}
