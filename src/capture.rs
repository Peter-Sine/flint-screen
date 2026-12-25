//! Copying the screen, and finding monitors and windows on it.
//!
//! Desktop Duplication delivers the picture with the next screen refresh, where GDI takes about
//! 30 ms, so it goes first, and the wait is long enough to prepare everything else. GDI is the
//! fallback for what it can't do: rotated screens, remote sessions, a lost device.

use crate::canvas::Frame;
use crate::geom::*;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

struct Output {
    out: IDXGIOutput1,
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    area: R,
}

#[derive(Default)]
pub struct Grabber {
    outs: Vec<Output>,
}

fn rect(q: RECT) -> R {
    R::span(
        p(q.left as f32, q.top as f32),
        p(q.right as f32, q.bottom as f32),
    )
}

/// All monitors together.
pub fn virtual_screen() -> R {
    let m = |i| unsafe { GetSystemMetrics(i) } as f32;
    r(
        m(SM_XVIRTUALSCREEN),
        m(SM_YVIRTUALSCREEN),
        m(SM_CXVIRTUALSCREEN),
        m(SM_CYVIRTUALSCREEN),
    )
}

impl Grabber {
    /// Prepare every output. Takes some 50 ms, so do it before it is needed.
    pub fn new() -> Grabber {
        Grabber {
            outs: Self::outputs().unwrap_or_default(),
        }
    }

    fn outputs() -> Result<Vec<Output>> {
        let mut outs = vec![];
        unsafe {
            let f: IDXGIFactory1 = CreateDXGIFactory1()?;
            for i in 0.. {
                let Ok(ad) = f.EnumAdapters1(i) else { break };
                let ad: IDXGIAdapter = ad.cast()?;
                let mut dev_ctx = None;
                for j in 0.. {
                    let Ok(out) = ad.EnumOutputs(j) else { break };
                    let d = out.GetDesc()?;
                    if !d.AttachedToDesktop.as_bool() {
                        continue;
                    }
                    if d.Rotation != DXGI_MODE_ROTATION_IDENTITY
                        && d.Rotation != DXGI_MODE_ROTATION_UNSPECIFIED
                    {
                        return Ok(vec![]);
                    }
                    if dev_ctx.is_none() {
                        let (mut dev, mut ctx) = (None, None);
                        D3D11CreateDevice(
                            &ad,
                            D3D_DRIVER_TYPE_UNKNOWN,
                            HMODULE::default(),
                            D3D11_CREATE_DEVICE_SINGLETHREADED,
                            None,
                            D3D11_SDK_VERSION,
                            Some(&mut dev),
                            None,
                            Some(&mut ctx),
                        )?;
                        dev_ctx = dev.zip(ctx);
                    }
                    let (dev, ctx) = dev_ctx.clone().ok_or(E_FAIL)?;
                    outs.push(Output {
                        out: out.cast()?,
                        dev,
                        ctx,
                        area: rect(d.DesktopCoordinates),
                    });
                }
            }
        }
        Ok(outs)
    }

    /// Ask for the next picture of the screen. There is time to do other things before `finish`.
    pub fn begin(&self) -> Pending {
        let all = virtual_screen();
        let covered = self.outs.iter().fold(R::default(), |a, o| a.union(o.area));
        let mut dups = vec![];
        if !self.outs.is_empty() && covered == all {
            for o in &self.outs {
                match unsafe { o.out.DuplicateOutput(&o.dev) } {
                    Ok(d) => dups.push(d),
                    Err(_) => {
                        dups.clear();
                        break;
                    }
                }
            }
        }
        // Touch the memory now, because the first use of each page is slow
        let mut px = vec![0u32; (all.w * all.h) as usize];
        px.iter_mut().step_by(1024).for_each(|q| *q = 0xff000000);
        Pending { all, dups, px }
    }

    pub fn finish(&self, p: Pending) -> Option<Frame> {
        let all = p.all;
        self.fast(p).or_else(|| gdi(all))
    }

    pub fn fast(&self, w: Pending) -> Option<Frame> {
        let Pending { all, dups, mut px } = w;
        if dups.is_empty() {
            return None;
        }
        let width = all.w as usize;
        for (o, dup) in self.outs.iter().zip(&dups) {
            let (x, y) = ((o.area.x - all.x) as usize, (o.area.y - all.y) as usize);
            o.copy(dup, |j, row| {
                px[(y + j) * width + x..][..row.len()].copy_from_slice(row);
            })
            .ok()?;
        }
        // A black picture means the driver or a protected window refused
        let blank = px.iter().step_by(97).all(|q| q & 0xffffff == 0);
        (!blank).then_some(Frame {
            w: width,
            h: all.h as usize,
            origin: p(all.x, all.y),
            px,
        })
    }
}

/// A capture under way.
pub struct Pending {
    pub all: R,
    dups: Vec<IDXGIOutputDuplication>,
    px: Vec<u32>,
}

impl Output {
    fn copy(&self, dup: &IDXGIOutputDuplication, mut f: impl FnMut(usize, &[u32])) -> Result<()> {
        unsafe {
            let give_up = Instant::now() + Duration::from_millis(60);
            let tex: ID3D11Texture2D = loop {
                let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
                let mut res = None;
                let left = give_up.saturating_duration_since(Instant::now());
                dup.AcquireNextFrame(left.as_millis() as u32, &mut info, &mut res)?;
                // The first one usually comes before the screen was drawn, and is black
                if info.LastPresentTime != 0 {
                    break res.ok_or(E_FAIL)?.cast()?;
                }
                drop(res);
                dup.ReleaseFrame()?;
            };
            let mut d = D3D11_TEXTURE2D_DESC::default();
            tex.GetDesc(&mut d);
            if d.Format != DXGI_FORMAT_B8G8R8A8_UNORM
                || (d.Width, d.Height) != (self.area.w as u32, self.area.h as u32)
            {
                return Err(E_FAIL.into());
            }
            d.Usage = D3D11_USAGE_STAGING;
            d.BindFlags = 0;
            d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            d.MiscFlags = 0;
            let mut copy = None;
            self.dev.CreateTexture2D(&d, None, Some(&mut copy))?;
            let copy = copy.ok_or(E_FAIL)?;
            self.ctx.CopyResource(&copy, &tex);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            for y in 0..d.Height as usize {
                // SAFETY: a mapped texture has Height rows of Width pixels, RowPitch bytes apart
                let row = std::slice::from_raw_parts(
                    (m.pData as *const u8).add(y * m.RowPitch as usize) as *const u32,
                    d.Width as usize,
                );
                f(y, row);
            }
            self.ctx.Unmap(&copy, 0);
            Ok(())
        }
    }
}

impl Grabber {
    /// Give the graphics memory of the last capture back.
    pub fn trim(&self) {
        for o in &self.outs {
            unsafe {
                o.ctx.ClearState();
                o.ctx.Flush();
                if let Ok(d) = o.dev.cast::<IDXGIDevice3>() {
                    d.Trim();
                }
            }
        }
    }
}

pub fn gdi(all: R) -> Option<Frame> {
    let (w, h) = (all.w as i32, all.h as i32);
    let mut px = vec![0u32; (w * h) as usize];
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp.into());
        let (x, y) = (all.x as i32, all.y as i32);
        let ok = BitBlt(mem, 0, 0, w, h, Some(screen), x, y, SRCCOPY).is_ok();
        SelectObject(mem, old);
        let mut info = bitmap_info(w, -h, 32);
        let to = px.as_mut_ptr().cast();
        let n = GetDIBits(mem, bmp, 0, h as u32, Some(to), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        if !ok || n != h {
            return None;
        }
    }
    px.iter_mut().for_each(|q| *q |= 0xff000000);
    Some(Frame {
        w: w as usize,
        h: h as usize,
        origin: p(all.x, all.y),
        px,
    })
}

pub fn bitmap_info(w: i32, h: i32, bits: u16) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: h,
            biPlanes: 1,
            biBitCount: bits,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// The monitor at (or nearest to) a point, and its scale.
pub fn monitor_at(q: P) -> (R, f32) {
    let (all, _, k) = monitor(q);
    (all, k)
}
/// The same without the taskbar.
pub fn work_area_at(q: P) -> (R, f32) {
    let (_, work, k) = monitor(q);
    (work, k)
}
fn monitor(q: P) -> (R, R, f32) {
    unsafe {
        let at = POINT {
            x: q.x as i32,
            y: q.y as i32,
        };
        let m = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(m, &mut info);
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (rect(info.rcMonitor), rect(info.rcWork), x as f32 / 96.0)
    }
}

/// Visible windows, front to back, as they look on screen (without invisible borders).
pub fn windows_on_screen() -> Vec<R> {
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
        unsafe {
            let out = &mut *(out.0 as *mut Vec<R>);
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            if !IsWindowVisible(h).as_bool()
                || IsIconic(h).as_bool()
                || cloaked != 0
                || ex & WS_EX_TRANSPARENT.0 != 0
                || pid == std::process::id()
            {
                return TRUE;
            }
            let mut name = [0u16; 32];
            let n = GetClassNameW(h, &mut name) as usize;
            // Over the desktop itself, offer the whole monitor
            if ["Progman", "WorkerW"].contains(&String::from_utf16_lossy(&name[..n]).as_str()) {
                return TRUE;
            }
            let mut b = RECT::default();
            let size = size_of::<RECT>() as u32;
            let at = (&raw mut b).cast();
            if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, at, size).is_ok() {
                let b = rect(b);
                if b.w > 8.0 && b.h > 8.0 {
                    out.push(b);
                }
            }
            TRUE
        }
    }
    let mut out: Vec<R> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut out as isize)) };
    let all = virtual_screen();
    out.iter_mut().for_each(|b| *b = b.meet(all));
    out
}
