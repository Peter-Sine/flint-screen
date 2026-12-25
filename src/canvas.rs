//! A bitmap in memory that Direct2D and plain pixel loops can both draw on.
//! Drawing coordinates are screen pixels; `origin` is the screen point at the bitmap's top left.

use crate::geom::*;
use crate::image::{self, Image, write_png};
use crate::model::{DASHED, DOTTED};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::*;
use windows_numerics::{Matrix3x2, Vector2};

/// A captured screen: opaque BGRA pixels.
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub origin: P,
    pub px: Vec<u32>,
}

impl Frame {
    pub fn rect(&self) -> R {
        r(self.origin.x, self.origin.y, self.w as f32, self.h as f32)
    }

    /// The same screen with a picture laid on it, larger if the picture reaches beyond it.
    pub fn with(self, img: &Image, at: P) -> Frame {
        let old = self.rect();
        let all = old.union(r(at.x, at.y, img.w as f32, img.h as f32));
        let mut out = self;
        if all != old {
            let (w, h) = (all.w as usize, all.h as usize);
            let (x, y) = ((old.x - all.x) as usize, (old.y - all.y) as usize);
            let mut px = vec![0xff000000; w * h];
            for (i, row) in out.px.chunks_exact(out.w).enumerate() {
                px[(y + i) * w + x..][..out.w].copy_from_slice(row);
            }
            out = Frame {
                w,
                h,
                origin: p(all.x, all.y),
                px,
            };
        }
        let (x, y) = ((at.x - all.x) as usize, (at.y - all.y) as usize);
        for (i, row) in img.px.chunks_exact(img.w).enumerate() {
            out.px[(y + i) * out.w + x..][..img.w].copy_from_slice(row);
        }
        out
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Drawing factories, shared by every canvas. Created once at start.
pub struct Gfx {
    d2d: ID2D1Factory,
    dw: IDWriteFactory,
    pub wic: IWICImagingFactory,
    faces: [HSTRING; 2],
    formats: RefCell<HashMap<(u32, bool, Align), IDWriteTextFormat>>,
}

impl Gfx {
    pub fn new() -> Result<Rc<Gfx>> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut fonts = None;
            dw.GetSystemFontCollection(&mut fonts, false)?;
            let fonts = fonts.ok_or(E_FAIL)?;
            let face = |name: &str| {
                let (mut i, mut found) = (0, BOOL(0));
                let name = HSTRING::from(name);
                let ok = fonts.FindFamilyName(&name, &mut i, &mut found).is_ok();
                if ok && found.as_bool() {
                    name
                } else {
                    HSTRING::from("Segoe UI")
                }
            };
            Ok(Rc::new(Gfx {
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                wic: image::factory()?,
                faces: [
                    face("Segoe UI Variable Text"),
                    face("Segoe UI Variable Display"),
                ],
                dw,
                formats: RefCell::default(),
            }))
        }
    }

    fn format(&self, size: f32, bold: bool, align: Align) -> Result<IDWriteTextFormat> {
        let key = ((size * 4.0) as u32, bold, align);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Ok(f.clone());
        }
        let f = unsafe {
            let f = self.dw.CreateTextFormat(
                &self.faces[usize::from(bold)],
                None,
                if bold {
                    DWRITE_FONT_WEIGHT_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_NORMAL
                },
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("en-us"),
            )?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            f
        };
        self.formats.borrow_mut().insert(key, f.clone());
        Ok(f)
    }

    /// Width and height of one line of text.
    pub fn measure(&self, s: &str, size: f32, bold: bool) -> P {
        let go = || unsafe {
            let u: Vec<u16> = s.encode_utf16().collect();
            let f = self.format(size, bold, Align::Left)?;
            let l = self.dw.CreateTextLayout(&u, &f, 1e5, 1e5)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            l.GetMetrics(&mut m)?;
            Ok::<P, Error>(p(m.widthIncludingTrailingWhitespace, m.height))
        };
        go().unwrap_or_default()
    }
}

pub struct Canvas {
    pub gfx: Rc<Gfx>,
    pub w: usize,
    pub h: usize,
    pub origin: P,
    pub bmp: IWICBitmap,
    rt: ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
    clips: Vec<R>,
}

fn v(q: P) -> Vector2 {
    Vector2 { x: q.x, y: q.y }
}
fn rf(b: R) -> D2D_RECT_F {
    D2D_RECT_F {
        left: b.x,
        top: b.y,
        right: b.right(),
        bottom: b.bottom(),
    }
}
fn rgba(c: u32, a: f32) -> D2D1_COLOR_F {
    let f = |s: u32| ((c >> s) & 255) as f32 / 255.0;
    D2D1_COLOR_F {
        r: f(16),
        g: f(8),
        b: f(0),
        a,
    }
}

impl Canvas {
    pub fn new(gfx: &Rc<Gfx>, area: R) -> Result<Canvas> {
        let (w, h) = (area.w.max(1.0) as usize, area.h.max(1.0) as usize);
        unsafe {
            let bmp = gfx.wic.CreateBitmap(
                w as u32,
                h as u32,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
            )?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = gfx.d2d.CreateWicBitmapRenderTarget(&bmp, &props)?;
            let brush = rt.CreateSolidColorBrush(&rgba(0, 1.0), None)?;
            rt.SetTransform(&Matrix3x2::translation(-area.x, -area.y));
            Ok(Canvas {
                gfx: gfx.clone(),
                w,
                h,
                origin: p(area.x, area.y),
                bmp,
                rt,
                brush,
                clips: vec![],
            })
        }
    }

    pub fn rect(&self) -> R {
        r(self.origin.x, self.origin.y, self.w as f32, self.h as f32)
    }

    /// Draw inside `clip` only.
    pub fn draw(&mut self, clip: R, f: impl FnOnce(&mut Canvas)) {
        unsafe { self.rt.BeginDraw() };
        self.clip(clip, f);
        unsafe {
            let _ = self.rt.EndDraw(None, None);
        }
    }

    pub fn clip(&mut self, c: R, f: impl FnOnce(&mut Canvas)) {
        let c = self.clips.last().map_or(c, |o| o.meet(c)).outward();
        self.push(c);
        self.clips.push(c);
        f(self);
        self.clips.pop();
        unsafe { self.rt.PopAxisAlignedClip() };
    }
    fn push(&self, c: R) {
        unsafe {
            self.rt
                .PushAxisAlignedClip(&rf(c), D2D1_ANTIALIAS_MODE_ALIASED)
        };
    }

    /// Whether anything in `b` would show with the current clip.
    pub fn shows(&self, b: R) -> bool {
        self.clips.last().is_none_or(|c| c.touches(b))
    }

    /// Work on the pixels of `area` directly, one row at a time: `f(x, y, row)` in screen pixels.
    pub fn rows(&mut self, area: R, mut f: impl FnMut(usize, usize, &mut [u32])) {
        let area = self.clips.last().map_or(area, |c| c.meet(area));
        let b = area.outward().meet(self.rect());
        if b.is_empty() {
            return;
        }
        let open = !self.clips.is_empty();
        unsafe {
            if open {
                for _ in &self.clips {
                    self.rt.PopAxisAlignedClip();
                }
                let _ = self.rt.EndDraw(None, None);
            }
            let at = WICRect {
                X: (b.x - self.origin.x) as i32,
                Y: (b.y - self.origin.y) as i32,
                Width: b.w as i32,
                Height: b.h as i32,
            };
            if let Ok(lock) = self
                .bmp
                .Lock(&at, (WICBitmapLockRead.0 | WICBitmapLockWrite.0) as u32)
            {
                let (mut n, mut data) = (0, std::ptr::null_mut());
                if let (Ok(stride), Ok(())) =
                    (lock.GetStride(), lock.GetDataPointer(&mut n, &mut data))
                {
                    for y in 0..b.h as usize {
                        // SAFETY: the lock covers b.w x b.h 32-bit pixels at this stride
                        let row = std::slice::from_raw_parts_mut(
                            data.add(y * stride as usize) as *mut u32,
                            b.w as usize,
                        );
                        f(
                            (b.x - self.origin.x) as usize,
                            (b.y - self.origin.y) as usize + y,
                            row,
                        );
                    }
                }
            }
            if open {
                self.rt.BeginDraw();
                for c in &self.clips {
                    self.push(*c);
                }
            }
        }
    }

    fn ink(&self, c: u32, a: f32) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&rgba(c, a)) };
        &self.brush
    }

    /// Draw a group at one opacity, so its overlapping parts don't show through each other.
    pub fn group(&mut self, area: R, opacity: f32, f: impl FnOnce(&mut Canvas)) {
        if opacity >= 0.995 {
            return f(self);
        }
        unsafe {
            let params = D2D1_LAYER_PARAMETERS {
                contentBounds: rf(area),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity,
                ..Default::default()
            };
            self.rt.PushLayer(&params, None);
            f(self);
            self.rt.PopLayer();
        }
    }

    pub fn fill(&self, b: R, c: u32, a: f32) {
        let q = self.ink(c, a);
        unsafe { self.rt.FillRectangle(&rf(b), q) };
    }
    pub fn frame(&self, b: R, w: f32, c: u32, a: f32) {
        let q = self.ink(c, a);
        unsafe { self.rt.DrawRectangle(&rf(b), q, w, None) };
    }
    pub fn round(&self, b: R, radius: f32, c: u32, a: f32) {
        let q = self.ink(c, a);
        let rr = D2D1_ROUNDED_RECT {
            rect: rf(b),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe { self.rt.FillRoundedRectangle(&rr, q) };
    }
    /// A white panel with a soft shadow.
    pub fn panel(&self, b: R, radius: f32, k: f32) {
        for i in (1..=6).rev() {
            let m = i as f32 * 2.0 * k;
            self.round(b.grow(m).shift(p(0.0, 3.0 * k)), radius + m, 0, 0.045);
        }
        self.round(b, radius, 0xffffff, 1.0);
    }
    pub fn dot(&self, c: P, radius: f32, color: u32, a: f32) {
        let q = self.ink(color, a);
        let e = D2D1_ELLIPSE {
            point: v(c),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe { self.rt.FillEllipse(&e, q) };
    }
    pub fn circle(&self, c: P, radius: f32, w: f32, color: u32, a: f32) {
        let q = self.ink(color, a);
        let e = D2D1_ELLIPSE {
            point: v(c),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe { self.rt.DrawEllipse(&e, q, w, None) };
    }

    fn style(&self, w: f32, line: usize, round: bool, k: f32) -> Option<ID2D1StrokeStyle> {
        let cap = if line == DOTTED || round && line != DASHED {
            D2D1_CAP_STYLE_ROUND
        } else {
            D2D1_CAP_STYLE_FLAT
        };
        // Direct2D measures dashes in stroke widths
        let dashes: &[f32] = match line {
            DASHED => &[(w * 2.6 + 3.0 * k) / w, (w * 1.5 + 3.0 * k) / w],
            DOTTED => &[0.0, (w * 2.0 + k) / w],
            _ => &[],
        };
        let props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: cap,
            endCap: cap,
            dashCap: cap,
            lineJoin: if round {
                D2D1_LINE_JOIN_ROUND
            } else {
                D2D1_LINE_JOIN_MITER
            },
            miterLimit: 10.0,
            dashStyle: if dashes.is_empty() {
                D2D1_DASH_STYLE_SOLID
            } else {
                D2D1_DASH_STYLE_CUSTOM
            },
            dashOffset: 0.0,
        };
        let dashes = (!dashes.is_empty()).then_some(dashes);
        unsafe { self.gfx.d2d.CreateStrokeStyle(&props, dashes).ok() }
    }

    fn geometry(&self, build: impl FnOnce(&ID2D1GeometrySink)) -> Option<ID2D1PathGeometry> {
        unsafe {
            let g = self.gfx.d2d.CreatePathGeometry().ok()?;
            let s = g.Open().ok()?;
            s.SetFillMode(D2D1_FILL_MODE_WINDING);
            build(&s);
            s.Close().ok()?;
            Some(g)
        }
    }
    fn poly(&self, pts: &[P], closed: bool) -> Option<ID2D1PathGeometry> {
        if pts.len() < 2 {
            return None;
        }
        self.geometry(|s| unsafe {
            s.BeginFigure(v(pts[0]), D2D1_FIGURE_BEGIN_FILLED);
            for q in &pts[1..] {
                s.AddLine(v(*q));
            }
            s.EndFigure(if closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
        })
    }
    pub fn fill_poly(&self, pts: &[P], c: u32, a: f32) {
        if let Some(g) = self.poly(pts, true) {
            let q = self.ink(c, a);
            unsafe { self.rt.FillGeometry(&g, q, None) };
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn stroke(
        &self,
        pts: &[P],
        closed: bool,
        w: f32,
        line: usize,
        round: bool,
        k: f32,
        c: u32,
        a: f32,
    ) {
        if let Some(g) = self.poly(pts, closed) {
            let st = self.style(w, line, round, k);
            let q = self.ink(c, a);
            unsafe { self.rt.DrawGeometry(&g, q, w, st.as_ref()) };
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(&self, s: &str, at: P, size: f32, bold: bool, align: Align, c: u32, a: f32) {
        let u: Vec<u16> = s.encode_utf16().collect();
        let Ok(f) = self.gfx.format(size, bold, align) else {
            return;
        };
        let x = match align {
            Align::Left => at.x,
            Align::Center => at.x - 2000.0,
            Align::Right => at.x - 4000.0,
        };
        let q = self.ink(c, a);
        unsafe {
            self.rt.DrawText(
                &u,
                &f,
                &rf(r(x, at.y, 4000.0, 4000.0)),
                q,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            )
        };
    }
    /// Text centred vertically on `at.y`.
    pub fn label(&self, s: &str, at: P, size: f32, bold: bool, align: Align, c: u32) {
        let h = self.gfx.measure(s, size, bold).y;
        self.text(s, p(at.x, at.y - h / 2.0), size, bold, align, c, 1.0);
    }

    /// An SVG path (M L H V C A Z, either case) scaled by `k` with its 24x24 box centred on `at`.
    #[allow(clippy::too_many_arguments)]
    pub fn svg(&self, d: &str, at: P, k: f32, fill: f32, w: f32, line: usize, c: u32, a: f32) {
        let o = at - p(12.0, 12.0) * k;
        let Some(g) = self.geometry(|s| svg_figures(d, |q| v(o + q * k), k, s)) else {
            return;
        };
        unsafe {
            if fill > 0.0 {
                let q = self.ink(c, a * fill);
                self.rt.FillGeometry(&g, q, None);
            }
            if w > 0.0 {
                let st = self.style(w * k, line, true, 0.4 * k);
                let q = self.ink(c, a);
                self.rt.DrawGeometry(&g, q, w * k, st.as_ref());
            }
        }
    }

    pub fn save_png(&self, path: &str) -> Result<()> {
        write_png(&self.gfx.wic, &self.bmp.cast()?, path)
    }

    /// The pixels, to use without the canvas.
    pub fn image(&mut self) -> Image {
        let mut px = Vec::with_capacity(self.w * self.h);
        self.rows(self.rect(), |_, _, row| px.extend_from_slice(row));
        Image {
            w: self.w,
            h: self.h,
            px,
        }
    }
    /// Put an image down with its top left corner at `at`, cut off at the edges.
    pub fn put(&mut self, img: &Image, at: P) {
        let o = self.origin;
        let (dx, dy) = ((at.x - o.x) as i32, (at.y - o.y) as i32);
        let area = r(at.x, at.y, img.w as f32, img.h as f32);
        self.rows(area, |x, y, row| {
            let (sx, sy) = ((x as i32 - dx) as usize, (y as i32 - dy) as usize);
            row.copy_from_slice(&img.px[sy * img.w + sx..][..row.len()]);
        });
    }
}

fn svg_figures(d: &str, at: impl Fn(P) -> Vector2, k: f32, s: &ID2D1GeometrySink) {
    let mut toks: Vec<(u8, Vec<f32>)> = vec![];
    let b = d.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let ch = b[i];
        if ch.is_ascii_alphabetic() {
            toks.push((ch, vec![]));
            i += 1;
        } else if ch == b' ' || ch == b',' {
            i += 1;
        } else {
            let start = i;
            i += 1;
            let mut dot = ch == b'.';
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' && !dot) {
                dot |= b[i] == b'.';
                i += 1;
            }
            if let (Some(t), Ok(n)) = (toks.last_mut(), d[start..i].parse()) {
                t.1.push(n);
            }
        }
    }
    let (mut q, mut first, mut open) = (P::default(), P::default(), false);
    let end = |open: &mut bool, how| {
        if *open {
            unsafe { s.EndFigure(how) };
        }
        *open = false;
    };
    for (cmd, n) in toks {
        let base = |q: P| {
            if cmd.is_ascii_lowercase() {
                q
            } else {
                P::default()
            }
        };
        let size = match cmd.to_ascii_uppercase() {
            b'H' | b'V' => 1,
            b'C' => 6,
            b'A' => 7,
            _ => 2,
        };
        if cmd.eq_ignore_ascii_case(&b'z') {
            end(&mut open, D2D1_FIGURE_END_CLOSED);
            q = first;
        }
        for (j, a) in n.chunks_exact(size).enumerate() {
            let o = base(q);
            if !open && !cmd.eq_ignore_ascii_case(&b'm') {
                unsafe { s.BeginFigure(at(q), D2D1_FIGURE_BEGIN_FILLED) };
                open = true;
            }
            match cmd.to_ascii_uppercase() {
                b'M' if j == 0 => {
                    end(&mut open, D2D1_FIGURE_END_OPEN);
                    q = o + p(a[0], a[1]);
                    first = q;
                    unsafe { s.BeginFigure(at(q), D2D1_FIGURE_BEGIN_FILLED) };
                    open = true;
                    continue;
                }
                b'H' => q = p(o.x + a[0], q.y),
                b'V' => q = p(q.x, o.y + a[0]),
                b'C' => {
                    q = o + p(a[4], a[5]);
                    let z = D2D1_BEZIER_SEGMENT {
                        point1: at(o + p(a[0], a[1])),
                        point2: at(o + p(a[2], a[3])),
                        point3: at(q),
                    };
                    unsafe { s.AddBezier(&z) };
                    continue;
                }
                b'A' => {
                    q = o + p(a[5], a[6]);
                    let z = D2D1_ARC_SEGMENT {
                        point: at(q),
                        size: D2D_SIZE_F {
                            width: a[0] * k,
                            height: a[1] * k,
                        },
                        rotationAngle: a[2],
                        sweepDirection: if a[4] != 0.0 {
                            D2D1_SWEEP_DIRECTION_CLOCKWISE
                        } else {
                            D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                        },
                        arcSize: if a[3] != 0.0 {
                            D2D1_ARC_SIZE_LARGE
                        } else {
                            D2D1_ARC_SIZE_SMALL
                        },
                    };
                    unsafe { s.AddArc(&z) };
                    continue;
                }
                _ => q = o + p(a[0], a[1]),
            }
            unsafe { s.AddLine(at(q)) };
        }
    }
    end(&mut open, D2D1_FIGURE_END_OPEN);
}
