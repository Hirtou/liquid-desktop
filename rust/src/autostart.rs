//! «Запускать с Windows»: запись Run и задача Планировщика (она стартует раньше). Имена те же, что у версии на Python, — двух автозапусков не бывает.
use std::os::windows::process::CommandExt;
use windows::core::*;
use windows::Win32::System::Registry::*;

pub const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const TASK: &str = "LiquidDesktop Widgets";
pub fn command(name: &str) -> Option<String> { crate::sys::reg_text(HKEY_CURRENT_USER, RUN, name) }
fn exe() -> String { std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned() }
/// Что записано: None — ничего, Some(true) — эта программа, Some(false) — другая (версия на Python).
pub fn state() -> Option<bool> { command("DesktopWidgets").map(|c| c.to_lowercase().contains(&exe().to_lowercase())) }
pub fn write(name: &str, value: Option<&str>) {
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(RUN), 0, KEY_SET_VALUE, &mut k).is_err() { return; }
        match value {
            Some(v) => { let u: Vec<u8> = v.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()).collect(); let _ = RegSetValueExW(k, &HSTRING::from(name), 0, REG_SZ, Some(&u)); }
            None => { let _ = RegDeleteValueW(k, &HSTRING::from(name)); }
        }
        let _ = RegCloseKey(k);
    }
}
pub fn quiet(file: &str, args: &[&str]) -> bool { std::process::Command::new(file).args(args).creation_flags(0x0800_0000).output().is_ok_and(|o| o.status.success()) }
/// Папка программы, строчными, с «\\» на конце — узнать свои записи.
pub fn home() -> String { std::env::current_exe().ok().and_then(|e| e.parent().map(|p| format!("{}\\", p.to_string_lossy().trim_end_matches('\\').to_lowercase()))).unwrap_or_default() }
/// Записи автозапуска, ведущие в эту папку (там могла стоять версия на Python), — на эту программу. Чужие не трогаем.
pub fn adopt() {
    let own = |n: &str| command(n).is_some_and(|c| c.to_lowercase().contains(&home()));
    if own("DesktopWidgets") { set(true); }
    if own("DynamicIsland") { write("DynamicIsland", Some(&format!("\"{}\" --island", exe()))); }
}
pub fn set(on: bool) {
    let e = exe();
    write("DesktopWidgets", on.then(|| format!("\"{e}\" --tray")).as_deref());
    std::thread::spawn(move || {
        if !on { quiet("schtasks", &["/Delete", "/TN", TASK, "/F"]); return; }
        let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let v = |n: &str| std::env::var(n).unwrap_or_default();
        let user = esc(format!("{}\\{}", v("USERDOMAIN"), v("USERNAME")).trim_start_matches('\\'));
        let dir = std::path::Path::new(&e).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let xml = format!(r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
 <RegistrationInfo><Description>Liquid Desktop: widgets at sign-in</Description></RegistrationInfo>
 <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
 <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
 <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
 <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>4</Priority><Enabled>true</Enabled></Settings>
 <Actions Context="Author"><Exec><Command>{}</Command><Arguments>--tray</Arguments><WorkingDirectory>{}</WorkingDirectory></Exec></Actions>
</Task>"#, esc(&e), esc(&dir));
        let path = std::env::temp_dir().join("liquid_desktop_task.xml");
        let u: Vec<u8> = [0xff, 0xfe].into_iter().chain(xml.encode_utf16().flat_map(|c| c.to_le_bytes())).collect();
        if std::fs::write(&path, u).is_err() { return; }
        if !quiet("schtasks", &["/Create", "/TN", TASK, "/XML", &path.to_string_lossy(), "/F"]) { crate::log::line("автозапуск: задача Планировщика не создана — остаётся запись Run"); }
        let _ = std::fs::remove_file(path);
    });
}
