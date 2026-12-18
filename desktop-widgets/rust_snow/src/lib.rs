//! Падающий снег на рабочем столе (Liquid Desktop, 10.12.2026).
//!
//! Первая версия (Qt, прозрачное окно на весь монитор) каждый кадр копировала 8 МБ картинки через
//! UpdateLayeredWindow: виджеты +90% ядра, DWM ~90%. Здесь кадр рисует видеокарта: Direct2D в цепочку
//! буферов DirectComposition, окно без собственной картинки (WS_EX_NOREDIRECTIONBITMAP), клики проходят
//! насквозь (WS_EX_LAYERED | WS_EX_TRANSPARENT). Процессор считает только ~150 точек.
//!
//! Python: start(x, y, w, h, count, fps, scale) -> hwnd; set_running(bool); set_rect(x, y, w, h); stop().
//! Где окно стоит в стопке, показывать ли его и прятать ли от снимков — решает Python (snow.py) по hwnd.

use pyo3::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::core::{w, Interface, Result as WinResult};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

static RUNNING: AtomicBool = AtomicBool::new(false);
static QUIT: AtomicBool = AtomicBool::new(false);
static ALIVE: AtomicBool = AtomicBool::new(false);
static HWND_V: AtomicIsize = AtomicIsize::new(0);
static RX: AtomicI32 = AtomicI32::new(0);
static RY: AtomicI32 = AtomicI32::new(0);
static RW: AtomicI32 = AtomicI32::new(0);
static RH: AtomicI32 = AtomicI32::new(0);
static RECT_GEN: AtomicU32 = AtomicU32::new(0);
// где окно снега на экране (физ. пиксели): комки приходят в координатах экрана
static OX: AtomicI32 = AtomicI32::new(0);
static OY: AtomicI32 = AtomicI32::new(0);
// комки снега с виджета, который тащат: (x, y, ширина полосы, сколько, скорость виджета по x, по y) — экран
static BURSTS: std::sync::Mutex<Vec<[f32; 6]>> = std::sync::Mutex::new(Vec::new());

#[derive(Clone, Copy)]
struct Chunk {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    r: f32,
    life: f32,
    full: f32,
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 40) as f32) / ((1u64 << 24) as f32)
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
}

#[derive(Clone, Copy)]
struct Flake {
    x: f32,
    y: f32,
    r: f32,
    v: f32,
    sway: f32,
    freq: f32,
    ph: f32,
    alpha: f32,
    near: bool,
}

fn make_flake(rng: &mut Rng, w: f32, h: f32, s: f32, anywhere: bool) -> Flake {
    // три слоя: дальние мелкие и медленные, средние, ближние крупные (с мягким ореолом)
    let layer = rng.next();
    let (r, v, a, near) = if layer < 0.55 {
        (rng.range(0.9, 1.6), rng.range(28.0, 48.0), rng.range(0.45, 0.65), false)
    } else if layer < 0.88 {
        (rng.range(1.6, 2.4), rng.range(50.0, 75.0), rng.range(0.65, 0.85), false)
    } else {
        (rng.range(2.6, 3.8), rng.range(80.0, 115.0), rng.range(0.8, 0.95), true)
    };
    Flake {
        x: rng.range(0.0, w),
        y: if anywhere { rng.range(-h, h) } else { rng.range(-40.0, -6.0) * s },
        r: r * s,
        v: v * s,
        sway: rng.range(6.0, 22.0) * s,
        freq: rng.range(0.4, 1.1),
        ph: rng.range(0.0, 6.283),
        alpha: a,
        near,
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCHITTEST {
        return LRESULT(HTTRANSPARENT as isize);
    }
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

struct Gpu {
    swap: IDXGISwapChain1,
    ctx: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    _dcomp: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
}

const DOWN: f32 = 2.0; // снег рисуется в половинном разрешении и растягивается: DWM читает вчетверо меньше

unsafe fn gpu(hwnd: HWND, w: u32, h: u32) -> WinResult<Gpu> {
    let (w, h) = (((w as f32) / DOWN).ceil() as u32, ((h as f32) / DOWN).ceil() as u32);
    let mut dev: Option<ID3D11Device> = None;
    D3D11CreateDevice(
        None,
        D3D_DRIVER_TYPE_HARDWARE,
        None,
        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        None,
        D3D11_SDK_VERSION,
        Some(&mut dev),
        None,
        None,
    )?;
    let dev = dev.unwrap();
    let dxgi_dev: IDXGIDevice = dev.cast()?;
    let factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: w.max(1),
        Height: h.max(1),
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        ..Default::default()
    };
    let swap = factory.CreateSwapChainForComposition(&dev, &desc, None)?;
    let d2f: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
    let d2dev = d2f.CreateDevice(&dxgi_dev)?;
    let ctx = d2dev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
    ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    let brush = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
    let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi_dev)?;
    let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
    let visual = dcomp.CreateVisual()?;
    visual.SetContent(&swap)?;
    visual.SetTransform2(&windows::Foundation::Numerics::Matrix3x2 { M11: DOWN, M12: 0.0, M21: 0.0, M22: DOWN, M31: 0.0, M32: 0.0 })?;
    target.SetRoot(&visual)?;
    dcomp.Commit()?;
    Ok(Gpu { swap, ctx, brush, _dcomp: dcomp, _target: target, _visual: visual })
}

unsafe fn draw(g: &Gpu, flakes: &[Flake], chunks: &[Chunk], t: f32, clear_only: bool) -> WinResult<()> {
    let surf: IDXGISurface = g.swap.GetBuffer(0)?;
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        colorContext: std::mem::ManuallyDrop::new(None),
    };
    let bmp = g.ctx.CreateBitmapFromDxgiSurface(&surf, Some(&props))?;
    g.ctx.SetTarget(&bmp);
    g.ctx.BeginDraw();
    g.ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
    g.ctx.SetTransform(&windows::Foundation::Numerics::Matrix3x2 { M11: 1.0 / DOWN, M12: 0.0, M21: 0.0, M22: 1.0 / DOWN, M31: 0.0, M32: 0.0 });
    if !clear_only {
        for f in flakes {
            let x = f.x + f.sway * (t * f.freq + f.ph).sin();
            let p = D2D_POINT_2F { x, y: f.y };
            if f.near {
                g.brush.SetOpacity(f.alpha * 0.16);
                g.ctx.FillEllipse(&D2D1_ELLIPSE { point: p, radiusX: f.r * 2.2, radiusY: f.r * 2.2 }, &g.brush);
            }
            g.brush.SetOpacity(f.alpha);
            g.ctx.FillEllipse(&D2D1_ELLIPSE { point: p, radiusX: f.r, radiusY: f.r }, &g.brush);
        }
        for c in chunks {
            g.brush.SetOpacity(0.95 * (c.life / c.full).clamp(0.0, 1.0).min(1.0).sqrt());
            g.ctx.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: c.x, y: c.y }, radiusX: c.r, radiusY: c.r * 0.9 }, &g.brush);
        }
    }
    let res = g.ctx.EndDraw(None, None);
    g.ctx.SetTarget(None);
    res?;
    g.swap.Present(1, DXGI_PRESENT(0)).ok()
}

fn pump() -> bool {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == WM_QUIT {
                return false;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    true
}

fn run(x: i32, y: i32, w: i32, h: i32, count: u32, fps: u32, scale: f32, tx: mpsc::Sender<isize>) -> WinResult<()> {
    unsafe {
        let hinst = GetModuleHandleW(None)?;
        let cls = w!("LiquidDesktopSnow");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst.into(), lpszClassName: cls, ..Default::default() };
        RegisterClassW(&wc);
        let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(ex, cls, w!("Liquid Desktop snow"), WS_POPUP, x, y, w, h, None, None, hinst, None)?;
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        // не попадать в снимки экрана: стекло виджетов снимает то, что под ним, — иначе пересчитывалось бы каждый кадр
        let _ = SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(0x11));
        HWND_V.store(hwnd.0 as isize, Ordering::SeqCst);
        let _ = tx.send(hwnd.0 as isize);
        let (mut cw, mut ch) = (w, h);
        let mut g = gpu(hwnd, cw as u32, ch as u32)?;
        let mut rng = Rng(0x9E3779B97F4A7C15 ^ (Instant::now().elapsed().as_nanos() as u64 | 1));
        let n = count as usize;
        let mut flakes: Vec<Flake> = (0..n).map(|_| make_flake(&mut rng, cw as f32, ch as f32, scale, true)).collect();
        let mut chunks: Vec<Chunk> = Vec::new();
        OX.store(x, Ordering::SeqCst);
        OY.store(y, Ordering::SeqCst);
        let frame = Duration::from_secs_f32(1.0 / fps.clamp(10, 60) as f32);
        let t0 = Instant::now();
        let mut last = Instant::now();
        let mut cleared = false;
        let mut seen_gen = RECT_GEN.load(Ordering::SeqCst);
        while !QUIT.load(Ordering::SeqCst) {
            if !pump() {
                break;
            }
            let gen = RECT_GEN.load(Ordering::SeqCst);
            if gen != seen_gen {
                seen_gen = gen;
                let (nx, ny, nw, nh) = (RX.load(Ordering::SeqCst), RY.load(Ordering::SeqCst), RW.load(Ordering::SeqCst), RH.load(Ordering::SeqCst));
                let _ = SetWindowPos(hwnd, None, nx, ny, nw, nh, SWP_NOZORDER | SWP_NOACTIVATE);
                OX.store(nx, Ordering::SeqCst);
                OY.store(ny, Ordering::SeqCst);
                if (nw, nh) != (cw, ch) {
                    cw = nw;
                    ch = nh;
                    drop(g);
                    g = gpu(hwnd, cw as u32, ch as u32)?;
                    flakes = (0..n).map(|_| make_flake(&mut rng, cw as f32, ch as f32, scale, true)).collect();
                }
            }
            if !RUNNING.load(Ordering::SeqCst) {
                BURSTS.lock().unwrap().clear();
                chunks.clear();
                if !cleared {
                    let _ = draw(&g, &flakes, &[], 0.0, true);
                    cleared = true;
                }
                std::thread::sleep(Duration::from_millis(100));
                last = Instant::now();
                continue;
            }
            cleared = false;
            let now = Instant::now();
            let dt = (now - last).as_secs_f32().min(0.1);
            last = now;
            let t = (now - t0).as_secs_f32();
            // ветер: медленные порывы вбок
            let wind = (10.0 + 14.0 * (t * 0.13).sin() + 6.0 * (t * 0.47).sin()) * scale;
            for f in flakes.iter_mut() {
                f.y += f.v * dt;
                f.x += wind * dt * (f.v / (60.0 * scale));
                if f.y > ch as f32 + 10.0 * scale || f.x < -40.0 * scale || f.x > cw as f32 + 40.0 * scale {
                    *f = make_flake(&mut rng, cw as f32, ch as f32, scale, false);
                    if f.x > cw as f32 * 0.85 {
                        f.x -= cw as f32 * 0.3; // ветер уносит вправо — подкидываем левее
                    }
                }
            }
            // комки с виджета: родятся вдоль верхнего края, отлетают чуть по ходу движения, падают и тают
            let (ox, oy) = (OX.load(Ordering::SeqCst) as f32, OY.load(Ordering::SeqCst) as f32);
            for b in BURSTS.lock().unwrap().drain(..) {
                for _ in 0..(b[3] as usize).min(40) {
                    let life = rng.range(0.9, 1.6);
                    chunks.push(Chunk {
                        x: b[0] - ox + rng.range(0.0, b[2]),
                        y: b[1] - oy + rng.range(-4.0, 3.0) * scale,
                        vx: b[4] * rng.range(0.15, 0.45) + rng.range(-45.0, 45.0) * scale,
                        vy: b[5] * rng.range(0.1, 0.3) + rng.range(-110.0, 10.0) * scale,
                        r: rng.range(1.3, 3.4) * scale,
                        life,
                        full: life,
                    });
                }
            }
            if chunks.len() > 900 {
                let extra = chunks.len() - 900;
                chunks.drain(..extra);
            }
            for c in chunks.iter_mut() {
                c.vy += 950.0 * scale * dt;
                c.vx *= 1.0 - 1.5 * dt;
                c.x += c.vx * dt;
                c.y += c.vy * dt;
                c.life -= dt;
            }
            chunks.retain(|c| c.life > 0.0 && c.y < ch as f32 + 20.0);
            if let Err(e) = draw(&g, &flakes, &chunks, t, false) {
                // видеокарту сбросили (драйвер, сон) — пересоздать
                if e.code() == DXGI_ERROR_DEVICE_REMOVED || e.code() == DXGI_ERROR_DEVICE_RESET {
                    drop(g);
                    g = gpu(hwnd, cw as u32, ch as u32)?;
                } else {
                    return Err(e);
                }
            }
            let spent = now.elapsed();
            if spent < frame {
                std::thread::sleep(frame - spent);
            }
        }
        let _ = DestroyWindow(hwnd);
        HWND_V.store(0, Ordering::SeqCst);
    }
    Ok(())
}

#[pyfunction]
#[pyo3(signature = (x, y, w, h, count=150, fps=30, scale=1.0))]
fn start(py: Python<'_>, x: i32, y: i32, w: i32, h: i32, count: u32, fps: u32, scale: f32) -> PyResult<isize> {
    if ALIVE.load(Ordering::SeqCst) {
        return Ok(HWND_V.load(Ordering::SeqCst));
    }
    QUIT.store(false, Ordering::SeqCst);
    ALIVE.store(true, Ordering::SeqCst);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let tx2 = tx.clone();
        if let Err(e) = run(x, y, w, h, count, fps, scale, tx) {
            eprintln!("liquid_snow: {e:?}");
            let _ = tx2.send(0);
        }
        ALIVE.store(false, Ordering::SeqCst);
        HWND_V.store(0, Ordering::SeqCst);
    });
    let hwnd = py.allow_threads(move || rx.recv_timeout(Duration::from_secs(5)).unwrap_or(0));
    if hwnd == 0 {
        return Err(pyo3::exceptions::PyRuntimeError::new_err("liquid_snow: окно снега не создалось"));
    }
    Ok(hwnd)
}

#[pyfunction]
fn set_running(on: bool) {
    RUNNING.store(on, Ordering::SeqCst);
}

#[pyfunction]
fn set_rect(x: i32, y: i32, w: i32, h: i32) {
    RX.store(x, Ordering::SeqCst);
    RY.store(y, Ordering::SeqCst);
    RW.store(w, Ordering::SeqCst);
    RH.store(h, Ordering::SeqCst);
    RECT_GEN.fetch_add(1, Ordering::SeqCst);
}

/// Сыпать снег с виджета: полоса (x, y, ширина) в физ. пикселях экрана, n комков, скорость виджета vx, vy (пикс/с).
#[pyfunction]
#[pyo3(signature = (x, y, w, n, vx=0.0, vy=0.0))]
fn burst(x: f32, y: f32, w: f32, n: u32, vx: f32, vy: f32) {
    if RUNNING.load(Ordering::SeqCst) {
        let mut q = BURSTS.lock().unwrap();
        if q.len() < 200 {
            q.push([x, y, w, n as f32, vx, vy]);
        }
    }
}

#[pyfunction]
fn stop() {
    RUNNING.store(false, Ordering::SeqCst);
    QUIT.store(true, Ordering::SeqCst);
}

#[pyfunction]
fn alive() -> bool {
    ALIVE.load(Ordering::SeqCst)
}

#[pymodule]
fn liquid_snow(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("VERSION", env!("CARGO_PKG_VERSION"))?;
    m.add_function(wrap_pyfunction!(start, m)?)?;
    m.add_function(wrap_pyfunction!(set_running, m)?)?;
    m.add_function(wrap_pyfunction!(set_rect, m)?)?;
    m.add_function(wrap_pyfunction!(stop, m)?)?;
    m.add_function(wrap_pyfunction!(alive, m)?)?;
    m.add_function(wrap_pyfunction!(burst, m)?)?;
    Ok(())
}
