//! Фоновая работа: задача в своём потоке кладёт ответ в ячейку и будит главный цикл.
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WAKE: u32 = WM_APP + 2;
pub static HUB: AtomicIsize = AtomicIsize::new(0);
pub fn wake() {
    let h = HUB.load(Relaxed);
    if h != 0 { unsafe { let _ = PostMessageW(HWND(h as *mut _), WAKE, WPARAM(0), LPARAM(0)); } }
}

pub struct Slot<T> { v: Arc<Mutex<(bool, Option<T>)>> } // (занято, ответ)
impl<T> Default for Slot<T> { fn default() -> Self { Slot { v: Arc::new(Mutex::new((false, None))) } } }
impl<T: Send + 'static> Slot<T> {
    pub fn busy(&self) -> bool { self.v.lock().unwrap().0 }
    pub fn take(&self) -> Option<T> { self.v.lock().unwrap().1.take() }
    /// Запустить, если прошлая уже кончилась. false — ещё идёт.
    pub fn run(&self, f: impl FnOnce() -> T + Send + 'static) -> bool {
        { let mut g = self.v.lock().unwrap(); if g.0 { return false; } g.0 = true; }
        let v = self.v.clone();
        std::thread::spawn(move || {
            unsafe { let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED); }
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
            let mut g = v.lock().unwrap();
            g.0 = false;
            match r { Ok(r) => g.1 = Some(r), Err(_) => crate::log::line("фоновая задача упала") }
            drop(g);
            wake();
        });
        true
    }
}
