//! Картинки: чтение любых форматов Windows (WIC) в точки BGRA. Звать можно из любого потока.
use crate::paint::Pic;
use windows::core::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::SHCreateMemStream;

pub fn factory() -> Result<IWICImagingFactory> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
    }
}
pub fn decoder(bytes: &[u8]) -> Result<(IWICImagingFactory, IWICBitmapDecoder)> {
    unsafe {
        let f = factory()?;
        let s = SHCreateMemStream(Some(bytes)).ok_or_else(Error::from_win32)?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        Ok((f, d))
    }
}
/// Источник WIC -> точки; max — длинная сторона не больше.
pub fn pixels(f: &IWICImagingFactory, src: &IWICBitmapSource, max: u32) -> Result<Pic> {
    unsafe {
        let (mut w, mut h) = (0, 0);
        src.GetSize(&mut w, &mut h)?;
        let mut src = src.clone();
        if w.max(h) > max {
            let k = max as f64 / w.max(h) as f64;
            (w, h) = (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1));
            let s = f.CreateBitmapScaler()?;
            s.Initialize(&src, w, h, WICBitmapInterpolationModeFant)?;
            src = s.cast()?;
        }
        let c = f.CreateFormatConverter()?;
        c.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut px = vec![0u8; (w * h * 4) as usize];
        c.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
        Ok(Pic { w, h, px })
    }
}
/// Поворот по метке фотоаппарата (EXIF).
fn upright(f: &IWICImagingFactory, fr: &IWICBitmapFrameDecode) -> Result<IWICBitmapSource> {
    unsafe {
        let src: IWICBitmapSource = fr.cast()?;
        let turn = fr.GetMetadataQueryReader().and_then(|m| {
            let mut p = windows::core::PROPVARIANT::default();
            m.GetMetadataByName(w!("/app1/ifd/{ushort=274}"), &mut p)?;
            u16::try_from(&p)
        }).unwrap_or(1);
        let t = match turn { 3 => WICBitmapTransformRotate180, 6 => WICBitmapTransformRotate90, 8 => WICBitmapTransformRotate270, 2 => WICBitmapTransformFlipHorizontal, 4 => WICBitmapTransformFlipVertical, _ => return Ok(src) };
        let r = f.CreateBitmapFlipRotator()?;
        r.Initialize(&src, t)?;
        r.cast()
    }
}
pub fn decode(bytes: &[u8], max: u32) -> Result<Pic> {
    unsafe {
        let (f, d) = decoder(bytes)?;
        let fr = d.GetFrame(0)?;
        pixels(&f, &upright(&f, &fr)?, max)
    }
}
pub fn file(path: &str, max: u32) -> Option<Pic> { decode(&std::fs::read(path).ok()?, max).ok() }
/// Любую картинку — в файл PNG.
pub fn save_png(bytes: &[u8], to: &std::path::Path) -> Result<()> {
    unsafe {
        let (f, d) = decoder(bytes)?;
        let src: IWICBitmapSource = d.GetFrame(0)?.cast()?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&src, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let s = f.CreateStream()?;
        s.InitializeFromFilename(&HSTRING::from(to), windows::Win32::Foundation::GENERIC_WRITE.0)?;
        let e = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let mut fr = None;
        e.CreateNewFrame(&mut fr, std::ptr::null_mut())?;
        let fr = fr.ok_or_else(Error::from_win32)?;
        fr.Initialize(None)?;
        fr.WriteSource(&c, std::ptr::null())?;
        fr.Commit()?;
        e.Commit()
    }
}
/// Размер картинки, не читая её целиком (с учётом поворота).
pub fn size(path: &str) -> Option<(u32, u32)> {
    unsafe {
        let f = factory().ok()?;
        let d = f.CreateDecoderFromFilename(&HSTRING::from(path), None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        let (mut w, mut h) = (0, 0);
        upright(&f, &d.GetFrame(0).ok()?).ok()?.GetSize(&mut w, &mut h).ok()?;
        (w > 0 && h > 0).then_some((w, h))
    }
}
/// Гифка или анимированный WebP: кадры по одному, уже сложенные.
pub struct Anim { f: IWICImagingFactory, d: IWICBitmapDecoder, n: u32, at: u32, w: u32, h: u32, px: Vec<u8>, last: (u32, [i32; 4]), back: Vec<u8> }
impl Anim {
    pub fn open(path: &str) -> Option<Anim> {
        unsafe {
            let (f, d) = decoder(&std::fs::read(path).ok()?).ok()?;
            let n = d.GetFrameCount().ok()?;
            let (mut w, mut h) = (0, 0);
            d.GetFrame(0).ok()?.GetSize(&mut w, &mut h).ok()?;
            if let Ok(m) = d.GetMetadataQueryReader() { if let (Some(a), Some(b)) = (num(&m, w!("/logscrdesc/Width")), num(&m, w!("/logscrdesc/Height"))) { if a > 0 && b > 0 { (w, h) = (a, b); } } }
            Some(Anim { f, d, n, at: 0, w, h, px: vec![0; (w * h * 4) as usize], last: (0, [0; 4]), back: vec![] })
        }
    }
    pub fn len(&self) -> u32 { self.n }
    /// Следующий кадр и сколько его показывать, мс.
    pub fn next(&mut self) -> Option<(Pic, u32)> {
        unsafe {
            let fr = self.d.GetFrame(self.at).ok()?;
            let m = fr.GetMetadataQueryReader().ok();
            let g = |a, b: u32| m.as_ref().and_then(|m| num(m, a)).unwrap_or(b);
            let (x, y) = (g(w!("/imgdesc/Left"), 0) as i32, g(w!("/imgdesc/Top"), 0) as i32);
            let ms = match g(w!("/ANMF/FrameDuration"), 0) { 0 => match g(w!("/grctlext/Delay"), 0) { d if d < 2 => 100, d => d * 10 }, d => d.max(10) };
            let p = pixels(&self.f, &fr.cast().ok()?, u32::MAX).ok()?;
            if self.at == 0 { self.px.fill(0); } else {
                match self.last { // что велел сделать с собой прошлый кадр
                    (2, [x, y, w, h]) => for j in y.max(0)..(y + h).min(self.h as i32) { let a = (j as usize * self.w as usize + x.max(0) as usize) * 4; let e = (j as usize * self.w as usize + (x + w).clamp(0, self.w as i32) as usize) * 4; if e > a { self.px[a..e].fill(0); } },
                    (3, _) if self.back.len() == self.px.len() => self.px.copy_from_slice(&self.back),
                    _ => {}
                }
            }
            let how = g(w!("/grctlext/Disposal"), 0);
            if how == 3 { self.back = self.px.clone(); }
            for j in 0..p.h as i32 {
                if y + j < 0 || y + j >= self.h as i32 { continue; }
                for i in 0..p.w as i32 {
                    if x + i < 0 || x + i >= self.w as i32 { continue; }
                    let (s, t) = (((j * p.w as i32 + i) * 4) as usize, (((y + j) * self.w as i32 + x + i) * 4) as usize);
                    let a = p.px[s + 3] as u32;
                    if a == 255 { self.px[t..t + 4].copy_from_slice(&p.px[s..s + 4]); }
                    else if a > 0 { for k in 0..4 { self.px[t + k] = (p.px[s + k] as u32 + self.px[t + k] as u32 * (255 - a) / 255).min(255) as u8; } }
                }
            }
            self.last = (how, [x, y, p.w as i32, p.h as i32]);
            self.at = (self.at + 1) % self.n;
            Some((Pic { w: self.w, h: self.h, px: self.px.clone() }, ms))
        }
    }
}
unsafe fn num(m: &IWICMetadataQueryReader, name: PCWSTR) -> Option<u32> {
    let mut p = windows::core::PROPVARIANT::default();
    m.GetMetadataByName(name, &mut p).ok()?;
    u32::try_from(&p).ok()
}
