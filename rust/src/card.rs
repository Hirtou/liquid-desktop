//! Цифры видеокарты. NVIDIA — напрямую из драйвера (NVAPI, потом NVML, потом nvidia-smi); AMD и Intel — средствами
//! самой Windows, теми же, что у Диспетчера задач. Чего драйвер не отдаёт — None.
use core::ffi::c_void;
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Performance::*;
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Data { pub name: String, pub vendor: &'static str, pub load: Option<f64>, pub temp: Option<f64>, pub mem: Option<f64>, pub total: Option<f64>, pub power: Option<f64>, pub power_pct: Option<f64>, pub fan: Option<f64>, pub rpm: Option<f64> }
type P = *mut c_void;
fn lib(path: &str) -> Option<HMODULE> { unsafe { LoadLibraryW(&HSTRING::from(path)).ok() } }
fn sym(h: HMODULE, name: &str) -> Option<P> { let n = std::ffi::CString::new(name).ok()?; unsafe { GetProcAddress(h, PCSTR(n.as_ptr() as _)).map(|f| f as P) } }
fn sys(name: &str) -> String { format!("{}\\System32\\{name}", std::env::var("WINDIR").unwrap_or("C:\\Windows".into())) }
fn short(b: &[u8]) -> String { String::from_utf8_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]).replace("NVIDIA ", "").replace("GeForce ", "") }

// ---------- NVAPI ----------
type F2 = unsafe extern "C" fn(P, P) -> i32;
type F3 = unsafe extern "C" fn(P, u32, P) -> i32;
struct Nvapi { gpu: P, name: String, pstates: F2, thermal: Option<F3>, memory: Option<F2>, fans: Option<F2>, power: Option<F2>, tdp: Option<f64> }
fn buf<const N: usize>(version: u32) -> [u32; N] { let mut b = [0; N]; b[0] = N as u32 * 4 | version << 16; b }
impl Nvapi {
    fn new() -> Option<Nvapi> {
        unsafe {
            let q: unsafe extern "C" fn(u32) -> P = std::mem::transmute(sym(lib(&sys("nvapi64.dll"))?, "nvapi_QueryInterface")?);
            let f2 = |n: u32| { let p = q(n); (!p.is_null()).then(|| std::mem::transmute::<P, F2>(p)) };
            let init: unsafe extern "C" fn() -> i32 = { let p = q(0x0150E828); if p.is_null() { return None; } std::mem::transmute(p) };
            if init() != 0 { return None; }
            let (mut gpus, mut n) = ([std::ptr::null_mut::<c_void>(); 64], 0u32);
            if f2(0xE5AC921F)?(gpus.as_mut_ptr() as _, &mut n as *mut _ as _) != 0 || n < 1 { return None; }
            let mut b = [0u8; 64];
            f2(0xCEEE8E9F)?(gpus[0], b.as_mut_ptr() as _);
            let th = q(0xE3640A56);
            let s = Nvapi { gpu: gpus[0], name: short(&b), pstates: f2(0x60DED2ED)?, thermal: (!th.is_null()).then(|| std::mem::transmute::<P, F3>(th)), memory: f2(0x07F9B368), fans: f2(0x35AED5E8), power: f2(0xEDCF624E), tdp: None };
            s.load()?;
            Some(s)
        }
    }
    fn call(&self, f: Option<F2>, b: &mut [u32]) -> Option<()> { (unsafe { f?(self.gpu, b.as_mut_ptr() as _) } == 0 && b[1] != 0).then_some(()) }
    fn load(&self) -> Option<f64> { let mut b = buf::<18>(1); (unsafe { (self.pstates)(self.gpu, b.as_mut_ptr() as _) } == 0 && b[2] != 0).then(|| b[3] as f64) }
    fn read(&mut self) -> Option<Data> {
        let load = self.load()?;
        let mut d = Data { name: self.name.clone(), vendor: "nvidia", load: Some(load), ..Default::default() };
        let mut b = buf::<17>(2);
        if let Some(f) = self.thermal { if unsafe { f(self.gpu, 15, b.as_mut_ptr() as _) } == 0 && b[1] != 0 { d.temp = Some(b[5] as i32 as f64); } }
        let mut b = buf::<8>(3);
        if self.call(self.memory, &mut b).is_some() { (d.mem, d.total) = (Some((b[1] - b[5].min(b[1])) as f64 / 1024.0), Some(b[1] as f64 / 1024.0)); }
        let mut b = buf::<426>(1);
        if self.call(self.fans, &mut b).is_some() { d.rpm = Some(b[11] as f64); }
        let mut b = buf::<18>(1);
        if self.call(self.power, &mut b).is_some() { d.power_pct = (0..b[1].min(4) as usize).find(|i| b[2 + 4 * i] == 0).map(|i| b[4 + 4 * i] as f64 / 1000.0); }
        if let Some(p) = d.power_pct {
            let tdp = *self.tdp.get_or_insert_with(|| smi("power.limit").and_then(|v| v.first()?.parse().ok()).unwrap_or(0.0));
            if tdp > 0.0 { d.power = Some(p * tdp / 100.0); }
        }
        Some(d)
    }
}
/// nvidia-smi без окна консоли: первая строка ответа по полям.
fn smi(fields: &str) -> Option<Vec<String>> {
    use std::os::windows::process::CommandExt;
    let o = std::process::Command::new("nvidia-smi").args([&format!("--query-gpu={fields}"), "--format=csv,noheader,nounits"]).creation_flags(0x08000000).output().ok()?;
    let s = String::from_utf8_lossy(&o.stdout).to_string();
    Some(s.lines().next()?.split(',').map(|x| x.trim().to_string()).collect())
}
// ---------- NVML ----------
struct Nvml { h: HMODULE, dev: P, name: String }
impl Nvml {
    fn new() -> Option<Nvml> {
        for p in [sys("nvml.dll"), format!("{}\\NVIDIA Corporation\\NVSMI\\nvml.dll", std::env::var("ProgramFiles").unwrap_or_default())] {
            let Some(h) = lib(&p) else { continue };
            unsafe {
                let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(sym(h, "nvmlInit_v2")?);
                let get: unsafe extern "C" fn(u32, *mut P) -> i32 = std::mem::transmute(sym(h, "nvmlDeviceGetHandleByIndex_v2")?);
                let mut dev = std::ptr::null_mut();
                if init() != 0 || get(0, &mut dev) != 0 { continue; }
                let mut b = [0u8; 96];
                let name: F3x = std::mem::transmute(sym(h, "nvmlDeviceGetName")?);
                name(dev, b.as_mut_ptr() as _, 96);
                return Some(Nvml { h, dev, name: short(&b) });
            }
        }
        None
    }
    fn read(&self) -> Option<Data> {
        let get = |n: &str, out: P| sym(self.h, n).is_some_and(|f| unsafe { std::mem::transmute::<P, F2>(f)(self.dev, out) } == 0);
        let one = |n: &str| { let mut v = 0u32; get(n, &mut v as *mut _ as _).then_some(v as f64) };
        let mut d = Data { name: self.name.clone(), vendor: "nvidia", ..Default::default() };
        let mut u = [0u32; 2];
        d.load = get("nvmlDeviceGetUtilizationRates", u.as_mut_ptr() as _).then_some(u[0] as f64);
        let mut t = 0u32;
        d.temp = sym(self.h, "nvmlDeviceGetTemperature").filter(|f| unsafe { std::mem::transmute::<P, F3>(*f)(self.dev, 0, &mut t as *mut _ as _) } == 0).map(|_| t as f64);
        let mut m = [40u64 | 2 << 24, 0, 0, 0, 0]; // v2: занято без резерва драйвера
        if get("nvmlDeviceGetMemoryInfo_v2", m.as_mut_ptr() as _) { (d.total, d.mem) = (Some(m[1] as f64 / 1048576.0), Some(m[4] as f64 / 1048576.0)); }
        else { let mut m = [0u64; 3]; if get("nvmlDeviceGetMemoryInfo", m.as_mut_ptr() as _) { (d.total, d.mem) = (Some(m[0] as f64 / 1048576.0), Some(m[2] as f64 / 1048576.0)); } }
        d.power = one("nvmlDeviceGetPowerUsage").map(|v| v / 1000.0);
        d.fan = one("nvmlDeviceGetFanSpeed");
        d.load.or(d.temp).map(|_| d)
    }
}
type F3x = unsafe extern "C" fn(P, P, u32) -> i32;
// ---------- любая карта: gdi32 и счётчики Windows ----------
#[repr(C)] #[derive(Clone, Copy, Default)] struct Adapter { handle: u32, low: u32, high: i32, sources: u32, precise: i32 }
#[repr(C)] struct Enum { count: u32, list: *mut Adapter }
#[repr(C)] struct Query { handle: u32, kind: u32, data: P, size: u32 }
#[repr(C)] #[derive(Default)] struct Perf { index: u32, freq: [u64; 5], fan: u32, power: u32, temp: u32, state: u8 }
type Kmt = unsafe extern "system" fn(P) -> i32;
struct Counter { q: isize, c: isize }
impl Counter {
    fn new(path: PCWSTR) -> Option<Counter> {
        unsafe {
            let mut s = Counter { q: 0, c: 0 };
            if PdhOpenQueryW(None, 0, &mut s.q) != 0 || PdhAddEnglishCounterW(s.q, path, 0, &mut s.c) != 0 { return None; }
            PdhCollectQueryData(s.q); // проценты считаются между двумя соседними замерами
            Some(s)
        }
    }
    fn read(&self) -> Vec<(String, f64)> {
        unsafe {
            if PdhCollectQueryData(self.q) != 0 { return vec![]; }
            let (fmt, mut size, mut n) = (PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000), 0, 0);
            PdhGetFormattedCounterArrayW(self.c, fmt, &mut size, &mut n, None);
            if size == 0 { return vec![]; }
            let mut b = vec![0u64; size as usize / 8 + 1];
            let p = b.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(self.c, fmt, &mut size, &mut n, Some(p)) != 0 { return vec![]; }
            std::slice::from_raw_parts(p, n as usize).iter().filter(|i| i.FmtValue.CStatus <= 1).map(|i| (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue)).collect()
        }
    }
}
struct Any { query: Kmt, handle: u32, luid: String, name: String, total: Option<f64>, vendor: &'static str, load: Option<Counter>, mem: Option<Counter> }
impl Any {
    fn new() -> Option<Any> {
        unsafe {
            let h = lib(&sys("gdi32.dll"))?;
            let f = |n: &str| sym(h, n).map(|p| std::mem::transmute::<P, Kmt>(p));
            let (list, query, close) = (f("D3DKMTEnumAdapters2")?, f("D3DKMTQueryAdapterInfo")?, f("D3DKMTCloseAdapter")?);
            let mut e = Enum { count: 0, list: std::ptr::null_mut() };
            if list(&mut e as *mut _ as _) != 0 || e.count == 0 { return None; }
            let mut v = vec![Adapter::default(); e.count as usize];
            e.list = v.as_mut_ptr();
            if list(&mut e as *mut _ as _) != 0 { return None; }
            let mut best: Option<(u64, Adapter, String, u32)> = None;
            let mut seen = vec![];
            for a in &v[..e.count as usize] {
                let info = |kind: u32, data: P, size: usize| query(&mut Query { handle: a.handle, kind, data, size: size as u32 } as *mut _ as _) == 0;
                let (mut kind, mut seg, mut reg, mut ids) = (0u32, [0u64; 3], vec![0u16; 1040], [0u32; 7]);
                let good = !seen.contains(&(a.high, a.low)) && info(15, &mut kind as *mut _ as _, 4) && kind & 4 == 0 && info(8, reg.as_mut_ptr() as _, 2080); // не программная
                seen.push((a.high, a.low));
                let name = String::from_utf16_lossy(&reg[..reg.iter().position(|c| *c == 0).unwrap_or(0)]).trim().to_string();
                let mut drop_it = a.handle;
                if good && !name.is_empty() {
                    info(3, seg.as_mut_ptr() as _, 24);
                    info(31, ids.as_mut_ptr() as _, 28);
                    if best.as_ref().is_none_or(|b| seg[0] > b.0) { drop_it = best.take().map(|b| b.1.handle).unwrap_or(0); best = Some((seg[0], *a, name, ids[1])); }
                }
                if drop_it != 0 { close(&mut drop_it as *mut _ as _); }
            }
            let (total, a, mut name, vendor) = best?;
            let low = name.to_lowercase();
            let vendor = match vendor { 0x1002 | 0x1022 => "amd", 0x10DE => "nvidia", 0x8086 => "intel", _ => if low.contains("radeon") || low.contains("amd") { "amd" } else if low.contains("nvidia") || low.contains("geforce") { "nvidia" } else if low.contains("intel") { "intel" } else { "" } };
            for c in ["NVIDIA ", "GeForce ", "AMD ", "(TM)", "(R)"] { name = name.replace(c, ""); }
            Some(Any { query, handle: a.handle, luid: format!("luid_0x{:08X}_0x{:08X}_", a.high as u32, a.low), name: name.split_whitespace().collect::<Vec<_>>().join(" "), total: (total > 0).then(|| total as f64 / 1048576.0), vendor,
                load: Counter::new(w!("\\GPU Engine(*)\\Utilization Percentage")), mem: Counter::new(w!("\\GPU Adapter Memory(*)\\Dedicated Usage")) })
        }
    }
    fn read(&self) -> Option<Data> {
        let mut p = Perf::default();
        let have = unsafe { (self.query)(&mut Query { handle: self.handle, kind: 62, data: &mut p as *mut _ as _, size: std::mem::size_of::<Perf>() as u32 } as *mut _ as _) } == 0;
        let temp = (have && p.temp > 0 && p.temp < 1500).then(|| p.temp as f64 / 10.0);
        // как в Диспетчере задач: по каждому «движку» сумма процессов, берём самый занятый
        let load = self.load.as_ref().map(|c| {
            let mut m = std::collections::HashMap::<String, f64>::new();
            for (n, v) in c.read() { if n.contains(&self.luid) { *m.entry(n.rsplit("_eng_").next().unwrap_or("").into()).or_default() += v; } }
            m.into_values().fold(0.0, f64::max).min(100.0)
        });
        let mem = self.mem.as_ref().and_then(|c| c.read().into_iter().filter(|x| x.0.contains(&self.luid)).map(|x| x.1).reduce(|a, b| a + b)).map(|v| v / 1048576.0);
        temp.or(load)?;
        Some(Data { name: self.name.clone(), vendor: self.vendor, load, temp, mem, total: self.total, power: None, power_pct: (have && p.power > 0 && p.power <= 2000).then(|| p.power as f64 / 10.0), fan: None, rpm: (have && p.fan > 0).then_some(p.fan as f64) })
    }
}
enum Way { Api(Nvapi), Ml(Nvml), Any(Any), Smi, None }
struct Reader { way: Way, step: u8 }
unsafe impl Send for Reader {} // ручки драйвера не привязаны к потоку, а доступ — по замку
static R: Mutex<Option<Reader>> = Mutex::new(None);
/// Цифры карты; None — ничего не нашлось. Первый раз долго — звать в фоне.
pub fn read() -> Option<Data> {
    let mut g = R.lock().unwrap();
    let r = g.get_or_insert(Reader { way: Way::None, step: 0 });
    for _ in 0..6 {
        let d = match &mut r.way {
            Way::Api(a) => a.read(), Way::Ml(m) => m.read(), Way::Any(a) => a.read(), Way::None => None,
            Way::Smi => smi("name,utilization.gpu,temperature.gpu,memory.used,memory.total,power.draw,fan.speed").filter(|v| v.len() >= 7).map(|v| {
                let n = |i: usize| v[i].parse().ok();
                Data { name: v[0].replace("NVIDIA ", "").replace("GeForce ", ""), vendor: "nvidia", load: n(1), temp: n(2), mem: n(3), total: n(4), power: n(5), power_pct: None, fan: n(6), rpm: None }
            }),
        };
        if d.is_some() { return d; }
        r.step += 1; // этот путь не отдал — следующий
        r.way = match r.step { 1 => Nvapi::new().map(Way::Api), 2 => Nvml::new().map(Way::Ml), 3 => Some(Way::Smi), 4 => Any::new().map(Way::Any), _ => { r.step = 0; r.way = Way::None; return None; } }.unwrap_or(Way::None);
    }
    None
}
#[cfg(test)]
mod tests {
    #[test]
    fn both_ways_agree() { // NVAPI и счётчики Windows — об одной карте
        let (a, b) = (super::read().unwrap(), super::Any::new().unwrap().read().unwrap());
        eprintln!("{a:?}\n{b:?}");
        assert_eq!(a.name, b.name);
        assert!((a.temp.unwrap() - b.temp.unwrap()).abs() < 5.0);
        assert!((a.total.unwrap() - b.total.unwrap()).abs() < 600.0);
    }
}
