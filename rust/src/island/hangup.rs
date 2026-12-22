//! Сбросить звонок: найти в окне программы кнопку «Отключиться» и нажать её, как это делает экранный диктор.
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn names(exe: &str) -> &'static [&'static str] {
    match exe {
        "discord" | "discordptb" | "discordcanary" => &["Отключиться", "Disconnect", "Покинуть звонок", "Leave Call", "Завершить звонок", "End Call"],
        "telegram" | "ayugram" => &["Завершить звонок", "Положить трубку", "End call", "Hang up", "Покинуть", "Leave"],
        "ms-teams" | "teams" => &["Покинуть", "Leave", "Завершить звонок", "Hang up"],
        "skype" => &["Завершить звонок", "End call", "Hang up"],
        "whatsapp" | "viber" => &["Завершить звонок", "End call"],
        "zoom" => &["Выйти из конференции", "Leave meeting", "End", "Leave"],
        _ => &[],
    }
}
fn windows_of(exe: &str) -> Vec<HWND> {
    struct S(Vec<u32>, Vec<HWND>);
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let s = &mut *(l.0 as *mut S);
        let mut p = 0;
        GetWindowThreadProcessId(h, Some(&mut p));
        if s.0.contains(&p) && GetWindowTextLengthW(h) > 0 && GetWindow(h, GW_OWNER).map_or(true, |o| o.is_invalid()) { s.1.push(h); }
        TRUE
    }
    let mut s = S(super::sense::pids(&[exe]), vec![]);
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut s as *mut S as isize));
        s.1.sort_by_key(|h| !(IsWindowVisible(*h).as_bool() && !IsIconic(*h).as_bool()));
    }
    s.1
}
unsafe fn press(exe: &str) -> Result<Option<String>> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let u: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
    let button = u.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ButtonControlTypeId.0))?;
    for h in windows_of(exe) {
        let (hidden, iconic) = (!IsWindowVisible(h).as_bool(), IsIconic(h).as_bool());
        if hidden || iconic { let _ = ShowWindow(h, SW_SHOWNOACTIVATE); }
        let found = (|| -> Result<Option<String>> {
            let end = Instant::now() + Duration::from_secs(3);
            while Instant::now() < end {
                let v = u.ElementFromHandle(h)?.FindAll(TreeScope_Descendants, &button)?;
                let n = v.Length()?;
                let mut by: HashMap<String, IUIAutomationElement> = HashMap::new();
                for i in 0..n { let e = v.GetElement(i)?; by.entry(e.CurrentName()?.to_string()).or_insert(e); }
                for name in names(exe) {
                    if let Some(b) = by.get(*name) {
                        b.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke()?;
                        std::thread::sleep(Duration::from_millis(300));
                        return Ok(Some(name.to_string()));
                    }
                }
                if n > 5 { break; }
                std::thread::sleep(Duration::from_millis(250));
            }
            Ok(None)
        })();
        if hidden { let _ = ShowWindow(h, SW_HIDE); } else if iconic { let _ = ShowWindow(h, SW_SHOWMINNOACTIVE); }
        if let Some(n) = found? { return Ok(Some(n)); }
    }
    Ok(None)
}
static BUSY: AtomicBool = AtomicBool::new(false);
/// done — какую кнопку нажали (None — не нашли).
pub fn hang_up(exe: String, done: impl FnOnce(Option<String>) + Send + 'static) {
    if BUSY.swap(true, SeqCst) { return; }
    std::thread::spawn(move || {
        let r = unsafe { press(&exe) }.unwrap_or_else(|e| { crate::log::line(&format!("сброс звонка: {e}")); None });
        BUSY.store(false, SeqCst);
        done(r);
    });
}
