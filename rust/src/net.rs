//! Запросы по сети через WinHTTP (прокси и сертификаты — как в Windows).
use serde_json::Value;
use windows::core::*;
use windows::Win32::Networking::WinHttp::*;

struct H(*mut core::ffi::c_void);
impl Drop for H { fn drop(&mut self) { if !self.0.is_null() { unsafe { let _ = WinHttpCloseHandle(self.0); } } } }

pub fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
pub fn query(v: &[(&str, &str)]) -> String { v.iter().map(|(a, b)| format!("{a}={}", enc(b))).collect::<Vec<_>>().join("&") }

/// Ответ сервера: код и тело. Err — не дозвонились (кратко, без адреса).
pub fn request(method: &str, url: &str, headers: &[(&str, &str)], body: Option<&[u8]>, sec: i32) -> std::result::Result<(u32, Vec<u8>), String> {
    let mut out = vec![];
    let code = stream(method, url, headers, body, sec, &mut |b, _| { out.extend_from_slice(b); if out.len() > 64 << 20 { Err("слишком большой ответ".into()) } else { Ok(()) } })?;
    Ok((code, out))
}
/// Скачать в файл; step получает проценты. Недокачанное остаётся в .part и файлом не становится.
pub fn download(url: &str, to: &std::path::Path, mut step: impl FnMut(i32)) -> std::result::Result<(), String> {
    use std::io::Write;
    let part = to.with_extension("part");
    let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let (mut got, mut all) = (0u64, 0u64);
    let code = stream("GET", url, &[], None, 30, &mut |b, n| { f.write_all(b).map_err(|e| e.to_string())?; got += b.len() as u64; all = n; if n > 0 { step((got * 100 / n) as i32); } Ok(()) })?;
    if code != 200 { return Err(code.to_string()); }
    if got == 0 || (all > 0 && got != all) { return Err("оборвалось".into()); }
    drop(f);
    std::fs::rename(&part, to).map_err(|e| e.to_string())
}
/// each — кусок ответа и полный размер (0 — неизвестен).
fn stream(method: &str, url: &str, headers: &[(&str, &str)], body: Option<&[u8]>, sec: i32, each: &mut dyn FnMut(&[u8], u64) -> std::result::Result<(), String>) -> std::result::Result<u32, String> {
    let tls = url.starts_with("https://");
    let rest = url.split_once("://").ok_or("плохой адрес")?.1;
    let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).unwrap_or((rest, "/".into()));
    let (host, port) = host.split_once(':').map(|(h, p)| (h, p.parse().unwrap_or(80))).unwrap_or((host, if tls { 443 } else { 80 }));
    let fail = |e: Error| format!("{:#x}", e.code().0 as u32 & 0xffff);
    unsafe {
        let s = H(WinHttpOpen(w!("LiquidDesktop"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0));
        if s.0.is_null() { return Err(fail(Error::from_win32())); }
        let _ = WinHttpSetTimeouts(s.0, sec * 1000, sec * 1000, sec * 1000, sec * 1000);
        let c = H(WinHttpConnect(s.0, &HSTRING::from(host), port, 0));
        if c.0.is_null() { return Err(fail(Error::from_win32())); }
        let q = H(WinHttpOpenRequest(c.0, &HSTRING::from(method), &HSTRING::from(path), None, None, std::ptr::null(), if tls { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) }));
        if q.0.is_null() { return Err(fail(Error::from_win32())); }
        let _ = WinHttpSetOption(Some(q.0), WINHTTP_OPTION_DECOMPRESSION, Some(&1u32.to_le_bytes()));  // только gzip: на deflate от Open-Meteo WinHTTP обрывает чтение
        for (k, v) in headers {
            let h: Vec<u16> = format!("{k}: {v}").encode_utf16().collect();
            let _ = WinHttpAddRequestHeaders(q.0, &h, WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE);
        }
        let b = body.unwrap_or(&[]);
        WinHttpSendRequest(q.0, None, if b.is_empty() { None } else { Some(b.as_ptr() as _) }, b.len() as u32, b.len() as u32, 0).map_err(fail)?;
        WinHttpReceiveResponse(q.0, std::ptr::null_mut()).map_err(fail)?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(q.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut()).map_err(fail)?;
        let (mut len, mut n) = ([0u16; 24], 48u32);
        let all = if WinHttpQueryHeaders(q.0, WINHTTP_QUERY_CONTENT_LENGTH, None, Some(len.as_mut_ptr() as _), &mut n, std::ptr::null_mut()).is_ok() { String::from_utf16_lossy(&len[..n as usize / 2]).parse().unwrap_or(0) } else { 0 };
        loop {
            let mut buf = [0u8; 16384];
            let mut n = 0;
            WinHttpReadData(q.0, buf.as_mut_ptr() as _, buf.len() as u32, &mut n).map_err(fail)?;
            if n == 0 { break; }
            each(&buf[..n as usize], all)?;
        }
        Ok(code)
    }
}
pub fn json_with(url: &str, headers: &[(&str, &str)], sec: i32) -> std::result::Result<Value, String> {
    let (code, b) = request("GET", url, headers, None, sec)?;
    if code / 100 != 2 { return Err(code.to_string()); }
    serde_json::from_slice(&b).map_err(|_| "непонятный ответ".into())
}
/// JSON по адресу; у сервера бывает просроченный сертификат — тогда по http.
pub fn json(url: &str, sec: i32) -> std::result::Result<Value, String> {
    json_with(url, &[], sec).or_else(|e| if e.starts_with("0x2f") { json_with(&url.replacen("https://", "http://", 1), &[], sec) } else { Err(e) })
}
#[cfg(test)]
mod tests {
    #[test]
    fn meteo() { // адрес без личного: случайный большой город
        for u in ["https://api.open-meteo.com/v1/forecast?latitude=48.85&longitude=2.35&current=temperature_2m", "https://air-quality-api.open-meteo.com/v1/air-quality?latitude=48.85&longitude=2.35&current=pm10"] {
            let t = std::time::Instant::now();
            let _ = t; assert_eq!(super::request("GET", u, &[], None, 12).unwrap().0, 200);
        }
    }
}
