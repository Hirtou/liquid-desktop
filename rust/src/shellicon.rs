//! Значки программ, файлов, папок и ярлыков для виджета «Папка»: читает один фоновый поток, готовое — на диск.
use crate::{paint::{Img, Pic}, pic, sys};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::HKEY_CLASSES_ROOT;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Controls::IImageList;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const PX: u32 = 128;
#[derive(Default)]
struct One { img: Option<Rc<Img>>, fails: u32, again: Option<Instant>, busy: bool }
thread_local! { static HAVE: RefCell<HashMap<String, One>> = RefCell::default(); static JOBS: RefCell<Option<mpsc::Sender<String>>> = const { RefCell::new(None) }; }
static DONE: Mutex<Vec<(String, Option<Pic>)>> = Mutex::new(vec![]);
fn uptime() -> u64 { unsafe { GetTickCount64() / 1000 } }

/// Значок, если готов; иначе поставить в очередь.
pub fn get(path: &str) -> Option<Rc<Img>> {
    HAVE.with_borrow_mut(|m| {
        let e = m.entry(path.to_string()).or_default();
        let first = e.img.is_none() && e.fails == 0;
        if !e.busy && (first || e.again.is_some_and(|t| Instant::now() >= t)) {
            (e.busy, e.again) = (true, None);
            JOBS.with_borrow_mut(|j| { let _ = j.get_or_insert_with(worker).send(path.to_string()); });
        }
        e.img.clone()
    })
}
/// Пора ли спросить какой-то значок ещё раз.
pub fn stale(paths: &[String]) -> bool { HAVE.with_borrow(|m| paths.iter().any(|p| m.get(p).is_some_and(|e| !e.busy && e.again.is_some_and(|t| Instant::now() >= t)))) }
/// Забрать готовые. true — что-то пришло.
pub fn take() -> bool {
    let v = std::mem::take(&mut *DONE.lock().unwrap());
    if v.is_empty() { return false; }
    HAVE.with_borrow_mut(|m| for (path, p) in v {
        let e = m.entry(path.clone()).or_default();
        e.busy = false;
        match p {
            // сразу после включения ПК система отдаёт заглушки вместо значков — спросим ещё раз позже
            Some(p) => { e.img = Some(Rc::new(Img::new(p))); e.fails = 0; e.again = (uptime() < 120).then(|| Instant::now() + Duration::from_secs(121 - uptime())); }
            None => {
                e.fails += 1;
                e.again = Some(Instant::now() + Duration::from_secs((5u64 << e.fails.min(7)).min(300)));
                if e.fails == 1 { crate::log::line("папка: нет значка у одного из ярлыков — попробую ещё"); }
            }
        }
    });
    true
}
fn worker() -> mpsc::Sender<String> {
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        while let Ok(path) = rx.recv() {
            let f = cache(&path);
            let p = load(&f).or_else(|| {
                let p = std::panic::catch_unwind(|| find(&path)).ok().flatten();
                if let (Some(p), true) = (&p, uptime() >= 120) { save(&f, p); }
                p
            });
            DONE.lock().unwrap().push((path, p));
            crate::bg::wake();
        }
    });
    tx
}
fn cache(path: &str) -> std::path::PathBuf {
    let t = std::fs::metadata(path).ok().map(|m| (m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0), m.len()));
    std::env::current_exe().unwrap_or_default().with_file_name("icon_cache").join(format!("{:016x}.bin", crate::ui::id(&format!("1|{}|{t:?}", path.to_lowercase()))))
}
fn load(f: &std::path::Path) -> Option<Pic> {
    let b = std::fs::read(f).ok()?;
    let n = |i: usize| b.get(i..i + 4).map(|v| u32::from_le_bytes(v.try_into().unwrap()));
    let (w, h) = (n(0)?, n(4)?);
    (w <= PX && h <= PX && b.len() == (w * h * 4 + 8) as usize).then(|| Pic { w, h, px: b[8..].to_vec() })
}
fn save(f: &std::path::Path, p: &Pic) {
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    let _ = std::fs::write(f, [&p.w.to_le_bytes()[..], &p.h.to_le_bytes(), &p.px].concat());
}
fn find(path: &str) -> Option<Pic> {
    if path.to_lowercase().ends_with(".url") { if let Some(p) = url(path) { return Some(p); } }
    let big = shell(path, SHIL_JUMBO as i32);
    if big.as_ref().is_some_and(|b| b.1 >= 100) { return big.map(|b| b.0); } // маленький значок в большой рамке — лучше взять средний
    shell(path, SHIL_EXTRALARGE as i32).or(big).map(|b| b.0)
}
/// Точки значка и сколько из них занято рисунком (по большей стороне).
unsafe fn from_icon(h: HICON) -> Option<(Pic, u32)> {
    let f = pic::factory().ok()?;
    let b = f.CreateBitmapFromHICON(h).ok()?;
    let src = b.cast().ok()?;
    let full = pic::pixels(&f, &src, u32::MAX).ok()?;
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (i, c) in full.px.chunks_exact(4).enumerate() { if c[3] > 8 { let (x, y) = (i as u32 % full.w, i as u32 / full.w); (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y)); } }
    if x0 == u32::MAX { return None; }
    Some((pic::pixels(&f, &src, PX).ok()?, (x1 - x0 + 1).max(y1 - y0 + 1)))
}
fn shell(path: &str, kind: i32) -> Option<(Pic, u32)> {
    unsafe {
        let mut i = SHFILEINFOW::default();
        let size = std::mem::size_of::<SHFILEINFOW>() as u32;
        let p = HSTRING::from(path);
        if SHGetFileInfoW(&p, FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut i), size, SHGFI_SYSICONINDEX) == 0 {
            let mut id: *mut ITEMIDLIST = std::ptr::null_mut(); // приложения из Магазина и прочее без файла
            SHParseDisplayName(&HSTRING::from(sys::expand(path)), None, &mut id, 0, None).ok()?;
            let r = SHGetFileInfoW(PCWSTR(id as *const u16), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut i), size, SHGFI_SYSICONINDEX | SHGFI_PIDL);
            CoTaskMemFree(Some(id as _));
            if r == 0 { return None; }
        }
        let l: IImageList = SHGetImageList(kind).ok()?;
        let h = l.GetIcon(i.iIcon, 1).ok()?;
        let r = from_icon(h);
        let _ = DestroyIcon(h);
        r
    }
}
fn from_file(f: &str, idx: i32) -> Option<Pic> {
    let l = f.to_lowercase();
    if [".ico", ".png", ".jpg", ".bmp"].iter().any(|e| l.ends_with(e)) {
        unsafe {
            let (w, d) = pic::decoder(&std::fs::read(f).ok()?).ok()?;
            let best = (0..d.GetFrameCount().ok()?).filter_map(|i| d.GetFrame(i).ok()).max_by_key(|f| { let (mut a, mut b) = (0, 0); let _ = f.GetSize(&mut a, &mut b); a })?;
            return pic::pixels(&w, &best.cast().ok()?, PX).ok();
        }
    }
    unsafe {
        let mut h = HICON::default();
        if SHDefExtractIconW(&HSTRING::from(f), idx, 0, Some(&mut h), None, 256 | 16 << 16).is_err() { return None; }
        if h.is_invalid() { return None; }
        let r = from_icon(h);
        let _ = DestroyIcon(h);
        r.map(|r| r.0)
    }
}
/// «"C:\путь\файл.exe",3» -> файл и номер значка.
fn spec(s: &str) -> Option<(String, i32)> {
    let s = sys::expand(s.trim());
    let (path, n) = if let Some(q) = s.strip_prefix('"') { let (a, b) = q.split_once('"').unwrap_or((q, "")); (a.to_string(), b.trim_start_matches([',', ' ']).parse().unwrap_or(0)) }
        else { match s.rsplit_once(',').and_then(|(a, b)| b.trim().parse().ok().map(|n| (a, n))) { Some((a, n)) if !a.is_empty() => (a.to_string(), n), _ => (s.clone(), 0) } };
    std::path::Path::new(&path).is_file().then_some((path, n))
}
/// Ярлык на адрес (игры Steam, Epic): свой значок либо значок программы, которая такие адреса открывает.
fn url(path: &str) -> Option<Pic> {
    let b = std::fs::read(path).ok()?;
    let t = if b.starts_with(&[0xff, 0xfe]) { String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()) } else { String::from_utf8_lossy(&b).into_owned() };
    let mut on = false;
    let (mut file, mut idx, mut link) = (String::new(), 0, String::new());
    for l in t.lines().map(str::trim) {
        if l.starts_with('[') { on = l.eq_ignore_ascii_case("[InternetShortcut]"); continue; }
        let Some((k, v)) = l.split_once('=').filter(|_| on) else { continue };
        match k.trim().to_lowercase().as_str() { "iconfile" => file = v.trim().trim_matches('"').into(), "iconindex" => idx = v.trim().parse().unwrap_or(0), "url" => link = v.trim().into(), _ => {} }
    }
    let low = file.to_lowercase();
    if !file.is_empty() && !["http:", "https:", "\\\\"].iter().any(|p| low.starts_with(p)) {
        if let Some(p) = spec(&format!("\"{file}\",{idx}")).and_then(|(f, i)| from_file(&f, i)) { return Some(p); }
    }
    let scheme = link.split_once(':')?.0.to_lowercase();
    if scheme.is_empty() || !scheme.bytes().all(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c)) || ["http", "https", "file", "ftp", "mailto"].contains(&scheme.as_str()) { return None; }
    if let Some(s) = sys::reg_text(HKEY_CLASSES_ROOT, &format!("{scheme}\\DefaultIcon"), "").and_then(|v| spec(&v)) { return from_file(&s.0, s.1); }
    let v = sys::reg_text(HKEY_CLASSES_ROOT, &format!("{scheme}\\shell\\open\\command"), "")?;
    let v = v.trim();
    let exe = if let Some(q) = v.strip_prefix('"') { q.split('"').next()? } else { v.split(' ').next()? };
    spec(exe).and_then(|s| from_file(&s.0, s.1))
}
