//! Система: процессор, память и место на дисках.
use super::*;
use crate::paint::*;
use windows::core::PCWSTR;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::{SystemInformation::*, Threading::GetSystemTimes};
const GB: f64 = 1073741824.0;
struct Disk { name: String, used: f32, free: f64 }
pub struct System { cpu: f32, mem: (f32, f64, f64), disks: Vec<Disk>, last: (u64, u64), read: Option<std::time::Instant>, seen: Vec<i64> }
fn times() -> (u64, u64) {
    let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    let f = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    let _ = unsafe { GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)) };
    (f(i), f(k) + f(u)) // время ядра уже включает простой
}
fn disks() -> Vec<Disk> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|i| mask >> i & 1 == 1).filter_map(|i| unsafe {
        let p: Vec<u16> = format!("{}:\\\0", (b'A' + i) as char).encode_utf16().collect();
        if !matches!(GetDriveTypeW(PCWSTR(p.as_ptr())), 2 | 3) { return None; } // съёмный или обычный
        let (mut free, mut all) = (0u64, 0u64);
        GetDiskFreeSpaceExW(PCWSTR(p.as_ptr()), None, Some(&mut all), Some(&mut free)).ok()?;
        (all > 0).then(|| Disk { name: format!("{}:", (b'A' + i) as char), used: 100.0 * (1.0 - free as f32 / all as f32), free: free as f64 / GB })
    }).collect()
}
fn level(v: f32) -> Col { if v > 85.0 { RED } else if v > 65.0 { AMBER } else { GREEN } }
impl System {
    pub fn new() -> System { System { cpu: 0.0, mem: (0.0, 0.0, 0.0), disks: disks(), last: times(), read: None, seen: vec![] } }
}
impl Widget for System {
    fn key(&self) -> &'static str { "system" }
    fn title(&self) -> &'static str { "Система" }
    fn size(&self, _: &Store) -> (f32, f32) { grid(2, rows_for(48.0 + (2 + self.disks.len()) as f32 * 26.0 + 10.0)) }
    fn double(&mut self, _: &mut Store) { crate::win::open("taskmgr.exe"); }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(2) }
    fn tick(&mut self, _: &mut Store) -> bool {
        let t = times();
        let (idle, all) = (t.0.wrapping_sub(self.last.0), t.1.wrapping_sub(self.last.1));
        if all > 0 { self.cpu = (100.0 * (1.0 - idle as f64 / all as f64)).clamp(0.0, 100.0) as f32; }
        self.last = t;
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
            self.mem = (m.dwMemoryLoad as f32, (m.ullTotalPhys - m.ullAvailPhys) as f64 / GB, m.ullTotalPhys as f64 / GB);
        }
        if self.read.is_none_or(|t| t.elapsed().as_secs() >= 30) { self.read = Some(std::time::Instant::now()); self.disks = disks(); }
        let seen = [self.cpu.round() as i64, self.mem.0 as i64, (self.mem.1 * 10.0).round() as i64].into_iter().chain(self.disks.iter().map(|d| d.free.round() as i64)).collect();
        std::mem::replace(&mut self.seen, seen) != self.seen
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (cpu, mem) = (self.cpu, self.mem.0);
        let (label, c) = if cpu > 85.0 || mem > 90.0 { ("перегрузка", RED) } else if cpu > 65.0 || mem > 80.0 { ("нагрузка", AMBER) } else { ("норма", GREEN) };
        let cw = p.chip(&st.tr(label), c);
        p.title(&st.tr("Система"), cw);
        let gb = |v: f64| st.tr("{:.0f} ГБ").replace("{:.0f}", &format!("{v:.0}"));
        let mut rows = vec![(st.tr("ЦП"), cpu, format!("{cpu:.0}%")), (st.tr("Память"), mem, format!("{:.1}/{}", self.mem.1, gb(self.mem.2)))];
        rows.extend(self.disks.iter().map(|d| (d.name.clone(), d.used, st.trf("своб. {}", &[&gb(d.free)]))));
        let (x, w) = (18.0, p.card.w - 36.0);
        for (i, (name, v, s)) in rows.iter().enumerate() {
            let y = 48.0 + i as f32 * 26.0;
            p.text(r(x, y, 62.0, 18.0), name, p.fg, 12.0, Font::Ui, Al::Left);
            p.bar(r(x + 62.0, y + 6.0, w - 62.0 - 92.0 - 10.0, 6.0), v / 100.0, level(*v));
            p.text(r(x + w - 92.0, y, 92.0, 18.0), s, p.dim, 12.0, Font::Ui, Al::Right);
        }
    }
}
