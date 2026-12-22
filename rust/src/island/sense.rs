//! Что происходит на ПК: кто слушает микрофон, идёт ли звонок и кто говорит, раскладка, уведомления других программ.
use crate::config::Words;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::GetLocaleInfoW;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows::Win32::UI::WindowsAndMessaging::*;

type AppInfo = (&'static str, &'static str, u32, Option<&'static str>);
const CALLS: [AppInfo; 11] = [
    ("discord", "Discord", 0x5865F2, Some("discord://")), ("discordptb", "Discord", 0x5865F2, Some("discordptb://")), ("discordcanary", "Discord", 0x5865F2, Some("discordcanary://")),
    ("telegram", "Telegram", 0x2AABEE, Some("tg://")), ("ayugram", "Telegram", 0x2AABEE, Some("tg://")), ("zoom", "Zoom", 0x2D8CFF, None), ("ms-teams", "Teams", 0x6264A7, Some("msteams:")),
    ("teams", "Teams", 0x6264A7, Some("msteams:")), ("skype", "Skype", 0x00AFF0, Some("skype:")), ("whatsapp", "WhatsApp", 0x25D366, Some("whatsapp:")), ("viber", "Viber", 0x7360F2, Some("viber:")),
];
const NICE: [(&str, &str); 12] = [("msedge", "Edge"), ("chrome", "Chrome"), ("firefox", "Firefox"), ("opera", "Opera"), ("browser", "Яндекс Браузер"), ("obs64", "OBS"), ("obs32", "OBS"), ("steamwebhelper", "Steam"),
    ("medal", "Medal"), ("nvidia overlay", "NVIDIA"), ("windowscamera", "Камера"), ("windowssoundrecorder", "Диктофон")];
#[derive(Clone, Debug, PartialEq)]
pub struct Call { pub app: String, pub color: u32, pub open: Option<&'static str>, pub since: f64, pub exe: String }
#[derive(Clone, Default)]
pub struct Note { pub app: String, pub color: u32, pub open: Option<&'static str>, pub title: String, pub text: String, pub image: Option<String> }
#[derive(Clone, Default)]
pub struct State { pub mic: Vec<String>, pub cam: Vec<String>, pub call: Option<Call>, pub them: f32, pub me: f32, pub notes: Vec<Note> }

fn cap(s: &str) -> String { let mut c = s.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }
/// Номера процессов с такими именами (без .exe, маленькими буквами).
pub fn pids(names: &[&str]) -> Vec<u32> {
    let mut v = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(s, &mut e).is_ok();
        while ok {
            let n = String::from_utf16_lossy(&e.szExeFile[..e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0)]).to_lowercase();
            if names.contains(&n.strip_suffix(".exe").unwrap_or(&n)) { v.push(e.th32ProcessID); }
            ok = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    v
}
pub fn exe_of(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut b = [0u16; 520];
        let mut n = 520;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(h);
        if !ok { return String::new(); }
        let p = String::from_utf16_lossy(&b[..n as usize]);
        let f = p.rsplit('\\').next().unwrap_or("").to_lowercase();
        f.strip_suffix(".exe").unwrap_or(&f).to_string()
    }
}
fn devices() -> Result<IMMDeviceEnumerator> { unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } }
/// Сеансы звука устройства: (программа, сеанс).
fn sessions(m: &IAudioSessionManager2, active: bool) -> Result<Vec<(u32, IAudioSessionControl2)>> {
    let mut v = vec![];
    unsafe {
        let e = m.GetSessionEnumerator()?;
        for i in 0..e.GetCount()? {
            let c = e.GetSession(i)?;
            if active && c.GetState()? != AudioSessionStateActive { continue; }
            let c: IAudioSessionControl2 = c.cast()?;
            let pid = c.GetProcessId().unwrap_or(0);
            if pid != 0 && pid != GetCurrentProcessId() { v.push((pid, c)); }
        }
    }
    Ok(v)
}
struct Privacy { mans: Vec<IAudioSessionManager2>, at: Option<Instant>, since: HashMap<String, (f64, f64)>, saved: Value, saved_at: f64, names: HashMap<u32, String> }
fn saved_path() -> std::path::PathBuf { std::env::temp_dir().join("island_call.json") }
impl Privacy {
    fn new() -> Privacy {
        Privacy { mans: vec![], at: None, since: HashMap::new(), saved: std::fs::read_to_string(saved_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null), saved_at: 0.0, names: HashMap::new() }
    }
    fn recording(&mut self) -> Result<Vec<String>> {
        if self.at.is_none_or(|t| t.elapsed().as_secs() > 10) {
            self.at = Some(Instant::now());
            unsafe {
                let c = devices()?.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
                self.mans = (0..c.GetCount()?).filter_map(|i| c.Item(i).ok()?.Activate(CLSCTX_ALL, None).ok()).collect();
            }
        }
        let mut out = vec![];
        for m in &self.mans {
            match sessions(m, true) {
                Ok(v) => for (pid, _) in v {
                    if self.names.len() > 500 { self.names.clear(); }
                    let n = self.names.entry(pid).or_insert_with(|| exe_of(pid)).clone();
                    if !n.is_empty() && !out.contains(&n) { out.push(n); }
                },
                Err(_) => self.at = None,
            }
        }
        Ok(out)
    }
    fn read(&mut self, w: &Words) -> (Vec<String>, Option<Call>) {
        let now = crate::time::unix();
        for e in self.recording().unwrap_or_default() {
            let start = self.since.get(&e).map(|s| s.0).unwrap_or_else(|| {
                let o = &self.saved[&e]; // остров перезапустили посреди звонка — счёт идёт дальше
                match (o[0].as_f64(), o[1].as_f64()) { (Some(a), Some(b)) if now - b < 60.0 => a, _ => now }
            });
            self.since.insert(e, (start, now));
        }
        self.since.retain(|_, v| now - v.1 <= 4.0);
        let mut v: Vec<_> = self.since.iter().map(|(e, s)| (s.0, e.clone())).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut mic, mut call) = (vec![], None);
        for (start, e) in v {
            let c = CALLS.iter().find(|c| c.0 == e);
            let n = c.map(|c| c.1.to_string()).or_else(|| NICE.iter().find(|n| n.0 == e).map(|n| w.tr(n.1))).unwrap_or_else(|| if e == "xboxgamingoverlay" { "Xbox Game Bar".into() } else { cap(&e) });
            if !mic.contains(&n) { mic.push(n); }
            if let (Some(c), None) = (c, &call) { call = Some(Call { app: c.1.into(), color: c.2, open: c.3, since: start, exe: e }); }
        }
        mic.sort();
        if let Some(c) = &call { if now - self.saved_at > 10.0 { self.saved_at = now; let _ = std::fs::write(saved_path(), json!({ &c.exe: [c.since, now] }).to_string()); } }
        (mic, call)
    }
}
#[derive(Default)]
struct Voices { them: Vec<IAudioMeterInformation>, exe: String, at: Option<Instant>, mic: Option<IAudioMeterInformation>, mic_at: Option<Instant> }
impl Voices {
    fn find(exe: &str) -> Result<Vec<IAudioMeterInformation>> {
        let m: IAudioSessionManager2 = unsafe { devices()?.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)? };
        Ok(sessions(&m, false)?.into_iter().filter(|(p, _)| exe_of(*p) == exe).filter_map(|(_, c)| c.cast().ok()).collect())
    }
    fn read(&mut self, exe: &str) -> (f32, f32) {
        if self.exe != exe || self.at.is_none_or(|t| t.elapsed().as_secs() > 4) { (self.exe, self.at, self.them) = (exe.into(), Some(Instant::now()), Self::find(exe).unwrap_or_default()); }
        if self.mic.is_none() && self.mic_at.is_none_or(|t| t.elapsed().as_secs() > 5) {
            self.mic_at = Some(Instant::now());
            self.mic = unsafe { devices().and_then(|d| d.GetDefaultAudioEndpoint(eCapture, eMultimedia)).and_then(|d| d.Activate(CLSCTX_ALL, None)).ok() };
        }
        let peak = |m: &IAudioMeterInformation| unsafe { m.GetPeakValue() };
        let me = match self.mic.as_ref().map(peak) { Some(Ok(v)) => v, Some(Err(_)) => { self.mic = None; 0.0 } None => 0.0 };
        (self.them.iter().filter_map(|m| peak(m).ok()).fold(0.0, f32::max), me)
    }
}
pub fn start(words: Arc<Mutex<Arc<Words>>>) -> Arc<Mutex<State>> {
    let s = Arc::new(Mutex::new(State::default()));
    let out = s.clone();
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let (mut pr, mut vo, mut no) = (Privacy::new(), Voices::default(), Notes::new());
        let (mut a, mut b): (Option<Instant>, Option<Instant>) = (None, None);
        let mut call: Option<Call> = None;
        loop {
            if a.is_none_or(|t| t.elapsed().as_millis() >= 1000) {
                a = Some(Instant::now());
                let w = words.lock().unwrap().clone();
                let (mic, c) = pr.read(&w);
                call = c.clone();
                let mut s = out.lock().unwrap();
                (s.mic, s.call) = (mic, c);
            }
            if b.is_none_or(|t| t.elapsed().as_millis() >= 1500) {
                b = Some(Instant::now());
                let n = no.read();
                if !n.is_empty() { out.lock().unwrap().notes.extend(n); crate::bg::wake(); }
            }
            if let Some(c) = &call {
                let (them, me) = vo.read(&c.exe);
                { let mut s = out.lock().unwrap(); (s.them, s.me) = (them, me); }
                std::thread::sleep(Duration::from_millis(100));
            } else {
                if vo.at.is_some() { vo = Voices::default(); let mut s = out.lock().unwrap(); (s.them, s.me) = (0.0, 0.0); }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    });
    s
}

// ---------- раскладка ----------
pub fn layout() -> (isize, u32) {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() { return (0, 0); }
        (h.0 as isize, GetKeyboardLayout(GetWindowThreadProcessId(h, None)).0 as usize as u32 & 0xffff)
    }
}
pub fn layout_names(id: u32) -> (String, String) {
    let get = |what: u32| { let mut b = [0u16; 85]; let n = unsafe { GetLocaleInfoW(id, what, Some(&mut b)) }; String::from_utf16_lossy(&b[..(n - 1).max(0) as usize]) };
    let code = get(0x59).to_uppercase();
    (if code.is_empty() { "?".into() } else { code.chars().take(3).collect() }, cap(&get(0x04)))
}

// ---------- уведомления ----------
const APPS: [AppInfo; 10] = [
    ("discord", "Discord", 0x5865F2, Some("discord://")), ("telegram", "Telegram", 0x2AABEE, Some("tg://")), ("whatsapp", "WhatsApp", 0x25D366, Some("whatsapp:")), ("viber", "Viber", 0x7360F2, Some("viber:")),
    ("teams", "Teams", 0x6264A7, Some("msteams:")), ("outlook", "Outlook", 0x0F6CBD, Some("outlookmail:")), ("steam", "Steam", 0x66C0F4, Some("steam://open/main")), ("chrome", "Chrome", 0x4285F4, None),
    ("msedge", "Edge", 0x0C59A4, None), ("spotify", "Spotify", 0x1DB954, Some("spotify:")),
];
const SKIP: [&str; 5] = ["immersivecontrolpanel", "windows.systemtoast", "securityandmaintenance", "kaspersky", "claude"];
fn app_of(id: &str) -> (String, u32, Option<&'static str>) {
    let low = id.to_lowercase();
    if let Some(a) = APPS.iter().find(|a| low.contains(a.0)) { return (a.1.into(), a.2, a.3); }
    let n = id.split(['!', '.', '_']).rev().find(|b| b.chars().count() > 2 && !b.chars().all(|c| c.is_ascii_digit())).unwrap_or(id);
    (cap(n), 0x8e8e93, None)
}
/// Одна строчка таблицы уведомлений.
type Row = (i64, String, String);
/// SQLite, который уже есть в Windows (winsqlite3.dll): только чтение.
struct Sql { open: usize, prepare: usize, step: usize, int: usize, blob: usize, bytes: usize, finalize: usize, close: usize, bind: usize }
type P = *mut std::ffi::c_void;
impl Sql {
    fn load() -> Option<Sql> {
        unsafe {
            let m = LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let f = |n: PCSTR| GetProcAddress(m, n).map(|f| f as usize);
            Some(Sql { open: f(s!("sqlite3_open_v2"))?, prepare: f(s!("sqlite3_prepare_v2"))?, step: f(s!("sqlite3_step"))?, int: f(s!("sqlite3_column_int64"))?, blob: f(s!("sqlite3_column_blob"))?,
                bytes: f(s!("sqlite3_column_bytes"))?, finalize: f(s!("sqlite3_finalize"))?, close: f(s!("sqlite3_close"))?, bind: f(s!("sqlite3_bind_int64"))? })
        }
    }
    /// Строки запроса: первый столбец — число, остальные — текст.
    unsafe fn rows(&self, file: &str, q: &str, arg: i64) -> Option<Vec<Row>> {
        use std::mem::transmute as t;
        let open: extern "system" fn(*const u8, *mut P, i32, *const u8) -> i32 = t(self.open);
        let prepare: extern "system" fn(P, *const u8, i32, *mut P, *mut P) -> i32 = t(self.prepare);
        let bind: extern "system" fn(P, i32, i64) -> i32 = t(self.bind);
        let step: extern "system" fn(P) -> i32 = t(self.step);
        let int: extern "system" fn(P, i32) -> i64 = t(self.int);
        let blob: extern "system" fn(P, i32) -> *const u8 = t(self.blob);
        let bytes: extern "system" fn(P, i32) -> i32 = t(self.bytes);
        let end: extern "system" fn(P) -> i32 = t(self.finalize);
        let close: extern "system" fn(P) -> i32 = t(self.close);
        let (mut db, mut st) = (std::ptr::null_mut(), std::ptr::null_mut());
        let (file, q) = (format!("{file}\0"), format!("{q}\0"));
        let mut out = None;
        if open(file.as_ptr(), &mut db, 1, std::ptr::null()) == 0 && prepare(db, q.as_ptr(), -1, &mut st, std::ptr::null_mut()) == 0 {
            bind(st, 1, arg);
            let mut v = vec![];
            let r = loop {
                let r = step(st);
                if r != 100 { break r; }
                let s = |i: i32| { let (p, n) = (blob(st, i), bytes(st, i)); if p.is_null() { String::new() } else { String::from_utf8_lossy(std::slice::from_raw_parts(p, n as usize)).into_owned() } };
                v.push((int(st, 0), s(1), s(2)));
            };
            if r == 101 { out = Some(v); }
        }
        if !st.is_null() { end(st); }
        if !db.is_null() { close(db); }
        out
    }
}
struct Notes { sql: Option<Sql>, file: String, last: Option<i64> }
impl Notes {
    fn new() -> Notes { Notes { sql: Sql::load(), file: format!(r"{}\Microsoft\Windows\Notifications\wpndatabase.db", std::env::var("LOCALAPPDATA").unwrap_or_default()), last: None } }
    fn read(&mut self) -> Vec<Note> {
        let Some(sql) = &self.sql else { return vec![] };
        if !std::path::Path::new(&self.file).exists() { return vec![]; }
        let Some(last) = self.last else {
            self.last = unsafe { sql.rows(&self.file, "select max([Order]), '', '' from Notification where [Order] > ?", -1) }.map(|v| v.first().map_or(0, |r| r.0));
            return vec![];
        };
        let q = "select n.[Order], h.PrimaryId, n.Payload from Notification n join NotificationHandler h on h.RecordId = n.HandlerId where n.[Order] > ? and n.Type = 'toast' order by n.[Order]";
        let mut out = vec![];
        for (n, id, xml) in unsafe { sql.rows(&self.file, q, last) }.unwrap_or_default() {
            self.last = Some(self.last.unwrap_or(0).max(n));
            let low = id.to_lowercase();
            if SKIP.iter().any(|s| low.contains(s)) { continue; }
            let mut t = parse(&xml);
            if t.title.is_empty() && t.text.is_empty() { continue; }
            (t.app, t.color, t.open) = app_of(&id);
            out.push(t);
        }
        let k = out.len().saturating_sub(3);
        out.split_off(k)
    }
}
fn plain(s: &str) -> String {
    let mut o = String::new();
    let mut r = s;
    while let Some(i) = r.find('&') {
        o.push_str(&r[..i]);
        let Some(j) = r[i..].find(';').filter(|j| *j < 12) else { o.push('&'); r = &r[i + 1..]; continue };
        let e = &r[i + 1..i + j];
        match e {
            "amp" => o.push('&'), "lt" => o.push('<'), "gt" => o.push('>'), "quot" => o.push('"'), "apos" => o.push('\''),
            _ => if let Some(c) = e.strip_prefix('#').and_then(|n| n.strip_prefix(['x', 'X']).map(|h| u32::from_str_radix(h, 16).ok()).unwrap_or_else(|| n.parse().ok())).and_then(char::from_u32) { o.push(c) },
        }
        r = &r[i + j + 1..];
    }
    o.push_str(r);
    o.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// Тексты и картинка из разметки уведомления.
fn parse(xml: &str) -> Note {
    let (mut texts, mut image, mut r) = (vec![], None, xml);
    while let Some(i) = r.find('<') {
        r = &r[i + 1..];
        let Some(j) = r.find('>') else { break };
        let tag = &r[..j];
        let name = tag.split([' ', '/', '\t', '\r', '\n']).next().unwrap_or("");
        if name == "text" && !tag.ends_with('/') {
            let body = &r[j + 1..];
            let e = body.find("</").unwrap_or(body.len());
            let b = &body[..e];
            let b = b.strip_prefix("<![CDATA[").and_then(|b| b.strip_suffix("]]>")).unwrap_or(b);
            let t = plain(b);
            if !t.is_empty() { texts.push(t); }
            r = &body[e..];
            continue;
        }
        if name == "image" && image.is_none() {
            for q in ['"', '\''] {
                if let Some(s) = tag.split_once(&format!("src={q}")).and_then(|(_, s)| s.split_once(q)).map(|s| plain(s.0)) {
                    let s = s.strip_prefix("file:///").unwrap_or(&s).to_string();
                    if !s.is_empty() && std::path::Path::new(&s).exists() { image = Some(s); }
                }
            }
        }
        r = &r[j + 1..];
    }
    Note { title: texts.first().cloned().unwrap_or_default(), text: texts.iter().skip(1).take(2).cloned().collect::<Vec<_>>().join(" "), image, ..Default::default() }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toast() {
        let n = parse(r#"<toast launch="a&amp;b"><visual><binding template="ToastGeneric"><text>Аня &amp; Ко</text><text hint-x='1'>  привет,
            как &#x43;&#97; ты?</text><text/><text>ещё</text><text>лишнее</text></binding></visual></toast>"#);
        assert_eq!((n.title.as_str(), n.text.as_str()), ("Аня & Ко", "привет, как Ca ты? ещё"));
        assert_eq!(app_of("Microsoft.ScreenSketch_8wekyb3d8bbwe!App").0, "App");
        assert_eq!(app_of("com.squirrel.Discord.Discord").0, "Discord");
    }
    /// База уведомлений Windows читается (содержимое не показываем).
    #[test]
    fn notes_open() { let mut n = Notes::new(); assert!(n.sql.is_some()); n.read(); assert!(n.last.is_some()); n.read(); }
}
