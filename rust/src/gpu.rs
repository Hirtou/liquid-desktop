//! Видеокарта: один захват рабочего стола на всех, одно размытие на всех, стекло каждого виджета — шейдером.
use windows::core::*;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::*;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::Fxc::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::WinRT::Direct3D11::*;
use windows::Win32::System::WinRT::Graphics::Capture::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use std::sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc, Mutex};
use std::time::{Duration, Instant};

const HLSL: &str = include_str!("glass.hlsl");
pub const SMALL: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Params {
    pub win: [f32; 4],
    pub card: [f32; 4],
    pub desk: [f32; 4],
    pub mon: [f32; 4],
    pub tint: [[f32; 4]; 2],
    pub rim: [[f32; 4]; 4],
    pub rim_at: [f32; 4],
    pub opt: [f32; 4],
    pub mouse: [f32; 4],
    pub glow: [[f32; 4]; 4],
    pub glow_opt: [f32; 4],  // раскладка, размах, сила, плотность изморози (0 — живое стекло)
    pub grad_opt: [f32; 4],  // своя тема: 1 — ровный градиент, 2 — круговой (заливка, угол, обводка, угол)
    pub fill: [[f32; 4]; 6], pub fill_at: [[f32; 4]; 2],
    pub edge: [[f32; 4]; 6], pub edge_at: [[f32; 4]; 2],
    pub fix: [f32; 4],       // доля притемнения ради читаемости, прозрачность окна
}

pub struct Tex {
    pub tex: ID3D11Texture2D,
    pub rtv: ID3D11RenderTargetView,
    pub srv: ID3D11ShaderResourceView,
    pub w: u32,
    pub h: u32,
}

/// Запасной снимок стола: просим его окно нарисовать себя. Медленнее, зато Windows не обводит экран жёлтой рамкой.
struct Slow { hwnd: isize, got: Arc<Mutex<Option<crate::paint::Pic>>>, stop: Arc<AtomicBool>, asked: Arc<Mutex<Instant>>, origin: (i32, i32), size: (i32, i32), at: Instant }
impl Drop for Slow { fn drop(&mut self) { self.stop.store(true, Relaxed); } }
impl Slow {
    fn new() -> Option<Slow> {
        let h = crate::win::backdrop()?;
        let r = crate::win::rect(h);
        let (size, hwnd) = ((r.right - r.left, r.bottom - r.top), h.0 as isize);
        let (got, stop) = (Arc::new(Mutex::new(None)), Arc::new(AtomicBool::new(false)));
        let asked = Arc::new(Mutex::new(Instant::now()));
        let (g, s, a) = (got.clone(), stop.clone(), asked.clone());
        std::thread::spawn(move || {
            let (mut was, mut same, mut good, mut told) = (0u64, 0u32, false, false);
            let blind = std::env::var_os("LIQUID_BLIND").is_some(); // проверка: стол не снимается никак
            while !s.load(Relaxed) {
                // игра или всё закрыто окнами — кадры никому не нужны
                if a.lock().unwrap().elapsed().as_secs() >= 2 { std::thread::sleep(Duration::from_millis(100)); continue; }
                let t = Instant::now();
                let print = |h: HWND| crate::island::glass::dib(size.0, size.1, |d| unsafe { windows::Win32::Storage::Xps::PrintWindow(h, d, windows::Win32::Storage::Xps::PRINT_WINDOW_FLAGS(2)).as_bool() });
                let dark = |p: &crate::paint::Pic| p.px.chunks_exact(4).step_by(61).all(|c| c[0].max(c[1]).max(c[2]) < 6);
                let mut p = print(HWND(hwnd as *mut _));
                // отказ или сплошная чернота: на Windows 10 обои могут лежать в другом окне стола. Если черно везде — берём файл обоев (stand_in)
                if !good && p.as_ref().is_none_or(dark) { p = crate::win::progman().filter(|h| h.0 as isize != hwnd).and_then(print).filter(|p| !dark(p)); }
                if blind { p = None; }
                if p.is_none() && !told { told = true; crate::log::line("стол: запасной снимок тоже не вышел (отказ или сплошная чернота), пробую дальше"); }
                if p.is_none() { same = same.saturating_add(1); }
                if let Some(p) = p {
                    good = true;
                    // каждая 61-я точка: сменилась ли картинка
                    let n = p.px.chunks_exact(4).step_by(61).fold(1469598103934665603u64, |h, c| (h ^ u32::from_le_bytes([c[0], c[1], c[2], 0]) as u64).wrapping_mul(1099511628211));
                    if n == was { same = same.saturating_add(1); } else { (was, same) = (n, 0); *g.lock().unwrap() = Some(p); }
                }
                // обои живые — чаще, стоят на месте — раз в секунду; и не больше трети одного ядра
                let rest = if same > 12 { 1000 } else { 80 };
                std::thread::sleep(Duration::from_millis(rest).max(t.elapsed() * 2));
            }
        });
        Some(Slow { hwnd, got, stop, asked, origin: (r.left, r.top), size, at: Instant::now() })
    }
}
/// Запретили ли программам убирать рамку захвата (Параметры — Конфиденциальность). Windows при этом отвечает «готово», а рамку рисует.
fn border_denied() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    const P: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\graphicsCaptureWithoutBorder";
    [(HKEY_LOCAL_MACHINE, P.to_string()), (HKEY_CURRENT_USER, P.to_string()), (HKEY_CURRENT_USER, format!("{P}\\NonPackaged"))].iter().any(|(r, p)| crate::sys::reg_text(*r, p, "Value").is_some_and(|v| v.eq_ignore_ascii_case("deny")))
}
/// Жёлтая ли полоска точек (BGRA): рамка захвата — сплошной оранжево-жёлтый.
fn yellow(px: &[u8]) -> bool {
    let n = px.chunks_exact(4).filter(|c| { let (b, g, r) = (c[0] as i32, c[1] as i32, c[2] as i32); r > 200 && (120..=225).contains(&g) && b < 90 && r - g > 15 && g - b > 60 }).count();
    n * 10 >= px.len() / 4 * 9
}
/// Обведён ли стол рамкой захвата: хотя бы с одной стороны самый край жёлтый, а чуть глубже — уже нет.
fn bordered(mons: &[RECT]) -> bool {
    let mut n = [false; 4];
    for m in mons {
        let (w, h) = (m.right - m.left, m.bottom - m.top);
        let strip = |x, y, w, h| crate::win::grab(RECT { left: x, top: y, right: x + w, bottom: y + h }).is_some_and(|p| yellow(&p.px));
        let line = |side: usize, k: i32| match side { 0 => strip(m.left + w / 8, m.top + k, w / 2, 1), 1 => strip(m.left + k, m.top + h / 8, 1, h / 2), 2 => strip(m.right - 1 - k, m.top + h / 8, 1, h / 2), _ => strip(m.left + w / 8, m.bottom - 1 - k, w / 2, 1) };
        for (i, v) in n.iter_mut().enumerate() { *v |= (0..4).any(|k| line(i, k)) && !line(i, 12); }
    }
    n.contains(&true)
}
struct Capture {
    hwnd: HWND,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    origin: (i32, i32),
    size: (i32, i32),
}
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

pub struct Gpu {
    pub dev: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    pub d2: ID2D1DeviceContext,
    pub d2p: ID2D1DeviceContext, // для своих окон: рисуются, пока первый занят превью
    pub d2f: ID2D1Factory1,
    dxgi: IDXGIFactory2,
    dcomp: IDCompositionDevice,
    vs: ID3D11VertexShader,
    down: ID3D11PixelShader,
    blur: ID3D11PixelShader,
    glass: ID3D11PixelShader,
    warp: ID3D11PixelShader,
    cb: ID3D11Buffer,
    sam: ID3D11SamplerState,
    small: Option<[Tex; 2]>, // [0] — готовое размытие
    raw: Option<Tex>,        // уменьшенный стол до размытия (для смены силы размытия без нового кадра)
    cap: Option<Capture>,
    slow: Option<Slow>,
    framed: bool,      // рамку захвата не убрать — снимаем стол по-старому
    looks: (u32, Option<Instant>), // сколько раз искали рамку и когда искать снова
    tried: Option<std::time::Instant>,
    stand: (i32, i32), // левый верх подставной картинки: пока живого снимка нет
    asked: Option<Instant>, // когда стол понадобился впервые
    fails: u32,
    looked: std::cell::Cell<Instant>,
    pub frames: u64,
    pub full: Option<Tex>, // полный кадр стола — только для снимка в файл
    pub keep: bool,
}

pub struct Surface {
    swap: Option<IDXGISwapChain1>,
    rtv: Option<ID3D11RenderTargetView>,
    pub content: Tex,
    pub bmp: ID2D1Bitmap1,
    _tree: Option<(IDCompositionTarget, IDCompositionVisual)>,
    flat: Option<(Tex, ID3D11Texture2D, ID3D11ShaderResourceView)>, // желе: ровная картинка окна и сетка сдвигов
}

impl Surface {
    /// Куда рисовать мимо Direct2D: сразу в окно, без окна — в картинку.
    pub fn target(&self) -> &ID3D11RenderTargetView { self.rtv.as_ref().unwrap_or(&self.content.rtv) }
    pub fn flip(&self) -> Result<()> { if let Some(s) = &self.swap { unsafe { s.Present(0, DXGI_PRESENT(0)).ok()?; } } Ok(()) }
    pub fn free(&mut self) { self.flat = None; self._tree = None; self.rtv = None; self.swap = None; }
}

unsafe fn compile(entry: PCSTR, target: PCSTR) -> Result<ID3DBlob> { compile_src(HLSL, entry, target) }
pub unsafe fn compile_src(src: &str, entry: PCSTR, target: PCSTR) -> Result<ID3DBlob> {
    let (mut code, mut err) = (None, None);
    let r = D3DCompile(src.as_ptr() as _, src.len(), None, None, None, entry, target, D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut code, Some(&mut err));
    if r.is_err() {
        if let Some(e) = err {
            eprintln!("{}", String::from_utf8_lossy(std::slice::from_raw_parts(e.GetBufferPointer() as *const u8, e.GetBufferSize())));
        }
    }
    r?;
    Ok(code.unwrap())
}
pub unsafe fn bytes(b: &ID3DBlob) -> &[u8] {
    std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize())
}

impl Gpu {
    pub fn new() -> Result<Gpu> {
        unsafe {
            let (mut dev, mut ctx) = (None, None);
            let mut make = |kind| D3D11CreateDevice(None, kind, None, D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx));
            // --warp: не трогать видеокарту совсем — проверить, не в драйвере ли дело
            if std::env::args().any(|a| a == "--warp") { crate::log::line("видеокарта отключена (--warp) — рисую процессором"); make(D3D_DRIVER_TYPE_WARP)?; }
            else if let Err(e) = make(D3D_DRIVER_TYPE_HARDWARE) { // нет драйвера видеокарты — рисует процессор, но виджеты есть
                crate::log::line(&format!("видеокарта не отвечает ({e}) — рисую процессором"));
                make(D3D_DRIVER_TYPE_WARP)?;
            }
            let (dev, ctx): (ID3D11Device, ID3D11DeviceContext) = (dev.unwrap(), ctx.unwrap());
            let dd: IDXGIDevice = dev.cast()?;
            let d2f: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = d2f.CreateDevice(&dd)?;
            let (d2, d2p) = (d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?, d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?);
            for d in [&d2, &d2p] { d.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE); }
            let (mut vs, mut down, mut blur, mut glass, mut warp) = (None, None, None, None, None);
            let v = compile(s!("vs"), s!("vs_5_0"))?;
            dev.CreateVertexShader(bytes(&v), None, Some(&mut vs))?;
            dev.CreatePixelShader(bytes(&compile(s!("down"), s!("ps_5_0"))?), None, Some(&mut down))?;
            dev.CreatePixelShader(bytes(&compile(s!("blur"), s!("ps_5_0"))?), None, Some(&mut blur))?;
            dev.CreatePixelShader(bytes(&compile(s!("glass"), s!("ps_5_0"))?), None, Some(&mut glass))?;
            dev.CreatePixelShader(bytes(&compile(s!("warp"), s!("ps_5_0"))?), None, Some(&mut warp))?;
            let mut cb = None;
            dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: std::mem::size_of::<Params>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb))?;
            let mut sam = None;
            dev.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut sam))?;
            ctx.PSSetSamplers(0, Some(&[sam.clone()]));
            Ok(Gpu { dxgi: CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?, dcomp: DCompositionCreateDevice(&dd)?, dev, ctx, d2, d2p, d2f,
                     vs: vs.unwrap(), down: down.unwrap(), blur: blur.unwrap(), glass: glass.unwrap(), warp: warp.unwrap(), cb: cb.unwrap(), sam: sam.unwrap(),
                     small: None, raw: None, cap: None, slow: None, framed: std::env::var_os("LIQUID_SLOW").is_some(), looks: (0, None), stand: (0, 0), asked: None, fails: 0, looked: std::cell::Cell::new(Instant::now()), tried: None, frames: 0, full: None, keep: false })
        }
    }

    pub fn tex(&self, w: u32, h: u32) -> Result<Tex> {
        unsafe {
            let d = D3D11_TEXTURE2D_DESC { Width: w.max(1), Height: h.max(1), MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, ..Default::default() };
            let (mut t, mut r, mut s) = (None, None, None);
            self.dev.CreateTexture2D(&d, None, Some(&mut t))?;
            let t = t.unwrap();
            self.dev.CreateRenderTargetView(&t, None, Some(&mut r))?;
            self.dev.CreateShaderResourceView(&t, None, Some(&mut s))?;
            Ok(Tex { tex: t, rtv: r.unwrap(), srv: s.unwrap(), w, h })
        }
    }

    unsafe fn pass(&self, ps: &ID3D11PixelShader, p: &Params, rtv: &ID3D11RenderTargetView, srv: [&ID3D11ShaderResourceView; 2], view: (u32, u32, u32, u32)) {
        let c = &self.ctx;
        c.UpdateSubresource(&self.cb, 0, None, p as *const _ as _, 0, 0);
        c.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
        c.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: view.0 as f32, TopLeftY: view.1 as f32, Width: view.2 as f32, Height: view.3 as f32, MinDepth: 0.0, MaxDepth: 1.0 }]));
        c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        c.IASetInputLayout(None);
        c.VSSetShader(&self.vs, None);
        c.PSSetShader(ps, None);
        c.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
        c.PSSetShaderResources(0, Some(&[Some(srv[0].clone()), Some(srv[1].clone())]));
        c.Draw(3, 0);
        c.PSSetShaderResources(0, Some(&[None, None]));
        c.OMSetRenderTargets(Some(&[None]), None);
    }

    // ---------- рабочий стол ----------

    fn start_capture(&mut self) -> Result<()> {
        if std::env::var_os("LIQUID_BLIND").is_some() { return Err(E_FAIL.into()); }
        unsafe {
            let hwnd = crate::win::backdrop().ok_or_else(|| Error::from(E_FAIL))?;
            let ins: IGraphicsCaptureItemInterop = factory::<GraphicsCaptureItem, _>()?;
            let item: GraphicsCaptureItem = ins.CreateForWindow(hwnd)?;
            let size = item.Size()?;
            let d: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&self.dev.cast::<IDXGIDevice>()?)?.cast()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&d, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
            let session = pool.CreateCaptureSession(&item)?;
            let _ = session.SetIsCursorCaptureEnabled(false);
            let test = std::env::var_os("LIQUID_BORDER").is_some(); // проверка: нарочно с рамкой
            if session.SetIsBorderRequired(test).is_err() || border_denied() {
                crate::log::line("стол: рамку захвата не убрать — снимаю запасным способом");
                self.framed = true;
                let _ = session.Close();
                let _ = pool.Close();
                return Ok(());
            }
            session.StartCapture()?;
            self.looks = (0, Some(Instant::now() + Duration::from_millis(1500)));
            let mut r = RECT::default();
            GetWindowRect(hwnd, &mut r)?;
            self.cap = Some(Capture { hwnd, pool, session, origin: (r.left, r.top), size: (size.Width, size.Height) });
            Ok(())
        }
    }

    /// Где левый верх снимка на экране.
    pub fn origin(&self) -> (i32, i32) { self.cap.as_ref().map(|c| c.origin).or(self.slow.as_ref().map(|c| c.origin)).unwrap_or(self.stand) }

    /// Свежий кадр рабочего стола -> размытая копия. true — картинка новая. mons — мониторы (экранные координаты).
    pub fn desktop(&mut self, mons: &[RECT], sigma: f32, again: bool) -> bool {
        if self.live(mons, sigma, again) { return true; }
        if self.raw.is_some() { return false; }
        // Снимка всё нет, а без фона виджет не рисуется совсем: подставляем файл обоев, живой снимок его потом сменит
        if self.asked.get_or_insert_with(Instant::now).elapsed().as_millis() < 700 { return false; }
        crate::log::line("стол: снимка нет — беру файл обоев");
        match self.stand_in(mons, sigma) { Ok(()) => true, Err(e) => { crate::log::line(&format!("стол: обои не подставились: {e}")); self.asked = None; false } }
    }
    fn stand_in(&mut self, mons: &[RECT], sigma: f32) -> Result<()> {
        let all = mons.iter().fold(None, |a: Option<RECT>, m| Some(a.map_or(*m, |a| RECT { left: a.left.min(m.left), top: a.top.min(m.top), right: a.right.max(m.right), bottom: a.bottom.max(m.bottom) }))).ok_or_else(|| Error::from(E_FAIL))?;
        // рабочий цвет стола — если обоев нет вовсе
        let c = unsafe { windows::Win32::Graphics::Gdi::GetSysColor(windows::Win32::Graphics::Gdi::COLOR_BACKGROUND) }.to_le_bytes();
        let p = crate::skins::wallpaper_path().and_then(|p| crate::pic::file(&p, 2048)).filter(|p| p.w > 0 && p.h > 0).unwrap_or(crate::paint::Pic { w: 1, h: 1, px: vec![c[2], c[1], c[0], 255] });
        let (w, h) = ((all.right - all.left) as usize, (all.bottom - all.top) as usize);
        let mut px = vec![0u8; w * h * 4];
        for m in mons {
            let (mw, mh) = ((m.right - m.left) as f32, (m.bottom - m.top) as f32);
            let k = (mw / p.w as f32).max(mh / p.h as f32); // заполняют экран, лишнее обрезано поровну
            let (ox, oy) = ((p.w as f32 * k - mw) / 2.0, (p.h as f32 * k - mh) / 2.0);
            for y in 0..mh as usize {
                let sy = (((y as f32 + oy) / k) as usize).min(p.h as usize - 1) * p.w as usize;
                let at = ((y + (m.top - all.top) as usize) * w + (m.left - all.left) as usize) * 4;
                for x in 0..mw as usize {
                    let s = (sy + (((x as f32 + ox) / k) as usize).min(p.w as usize - 1)) * 4;
                    px[at + x * 4..at + x * 4 + 4].copy_from_slice(&[p.px[s], p.px[s + 1], p.px[s + 2], 255]);
                }
            }
        }
        self.stand = (all.left, all.top);
        unsafe { let t = self.upload(&crate::paint::Pic { w: w as u32, h: h as u32, px })?; self.shrink_tex(&t, mons, self.stand)?; self.blur(mons, self.stand, sigma); }
        Ok(())
    }
    fn live(&mut self, mons: &[RECT], sigma: f32, again: bool) -> bool {
        if self.framed { return self.desktop_slow(mons, sigma, again); }
        // рамка всё-таки нарисовалась? Смотрим на край экрана несколько раз после запуска
        if let (n, Some(t)) = self.looks { if Instant::now() >= t && self.cap.is_some() {
            self.looks = (n + 1, (n < 4).then(|| Instant::now() + Duration::from_secs([2, 5, 15, 60][n as usize % 4])));
            if bordered(mons) {
                crate::log::line("стол: Windows рисует жёлтую рамку захвата — снимаю запасным способом");
                (self.framed, self.cap) = (true, None);
                return self.desktop_slow(mons, sigma, again);
            }
        } }
        unsafe {
            if let Some(c) = &self.cap {
                let mut r = RECT::default();
                let ok = GetWindowRect(c.hwnd, &mut r).is_ok(); // проводник перезапустили или сменился экран
                if !ok || self.moved(c.hwnd) || (r.left, r.top) != c.origin || (r.right - r.left, r.bottom - r.top) != c.size { self.cap = None; }
            }
            if self.cap.is_none() {
                if self.tried.is_some_and(|t| t.elapsed().as_secs() < 2) { return false; }
                self.tried = Some(std::time::Instant::now());
                if let Err(e) = self.start_capture() {
                    crate::log::line(&format!("стол: захват не начался: {e}"));
                    self.fails += 1;
                    // Windows 10 окно стола захватывать может и не дать — сразу запасной способ; на 11 это бывает, пока перезапускается Проводник
                    if self.fails >= 3 || crate::sys::build() < 22000 { crate::log::line("стол: снимаю запасным способом"); self.framed = true; return self.desktop_slow(mons, sigma, again); }
                    return false;
                }
                self.fails = 0;
            }
            let Some(cap) = self.cap.as_ref() else { return false }; // рамку не убрать: дальше запасным способом
            let (o, mut last) = (cap.origin, None);
            while let Ok(f) = cap.pool.TryGetNextFrame() {
                if let Some(old) = last.replace(f) { let _ = Direct3D11CaptureFrame::Close(&old); }
            }
            let fresh = last.is_some();
            if let Some(f) = last {
                if let Err(e) = self.shrink(&f, mons, o) { crate::log::line(&format!("кадр стола: {e}")); }
                let _ = f.Close();
                self.frames += 1;
            }
            if (fresh || again) && self.raw.is_some() { self.blur(mons, o, sigma); return true; }
            false
        }
    }
    /// Обои теперь в другом окне (включили или выключили живые)? Смотрим раз в секунду.
    fn moved(&self, h: HWND) -> bool {
        if self.looked.get().elapsed().as_millis() < 1000 { return false; }
        self.looked.set(Instant::now());
        crate::win::backdrop().is_some_and(|b| b != h)
    }
    fn desktop_slow(&mut self, mons: &[RECT], sigma: f32, again: bool) -> bool {
        if let Some(c) = &self.slow {
            let r = crate::win::rect(HWND(c.hwnd as *mut _));
            if ((r.left, r.top), (r.right - r.left, r.bottom - r.top)) != (c.origin, c.size) && c.at.elapsed().as_secs() >= 2 || self.moved(HWND(c.hwnd as *mut _)) { self.slow = None; }
        }
        if self.slow.is_none() { self.slow = Slow::new(); }
        let Some(c) = &self.slow else { return false };
        *c.asked.lock().unwrap() = Instant::now();
        let (o, pic) = (c.origin, c.got.lock().unwrap().take());
        let fresh = pic.is_some();
        unsafe {
            if let Some(p) = pic {
                let r = self.upload(&p).and_then(|t| self.shrink_tex(&t, mons, o));
                if let Err(e) = r { crate::log::line(&format!("кадр стола: {e}")); }
                self.frames += 1;
            }
            if (fresh || again) && self.raw.is_some() { self.blur(mons, o, sigma); return true; }
        }
        false
    }
    unsafe fn upload(&self, p: &crate::paint::Pic) -> Result<ID3D11Texture2D> {
        let d = D3D11_TEXTURE2D_DESC { Width: p.w, Height: p.h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_IMMUTABLE, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default() };
        let mut t = None;
        self.dev.CreateTexture2D(&d, Some(&D3D11_SUBRESOURCE_DATA { pSysMem: p.px.as_ptr() as _, SysMemPitch: p.w * 4, SysMemSlicePitch: 0 }), Some(&mut t))?;
        t.ok_or_else(|| Error::from(E_FAIL))
    }
    unsafe fn shrink(&mut self, f: &Direct3D11CaptureFrame, mons: &[RECT], o: (i32, i32)) -> Result<()> {
        let t: ID3D11Texture2D = f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
        self.shrink_tex(&t, mons, o)
    }
    /// Кадр «рабочего стола» из памяти (BGRA) — для съёмки роликов.
    #[cfg(feature = "film")]
    pub fn feed(&mut self, px: &[u8], w: u32, h: u32, sigma: f32) -> Result<()> {
        unsafe {
            let d = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_IMMUTABLE, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default() };
            let mut t = None;
            self.dev.CreateTexture2D(&d, Some(&D3D11_SUBRESOURCE_DATA { pSysMem: px.as_ptr() as _, SysMemPitch: w * 4, SysMemSlicePitch: 0 }), Some(&mut t))?;
            let m = [RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }];
            self.shrink_tex(&t.unwrap(), &m, (0, 0))?;
            self.blur(&m, (0, 0), sigma);
        }
        Ok(())
    }
    unsafe fn shrink_tex(&mut self, t: &ID3D11Texture2D, mons: &[RECT], o: (i32, i32)) -> Result<()> {
        let mut d = D3D11_TEXTURE2D_DESC::default();
        t.GetDesc(&mut d);
        let (w, h) = (d.Width.div_ceil(SMALL), d.Height.div_ceil(SMALL));
        if self.raw.as_ref().is_none_or(|r| (r.w, r.h) != (w, h)) {
            self.raw = Some(self.tex(w, h)?);
            self.small = Some([self.tex(w, h)?, self.tex(w, h)?]);
        }
        if self.keep {
            let f = self.tex(d.Width, d.Height)?;
            self.ctx.CopyResource(&f.tex, t);
            self.full = Some(f);
        }
        let mut srv = None;
        self.dev.CreateShaderResourceView(t, None, Some(&mut srv))?;
        let srv = srv.unwrap();
        for m in mons {
            let p = Params { desk: [0.0, 0.0, 1.0 / d.Width as f32, 1.0 / d.Height as f32], mon: mon(m, o), ..Default::default() };
            self.pass_mon(&self.down, &p, &self.raw.as_ref().unwrap().rtv, &srv);
        }
        Ok(())
    }
    /// Проход по части картинки, занятой монитором.
    unsafe fn pass_mon(&self, ps: &ID3D11PixelShader, p: &Params, rtv: &ID3D11RenderTargetView, srv: &ID3D11ShaderResourceView) {
        let k = SMALL as f32;
        let r = RECT { left: (p.mon[0] / k).floor() as i32, top: (p.mon[1] / k).floor() as i32, right: (p.mon[2] / k).ceil() as i32, bottom: (p.mon[3] / k).ceil() as i32 };
        // SV_Position считается от начала текстуры, поэтому сдвиг вида шейдеру не мешает
        self.pass(ps, p, rtv, [srv, srv], (r.left.max(0) as u32, r.top.max(0) as u32, (r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32));
    }
    unsafe fn blur(&self, mons: &[RECT], o: (i32, i32), sigma: f32) {
        let (raw, s) = (self.raw.as_ref().unwrap(), self.small.as_ref().unwrap());
        for m in mons {
            let mut p = Params { desk: self.desk(), mon: mon(m, o), opt: [0.0, 0.0, 0.0, sigma], ..Default::default() };
            self.pass_mon(&self.blur, &p, &s[1].rtv, &raw.srv);
            p.mouse[3] = 1.0;
            self.pass_mon(&self.blur, &p, &s[0].rtv, &s[1].srv);
        }
    }
    fn desk(&self) -> [f32; 4] {
        let r = self.raw.as_ref().unwrap();
        [0.0, 0.0, 1.0 / (r.w * SMALL) as f32, 1.0 / (r.h * SMALL) as f32]
    }

    // ---------- окно виджета ----------

    /// Текстура как картинка Direct2D: target — рисовать в неё, иначе — рисовать её.
    pub fn bitmap(&self, t: &Tex, target: bool) -> Result<ID2D1Bitmap1> {
        let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0, dpiY: 96.0, bitmapOptions: if target { D2D1_BITMAP_OPTIONS_TARGET } else { D2D1_BITMAP_OPTIONS_NONE }, colorContext: std::mem::ManuallyDrop::new(None) };
        unsafe { self.d2.CreateBitmapFromDxgiSurface(&t.tex.cast::<IDXGISurface>()?, Some(&props)) }
    }
    /// Новый размер без пересоздания окна.
    pub fn resize(&self, s: &mut Surface, w: u32, h: u32) -> Result<()> {
        unsafe {
            let content = self.tex(w, h)?;
            s.bmp = self.bitmap(&content, true)?;
            s.content = content;
            s.flat = None;
            if let Some(swap) = &s.swap {
                s.rtv = None;
                self.ctx.ClearState();
                self.ctx.Flush();
                let r = swap.ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0));
                self.ctx.PSSetSamplers(0, Some(&[Some(self.sam.clone())]));
                r?;
                let mut n = None;
                self.dev.CreateRenderTargetView(&swap.GetBuffer::<ID3D11Texture2D>(0)?, None, Some(&mut n))?;
                s.rtv = n;
            }
            Ok(())
        }
    }
    pub fn start(&self, d: &ID2D1DeviceContext, s: &Surface) { unsafe { d.SetTarget(&s.bmp); d.BeginDraw(); d.Clear(Some(&D2D1_COLOR_F::default())); } }
    /// Дорисовать и показать как есть, без стекла.
    pub fn finish(&self, d: &ID2D1DeviceContext, s: &Surface) -> Result<()> {
        unsafe {
            let r = d.EndDraw(None, None);
            d.SetTarget(None);
            r?;
            if let Some(swap) = &s.swap { self.ctx.CopyResource(&swap.GetBuffer::<ID3D11Texture2D>(0)?, &s.content.tex); swap.Present(0, DXGI_PRESENT(0)).ok()?; }
            Ok(())
        }
    }

    /// hwnd = None — без окна (снимок в файл).
    pub fn surface(&self, hwnd: Option<HWND>, w: u32, h: u32) -> Result<Surface> {
        unsafe {
            let content = self.tex(w, h)?;
            let bmp = self.bitmap(&content, true)?;
            let mut s = Surface { swap: None, rtv: None, content, bmp, _tree: None, flat: None };
            if let Some(hwnd) = hwnd {
                let d = DXGI_SWAP_CHAIN_DESC1 { Width: w, Height: h, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED, ..Default::default() };
                let swap = self.dxgi.CreateSwapChainForComposition(&self.dev, &d, None)?;
                let mut r = None;
                self.dev.CreateRenderTargetView(&swap.GetBuffer::<ID3D11Texture2D>(0)?, None, Some(&mut r))?;
                let (t, v) = (self.dcomp.CreateTargetForHwnd(hwnd, true)?, self.dcomp.CreateVisual()?);
                v.SetContent(&swap)?;
                t.SetRoot(&v)?;
                self.dcomp.Commit()?;
                s.swap = Some(swap); s.rtv = r; s._tree = Some((t, v));
            }
            Ok(s)
        }
    }

    /// Показать окно гнутым по сетке: glass — сначала обновить ровную картинку.
    pub fn present_warped(&self, s: &mut Surface, p: &mut Params, m: &RECT, mesh: &[[f32; 2]], glass: bool) -> Result<()> {
        let fresh = s.flat.is_none();
        let n = crate::jelly::GRID as u32;
        unsafe {
            if fresh {
                let d = D3D11_TEXTURE2D_DESC { Width: n, Height: n, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_R32G32_FLOAT, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default() };
                let (mut t, mut v) = (None, None);
                self.dev.CreateTexture2D(&d, None, Some(&mut t))?;
                let t = t.unwrap();
                self.dev.CreateShaderResourceView(&t, None, Some(&mut v))?;
                s.flat = Some((self.tex(s.content.w, s.content.h)?, t, v.unwrap()));
            }
            let f = s.flat.as_ref().unwrap();
            if fresh || glass { self.render_to(s, p, m, &f.0); }
            let (Some(rtv), Some(swap)) = (&s.rtv, &s.swap) else { return Ok(()) };
            self.ctx.UpdateSubresource(&f.1, 0, None, mesh.as_ptr() as _, n * 8, 0);
            let q = Params { win: [0.0, 0.0, 1.0 / f.0.w as f32, 1.0 / f.0.h as f32], ..Default::default() };
            self.pass(&self.warp, &q, rtv, [&f.0.srv, &f.2], (0, 0, f.0.w, f.0.h));
            swap.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
    /// Исказить готовое окно целиком — делает сама Windows, без перерисовки.
    pub fn bend(&self, s: &Surface, m: crate::jelly::M) -> Result<()> {
        if let Some((_, v)) = &s._tree { unsafe { v.SetTransform2(&windows::Foundation::Numerics::Matrix3x2 { M11: m.a, M12: m.b, M21: m.c, M22: m.d, M31: m.e, M32: m.f })?; self.dcomp.Commit()?; } }
        Ok(())
    }
    /// Показывать картинку окна увеличенной в k раз.
    pub fn stretch(&self, s: &Surface, k: f32) -> Result<()> {
        if let Some((_, v)) = &s._tree { unsafe { v.SetTransform2(&windows::Foundation::Numerics::Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: 0.0, M32: 0.0 })?; self.dcomp.Commit()?; } }
        Ok(())
    }
    /// Перерисовать подписи виджета (только когда они поменялись).
    pub fn draw(&self, s: &Surface, f: impl FnOnce(&ID2D1DeviceContext)) -> Result<()> {
        unsafe {
            self.d2.SetTarget(&s.bmp);
            self.d2.BeginDraw();
            self.d2.Clear(Some(&D2D1_COLOR_F::default()));
            f(&self.d2);
            let r = self.d2.EndDraw(None, None);
            self.d2.SetTarget(None);
            r
        }
    }

    pub fn present(&self, s: &Surface, p: &mut Params, m: &RECT) -> Result<()> {
        let (Some(small), Some(rtv), Some(swap)) = (&self.small, &s.rtv, &s.swap) else { return Ok(()) };
        p.desk = self.desk();
        p.mon = mon(m, self.origin());
        unsafe {
            self.pass(&self.glass, p, rtv, [&small[0].srv, &s.content.srv], (0, 0, s.content.w, s.content.h));
            swap.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
    /// То же, но в память: BGRA с прозрачностью (для проверки без окон на экране).
    pub fn render_to(&self, s: &Surface, p: &mut Params, m: &RECT, t: &Tex) {
        let Some(small) = &self.small else { return };
        p.desk = self.desk();
        p.mon = mon(m, self.origin());
        unsafe { self.pass(&self.glass, p, &t.rtv, [&small[0].srv, &s.content.srv], (0, 0, t.w, t.h)) }
    }
    pub fn read(&self, t: &Tex) -> Result<Vec<u8>> {
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            t.tex.GetDesc(&mut d);
            d.Usage = D3D11_USAGE_STAGING; d.BindFlags = 0; d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut st = None;
            self.dev.CreateTexture2D(&d, None, Some(&mut st))?;
            let st = st.unwrap();
            self.ctx.CopyResource(&st, &t.tex);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&st, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let mut out = Vec::with_capacity((t.w * t.h * 4) as usize);
            for y in 0..t.h as usize {
                out.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), t.w as usize * 4));
            }
            self.ctx.Unmap(&st, 0);
            Ok(out)
        }
    }
    /// Снять яркость под виджетом (координаты снимка стола) — ответ придёт к следующему кадру, видеокарту не ждём.
    pub fn probe(&self, r: RECT, old: Option<Probe>) -> Option<Probe> {
        let s = &self.small.as_ref()?[0];
        let k = SMALL as i32;
        let (x0, y0, x1, y1) = ((r.left / k).max(0) as u32, (r.top / k).max(0) as u32, ((r.right / k) as u32).min(s.w), ((r.bottom / k) as u32).min(s.h));
        if r.right <= 0 || r.bottom <= 0 || x1 <= x0 || y1 <= y0 { return None; }
        let (w, h) = (x1 - x0, y1 - y0);
        unsafe {
            let tex = match old { Some(o) if (o.w, o.h) == (w, h) => o.tex, _ => {
                let d = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..Default::default() };
                let mut t = None;
                self.dev.CreateTexture2D(&d, None, Some(&mut t)).ok()?;
                t?
            } };
            self.ctx.CopySubresourceRegion(&tex, 0, 0, 0, 0, &s.tex, 0, Some(&D3D11_BOX { left: x0, top: y0, front: 0, right: x1, bottom: y1, back: 1 }));
            Some(Probe { tex, w, h, at: std::time::Instant::now(), done: false })
        }
    }
    /// Забыть захват стола — следующий кадр начнёт заново.
    pub fn recapture(&mut self) { self.cap = None; self.tried = None; }
    /// Есть ли картинка стола, на которой рисуется стекло.
    pub fn has_desk(&self) -> bool { self.small.is_some() }
    /// Откуда она — для журнала.
    pub fn about_desk(&self) -> String {
        let how = if self.framed { "запасной снимок" } else if self.cap.is_some() { "захват Windows" } else { "захват не идёт" };
        format!("{how}, {}", if self.frames > 0 { "кадры есть" } else if self.raw.is_some() { "кадров нет, стоит файл обоев" } else { "картинки НЕТ" })
    }
    /// На какой видеокарте рисуем — для журнала.
    pub fn about(&self) -> String {
        unsafe {
            let level = self.dev.GetFeatureLevel().0;
            let Ok(a) = self.dev.cast::<IDXGIDevice>().and_then(|d| d.GetAdapter()) else { return format!("уровень {level:#x}") };
            let name = a.GetDesc().map(|d| String::from_utf16_lossy(&d.Description).trim_end_matches('\0').to_string()).unwrap_or_default();
            let v = a.CheckInterfaceSupport(&IDXGIDevice::IID).unwrap_or(0) as u64;
            format!("{name}, драйвер {}.{}.{}.{}, уровень {level:#x}", v >> 48, v >> 32 & 0xffff, v >> 16 & 0xffff, v & 0xffff)
        }
    }
    pub fn flush(&self) { unsafe { self.ctx.Flush() } }
    pub fn lost(&self) -> bool { unsafe { self.dev.GetDeviceRemovedReason().is_err() } }
}
/// Нарисованный фон для превью: своё «окно в мир» вместо снимка стола.
pub struct Scene { small: [Tex; 2], raw: Tex, pub bmp: ID2D1Bitmap1 }
impl Gpu {
    /// Фон w×h точек; f даёт цвет по месту (0..1, 0..1). Считается в SMALL раз мельче — он и так размытый.
    pub fn scene(&self, w: u32, h: u32, sigma: f32, f: impl Fn(f32, f32) -> [f32; 3]) -> Result<Scene> {
        let (sw, sh) = (w.div_ceil(SMALL), h.div_ceil(SMALL));
        let mut px = Vec::with_capacity((sw * sh * 4) as usize);
        for y in 0..sh { for x in 0..sw { let c = f((x as f32 + 0.5) / sw as f32, (y as f32 + 0.5) / sh as f32); px.extend([2, 1, 0].map(|i| (c[i] * 255.0 + 0.5).clamp(0.0, 255.0) as u8)); px.push(255); } }
        let s = Scene { raw: self.tex(sw, sh)?, small: [self.tex(sw, sh)?, self.tex(sw, sh)?], bmp: self.bitmap(&self.tex(1, 1)?, false)? };
        unsafe {
            self.ctx.UpdateSubresource(&s.raw.tex, 0, None, px.as_ptr() as _, sw * 4, 0);
            let mut p = Params { desk: Self::unit(sw, sh), mon: [0.0, 0.0, (sw * SMALL) as f32, (sh * SMALL) as f32], opt: [0.0, 0.0, 0.0, sigma], ..Default::default() };
            self.pass_mon(&self.blur, &p, &s.small[1].rtv, &s.raw.srv);
            p.mouse[3] = 1.0;
            self.pass_mon(&self.blur, &p, &s.small[0].rtv, &s.small[1].srv);
        }
        Ok(Scene { bmp: self.bitmap(&s.raw, false)?, ..s })
    }
    fn unit(w: u32, h: u32) -> [f32; 4] { [0.0, 0.0, 1.0 / (w * SMALL) as f32, 1.0 / (h * SMALL) as f32] }
    /// Стекло над нарисованным фоном — в картинку.
    pub fn glass_on(&self, c: &Scene, s: &Surface, p: &mut Params, t: &Tex) {
        p.desk = Self::unit(c.raw.w, c.raw.h);
        p.mon = [0.0, 0.0, (c.raw.w * SMALL) as f32, (c.raw.h * SMALL) as f32];
        unsafe { self.pass(&self.glass, p, &t.rtv, [&c.small[0].srv, &s.content.srv], (0, 0, t.w, t.h)) }
    }
}
pub struct Probe { tex: ID3D11Texture2D, w: u32, h: u32, pub at: std::time::Instant, pub done: bool }
impl Probe {
    /// Точки под виджетом (RGB 0..1, каждая вторая) — один раз, когда готовы.
    pub fn read(&mut self, g: &Gpu) -> Option<Vec<[f32; 3]>> {
        if self.done { return None; }
        unsafe {
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            g.ctx.Map(&self.tex, 0, D3D11_MAP_READ, D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32, Some(&mut m)).ok()?;
            let mut v = vec![];
            for y in (0..self.h as usize).step_by(2) { for x in (0..self.w as usize).step_by(2) {
                let p = (m.pData as *const u8).add(y * m.RowPitch as usize + x * 4);
                v.push([*p.add(2) as f32 / 255.0, *p.add(1) as f32 / 255.0, *p as f32 / 255.0]);
            } }
            g.ctx.Unmap(&self.tex, 0);
            self.done = true;
            Some(v)
        }
    }
}
fn mon(m: &RECT, o: (i32, i32)) -> [f32; 4] {
    [(m.left - o.0) as f32, (m.top - o.1) as f32, (m.right - o.0) as f32, (m.bottom - o.1) as f32]
}
#[cfg(test)]
mod border_test {
    use super::*;
    /// Стол не снимается никак (так бывает на Windows 10): виджеты всё равно получают фон, а не остаются невидимыми.
    #[test]
    fn blind_desktop() {
        unsafe { let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED); }
        std::env::set_var("LIQUID_BLIND", "1");
        let mut g = Gpu::new().unwrap();
        let mons = [RECT { left: -400, top: 0, right: 0, bottom: 300 }, RECT { left: 0, top: 0, right: 800, bottom: 600 }];
        let (t, mut n) = (Instant::now(), 0);
        while t.elapsed().as_millis() < 1500 { if g.desktop(&mons, 8.0, false) { n += 1; } std::thread::sleep(Duration::from_millis(20)); }
        std::env::remove_var("LIQUID_BLIND");
        assert_eq!(n, 1);
        assert!(g.small.is_some() && g.fails == 1);
        assert_eq!(g.origin(), (-400, 0));
    }
    #[test]
    fn sees_yellow() {
        let row = |c: [u8; 4]| c.repeat(200);
        assert!(yellow(&row([0, 185, 255, 255])) && yellow(&row([20, 170, 240, 255])));
        for c in [[30, 20, 230, 255], [255, 255, 255, 255], [0, 0, 0, 255], [60, 200, 90, 255], [200, 120, 40, 255]] { assert!(!yellow(&row(c)), "{c:?}"); }
    }
    /// Живьём, руками: запасной снимок сам засыпает, когда кадры не просят, и просыпается обратно.
    #[test]
    #[ignore]
    fn sleeps() {
        let c = Slow::new().unwrap();
        let mut n = [0; 3];
        for (i, n) in n.iter_mut().enumerate() {
            let t = Instant::now();
            while t.elapsed().as_millis() < 4500 {
                if i != 1 { *c.asked.lock().unwrap() = Instant::now(); }
                // во второй части первые секунды он ещё досыпает
                if c.got.lock().unwrap().take().is_some() && (i != 1 || t.elapsed().as_millis() > 2600) { *n += 1; }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        println!("кадров: просят {}, не просят {}, снова просят {}", n[0], n[1], n[2]);
        assert!(n[0] > 0 && n[1] == 0);
    }
    /// Живьём, руками: LIQUID_BORDER=1 — рамка на пару секунд, должна уйти сама; LIQUID_SLOW=1 — сразу запасной способ.
    #[test]
    #[ignore]
    fn live() {
        use windows::Win32::{System::Threading::*, UI::HiDpi::*};
        unsafe { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED); }
        let cpu = || { let (mut a, mut b, mut k, mut u) = Default::default(); unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u).unwrap() }; let f = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7; f(k) + f(u) };
        let mut g = Gpu::new().unwrap();
        let mons: Vec<RECT> = crate::win::monitors().iter().map(|m| { let r = m.all; RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom } }).collect();
        let t = Instant::now();
        let (mut c, mut f, mut s) = (cpu(), 0, 0);
        while t.elapsed().as_secs_f32() < 9.0 {
            g.desktop(&mons, 12.0, false);
            std::thread::sleep(Duration::from_millis(33));
            if t.elapsed().as_secs() / 3 > s { s = t.elapsed().as_secs() / 3; println!("{} c: рамка видна {}, запасной {}, кадров/с {:.1}, процессор {:.0}% ядра", s * 3, bordered(&mons), g.framed, (g.frames - f) as f32 / 3.0, (cpu() - c) / 3.0 * 100.0); c = cpu(); f = g.frames; }
        }
    }
}
