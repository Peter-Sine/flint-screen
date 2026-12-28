//! From the screen to the video file. The graphics chip does nearly all of it: it holds the
//! picture of the screen, cuts the area out, turns it into the colors of video and encodes it.

use crate::geom::*;
use crate::image::{self, Image};
use crate::sink::{SECOND, Sink, length, repack};
use crate::sound::{self, Levels};
use std::collections::VecDeque;
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Performance::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::Direct3D11::*;
use windows::Win32::System::WinRT::Graphics::Capture::*;
use windows::core::*;

/// The clock everything is measured with, in the steps of video files.
pub fn now() -> i64 {
    let (mut count, mut each) = (0, 0);
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut each);
    }
    (i128::from(count) * i128::from(SECOND) / i128::from(each.max(1))) as i64
}

/// Where in the film a moment belongs. The film stands still during pauses.
#[derive(Clone, Debug, Default)]
pub struct Clock {
    start: i64,
    /// From, to. The last one lasts forever until it is over.
    pauses: Vec<(i64, i64)>,
}
impl Clock {
    fn new(start: i64) -> Clock {
        Clock {
            start,
            pauses: vec![],
        }
    }
    fn pause(&mut self, t: i64) {
        self.pauses.push((t, i64::MAX));
    }
    fn go_on(&mut self, t: i64) {
        if let Some(p) = self.pauses.last_mut() {
            p.1 = t.max(p.0);
        }
    }
    /// None before the start and in a pause.
    pub fn film_time(&self, t: i64) -> Option<i64> {
        let paused = self.pauses.iter().any(|p| (p.0..p.1).contains(&t));
        (t >= self.start && !paused).then(|| self.elapsed(t))
    }
    /// How long the film is at this moment.
    pub fn elapsed(&self, t: i64) -> i64 {
        let before = |p: &&(i64, i64)| p.0 < t;
        let lost: i64 = (self.pauses.iter().filter(before))
            .map(|p| p.1.min(t) - p.0)
            .sum();
        t - self.start - lost
    }
    /// The moment at which the film gets this long, without another pause.
    fn moment(&self, length: i64) -> i64 {
        let lost: i64 = self.pauses.iter().map(|p| p.1 - p.0).sum();
        self.start + length + lost
    }
}

/// What the pictures and the sound have in common.
pub struct Film {
    /// There a moment after the first picture, or seconds: what comes before that has to wait.
    sink: OnceLock<Sink>,
    /// There won't be one.
    failed: AtomicBool,
    clock: Mutex<Clock>,
    /// How long it became, and when that was clear.
    end: Mutex<Option<(i64, i64)>>,
}
impl Film {
    pub fn sink(&self) -> Option<&Sink> {
        self.sink.get()
    }
    pub fn failed(&self) -> bool {
        self.failed.load(Relaxed)
    }
    pub fn clock(&self) -> MutexGuard<'_, Clock> {
        self.clock.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn end(&self) -> Option<(i64, i64)> {
        *self.end.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What the controls and the recording tell each other.
#[derive(Default)]
pub struct Shared {
    pub levels: Levels,
    pub paused: AtomicBool,
    pub stop: AtomicBool,
    /// How long the film is.
    pub time: AtomicI64,
}
/// What to record.
pub struct Order {
    pub area: R,
    pub fps: u32,
    pub files: Files,
}
#[derive(Clone)]
pub struct Files {
    /// While recording.
    pub part: PathBuf,
    /// Repacked, but not complete yet.
    pub whole: PathBuf,
    pub done: PathBuf,
    pub thumb: PathBuf,
    pub thumb_size: P,
}

/// The largest pictures every encoder and player can handle. Larger areas become smaller.
const MOST: P = p(4096.0, 2304.0);
/// Pictures the encoder may still be reading after they were given to it.
const READING: usize = 16;
/// What pictures may take while they wait for the encoder, in bytes.
const WAITING: usize = 400 << 20;

/// One monitor, and the graphics chip it is connected to.
struct Screen {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    manager: IMFDXGIDeviceManager,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    area: R,
}

impl Screen {
    fn new(at: P) -> Result<Screen> {
        unsafe {
            let (monitor, adapter, area) = find(at)?;
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
            let (mut dev, mut ctx) = (None, None);
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                flags,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            )?;
            let (dev, ctx) = dev.zip(ctx).ok_or(E_FAIL)?;
            // The encoder works on its own threads
            let _ = (dev.cast::<ID3D11Multithread>()?).SetMultithreadProtected(true);
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager: IMFDXGIDeviceManager = manager.ok_or(E_FAIL)?;
            manager.ResetDevice(&dev, token)?;

            let item: GraphicsCaptureItem =
                factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?
                    .CreateForMonitor(monitor)?;
            let own: IDirect3DDevice =
                CreateDirect3D11DeviceFromDXGIDevice(&dev.cast::<IDXGIDevice>()?)?.cast()?;
            let format = DirectXPixelFormat::B8G8R8A8UIntNormalized;
            let size = item.Size()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&own, format, 3, size)?;
            let session = pool.CreateCaptureSession(&item)?;
            // Without the yellow frame of Windows; there is one of our own
            let _ = session.SetIsBorderRequired(false);
            Ok(Screen {
                dev,
                ctx,
                manager,
                pool,
                session,
                area,
            })
        }
    }
    /// The newest picture since the last call, and when it was shown.
    fn next(&self) -> Option<(ID3D11Texture2D, Direct3D11CaptureFrame, i64)> {
        let mut last = None;
        while let Ok(f) = self.pool.TryGetNextFrame() {
            last = Some(f);
        }
        let f = last?;
        let time = f.SystemRelativeTime().ok()?;
        let from: IDirect3DDxgiInterfaceAccess = f.Surface().ok()?.cast().ok()?;
        let texture = unsafe { from.GetInterface() }.ok()?;
        Some((texture, f, time.duration))
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

fn find(at: P) -> Result<(HMONITOR, IDXGIAdapter1, R)> {
    unsafe {
        let at = POINT {
            x: at.x as i32,
            y: at.y as i32,
        };
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let f: IDXGIFactory1 = CreateDXGIFactory1()?;
        for i in 0.. {
            let a = f.EnumAdapters1(i)?;
            for j in 0.. {
                let Ok(o) = a.EnumOutputs(j) else { break };
                let d = o.GetDesc()?;
                let q = d.DesktopCoordinates;
                if d.Monitor == monitor {
                    let (left, top) = (q.left as f32, q.top as f32);
                    let end = p(q.right as f32, q.bottom as f32);
                    return Ok((monitor, a, R::span(p(left, top), end)));
                }
            }
        }
    }
    Err(E_FAIL.into())
}

/// The size of the pictures for an area. Video needs even numbers.
fn size_for(area: R) -> (u32, u32) {
    let k = (MOST.x / area.w).min(MOST.y / area.h).min(1.0);
    let even = |v: f32| ((v * k) as u32 & !1).max(2);
    (even(area.w), even(area.h))
}

/// Cuts the area out and turns it into the colors of video.
struct Cutter {
    dev: ID3D11VideoDevice,
    ctx: ID3D11VideoContext1,
    parts: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    size: (u32, u32),
    textures: ID3D11Device,
    /// All that are in the film and may still be in use, oldest first.
    shown: VecDeque<Arc<Cut>>,
}
/// A picture in the colors of video.
struct Cut {
    texture: ID3D11Texture2D,
    view: ID3D11VideoProcessorOutputView,
    buffer: IMFMediaBuffer,
}
// SAFETY: the graphics device is protected for use from several threads, and buffers are made for it
unsafe impl Send for Cut {}
unsafe impl Sync for Cut {}

/// Whether the film gets a new picture at step `n`, while so many are waiting of as many as there is
/// room for. The fuller it is the fewer there are, so a film that has to wait for long gets less
/// smooth, but never stops and never takes more memory.
fn is_turn(n: i64, waiting: usize, room: usize) -> bool {
    match waiting * 8 / room.max(1) {
        0..4 => true,
        4..6 => n % 2 == 0,
        6..8 => n % 4 == 0,
        _ => false,
    }
}
impl Cutter {
    /// `area` within the picture of the screen.
    fn new(s: &Screen, area: R, (w, h): (u32, u32)) -> Result<Cutter> {
        unsafe {
            let (dev, ctx): (ID3D11VideoDevice, ID3D11VideoContext1) =
                (s.dev.cast()?, s.ctx.cast()?);
            let rate = DXGI_RATIONAL {
                Numerator: 60,
                Denominator: 1,
            };
            let parts =
                dev.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                    InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                    InputWidth: s.area.w as u32,
                    InputHeight: s.area.h as u32,
                    OutputWidth: w,
                    OutputHeight: h,
                    InputFrameRate: rate,
                    OutputFrameRate: rate,
                    Usage: D3D11_VIDEO_USAGE_OPTIMAL_QUALITY,
                })?;
            let vp = dev.CreateVideoProcessor(&parts, 0)?;
            let (left, top) = (area.x as i32, area.y as i32);
            // At its own size an odd area loses its last row, rather than being squeezed
            let scaled = w + 1 < area.w as u32 || h + 1 < area.h as u32;
            let (cw, ch) = match scaled {
                true => (area.w as i32, area.h as i32),
                false => (w as i32, h as i32),
            };
            let from = RECT {
                left,
                top,
                right: left + cw,
                bottom: top + ch,
            };
            ctx.VideoProcessorSetStreamSourceRect(&vp, 0, true, Some(&from));
            ctx.VideoProcessorSetStreamColorSpace1(&vp, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            let video = DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709;
            ctx.VideoProcessorSetOutputColorSpace1(&vp, video);
            // Drivers like to "improve" films
            ctx.VideoProcessorSetStreamAutoProcessingMode(&vp, 0, false);
            Ok(Cutter {
                dev,
                ctx,
                parts,
                processor: vp,
                size: (w, h),
                textures: s.dev.clone(),
                shown: VecDeque::new(),
            })
        }
    }
    /// The oldest ones, up to here, are with the encoder.
    fn given(&self) -> usize {
        let given = |c: &&Arc<Cut>| Arc::strong_count(c) == 1;
        self.shown.iter().take_while(given).count()
    }
    fn is_turn(&self, n: i64) -> bool {
        let each = (self.size.0 * self.size.1) as usize * 3 / 2;
        is_turn(n, self.shown.len() - self.given(), WAITING / each)
    }
    /// It is in the film now, and must not be changed until the encoder has read it.
    fn show(&mut self, c: Cut) -> Arc<Cut> {
        let c = Arc::new(c);
        self.shown.push_back(c.clone());
        c
    }
    fn texture(&mut self) -> Result<(ID3D11Texture2D, ID3D11VideoProcessorOutputView)> {
        let mut old = None;
        while self.given() > READING {
            old = self.shown.pop_front().and_then(Arc::into_inner);
        }
        if let Some(c) = old {
            return Ok((c.texture, c.view));
        }
        unsafe {
            let d = D3D11_TEXTURE2D_DESC {
                Width: self.size.0,
                Height: self.size.1,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_NV12,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let (mut t, mut v) = (None, None);
            self.textures.CreateTexture2D(&d, None, Some(&mut t))?;
            let t = t.ok_or(E_FAIL)?;
            let d = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            (self.dev).CreateVideoProcessorOutputView(&t, &self.parts, &d, Some(&mut v))?;
            Ok((t, v.ok_or(E_FAIL)?))
        }
    }
    /// The area of the screen, instead of one that was never shown if there is one.
    fn cut(&mut self, screen: &ID3D11Texture2D, instead: Option<Cut>) -> Result<Cut> {
        let (texture, view) = match instead {
            Some(c) => (c.texture, c.view),
            None => self.texture()?,
        };
        unsafe {
            let d = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            let mut from = None;
            (self.dev).CreateVideoProcessorInputView(screen, &self.parts, &d, Some(&mut from))?;
            let mut stream = [D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: ManuallyDrop::new(from),
                ..Default::default()
            }];
            let done = (self.ctx).VideoProcessorBlt(&self.processor, &view, 0, &stream);
            ManuallyDrop::drop(&mut stream[0].pInputSurface);
            done?;
            let b = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &texture, 0, false)?;
            b.SetCurrentLength(b.cast::<IMF2DBuffer>()?.GetContiguousLength()?)?;
            Ok(Cut {
                texture,
                view,
                buffer: b,
            })
        }
    }
}

/// The pixels of `area` within the picture of the screen.
fn pixels(s: &Screen, from: &ID3D11Texture2D, area: R) -> Result<Image> {
    unsafe {
        let mut d = D3D11_TEXTURE2D_DESC::default();
        from.GetDesc(&mut d);
        let (w, h) = (area.w as usize, area.h as usize);
        (d.Width, d.Height) = (w as u32, h as u32);
        d.Usage = D3D11_USAGE_STAGING;
        d.BindFlags = 0;
        d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        d.MiscFlags = 0;
        let mut copy = None;
        s.dev.CreateTexture2D(&d, None, Some(&mut copy))?;
        let copy = copy.ok_or(E_FAIL)?;
        let part = D3D11_BOX {
            left: area.x as u32,
            top: area.y as u32,
            front: 0,
            right: area.right() as u32,
            bottom: area.bottom() as u32,
            back: 1,
        };
        (s.ctx).CopySubresourceRegion(&copy, 0, 0, 0, 0, from, 0, Some(&part));
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        s.ctx.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            // SAFETY: a mapped texture has h rows of w pixels, RowPitch bytes apart
            let row = (m.pData as *const u8).add(y * m.RowPitch as usize);
            px.extend_from_slice(std::slice::from_raw_parts(row.cast::<u32>(), w));
        }
        s.ctx.Unmap(&copy, 0);
        px.iter_mut().for_each(|q| *q |= 0xff000000);
        Ok(Image { w, h, px })
    }
}

/// A timer that wakes up within a millisecond.
struct Alarm(HANDLE);
impl Alarm {
    fn new() -> Result<Alarm> {
        let exact = CREATE_WAITABLE_TIMER_HIGH_RESOLUTION;
        let t = unsafe { CreateWaitableTimerExW(None, None, exact, TIMER_ALL_ACCESS.0)? };
        Ok(Alarm(t))
    }
    fn wait_until(&self, t: i64) {
        let left = t - now();
        if left > 0 {
            unsafe {
                let _ = SetWaitableTimer(self.0, &-left, 0, None, None, false);
                WaitForSingleObject(self.0, 1000);
            }
        }
    }
}
impl Drop for Alarm {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// How it went.
pub enum End {
    /// Nothing was recorded.
    Nothing,
    Done,
    /// It ended early, but what there is was saved.
    Cut(Error),
    Failed(Error),
}

/// Get ready, probably for the monitor at `at`, then record as soon as there is an order. `started`
/// is called with the first picture.
pub fn run(at: P, shared: &Arc<Shared>, orders: &Receiver<Order>, started: impl Fn()) -> End {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Err(why) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
            return End::Failed(why);
        }
    }
    // Listens before there is a film, to show how loud it is
    let (films, all) = channel();
    let s = shared.clone();
    let listener = std::thread::spawn(move || sound::run(&s.levels, &all));
    let mut screen = Screen::new(at);
    // Not waited for: until there is an encoder the pictures and the sound are kept
    let warm = screen.as_ref().ok().map(|s| {
        let m = Manager(s.manager.clone());
        std::thread::spawn(move || m.warm_up())
    });
    let Ok(order) = orders.recv() else {
        return End::Nothing;
    };
    let asked = now();
    let center = order.area.center();
    if !screen.as_ref().is_ok_and(|s| s.area.has(center)) {
        screen = Screen::new(center);
    }
    let size = size_for(order.area);
    let made = screen.and_then(|s| {
        let area = order.area.shift(p(-s.area.x, -s.area.y));
        let cutter = Cutter::new(&s, area, size)?;
        s.session.StartCapture()?;
        Ok((s, area, cutter))
    });
    let (screen, area, cutter) = match made {
        Ok(m) => m,
        Err(why) => return End::Failed(why),
    };
    let film = Arc::new(Film {
        sink: OnceLock::new(),
        failed: AtomicBool::new(false),
        clock: Mutex::default(),
        end: Mutex::default(),
    });
    let (cuts, waiting) = channel();
    let writer = {
        let (m, f) = (Manager(screen.manager.clone()), film.clone());
        let (part, fps) = (order.files.part.clone(), order.fps);
        std::thread::spawn(move || {
            if let Some(w) = warm {
                let _ = w.join();
            }
            let done = m.write(&f, &part, size, fps, &waiting);
            f.failed.store(done.is_err(), Relaxed);
            done
        })
    };
    let (count, why) = pictures(
        &screen,
        area,
        cutter,
        &film,
        &order,
        shared,
        asked,
        cuts,
        || {
            let _ = films.send(film.clone());
            started();
        },
    );
    // Everything that was still waiting
    let written = writer.join().unwrap_or(Err(E_FAIL.into()));
    let why = written.err().or(why);
    if count > 0 {
        // It writes the end of the sound
        let _ = listener.join();
    }
    drop(screen);
    let closed = film.sink().map_or(Ok(()), Sink::finish);
    drop(film);
    if count == 0 {
        let _ = std::fs::remove_file(&order.files.part);
        return why.map_or(End::Nothing, End::Failed);
    }
    let used = shared.levels.used.load(Relaxed);
    match finish(&order.files, used) {
        Err(e) => End::Failed(why.unwrap_or(e)),
        Ok(()) => match why.or(closed.err()) {
            Some(why) => End::Cut(why),
            None => End::Done,
        },
    }
}

/// How the encoder gets to the graphics chip.
struct Manager(IMFDXGIDeviceManager);
// SAFETY: it is made to share a device between threads
unsafe impl Send for Manager {}
impl Manager {
    /// The first encoder of a process can take seconds, because Windows loads the drivers of every
    /// graphics chip for it. The next ones are quick.
    fn warm_up(self) {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // Always the same name: closing the program in the middle leaves it behind, but only once
        let file = std::env::temp_dir().join("flintscreen-warm-up.mp4");
        let _ = Sink::new(&file, (1280, 720), 30, &self.0, true);
        let _ = std::fs::remove_file(file);
    }

    /// Make the encoder, then give it all pictures as they come.
    fn write(
        self,
        film: &Film,
        file: &Path,
        size: (u32, u32),
        fps: u32,
        cuts: &Receiver<Arc<Cut>>,
    ) -> Result<()> {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // Some encoders in hardware refuse small or odd shapes
        let made = Sink::new(file, size, fps, &self.0, true);
        let made = made.or_else(|_| Sink::new(file, size, fps, &self.0, false))?;
        let sink = film.sink.get_or_init(|| made);
        let step = SECOND / i64::from(fps);
        for (n, c) in (0..).zip(cuts) {
            sink.picture(&c.buffer, n * step, step)?;
        }
        Ok(())
    }
}

/// Make an ordinary video of what was recorded. If that is not possible the recorded file is good
/// enough: most programs can play it.
pub fn finish(files: &Files, sound: bool) -> Result<()> {
    let made = repack(&files.part, &files.whole, sound);
    let from = match made {
        Ok(n) if n > 0 => &files.whole,
        Err(_) if length(&files.part).is_some() => &files.part,
        // Not a single picture
        _ => {
            for f in [&files.part, &files.whole] {
                let _ = std::fs::remove_file(f);
            }
            return Err(E_FAIL.into());
        }
    };
    if let Some(dir) = files.done.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::rename(from, &files.done).is_err() {
        // Another drive
        std::fs::copy(from, &files.done).map_err(io)?;
    }
    for f in [&files.part, &files.whole] {
        let _ = std::fs::remove_file(f);
    }
    Ok(())
}
fn io(e: std::io::Error) -> Error {
    let code = WIN32_ERROR(e.raw_os_error().unwrap_or(0) as u32);
    code.to_hresult().into()
}

/// Write one picture at every step, a new one or the same again, until told to stop. Says how
/// many there were, and what went wrong if anything did.
#[allow(clippy::too_many_arguments)]
fn pictures(
    screen: &Screen,
    area: R,
    mut cutter: Cutter,
    film: &Film,
    order: &Order,
    shared: &Shared,
    asked: i64,
    cuts: Sender<Arc<Cut>>,
    started: impl Fn(),
) -> (i64, Option<Error>) {
    let step = SECOND / i64::from(order.fps);
    let mut n = 0;
    let mut go = || -> Result<()> {
        let alarm = Alarm::new()?;
        let mut current: Option<Arc<Cut>> = None;
        // Not in the film yet
        let mut newest: Option<Cut> = None;
        let mut thumb = None;
        let mut paused = false;
        while !shared.stop.load(Relaxed) {
            if let Some((texture, _frame, _)) = screen.next() {
                newest = Some(cutter.cut(&texture, newest.take())?);
                if thumb.is_none() {
                    // Shrinking and writing it can wait for another thread
                    let i = pixels(screen, &texture, area);
                    let (file, size) = (order.files.thumb.clone(), order.files.thumb_size);
                    thumb = Some(std::thread::spawn(move || save_thumb(i, &file, size)));
                }
            }
            if cutter.is_turn(n)
                && let Some(c) = newest.take()
            {
                current = Some(cutter.show(c));
            }
            let Some(picture) = &current else {
                if now() - asked > SECOND * 5 {
                    return Err(ERROR_TIMEOUT.to_hresult().into());
                }
                alarm.wait_until(now() + SECOND / 1000);
                continue;
            };
            if n == 0 {
                *film.clock() = Clock::new(now());
                started();
            }
            let want = shared.paused.load(Relaxed);
            if want != paused {
                // The film stops exactly where its pictures do
                let mut c = film.clock();
                match want {
                    true => {
                        let t = c.moment(n * step);
                        c.pause(t);
                    }
                    false => c.go_on(now()),
                }
                paused = want;
            }
            if paused {
                alarm.wait_until(now() + step);
                continue;
            }
            if cuts.send(picture.clone()).is_err() {
                // The encoder failed and says why
                return Ok(());
            }
            n += 1;
            shared.time.store(n * step, Relaxed);
            let next = film.clock().moment(n * step);
            alarm.wait_until(next);
        }
        if let Some(t) = thumb {
            let _ = t.join();
        }
        Ok(())
    };
    let why = go().err();
    *film.end.lock().unwrap_or_else(|e| e.into_inner()) = Some((n * step, now()));
    (n, why)
}

fn save_thumb(i: Result<Image>, file: &Path, size: P) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if let (Ok(i), Ok(wic)) = (i, image::factory()) {
        let _ = i
            .shrink(size.x, size.y)
            .save(&wic, &file.to_string_lossy(), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_film_stands_still_in_pauses() {
        let mut c = Clock::new(1000);
        assert_eq!((c.film_time(999), c.film_time(1005)), (None, Some(5)));
        assert_eq!(c.moment(100), 1100);
        c.pause(1100);
        assert_eq!((c.film_time(1100), c.film_time(1099)), (None, Some(99)));
        assert_eq!((c.elapsed(1100), c.elapsed(5000)), (100, 100));
        c.go_on(1600);
        assert_eq!((c.film_time(1599), c.film_time(1600)), (None, Some(100)));
        assert_eq!((c.moment(100), c.moment(150)), (1600, 1650));
        c.pause(1650);
        c.go_on(1700);
        assert_eq!((c.elapsed(1050), c.elapsed(1700)), (50, 150));
        assert_eq!(c.moment(151), 1701);
    }

    #[test]
    fn a_long_wait_costs_smoothness_and_never_more_memory() {
        // Every step has a new picture, and the encoder never comes
        let (mut waiting, mut last) = (0, 0);
        for n in 0..10_000 {
            if is_turn(n, waiting, 75) {
                waiting += 1;
                last = n;
            }
        }
        assert_eq!(waiting, 75);
        assert!(last > 120, "{last}");
        assert!(
            (0..9).all(|n| is_turn(n, 30, 75)),
            "the usual wait is not seen"
        );
        assert!(!is_turn(0, 5, 0));
    }

    #[test]
    fn pictures_have_a_size_every_player_takes() {
        assert_eq!(size_for(r(0.0, 0.0, 801.0, 601.0)), (800, 600));
        assert_eq!(size_for(r(0.0, 0.0, 2560.0, 1440.0)), (2560, 1440));
        assert_eq!(size_for(r(0.0, 0.0, 5120.0, 1440.0)), (4096, 1152));
        let (w, h) = size_for(r(0.0, 0.0, 1440.0, 3440.0));
        assert!(h == 2304 && w == 964);
    }
}
