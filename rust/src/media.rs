//! Музыка через медиа-панель Windows: один фоновый поток раз в секунду читает, что играет, и выполняет кнопки.
use crate::paint::Pic;
use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Media::Control::*;
use windows::Media::MediaPlaybackAutoRepeatMode;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone)]
pub struct State {
    pub title: String, pub artist: String, pub app: String, pub source: &'static str, pub playing: bool, pub position: f64, pub duration: f64, pub read: Instant,
    pub cover: Option<Arc<Pic>>, pub shuffle: bool, pub repeat: i32, pub can_shuffle: bool, pub can_repeat: bool, pub can_seek: bool,
}
impl State {
    pub fn now(&self) -> f64 { let p = self.position + if self.playing { self.read.elapsed().as_secs_f64() } else { 0.0 }; if self.duration > 0.0 { p.min(self.duration) } else { p } }
    pub fn same_song(&self, o: &State) -> bool { self.title == o.title && self.artist == o.artist }
}
pub enum Cmd { Play, Next, Prev, Shuffle(bool), Repeat(i32), Seek(f64) }
static NOW: Mutex<(u32, Option<Arc<State>>)> = Mutex::new((0, None));
static TX: OnceLock<Mutex<mpsc::Sender<Cmd>>> = OnceLock::new();
/// Ничего не играет, но поток уже отвечал.
pub fn get() -> (u32, Option<Arc<State>>) { NOW.lock().unwrap().clone() }
/// Что просили кнопкой ▶/⏸ и когда. Плеер выполняет не сразу и ещё отвечает по-старому — без этого значок и волна дёргались туда-обратно.
static ASKED: Mutex<Option<(bool, Instant)>> = Mutex::new(None);
fn hold(asked: Option<(bool, Instant)>, old: Option<&State>, s: &mut State) {
    let (Some((want, at)), Some(old)) = (asked, old) else { return };
    if s.playing != want && at.elapsed() < Duration::from_millis(1800) && old.same_song(s) { (s.playing, s.position, s.read) = (want, old.now(), Instant::now()); }
}
pub(crate) fn put(mut s: Option<State>) {
    let mut n = NOW.lock().unwrap();
    if let Some(s) = &mut s { hold(*ASKED.lock().unwrap(), n.1.as_deref(), s); }
    let same = match (&n.1, &s) {
        (None, None) => n.0 > 0,
        (Some(a), Some(b)) => a.same_song(b) && a.source == b.source && a.playing == b.playing && a.shuffle == b.shuffle && a.repeat == b.repeat && a.can_seek == b.can_seek && a.can_shuffle == b.can_shuffle && a.can_repeat == b.can_repeat
            && a.duration == b.duration && match (&a.cover, &b.cover) { (None, None) => true, (Some(x), Some(y)) => Arc::ptr_eq(x, y), _ => false } && (a.now() - b.now()).abs() < 1.0,
        _ => false,
    };
    if same { return; } // бегунок виджеты досчитывают сами
    n.1 = s.map(Arc::new);
    n.0 += 1;
    drop(n);
    crate::bg::wake();
}
/// Нажали кнопку: сразу показать новое состояние, не ждать опроса.
pub fn command(c: Cmd) {
    if let Some(mut s) = get().1.map(|s| (*s).clone()) {
        let pos = s.now();
        match c { Cmd::Play => { (s.position, s.read, s.playing) = (pos, Instant::now(), !s.playing); } Cmd::Seek(t) => (s.position, s.read) = (t, Instant::now()), Cmd::Shuffle(v) => s.shuffle = v, Cmd::Repeat(v) => s.repeat = v, _ => {} }
        let mut n = NOW.lock().unwrap();
        *ASKED.lock().unwrap() = matches!(c, Cmd::Play).then(|| (s.playing, Instant::now()));
        n.1 = Some(Arc::new(s));
        n.0 += 1;
    }
    start();
    if let Some(t) = TX.get() { let _ = t.lock().unwrap().send(c); }
}
#[cfg(feature = "film")]
static DEMO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(feature = "film")]
pub fn demo(s: State) { DEMO.store(true, std::sync::atomic::Ordering::Relaxed); put(Some(s)); }
#[cfg(feature = "film")]
pub fn rewind(at: f64) { if let Some(s) = get().1 { let mut s = (*s).clone(); (s.position, s.read) = (at, Instant::now()); let mut n = NOW.lock().unwrap(); n.1 = Some(Arc::new(s)); n.0 += 1; } }
pub fn start() {
    #[cfg(feature = "film")]
    if DEMO.load(std::sync::atomic::Ordering::Relaxed) { return; }
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            unsafe { let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED); }
            let mut r = Reader::default();
            loop {
                match r.read() { Ok(s) => put(s), Err(e) => { r.manager = None; if e.code().is_err() { crate::log::line(&format!("опрос музыки: {e}")); } put(None); } /* «успешно завершено» — просто нет плеера */ }
                // в игре на весь экран виджетов не видно — спрашивать реже
                let wait = if crate::win::FULL.load(std::sync::atomic::Ordering::Relaxed) { 3000 } else { 1000 };
                let mut c = rx.recv_timeout(Duration::from_millis(wait)).ok();
                let any = c.is_some();
                while let Some(x) = c.take() { if let Err(e) = r.run(x) { crate::log::line(&format!("кнопка плеера: {e}")); } c = rx.try_recv().ok(); }
                if any { std::thread::sleep(Duration::from_millis(150)); } // дать плееру переключиться
            }
        });
        Mutex::new(tx)
    });
}
fn window_titled(texts: &[&str]) -> bool {
    struct S<'a>(&'a [&'a str], bool);
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let s = &mut *(l.0 as *mut S);
        let mut b = [0u16; 300];
        let n = GetWindowTextW(h, &mut b) as usize;
        if n > 0 && IsWindowVisible(h).as_bool() { let t = String::from_utf16_lossy(&b[..n]).to_lowercase(); if s.0.iter().any(|x| t.contains(x)) { s.1 = true; return FALSE; } }
        TRUE
    }
    let mut s = S(texts, false);
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut s as *mut S as isize)); }
    s.1
}
/// Приложение Яндекс Музыки, но не Яндекс Браузер.
pub fn yandex_app(low: &str) -> bool { (low.contains("yandex") && low.contains("music")) || (low.contains("яндекс") && low.contains("музык")) }
fn browser(low: &str) -> bool { ["chrome", "msedge", "firefox", "opera", "brave", "vivaldi", "browser"].iter().any(|b| low.contains(b)) }
/// Вместо обложки Windows иногда отдаёт значок программы: крошечный, с прозрачным фоном или (у браузера) небольшой на сплошном фоне.
fn icon_like(p: &Pic, size: u32, browser: bool) -> bool {
    if size <= 64 { return true; }
    let at = |x: u32, y: u32| { let i = ((y.min(p.h - 1) * p.w + x.min(p.w - 1)) * 4) as usize; &p.px[i..i + 4] };
    if (0..144).filter(|i| at((2 * (i % 12) + 1) * p.w / 24, (2 * (i / 12) + 1) * p.h / 24)[3] < 40).count() > 11 { return true; }
    if browser && size <= 256 {
        let (w, h) = (p.w, p.h);
        let c0 = at(2, 2);
        return [(w - 3, 2), (2, h - 3), (w - 3, h - 3), (w / 2, 2), (w / 2, h - 3), (2, h / 2), (w - 3, h / 2)].iter().all(|(x, y)| at(*x, *y)[..3].iter().zip(c0).map(|(a, b)| a.abs_diff(*b) as u32).sum::<u32>() <= 12);
    }
    false
}
type Session = GlobalSystemMediaTransportControlsSession;
#[derive(Default)]
struct Reader {
    manager: Option<GlobalSystemMediaTransportControlsSessionManager>, chosen: String, seen: HashMap<String, &'static str>, // чья музыка в этом браузере
    song: (String, String), cover: Option<Arc<Pic>>, tries: u32, source: &'static str, source_song: Option<(String, String)>,
    reported: (bool, i32), forced: (Option<(bool, bool)>, Option<(i32, i32)>), // (что включили, что Windows показывала тогда)
}
impl Reader {
    fn source_of(&mut self, app: &str) -> &'static str {
        let low = app.to_lowercase();
        if low.contains("spotify") { return "spotify"; }
        if yandex_app(&low) { return "yandex"; }
        if low.contains("youtube") || low.contains("cinhimbnkkaeohfgghhklpknlkffjgod") { return "ytmusic"; }
        if low.contains("soundcloud") { return "soundcloud"; }
        if browser(&low) {
            // вкладку видно по заголовку, только пока она активна; ушли на другую — помним, чья это музыка
            if window_titled(&["youtube music"]) { self.seen.insert(app.into(), "ytmusic"); }
            else if window_titled(&["яндекс музыка", "yandex music"]) { self.seen.insert(app.into(), "yandex"); }
            else if window_titled(&["soundcloud"]) { self.seen.insert(app.into(), "soundcloud"); }
            else if self.seen.contains_key(app) && window_titled(&["- youtube -"]) { self.seen.remove(app); }
            return self.seen.get(app).copied().unwrap_or("other");
        }
        "other"
    }
    /// Играющий важнее стоящего; показанный не сменится, пока играет; не играет никто — остаётся последний.
    fn session(&mut self) -> Result<Option<(String, Session)>> {
        if self.manager.is_none() { self.manager = Some(GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?); }
        let m = self.manager.clone().unwrap();
        let mut v: Vec<(String, Session, bool)> = vec![];
        for s in m.GetSessions()? {
            let id = s.SourceAppUserModelId()?.to_string();
            if v.iter().any(|x| x.0 == id) { continue; }
            let on = s.GetPlaybackInfo()?.PlaybackStatus()?.0 == 4;
            v.push((id, s, on));
        }
        let cur = m.GetCurrentSession().and_then(|s| s.SourceAppUserModelId()).map(|s| s.to_string()).unwrap_or_default();
        let playing: Vec<usize> = (0..v.len()).filter(|i| v[*i].2).collect();
        let i = if let Some(i) = playing.iter().find(|i| v[**i].0 == self.chosen) { *i }
            else if !playing.is_empty() { playing.into_iter().min_by_key(|i| { let a = v[*i].0.clone(); (match self.source_of(&a) { "spotify" => 0, "other" => 2, _ => 1 }, a != cur) }).unwrap() }
            else if let Some(i) = v.iter().position(|x| x.0 == self.chosen).or_else(|| v.iter().position(|x| x.0.to_lowercase().contains("spotify"))).or_else(|| v.iter().position(|x| x.0 == cur)) { i }
            else if v.is_empty() { return Ok(None) } else { 0 };
        let (id, s, _) = v.swap_remove(i);
        self.chosen = id.clone();
        Ok(Some((id, s)))
    }
    fn read(&mut self) -> Result<Option<State>> {
        let Some((id, s)) = self.session()? else { return Ok(None) };
        let p = s.TryGetMediaPropertiesAsync()?.get()?;
        let (t, pb) = (s.GetTimelineProperties()?, s.GetPlaybackInfo()?);
        let playing = pb.PlaybackStatus()?.0 == 4;
        let duration = t.EndTime()?.Duration as f64 / 1e7;
        let mut position = t.Position()?.Duration as f64 / 1e7;
        if playing { // плеер обновляет позицию не каждую секунду — досчитываем
            let passed = crate::time::unix() + 11644473600.0 - t.LastUpdatedTime()?.UniversalTime as f64 / 1e7;
            if (0.0..=duration).contains(&passed) { position += passed; }
        }
        let title = p.Title()?.to_string();
        let artist = p.Artist()?.to_string();
        let artist = artist.strip_suffix(" - Topic").unwrap_or(&artist).to_string();
        let song = (title.clone(), artist.clone());
        if song != self.song { (self.song, self.cover, self.tries) = (song.clone(), None, 0); }
        // браузер отдаёт обложку не сразу и иногда с ошибкой — до трёх попыток
        if self.cover.is_none() && self.tries < 3 { if let Ok(th) = p.Thumbnail() {
            self.tries += 1;
            self.cover = cover(&th, browser(&id.to_lowercase())).ok().flatten().map(Arc::new);
        } }
        if self.source_song.as_ref() != Some(&song) || !["ytmusic", "yandex", "soundcloud"].contains(&self.source) { self.source_song = Some(song); self.source = self.source_of(&id); }
        let c = pb.Controls()?;
        self.reported = (pb.IsShuffleActive().and_then(|v| v.Value()).unwrap_or(false), pb.AutoRepeatMode().and_then(|v| v.Value()).map(|v| v.0).unwrap_or(0));
        // Spotify выполняет 🔀 и 🔁, но не сообщает о них: держим включённое, пока Windows не покажет другое
        if self.forced.0.is_some_and(|f| f.1 != self.reported.0) { self.forced.0 = None; }
        if self.forced.1.is_some_and(|f| f.1 != self.reported.1) { self.forced.1 = None; }
        Ok(Some(State { title, artist, app: id.rsplit('!').next().unwrap_or("").replace(".exe", ""), source: self.source, playing, position: position.max(0.0), duration, read: Instant::now(), cover: self.cover.clone(),
            shuffle: self.forced.0.map(|f| f.0).unwrap_or(self.reported.0), repeat: self.forced.1.map(|f| f.0).unwrap_or(self.reported.1),
            can_shuffle: c.IsShuffleEnabled()?, can_repeat: c.IsRepeatEnabled()?, can_seek: c.IsPlaybackPositionEnabled()? }))
    }
    fn run(&mut self, c: Cmd) -> Result<()> {
        let Some((_, s)) = self.session()? else { return Ok(()) };
        match c {
            Cmd::Play => s.TryTogglePlayPauseAsync()?.get()?,
            Cmd::Next => s.TrySkipNextAsync()?.get()?,
            Cmd::Prev => s.TrySkipPreviousAsync()?.get()?,
            Cmd::Seek(t) => s.TryChangePlaybackPositionAsync((t * 1e7) as i64)?.get()?,
            Cmd::Shuffle(v) => { self.forced.0 = Some((v, self.reported.0)); s.TryChangeShuffleActiveAsync(v)?.get()? }
            Cmd::Repeat(v) => { self.forced.1 = Some((v, self.reported.1)); s.TryChangeAutoRepeatModeAsync(MediaPlaybackAutoRepeatMode(v))?.get()? }
        };
        Ok(())
    }
}
fn cover(th: &windows::Storage::Streams::IRandomAccessStreamReference, browser: bool) -> Result<Option<Pic>> {
    use windows::Storage::Streams::DataReader;
    let s = th.OpenReadAsync()?.get()?;
    let n = s.Size()? as u32;
    if n == 0 || n > 32 << 20 { return Ok(None); }
    let r = DataReader::CreateDataReader(&s.GetInputStreamAt(0)?)?;
    let n = r.LoadAsync(n)?.get()?;
    let mut b = vec![0u8; n as usize];
    r.ReadBytes(&mut b)?;
    let p = crate::pic::decode(&b, 320)?;
    let size = p.w.max(p.h);
    Ok((!icon_like(&p, size, browser)).then_some(p))
}
/// Что открыть, чтобы попасть в плеер.
pub fn open(source: &str, app: &str) {
    crate::win::open(match source {
        "ytmusic" => "https://music.youtube.com",
        "soundcloud" => "https://soundcloud.com",
        "yandex" => {
            let mut k = windows::Win32::System::Registry::HKEY::default();
            let has = yandex_app(&app.to_lowercase()) && unsafe { windows::Win32::System::Registry::RegOpenKeyExW(windows::Win32::System::Registry::HKEY_CLASSES_ROOT, w!("yandexmusic"), 0, windows::Win32::System::Registry::KEY_READ, &mut k) }.is_ok();
            if has { unsafe { let _ = windows::Win32::System::Registry::RegCloseKey(k); } "yandexmusic://" } else { "https://music.yandex.ru" }
        }
        _ => "spotify:",
    });
}
pub fn mmss(s: f64) -> String { let s = s.max(0.0) as i64; format!("{}:{:02}", s / 60, s % 60) }

#[cfg(test)]
mod tests {
    use super::*;
    pub fn song(playing: bool) -> State { State { title: "Песня".into(), artist: "Группа".into(), app: "Spotify".into(), source: "spotify", playing, position: 10.0, duration: 200.0, read: Instant::now(), cover: None, shuffle: false, repeat: 0, can_shuffle: true, can_repeat: true, can_seek: true } }
    #[test]
    fn pause_holds() {
        let now = Instant::now();
        let mut s = song(true);
        hold(Some((false, now)), Some(&song(false)), &mut s);
        assert!(!s.playing); // плеер ответил по-старому — пауза остаётся
        let mut s = song(true);
        hold(Some((false, now - Duration::from_secs(3))), Some(&song(false)), &mut s);
        assert!(s.playing); // так и не выполнил — показать правду
        let mut s = State { title: "Другая".into(), ..song(true) };
        hold(Some((false, now)), Some(&song(false)), &mut s);
        assert!(s.playing); // включилась другая песня
    }
}
