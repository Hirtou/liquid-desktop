//! Рисование содержимого виджетов (Direct2D + DirectWrite) — те же приёмы и размеры, что в widgets/kit.py.
//! Координаты — от левого верха карточки, как у QRectF(self.card()).
use crate::skins::{Look, Rgb};
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::*;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::FALSE;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;

pub type Col = [f32; 4];
pub const fn rgb(v: u32) -> Col { [(v >> 16 & 255) as f32 / 255.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0] }
pub const GREEN: Col = rgb(0x4ade80);
pub const AMBER: Col = rgb(0xffb547);
pub const RED: Col = rgb(0xff5a5f);
pub const GRAY: Col = rgb(0x9aa0aa);
pub fn alpha(c: Col, a: f32) -> Col { [c[0], c[1], c[2], a / 255.0] }
pub fn solid(c: Rgb) -> Col { [c[0], c[1], c[2], 1.0] }
/// QColor.lighter / darker: множитель яркости с переливом через край в белый.
pub fn lighter(c: Col, k: f32) -> Col {
    let m = c[0].max(c[1]).max(c[2]);
    let v = m * k;
    if v <= 1.0 { return [c[0] * k, c[1] * k, c[2] * k, c[3]]; }
    let t = ((v - 1.0) / 1.0).min(1.0); // насыщенность падает на излишек
    let f = |x: f32| { let n = x / m; n + (1.0 - n) * t };
    [f(c[0]), f(c[1]), f(c[2]), c[3]]
}
pub fn mix(a: Col, b: Col, t: f32) -> Col { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) }

#[derive(Clone, Copy, Debug, Default)]
pub struct R { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
pub const fn r(x: f32, y: f32, w: f32, h: f32) -> R { R { x, y, w, h } }
impl R {
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
    pub fn cx(&self) -> f32 { self.x + self.w / 2.0 }
    pub fn cy(&self) -> f32 { self.y + self.h / 2.0 }
    pub fn has(&self, p: (f32, f32)) -> bool { p.0 >= self.x && p.0 < self.right() && p.1 >= self.y && p.1 < self.bottom() }
    fn d(&self) -> D2D_RECT_F { D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() } }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font { Ui, Semi, Light, Num, Bold, Cond, Mono, Reg }
#[derive(Clone, Copy, PartialEq)]
pub enum Al { Left, Center, Right }

thread_local! {
    static DW: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap() };
    static LINES: RefCell<(HashMap<u64, Line>, HashMap<u64, Line>)> = RefCell::default();
    static STOPS: RefCell<(u64, HashMap<u64, ID2D1GradientStopCollection>)> = RefCell::default();
    static STYLES: RefCell<HashMap<(usize, bool, Option<[u32; 2]>), ID2D1StrokeStyle>> = RefCell::default();
    static FORMATS: RefCell<HashMap<(Font, u32), IDWriteTextFormat>> = RefCell::default();
}
fn format(f: Font, px: f32) -> IDWriteTextFormat {
    FORMATS.with_borrow_mut(|m| m.entry((f, (px * 4.0) as u32)).or_insert_with(|| unsafe {
        let (name, weight) = match f {
            Font::Ui => (w!("Segoe UI"), DWRITE_FONT_WEIGHT_NORMAL),
            Font::Semi => (w!("Segoe UI"), DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Font::Light => (w!("Segoe UI"), DWRITE_FONT_WEIGHT_LIGHT),
            Font::Num | Font::Cond => (w!("Bahnschrift"), DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Font::Reg => (w!("Bahnschrift"), DWRITE_FONT_WEIGHT_NORMAL),
            Font::Bold => (w!("Segoe UI"), DWRITE_FONT_WEIGHT_BOLD),
            Font::Mono => (w!("Consolas"), DWRITE_FONT_WEIGHT_BOLD),
        };
        let wide = if f == Font::Cond { DWRITE_FONT_STRETCH_CONDENSED } else { DWRITE_FONT_STRETCH_NORMAL };
        DW.with(|d| d.CreateTextFormat(name, None, weight, DWRITE_FONT_STYLE_NORMAL, wide, px, w!("ru-ru")).unwrap())
    }).clone())
}
/// Готовая строка: ширина и высота известны до рисования.
#[derive(Clone)]
pub struct Line { lay: IDWriteTextLayout, pub w: f32, pub h: f32 }
/// Разметка текста дорогая, а окна рисуются 60 раз в секунду с теми же словами — готовые строки помним.
pub fn layout(s: &str, f: Font, px: f32, width: f32, wrap: bool, elide: bool) -> Line {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (s, f, px.to_bits(), width.to_bits(), wrap, elide).hash(&mut h);
    let k = h.finish();
    LINES.with_borrow_mut(|(new, old)| {
        if let Some(l) = new.get(&k) { return l.clone(); }
        let l = old.remove(&k).unwrap_or_else(|| layout_own(s, f, px, width, wrap, elide));
        if new.len() >= 1200 { *old = std::mem::take(new); } // давно не нужные уходят вместе со старой половиной
        new.insert(k, l.clone());
        l
    })
}
/// То же, но своя: её можно менять (зачеркнуть).
pub fn layout_own(s: &str, f: Font, px: f32, width: f32, wrap: bool, elide: bool) -> Line {
    unsafe {
        let u: Vec<u16> = s.encode_utf16().collect();
        let lay = DW.with(|d| {
            let lay = d.CreateTextLayout(&u, &format(f, px), width.max(1.0), 10000.0).unwrap();
            let _ = lay.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP });
            if elide {
                if let Ok(sign) = d.CreateEllipsisTrimmingSign(&lay) {
                    let _ = lay.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &sign);
                }
            }
            lay
        });
        let mut m = DWRITE_TEXT_METRICS::default();
        let _ = lay.GetMetrics(&mut m);
        Line { lay, w: m.widthIncludingTrailingWhitespace, h: m.height }
    }
}

pub struct Paint<'a> {
    pub d: &'a ID2D1DeviceContext,
    pub f: &'a ID2D1Factory1,
    pub dark: bool,
    pub fg: Col,
    pub dim: Col,
    pub track: Col,
    pub accent: Col,
    pub accent2: Col,
    pub card: R,
}
impl<'a> Paint<'a> {
    pub fn new(d: &'a ID2D1DeviceContext, f: &'a ID2D1Factory1, dark: bool, look: &Look, size: (f32, f32), margin: f32, scale: f32) -> Paint<'a> {
        let fg = if dark { rgb(0xededf0) } else { rgb(0x151517) };
        unsafe { d.SetTransform(&Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: margin * scale, M32: margin * scale }) }
        Paint { d, f, dark, fg, dim: alpha(fg, 140.0), track: alpha(fg, 30.0), accent: solid(look.accent), accent2: solid(look.accent2), card: r(0.0, 0.0, size.0, size.1) }
    }
    /// Для своих окон: цвета текста — как у каталога, без поля под тень.
    pub fn pane(d: &'a ID2D1DeviceContext, f: &'a ID2D1Factory1, dark: bool, look: &Look, size: (f32, f32), scale: f32) -> Paint<'a> {
        let mut p = Paint::new(d, f, dark, look, size, 0.0, scale);
        (p.fg, p.dim) = if dark { (rgb(0xf5f6fb), rgb(0xb6bbcd)) } else { (rgb(0x1b1c22), rgb(0x565a6b)) };
        p.track = if dark { alpha([1.0; 4], 45.0) } else { [0.0, 0.0, 0.0, 30.0 / 255.0] };
        p
    }
    fn brush(&self, c: Col) -> ID2D1SolidColorBrush {
        unsafe { self.d.CreateSolidColorBrush(&D2D1_COLOR_F { r: c[0], g: c[1], b: c[2], a: c[3] }, None).unwrap() }
    }
    /// Цвета перехода — текстура на видеокарте; одинаковые не создаём заново.
    fn stops(&self, stops: &[(f32, Col)]) -> ID2D1GradientStopCollection {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.f.as_raw() as usize).hash(&mut h);
        for (p, c) in stops { p.to_bits().hash(&mut h); for v in c { v.to_bits().hash(&mut h); } }
        let (k, age) = (h.finish(), AGE.load(std::sync::atomic::Ordering::Relaxed) as u64);
        STOPS.with_borrow_mut(|(was, m)| {
            if *was != age || m.len() > 600 { m.clear(); *was = age; }
            m.entry(k).or_insert_with(|| unsafe {
                let st: Vec<_> = stops.iter().map(|(p, c)| D2D1_GRADIENT_STOP { position: *p, color: D2D1_COLOR_F { r: c[0], g: c[1], b: c[2], a: c[3] } }).collect();
                self.d.cast::<ID2D1RenderTarget>().unwrap().CreateGradientStopCollection(&st, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).unwrap()
            }).clone()
        })
    }
    fn grad(&self, a: (f32, f32), b: (f32, f32), stops: &[(f32, Col)]) -> ID2D1LinearGradientBrush {
        unsafe {
            let col = self.stops(stops);
            self.d.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt(a), endPoint: pt(b) }, None, &col).unwrap()
        }
    }
    fn style(&self, round: bool, dash: Option<[f32; 2]>) -> ID2D1StrokeStyle {
        let cap = if round { D2D1_CAP_STYLE_ROUND } else { D2D1_CAP_STYLE_FLAT };
        // кисть годится только своей фабрике: драйвер перезапустился — фабрика новая
        STYLES.with_borrow_mut(|m| m.entry((self.f.as_raw() as usize, round, dash.map(|d| d.map(f32::to_bits)))).or_insert_with(|| unsafe {
            self.f.cast::<ID2D1Factory>().unwrap().CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: cap, endCap: cap, dashCap: cap, lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.0, dashStyle: if dash.is_some() { D2D1_DASH_STYLE_CUSTOM } else { D2D1_DASH_STYLE_SOLID }, dashOffset: 0.0 }, dash.as_ref().map(|d| &d[..])).unwrap()
        }).clone())
    }

    // ---------- фигуры ----------
    pub fn round(&self, q: R, rad: f32, c: Col) {
        unsafe { self.d.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.d(), radiusX: rad, radiusY: rad }, &self.brush(c)) }
    }
    pub fn dot(&self, c: (f32, f32), rad: f32, col: Col) {
        unsafe { self.d.FillEllipse(&D2D1_ELLIPSE { point: pt(c), radiusX: rad, radiusY: rad }, &self.brush(col)) }
    }
    pub fn circle(&self, c: (f32, f32), rad: f32, col: Col, w: f32) {
        unsafe { self.d.DrawEllipse(&D2D1_ELLIPSE { point: pt(c), radiusX: rad, radiusY: rad }, &self.brush(col), w, None) }
    }
    pub fn line(&self, a: (f32, f32), b: (f32, f32), c: Col, w: f32, dash: bool) {
        unsafe { self.d.DrawLine(pt(a), pt(b), &self.brush(c), w, &self.style(!dash, dash.then_some([1.0, 2.0]))) }
    }
    /// Путь: точки ломаной или кривые Безье (контроль, контроль, конец).
    pub fn path(&self, start: (f32, f32), curves: &[[(f32, f32); 3]], lines: &[(f32, f32)], closed: bool) -> ID2D1PathGeometry1 {
        unsafe {
            let g = self.f.CreatePathGeometry().unwrap();
            let s = g.Open().unwrap();
            s.BeginFigure(pt(start), D2D1_FIGURE_BEGIN_FILLED);
            for c in curves { s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: pt(c[0]), point2: pt(c[1]), point3: pt(c[2]) }); }
            for l in lines { s.AddLine(pt(*l)); }
            s.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            s.Close().unwrap();
            g
        }
    }
    pub fn fill(&self, g: &ID2D1PathGeometry1, c: Col) { unsafe { self.d.FillGeometry(g, &self.brush(c), None) } }
    pub fn fill_grad(&self, g: &ID2D1PathGeometry1, a: (f32, f32), b: (f32, f32), stops: &[(f32, Col)]) { unsafe { self.d.FillGeometry(g, &self.grad(a, b, stops), None) } }
    pub fn stroke(&self, g: &ID2D1PathGeometry1, c: Col, w: f32) { unsafe { self.d.DrawGeometry(g, &self.brush(c), w, &self.style(true, None)) } }
    /// Дуга от 12 часов по часовой: frac — доля круга. from — доля, с которой начать.
    pub fn turn(&self, c: (f32, f32), rad: f32, from: f32, frac: f32) -> ID2D1PathGeometry1 {
        let at = |f: f32| { let (s, k) = (f * std::f32::consts::TAU).sin_cos(); (c.0 + rad * s, c.1 - rad * k) };
        unsafe {
            let g = self.f.CreatePathGeometry().unwrap();
            let s = g.Open().unwrap();
            s.BeginFigure(pt(at(from)), D2D1_FIGURE_BEGIN_HOLLOW);
            s.AddArc(&D2D1_ARC_SEGMENT { point: pt(at(from + frac)), size: D2D_SIZE_F { width: rad, height: rad }, rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: if frac > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL } });
            s.EndFigure(D2D1_FIGURE_END_OPEN);
            s.Close().unwrap();
            g
        }
    }

    /// Пунктир вдоль фигуры.
    pub fn dash(&self, g: &ID2D1PathGeometry1, c: Col, w: f32) { unsafe { self.d.DrawGeometry(g, &self.brush(c), w, &self.style(false, Some([5.0, 1.0]))) } }

    // ---------- текст ----------
    pub fn put(&self, l: &Line, x: f32, y: f32, c: Col) {
        unsafe { self.d.DrawTextLayout(pt((x, y)), &l.lay, &self.brush(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) }
    }
    pub fn strike(&self, l: &Line, n: usize) {
        unsafe { let _ = l.lay.SetStrikethrough(true, DWRITE_TEXT_RANGE { startPosition: 0, length: n as u32 }); }
    }
    /// Строка в прямоугольнике, по высоте — посередине, не влезла — с многоточием.
    pub fn text(&self, q: R, s: &str, c: Col, px: f32, f: Font, al: Al) {
        let l = layout(s, f, px, q.w, false, true);
        let w = l.w.min(q.w);
        let x = match al { Al::Left => q.x, Al::Center => q.x + (q.w - w) / 2.0, Al::Right => q.right() - w };
        // у Bahnschrift в DirectWrite сверху лишнее поле — без поправки цифры ниже, чем в версии на Python
        let up = if matches!(f, Font::Num | Font::Cond | Font::Reg) { px * 0.1 } else { 0.0 };
        self.put(&l, x, (q.y + (q.h - l.h) / 2.0 - up).round(), c);
    }

    // ---------- общие части виджетов (kit) ----------
    pub fn title(&self, s: &str, chip: f32) {
        self.text(r(18.0, 14.0, self.card.w - 36.0 - chip - 6.0, 22.0), s, self.fg, 16.0, Font::Semi, Al::Left);
    }
    pub fn chip(&self, label: &str, c: Col) -> f32 {
        let l = layout(label, Font::Semi, 11.0, 500.0, false, false);
        let w = l.w + 24.0;
        let q = r(self.card.right() - 16.0 - w, 15.0, w, 20.0);
        self.round(q, 10.0, alpha(c, if self.dark { 55.0 } else { 70.0 }));
        self.dot((q.x + 11.5, q.cy()), 3.5, c);
        self.put(&l, q.x + 19.0, q.y + (20.0 - l.h) / 2.0, if self.dark { lighter(c, 1.3) } else { [c[0] / 1.9, c[1] / 1.9, c[2] / 1.9, 1.0] });
        w
    }
    pub fn bar(&self, q: R, frac: f32, c: Col) {
        self.round(q, q.h / 2.0, self.track);
        if frac > 0.0 { self.round(r(q.x, q.y, (q.w * frac.min(1.0)).max(q.h), q.h), q.h / 2.0, c); }
    }
    /// Кольцо прогресса: c — цвет к концу круга, c2 — в начале (перелив по кругу).
    pub fn ring(&self, c: (f32, f32), rad: f32, frac: f32, col: Col, col2: Col, width: f32) {
        self.circle(c, rad, self.track, width);
        if frac >= 0.995 { self.circle(c, rad, mix(col, col2, 0.5), width); return; }
        if frac <= 0.0 { return; }
        let at = |f: f32| mix(col, col2, ((0.967 - f) / 0.955).clamp(0.0, 1.0));
        // дуга из кусочков своего цвета: кругового градиента в Direct2D нет. Конец — первым, чтобы стыки ложились ровно
        let n = (frac * 120.0).ceil().max(1.0) as usize;
        let step = frac / n as f32;
        unsafe {
            let (round, flat) = (self.style(true, None), self.style(false, None));
            for i in (0..n).rev() {
                let end = i == 0 || i == n - 1;
                let more = if i == n - 1 { 0.0 } else { step * 0.6 }; // нахлёст — без щелей от сглаживания
                self.d.DrawGeometry(&self.turn(c, rad, i as f32 * step, step + more), &self.brush(at((i as f32 + 0.5) * step)), width, if end { &round } else { &flat });
            }
        }
    }
    pub fn glyph(&self, name: &str, c: (f32, f32), col: Col) {
        let (x, y) = c;
        match name {
            "plus" => { self.line((x - 6.0, y), (x + 6.0, y), col, 2.2, false); self.line((x, y - 6.0), (x, y + 6.0), col, 2.2, false); }
            "pause" => for k in [-3.5, 3.5] { self.line((x + k, y - 6.0), (x + k, y + 6.0), col, 3.0, false); },
            "reset" => {
                self.stroke(&self.turn(c, 6.5, 100.0 / 360.0, 290.0 / 360.0), col, 2.2);
                self.stroke(&self.path((x + 1.0, y - 9.0), &[], &[(x + 4.5, y - 5.8), (x + 0.5, y - 3.0)], false), col, 2.2);
            }
            "stop" => self.round(r(x - 5.5, y - 5.5, 11.0, 11.0), 2.5, col),
            "flag" => { self.line((x - 4.5, y + 7.0), (x - 4.5, y - 7.0), col, 2.2, false); self.poly(&[(x - 4.5, y - 7.0), (x + 6.0, y - 4.0), (x - 4.5, y - 0.5)], col); }
            _ => self.fill(&self.path((x - 4.0, y - 7.0), &[], &[(x + 7.0, y), (x - 4.0, y + 7.0)], true), col),
        }
    }

    // ---------- то, что у Qt готовое ----------
    pub fn shade(&self, q: R, rad: f32, a: (f32, f32), b: (f32, f32), stops: &[(f32, Col)]) {
        unsafe { self.d.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.d(), radiusX: rad, radiusY: rad }, &self.grad(a, b, stops)) }
    }
    pub fn frame(&self, q: R, rad: f32, c: Col, w: f32) {
        unsafe { self.d.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.d(), radiusX: rad, radiusY: rad }, &self.brush(c), w, None) }
    }
    pub fn oval(&self, c: (f32, f32), rx: f32, ry: f32, col: Col) {
        unsafe { self.d.FillEllipse(&D2D1_ELLIPSE { point: pt(c), radiusX: rx, radiusY: ry }, &self.brush(col)) }
    }
    pub fn poly(&self, v: &[(f32, f32)], c: Col) { self.fill(&self.path(v[0], &[], &v[1..], true), c) }
    pub fn lines(&self, v: &[(f32, f32)], c: Col, w: f32) { self.stroke(&self.path(v[0], &[], &v[1..], false), c, w) }
    pub fn stroke_grad(&self, g: &ID2D1Geometry, a: (f32, f32), b: (f32, f32), stops: &[(f32, Col)], w: f32) {
        unsafe { self.d.DrawGeometry(g, &self.grad(a, b, stops), w, &self.style(true, None)) }
    }
    pub fn stroke_flat(&self, g: &ID2D1PathGeometry1, c: Col, w: f32) { unsafe { self.d.DrawGeometry(g, &self.brush(c), w, &self.style(false, None)) } }
    pub fn fill_geo(&self, g: &ID2D1Geometry, c: Col) { unsafe { self.d.FillGeometry(g, &self.brush(c), None) } }
    pub fn fill_brush(&self, g: &ID2D1Geometry, b: &ID2D1Brush) { unsafe { self.d.FillGeometry(g, b, None) } }
    pub fn stroke_brush(&self, g: &ID2D1Geometry, b: &ID2D1Brush, w: f32) { unsafe { self.d.DrawGeometry(g, b, w, &self.style(true, None)) } }
    /// Кисть своей темы: градиент на прямоугольнике q, k — множитель прозрачности.
    pub fn grad_brush(&self, g: &crate::skins::Grad, q: R, k: f32) -> ID2D1Brush {
        let st: Vec<(f32, Col)> = g.stops[..g.n.max(1)].iter().map(|(c, p)| (*p, [c[0], c[1], c[2], c[3] * k])).collect();
        if !g.radial {
            let (s, c) = g.angle.to_radians().sin_cos();
            let h = ((q.w * s).abs() + (q.h * c).abs()) / 2.0;
            return self.grad((q.cx() - s * h, q.cy() + c * h), (q.cx() + s * h, q.cy() - c * h), &st).cast().unwrap();
        }
        unsafe {
            let st: Vec<_> = st.iter().map(|(p, c)| D2D1_GRADIENT_STOP { position: *p, color: D2D1_COLOR_F { r: c[0], g: c[1], b: c[2], a: c[3] } }).collect();
            let col = self.d.cast::<ID2D1RenderTarget>().unwrap().CreateGradientStopCollection(&st, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).unwrap();
            let rad = (q.w.hypot(q.h) / 2.0).max(1.0);
            self.d.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: pt((q.cx(), q.cy())), gradientOriginOffset: pt((0.0, 0.0)), radiusX: rad, radiusY: rad }, None, &col).unwrap().cast().unwrap()
        }
    }
    /// Дуга, как drawArc в Qt: градусы, 0 — «три часа», плюс — против часовой. q — прямоугольник эллипса.
    pub fn arc(&self, q: R, from: f32, sweep: f32) -> ID2D1PathGeometry1 {
        let at = |d: f32| { let (s, k) = d.to_radians().sin_cos(); (q.cx() + q.w / 2.0 * k, q.cy() - q.h / 2.0 * s) };
        unsafe {
            let g = self.f.CreatePathGeometry().unwrap();
            let s = g.Open().unwrap();
            s.BeginFigure(pt(at(from)), D2D1_FIGURE_BEGIN_FILLED);
            s.AddArc(&D2D1_ARC_SEGMENT { point: pt(at(from + sweep)), size: D2D_SIZE_F { width: q.w / 2.0, height: q.h / 2.0 }, rotationAngle: 0.0,
                sweepDirection: if sweep < 0.0 { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                arcSize: if sweep.abs() > 180.0 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL } });
            s.EndFigure(D2D1_FIGURE_END_OPEN);
            s.Close().unwrap();
            g
        }
    }
    pub fn disc(&self, c: (f32, f32), rx: f32, ry: f32) -> ID2D1Geometry {
        unsafe { self.f.cast::<ID2D1Factory>().unwrap().CreateEllipseGeometry(&D2D1_ELLIPSE { point: pt(c), radiusX: rx, radiusY: ry }).unwrap().into() }
    }
    pub fn slab(&self, q: R, rad: f32) -> ID2D1Geometry {
        unsafe { self.f.cast::<ID2D1Factory>().unwrap().CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: q.d(), radiusX: rad, radiusY: rad }).unwrap().into() }
    }
    /// Сложить или вычесть фигуры.
    pub fn join(&self, a: &ID2D1Geometry, b: &ID2D1Geometry, cut: bool) -> ID2D1PathGeometry1 {
        unsafe {
            let g = self.f.CreatePathGeometry().unwrap();
            let s = g.Open().unwrap();
            let _ = a.CombineWithGeometry(b, if cut { D2D1_COMBINE_MODE_EXCLUDE } else { D2D1_COMBINE_MODE_UNION }, None, 0.05, &s);
            let _ = s.Close();
            g
        }
    }
    /// Рисовать f со своим началом координат, масштабом и поворотом (градусы по часовой).
    pub fn put_at(&self, x: f32, y: f32, k: f32, turn: f32, f: impl FnOnce()) {
        unsafe {
            let mut m = Matrix3x2::default();
            self.d.GetTransform(&mut m);
            let (s, c) = turn.to_radians().sin_cos();
            let a = Matrix3x2 { M11: k * c, M12: k * s, M21: -k * s, M22: k * c, M31: x, M32: y };
            self.d.SetTransform(&Matrix3x2 { M11: a.M11 * m.M11 + a.M12 * m.M21, M12: a.M11 * m.M12 + a.M12 * m.M22, M21: a.M21 * m.M11 + a.M22 * m.M21, M22: a.M21 * m.M12 + a.M22 * m.M22,
                M31: a.M31 * m.M11 + a.M32 * m.M21 + m.M31, M32: a.M31 * m.M12 + a.M32 * m.M22 + m.M32 });
            f();
            self.d.SetTransform(&m);
        }
    }
    /// Обрезать по фигуре; mask — ещё и растворить градиентом (сверху вниз по stops).
    pub fn clip(&self, g: Option<&ID2D1Geometry>, bounds: R, opacity: f32, mask: Option<&[(f32, Col)]>, f: impl FnOnce()) {
        if g.is_none() && mask.is_none() && opacity >= 1.0 { return self.crop(bounds, f); }
        unsafe {
            let brush = mask.map(|m| self.grad((0.0, bounds.y), (0.0, bounds.bottom()), m).cast::<ID2D1Brush>().unwrap());
            let mut l = D2D1_LAYER_PARAMETERS1 { contentBounds: bounds.d(), geometricMask: std::mem::ManuallyDrop::new(g.cloned()), maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 }, opacity, opacityBrush: std::mem::ManuallyDrop::new(brush), layerOptions: D2D1_LAYER_OPTIONS1_NONE };
            self.d.PushLayer(&l, None);
            f();
            self.d.PopLayer();
            std::mem::ManuallyDrop::drop(&mut l.geometricMask);
            std::mem::ManuallyDrop::drop(&mut l.opacityBrush);
        }
    }
    /// Обрезать по прямоугольнику (быстро, без слоя).
    pub fn crop(&self, q: R, f: impl FnOnce()) {
        unsafe { self.d.PushAxisAlignedClip(&q.d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE); f(); self.d.PopAxisAlignedClip(); }
    }
    pub fn clip_round(&self, q: R, rad: f32, f: impl FnOnce()) { self.clip(Some(&self.slab(q, rad)), q, 1.0, None, f) }
    pub fn radial_brush(&self, at: (f32, f32), size: f32, stops: &[(f32, Col)]) -> ID2D1RadialGradientBrush {
        unsafe {
            let col = self.stops(stops);
            self.d.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: pt(at), gradientOriginOffset: pt((0.0, 0.0)), radiusX: size, radiusY: size }, None, &col).unwrap()
        }
    }
    pub fn radial(&self, c: (f32, f32), rad: f32, from: (f32, f32), size: f32, stops: &[(f32, Col)]) {
        let b = self.radial_brush(from, size, stops);
        unsafe { self.d.FillEllipse(&D2D1_ELLIPSE { point: pt(c), radiusX: rad, radiusY: rad }, &b) }
    }
    /// Круг готовой кистью: её центр переезжает в c.
    pub fn halo(&self, b: &ID2D1RadialGradientBrush, c: (f32, f32), rad: f32) {
        unsafe { b.SetCenter(pt(c)); self.d.FillEllipse(&D2D1_ELLIPSE { point: pt(c), radiusX: rad, radiusY: rad }, b) }
    }
    /// Картинка; src — какой кусок (None — вся).
    pub fn image_at(&self, i: &Img, dst: R, src: Option<R>, a: f32) {
        let Some(b) = i.bitmap(self.d) else { return };
        unsafe { self.d.DrawBitmap(&b, Some(&dst.d()), a, D2D1_INTERPOLATION_MODE_LINEAR, src.map(|s| s.d()).as_ref().map(|s| s as *const _), None) }
    }
    /// Готовая картинка видеокарты (превью виджета).
    pub fn shot(&self, b: &ID2D1Bitmap1, dst: R, a: f32) { unsafe { self.d.DrawBitmap(b, Some(&dst.d()), a, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) } }
    pub fn image(&self, i: &Img, dst: R, src: Option<R>) {
        let Some(b) = i.bitmap(self.d) else { return };
        unsafe { self.d.DrawBitmap(&b, Some(&dst.d()), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, src.map(|s| s.d()).as_ref().map(|s| s as *const _), None) }
    }
    /// Картинка с обрезкой до квадрата/прямоугольника dst (как обложка).
    pub fn cover(&self, i: &Img, dst: R, rad: f32) {
        let k = (i.w as f32 / dst.w).min(i.h as f32 / dst.h);
        let (w, h) = (dst.w * k, dst.h * k);
        self.clip_round(dst, rad, || self.image(i, dst, Some(r((i.w as f32 - w) / 2.0, (i.h as f32 - h) / 2.0, w, h))));
    }
    pub fn put_grad(&self, l: &Line, x: f32, y: f32, a: (f32, f32), b: (f32, f32), stops: &[(f32, Col)]) {
        unsafe { self.d.DrawTextLayout(pt((x, y)), &l.lay, &self.grad(a, b, stops), D2D1_DRAW_TEXT_OPTIONS_NONE) }
    }
    /// Текст с переносом слов: по центру прямоугольника (или слева), не влез по высоте — обрезается.
    pub fn block(&self, q: R, s: &str, c: Col, px: f32, f: Font, al: Al, middle: bool) -> f32 {
        let l = layout(s, f, px, q.w, true, false);
        unsafe { let _ = l.lay.SetTextAlignment(match al { Al::Left => DWRITE_TEXT_ALIGNMENT_LEADING, Al::Center => DWRITE_TEXT_ALIGNMENT_CENTER, Al::Right => DWRITE_TEXT_ALIGNMENT_TRAILING }); }
        self.put(&l, q.x, if middle { q.y + (q.h - l.h) / 2.0 } else { q.y }, c);
        if al != Al::Left { unsafe { let _ = l.lay.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING); } } // строка общая
        l.h
    }

    // ---------- kit: кнопки ----------
    /// Круглая стеклянная кнопка; с цветом — главная.
    pub fn bead(&self, c: (f32, f32), rad: f32, color: Option<Col>) {
        self.dot(c, rad, color.unwrap_or(alpha([1.0; 4], if self.dark { 42.0 } else { 150.0 })));
        let top = if self.dark { 150.0 } else { 255.0 };
        let w = |a: f32| alpha([1.0; 4], a);
        self.stroke_grad(&self.disc(c, rad - 0.55, rad - 0.55), (c.0 - rad, c.1 - rad), (c.0 + rad, c.1 + rad), &[(0.0, w(top)), (0.5, w(top / 6.0)), (1.0, w(top / 2.0))], 1.1);
    }
    pub fn round_button(&self, c: (f32, f32), rad: f32, glyph: &str, color: Option<Col>) {
        self.bead(c, rad, color);
        self.glyph(glyph, c, if color.is_some() { [1.0; 4] } else { self.fg });
    }
    /// Объёмная кромка: свет у края изнутри, ярче слева сверху и справа снизу.
    pub fn bevel(&self, g: &ID2D1Geometry, q: R, k: f32) {
        let m = if self.dark { 0.6 } else { 1.0 };
        self.clip(Some(g), q, 1.0, None, || for (w, a) in [(17.0, 6.0), (13.0, 7.0), (9.5, 13.0), (6.5, 22.0), (3.8, 38.0), (1.8, 64.0)] {
            let c = |x: f32| alpha([1.0; 4], a * m * x);
            self.stroke_grad(g, (q.x, q.y), (q.right(), q.bottom()), &[(0.0, c(1.0)), (0.4, c(0.2)), (0.6, c(0.2)), (1.0, c(0.75))], w * k);
        });
    }
    /// Кнопка-таблетка: color — главная, tint — стеклянная с цветной подписью.
    pub fn button(&self, q: R, label: &str, fg: Col, color: Option<Col>, px: f32, tint: Option<Col>) {
        let rad = q.h.min(q.w) / 2.0;
        let white = |a: f32, b: f32| alpha([1.0; 4], if self.dark { a } else { b });
        self.round(q, rad, color.or(tint.map(|t| alpha(t, if self.dark { 55.0 } else { 70.0 }))).unwrap_or(white(30.0, 140.0)));
        self.frame(q, rad, white(70.0, 170.0), 1.0);
        if color.is_none() { self.bevel(&self.slab(q, rad), q, 0.4); }
        let ink = if color.is_some() { [1.0; 4] } else if let Some(t) = tint { if self.dark { lighter(t, 1.3) } else { darker(t, 1.7) } } else { fg };
        self.text(q, label, ink, px, Font::Semi, Al::Center);
    }
    /// Плитка слева с кольцом: центр, радиус, плитка.
    pub fn ring_tile(&self) -> ((f32, f32), f32, R) {
        let t = r(14.0, 14.0, self.card.h - 28.0, self.card.h - 28.0);
        ((t.cx(), t.cy()), t.w / 2.0 - 10.0, t)
    }
    pub fn ring_label(&self, c: (f32, f32), rad: f32, big: &str, small: &str) {
        self.text(r(c.0 - rad, c.1 - rad * 0.36, 2.0 * rad, rad * 0.55), big, self.fg, (rad * 0.5).floor(), Font::Num, Al::Center);
        self.text(r(c.0 - rad, c.1 + rad * 0.22, 2.0 * rad, 16.0), small, self.dim, 11.0, Font::Ui, Al::Center);
    }
    /// Обычное кольцо одного цвета.
    pub fn gauge(&self, c: (f32, f32), rad: f32, frac: f32, col: Col, w: f32) {
        self.circle(c, rad, self.track, w);
        if frac >= 0.999 { self.circle(c, rad, col, w) } else if frac > 0.0 { self.stroke(&self.turn(c, rad, 0.0, frac), col, w) }
    }
}
pub fn darker(c: Col, k: f32) -> Col { [c[0] / k, c[1] / k, c[2] / k, c[3]] }
/// Самый крупный кегль из range, при котором все подписи влезают в ширину.
pub fn fit_px(texts: &[&str], f: Font, from: f32, to: f32, width: f32) -> f32 {
    let mut px = from;
    while px > to && texts.iter().any(|t| layout(t, f, px, 4000.0, false, false).w > width) { px -= 1.0; }
    px
}
pub fn text_w(s: &str, f: Font, px: f32) -> f32 { layout(s, f, px, 4000.0, false, false).w }
impl Line {
    /// Строчки после переноса: (первый знак, длина) в utf-16, верх, высота, ширина.
    pub fn rows(&self) -> Vec<(u32, u32, f32, f32)> {
        unsafe {
            let mut n = 0;
            let _ = self.lay.GetLineMetrics(None, &mut n);
            let mut v = vec![DWRITE_LINE_METRICS::default(); n as usize];
            let _ = self.lay.GetLineMetrics(Some(&mut v), &mut n);
            let (mut at, mut y) = (0, 0.0);
            v.iter().map(|l| { let q = (at, l.length, y, l.height); at += l.length; y += l.height; q }).collect()
        }
    }
    /// Место знака i: x, y строчки, её высота.
    pub fn pos_of(&self, i: u32) -> (f32, f32, f32) {
        unsafe { let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default()); let _ = self.lay.HitTestTextPosition(i, FALSE, &mut x, &mut y, &mut m); (x, y, m.height) }
    }
    pub fn hit(&self, x: f32, y: f32) -> u32 {
        unsafe {
            let (mut tail, mut inside, mut m) = (FALSE, FALSE, DWRITE_HIT_TEST_METRICS::default());
            let _ = self.lay.HitTestPoint(x, y, &mut tail, &mut inside, &mut m);
            m.textPosition + if tail.as_bool() { m.length } else { 0 }
        }
    }
    /// Прямоугольники выделения.
    pub fn span(&self, a: u32, n: u32) -> Vec<R> {
        unsafe {
            let mut v = vec![DWRITE_HIT_TEST_METRICS::default(); 64];
            let mut k = 0;
            if self.lay.HitTestTextRange(a, n, 0.0, 0.0, Some(&mut v), &mut k).is_err() { return vec![]; }
            v[..k as usize].iter().map(|m| r(m.left, m.top, m.width.max(4.0), m.height)).collect()
        }
    }
    /// Где на строчке стоит знак i (utf-16).
    pub fn x_of(&self, i: u32) -> f32 {
        unsafe { let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default()); let _ = self.lay.HitTestTextPosition(i, FALSE, &mut x, &mut y, &mut m); x }
    }
}

// ---------- картинки ----------
/// Точки BGRA с умноженной прозрачностью; можно готовить в фоновом потоке.
#[derive(Clone, Default)]
pub struct Pic { pub w: u32, pub h: u32, pub px: Vec<u8> }
pub struct Img { pub w: u32, pub h: u32, pub px: Vec<u8>, bmp: RefCell<Option<(u32, ID2D1Bitmap1)>> }
/// Растёт при каждом пересоздании видеокарты: старые картинки ей уже чужие.
pub static AGE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
impl Img {
    pub fn new(p: Pic) -> Img { Img { w: p.w, h: p.h, px: p.px, bmp: RefCell::default() } }
    fn bitmap(&self, d: &ID2D1DeviceContext) -> Option<ID2D1Bitmap1> {
        let age = AGE.load(std::sync::atomic::Ordering::Relaxed);
        let mut b = self.bmp.borrow_mut();
        if b.as_ref().is_none_or(|x| x.0 != age) {
            if self.w == 0 || self.h == 0 { return None; }
            let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
            let n = unsafe { d.CreateBitmap(D2D_SIZE_U { width: self.w, height: self.h }, Some(self.px.as_ptr() as _), self.w * 4, &props) }.ok()?;
            *b = Some((age, n));
        }
        b.as_ref().map(|x| x.1.clone())
    }
}
impl Pic {
    /// Главный цвет обложки: яркие точки важнее серых.
    pub fn accent(&self) -> Col {
        let (mut s, mut n) = ([0.0f32; 3], 0.0f32);
        if self.w == 0 || self.h == 0 { return GRAY; }
        for by in 0..8 { for bx in 0..8 {
            let (mut a, mut k) = ([0.0f32; 3], 0.0f32);
            let (x0, x1, y0, y1) = (bx * self.w / 8, ((bx + 1) * self.w / 8).max(bx * self.w / 8 + 1), by * self.h / 8, ((by + 1) * self.h / 8).max(by * self.h / 8 + 1));
            for y in (y0..y1).step_by(((y1 - y0) / 8).max(1) as usize) { for x in (x0..x1).step_by(((x1 - x0) / 8).max(1) as usize) {
                let i = ((y.min(self.h - 1) * self.w + x.min(self.w - 1)) * 4) as usize;
                for c in 0..3 { a[c] += self.px[i + 2 - c] as f32; }
                k += 1.0;
            } }
            let a = a.map(|v| v / k);
            let (hi, lo) = (a[0].max(a[1]).max(a[2]), a[0].min(a[1]).min(a[2]));
            let w = if hi > 0.0 { (hi - lo) / hi * 255.0 } else { 0.0 }.max(30.0);
            for c in 0..3 { s[c] += a[c] * w; }
            n += w;
        } }
        [s[0] / n / 255.0, s[1] / n / 255.0, s[2] / n / 255.0, 1.0]
    }
}
fn pt(p: (f32, f32)) -> D2D_POINT_2F { D2D_POINT_2F { x: p.0, y: p.1 } }
#[cfg(test)]
mod cache_test {
    use super::*;
    /// Драйвер видеокарты перезапустился: кисти и переходы от старой не годятся новой.
    #[test]
    fn survives_new_gpu() {
        let st = crate::skins::Look::of(&crate::config::Store::load(), "xmas");
        for n in 0..2 {
            let g = crate::gpu::Gpu::new().unwrap();
            let s = g.surface(None, 200, 100).unwrap();
            let r1 = g.draw(&s, |d| {
                let p = Paint::new(d, &g.d2f, true, &st, (200.0, 100.0), 0.0, 1.0);
                let a = p.arc(r(20.0, 20.0, 60.0, 60.0), 0.0, 240.0);
                p.stroke(&a, [1.0; 4], 6.0);
                p.stroke_grad(&a, (0.0, 0.0), (100.0, 0.0), &[(0.0, [1.0; 4]), (1.0, [1.0, 0.0, 0.0, 1.0])], 4.0);
                p.shade(r(100.0, 10.0, 80.0, 80.0), 8.0, (100.0, 0.0), (180.0, 0.0), &[(0.0, [1.0; 4]), (1.0, [1.0, 0.0, 0.0, 1.0])]);
            });
            assert!(r1.is_ok(), "видеокарта {n}: {r1:?}");
        }
    }
}
