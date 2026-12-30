//! Вылеты, которых не видит Rust: сбой в драйвере, чужом модуле, переполнение стека. Пишем в журнал код, место и цепочку вызовов.
//! Что не поймали и сами (Windows убила сразу) — после следующего запуска берём из журнала событий Windows.
use crate::log;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicUsize, Ordering::*};
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::System::{Diagnostics::Debug::*, LibraryLoader::*, ProcessStatus::*, Threading::*};

// чем главный поток занят прямо сейчас: два указателя на постоянные строки
static WHAT: [(AtomicPtr<u8>, AtomicUsize); 2] = [const { (AtomicPtr::new(std::ptr::null_mut()), AtomicUsize::new(0)) }; 2];
static MAIN: AtomicU32 = AtomicU32::new(0);
pub fn step(what: &'static str, who: &'static str) { for (s, v) in WHAT.iter().zip([what, who]) { s.1.store(0, Relaxed); s.0.store(v.as_ptr() as _, Relaxed); s.1.store(v.len(), Relaxed); } }
fn doing() -> String {
    WHAT.iter().map(|s| { let (p, n) = (s.0.load(Relaxed), s.1.load(Relaxed)); if p.is_null() || n == 0 { "" } else { unsafe { std::str::from_utf8(std::slice::from_raw_parts(p, n)).unwrap_or("") } } }).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
}
/// Модуль и смещение в нём; путь не пишем — только имя файла.
fn place(at: u64) -> String {
    unsafe {
        let mut m = HMODULE::default();
        if GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, PCWSTR(at as _), &mut m).is_err() { return format!("вне модулей {at:#x}"); }
        format!("{}+{:#x}", file(m).0, at - m.0 as u64)
    }
}
fn file(m: HMODULE) -> (String, bool) {
    let mut b = [0u16; 520];
    let n = unsafe { GetModuleFileNameW(m, &mut b) } as usize;
    let p = String::from_utf16_lossy(&b[..n]);
    let own = p.to_lowercase().starts_with(&std::env::var("WINDIR").unwrap_or("C:\\Windows".into()).to_lowercase());
    (p.rsplit('\\').next().unwrap_or("").to_string(), own)
}
unsafe fn stack(c: &CONTEXT) -> Vec<String> {
    let (mut c, mut v) = (*c, vec![]);
    while v.len() < 40 && c.Rip != 0 {
        v.push(place(c.Rip));
        let mut base = 0u64;
        let f = RtlLookupFunctionEntry(c.Rip, &mut base, None);
        if f.is_null() { // функция без своего кадра: адрес возврата лежит прямо на вершине стека
            let (mut to, mut n) = (0u64, 0usize);
            if ReadProcessMemory(GetCurrentProcess(), c.Rsp as _, &mut to as *mut _ as _, 8, Some(&mut n)).is_err() { break; }
            (c.Rip, c.Rsp) = (to, c.Rsp + 8);
        } else {
            let (mut data, mut frame) = (std::ptr::null_mut(), 0u64);
            RtlVirtualUnwind(RTL_VIRTUAL_UNWIND_HANDLER_TYPE(0), base, c.Rip, f, &mut c, &mut data, &mut frame, None);
        }
    }
    v
}
/// Чужие библиотеки внутри программы (наложения игр, записи экрана, антивирус) — частая причина таких вылетов.
fn guests() -> String {
    unsafe {
        let (mut m, mut n) = ([HMODULE::default(); 512], 0u32);
        if EnumProcessModules(GetCurrentProcess(), m.as_mut_ptr(), std::mem::size_of_val(&m) as u32, &mut n).is_err() { return "?".into(); }
        let v: Vec<String> = m[..(n as usize / 8).min(512)].iter().skip(1).map(|m| file(*m)).filter(|f| !f.1).map(|f| f.0).collect();
        if v.is_empty() { "нет".into() } else { v.join(", ") }
    }
}
fn kind(code: u32) -> &'static str {
    match code { 0xC0000005 => "обращение к чужой памяти", 0xC00000FD => "переполнение стека", 0xC0000374 => "испорчена память", 0xC0000409 => "аварийная остановка", 0xC000001D => "процессор не знает команды", 0xC0000094 => "деление на ноль", 0xC06D007E | 0xC06D007F => "нет нужной библиотеки", 0xE06D7363 => "ошибка C++", _ => "сбой" }
}
unsafe extern "system" fn caught(p: *const EXCEPTION_POINTERS) -> i32 {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if p.is_null() || ONCE.swap(true, SeqCst) { return 0; }
    let (at, tid) = (p as usize, GetCurrentThreadId());
    // свой стек может быть уже исчерпан — пишем из другого потока и не ждём вечно
    let done = std::sync::Arc::new(AtomicBool::new(false));
    let d = done.clone();
    let go = std::thread::Builder::new().spawn(move || {
        let p = &*(at as *const EXCEPTION_POINTERS);
        let e = &*p.ExceptionRecord;
        let main = tid == MAIN.load(Relaxed);
        let code = e.ExceptionCode.0 as u32;
        // место — сразу, остальное следом: вдруг разбор стека сам не доживёт
        log::line(&format!("сбой: программа вылетела: {} ({code:#010x}) в {}; поток {}; главный был занят: {}", kind(code), place(e.ExceptionAddress as u64), if main { "главный" } else { "фоновый" }, doing()));
        log::line(&format!("вылет, вызовы: {}", stack(&*p.ContextRecord).join(" < ")));
        log::line(&format!("вылет, чужие библиотеки в программе: {}", guests()));
        d.store(true, SeqCst);
    }).is_ok();
    for _ in 0..300 { if !go || done.load(SeqCst) { break; } Sleep(10); }
    0 // дальше — как обычно: Windows запишет вылет и у себя
}
pub fn hook() {
    unsafe {
        MAIN.store(GetCurrentThreadId(), Relaxed);
        let mut keep = 65536u32;
        let _ = SetThreadStackGuarantee(&mut keep);
        SetUnhandledExceptionFilter(Some(caught));
    }
}

/// Прошлый запуск кончился без «выход»? (Выключение компьютера — тоже так, поэтому сам по себе это не сбой.)
pub fn cut(log: &str) -> bool { log.rfind("· запуск:").is_some_and(|i| !log[i..].lines().any(|l| l.ends_with("  выход"))) }
/// Спросить Windows, не записала ли она вылет.
pub fn past() {
    std::thread::spawn(|| {
        use std::os::windows::process::CommandExt;
        let exe = std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
        let q = format!("*[System[Provider[@Name='Application Error'] and TimeCreated[timediff(@SystemTime) <= 259200000]] and EventData[Data='{exe}']]");
        let Ok(o) = std::process::Command::new("wevtutil").args(["qe", "Application", "/c:3", "/rd:true", "/f:xml", &format!("/q:{q}")]).creation_flags(0x0800_0000).output() else { return };
        for l in events(&String::from_utf8_lossy(&o.stdout)) { log::line(&format!("Windows записала вылет: {l}")); }
    });
}
/// Из ответа wevtutil: когда (UTC), код, модуль и место. Путей и имён не берём.
fn events(xml: &str) -> Vec<String> {
    xml.split("<Event ").skip(1).filter_map(|e| {
        let when = e.split("SystemTime=").nth(1)?.get(1..20)?.replace('T', " ");
        let d: Vec<&str> = e.split("<Data").skip(1).filter_map(|x| x.split_once('>')?.1.split("</Data>").next()).collect();
        Some(format!("{when} UTC, код 0x{}, {}+0x{}", d.get(6)?, d.get(3)?, d.get(7)?.trim_start_matches('0')))
    }).collect()
}
/// Нарочный вылет — проверить запись: LIQUID_CRASH=read|stack|thread|fast.
#[cfg(not(feature = "public"))]
pub fn test() {
    #[inline(never)] fn deep(n: u64) -> u64 { let b = std::hint::black_box([n; 512]); if n == u64::MAX { 0 } else { deep(n + 1) + b[(n % 512) as usize] } }
    let bad = || unsafe { std::ptr::read_volatile(std::hint::black_box(16usize) as *const u32) };
    let Some(k) = std::env::var_os("LIQUID_CRASH") else { return };
    if k == "watch" { // показать каждое сообщение Direct3D, даже если его кто-то проглотит
        unsafe extern "system" fn see(p: *mut EXCEPTION_POINTERS) -> i32 {
            let e = &*(*p).ExceptionRecord;
            if e.ExceptionCode.0 as u32 == 0x87a { eprintln!("0x87a, поток {} (главный {}), занят: {}, данные {:x?}\n  {}", GetCurrentThreadId(), MAIN.load(Relaxed), doing(), &e.ExceptionInformation[..e.NumberParameters as usize], stack(&*(*p).ContextRecord).join("\n  ")); }
            0
        }
        unsafe { AddVectoredExceptionHandler(1, Some(see)); }
        return;
    }
    step("нарочный вылет", "проверка");
    match k.to_str() { Some("read") => { bad(); } Some("stack") => { deep(0); } Some("thread") => { let _ = std::thread::spawn(move || bad()).join(); } Some("fast") => std::process::abort(), _ => {} }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ends() {
        let h = "=== 2026 · запуск: виджеты ===\r\nLiquid\r\n";
        assert!(cut(h));
        assert!(!cut(&format!("{h}2026-12-25 01:00:17  выход\r\n")));
        assert!(cut(&format!("{h}2026-12-25 01:00:17  выход\r\n{h}")));
        assert!(!cut(""));
    }
    #[test]
    fn parses() {
        let d = |s: &str| format!("<Event xmlns='x'><System><TimeCreated SystemTime='2026-12-24T22:00:18.1234567Z'/></System><EventData>{}</EventData></Event>", ["liquid-desktop.exe", "0.5.7.0", "6b", "nvwgf2umx.dll", "32", "6a", "c0000005", "00000000000c56ca", "1", "2", r"C:\Users\Ivan\liquid-desktop.exe"].map(|x| format!("<Data{s}>{x}</Data>")).join(""));
        let want = "2026-12-24 22:00:18 UTC, код 0xc0000005, nvwgf2umx.dll+0xc56ca";
        assert_eq!(events(&d("")), [want]);
        assert_eq!(events(&(d(" Name='A'") + &d(""))), [want, want]);
        assert!(events("").is_empty());
    }
}
