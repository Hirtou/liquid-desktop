//! Окошки с вопросами: строка текста, выбор из списка, файлы. Каждое — в своём потоке, виджеты не замирают;
//! ответ приходит виджету в answer(id, текст).
use std::cell::RefCell;
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Answer { pub key: String, pub id: u32, pub text: String }
static DONE: Mutex<Vec<Answer>> = Mutex::new(vec![]);
pub fn answers() -> Vec<Answer> { std::mem::take(&mut *DONE.lock().unwrap()) }
fn done(key: String, id: u32, text: String) { DONE.lock().unwrap().push(Answer { key, id, text }); crate::bg::wake(); }

struct St { input: HWND, list: bool, ok: Option<String>, closed: bool, back: HBRUSH, field: HBRUSH }
thread_local! { static ST: RefCell<Option<St>> = const { RefCell::new(None) }; }
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_COMMAND if matches!(w.0 & 0xffff, 1 | 2) || (w.0 >> 16 == LBN_DBLCLK as usize && w.0 & 0xffff == 10) => {
            ST.with_borrow_mut(|s| if let Some(s) = s {
                if w.0 & 0xffff != 2 {
                    s.ok = Some(if s.list { SendMessageW(s.input, LB_GETCURSEL, WPARAM(0), LPARAM(0)).0.to_string() } else {
                        let mut b = vec![0u16; GetWindowTextLengthW(s.input) as usize + 1];
                        let n = GetWindowTextW(s.input, &mut b);
                        String::from_utf16_lossy(&b[..n as usize])
                    });
                }
                s.closed = true;
            });
            LRESULT(0)
        }
        WM_CLOSE => { ST.with_borrow_mut(|s| if let Some(s) = s { s.closed = true }); LRESULT(0) }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN => {
            let dc = HDC(w.0 as *mut _);
            SetTextColor(dc, COLORREF(0xf0eded));
            ST.with_borrow(|s| s.as_ref().map(|s| {
                let field = m == WM_CTLCOLOREDIT || m == WM_CTLCOLORLISTBOX;
                SetBkColor(dc, COLORREF(if field { 0x352e2b } else { 0x241f1d }));
                LRESULT(if field { s.field.0 } else { s.back.0 } as isize)
            })).unwrap_or(LRESULT(0))
        }
        WM_ERASEBKGND => {
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            ST.with_borrow(|s| if let Some(s) = s { FillRect(HDC(w.0 as *mut _), &r, s.back); });
            LRESULT(1)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
/// Окно с подписью и полем (или списком). None — отменили.
fn dialog(title: &str, label: &str, value: &str, secret: bool, items: Option<&[String]>) -> Option<String> {
    unsafe {
        let inst = GetModuleHandleW(None).ok()?;
        let cls = w!("LiquidDesktopAsk");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: cls, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
        let mut cur = POINT::default();
        let _ = GetCursorPos(&mut cur);
        let mon = crate::win::monitor_at(&crate::win::monitors(), cur.x, cur.y);
        let k = |v: i32| (v as f32 * mon.scale) as i32;
        let font = CreateFontW(-k(15), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI"));
        // высота подписи — по тексту
        let mut t: Vec<u16> = label.encode_utf16().collect();
        let dc = GetDC(None);
        let old = SelectObject(dc, font);
        let mut q = RECT { right: k(420), ..Default::default() };
        DrawTextW(dc, &mut t, &mut q, DT_CALCRECT | DT_WORDBREAK);
        SelectObject(dc, old);
        ReleaseDC(None, dc);
        let (lh, fh) = (q.bottom + 2, if items.is_some() { k(180) } else { k(30) });
        let (w, h) = (k(460), k(20) + lh + k(12) + fh + k(16) + k(32) + k(18));
        let style = WS_CAPTION | WS_SYSMENU | WS_POPUP;
        let mut f = RECT { left: 0, top: 0, right: w, bottom: h };
        let _ = AdjustWindowRect(&mut f, style, false);
        let (fw, fh2) = (f.right - f.left, f.bottom - f.top);
        ST.set(Some(St { input: HWND::default(), list: items.is_some(), ok: None, closed: false, back: CreateSolidBrush(COLORREF(0x241f1d)), field: CreateSolidBrush(COLORREF(0x352e2b)) }));
        let win = CreateWindowExW(WS_EX_TOPMOST | WS_EX_DLGMODALFRAME, cls, &HSTRING::from(title), style, (mon.work.left + mon.work.right - fw) / 2, (mon.work.top + mon.work.bottom - fh2) / 2, fw, fh2, None, None, inst, None).ok()?;
        let _ = DwmSetWindowAttribute(win, DWMWA_USE_IMMERSIVE_DARK_MODE, &1i32 as *const _ as _, 4);
        let child = |cls: PCWSTR, text: &str, st: u32, x: i32, y: i32, w: i32, h: i32, id: usize| {
            let c = CreateWindowExW(WINDOW_EX_STYLE(0), cls, &HSTRING::from(text), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(st), x, y, w, h, win, HMENU(id as *mut _), inst, None).unwrap_or_default();
            SendMessageW(c, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
            c
        };
        child(w!("STATIC"), label, 0, k(20), k(20), k(420), lh, 100);
        let y = k(20) + lh + k(12);
        let input = if let Some(v) = items {
            let c = child(w!("LISTBOX"), "", WS_TABSTOP.0 | WS_VSCROLL.0 | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32, k(20), y, k(420), fh, 10);
            for i in v { let s = HSTRING::from(i.as_str()); SendMessageW(c, LB_ADDSTRING, WPARAM(0), LPARAM(s.as_ptr() as isize)); }
            SendMessageW(c, LB_SETCURSEL, WPARAM(0), LPARAM(0));
            c
        } else {
            let c = child(w!("EDIT"), value, WS_TABSTOP.0 | (ES_AUTOHSCROLL | if secret { ES_PASSWORD } else { 0 }) as u32, k(20), y, k(420), fh, 10);
            SendMessageW(c, 0x00D3, WPARAM(3), LPARAM((k(8) | k(8) << 16) as isize)); // EM_SETMARGINS
            SendMessageW(c, 0x00B1, WPARAM(0), LPARAM(-1)); // EM_SETSEL — выделить всё
            c
        };
        ST.with_borrow_mut(|s| s.as_mut().unwrap().input = input);
        let y = y + fh + k(16);
        let _ = windows::Win32::UI::Controls::SetWindowTheme(input, w!("DarkMode_Explorer"), None);
        for (t, id, x) in [("OK", 1usize, 230), (crate::config::word("Отмена").as_str(), 2, 340)] {
            let b = child(w!("BUTTON"), t, WS_TABSTOP.0 | if id == 1 { BS_DEFPUSHBUTTON } else { BS_PUSHBUTTON } as u32, k(x), y, k(100), k(32), id);
            let _ = windows::Win32::UI::Controls::SetWindowTheme(b, w!("DarkMode_Explorer"), None);
        }
        let _ = ShowWindow(win, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(win);
        let _ = SetFocus(input);
        let mut m = MSG::default();
        while !ST.with_borrow(|s| s.as_ref().is_none_or(|s| s.closed)) && GetMessageW(&mut m, None, 0, 0).as_bool() {
            if !IsDialogMessageW(win, &m).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
        }
        let _ = DestroyWindow(win);
        let s = ST.take()?;
        let _ = DeleteObject(font);
        let _ = DeleteObject(s.back);
        let _ = DeleteObject(s.field);
        s.ok
    }
}
fn spawn(f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        f();
    });
}
pub fn text(key: &str, id: u32, title: &str, label: &str, value: &str, secret: bool) {
    let (key, title, label, value) = (key.to_string(), title.to_string(), label.to_string(), value.to_string());
    spawn(move || if let Some(t) = dialog(&title, &label, &value, secret, None) { done(key, id, t) });
}
/// Ответ — номер строки.
pub fn pick(key: &str, id: u32, title: &str, label: &str, items: Vec<String>) {
    let (key, title, label) = (key.to_string(), title.to_string(), label.to_string());
    spawn(move || if let Some(t) = dialog(&title, &label, "", false, Some(&items)) { done(key, id, t) });
}
pub fn info(title: &str, text: &str) {
    let (title, text) = (HSTRING::from(title), HSTRING::from(text));
    spawn(move || unsafe { MessageBoxW(None, &text, &title, MB_OK | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND); });
}
/// Да/нет; «да» придёт ответом "1".
pub fn yes(key: &str, id: u32, title: &str, text: &str) {
    let (key, title, text) = (key.to_string(), HSTRING::from(title), HSTRING::from(text));
    spawn(move || unsafe { if MessageBoxW(None, &text, &title, MB_YESNO | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND) == IDYES { done(key, id, "1".into()) } });
}
/// Файлы (пути через перевод строки) или папка.
pub fn files(key: &str, id: u32, title: &str, name: &str, mask: &str, many: bool, folder: bool) {
    let (key, title, name, mask) = (key.to_string(), HSTRING::from(title), HSTRING::from(name), HSTRING::from(mask));
    spawn(move || unsafe {
        let r = (|| -> Result<String> {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetTitle(&title)?;
            let mut o = d.GetOptions()? | FOS_FORCEFILESYSTEM;
            if many { o |= FOS_ALLOWMULTISELECT; }
            if folder { o |= FOS_PICKFOLDERS; } else if !mask.is_empty() { d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(mask.as_ptr()) }])?; }
            d.SetOptions(o)?;
            d.Show(None)?;
            let v = d.GetResults()?;
            let mut out = vec![];
            for i in 0..v.GetCount()? {
                let p = v.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                out.push(p.to_string().unwrap_or_default());
                CoTaskMemFree(Some(p.0 as _));
            }
            Ok(out.join("\n"))
        })();
        if let Ok(t) = r { if !t.is_empty() { done(key, id, t) } }
    });
}
