//! Процессы: кто больше всех занимает память; одинаковые имена складываются.
use super::*;
use crate::paint::*;
use std::collections::HashMap;
const COLORS: [u32; 6] = [0x60a5fa, 0xa78bfa, 0xf472b6, 0xfbbf24, 0x34d399, 0x22d3ee];
#[derive(Default)]
pub struct Processes { rows: Vec<(String, u64)>, percent: u32 }
fn read() -> Vec<(String, u64)> {
    use windows::Wdk::System::SystemInformation::*;
    let mut size = 1usize << 20;
    let raw = loop {
        let mut b = vec![0u8; size];
        let mut need = 0;
        let s = unsafe { NtQuerySystemInformation(SYSTEM_INFORMATION_CLASS(5), b.as_mut_ptr() as _, size as u32, &mut need) };
        if s.is_ok() { break b; }
        if s.0 as u32 != 0xC0000004 || size > 64 << 20 { return vec![]; }
        size = (size * 2).max(need as usize + 65536);
    };
    // SYSTEM_PROCESS_INFORMATION, x64: имя — на 0x38, занятая память — на 0x90
    let num = |at: usize, n: usize| raw[at..at + n].iter().rev().fold(0u64, |a, b| a << 8 | *b as u64);
    let (mut at, mut used) = (0usize, HashMap::<String, u64>::new());
    loop {
        let (next, len, ptr) = (num(at, 4) as usize, num(at + 0x38, 2) as usize, num(at + 0x40, 8) as usize);
        let base = raw.as_ptr() as usize;
        if len > 0 && ptr >= base && ptr + len <= base + raw.len() {
            let o = ptr - base;
            let name = String::from_utf16_lossy(&raw[o..o + len].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
            if !["System", "Registry", "Memory Compression", "System Idle Process"].contains(&name.as_str()) {
                let name = if name.to_lowercase().ends_with(".exe") { name[..name.len() - 4].to_string() } else { name };
                *used.entry(name).or_default() += num(at + 0x90, 8);
            }
        }
        if next == 0 { break; }
        at += next;
    }
    let mut v: Vec<_> = used.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v.truncate(12);
    v
}
pub fn memory_load() -> u32 {
    use windows::Win32::System::SystemInformation::*;
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { let _ = GlobalMemoryStatusEx(&mut m); }
    m.dwMemoryLoad
}
impl Widget for Processes {
    fn key(&self) -> &'static str { "processes" }
    fn title(&self) -> &'static str { "Процессы" }
    fn about(&self) -> &'static str { "Кто занимает больше всего памяти" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("full", "Полный"), ("tall", "Высокий")] }
    fn size(&self, st: &Store) -> (f32, f32) { grid(2, if shape(self, st) == "tall" { 2 } else { 1 }) }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(5) }
    fn tick(&mut self, _: &mut Store) -> bool { self.rows = read(); self.percent = memory_load(); true } // ~3 мс
    fn double(&mut self, _: &mut Store) { crate::win::open("taskmgr.exe"); }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let cw = p.chip(&st.trf("память {:.0f}%", &[&self.percent.to_string()]), if self.percent > 85 { RED } else if self.percent > 65 { AMBER } else { GREEN });
        p.title(&st.tr("Процессы"), cw);
        let (x, w) = (18.0, p.card.w - 36.0);
        let step = if shape(self, st) == "tall" { 30.0 } else { 24.0 };
        let n = ((p.card.h - 12.0 - 44.0) / step) as usize;
        let top = self.rows.first().map(|v| v.1).unwrap_or(1).max(1);
        for (i, (name, v)) in self.rows.iter().take(n).enumerate() {
            let y = 44.0 + i as f32 * step;
            p.text(r(x, y, w * 0.62, 15.0), name, p.fg, 12.0, Font::Ui, Al::Left);
            let gb = *v as f64 / (1u64 << 30) as f64;
            let s = if gb >= 1.0 { st.trf("{:.1f} ГБ", &[&format!("{gb:.1}")]) } else { st.trf("{:.0f} МБ", &[&format!("{:.0}", gb * 1024.0)]) };
            p.text(r(x, y, w, 15.0), &s, p.dim, 11.0, Font::Ui, Al::Right);
            p.bar(r(x, y + 16.0, w, 6.0), *v as f32 / top as f32, rgb(COLORS[i % 6]));
        }
        if self.rows.is_empty() { p.text(r(x, 44.0, w, 18.0), &st.tr("Считаю…"), p.dim, 12.0, Font::Ui, Al::Left); }
    }
}
