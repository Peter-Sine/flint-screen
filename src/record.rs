//! Recording a video, in a process of its own: `--record`. The one that captures starts it when
//! Video is chosen, so everything that takes memory for videos is there only while there is one,
//! and screenshots stay as fast as they are.
//!
//! It shows the area, the controls and the frame around what is recorded. The two processes talk
//! with window messages; this one also finishes its film when the other is gone.

use crate::aim::Aim;
use crate::app::{blit, pointer, show_cursor, window};
use crate::bar::{Bar, Btn, Look, Phase};
use crate::canvas::*;
use crate::capture;
use crate::film::{self, End, Files, Order, Shared};
use crate::geom::*;
use crate::lang::Texts;
use crate::model::INK;
use crate::recent;
use crate::settings::Settings;
use crate::shelf::thumb_size;
use crate::sink;
use crate::sound::Mic;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Power::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// How setup finds a recording that has to be finished first.
pub const WINDOW: PCWSTR = w!("FlintRecorder");

// To this process
/// The area, packed as two points: its corner and its size.
pub const SHOW: u32 = WM_APP + 1;
/// The shortcut was pressed.
pub const STOP: u32 = WM_APP + 2;
// From its own recording thread
const STARTED: u32 = WM_APP + 3;
const ENDED: u32 = WM_APP + 4;

// To the main window, always with the number of the recording in `wParam`
/// The window to send messages to.
pub const HELLO: u32 = WM_APP + 6;
/// The area is on the screen.
pub const SHOWN: u32 = WM_APP + 7;
/// The first picture is taken.
pub const ACTIVE: u32 = WM_APP + 8;
/// The computer's sound was switched on or off.
pub const SOUND: u32 = WM_APP + 9;
/// The video is saved. Where the controls were.
pub const DONE: u32 = WM_APP + 10;
/// Comes before `DONE`: it ended early, and why.
pub const CUT: u32 = WM_APP + 11;
/// Nothing was saved, and why.
pub const FAILED: u32 = WM_APP + 12;
/// The process has ended.
pub const GONE: u32 = WM_APP + 13;
/// Interrupted recordings were saved.
pub const RESCUED: u32 = WM_APP + 14;

const TIMER: usize = 1;
const WM_MOUSELEAVE: u32 = 0x02a3;

pub fn pack(q: P) -> isize {
    (q.x as i32 as isize) << 32 | (q.y as i32 as u32 as isize)
}
pub fn unpack(n: isize) -> P {
    p((n >> 32) as i32 as f32, n as i32 as f32)
}

// ---------- files ----------

/// Where recent screenshots are, or would be.
fn own_folder() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.with_file_name("recent")
}
/// Where videos go: with the recent screenshots, or if those are switched off to Videos.
fn folder(s: &Settings) -> PathBuf {
    if s.recent > 0 {
        return own_folder();
    }
    unsafe {
        let Ok(w) = SHGetKnownFolderPath(&FOLDERID_Videos, KF_FLAG_DEFAULT, None) else {
            return own_folder();
        };
        let dir = w.to_string();
        CoTaskMemFree(Some(w.0.cast()));
        dir.map_or_else(|_| own_folder(), PathBuf::from)
    }
}
const PART: &str = ".part.mp4";

pub fn files(s: &Settings, name: &str) -> Files {
    let data = own_folder().join("data");
    Files {
        part: data.join(format!("{name}{PART}")),
        whole: data.join(format!("{name}.whole.mp4")),
        done: folder(s).join(format!("{name}.mp4")),
        thumb: data.join(format!("{name}.thumb.png")),
        thumb_size: P::default(),
    }
}
/// The names of recordings that were never finished.
pub fn unfinished() -> Vec<String> {
    let files = std::fs::read_dir(own_folder().join("data"));
    (files.into_iter().flatten().flatten())
        .filter_map(|f| f.file_name().into_string().ok())
        .filter_map(|f| Some(f.strip_suffix(PART)?.to_string()))
        .filter(|n| recent::is_ours(n))
        .collect()
}

/// Make videos of what was recorded before the program or the computer stopped.
fn rescue() -> usize {
    use std::os::windows::fs::OpenOptionsExt;
    let settings = Settings::load();
    let idle = |f: &Path| {
        let alone = std::fs::OpenOptions::new()
            .write(true)
            .share_mode(0)
            .open(f);
        alone.is_ok()
    };
    if unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.is_err() {
        return 0;
    }
    (unfinished().iter())
        .map(|n| files(&settings, n))
        // Unless it is being written right now
        .filter(|f| idle(&f.part) && film::finish(f, true).is_ok())
        .count()
}

// ---------- the process ----------

/// Do what this copy was started for, if that is recording.
pub fn run() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let window_of = |s: &str| s.parse().ok().map(std::ptr::with_exposed_provenance_mut);
    match args[..] {
        ["--record", main, id, name, key, ..] => {
            if let (Some(main), Ok(id)) = (window_of(main), id.parse()) {
                let _ = record(HWND(main), id, name, key);
            }
        }
        ["--rescue", main, ..] => {
            let n = rescue();
            if let Some(main) = window_of(main).filter(|_| n > 0) {
                let _ = unsafe { PostMessageW(Some(HWND(main)), RESCUED, WPARAM(n), LPARAM(0)) };
            }
        }
        _ => return false,
    }
    true
}

struct Rec {
    gfx: Rc<Gfx>,
    tx: &'static Texts,
    settings: Settings,
    main: HWND,
    id: usize,
    name: String,
    key: String,
    me: HWND,
    /// The area before recording, the controls, the frame while recording, a line of text.
    view: HWND,
    panel: HWND,
    edge: HWND,
    note: HWND,
    aim: Option<Aim>,
    /// The whole monitor is recorded.
    whole: bool,
    sheet: Option<Sheet>,
    bar: Option<Bar>,
    bar_canvas: Option<Canvas>,
    painted: Option<Look>,
    note_canvas: Option<Canvas>,
    note_ends: Option<Instant>,
    /// The button whose tip is shown or about to be.
    tip: Option<(Btn, Instant, bool)>,
    /// None of our windows can be seen in the video.
    unseen: bool,
    /// When the pointer was last on the controls.
    touched: Instant,
    shared: Arc<Shared>,
    orders: Option<Sender<Order>>,
    end: Arc<Mutex<Option<End>>>,
    turn: usize,
    started: Instant,
}

thread_local! {
    static REC: RefCell<Option<Rec>> = const { RefCell::new(None) };
}
/// Like the one in `app.rs`: messages that our own calls cause are ignored.
fn with<T>(f: impl FnOnce(&mut Rec) -> T) -> Option<T> {
    REC.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn record(main: HWND, id: usize, name: &str, key: &str) -> Result<()> {
    let gfx = Gfx::new()?;
    let tool = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    let quiet = tool | WS_EX_NOACTIVATE;
    let me = window(WINDOW, Some(main_proc), WS_EX_TOOLWINDOW)?;
    let view = window(w!("FlintAim"), Some(view_proc), tool | WS_EX_LAYERED)?;
    let panel = window(w!("FlintBar"), Some(panel_proc), quiet)?;
    let through = quiet | WS_EX_LAYERED | WS_EX_TRANSPARENT;
    let edge = window(w!("FlintEdge"), Some(edge_proc), through)?;
    let note = window(w!("FlintNote"), Some(note_proc), quiet | WS_EX_TRANSPARENT)?;
    let mut unseen = true;
    unsafe {
        SetLayeredWindowAttributes(edge, COLORREF(0), 255, LWA_ALPHA)?;
        for h in [view, panel, edge, note] {
            let who = if cfg!(feature = "demo") {
                WDA_NONE
            } else {
                WDA_EXCLUDEFROMCAPTURE
            };
            unseen &= SetWindowDisplayAffinity(h, who).is_ok();
        }
        for h in [panel, note] {
            let round = DWMWCP_ROUND;
            let at = (&raw const round).cast();
            let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, at, 4);
            // Always above the area, also when that is clicked
            SetWindowLongPtrW(h, GWLP_HWNDPARENT, view.0 as isize);
        }
    }
    let settings = Settings::load();
    let app = Rec {
        gfx,
        tx: settings.texts(),
        settings,
        main,
        id,
        name: name.into(),
        key: if cfg!(feature = "demo") { "PrtSc" } else { key }.into(),
        me,
        view,
        panel,
        edge,
        note,
        aim: None,
        whole: false,
        sheet: None,
        bar: None,
        bar_canvas: None,
        painted: None,
        note_canvas: None,
        note_ends: None,
        tip: None,
        unseen,
        touched: Instant::now(),
        shared: Arc::default(),
        orders: None,
        end: Arc::default(),
        turn: 0,
        started: Instant::now(),
    };
    REC.with(|a| *a.borrow_mut() = Some(app));
    with(|a| {
        a.tell(HELLO, me.0 as isize);
        a.prepare();
    });
    unsafe {
        SetTimer(Some(me), TIMER, 100, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            DispatchMessageW(&m);
        }
    }
    drop(REC.with(|a| a.borrow_mut().take()));
    Ok(())
}

impl Rec {
    fn tell(&self, what: u32, more: isize) {
        let _ = unsafe { PostMessageW(Some(self.main), what, WPARAM(self.id), LPARAM(more)) };
    }
    fn quit(&self) {
        let _ = unsafe { PostMessageW(Some(self.me), WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
    fn phase(&self) -> Option<Phase> {
        self.bar.as_ref().map(|b| b.phase)
    }

    // ---------- before recording ----------

    /// Get everything ready for recording while the area is still being chosen.
    fn prepare(&mut self) {
        let (tx, rx) = channel();
        self.orders = Some(tx);
        let (shared, end, at) = (self.shared.clone(), self.end.clone(), pointer());
        let me = self.me.0 as usize;
        std::thread::spawn(move || {
            let post = |what| {
                let me = HWND(std::ptr::with_exposed_provenance_mut(me));
                let _ = unsafe { PostMessageW(Some(me), what, WPARAM(0), LPARAM(0)) };
            };
            let how = film::run(at, &shared, &rx, || post(STARTED));
            if let Ok(mut e) = end.lock() {
                *e = Some(how);
            }
            post(ENDED);
        });
    }
    /// Show the area.
    fn show(&mut self, area: R) {
        if self.bar.is_some() {
            return;
        }
        let (screen, k) = capture::monitor_at(area.center());
        let (work, _) = capture::work_area_at(area.center());
        let aim = Aim::new(area, screen, k);
        let sound = self.settings.sound;
        let key = self.key.clone();
        let bar = Bar::new(&self.gfx, self.tx, (screen, work, k), aim.area, sound, key);
        self.shared.levels.on[0].store(sound, Relaxed);
        self.sheet = Sheet::new(&self.gfx, screen);
        self.aim = Some(aim);
        self.bar = Some(bar);
        self.paint_aim();
        self.paint_bar();
        unsafe {
            let _ = ShowWindow(self.view, SW_SHOW);
            let _ = SetForegroundWindow(self.view);
            let _ = SetFocus(Some(self.view));
        }
        self.tell(SHOWN, 0);
    }
    fn paint_aim(&mut self) {
        if let (Some(aim), Some(sheet)) = (&mut self.aim, &mut self.sheet) {
            let dirty = aim.damage();
            sheet.update(self.view, &dirty, |cv, q| aim.paint(cv, q));
        }
    }
    /// After the mouse did something to the area.
    fn settle(&mut self) {
        let Some(aim) = &self.aim else { return };
        show_cursor(aim.cursor(pointer()));
        if let Some(bar) = self.bar.as_mut().filter(|b| b.area != aim.area) {
            bar.area = aim.area;
            self.hide_note();
            self.paint_aim();
            self.paint_bar();
        }
    }

    // ---------- recording ----------

    fn act(&mut self, b: Btn) {
        let Some(bar) = &mut self.bar else { return };
        match b {
            Btn::Sound | Btn::Mic => {
                let i = usize::from(b == Btn::Mic);
                bar.on[i] = !bar.on[i];
                let on = bar.on[i];
                self.shared.levels.on[i].store(on, Relaxed);
                if i == 0 {
                    self.tell(SOUND, on.into());
                }
                // Says the opposite now
                self.hide_note();
            }
            Btn::Record => self.start(),
            Btn::Cancel => return self.quit(),
            Btn::Pause if bar.phase == Phase::Starting => {}
            Btn::Pause => {
                let pause = bar.phase == Phase::Recording;
                bar.phase = [Phase::Recording, Phase::Paused][usize::from(pause)];
                self.shared.paused.store(pause, Relaxed);
                self.touched = Instant::now();
                let _ = unsafe { InvalidateRect(Some(self.edge), None, true) };
            }
            Btn::Stop => return self.stop(),
        }
        self.paint_bar();
    }

    fn start(&mut self) {
        let (Some(bar), Some(orders)) = (&mut self.bar, &self.orders) else {
            return;
        };
        if bar.phase != Phase::Ready {
            return;
        }
        bar.phase = Phase::Starting;
        let mut files = files(&self.settings, &self.name);
        files.thumb_size = thumb_size(bar.k);
        let _ = files.part.parent().map(std::fs::create_dir_all);
        self.whole = self.aim.as_ref().is_some_and(Aim::whole);
        // Out of the way first, and back to the window that was used before
        let _ = unsafe { ShowWindow(self.view, SW_HIDE) };
        (self.aim, self.sheet) = (None, None);
        let area = bar.area;
        let _ = orders.send(Order {
            area,
            fps: if self.settings.smooth { 60 } else { 30 },
            files,
        });
        self.hide_note();
        self.paint_bar();
        unsafe {
            // Neither the screen nor the computer may go to sleep meanwhile
            SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED);
        }
    }
    /// The first picture is taken. Only now it looks like recording.
    fn begun(&mut self) {
        self.tell(ACTIVE, 0);
        let starting = |b: &&mut Bar| b.phase == Phase::Starting;
        let Some(bar) = self.bar.as_mut().filter(starting) else {
            return;
        };
        bar.phase = Phase::Recording;
        let (area, k, inside) = (bar.area, bar.k, bar.inside());
        (self.touched, self.started) = (Instant::now(), Instant::now());
        if !self.whole {
            self.show_edge(area, k);
        }
        self.paint_bar();
        if inside && self.unseen {
            self.say(self.tx.bar_hidden, None, 2600);
        }
    }

    /// A frame just outside of what is recorded. Clicks go through it.
    fn show_edge(&self, area: R, k: f32) {
        let (gap, w) = (k.round().max(1.0), (3.0 * k).round());
        let all = area.grow(gap + w);
        let hole = area.grow(gap).shift(p(-all.x, -all.y));
        unsafe {
            let ring = CreateRectRgn(0, 0, all.w as i32, all.h as i32);
            let (x, y) = (hole.x as i32, hole.y as i32);
            let hole = CreateRectRgn(x, y, hole.right() as i32, hole.bottom() as i32);
            CombineRgn(Some(ring), Some(ring), Some(hole), RGN_DIFF);
            let _ = DeleteObject(hole.into());
            // Belongs to the window from now on
            SetWindowRgn(self.edge, Some(ring), false);
            let (x, y, w, h) = (all.x as i32, all.y as i32, all.w as i32, all.h as i32);
            let flags = SWP_SHOWWINDOW | SWP_NOACTIVATE;
            let _ = SetWindowPos(self.edge, Some(HWND_TOPMOST), x, y, w, h, flags);
        }
    }

    fn stop(&mut self) {
        let Some(bar) = self.bar.as_mut().filter(|b| b.running()) else {
            return;
        };
        bar.phase = Phase::Saving;
        self.shared.stop.store(true, Relaxed);
        self.hide_note();
        let _ = unsafe { ShowWindow(self.edge, SW_HIDE) };
        self.paint_bar();
    }

    fn ended(&mut self) {
        let end = self.end.lock().ok().and_then(|mut e| e.take());
        let at = self
            .bar
            .as_ref()
            .map_or(P::default(), |b| b.rect().corners()[0]);
        match end {
            Some(End::Done) => self.tell(DONE, pack(at)),
            Some(End::Cut(why)) => {
                self.tell(CUT, why.code().0 as isize);
                self.tell(DONE, pack(at));
            }
            Some(End::Failed(why)) => self.tell(FAILED, why.code().0 as isize),
            Some(End::Nothing) | None => {}
        }
        self.quit();
    }

    /// The controls ten times a second: time, size and how loud it is.
    fn tick(&mut self) {
        self.turn += 1;
        let ready = matches!(self.phase(), None | Some(Phase::Ready));
        if ready && !unsafe { IsWindow(Some(self.main)) }.as_bool() {
            return self.quit();
        }
        let Some(bar) = &mut self.bar else { return };
        for i in 0..2 {
            // Up at once, down slowly, as people expect it
            let new = self.shared.levels.level(i);
            bar.level[i] = new.max(bar.level[i] * 0.75);
        }
        if bar.running() {
            bar.seconds = (self.shared.time.load(Relaxed) / sink::SECOND) as u64;
            if self.turn.is_multiple_of(5) {
                let part = files(&self.settings, &self.name).part;
                bar.bytes = std::fs::metadata(part).map_or(bar.bytes, |m| m.len());
            }
            if moves() {
                let t = self.started.elapsed().as_secs_f32() / 1.6;
                bar.glow = 0.5 + 0.5 * (t * std::f32::consts::TAU).cos();
            }
            let idle = self.touched.elapsed() > Duration::from_millis(2600);
            bar.small = bar.phase == Phase::Recording && idle && bar.hot.is_none() && bar.inside();
        }
        let tx = self.tx;
        let news = (self.shared.levels.news.lock().ok()).and_then(|mut n| n.take());
        if let Some(news) = news.filter(|_| bar.on[1]) {
            let s = match &news {
                Mic::Using(name) => (tx.mic_used)(name),
                Mic::Missing => tx.mic_missing.into(),
                Mic::Blocked => tx.mic_blocked.into(),
            };
            if !matches!(news, Mic::Using(_)) {
                bar.on[1] = false;
                self.shared.levels.on[1].store(false, Relaxed);
            }
            self.paint_bar();
            self.say(&s, None, 3000);
        }
        if self.note_ends.is_some_and(|t| t <= Instant::now()) {
            self.hide_note();
        }
        self.show_tip();
        self.paint_bar();
    }

    // ---------- the controls ----------

    fn paint_bar(&mut self) {
        let Some(bar) = &self.bar else { return };
        let b = bar.rect();
        let moved = self.bar_canvas.as_ref().is_none_or(|c| c.rect() != b);
        let look = bar.look();
        if !moved && self.painted.as_ref() == Some(&look) {
            return;
        }
        self.painted = Some(look);
        if moved {
            self.bar_canvas = Canvas::new(&self.gfx, b).ok();
        }
        let Some(cv) = &mut self.bar_canvas else {
            return;
        };
        bar.paint(cv);
        unsafe {
            if moved {
                let flags = SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOREDRAW | SWP_NOCOPYBITS;
                let (x, y, w, h) = (b.x as i32, b.y as i32, b.w as i32, b.h as i32);
                let _ = SetWindowPos(self.panel, Some(HWND_TOPMOST), x, y, w, h, flags);
            }
            let dc = GetDC(Some(self.panel));
            blit(cv, dc, b);
            ReleaseDC(Some(self.panel), dc);
        }
    }
    fn hover(&mut self, q: P) {
        self.touched = Instant::now();
        if let Some(bar) = &mut self.bar {
            bar.small = false;
            bar.moved(q);
        }
        self.paint_bar();
    }
    fn unhover(&mut self) {
        if let Some(bar) = &mut self.bar {
            bar.hot = None;
        }
        self.show_tip();
        self.paint_bar();
    }

    /// Say what a button is once the pointer has been on it for a moment.
    fn show_tip(&mut self) {
        let hot = self.bar.as_ref().and_then(|b| b.hot);
        match self.tip {
            Some((b, _, shown)) if hot != Some(b) => {
                self.tip = None;
                if shown {
                    self.hide_note();
                }
            }
            Some((b, since, false)) if since.elapsed() > Duration::from_millis(500) => {
                self.tip = Some((b, since, true));
                // Not over something that was just said
                let tip = self.bar.as_ref().and_then(Bar::tip);
                if let Some(s) = tip.filter(|_| self.note_ends.is_none()) {
                    self.say(&s, Some(b), 5000);
                }
            }
            Some(_) => {}
            None => self.tip = hot.map(|b| (b, Instant::now(), false)),
        }
    }
    /// A line of text next to the controls.
    fn say(&mut self, s: &str, on: Option<Btn>, ms: u64) {
        let Some(bar) = &self.bar else { return };
        let k = bar.k;
        // Some microphones have endless names
        let s: String = match s.chars().count() {
            ..=80 => s.into(),
            _ => s.chars().take(79).chain(['…']).collect(),
        };
        let w = self.gfx.measure(&s, 14.0 * k, false).x + 24.0 * k;
        let b = bar.beside(w, 34.0 * k, on);
        let Ok(mut cv) = Canvas::new(&self.gfx, b) else {
            return;
        };
        cv.draw(b, |cv| {
            cv.fill(b, 0xffffff, 1.0);
            cv.label(&s, b.center(), 14.0 * k, false, Align::Center, INK);
        });
        self.note_canvas = Some(cv);
        self.note_ends = Some(Instant::now() + Duration::from_millis(ms));
        unsafe {
            let (x, y, w, h) = (b.x as i32, b.y as i32, b.w as i32, b.h as i32);
            let flags = SWP_SHOWWINDOW | SWP_NOACTIVATE;
            let _ = SetWindowPos(self.note, Some(HWND_TOPMOST), x, y, w, h, flags);
            let _ = InvalidateRect(Some(self.note), None, false);
        }
    }
    fn hide_note(&mut self) {
        (self.note_ends, self.note_canvas) = (None, None);
        let _ = unsafe { ShowWindow(self.note, SW_HIDE) };
    }
}

/// Whether Windows is set to show animations.
fn moves() -> bool {
    let mut on = BOOL(1);
    let at = Some((&raw mut on).cast());
    let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, at, flags) };
    on.as_bool()
}

/// The picture of a window that is transparent in places.
struct Sheet {
    cv: Canvas,
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    px: *mut u32,
}
impl Sheet {
    fn new(gfx: &Rc<Gfx>, area: R) -> Option<Sheet> {
        let cv = Canvas::new(gfx, area).ok()?;
        let info = capture::bitmap_info(cv.w as i32, -(cv.h as i32), 32);
        let mut px = std::ptr::null_mut();
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bitmap =
                CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut px, None, 0).ok()?;
            let before = SelectObject(dc, bitmap.into());
            Some(Sheet {
                cv,
                dc,
                bitmap,
                before,
                px: px.cast(),
            })
        }
    }
    fn update(&mut self, window: HWND, dirty: &[R], paint: impl Fn(&mut Canvas, R)) {
        let (w, all) = (self.cv.w, self.cv.rect());
        let mut changed = R::default();
        for q in dirty {
            paint(&mut self.cv, *q);
            let px = self.px;
            self.cv.rows(*q, |x, y, row| {
                // SAFETY: the bitmap is as large as the canvas, so the row fits at the same place
                unsafe {
                    std::ptr::copy_nonoverlapping(row.as_ptr(), px.add(y * w + x), row.len())
                };
            });
            changed = changed.union(*q);
        }
        if changed.is_empty() {
            return;
        }
        let changed = changed.outward().shift(p(-all.x, -all.y));
        let part = RECT {
            left: changed.x as i32,
            top: changed.y as i32,
            right: changed.right() as i32,
            bottom: changed.bottom() as i32,
        };
        let to = POINT {
            x: all.x as i32,
            y: all.y as i32,
        };
        let size = SIZE {
            cx: all.w as i32,
            cy: all.h as i32,
        };
        let from = POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: &to,
            psize: &size,
            hdcSrc: self.dc,
            pptSrc: &from,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: &part,
            ..Default::default()
        };
        let _ = unsafe { UpdateLayeredWindowIndirect(window, &info) };
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

// ---------- window procedures ----------

unsafe extern "system" fn main_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        SHOW => {
            let (at, size) = (unpack(w.0 as isize), unpack(l.0));
            with(|a| a.show(r(at.x, at.y, size.x, size.y)));
        }
        STARTED => {
            with(Rec::begun);
        }
        ENDED => {
            with(Rec::ended);
        }
        // Also for an update or when Windows ends: save what there is
        STOP | WM_CLOSE => {
            with(|a| match a.phase() {
                Some(Phase::Starting | Phase::Recording | Phase::Paused) => a.stop(),
                Some(Phase::Saving) => {}
                _ => a.quit(),
            });
        }
        WM_TIMER => {
            with(Rec::tick);
        }
        WM_DISPLAYCHANGE => {
            with(|a| {
                let Some(bar) = &a.bar else { return };
                let same = capture::monitor_at(bar.area.center()).0;
                if same.meet(bar.area) == bar.area
                    && a.aim.as_ref().is_none_or(|i| i.screen == same)
                {
                    return;
                }
                match bar.running() {
                    true => a.stop(),
                    false => a.quit(),
                }
            });
        }
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

unsafe extern "system" fn view_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_LBUTTONDOWN => {
            unsafe { SetCapture(h) };
            with(|a| {
                if let Some(aim) = &mut a.aim {
                    aim.down(pointer());
                }
                a.settle();
            });
        }
        WM_MOUSEMOVE => {
            with(|a| {
                if let Some(aim) = &mut a.aim {
                    aim.moved(pointer());
                }
                a.settle();
            });
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            with(|a| {
                if let Some(aim) = &mut a.aim {
                    aim.up();
                }
            });
            if m == WM_LBUTTONUP {
                let _ = unsafe { ReleaseCapture() };
            }
        }
        WM_KEYDOWN if l.0 & (1 << 30) == 0 => {
            with(|a| {
                if let Some(b) = a.bar.as_ref().and_then(|b| b.key(w.0 as u16)) {
                    a.act(b);
                }
            });
        }
        WM_SETCURSOR => {
            with(|a| a.settle());
            return LRESULT(1);
        }
        WM_CLOSE => {
            with(|a| a.quit());
        }
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

unsafe extern "system" fn panel_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_MOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut t);
                with(|a| a.hover(pointer()));
            }
            WM_MOUSELEAVE => {
                with(Rec::unhover);
            }
            WM_LBUTTONUP => {
                with(|a| {
                    if let Some(b) = a.bar.as_mut().and_then(|b| b.press(pointer())) {
                        a.act(b);
                    }
                });
            }
            // The window that is recorded keeps the keyboard
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_SETCURSOR => {
                let hot = with(|a| a.bar.as_ref().is_some_and(|b| b.hot.is_some()));
                let id = if hot == Some(true) {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                SetCursor(LoadCursorW(None, id).ok());
                return LRESULT(1);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                with(|a| {
                    if let Some(cv) = &mut a.bar_canvas {
                        let all = cv.rect();
                        blit(cv, dc, all);
                    }
                });
                let _ = EndPaint(h, &ps);
            }
            WM_ERASEBKGND => return LRESULT(1),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

unsafe extern "system" fn edge_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m != WM_ERASEBKGND {
        return unsafe { DefWindowProcW(h, m, w, l) };
    }
    let paused = with(|a| a.phase() == Some(Phase::Paused)).unwrap_or(false);
    unsafe {
        // Blue, green, red
        let color = COLORREF(if paused { 0x969a8a } else { 0x2d32e5 });
        let mut b = RECT::default();
        let _ = GetClientRect(h, &mut b);
        let brush = CreateSolidBrush(color);
        FillRect(HDC(std::ptr::with_exposed_provenance_mut(w.0)), &b, brush);
        let _ = DeleteObject(brush.into());
    }
    LRESULT(1)
}

unsafe extern "system" fn note_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                with(|a| {
                    if let Some(cv) = &mut a.note_canvas {
                        let all = cv.rect();
                        blit(cv, dc, all);
                    }
                });
                let _ = EndPaint(h, &ps);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}

// ---------- in the program ----------

/// Start a copy that records, on another thread because a virus scanner may look at it first.
/// When it has ended the main window gets `GONE`.
pub fn launch(main: HWND, id: usize, name: String, key: String) {
    start(
        main,
        id,
        vec!["--record".into(), id_of(main), id.to_string(), name, key],
    );
}
/// Start a copy that saves interrupted recordings, if there are any.
pub fn launch_rescue(main: HWND) {
    if !unfinished().is_empty() {
        start(main, 0, vec!["--rescue".into(), id_of(main)]);
    }
}
fn id_of(h: HWND) -> String {
    (h.0 as usize).to_string()
}
fn start(main: HWND, id: usize, args: Vec<String>) {
    let main = main.0 as usize;
    std::thread::spawn(move || {
        let run = || {
            std::process::Command::new(std::env::current_exe()?)
                .args(args)
                .status()
        };
        let _ = run();
        let main = HWND(std::ptr::with_exposed_provenance_mut(main));
        let _ = unsafe { PostMessageW(Some(main), GONE, WPARAM(id), LPARAM(0)) };
    });
}

/// The reason Windows gives for a number from `CUT` or `FAILED`.
pub fn reason(code: isize) -> String {
    Error::from(HRESULT(code as i32)).message()
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_survive_the_message() {
        for q in [
            p(0.0, 0.0),
            p(-1920.0, 1080.0),
            p(2560.0, -7.0),
            p(-1.0, -1.0),
        ] {
            assert_eq!(unpack(pack(q)), q);
        }
    }
}
