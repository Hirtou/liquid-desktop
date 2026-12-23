//! Стекло острова: что под ним на экране, уменьшенное в 6 раз, размытое и притемнённое; и свечение вокруг формы.
use crate::paint::Pic;
use crate::skins::Look;
use std::sync::Mutex;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Уменьшенный снимок, каналы 0..1: r, g, b.
#[derive(Clone)]
pub struct Small { pub w: usize, pub h: usize, pub px: Vec<[f32; 3]> }
impl Small {
    fn max(&self) -> f32 { self.px.iter().flatten().fold(0.0, |a, b| a.max(*b)) }
}
/// Нарисовать что-то в память и забрать точки.
pub fn dib(w: i32, h: i32, f: impl FnOnce(HDC) -> bool) -> Option<Pic> {
    if w <= 0 || h <= 0 { return None; }
    unsafe {
        let s = GetDC(None);
        let d = CreateCompatibleDC(s);
        let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let out = CreateDIBSection(d, &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok().and_then(|b| {
            let old = SelectObject(d, b);
            let ok = f(d);
            let _ = GdiFlush();
            let p = ok.then(|| Pic { w: w as u32, h: h as u32, px: std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec() });
            SelectObject(d, old);
            let _ = DeleteObject(b);
            p
        });
        let _ = DeleteDC(d);
        ReleaseDC(None, s);
        out
    }
}
/// Уменьшить кусок картинки (x, y, w, h — в её точках; вылезающее берётся с края) средним по площади.
pub fn shrink(p: &Pic, x: i32, y: i32, w: i32, h: i32, sw: usize, sh: usize) -> Small {
    let mut px = Vec::with_capacity(sw * sh);
    let (pw, ph) = (p.w as i32, p.h as i32);
    for j in 0..sh as i32 {
        let (y0, y1) = (j * h / sh as i32, ((j + 1) * h / sh as i32).max(j * h / sh as i32 + 1));
        for i in 0..sw as i32 {
            let (x0, x1) = (i * w / sw as i32, ((i + 1) * w / sw as i32).max(i * w / sw as i32 + 1));
            let (mut s, mut n) = ([0u32; 3], 0);
            for yy in y0..y1 { for xx in x0..x1 {
                let k = (((y + yy).clamp(0, ph - 1) * pw + (x + xx).clamp(0, pw - 1)) * 4) as usize;
                for c in 0..3 { s[c] += p.px[k + 2 - c] as u32; }
                n += 1;
            } }
            px.push(s.map(|v| (v as f32 / n as f32).round() / 255.0));
        }
    }
    Small { w: sw, h: sh, px }
}
fn rect(h: HWND) -> RECT { crate::win::rect(h) }
fn class(h: HWND) -> String { let mut c = [0u16; 64]; let n = unsafe { GetClassNameW(h, &mut c) }; String::from_utf16_lossy(&c[..n as usize]) }

/// Окна живых обоев (Wallpaper Engine): своя картинка без окон поверх.
fn wallpaper_engine() -> Vec<(isize, RECT)> {
    static C: Mutex<Option<(Instant, Vec<(isize, RECT)>)>> = Mutex::new(None);
    let mut c = C.lock().unwrap();
    if let Some((t, v)) = c.as_ref() { if t.elapsed().as_secs_f32() < 2.0 { return v.clone(); } }
    struct S { pids: Vec<u32>, v: Vec<(isize, RECT)> }
    unsafe fn add(h: HWND, s: &mut S) {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if s.pids.contains(&pid) && IsWindowVisible(h).as_bool() { let r = rect(h); if r.right - r.left >= 320 && r.bottom - r.top >= 200 { s.v.push((h.0 as isize, r)); } }
    }
    unsafe extern "system" fn child(h: HWND, l: LPARAM) -> BOOL { add(h, &mut *(l.0 as *mut S)); TRUE }
    unsafe extern "system" fn top(h: HWND, l: LPARAM) -> BOOL { add(h, &mut *(l.0 as *mut S)); let _ = EnumChildWindows(h, Some(child), l); TRUE }
    let mut s = S { pids: super::sense::pids(&["wallpaper32", "wallpaper64"]), v: vec![] };
    if !s.pids.is_empty() { unsafe { let _ = EnumWindows(Some(top), LPARAM(&mut s as *mut S as isize)); } }
    *c = Some((Instant::now(), s.v.clone()));
    s.v
}
fn live_wallpaper(q: [i32; 4], sw: usize, sh: usize) -> Option<Small> {
    let [x, y, w, h] = q;
    let (cx, cy) = (x + w / 2, y + h / 2);
    let (hw, r) = wallpaper_engine().into_iter().find(|(_, r)| r.left <= cx && cx < r.right && r.top <= cy && cy < r.bottom)?;
    let hw = HWND(hw as *mut _);
    let (x0, y0, x1, y1) = (x.max(r.left), y.max(r.top), (x + w).min(r.right), (y + h).min(r.bottom));
    let p = unsafe {
        let wdc = GetDC(hw);
        if wdc.is_invalid() { return None; }
        let p = dib(x1 - x0, y1 - y0, |d| BitBlt(d, 0, 0, x1 - x0, y1 - y0, wdc, x0 - r.left, y0 - r.top, SRCCOPY).is_ok());
        ReleaseDC(hw, wdc);
        p?
    };
    Some(shrink(&p, 0, 0, p.w as i32, p.h as i32, sw, sh))
}
/// Рабочий стол целиком (обои со значками), если живые обои отдают черноту.
fn desk(q: [i32; 4], sw: usize, sh: usize) -> Option<Small> {
    static C: Mutex<Option<(Instant, Pic, i32, i32)>> = Mutex::new(None);
    let mut c = C.lock().unwrap();
    if c.as_ref().is_none_or(|c| c.0.elapsed().as_millis() > 150) {
        let p = crate::win::desktop()?;
        let r = rect(p);
        *c = dib(r.right - r.left, r.bottom - r.top, |d| unsafe { PrintWindow(p, d, PRINT_WINDOW_FLAGS(2)).as_bool() }).map(|pic| (Instant::now(), pic, r.left, r.top));
    }
    let (_, p, ox, oy) = c.as_ref()?;
    let s = shrink(p, q[0] - ox, q[1] - oy, q[2], q[3], sw, sh);
    (s.max() * 255.0 >= 6.0).then_some(s)
}
fn wallpaper(q: [i32; 4], sw: usize, sh: usize) -> Small {
    match live_wallpaper(q, sw, sh) { Some(s) if s.max() * 255.0 >= 6.0 => return s, Some(_) => if let Some(s) = desk(q, sw, sh) { return s; }, None => {} }
    static C: Mutex<Option<(String, i32, i32, Pic)>> = Mutex::new(None);
    let mut c = C.lock().unwrap();
    let path = crate::skins::wallpaper_path().unwrap_or_default();
    let key = format!("{path}{:?}", std::fs::metadata(&path).and_then(|m| m.modified()).ok());
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    if c.as_ref().is_none_or(|c| (&c.0, c.1, c.2) != (&key, w, h)) {
        let p = crate::pic::file(&path, 4096).unwrap_or(Pic { w: 1, h: 1, px: vec![50, 42, 40, 255] });
        *c = Some((key, w, h, p));
    }
    let p = &c.as_ref().unwrap().3;
    // обои заполняют экран, лишнее обрезано поровну
    let k = (w as f32 / p.w as f32).max(h as f32 / p.h as f32);
    let (ox, oy) = ((p.w as f32 * k - w as f32) / 2.0, (p.h as f32 * k - h as f32) / 2.0);
    let s = |v: f32| (v / k).round() as i32;
    shrink(p, s(q[0] as f32 + ox), s(q[1] as f32 + oy), s(q[2] as f32).max(1), s(q[3] as f32).max(1), sw, sh)
}
/// Окна под точкой, сверху вниз, до рабочего стола.
fn under(x: i32, y: i32) -> Vec<(HWND, RECT)> {
    struct S { x: i32, y: i32, own: u32, v: Vec<(HWND, RECT)> }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let s = &mut *(l.0 as *mut S);
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() { return TRUE; }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == s.own { return TRUE; }
        let r = rect(h);
        if !(r.left <= s.x && s.x < r.right && r.top <= s.y && s.y < r.bottom) { return TRUE; }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TRANSPARENT.0 != 0 && ex & WS_EX_LAYERED.0 != 0 { return TRUE; }
        let mut cloak = 0u32;
        if DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloak as *mut _ as _, 4).is_ok() && cloak != 0 { return TRUE; }
        match class(h).as_str() { "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" => return FALSE, "ApplicationFrameWindow" => return TRUE, _ => {} }
        s.v.push((h, r));
        BOOL((s.v.len() < 4) as i32)
    }
    let mut s = S { x, y, own: unsafe { GetCurrentProcessId() }, v: vec![] };
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut s as *mut S as isize)); }
    s.v
}
/// То, что под островом, когда сам он виден в записи экрана: снимать экран нельзя, просим окно под ним нарисовать себя.
fn behind(q: [i32; 4], sw: usize, sh: usize) -> Small {
    let [x, y, w, h] = q;
    for (hw, r) in under(x + w / 2, y + (h * 20 / 100).max(1)) {
        let Some(p) = dib(r.right - r.left, r.bottom - r.top, |d| unsafe { PrintWindow(hw, d, PRINT_WINDOW_FLAGS(2)).as_bool() }) else { continue };
        let (x0, y0, x1, y1) = ((x - r.left).max(0), (y - r.top).max(0), (x + w - r.left).min(p.w as i32), (y + h - r.top).min(p.h as i32));
        if x0 >= x1 || y0 >= y1 { continue; }
        let mut s = shrink(&p, x - r.left, y - r.top, w, h, sw, sh);
        let v: Vec<f32> = s.px.iter().flatten().map(|v| v * 255.0).collect();
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        let std = (v.iter().map(|a| (a - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt();
        if std < 1.5 && mean <= 1.0 { continue; } // окно не умеет рисовать себя — чернота
        if (x0, y0, x1, y1) != (x - r.left, y - r.top, x + w - r.left, y + h - r.top) {
            let base = wallpaper(q, sw, sh);
            for j in 0..sh { for i in 0..sw {
                let (px, py) = (x as f32 + (i as f32 + 0.5) * w as f32 / sw as f32, y as f32 + (j as f32 + 0.5) * h as f32 / sh as f32);
                if px < r.left as f32 || px >= r.right as f32 || py < r.top as f32 || py >= r.bottom as f32 { s.px[j * sw + i] = base.px[j * sw + i]; }
            } }
        }
        return s;
    }
    wallpaper(q, sw, sh)
}
pub fn take(q: [i32; 4], behind_it: bool) -> Option<Small> {
    let (sw, sh) = ((q[2] / 6).max(8) as usize, (q[3] / 6).max(4) as usize);
    if behind_it { return Some(behind(q, sw, sh)); }
    let p = crate::win::grab(RECT { left: q[0], top: q[1], right: q[0] + q[2], bottom: q[1] + q[3] })?;
    Some(shrink(&p, 0, 0, q[2], q[3], sw, sh))
}

fn pass(a: &[[f32; 3]], w: usize, h: usize, r: usize, down: bool) -> Vec<[f32; 3]> {
    let (n, m) = if down { (h, w) } else { (w, h) };
    let at = |i: usize, j: usize| if down { i * w + j } else { j * w + i };
    let mut o = vec![[0.0; 3]; a.len()];
    let k = 1.0 / (2 * r + 1) as f32;
    for j in 0..m {
        let g = |i: isize| a[at(i.clamp(0, n as isize - 1) as usize, j)];
        let mut s = [0.0f32; 3];
        for i in -(r as isize)..=r as isize { let v = g(i); for c in 0..3 { s[c] += v[c]; } }
        for i in 0..n {
            o[at(i, j)] = s.map(|v| v * k);
            let (x, y) = (g(i as isize + r as isize + 1), g(i as isize - r as isize));
            for c in 0..3 { s[c] += x[c] - y[c]; }
        }
    }
    o
}
fn blur(a: &Small, r: usize) -> Small {
    let mut p = a.px.clone();
    for _ in 0..3 { p = pass(&pass(&p, a.w, a.h, r, true), a.w, a.h, r, false); }
    Small { w: a.w, h: a.h, px: p }
}
/// Матовое стекло. theme: None — решает яркость. Ответ: картинка и средняя яркость.
pub fn frost(small: Small, look_blur: f32, haze: f32, theme: Option<bool>, was_dark: bool) -> (Pic, f32) {
    let radius = look_blur.clamp(0.0, 10.0) * 2.0 / 3.0;
    let mut s = small;
    if radius > 0.0 {
        let (lo, f) = (radius as usize, radius.fract());
        let a = if lo > 0 { blur(&s, lo) } else { s.clone() };
        s = if f < 0.02 { a } else { let b = blur(&s, lo + 1); Small { px: a.px.iter().zip(&b.px).map(|(x, y)| std::array::from_fn(|c| x[c] * (1.0 - f) + y[c] * f)).collect(), ..a } };
    }
    let lum = s.px.iter().map(|c| c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11).sum::<f32>() / s.px.len() as f32;
    let dark = theme.unwrap_or(lum < if was_dark { 0.40 } else { 0.34 });
    let vivid = (haze / -50.0).clamp(0.0, 1.0);
    let t = haze.clamp(0.0, 100.0) / 100.0;
    let (k, sat, br, to) = if dark { (0.95 * t.powf(0.9), 0.5 + 0.6 * vivid, 0.8 + 0.15 * vivid, [0.12, 0.12, 0.14]) } else { (0.97 * t.sqrt(), 1.15 + 0.35 * vivid, 1.0, [0.93, 0.93, 0.95]) };
    for c in &mut s.px {
        let g = (c[0] + c[1] + c[2]) / 3.0;
        for i in 0..3 { c[i] = ((g + (c[i] - g) * sat) * br * (1.0 - k) + to[i] * k).clamp(0.0, 1.0); }
    }
    readable(&mut s.px, dark);
    let px = s.px.iter().flat_map(|c| [(c[2] * 255.0) as u8, (c[1] * 255.0) as u8, (c[0] * 255.0) as u8, 255]).collect();
    (Pic { w: s.w as u32, h: s.h as u32, px }, lum)
}
/// Притемнить (или высветлить) ровно настолько, чтобы текст читался.
fn readable(px: &mut [[f32; 3]], dark: bool) {
    let fg = if dark { 0.92 } else { 0.0123 };
    let limit = if dark { (fg + 0.05) / 3.5 - 0.05 } else { 3.5 * (fg + 0.05) - 0.05 };
    let target = if dark { 0.05 } else { 0.97 };
    let at = (px.len() - 1) as f32 * if dark { 0.9 } else { 0.1 };
    let bad = |t: f32| {
        let lin = |c: f32| { let c = c + (target - c) * t; c * c * (0.55 + 0.45 * c) };
        let mut v: Vec<f32> = px.iter().map(|c| lin(c[0]) * 0.2126 + lin(c[1]) * 0.7152 + lin(c[2]) * 0.0722).collect();
        v.sort_unstable_by(f32::total_cmp);
        let (i, f) = (at as usize, at.fract());
        let q = v[i] + (v[(i + 1).min(v.len() - 1)] - v[i]) * f;
        if dark { q > limit } else { q < limit }
    };
    if !bad(0.0) { return; }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..6 { let m = (lo + hi) / 2.0; if bad(m) { lo = m } else { hi = m } }
    for c in px { for v in c { *v += (target - *v) * hi; } }
}
/// Свечение: line — покрытие контуром, inside — заливкой, оба w×h; b — рамка формы в этих же точках.
pub fn glow(line: &[f32], inside: &[f32], w: usize, h: usize, look: &Look, b: [f32; 4]) -> Pic {
    let (col, o) = look.glow();
    let s = look.glow_size / 100.0;
    let (spread, strength) = (6.0 * (0.4 + 1.2 * s), (0.5 * (0.6 + 0.8 * s)).min(1.0));
    let r = ((spread * 0.25) as usize).max(1);
    let zero = |a: &[f32], down: bool| { // то же размытие, но за краем — пусто
        let (n, m) = if down { (h, w) } else { (w, h) };
        let at = |i: usize, j: usize| if down { i * w + j } else { j * w + i };
        let mut out = vec![0.0; a.len()];
        for j in 0..m { for i in 0..n { let (x, y) = (i.saturating_sub(r), (i + r).min(n - 1)); out[at(i, j)] = (x..=y).map(|q| a[at(q, j)]).sum::<f32>() / (2 * r + 1) as f32; } }
        out
    };
    let mut a = line.to_vec();
    for _ in 0..3 { a = zero(&zero(&a, true), false); }
    let top = a.iter().fold(1e-6f32, |x, y| x.max(*y));
    let smooth = |x: f32| { let x = ((x - 0.3) / 0.4).clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
    let mut px = vec![0u8; w * h * 4];
    for y in 0..h { for x in 0..w {
        let i = y * w + x;
        let mut k = (a[i] / top).clamp(0.0, 1.0).powf(0.8) * strength * (1.0 - inside[i]);
        let (fx, fy) = ((x as f32 + 0.5 - b[0]) / b[2].max(1.0), (y as f32 + 0.5 - b[1]) / b[3].max(1.0));
        let c: [f32; 4] = match o[0] as i32 {
            1 => crate::paint::mix(col[0], col[1], y as f32 / (h - 1) as f32),
            2 => crate::paint::mix(col[0], col[1], smooth(fx)),
            3 => crate::paint::mix(col[0], col[1], smooth(fy)),
            _ => {
                let g = (fy * 2.0 - 1.0).atan2(fx * 2.0 - 1.0);
                use std::f32::consts::{FRAC_PI_2 as Q, PI};
                let t = [-Q, 0.0, Q, PI].map(|n| (g - n).cos().max(0.0).powi(3));
                let n = t.iter().sum::<f32>() + 1e-6;
                std::array::from_fn(|j| (0..4).map(|q| col[q][j] * t[q]).sum::<f32>() / n)
            }
        };
        if o[0] > 1.5 { k *= c[3]; }
        for j in 0..3 { px[i * 4 + j] = (c[2 - j] * k * 255.0) as u8; }
        px[i * 4 + 3] = (k * 255.0) as u8;
    } }
    Pic { w: w as u32, h: h as u32, px }
}
