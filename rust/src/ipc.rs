//! Связь с островом и со второй копией программы: именованный канал, как у версии на Python (те же имена и команды).
use crate::app::App;
use std::sync::Mutex;
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;

pub const WIDGETS: &str = "DesktopWidgets-Liquid";
static IN: Mutex<Vec<String>> = Mutex::new(vec![]);
pub fn take() -> Vec<String> { std::mem::take(&mut *IN.lock().unwrap()) }
fn path(name: &str) -> HSTRING { HSTRING::from(format!(r"\\.\pipe\{name}")) }

pub fn listen(name: &'static str) {
    std::thread::spawn(move || unsafe {
        loop {
            let h = CreateNamedPipeW(&path(name), PIPE_ACCESS_INBOUND, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, 0, 65536, 0, None);
            if h == INVALID_HANDLE_VALUE { crate::log::line("канал связи не открылся"); std::thread::sleep(std::time::Duration::from_secs(5)); continue; }
            if ConnectNamedPipe(h, None).is_ok() || GetLastError() == ERROR_PIPE_CONNECTED {
                let mut all = vec![];
                let mut b = [0u8; 4096];
                let mut n = 0;
                while ReadFile(h, Some(&mut b), Some(&mut n), None).is_ok() && n > 0 && all.len() < 1 << 20 { all.extend_from_slice(&b[..n as usize]); }
                let s = String::from_utf8_lossy(&all).trim().to_string();
                if !s.is_empty() { IN.lock().unwrap().push(s); crate::bg::wake(); }
            }
            let _ = DisconnectNamedPipe(h);
            let _ = CloseHandle(h);
        }
    });
}
/// Запущена ли программа с таким каналом.
pub fn alive(name: &str) -> bool { unsafe { WaitNamedPipeW(&path(name), 1).as_bool() || GetLastError() != ERROR_FILE_NOT_FOUND } }
/// Отправить команду. true — дошла.
pub fn send(name: &str, data: &str) -> bool {
    use std::io::Write;
    for _ in 0..20 {
        match std::fs::OpenOptions::new().write(true).open(format!(r"\\.\pipe\{name}")) {
            Ok(mut f) => return f.write_all(data.as_bytes()).is_ok(),
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(_) => return false,
        }
    }
    false
}

/// Выполнить команду (от острова, второй копии, ярлыка).
pub fn run(app: &mut App, cmd: &str) {
    let (head, rest) = cmd.split_once(' ').unwrap_or((cmd, ""));
    match (head, rest) {
        ("ping" | "snap" | "edit" | "pin", _) => {}
        ("cfg", _) => {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(rest) else { return };
            let (Some(sec), Some(set)) = (v["section"].as_str(), v["set"].as_object()) else { return };
            for (k, x) in set { if x.is_null() { app.st.unset(sec, k); } else { app.st.set(sec, k, x.clone()); } }
            app.st.save();
            if sec == "app" { app.restyle(); }
            if let Some(i) = app.find(sec) { app.touched(i); }
        }
        ("theme", "auto" | "dark" | "light") => { app.st.set("app", "theme", rest.into()); app.st.save(); app.restyle(); }
        ("snowfall", "on" | "off") => app.snow.paused = rest == "off",
        ("update", _) => crate::update::go(app), // то же, что кнопка «Обновить до…»
        ("section", _) => crate::catalog::open(app, Some(rest)),
        _ => crate::catalog::open(app, None),
    }
}
