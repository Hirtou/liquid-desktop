//! Заряд беспроводных устройств: Bluetooth (его знает сама Windows), геймпады Xbox, батарея ноутбука
//! и приёмники 2,4 ГГц — AJAZZ NearLink, Compx, Logitech. Приёмникам уходят только запросы на чтение заряда.
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Devices::Properties::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Mouse, Keyboard, Head, Pad, Laptop, Phone, Other }
/// pct — None: устройство есть, но спит или молчит. rough — точного числа нет, только «мало/половина/много».
#[derive(Clone, PartialEq, Debug)]
pub struct Dev { pub id: String, pub name: String, pub kind: Kind, pub pct: Option<u8>, pub charging: bool, pub rough: bool }

pub fn read() -> Vec<Dev> {
    let mut v: Vec<Dev> = laptop().into_iter().collect();
    v.extend(bluetooth());
    v.extend(pads());
    v.extend(hid());
    v
}
fn laptop() -> Option<Dev> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()?; }
    if s.BatteryFlag & 128 != 0 || s.BatteryLifePercent > 100 { return None; } // 128 — батареи нет, 255 — неизвестно
    Some(Dev { id: "laptop".into(), name: String::new(), kind: Kind::Laptop, pct: Some(s.BatteryLifePercent), charging: s.ACLineStatus == 1, rough: false })
}

// ---------- Bluetooth ----------
const fn key(g: u128, pid: u32) -> DEVPROPKEY { DEVPROPKEY { fmtid: GUID::from_u128(g), pid } }
const BATTERY: DEVPROPKEY = key(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5, 2);
const CONNECTED: DEVPROPKEY = key(0x83DA6326_97A6_4088_9453_A1923F573B29, 15);
const CLASS: DEVPROPKEY = key(0x2BD67D8B_8BEB_48D5_87E0_6CDA3428040A, 10);
const FRIENDLY: DEVPROPKEY = key(0xA45C254E_DF1C_4EFD_8020_67D146A850E0, 14);
fn prop(id: &[u16], k: &DEVPROPKEY) -> Option<Vec<u8>> {
    unsafe {
        let mut n = 0;
        if CM_Locate_DevNodeW(&mut n, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS { return None; }
        let (mut t, mut b, mut len) = (DEVPROPTYPE::default(), vec![0u8; 512], 512);
        (CM_Get_DevNode_PropertyW(n, k, &mut t, Some(b.as_mut_ptr()), &mut len, 0) == CR_SUCCESS).then(|| { b.truncate(len as usize); b })
    }
}
fn wide(b: &[u8]) -> String { String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect::<Vec<_>>()) }
fn split(b: &[u16]) -> Vec<Vec<u16>> { b.split(|c| *c == 0).filter(|s| !s.is_empty()).map(|s| s.iter().copied().chain([0]).collect()).collect() }
fn nodes(from: PCWSTR) -> Vec<Vec<u16>> {
    unsafe {
        let mut n = 0;
        if CM_Get_Device_ID_List_SizeW(&mut n, from, CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT) != CR_SUCCESS || n < 2 { return vec![]; }
        let mut b = vec![0u16; n as usize];
        if CM_Get_Device_ID_ListW(from, &mut b, CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT) != CR_SUCCESS { return vec![]; }
        split(&b)
    }
}
/// Адрес устройства из имени узла: 12 шестнадцатеричных цифр подряд, не больше (в длинных кодах служб их тоже хватает).
fn mac(id: &str) -> Option<String> {
    id.split(|c: char| !c.is_ascii_hexdigit()).filter(|s| s.len() == 12).next_back().filter(|s| s.bytes().any(|c| c != b'0') && !s.eq_ignore_ascii_case("00805F9B34FB")).map(|s| s.to_uppercase())
}
fn kind_of(name: &str, class: u32) -> Kind {
    match (class >> 8 & 31, class >> 6 & 3) { (2, _) => return Kind::Phone, (4, _) => return Kind::Head, (5, 1) => return Kind::Keyboard, (5, 2) => return Kind::Mouse, (5, 0) if matches!(class >> 2 & 15, 1 | 2) => return Kind::Pad, _ => {} }
    let n = name.to_lowercase();
    let has = |v: &[&str]| v.iter().any(|w| n.contains(w));
    if has(&["mouse", "мыш", "mx master", "mx anywhere"]) { Kind::Mouse } else if has(&["keyboard", "клав", "keys"]) { Kind::Keyboard }
    else if has(&["controller", "gamepad", "геймпад", "dualsense", "joy-con", "xbox"]) { Kind::Pad }
    else if has(&["buds", "airpods", "head", "науш", "pods", "wh-", "wf-", "jbl", "tws", "ear", "sound"]) { Kind::Head }
    else if has(&["phone", "galaxy", "pixel", "телефон"]) { Kind::Phone } else { Kind::Other }
}
fn bluetooth() -> Vec<Dev> {
    #[derive(Default)]
    struct One { name: String, class: u32, pct: Option<u8>, on: Option<bool> }
    let mut all: BTreeMap<String, One> = BTreeMap::new();
    for from in [w!("BTHENUM"), w!("BTHLE"), w!("BTHLEDEVICE"), w!("BTHHFENUM")] {
        for id in nodes(from) {
            let s = String::from_utf16_lossy(&id[..id.len() - 1]).to_uppercase();
            let Some(m) = mac(&s) else { continue };
            let o = all.entry(m).or_default();
            if let Some(p) = prop(&id, &BATTERY).and_then(|b| b.first().copied()).filter(|p| *p <= 100) { o.pct = Some(p); }
            // имя и связь — у самого устройства (…\DEV_…), а не у его служб
            if !s.contains("\\DEV_") { continue; }
            if let Some(n) = prop(&id, &FRIENDLY).map(|b| wide(&b)).filter(|n| !n.is_empty()) { o.name = n; }
            if let Some(c) = prop(&id, &CLASS).filter(|b| b.len() >= 4) { o.class = u32::from_le_bytes([c[0], c[1], c[2], c[3]]); }
            if let Some(c) = prop(&id, &CONNECTED).and_then(|b| b.first().copied()) { o.on = Some(o.on.unwrap_or(false) || c != 0); }
        }
    }
    // отключённое Windows помнит со старым зарядом — его не показываем
    all.into_iter().filter(|(_, o)| o.pct.is_some() && o.on != Some(false)).map(|(m, o)| Dev { id: format!("bt{m}"), kind: kind_of(&o.name, o.class), name: o.name, pct: o.pct, charging: false, rough: false }).collect()
}

// ---------- геймпады Xbox ----------
fn pads() -> Vec<Dev> {
    let mut v = vec![];
    unsafe {
        let Ok(m) = LoadLibraryExW(w!("xinput1_4.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return v };
        let Some(f) = GetProcAddress(m, s!("XInputGetBatteryInformation")) else { return v };
        let f: extern "system" fn(u32, u8, *mut [u8; 2]) -> u32 = std::mem::transmute(f);
        for i in 0..4 {
            let mut b = [0u8; 2]; // чем питается, сколько осталось (0–3)
            if f(i, 0, &mut b) == 0 && matches!(b[0], 2 | 3) { v.push(Dev { id: format!("pad{i}"), name: String::new(), kind: Kind::Pad, pct: Some([5, 30, 65, 100][b[1].min(3) as usize]), charging: false, rough: true }); }
        }
    }
    v
}

// ---------- приёмники 2,4 ГГц ----------
struct Port { h: HANDLE, ev: HANDLE, size: usize }
impl Drop for Port { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.h); let _ = CloseHandle(self.ev); } } }
impl Port {
    fn open(path: &[u16], size: usize) -> Option<Port> {
        unsafe {
            let h = CreateFileW(PCWSTR(path.as_ptr()), (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None).ok()?;
            let Ok(ev) = CreateEventW(None, true, false, None) else { let _ = CloseHandle(h); return None };
            Some(Port { h, ev, size })
        }
    }
    /// Дождаться чтения или записи не дольше ms. Не дождались — отменить и убедиться, что система отпустила буфер.
    fn wait(&self, r: Result<()>, o: &OVERLAPPED, ms: u32) -> usize {
        unsafe {
            if let Err(e) = r { if e.code() != ERROR_IO_PENDING.to_hresult() { return 0; } }
            let late = WaitForSingleObject(self.ev, ms) != WAIT_OBJECT_0;
            if late { let _ = CancelIoEx(self.h, Some(o)); }
            let mut n = 0;
            if GetOverlappedResult(self.h, o, &mut n, true).is_err() { return 0; }
            n as usize
        }
    }
    fn get(&self, ms: u32) -> Option<Vec<u8>> {
        let (mut b, mut o) = (vec![0u8; self.size], OVERLAPPED { hEvent: self.ev, ..Default::default() });
        let r = unsafe { let _ = ResetEvent(self.ev); ReadFile(self.h, Some(&mut b), None, Some(&mut o)) };
        (self.wait(r, &o, ms) > 0).then_some(b)
    }
    fn put(&self, v: &[u8], size: usize) -> bool {
        let (mut b, mut o) = (v.to_vec(), OVERLAPPED { hEvent: self.ev, ..Default::default() });
        b.resize(size, 0);
        let r = unsafe { let _ = ResetEvent(self.ev); WriteFile(self.h, Some(&b), None, Some(&mut o)) };
        self.wait(r, &o, 400) > 0
    }
    /// Спросить и ждать ответ, который узнает f. Старые ответы из очереди сперва выбрасываем.
    fn ask<T>(&self, q: &[u8], size: usize, ms: u64, f: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
        for _ in 0..32 { if self.get(1).is_none() { break; } }
        if !self.put(q, size) { return None; }
        let end = Instant::now() + Duration::from_millis(ms);
        while let Some(left) = end.checked_duration_since(Instant::now()) { if let Some(v) = f(&self.get(left.as_millis() as u32 + 1)?) { return Some(v); } }
        None
    }
}
/// Ответ AJAZZ NearLink: Some(None) — приёмник на месте, а мышь спит.
fn nearlink(b: &[u8]) -> Option<Option<u8>> {
    if b.len() < 14 || b[0] != 6 { return None; }
    match (b[1], b[5]) { (5, 1) if b[13] <= 100 => Some(Some(b[13])), (0xfa, 1) if b[6] == 0 => Some(None), _ => None }
}
fn compx_ask(cmd: u8) -> [u8; 17] { let mut q = [0u8; 17]; (q[0], q[1]) = (8, cmd); q[16] = 0x55u8.wrapping_sub(8 + cmd); q }
/// Ответ Compx на команду cmd: байты 6 и 7 — на связи ли (3) либо заряд и зарядка (4).
fn compx(b: &[u8], cmd: u8) -> Option<(u8, u8)> { (b.len() >= 17 && b[0] == 8 && b[1] == cmd && b[2] == 0).then(|| (b[6], b[7])) }
/// Logitech HID++ 2.0: вызвать функцию f возможности i у устройства n.
fn hidpp(p: &Port, n: u8, i: u8, f: u8, a: [u8; 3]) -> Option<Vec<u8>> {
    const ME: u8 = 0x0b; // метка: ответы на запросы G HUB — не наши
    p.ask(&[0x11, n, i, f << 4 | ME, a[0], a[1], a[2]], 20, 220, |b| if b.len() < 20 || b[1] != n { None } else if b[2] == i && b[3] == f << 4 | ME { Some(Some(b[4..].to_vec())) } else if b[2] == 0xff && b[3] == i { Some(None) } else { None }).flatten()
}
fn logitech(p: &Port, pid: u16) -> Vec<Dev> {
    let mut v = vec![];
    for n in [1, 2, 3, 4, 5, 6, 0xff] {
        if n == 0xff && !v.is_empty() { break; }
        let find = |id: u16| hidpp(p, n, 0, 0, [(id >> 8) as u8, id as u8, 0]).map(|b| b[0]).filter(|i| *i != 0);
        let got = if let Some(i) = find(0x1004) { hidpp(p, n, i, 1, [0; 3]).map(|b| (b[0], matches!(b[2], 1..=3))) } else if let Some(i) = find(0x1000) { hidpp(p, n, i, 0, [0; 3]).map(|b| (b[0], matches!(b[2], 1..=4))) } else { None };
        let Some((pct, charging)) = got.filter(|g| g.0 > 0 && g.0 <= 100) else { continue };
        let (mut name, mut kind) = (String::new(), Kind::Mouse);
        if let Some(i) = find(5) {
            let len = hidpp(p, n, i, 0, [0; 3]).map_or(0, |b| b[0]).min(48);
            while (name.len() as u8) < len { let Some(b) = hidpp(p, n, i, 1, [name.len() as u8, 0, 0]) else { break }; let s: String = b.iter().take_while(|c| **c >= 32 && **c < 127).map(|c| *c as char).collect(); if s.is_empty() { break; } name += &s; }
            name.truncate(len as usize);
            kind = match hidpp(p, n, i, 2, [0; 3]).map(|b| b[0]) { Some(0 | 2) => Kind::Keyboard, Some(8) => Kind::Head, Some(9 | 10 | 11) => Kind::Pad, _ => Kind::Mouse };
        }
        v.push(Dev { id: format!("lg{pid:04x}{n}"), name, kind, pct: Some(pct), charging, rough: false });
    }
    v
}
fn hid() -> Vec<Dev> {
    let mut v: Vec<Dev> = vec![];
    unsafe {
        let g = HidD_GetHidGuid();
        let mut n = 0;
        if CM_Get_Device_Interface_List_SizeW(&mut n, &g, PCWSTR::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS || n < 2 { return v; }
        let mut b = vec![0u16; n as usize];
        if CM_Get_Device_Interface_ListW(&g, PCWSTR::null(), &mut b, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS { return v; }
        for path in split(&b) {
            let s = String::from_utf16_lossy(&path).to_lowercase();
            let num = |k: &str| s.split_once(k).and_then(|(_, r)| u16::from_str_radix(r.get(..4)?, 16).ok());
            let (Some(vid), Some(pid)) = (num("vid_"), num("pid_")) else { continue };
            if !matches!(vid, 0x7768 | 0x3554 | 0x046d) { continue; }
            // сначала без доступа: только узнать, что это за вход
            let Ok(h) = CreateFileW(PCWSTR(path.as_ptr()), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) else { continue };
            let (mut pp, mut c, mut name) = (PHIDP_PREPARSED_DATA::default(), HIDP_CAPS::default(), [0u16; 128]);
            if HidD_GetPreparsedData(h, &mut pp).as_bool() { let _ = HidP_GetCaps(pp, &mut c); let _ = HidD_FreePreparsedData(pp); }
            let _ = HidD_GetProductString(h, name.as_mut_ptr() as *mut _, 254);
            let _ = CloseHandle(h);
            let name = String::from_utf16_lossy(&name[..name.iter().position(|c| *c == 0).unwrap_or(0)]);
            let (size, out) = (c.InputReportByteLength as usize, c.OutputReportByteLength as usize);
            let dev = |name: String, pct, charging| Dev { id: format!("{vid:04x}{pid:04x}"), name, kind: Kind::Mouse, pct, charging, rough: false };
            match (vid, c.UsagePage, c.Usage) {
                (0x7768, 0xffb2, _) if (size, out) == (64, 64) => { let Some(p) = Port::open(&path, size) else { continue }; if let Some(pct) = p.ask(&[6, 5, 1], out, 700, nearlink) { v.push(dev(name, pct, false)); } }
                (0x3554, 0xff02, 2) if (size, out) == (17, 17) => {
                    let Some(p) = Port::open(&path, size) else { continue };
                    let Some((link, _)) = p.ask(&compx_ask(3), out, 500, |b| compx(b, 3)) else { continue };
                    let got = if link == 1 { p.ask(&compx_ask(4), out, 700, |b| compx(b, 4)).filter(|g| g.0 <= 100) } else { None };
                    // «2.4G Wireless Receiver» — не имя, а приёмник вообще
                    v.push(dev(if name.contains("Receiver") { String::new() } else { name }, got.map(|g| g.0), got.is_some_and(|g| g.1 == 1)));
                }
                (0x046d, 0xff00 | 0xff43, _) if (size, out) == (20, 20) => if let Some(p) = Port::open(&path, size) { v.extend(logitech(&p, pid)); },
                _ => {}
            }
        }
    }
    v
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replies() {
        // ответы из описаний и с настоящих приёмников
        let mut b = vec![6, 5, 0x24, 0, 0, 1, 0, 0x25, 0x6d, 0x15, 0x10, 1, 1, 0x5a]; b.resize(64, 0);
        assert_eq!(nearlink(&b), Some(Some(90)));
        let mut b = vec![6, 0xfa, 2, 0, 0, 1, 0]; b.resize(64, 0);
        assert_eq!(nearlink(&b), Some(None));
        assert_eq!((compx_ask(3)[16], compx_ask(4)[16]), (0x4a, 0x49));
        assert_eq!(compx(&[8, 3, 0, 0, 0, 1, 0, 0x5b, 0x2b, 0xb9, 0, 0, 0, 0, 0, 0, 0x0a], 3), Some((0, 0x5b)));
        assert_eq!(compx(&[8, 4, 0, 0, 0, 2, 75, 1, 0x0f, 0xa0, 0, 0, 0, 0, 0, 0, 0], 4), Some((75, 1)));
        assert_eq!(compx(&[8, 3, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 4), None);
    }
    #[test]
    fn address() {
        assert_eq!(mac(r"BTHENUM\DEV_A1B2C3D4E5F6\7&1A2B3C4D&0&BLUETOOTHDEVICE_A1B2C3D4E5F6").as_deref(), Some("A1B2C3D4E5F6"));
        assert_eq!(mac(r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_VID&0001004C_PID&2014\7&1A2B3C4D&0&A1B2C3D4E5F6_C00000000").as_deref(), Some("A1B2C3D4E5F6"));
        assert_eq!(mac(r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_LOCALMFG&000A\7&1A2B&0&000000000000_00000002"), None);
        assert_eq!((kind_of("", 0x240404), kind_of("", 0x002580), kind_of("Galaxy Buds2", 0), kind_of("MX Master 3", 0)), (Kind::Head, Kind::Mouse, Kind::Head, Kind::Mouse));
    }
    /// Живой опрос этого компьютера: не падает и не виснет.
    #[test]
    fn live() { let t = Instant::now(); let v = read(); println!("{:?} за {:?}", v.iter().map(|d| (&d.kind, d.pct)).collect::<Vec<_>>(), t.elapsed()); assert!(t.elapsed().as_secs() < 20); }
}
