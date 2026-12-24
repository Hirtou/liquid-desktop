//! Всё про окна Windows: класс, место в стопке, меню, буфер обмена, экраны.
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Клавишу держат: нажатие повторное.
pub static REPEAT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub const TRAY: u32 = WM_APP + 1;
pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub static FRONT: AtomicBool = AtomicBool::new(false); // впереди сам рабочий стол (Win+D) — виджеты поверх него
pub static FULL: AtomicBool = AtomicBool::new(false); // главный экран занят целиком (игра, видео)
static LOWERING: AtomicBool = AtomicBool::new(false);
/// Окно летящего снега: единственное, которое стоит не под виджетами, а над ними.
pub static OVER: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
thread_local! { static QUEUE: RefCell<VecDeque<(HWND, u32, usize, isize)>> = RefCell::default(); }
/// Сообщения окон только складываются сюда: разбирает их главный цикл, когда ничего не занято.
pub fn next_event() -> Option<(HWND, u32, usize, isize)> { QUEUE.with_borrow_mut(|q| q.pop_front()) }

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_WINDOWPOSCHANGING if GetWindowLongW(h, GWL_STYLE) as u32 & WS_CHILD.0 == 0 && !LOWERING.load(Relaxed) && OVER.load(Relaxed) != h.0 as isize => {
            let p = &mut *(l.0 as *mut WINDOWPOS);
            if FRONT.load(Relaxed) {
                p.hwndInsertAfter = HWND_TOPMOST;
                p.flags &= !SWP_NOZORDER;
            } else if let Some(d) = desktop() {
                // прямо над рабочим столом, а не «в самый низ»: в некоторых сборках Windows 11 стол не самый нижний
                match GetWindow(d, GW_HWNDPREV) {
                    Ok(prev) if prev == h => p.flags |= SWP_NOZORDER,
                    Ok(prev) => { p.hwndInsertAfter = prev; p.flags &= !SWP_NOZORDER; }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ENTERMENULOOP => { SetTimer(h, 77, 10, None); LRESULT(0) }
        WM_EXITMENULOOP => { let _ = KillTimer(h, 77); LRESULT(0) }
        WM_TIMER if w.0 == 77 => { let f = PUMP.load(Relaxed); if f != 0 { std::mem::transmute::<usize, fn()>(f)(); } LRESULT(0) }
        WM_ERASEBKGND => LRESULT(1),
        WM_SETCURSOR => { let _ = SetCursor(LoadCursorW(None, IDC_ARROW).unwrap_or_default()); LRESULT(1) }
        WM_CLOSE => { QUEUE.with_borrow_mut(|q| q.push_back((h, m, 0, 0))); LRESULT(0) }
        WM_QUERYENDSESSION => LRESULT(1), // выключение ПК: виджеты «скрытыми» не помечаем
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONUP | WM_MOUSEMOVE | WM_MOUSELEAVE | WM_MOUSEWHEEL | WM_CHAR | WM_KEYDOWN | WM_KILLFOCUS
        | WM_CAPTURECHANGED | WM_DISPLAYCHANGE | WM_DPICHANGED | WM_CLIPBOARDUPDATE | WM_DROPFILES | WM_TIMECHANGE | TRAY | crate::bg::WAKE => {
            QUEUE.with_borrow_mut(|q| {
                // движений мыши бывает тысяча в секунду — хватает последнего
                if m == WM_MOUSEMOVE && q.back().is_some_and(|e| e.0 == h && e.1 == m) { q.pop_back(); }
                q.push_back((h, m, w.0, l.0));
            });
            if m == WM_DISPLAYCHANGE || m == WM_TIMECHANGE { DefWindowProcW(h, m, w, l) } else { LRESULT(0) }
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

pub fn progman() -> Option<HWND> {
    #[cfg(test)]
    if let Some(h) = desk_test::FAKE.get() { return Some(HWND(h as *mut _)); }
    unsafe { FindWindowW(w!("Progman"), None).ok() }
}
fn has_icons(h: HWND) -> bool { unsafe { FindWindowExW(h, None, w!("SHELLDLL_DefView"), None).is_ok() } }
/// Отдельное окно ярлыков. До Windows 11 24H2 живые обои, слайд-шоу и «Представление задач» переносят ярлыки
/// из Progman в WorkerW, а обои кладут между ними: вставший прямо над Progman виджет оказывается ПОД обоями.
fn icons_apart(p: HWND) -> Option<HWND> {
    if has_icons(p) { return None; }
    let mut h = HWND::default();
    for _ in 0..64 { h = unsafe { FindWindowExW(None, h, w!("WorkerW"), None) }.ok()?; if has_icons(h) { return Some(h); } }
    None
}
/// Окно рабочего стола с ярлыками: виджеты стоят прямо над ним.
pub fn desktop() -> Option<HWND> { let p = progman()?; Some(icons_apart(p).unwrap_or(p)) }
/// Окно, в котором нарисованы обои: с него снимаем фон под стекло.
pub fn backdrop() -> Option<HWND> {
    let p = progman()?;
    let Some(i) = icons_apart(p) else { return Some(p) };
    let b = unsafe { FindWindowExW(None, i, w!("WorkerW"), None) }.ok().filter(|h| { let r = rect(*h); r.right - r.left > 200 && r.bottom - r.top > 200 && unsafe { IsWindowVisible(*h).as_bool() } });
    Some(b.unwrap_or(p))
}
/// Стоит ли окно выше рабочего стола d (иначе его не видно).
fn over_desk(h: HWND, d: HWND) -> bool {
    let mut x = unsafe { GetWindow(h, GW_HWNDNEXT) }.ok();
    while let Some(n) = x { if n == d { return true; } x = unsafe { GetWindow(n, GW_HWNDNEXT) }.ok(); }
    false
}
/// Живые обои запустились уже после нас и закрыли виджеты — поднять их обратно над столом.
fn reseat(wins: &[HWND]) {
    let Some(d) = desktop() else { return };
    let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    for h in wins { if !over_desk(*h, d) { unsafe { let _ = SetWindowPos(*h, HWND_BOTTOM, 0, 0, 0, 0, f); } } }
}

pub fn create(title: &str, x: i32, y: i32, w: i32, h: i32) -> Result<HWND> {
    unsafe {
        let inst = GetModuleHandleW(None)?;
        let cls = w!("LiquidDesktopWidget");
        RegisterClassW(&WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: cls, ..Default::default() });
        CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW, cls, &HSTRING::from(title), WS_POPUP, x, y, w, h, None, None, inst, None)
    }
}

/// Окно поверх стола, клики сквозь него (снег).
pub fn create_over(x: i32, y: i32, w: i32, h: i32) -> Result<HWND> {
    unsafe {
        let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE, w!("LiquidDesktopWidget"), w!("Liquid Desktop snow"), WS_POPUP, x, y, w, h, None, None, GetModuleHandleW(None)?, None)?;
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
        Ok(h)
    }
}

/// Поставить окно сразу над самым верхним из wins, но под чужие окна.
pub fn above(h: HWND, wins: &[HWND]) {
    unsafe {
        let (mut x, mut prev) = (GetTopWindow(None).ok(), None);
        while let Some(w) = x { if wins.contains(&w) { break; } if w != h { prev = Some(w); } x = GetWindow(w, GW_HWNDNEXT).ok(); }
        if x.is_none() || GetWindow(h, GW_HWNDNEXT).ok() == x { return; }
        let top = |w: HWND| GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
        let after = match prev { Some(w) if !top(w) => w, _ => if top(x.unwrap()) { HWND_TOPMOST } else { HWND_TOP } };
        let _ = SetWindowPos(h, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}
/// Где сейчас панели задач (в автоскрытии почти целиком за краем).
pub fn trays() -> Vec<RECT> {
    unsafe {
        let mut v = vec![];
        let mut add = |h: HWND| { let mut r = RECT::default(); if IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() { v.push(r); } };
        if let Ok(h) = FindWindowW(w!("Shell_TrayWnd"), None) { add(h); }
        let mut last = None;
        while let Ok(h) = FindWindowExW(None, last.unwrap_or_default(), w!("Shell_SecondaryTrayWnd"), None) { if h.is_invalid() { break; } add(h); last = Some(h); }
        v
    }
}

// ---------- свои окна (каталог, редакторы, всплывающие) ----------
struct Info { kind: crate::pane::Kind, cap: i32, holes: Vec<RECT>, min: (i32, i32) }
thread_local! { static PANES: RefCell<std::collections::HashMap<isize, Info>> = RefCell::default(); static CURSOR: std::cell::Cell<PCWSTR> = const { std::cell::Cell::new(IDC_ARROW) }; }
pub static PUMP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub fn set_caption(h: HWND, cap: i32, holes: Vec<RECT>) { PANES.with_borrow_mut(|m| if let Some(i) = m.get_mut(&(h.0 as isize)) { i.cap = cap; i.holes = holes; }) }
pub fn forget(h: HWND) { PANES.with_borrow_mut(|m| { m.remove(&(h.0 as isize)); }) }
pub fn cursor(c: PCWSTR) { CURSOR.set(c); unsafe { SetCursor(LoadCursorW(None, c).unwrap_or_default()); } }
pub const HAND: PCWSTR = IDC_HAND;
pub const IBEAM: PCWSTR = IDC_IBEAM;
pub const ARROW: PCWSTR = IDC_ARROW;
pub const MOVE: PCWSTR = IDC_SIZEALL;
pub const NWSE: PCWSTR = IDC_SIZENWSE;
pub const NESW: PCWSTR = IDC_SIZENESW;
unsafe extern "system" fn pane_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    use crate::pane::Kind;
    let kind = PANES.with_borrow(|p| p.get(&(h.0 as isize)).map(|i| i.kind));
    let framed = matches!(kind, Some(Kind::Window | Kind::Dialog));
    match m {
        WM_NCCALCSIZE if framed && w.0 != 0 => {
            if IsZoomed(h).as_bool() {
                let r = &mut *(l.0 as *mut RECT);
                let d = GetDpiForWindow(h);
                let f = GetSystemMetricsForDpi(SM_CXFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d);
                r.left += f; r.top += f; r.right -= f; r.bottom -= f;
            }
            LRESULT(0)
        }
        WM_NCHITTEST if framed => {
            let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            if kind == Some(Kind::Window) && !IsZoomed(h).as_bool() {
                let b = 6 * GetDpiForWindow(h) as i32 / 96;
                let (le, ri, to, bo) = (x < r.left + b, x >= r.right - b, y < r.top + b, y >= r.bottom - b);
                let c = match (le, ri, to, bo) { (true, _, true, _) => HTTOPLEFT, (_, true, true, _) => HTTOPRIGHT, (true, _, _, true) => HTBOTTOMLEFT, (_, true, _, true) => HTBOTTOMRIGHT,
                    (true, ..) => HTLEFT, (_, true, ..) => HTRIGHT, (_, _, true, _) => HTTOP, (_, _, _, true) => HTBOTTOM, _ => 0 };
                if c != 0 { return LRESULT(c as isize); }
            }
            let p = POINT { x: x - r.left, y: y - r.top };
            let cap = PANES.with_borrow(|m| m.get(&(h.0 as isize)).is_some_and(|i| p.y < i.cap && !i.holes.iter().any(|q| p.x >= q.left && p.x < q.right && p.y >= q.top && p.y < q.bottom)));
            LRESULT(if cap { HTCAPTION } else { HTCLIENT } as isize)
        }
        WM_NCACTIVATE if framed => LRESULT(1),
        WM_NCPAINT if framed => LRESULT(0),
        WM_GETMINMAXINFO => {
            let (x, y) = PANES.with_borrow(|m| m.get(&(h.0 as isize)).map(|i| i.min).unwrap_or_default());
            if x > 0 { (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x, y }; }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE if matches!(kind, Some(Kind::Popup | Kind::Tip)) => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_SETCURSOR if l.0 as u32 & 0xffff == HTCLIENT => { SetCursor(LoadCursorW(None, CURSOR.get()).unwrap_or_default()); LRESULT(1) }
        // пока окно тянут за край, Windows крутит свой цикл — рисуем из него по таймеру
        WM_ENTERSIZEMOVE | WM_ENTERMENULOOP => { SetTimer(h, 77, 10, None); LRESULT(0) }
        WM_EXITSIZEMOVE | WM_EXITMENULOOP => { let _ = KillTimer(h, 77); QUEUE.with_borrow_mut(|q| q.push_back((h, m, 0, 0))); LRESULT(0) }
        WM_TIMER if w.0 == 77 => { let f = PUMP.load(Relaxed); if f != 0 { std::mem::transmute::<usize, fn()>(f)(); } LRESULT(0) }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONUP | WM_MOUSEMOVE | WM_MOUSELEAVE | WM_MOUSEWHEEL | WM_CHAR | WM_KEYDOWN | WM_KILLFOCUS | WM_CAPTURECHANGED | WM_SIZE | WM_CLOSE | WM_DPICHANGED | WM_DROPFILES => {
            QUEUE.with_borrow_mut(|q| {
                if m == WM_MOUSEMOVE && q.back().is_some_and(|e| e.0 == h && e.1 == m) { q.pop_back(); }
                q.push_back((h, m, w.0, l.0));
            });
            if m == WM_DPICHANGED {
                let r = &*(l.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
pub fn create_pane(title: &str, kind: crate::pane::Kind, x: i32, y: i32, w: i32, h: i32, min: (i32, i32)) -> Result<HWND> {
    use crate::pane::Kind;
    unsafe {
        let inst = GetModuleHandleW(None)?;
        let cls = w!("LiquidDesktopPane");
        RegisterClassW(&WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(pane_proc), hInstance: inst.into(), lpszClassName: cls, hIcon: app_icon(), ..Default::default() });
        let (ex, st) = match kind {
            Kind::Window => (WS_EX_APPWINDOW, WS_OVERLAPPEDWINDOW),
            Kind::Dialog => (WS_EX_TOPMOST | WS_EX_APPWINDOW, WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX),
            Kind::Popup => (WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, WS_POPUP),
            Kind::Tip => (WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED, WS_POPUP),
        };
        let h = CreateWindowExW(ex | WS_EX_NOREDIRECTIONBITMAP, cls, &HSTRING::from(title), st, x, y, w, h, None, None, inst, None)?;
        PANES.with_borrow_mut(|m| m.insert(h.0 as isize, Info { kind, cap: 0, holes: vec![], min }));
        if matches!(kind, Kind::Window | Kind::Dialog) {
            let m = windows::Win32::UI::Controls::MARGINS { cxLeftWidth: 1, cxRightWidth: 1, cyTopHeight: 1, cyBottomHeight: 1 };
            let _ = DwmExtendFrameIntoClientArea(h, &m);
            let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &2i32 as *const _ as _, 4);
            let _ = SetWindowPos(h, None, x, y, w, 0, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_NOSIZE);
        }
        Ok(h)
    }
}
/// Значок программы: четыре цветных квадрата.
pub fn app_icon() -> HICON {
    thread_local! { static I: std::cell::Cell<HICON> = std::cell::Cell::new(HICON::default()); }
    let i = I.get();
    if !i.is_invalid() { return i; }
    let n = 32i32;
    let mut px = vec![0u8; (n * n * 4) as usize];
    for y in 0..n { for x in 0..n {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        for (k, c) in [[0x4b, 0x7b, 0xff], [0x5a, 0xd1, 0xa0], [0xff, 0xc8, 0x61], [0xff, 0x6b, 0x6b]].iter().enumerate() {
            let (cx, cy) = (2.0 + (k % 2) as f32 * 15.0 + 6.5, 2.0 + (k / 2) as f32 * 15.0 + 6.5);
            let (dx, dy) = (((fx - cx).abs() - 3.5).max(0.0), ((fy - cy).abs() - 3.5).max(0.0));
            let a = (3.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            if a > 0.0 { let o = ((y * n + x) * 4) as usize; for j in 0..3 { px[o + j] = (c[2 - j] as f32 * a) as u8; } px[o + 3] = (a * 255.0) as u8; }
        }
    } }
    unsafe {
        let and = vec![0u8; (n * n / 8) as usize];
        let h = CreateIcon(None, n, n, 1, 32, and.as_ptr(), px.as_ptr()).unwrap_or_default();
        I.set(h);
        h
    }
}
/// Файлы из WM_DROPFILES.
pub fn dropped(w: usize) -> Vec<String> {
    unsafe {
        let d = HDROP(w as *mut _);
        let n = DragQueryFileW(d, u32::MAX, None);
        let v = (0..n).map(|i| { let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1]; let k = DragQueryFileW(d, i, Some(&mut b)); String::from_utf16_lossy(&b[..k as usize]) }).collect();
        DragFinish(d);
        v
    }
}
pub fn accept_files(h: HWND) { unsafe { DragAcceptFiles(h, true) } }

/// Рабочий стол закрыл наши окна (Win+D)? Простой клик по пустому столу его наверх не выносит.
pub fn track_front(wins: &[HWND]) {
    unsafe {
        let Some(&first) = wins.first() else { return };
        let mut c = [0u16; 64];
        let n = GetClassNameW(GetForegroundWindow(), &mut c);
        let shell = matches!(String::from_utf16_lossy(&c[..n as usize]).as_str(), "Progman" | "WorkerW");
        let was = FRONT.load(Relaxed);
        let front = shell && (was || {
            let (d, mut x) = (desktop(), GetWindow(first, GW_HWNDNEXT).ok());
            loop { match x { Some(h) if Some(h) == d => break false, Some(h) => x = GetWindow(h, GW_HWNDNEXT).ok(), None => break d.is_some() } }
        });
        if !front && !was {
            thread_local! { static AT: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) }; }
            if AT.get().is_none_or(|t| t.elapsed().as_secs() >= 1) { AT.set(Some(std::time::Instant::now())); reseat(wins); }
        }
        if front == was { return; }
        FRONT.store(front, Relaxed);
        for h in wins {
            let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            if front { let _ = SetWindowPos(*h, HWND_TOPMOST, 0, 0, 0, 0, f); continue; }
            // сняли «поверх всех» — Windows кладёт окно над обычными; вторым шагом опускаем к столу
            LOWERING.store(true, Relaxed);
            let _ = SetWindowPos(*h, HWND_NOTOPMOST, 0, 0, 0, 0, f);
            LOWERING.store(false, Relaxed);
            let _ = SetWindowPos(*h, HWND_BOTTOM, 0, 0, 0, 0, f);
        }
    }
}

/// Окно-невидимка: прозрачное или служебное (оверлеи, помощники на весь экран). Виджеты оно не закрывает и игрой не считается.
fn ghost(h: HWND) -> bool {
    let (ex, st) = unsafe { (GetWindowLongW(h, GWL_EXSTYLE) as u32, GetWindowLongW(h, GWL_STYLE) as u32) };
    ex & (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP).0 != 0 || (ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 != 0 && ex & WS_EX_APPWINDOW.0 == 0 && st & WS_CAPTION.0 != WS_CAPTION.0)
}
/// Чужие окна, за которыми ничего не видно (без прозрачных и спрятанных системой).
pub fn covers() -> Vec<RECT> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let v = &mut *(l.0 as *mut Vec<RECT>);
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() { return TRUE; }
        if ghost(h) { return TRUE; }
        let mut cloak = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloak as *mut _ as _, 4);
        if cloak != 0 { return TRUE; }
        let mut c = [0u16; 64];
        let n = GetClassNameW(h, &mut c);
        if matches!(String::from_utf16_lossy(&c[..n as usize]).as_str(), "Progman" | "WorkerW" | "LiquidDesktopWidget" | "LiquidDesktopIsland") { return TRUE; }
        let mut q = RECT::default();
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut q as *mut _ as _, 16).is_ok() && q.right - q.left > 100 { v.push(q); }
        TRUE
    }
    let mut v = vec![];
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)); }
    v
}

/// Окно верхнего уровня глазами журнала.
pub struct Top { pub h: HWND, pub class: String, pub exe: String, pub r: RECT, pub shell: bool, pub icons: bool, pub plain: bool, pub solid: bool, pub through: bool, pub topmost: bool, pub front: bool }
impl Top {
    /// Обычную программу не называем: в журнале незачем знать, чем человек занят.
    pub fn name(&self) -> String { if self.plain { "обычной программы".into() } else { format!("[{}] {}", self.class, self.exe) } }
}
pub fn exists(h: HWND) -> bool { unsafe { IsWindow(h).as_bool() } }
/// Показано ли окно и не спрятано ли системой.
pub fn state(h: HWND) -> (bool, u32) {
    let mut c = 0u32;
    unsafe { let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut _ as _, 4); (IsWindowVisible(h).as_bool(), c) }
}
fn exe_of(h: HWND) -> String {
    use windows::Win32::System::Threading::*;
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(h, Some(&mut id));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else { return "?".into() };
        let (mut b, mut n) = ([0u16; 512], 512u32);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        if ok { String::from_utf16_lossy(&b[..n as usize]).rsplit('\\').next().unwrap_or("?").to_string() } else { "?".into() }
    }
}
/// Видимые окна сверху вниз.
pub fn stack() -> Vec<Top> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let v = &mut *(l.0 as *mut Vec<Top>);
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || state(h).1 != 0 { return TRUE; }
        let mut c = [0u16; 64];
        let n = GetClassNameW(h, &mut c);
        let class = String::from_utf16_lossy(&c[..n as usize]);
        let (ex, st) = (GetWindowLongW(h, GWL_EXSTYLE) as u32, GetWindowLongW(h, GWL_STYLE) as u32);
        let mut r = RECT::default();
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, 16).is_err() { let _ = GetWindowRect(h, &mut r); }
        let ours = class.starts_with("LiquidDesktop");
        let shell = matches!(class.as_str(), "Progman" | "WorkerW");
        let plain = !shell && !ours && (ex & WS_EX_APPWINDOW.0 != 0 || st & WS_CAPTION.0 == WS_CAPTION.0 || ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST).0 == 0);
        if r.right > r.left && r.bottom > r.top {
            v.push(Top { h, shell, icons: shell && has_icons(h), plain, solid: !shell && !ours && !ghost(h), through: ex & WS_EX_TRANSPARENT.0 != 0, topmost: ex & WS_EX_TOPMOST.0 != 0, front: GetForegroundWindow() == h, exe: String::new(), class, r });
        }
        TRUE
    }
    let mut v: Vec<Top> = vec![];
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)); }
    // имя программы нужно только большим служебным окнам
    for t in &mut v { if !t.plain && t.r.right - t.r.left > 400 { t.exe = exe_of(t.h); } }
    v
}

#[derive(Clone, Copy)]
pub struct Mon { pub all: RECT, pub work: RECT, pub scale: f32 }
pub fn monitors() -> Vec<Mon> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut i).as_bool() {
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            (*(l.0 as *mut Vec<Mon>)).push(Mon { all: i.rcMonitor, work: i.rcWork, scale: x as f32 / 96.0 });
        }
        TRUE
    }
    let mut v = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize)); }
    v
}
/// Монитор под точкой, а если она мимо всех — ближайший.
pub fn monitor_at(v: &[Mon], x: i32, y: i32) -> Mon {
    let far = |r: &RECT| { let d = |p: i32, a: i32, b: i32| (a - p).max(p - b + 1).max(0) as i64; d(x, r.left, r.right).pow(2) + d(y, r.top, r.bottom).pow(2) };
    *v.iter().min_by_key(|m| far(&m.all)).expect("нет ни одного монитора")
}

pub fn open(uri: &str) { unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(uri), None, None, SW_SHOWNORMAL); } }
/// Запустить программу или системную страницу с параметрами.
pub fn launch(file: &str, params: &str) -> bool {
    let p = HSTRING::from(params);
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(file), if params.is_empty() { PCWSTR::null() } else { PCWSTR(p.as_ptr()) }, None, SW_SHOWNORMAL).0 as isize > 32 }
}

// ---------- буфер обмена ----------
pub fn clipboard_text() -> Option<String> {
    unsafe {
        let secret = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        if IsClipboardFormatAvailable(secret).is_ok() || IsClipboardFormatAvailable(13).is_err() { return None; }
        OpenClipboard(None).ok()?;
        let t = GetClipboardData(13).ok().and_then(|h| {
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() { return None; }
            let max = GlobalSize(g) / 2;
            let s = std::slice::from_raw_parts(p, max);
            let t = String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(max)]);
            let _ = GlobalUnlock(g);
            Some(t)
        });
        let _ = CloseClipboard();
        t
    }
}
pub fn set_clipboard(s: &str) -> bool {
    unsafe {
        if OpenClipboard(None).is_err() { return false; }
        let u: Vec<u16> = s.encode_utf16().chain([0]).collect();
        let ok = EmptyClipboard().is_ok() && GlobalAlloc(GMEM_MOVEABLE, u.len() * 2).is_ok_and(|g| {
            let p = GlobalLock(g) as *mut u16;
            if p.is_null() { return false; }
            std::ptr::copy_nonoverlapping(u.as_ptr(), p, u.len());
            let _ = GlobalUnlock(g);
            SetClipboardData(13, HANDLE(g.0)).is_ok()
        });
        let _ = CloseClipboard();
        ok
    }
}

// ---------- меню и значок у часов ----------
/// Flag — включатель: в каталоге он станет тумблером.
pub enum Menu { Item(String, bool, u32), Flag(String, bool, u32), Sub(String, Vec<Menu>), Off(String), Line }
pub fn dark_menus() {
    // тёмные меню Windows: функция без имени, №135 в uxtheme (SetPreferredAppMode), 1 — как в системе
    unsafe {
        if let Ok(m) = LoadLibraryW(w!("uxtheme.dll")) {
            if let Some(f) = GetProcAddress(m, PCSTR(135 as *const u8)) {
                let f: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
                f(1);
            }
        }
    }
}
unsafe fn build(v: &[Menu]) -> Result<HMENU> {
    let m = CreatePopupMenu()?;
    for i in v {
        match i {
            Menu::Item(t, on, id) | Menu::Flag(t, on, id) => AppendMenuW(m, if *on { MF_CHECKED } else { MF_STRING }, *id as usize, &HSTRING::from(t.as_str()))?,
            Menu::Sub(t, s) => AppendMenuW(m, MF_POPUP, build(s)?.0 as usize, &HSTRING::from(t.as_str()))?,
            Menu::Off(t) => AppendMenuW(m, MF_GRAYED, 0, &HSTRING::from(t.as_str()))?,
            Menu::Line => AppendMenuW(m, MF_SEPARATOR, 0, None)?,
        }
    }
    Ok(m)
}
pub fn menu(h: HWND, v: &[Menu]) -> u32 {
    unsafe {
        let Ok(m) = build(v) else { return 0 };
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(h); // иначе меню не закроется кликом мимо
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, h, None);
        let _ = DestroyMenu(m);
        id.0 as u32
    }
}
/// Программа впереди занимает весь монитор (игра, видео).
pub fn game(mons: &[Mon]) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        let mut c = [0u16; 64];
        let n = GetClassNameW(h, &mut c);
        if h.is_invalid() || matches!(String::from_utf16_lossy(&c[..n as usize]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "XamlExplorerHostIslandWindow" | "LiquidDesktopWidget" | "LiquidDesktopPane" | "LiquidDesktopIsland") { return false; }
        let mut r = RECT::default();
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TRANSPARENT.0 != 0 || ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 != 0 && ex & WS_EX_APPWINDOW.0 == 0 { return false; } // оверлей, а не игра
        if GetWindowRect(h, &mut r).is_err() || GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 { return false; }
        mons.iter().any(|m| r.left <= m.all.left && r.top <= m.all.top && r.right >= m.all.right && r.bottom >= m.all.bottom)
    }
}
pub fn iconic(h: HWND) -> bool { unsafe { IsIconic(h).as_bool() } }
pub fn zoomed(h: HWND) -> bool { unsafe { IsZoomed(h).as_bool() } }
pub fn minimize(h: HWND) { unsafe { let _ = ShowWindow(h, SW_MINIMIZE); } }
pub fn maximize(h: HWND) { unsafe { let _ = ShowWindow(h, if zoomed(h) { SW_RESTORE } else { SW_SHOWMAXIMIZED }); } }
/// Вынести своё окно вперёд, развернув из панели задач.
pub fn front(h: HWND) { unsafe { if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); } let _ = SetForegroundWindow(h); } }
pub fn close(h: HWND) { unsafe { let _ = PostMessageW(h, WM_CLOSE, None, None); } }
/// Снимок куска экрана.
pub fn grab(r: RECT) -> Option<crate::paint::Pic> {
    use windows::Win32::Graphics::Gdi::*;
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    unsafe {
        let s = GetDC(None);
        let d = CreateCompatibleDC(s);
        let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let out = CreateDIBSection(d, &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok().and_then(|b| {
            let old = SelectObject(d, b);
            let ok = BitBlt(d, 0, 0, w, h, s, r.left, r.top, SRCCOPY).is_ok();
            let _ = GdiFlush();
            let mut px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
            px.chunks_exact_mut(4).for_each(|c| c[3] = 255);
            SelectObject(d, old);
            let _ = DeleteObject(b);
            ok.then_some(crate::paint::Pic { w: w as u32, h: h as u32, px })
        });
        let _ = DeleteDC(d);
        ReleaseDC(None, s);
        out
    }
}
pub fn rect(h: HWND) -> RECT { let mut r = RECT::default(); unsafe { let _ = GetWindowRect(h, &mut r); } r }
pub fn tray_text(h: HWND, t: &str) { tray_do(h, NIM_MODIFY, t, None) }
/// Всплывающее уведомление у часов.
pub fn notify(h: HWND, title: &str, text: &str) { tray_do(h, NIM_MODIFY, "", Some((title, text))) }
fn tray_do(h: HWND, what: NOTIFY_ICON_MESSAGE, tip: &str, note: Option<(&str, &str)>) {
    unsafe {
        let mut d = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, ..Default::default() };
        if !tip.is_empty() { d.uFlags |= NIF_TIP; for (a, b) in d.szTip.iter_mut().take(127).zip(tip.encode_utf16()) { *a = b; } }
        if let Some((a, b)) = note { d.uFlags |= NIF_INFO; for (x, y) in d.szInfoTitle.iter_mut().take(63).zip(a.encode_utf16()) { *x = y; } for (x, y) in d.szInfo.iter_mut().take(255).zip(b.encode_utf16()) { *x = y; } }
        let _ = Shell_NotifyIconW(what, &d);
    }
}
pub fn tray(h: HWND, add: bool) { tray_icon(h, add, app_icon(), "Liquid Desktop") }
pub fn tray_icon(h: HWND, add: bool, icon: HICON, tip: &str) {
    unsafe {
        let mut d = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY, hIcon: icon, ..Default::default() };
        for (a, b) in d.szTip.iter_mut().take(127).zip(tip.encode_utf16()) { *a = b; }
        let _ = Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &d);
    }
}

#[cfg(test)]
mod desk_test {
    use super::*;
    thread_local! { pub static FAKE: std::cell::Cell<Option<isize>> = const { std::cell::Cell::new(None) }; }
    unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(h, m, w, l) }
    /// Стол Windows 10 с живыми обоями, понарошку и за краем экрана: ярлыки в WorkerW, под ним WorkerW с обоями, ниже Progman.
    #[test]
    fn overlay_is_not_a_cover() {
        unsafe {
            let inst = GetModuleHandleW(None).unwrap();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), hInstance: inst.into(), lpszClassName: w!("LiquidFakeOverlay"), ..Default::default() });
            let make = |ex| { let h = CreateWindowExW(ex, w!("LiquidFakeOverlay"), w!("t"), WS_POPUP, -9000, -9000, 300, 300, None, None, inst, None).unwrap(); let _ = ShowWindow(h, SW_SHOWNOACTIVATE); h };
            let has = || covers().iter().any(|r| r.left == -9000 && r.top == -9000);
            let a = make(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST);
            assert!(!has(), "служебное окно не закрывает виджеты");
            let b = make(WS_EX_APPWINDOW);
            assert!(has(), "обычное окно закрывает");
            for h in [a, b] { let _ = DestroyWindow(h); }
        }
    }
    #[test]
    fn split_desktop() {
        unsafe {
            let inst = GetModuleHandleW(None).unwrap();
            for c in [w!("WorkerW"), w!("SHELLDLL_DefView"), w!("LiquidFakeProgman")] { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), hInstance: inst.into(), lpszClassName: c, ..Default::default() }); }
            let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let top = |c| { let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, c, w!("t"), WS_POPUP, -9000, -9000, 300, 300, None, None, inst, None).unwrap(); let _ = ShowWindow(h, SW_SHOWNOACTIVATE); let _ = SetWindowPos(h, HWND_TOP, 0, 0, 0, 0, f); h };
            let icons = |p| CreateWindowExW(Default::default(), w!("SHELLDLL_DefView"), w!(""), WS_CHILD, 0, 0, 10, 10, p, None, inst, None).unwrap();
            let prog = top(w!("LiquidFakeProgman"));
            FAKE.set(Some(prog.0 as isize));
            let one = icons(prog);
            assert_eq!((desktop(), backdrop()), (Some(prog), Some(prog)));
            let w = create("t", -9000, -9000, 100, 100).unwrap();
            let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
            reseat(&[w]);
            assert!(over_desk(w, prog));
            // включились живые обои: ярлыки уехали, виджет оказался под обоями
            DestroyWindow(one).unwrap();
            let (wall, ico) = (top(w!("WorkerW")), top(w!("WorkerW")));
            icons(ico);
            assert_eq!((desktop(), backdrop()), (Some(ico), Some(wall)));
            assert!(!over_desk(w, ico), "проверка бессмысленна: виджет и так сверху");
            reseat(&[w]);
            assert!(over_desk(w, ico) && over_desk(ico, wall) && over_desk(wall, prog));
            // и новый виджет сразу встаёт поверх
            let n = create("t", -9000, -9000, 100, 100).unwrap();
            let _ = ShowWindow(n, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(n, HWND_BOTTOM, 0, 0, 0, 0, f);
            assert!(over_desk(n, ico));
            for h in [n, w, ico, wall, prog] { let _ = DestroyWindow(h); }
            FAKE.set(None);
        }
    }
}
