//! Звук, который сейчас играет в Windows (WASAPI loopback), -> спектр по полосам. Ничего не пишется и не отправляется:
//! поток держит последние ~40 мс, и только пока кто-то смотрит (acquire/release).
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
const N: usize = 2048;
struct Spec { users: i32, alive: bool, ring: Vec<f32>, rate: f32, heard: Option<Instant> }
static S: Mutex<Spec> = Mutex::new(Spec { users: 0, alive: false, ring: Vec::new(), rate: 48000.0, heard: None });

pub fn acquire() {
    if cfg!(feature = "film") { return; }
    let mut s = S.lock().unwrap();
    s.users += 1;
    if s.alive { return; }
    s.alive = true;
    s.ring = vec![0.0; N];
    std::thread::spawn(|| {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        loop {
            { let mut s = S.lock().unwrap(); if s.users <= 0 { s.alive = false; return; } }
            // устройство сменили или отключили — подождать и подключиться к новому
            if let Err(e) = session() { crate::log::line(&format!("визуализатор: захват звука ({e})")); std::thread::sleep(Duration::from_secs(3)); }
        }
    });
}
pub fn release() { let mut s = S.lock().unwrap(); s.users = (s.users - 1).max(0); }
pub fn silent() -> bool { S.lock().unwrap().heard.is_none_or(|t| t.elapsed().as_millis() > 250) }

fn device_id() -> windows::core::Result<String> { unsafe { let p = crate::audio::device()?.GetId()?; let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); Ok(s) } }
fn session() -> windows::core::Result<()> {
    unsafe {
        let id = device_id()?;
        let c: IAudioClient = crate::audio::device()?.Activate(CLSCTX_ALL, None)?;
        let f = c.GetMixFormat()?;
        let (ch, rate, bits) = ((*f).nChannels as usize, (*f).nSamplesPerSec, (*f).wBitsPerSample);
        let r = c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, f, None);
        CoTaskMemFree(Some(f as _));
        r?;
        let cap: IAudioCaptureClient = c.GetService()?;
        S.lock().unwrap().rate = rate as f32;
        c.Start()?;
        let mut checked = Instant::now();
        let mut got: Vec<f32> = vec![];
        let r = loop {
            if S.lock().unwrap().users <= 0 { break Ok(()); }
            if checked.elapsed().as_secs() >= 5 { checked = Instant::now(); if device_id().ok().as_ref() != Some(&id) { break Ok(()); } }
            got.clear();
            let r = (|| {
                while cap.GetNextPacketSize()? > 0 {
                    let (mut p, mut n, mut fl) = (std::ptr::null_mut(), 0u32, 0u32);
                    cap.GetBuffer(&mut p, &mut n, &mut fl, None, None)?;
                    let k = n as usize;
                    if fl & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null() { got.extend(std::iter::repeat(0.0).take(k)); }
                    else if bits == 32 { got.extend(std::slice::from_raw_parts(p as *const f32, k * ch).chunks_exact(ch).map(|c| c.iter().sum::<f32>() / ch as f32)); }
                    else if bits == 16 { got.extend(std::slice::from_raw_parts(p as *const i16, k * ch).chunks_exact(ch).map(|c| c.iter().map(|v| *v as f32).sum::<f32>() / ch as f32 / 32768.0)); }
                    cap.ReleaseBuffer(n)?;
                }
                windows::core::Result::Ok(())
            })();
            if let Err(e) = r { break Err(e); }
            if !got.is_empty() {
                let q = &got[got.len().saturating_sub(N)..];
                let mut s = S.lock().unwrap();
                s.ring.rotate_left(q.len());
                s.ring[N - q.len()..].copy_from_slice(q);
                if q.iter().any(|v| v.abs() > 1e-4) { s.heard = Some(Instant::now()); }
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let _ = c.Stop();
        r
    }
}
/// Быстрое преобразование Фурье на месте.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n { let mut b = n >> 1; while j & b != 0 { j ^= b; b >>= 1; } j |= b; if i < j { re.swap(i, j); im.swap(i, j); } }
    let mut len = 2;
    while len <= n {
        let w = -2.0 * std::f32::consts::PI / len as f32;
        let tw: Vec<(f32, f32)> = (0..len / 2).map(|k| { let (s, c) = (w * k as f32).sin_cos(); (c, s) }).collect();
        for i in (0..n).step_by(len) { for (k, (c, s)) in tw.iter().enumerate() {
            let (a, b) = (i + k, i + k + len / 2);
            let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
            (re[b], im[b]) = (re[a] - x, im[a] - y);
            re[a] += x;
            im[a] += y;
        } }
        len *= 2;
    }
}
/// n полос в логарифмической шкале частот, 0..1; тишина — нули.
pub fn bands(n: usize, lo: f32, hi: f32) -> Vec<f32> {
    #[cfg(feature = "film")]
    if true { return crate::film::bands(n); }
   
    if silent() { return vec![0.0; n]; }
    let (mut re, rate) = { let s = S.lock().unwrap(); (s.ring.clone(), s.rate) };
    for (i, v) in re.iter_mut().enumerate() { *v *= 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (N - 1) as f32).cos(); }
    let mut im = vec![0.0; N];
    fft(&mut re, &mut im);
    let hi = hi.min(rate / 2.0 - 1.0);
    let edge = |i: usize| ((lo * (hi / lo).powf(i as f32 / n as f32)) * N as f32 / rate).ceil() as usize;
    (0..n).map(|i| {
        let a = edge(i);
        let m = (a..edge(i + 1).max(a + 1)).map(|k| re[k].hypot(im[k])).fold(0.0, f32::max) / (N / 4) as f32;
        // децибелы: −60 -> 0, 0 -> 1; высокие тише — лёгкий подъём к правому краю
        ((20.0 * (m + 1e-9).log10() + 10.0 * i as f32 / (n - 1) as f32 + 60.0) / 60.0).clamp(0.0, 1.0)
    }).collect()
}
#[cfg(test)]
mod tests {
    #[test]
    fn tone_in_its_band() {
        let mut s = super::S.lock().unwrap();
        s.ring = (0..super::N).map(|i| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48000.0).sin()).collect();
        s.heard = Some(std::time::Instant::now());
        drop(s);
        let v = super::bands(16, 40.0, 11000.0);
        let top = (0..16).max_by(|a, b| v[*a].total_cmp(&v[*b])).unwrap();
        // 1000 Гц: 16*ln(1000/40)/ln(275) = 9.17
        assert_eq!(top, 9, "{v:?}");
        assert!(v[9] > 0.95 && v[2] < 0.4, "{v:?}");
    }
}
