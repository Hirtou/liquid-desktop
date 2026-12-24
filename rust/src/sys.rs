//! Реестр Windows: прочитать, записать, убрать значение (только раздел текущего пользователя).
use windows::core::HSTRING;
use windows::Win32::System::Registry::*;

pub fn reg_num(path: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) }.is_ok().then_some(v)
}
pub fn reg_text(root: HKEY, path: &str, name: &str) -> Option<String> {
    let (p, k) = (HSTRING::from(path), HSTRING::from(name));
    let mut n = 0u32;
    unsafe {
        if RegGetValueW(root, &p, &k, RRF_RT_REG_SZ, None, None, Some(&mut n)).is_err() { return None; }
        let mut b = vec![0u16; n as usize / 2 + 1];
        n = b.len() as u32 * 2;
        if RegGetValueW(root, &p, &k, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)).is_err() { return None; }
        Some(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]))
    }
}
/// %ИМЯ% -> значение переменной среды.
pub fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        let tail = &rest[a + 1..];
        match tail.find('%').and_then(|b| std::env::var(&tail[..b]).ok().map(|v| (b, v))) { Some((b, v)) => { out.push_str(&v); rest = &tail[b + 1..]; } None => { out.push('%'); rest = tail; } }
    }
    out + rest
}
/// Номер сборки Windows: 10-я — до 22000.
pub fn build() -> u32 { reg_text(windows::Win32::System::Registry::HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber").and_then(|v| v.trim().parse().ok()).unwrap_or(0) }
