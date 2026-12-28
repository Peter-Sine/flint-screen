//! The running program: tray icon, hotkey and the windows, and moving between
//! idle, choosing an area, the "Copied" chip and the editor.

use crate::bar::{clock, megabytes};
use crate::canvas::*;
use crate::capture::{self, Grabber};
use crate::chip::{Chip, Part, Says};
use crate::clip;
use crate::editor::{Cursor, Editor, Mods};
use crate::geom::*;
use crate::icons;
use crate::image::Image;
use crate::lang::*;
use crate::model::*;
use crate::paint;
use crate::recent::{self, Shot, Store, Work};
use crate::record;
use crate::save::{self, Outcome};
use crate::select::Select;
use crate::settings::*;
use crate::setup;
use crate::shelf::{self, Act, Shelf};
use crate::sink;
use crate::snipping::{self, PRTSC};
use crate::ui::NARROWEST;
use crate::update::{self, Version};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const TRAY: u32 = WM_APP + 1;
const CAPTURE: u32 = WM_APP + 2;
const SETUP: u32 = WM_APP + 3;
const RECENT: u32 = WM_APP + 4;
const HOTKEY: i32 = 1;
const TIMER: usize = 1;
const RETRY: usize = 2;
const UPDATES: usize = 3;
/// How long starting to record may take.
const RECORDER: usize = 4;
/// Looks whether another program is used while the editor waits for the save dialog.
const AWAY: usize = 6;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// In the bindings this sits behind the whole of common controls.
const WM_MOUSELEAVE: u32 = 0x02a3;
/// A click on the message of the tray icon.
const NIN_BALLOONUSERCLICK: u32 = WM_USER + 5;
/// The old name in here is on purpose: it is how setup finds a running Flint.
pub const MAIN: PCWSTR = w!("FlintMain");

// Tray menu
const M_CAPTURE: usize = 1;
const M_HOTKEY: usize = 2;
const M_STARTUP: usize = 3;
const M_EXIT: usize = 4;
const M_RECENT: usize = 5;
const M_UPDATE: usize = 6;
const M_UPDATES: usize = 7;
const M_PRTSC: usize = 8;
const M_RECORD: usize = 9;
const M_SMOOTH: usize = 10;
const M_STOP: usize = 11;
/// The language of Windows; after it those of `LANGS`.
const M_LANG: usize = 20;

enum Stage {
    Idle,
    Select(Select),
    Edit(Box<Editor>),
    /// Still showing the frozen screen, until the recorder shows the area.
    Wait,
}

/// The process that records, from choosing Video until the video is saved.
struct Recorder {
    id: usize,
    name: String,
    /// Where it listens, once it does.
    window: Option<HWND>,
    /// What to record, until it has been told.
    area: Option<R>,
    phase: Phase,
}
#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// Nothing was chosen yet.
    Starting,
    /// It shows the area.
    Ready,
    Recording,
    Stopping,
}

/// A screenshot whose save dialog was opened from the chip, to show the chip again afterwards.
struct Saving {
    id: usize,
    editor: Box<Editor>,
    near: P,
    copied: bool,
}
/// The save dialog is open above the editor, which waits for it.
struct Asking {
    id: usize,
    /// The process with the dialog.
    pid: u32,
    /// How often in a row another program was in front.
    away: u32,
}

struct App {
    gfx: Rc<Gfx>,
    tx: &'static Texts,
    main: HWND,
    overlay: HWND,
    chip: HWND,
    setup: HWND,
    stage: Stage,
    grabber: Grabber,
    /// What the overlay shows; only there while it is open.
    canvas: Option<Canvas>,
    /// The last capture, for as long as the chip offers to edit it.
    last: Option<Box<Editor>>,
    chip_canvas: Option<Canvas>,
    face: Option<Chip>,
    /// Where the pointer was when the chip opened, and whether it said "Copied".
    chip_near: P,
    chip_copied: bool,
    /// Save dialogs opened from the chip.
    saves: Vec<Saving>,
    asking: Option<Asking>,
    /// How many there have been.
    dialogs: usize,
    /// What the chip offers to play instead.
    video: Option<PathBuf>,
    recorder: Option<Recorder>,
    /// How many there have been, to know the messages of an earlier one.
    recordings: usize,
    /// The next capture is to be a video.
    record_next: bool,
    /// The last screenshots, unless switched off.
    store: Option<Store>,
    shelf_window: HWND,
    shelf: Option<Shelf>,
    shelf_canvas: Option<Canvas>,
    /// Where the pointer was when the panel opened; until it moves it selects nothing.
    shelf_pointer: Option<P>,
    shelf_closed: Option<Instant>,
    setup_canvas: Option<Canvas>,
    setup_note: String,
    settings: Settings,
    /// The hotkey that actually works, if any.
    active: Option<Hotkey>,
    /// Waiting for PrtSc, which the Snipping Tool has, and whether it has let go of it.
    snipping: bool,
    let_go: bool,
    /// A click on the message in the tray takes PrtSc.
    offers_prtsc: bool,
    /// An edit that is not on the clipboard yet, and when to put it there.
    copy_at: Option<Instant>,
    /// Edited since the copy that went into the clipboard history.
    edited: bool,
    cursor: Cursor,
    /// The second one is for recording, with a red dot.
    tray: [HICON; 2],
    taskbar_created: u32,
    /// A newer version, and when it was last looked for.
    offer: Option<Version>,
    checked: Option<Instant>,
    times: Vec<(&'static str, f64)>,
    started: Instant,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Run `f` on the app. Does nothing for messages Windows sends while the app is already busy
/// handling one, such as the focus changes its own calls cause.
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0.into()) < 0 }
}
fn mods() -> Mods {
    Mods {
        shift: down(VK_SHIFT),
        // AltGr arrives as Ctrl+Alt and is for typing characters
        ctrl: down(VK_CONTROL) && !down(VK_MENU),
    }
}
pub(crate) fn pointer() -> P {
    let mut q = POINT::default();
    let _ = unsafe { GetCursorPos(&mut q) };
    p(q.x as f32, q.y as f32)
}
/// Client coordinates packed in a mouse message.
fn at(l: LPARAM) -> P {
    p(l.0 as i16 as f32, (l.0 >> 16) as i16 as f32)
}

/// Copy part of a canvas to a window whose top left corner is the canvas's.
pub(crate) fn blit(cv: &mut Canvas, dc: HDC, b: R) {
    let b = b.outward().meet(cv.rect());
    if b.is_empty() {
        return;
    }
    let (w, h) = (cv.w as i32, cv.h as i32);
    let origin = cv.origin;
    let info = capture::bitmap_info(w, -h, 32);
    let mut base: *const u32 = std::ptr::null();
    cv.rows(cv.rect(), |_, y, row| {
        if y == 0 {
            base = row.as_ptr();
        }
    });
    let (x, y) = ((b.x - origin.x) as i32, (b.y - origin.y) as i32);
    unsafe {
        // SAFETY: the bitmap is one block of w x h pixels that lives as long as the canvas
        SetDIBitsToDevice(
            dc,
            x,
            y,
            b.w as u32,
            b.h as u32,
            x,
            h - y - b.h as i32,
            0,
            h as u32,
            base.cast(),
            &info,
            DIB_RGB_COLORS,
        );
    }
}

pub(crate) fn show_cursor(c: Cursor) {
    let id = match c {
        Cursor::Hidden => {
            unsafe { SetCursor(None) };
            return;
        }
        Cursor::Arrow => IDC_ARROW,
        Cursor::Cross => IDC_CROSS,
        Cursor::Move => IDC_SIZEALL,
        Cursor::Hand => IDC_HAND,
        Cursor::Text => IDC_IBEAM,
        Cursor::SizeNS => IDC_SIZENS,
        Cursor::SizeWE => IDC_SIZEWE,
        Cursor::SizeNWSE => IDC_SIZENWSE,
        Cursor::SizeNESW => IDC_SIZENESW,
    };
    unsafe { SetCursor(LoadCursorW(None, id).ok()) };
}

impl App {
    fn mark(&mut self, what: &'static str) {
        let ms = self.started.elapsed().as_secs_f64() * 1e3;
        self.times.push((what, ms));
    }

    // ---------- the overlay ----------

    fn start_capture(&mut self) {
        if !matches!(self.stage, Stage::Idle) || self.busy_recording() {
            return;
        }
        self.dismiss_recorder();
        self.started = Instant::now();
        self.times.clear();
        self.hide_chip();
        self.close_shelf();
        // The picture comes with the next screen refresh: get everything else ready meanwhile
        let pending = self.grabber.begin();
        let all = pending.all;
        let windows = capture::windows_on_screen();
        self.prepare_overlay(all);
        self.mark("prepared");
        let Some(frame) = self.grabber.finish(pending) else {
            self.close_overlay();
            return self.notify(self.tx.no_capture);
        };
        self.mark("captured");
        let mouse = pointer();
        let (screen, k) = capture::monitor_at(mouse);
        let mut s = Select::new(
            &self.gfx,
            self.tx,
            Rc::new(frame),
            windows,
            (screen, k),
            mouse,
        );
        s.video = std::mem::take(&mut self.record_next);
        self.cursor = s.cursor();
        self.stage = Stage::Select(s);
        self.reveal_overlay();
        self.prepare_recorder();
    }

    /// Everything about the overlay that doesn't need the picture. It stays invisible (cloaked).
    fn prepare_overlay(&mut self, all: R) {
        self.canvas = Canvas::new(&self.gfx, all).ok();
        unsafe {
            cloak(self.overlay, true);
            let (x, y, w, h) = (all.x as i32, all.y as i32, all.w as i32, all.h as i32);
            let flags = SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOREDRAW;
            let _ = SetWindowPos(self.overlay, Some(HWND_TOPMOST), x, y, w, h, flags);
        }
    }
    /// The first thing to be seen is the finished picture.
    fn reveal_overlay(&mut self) {
        self.repaint(true);
        self.mark("drawn");
        cloak(self.overlay, false);
        unsafe {
            let _ = SetForegroundWindow(self.overlay);
            let _ = SetFocus(Some(self.overlay));
        }
        self.mark("shown");
        self.set_cursor();
    }

    fn close_overlay(&mut self) {
        self.stage = Stage::Idle;
        self.stop_waiting();
        self.canvas = None;
        unsafe {
            let _ = KillTimer(Some(self.overlay), TIMER);
            let _ = ReleaseCapture();
            let _ = ShowWindow(self.overlay, SW_HIDE);
        }
        self.grabber.trim();
        // Picture after all, or nothing
        if (self.recorder.as_ref()).is_some_and(|r| r.phase == Phase::Starting) {
            self.dismiss_recorder();
        }
    }

    /// Redraw what changed.
    fn repaint(&mut self, show: bool) {
        let Some(cv) = &mut self.canvas else { return };
        let dirty = match &mut self.stage {
            Stage::Idle | Stage::Wait => return,
            Stage::Select(s) => {
                let d = s.damage();
                d.iter().for_each(|q| s.paint(cv, *q));
                d
            }
            Stage::Edit(e) => {
                let d = e.damage();
                d.iter().for_each(|q| e.paint(cv, *q));
                d
            }
        };
        if show {
            self.present(&dirty);
        }
    }
    fn present(&mut self, dirty: &[R]) {
        if let Some(cv) = &mut self.canvas
            && !dirty.is_empty()
        {
            unsafe {
                let dc = GetDC(Some(self.overlay));
                dirty.iter().for_each(|q| blit(cv, dc, *q));
                ReleaseDC(Some(self.overlay), dc);
            }
        }
    }

    fn set_cursor(&self) {
        show_cursor(self.cursor);
    }

    /// An area was chosen: copy it at once, then offer to edit it.
    fn take(&mut self, area: R) {
        let Stage::Select(s) = std::mem::replace(&mut self.stage, Stage::Idle) else {
            return;
        };
        if s.video {
            return self.aim_recorder(area);
        }
        self.started = Instant::now();
        self.times.clear();
        let doc = Doc {
            crop: area,
            objs: vec![],
        };
        let (screen, k) = capture::monitor_at(area.center());
        // On a narrow screen everything shrinks rather than losing the end of the toolbar
        let k = k.min(screen.w / NARROWEST);
        let mut e = Editor::new(&self.gfx, self.tx, s.frame, doc, screen, k);
        e.styles = self.settings.styles.clone();
        let mut out = output(&e);
        let copied = self.copy(out.as_mut(), true);
        self.mark("on the clipboard");
        self.edited = false;
        if let Some(store) = &self.store {
            e.name = store.new_name();
        }
        self.record(&e, out);
        self.last = Some(Box::new(e));
        self.close_overlay();
        self.show_chip(pointer(), copied);
    }

    fn edit_last(&mut self) {
        let Some(mut e) = self.last.take() else {
            return;
        };
        self.hide_chip();
        e.reopen();
        self.cursor = Cursor::Cross;
        let all = e.frame.rect();
        self.stage = Stage::Edit(e);
        self.prepare_overlay(all);
        self.reveal_overlay();
    }

    fn copy(&self, picture: Option<&mut Canvas>, last: bool) -> bool {
        picture.is_some_and(|cv| clip::copy(self.main, cv, last).is_ok())
    }

    /// Keep it among the recent ones, with what is needed to go on editing.
    fn record(&self, e: &Editor, picture: Option<Canvas>) {
        let (Some(store), Some(mut cv)) = (&self.store, picture) else {
            return;
        };
        // One from the recent ones keeps its full size, so the crop can be widened again
        let area = e.limit.unwrap_or(e.doc.crop);
        let changed = !e.doc.objs.is_empty() || area != e.doc.crop;
        let work = changed.then(|| {
            let plain = Doc {
                crop: area,
                objs: vec![],
            };
            let source = paint::flatten(&e.gfx, &e.frame, &plain, e.k)?.image();
            Some(Work {
                source,
                doc: e.doc.moved(p(-area.x, -area.y)),
                k: e.k,
            })
        });
        store.save(Shot {
            name: e.name.clone(),
            image: cv.image(),
            work: work.flatten(),
            thumb: shelf::thumb_size(capture::monitor_at(pointer()).1),
        });
    }

    // ---------- recent screenshots ----------

    fn open_shelf(&mut self) {
        let Some(store) = &self.store else { return };
        if !matches!(self.stage, Stage::Idle) || self.shelf.is_some() {
            return;
        }
        if self
            .recorder
            .as_ref()
            .is_some_and(|r| r.phase == Phase::Ready)
        {
            // The area lies over everything
            return;
        }
        store.flush();
        let at = pointer();
        let (screen, k) = capture::work_area_at(at);
        let key = self.active.unwrap_or(self.settings.hotkey).name(self.tx);
        let mut s = Shelf::new(&self.gfx, self.tx, store.list(self.tx), screen, k, at, key);
        s.deleted = store.deleted();
        let a = s.area;
        self.hide_chip();
        self.last = None;
        self.shelf_canvas = Canvas::new(&self.gfx, a).ok();
        self.shelf = Some(s);
        self.shelf_pointer = Some(at);
        unsafe {
            cloak(self.shelf_window, true);
            let (x, y, w, h) = (a.x as i32, a.y as i32, a.w as i32, a.h as i32);
            let flags = SWP_SHOWWINDOW | SWP_NOREDRAW;
            let _ = SetWindowPos(self.shelf_window, Some(HWND_TOPMOST), x, y, w, h, flags);
            self.paint_shelf();
            cloak(self.shelf_window, false);
            let _ = SetForegroundWindow(self.shelf_window);
            let _ = SetFocus(Some(self.shelf_window));
        }
    }
    fn paint_shelf(&mut self) {
        if let (Some(s), Some(cv), Some(store)) =
            (&mut self.shelf, &mut self.shelf_canvas, &self.store)
        {
            s.load(store);
            s.paint(cv);
            unsafe {
                let dc = GetDC(Some(self.shelf_window));
                blit(cv, dc, s.area);
                ReleaseDC(Some(self.shelf_window), dc);
            }
        }
    }
    fn close_shelf(&mut self) {
        if self.shelf.take().is_some() {
            self.shelf_canvas = None;
            self.shelf_closed = Some(Instant::now());
            unsafe {
                let _ = KillTimer(Some(self.shelf_window), TIMER);
                let _ = ShowWindow(self.shelf_window, SW_HIDE);
            }
        }
    }

    /// Pass input to the panel, then do what was chosen and show the difference.
    fn shelf_input(&mut self, f: impl FnOnce(&mut Shelf) -> Option<Act>) {
        let Some(s) = &mut self.shelf else { return };
        if s.copied.is_some() {
            return;
        }
        let before = s.state();
        let act = f(s);
        if let Some(act) = act {
            self.shelf_act(act);
        }
        if self.shelf.as_ref().is_some_and(|s| s.state() != before) {
            self.paint_shelf();
        }
    }
    fn shelf_act(&mut self, act: Act) {
        let (Some(s), Some(store)) = (&mut self.shelf, &self.store) else {
            return;
        };
        let name = s.name().map(str::to_string);
        match (act, name) {
            (Act::Close, _) => self.close_shelf(),
            (Act::Folder, _) => {
                let dir = store.dir().to_path_buf();
                let _ = std::fs::create_dir_all(&dir);
                self.close_shelf();
                open_file(dir);
            }
            (Act::Open, Some(n)) => {
                let file = store.file(&n);
                self.close_shelf();
                open_file(file);
            }
            (Act::Delete, Some(n)) => {
                store.delete(&n);
                s.drop_selected();
                s.deleted = store.deleted();
            }
            (Act::Undo, _) => {
                if let Some(n) = store.restore() {
                    store.flush();
                    s.refill(store.list(self.tx), &n);
                    s.deleted = store.deleted();
                }
            }
            (Act::Copy, Some(n)) => {
                let file = store.file(&n);
                let done = if is_video(&file) {
                    clip::copy_file(self.main, &file).is_ok()
                } else {
                    let picture = store.image(&self.gfx.wic, &n);
                    let mut picture = picture.and_then(|i| canvas_of(&self.gfx, &i));
                    self.copy(picture.as_mut(), true)
                };
                if done {
                    if let Some(s) = &mut self.shelf {
                        s.copied = Some(s.sel);
                    }
                    // Long enough to see that it worked
                    unsafe { SetTimer(Some(self.shelf_window), TIMER, 350, None) };
                } else {
                    self.close_shelf();
                    self.notify(self.tx.no_copy);
                }
            }
            (Act::Edit, Some(n)) => self.edit_recent(&n),
            _ => {}
        }
    }

    /// Lay the picture over the frozen screen and edit it there.
    fn edit_recent(&mut self, name: &str) {
        let work = (self.store.as_ref()).and_then(|s| s.work(&self.gfx.wic, name));
        self.close_shelf();
        let Some(w) = work else {
            return self.notify(self.tx.no_open);
        };
        let (screen, k) = capture::monitor_at(pointer());
        let (iw, ih) = (w.source.w as f32, w.source.h as f32);
        let at = p(
            (screen.x + (screen.w - iw).max(0.0) / 2.0).round(),
            (screen.y + (screen.h - ih).max(0.0) / 2.0).round(),
        );
        let area = r(at.x, at.y, iw, ih);
        let pending = self.grabber.begin();
        self.prepare_overlay(pending.all.union(area));
        let Some(frame) = self.grabber.finish(pending) else {
            self.close_overlay();
            return self.notify(self.tx.no_capture);
        };
        // Annotations keep the scale they were drawn at
        let k = if w.k > 0.0 {
            w.k
        } else {
            k.min(screen.w / NARROWEST)
        };
        let frame = Rc::new(frame.with(&w.source, at));
        let mut e = Editor::new(&self.gfx, self.tx, frame, w.doc.moved(at), screen, k);
        e.styles = self.settings.styles.clone();
        e.limit = Some(area);
        e.name = name.to_string();
        // The editor says the picture is on the clipboard, so it has to be
        if !self.copy(output(&e).as_mut(), true) {
            e.say(self.tx.clipboard_busy);
        }
        self.edited = false;
        self.cursor = Cursor::Cross;
        self.stage = Stage::Edit(Box::new(e));
        self.reveal_overlay();
        self.set_timer();
    }

    /// After every event in the overlay: do what the editor asks and show the result.
    fn settle(&mut self) {
        if let Stage::Select(s) = &self.stage {
            self.cursor = s.cursor();
            self.set_cursor();
            self.prepare_recorder();
        }
        let Stage::Edit(e) = &mut self.stage else {
            return self.repaint(true);
        };
        let asks = std::mem::take(&mut e.asks);
        let now = Instant::now();
        if asks.copy {
            self.edited = true;
            // A moment later, so a run of nudges doesn't copy the image every time
            self.copy_at = Some(now + Duration::from_millis(120));
        }
        if asks.paste
            && let Some(t) = clip::text(self.main)
        {
            e.insert(&t);
        }
        let to_save = asks.save.then(|| (e.name.clone(), output(e)));
        let due = asks.copy_now || self.copy_at.is_some_and(|t| t <= now);
        if asks.close {
            return self.leave_editor(false);
        }
        self.cursor = e.cursor;
        if let Some((name, picture)) = to_save {
            self.save_from_editor(&name, picture);
        }
        if due {
            self.copy_at = None;
            self.edited |= !asks.copy_now;
            let Stage::Edit(e) = &self.stage else { return };
            if !self.copy(output(e).as_mut(), asks.copy_now)
                && let Stage::Edit(e) = &mut self.stage
            {
                e.say(self.tx.clipboard_busy);
            }
        }
        self.set_cursor();
        self.repaint(true);
        self.set_timer();
    }

    fn set_timer(&self) {
        let Stage::Edit(e) = &self.stage else { return };
        let next = e.deadline().into_iter().chain(self.copy_at).min();
        unsafe {
            match next {
                Some(t) => {
                    let ms = t.saturating_duration_since(Instant::now()).as_millis() as u32;
                    SetTimer(Some(self.overlay), TIMER, ms.max(10), None);
                }
                None => {
                    let _ = KillTimer(Some(self.overlay), TIMER);
                }
            }
        }
    }

    /// Copy the final image and close. `chip` offers to come back to it.
    fn leave_editor(&mut self, chip: bool) {
        let Stage::Edit(mut e) = std::mem::replace(&mut self.stage, Stage::Idle) else {
            return;
        };
        e.close();
        e.asks = Default::default();
        self.copy_at = None;
        let mut copied = true;
        if std::mem::take(&mut self.edited) {
            let mut out = output(&e);
            copied = self.copy(out.as_mut(), true);
            self.record(&e, out);
        }
        if self.settings.styles != e.styles {
            self.settings.styles = e.styles.clone();
            self.settings.save();
        }
        self.close_overlay();
        if chip || !copied {
            self.last = Some(e);
            self.show_chip(pointer(), copied);
        }
    }

    // ---------- the chip ----------

    fn show_chip(&mut self, near: P, copied: bool) {
        let title = if copied {
            self.tx.copied
        } else {
            self.tx.not_copied
        };
        self.chip_copied = copied;
        self.show_picture(near, title, 5000);
    }
    fn show_picture(&mut self, near: P, title: &str, ms: u32) {
        let Some(e) = &self.last else { return };
        let c = e.doc.crop;
        let picture = output(e).map(|mut cv| cv.image());
        let says = Says {
            title,
            size: &format!("{} × {}", c.w, c.h),
            main: self.tx.edit,
            save: true,
        };
        self.show_chip_with(near, picture, says, ms);
    }
    fn show_chip_with(&mut self, near: P, picture: Option<Image>, says: Says, ms: u32) {
        let screen = capture::monitor_at(near);
        let face = Chip::new(&self.gfx, self.tx, picture, says, near, screen);
        let area = face.area;
        let Ok(mut cv) = Canvas::new(&self.gfx, area) else {
            return;
        };
        face.paint(&mut cv);
        self.chip_canvas = Some(cv);
        self.face = Some(face);
        self.chip_near = near;
        self.watch_clicks(true);
        unsafe {
            let flags = SWP_SHOWWINDOW | SWP_NOACTIVATE;
            let (x, y, w, h) = (area.x as i32, area.y as i32, area.w as i32, area.h as i32);
            let _ = SetWindowPos(self.chip, Some(HWND_TOPMOST), x, y, w, h, flags);
            let _ = InvalidateRect(Some(self.chip), None, false);
            SetTimer(Some(self.chip), TIMER, ms, None);
        }
    }
    fn hide_chip(&mut self) {
        self.chip_canvas = None;
        if self.face.take().is_some() {
            self.watch_clicks(false);
        }
        self.video = None;
        unsafe {
            let _ = KillTimer(Some(self.chip), TIMER);
            let _ = ShowWindow(self.chip, SW_HIDE);
        }
    }
    /// Nobody needs the chip any more. The screenshot is still with the recent ones.
    fn dismiss_chip(&mut self) {
        self.hide_chip();
        self.last = None;
    }
    /// The pointer moved over the chip, or left it.
    fn chip_moved(&mut self, q: Option<P>) {
        if let (Some(f), Some(cv)) = (&mut self.face, &mut self.chip_canvas) {
            let o = f.area;
            if f.moved(q.map(|q| q + p(o.x, o.y))) {
                f.paint(cv);
                let _ = unsafe { InvalidateRect(Some(self.chip), None, false) };
            }
        }
    }
    fn chip_clicked(&mut self, q: P) {
        let part = (self.face.as_ref()).and_then(|f| f.part_at(q + p(f.area.x, f.area.y)));
        match part {
            None => {}
            Some(Part::Close) => self.dismiss_chip(),
            Some(Part::Save) => self.save_from_chip(),
            Some(Part::Main) => match self.video.take() {
                Some(f) => {
                    self.hide_chip();
                    open_file(f);
                }
                None => self.edit_last(),
            },
        }
    }
    /// While the chip is open Windows reports every click to it, wherever that is. A click anywhere
    /// else means that work goes on, and still does there what it always does.
    fn watch_clicks(&self, on: bool) {
        let mouse = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
            hwndTarget: if on { self.chip } else { HWND::default() },
        };
        // Without it the chip still closes by itself
        let _ = unsafe { RegisterRawInputDevices(&[mouse], size_of_val(&mouse) as u32) };
    }
    fn clicked_somewhere(&mut self) {
        if (self.face.as_ref()).is_some_and(|f| !f.area.has(pointer())) {
            self.dismiss_chip();
        }
    }

    // ---------- saving as a file ----------

    /// Open the save dialog. Its number and its process, or why there is none.
    fn ask_where(
        &mut self,
        name: &str,
        picture: Option<Canvas>,
        over: Option<HWND>,
    ) -> std::result::Result<(usize, u32), String> {
        let mut cv = picture.ok_or_else(|| Error::from(E_OUTOFMEMORY).message())?;
        let name = match name {
            "" => recent::time_name(),
            _ => name.to_string(),
        };
        self.dialogs += 1;
        let id = self.dialogs;
        save::launch(self.main, id, cv.image(), &name, over)
            .map(|pid| (id, pid))
            .map_err(|why| why.to_string())
    }
    fn save_from_chip(&mut self) {
        let Some(editor) = self.last.take() else {
            return;
        };
        let (near, copied) = (self.chip_near, self.chip_copied);
        self.hide_chip();
        match self.ask_where(&editor.name, output(&editor), None) {
            Ok((id, _)) => self.saves.push(Saving {
                id,
                editor,
                near,
                copied,
            }),
            Err(why) => self.notify(&(self.tx.not_saved)(&why)),
        }
    }
    /// The editor stays on the screen behind the dialog, but takes no input until that is closed.
    fn save_from_editor(&mut self, name: &str, picture: Option<Canvas>) {
        if self.asking.is_some() {
            return;
        }
        match self.ask_where(name, picture, Some(self.overlay)) {
            Ok((id, pid)) => {
                self.asking = Some(Asking { id, pid, away: 0 });
                unsafe {
                    let _ = EnableWindow(self.overlay, false);
                    SetTimer(Some(self.overlay), AWAY, 250, None);
                }
            }
            Err(why) => {
                if let Stage::Edit(e) = &mut self.stage {
                    e.say(&(self.tx.not_saved)(&why));
                }
            }
        }
    }
    fn stop_waiting(&mut self) {
        if self.asking.take().is_some() {
            unsafe {
                let _ = KillTimer(Some(self.overlay), AWAY);
                let _ = EnableWindow(self.overlay, true);
            }
        }
    }
    /// While the dialog is open nothing tells the editor that someone switched to another program,
    /// which it would cover.
    fn look_for_others(&mut self) {
        let Some(a) = &mut self.asking else { return };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
        let known = [0, a.pid, std::process::id()].contains(&pid);
        a.away = if known { 0 } else { a.away + 1 };
        // Not just for the moment between two windows
        if a.away == 3 {
            self.leave_editor(true);
        }
    }
    /// A save dialog was closed, and the file is written.
    fn save_done(&mut self, id: usize) {
        let Some(outcome) = save::outcome(id) else {
            return;
        };
        if self.asking.as_ref().is_some_and(|a| a.id == id) {
            self.stop_waiting();
            unsafe {
                let _ = SetForegroundWindow(self.overlay);
                let _ = SetFocus(Some(self.overlay));
            }
            if let Stage::Edit(e) = &mut self.stage {
                match &outcome {
                    Outcome::Saved(f) => e.say(&(self.tx.saved)(&f.display().to_string())),
                    Outcome::Failed(why) => e.say(&(self.tx.not_saved)(why)),
                    Outcome::Cancelled => {}
                }
            }
            return self.settle();
        }
        if let Outcome::Failed(why) = &outcome {
            self.notify(&(self.tx.not_saved)(why));
        }
        let Some(i) = self.saves.iter().position(|s| s.id == id) else {
            // The editor was left meanwhile
            return;
        };
        let s = self.saves.swap_remove(i);
        // Not over whatever was started since
        let busy = !matches!(self.stage, Stage::Idle) || self.busy_recording();
        if busy || self.face.is_some() || self.shelf.is_some() {
            return;
        }
        self.last = Some(s.editor);
        match outcome {
            Outcome::Saved(_) => {
                self.chip_copied = s.copied;
                self.show_picture(s.near, self.tx.saved_it, 2500);
            }
            _ => self.show_chip(s.near, s.copied),
        }
    }

    fn hotkey_pressed(&mut self) {
        if self.busy_recording() {
            return self.stop_recording();
        }
        match &self.stage {
            // Pressed twice: not a new one but the recent ones
            Stage::Select(s) if !s.dragging() && self.store.is_some() => {
                self.close_overlay();
                self.open_shelf();
            }
            Stage::Idle if self.last.is_some() => self.edit_last(),
            _ => self.start_capture(),
        }
    }

    // ---------- recording ----------

    /// Start the process that records as soon as Video is chosen, so that it is ready in time.
    fn prepare_recorder(&mut self) {
        let video = matches!(&self.stage, Stage::Select(s) if s.video);
        if !video || self.recorder.is_some() {
            return;
        }
        self.recordings += 1;
        let id = self.recordings;
        let name = match &self.store {
            Some(s) => s.new_name(),
            None => recent::time_name(),
        };
        let key = self.active.map(|h| h.name(self.tx)).unwrap_or_default();
        record::launch(self.main, id, name.clone(), key);
        self.recorder = Some(Recorder {
            id,
            name,
            window: None,
            area: None,
            phase: Phase::Starting,
        });
    }
    /// Not needed any more. If it is still starting it is told once it says hello.
    fn dismiss_recorder(&mut self) {
        if let Some(h) = self.recorder.take().and_then(|r| r.window) {
            let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
    }
    /// The area to record was chosen. It stays on the screen until the recorder shows it.
    fn aim_recorder(&mut self, area: R) {
        let Some(rec) = &mut self.recorder else {
            return self.close_overlay();
        };
        rec.area = Some(area);
        self.stage = Stage::Wait;
        unsafe { SetTimer(Some(self.main), RECORDER, 8000, None) };
        self.tell_recorder();
    }
    fn tell_recorder(&mut self) {
        let Some(rec) = &mut self.recorder else {
            return;
        };
        if let Some(h) = rec.window
            && let Some(a) = rec.area.take()
        {
            unsafe {
                // It takes the keyboard for Enter and Esc
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let at = WPARAM(record::pack(p(a.x, a.y)) as usize);
                let size = LPARAM(record::pack(p(a.w, a.h)));
                let _ = PostMessageW(Some(h), record::SHOW, at, size);
            }
        }
    }
    fn busy_recording(&self) -> bool {
        let phase = self.recorder.as_ref().map(|r| r.phase);
        matches!(phase, Some(Phase::Recording | Phase::Stopping))
    }
    fn stop_recording(&mut self) {
        if let Some(rec) = &mut self.recorder
            && rec.phase == Phase::Recording
            && let Some(h) = rec.window
        {
            rec.phase = Phase::Stopping;
            let _ = unsafe { PostMessageW(Some(h), record::STOP, WPARAM(0), LPARAM(0)) };
        }
    }

    /// Something from the process that records. `id` says which one, as there may have been others.
    fn recorder_says(&mut self, what: u32, id: usize, more: isize) {
        if what == record::RESCUED {
            return self.notify(self.tx.video_rescued);
        }
        let known = self.recorder.as_ref().is_some_and(|r| r.id == id);
        let Some(rec) = self.recorder.as_mut().filter(|_| known) else {
            if what == record::HELLO {
                let h = HWND(std::ptr::with_exposed_provenance_mut(more as usize));
                let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
            return;
        };
        match what {
            record::HELLO => {
                rec.window = Some(HWND(std::ptr::with_exposed_provenance_mut(more as usize)));
                self.tell_recorder();
            }
            record::SHOWN => {
                rec.phase = Phase::Ready;
                self.end_wait();
            }
            record::ACTIVE => {
                rec.phase = Phase::Recording;
                self.add_tray();
            }
            record::SOUND => {
                self.settings.sound = more != 0;
                self.settings.save();
            }
            record::CUT => {
                let why = record::reason(more);
                self.notify(&(self.tx.video_cut)(&why));
            }
            record::FAILED => {
                let why = record::reason(more);
                self.recorder = None;
                self.add_tray();
                self.notify(&(self.tx.no_video)(&why));
            }
            record::DONE => {
                let name = std::mem::take(&mut rec.name);
                self.recorder = None;
                self.add_tray();
                self.show_video(&name, record::unpack(more));
            }
            // Without having said anything: cancelled, or it was stopped from outside
            record::GONE => {
                let failed = rec.phase == Phase::Starting;
                self.recorder = None;
                self.end_wait();
                if let Stage::Select(s) = &mut self.stage {
                    // Or it would be started again and again
                    s.video = false;
                    self.settle();
                }
                self.add_tray();
                record::launch_rescue(self.main);
                if failed {
                    self.notify(&(self.tx.no_video)(""));
                }
            }
            _ => {}
        }
    }
    fn end_wait(&mut self) {
        let _ = unsafe { KillTimer(Some(self.main), RECORDER) };
        if matches!(self.stage, Stage::Wait) {
            self.close_overlay();
        }
    }
    /// The recorder doesn't answer.
    fn give_up_waiting(&mut self) {
        self.dismiss_recorder();
        self.end_wait();
        self.notify(&(self.tx.no_video)(""));
    }

    /// A video is ready: copy it, and offer to play it.
    fn show_video(&mut self, name: &str, near: P) {
        let files = record::files(&self.settings, name);
        let copied = clip::copy_file(self.main, &files.done).is_ok();
        let picture = Image::load(&self.gfx.wic, &files.thumb.to_string_lossy()).ok();
        if self.store.is_none() {
            // Nothing else will show it
            let _ = std::fs::remove_file(&files.thumb);
        }
        let seconds = sink::length(&files.done).unwrap_or_default().round() as u64;
        let bytes = files.done.metadata().map_or(0, |m| m.len());
        let size = format!("{}, {}", clock(seconds), megabytes(bytes, self.tx));
        self.last = None;
        self.close_shelf();
        let title = if copied {
            self.tx.copied
        } else {
            self.tx.not_copied
        };
        let says = Says {
            title,
            size: &size,
            main: self.tx.play,
            save: false,
        };
        self.show_chip_with(near, picture, says, 9000);
        self.video = Some(files.done);
    }

    // ---------- hotkey and tray ----------

    fn register(&mut self, h: Hotkey) -> bool {
        unsafe {
            let _ = UnregisterHotKey(Some(self.main), HOTKEY);
            let m = HOT_KEY_MODIFIERS(h.mods) | MOD_NOREPEAT;
            let ok = RegisterHotKey(Some(self.main), HOTKEY, m, h.key).is_ok();
            self.active = ok.then_some(h);
            ok
        }
    }
    /// Use the chosen hotkey, or a stand-in when another program has it.
    fn start_hotkey(&mut self) {
        let want = self.settings.hotkey;
        self.snipping = want == PRTSC && snipping::has_prtsc();
        self.let_go = false;
        if !self.snipping && self.register(want) {
            return;
        }
        // Ctrl+PrtSc, Ctrl+Shift+PrtSc, Pause, Ctrl+F12, Ctrl+Alt+S
        let others = [
            (2, PRINT_SCREEN),
            (6, PRINT_SCREEN),
            (0, 0x13),
            (2, 0x7b),
            (3, 0x53),
        ];
        for (mods, key) in others {
            if self.register(Hotkey { mods, key }) {
                break;
            }
        }
        self.retry_in(2000);
        let tx = self.tx;
        if let (true, Some(h)) = (self.snipping, self.active) {
            // Once is enough; the tray menu goes on offering it
            if !self.settings.told_prtsc {
                self.settings.told_prtsc = true;
                self.settings.save();
                if setup::has_arg("--installed") {
                    // Setup has just asked
                    self.notify(&(tx.ready)(&h.name(tx)));
                } else {
                    self.notify(&(tx.prtsc_not_ours)(&h.name(tx)));
                    self.offers_prtsc = true;
                }
            }
            return;
        }
        let want = want.name(tx);
        self.notify(&match self.active {
            Some(h) => (tx.using_other)(&want, &h.name(tx)),
            None => (tx.using_none)(&want),
        });
    }

    /// Switch to the chosen hotkey once the other program lets go of it.
    fn retry_hotkey(&mut self) {
        let want = self.settings.hotkey;
        if want == PRTSC && self.active != Some(want) {
            if snipping::has_prtsc() {
                (self.snipping, self.let_go) = (true, false);
                return self.retry_in(2000);
            }
            // Asking for it before Windows has let go would be answered with yes and get nothing
            if self.snipping && !self.let_go {
                self.let_go = true;
                return self.retry_in(400);
            }
        }
        let done = self.active == Some(want) || {
            let m = HOT_KEY_MODIFIERS(want.mods) | MOD_NOREPEAT;
            // Under another number, so the stand-in keeps working if this fails
            let free = unsafe { RegisterHotKey(Some(self.main), HOTKEY + 1, m, want.key).is_ok() };
            if free {
                let _ = unsafe { UnregisterHotKey(Some(self.main), HOTKEY + 1) };
                self.register(want);
                self.add_tray();
                if std::mem::take(&mut self.snipping) {
                    self.notify(&(self.tx.ready)(&want.name(self.tx)));
                }
            }
            free
        };
        if done {
            let _ = unsafe { KillTimer(Some(self.main), RETRY) };
        } else {
            self.retry_in(2000);
        }
    }
    fn retry_in(&self, ms: u32) {
        unsafe { SetTimer(Some(self.main), RETRY, ms, None) };
    }

    /// Use PrtSc instead of the Snipping Tool. Only ever after a click that says so.
    fn take_prtsc(&mut self) {
        self.settings.hotkey = PRTSC;
        self.settings.save();
        (self.snipping, self.let_go) = (true, false);
        if snipping::set(false) {
            setup::took_prtsc();
        } else {
            // Not allowed to: show where it can be switched off. It is noticed when that happens
            let open = w!("open");
            unsafe { ShellExecuteW(None, open, snipping::PAGE, None, None, SW_SHOWNORMAL) };
        }
        self.retry_hotkey();
    }

    fn tray_data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.main,
            uID: 1,
            ..Default::default()
        }
    }
    /// The taskbar may have become light or dark, or larger.
    fn theme_changed(&mut self) {
        let ink = tray_ink();
        let new = [false, true].map(|r| tray_icon(&self.gfx, ink, r).unwrap_or_default());
        let old = std::mem::replace(&mut self.tray, new);
        self.add_tray();
        for h in old {
            let _ = unsafe { DestroyIcon(h) };
        }
    }
    fn add_tray(&self) {
        let mut d = self.tray_data();
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        d.uCallbackMessage = TRAY;
        let recording = self.busy_recording();
        d.hIcon = self.tray[usize::from(recording)];
        let tip = match self.active {
            Some(h) if recording => (self.tx.tray_recording)(&h.name(self.tx)),
            Some(h) if self.store.is_some() => (self.tx.tray_with_recent)(&h.name(self.tx)),
            Some(h) => (self.tx.tray)(&h.name(self.tx)),
            None => setup::NAME.into(),
        };
        fill(&mut d.szTip, &tip);
        unsafe {
            if !Shell_NotifyIconW(NIM_ADD, &d).as_bool() {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
            }
        }
    }
    fn notify(&mut self, s: &str) {
        self.offers_prtsc = false;
        let mut d = self.tray_data();
        d.uFlags = NIF_INFO;
        fill(&mut d.szInfo, s);
        fill(&mut d.szInfoTitle, setup::NAME);
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
    }

    /// None follows Windows.
    fn set_language(&mut self, lang: Option<Lang>) {
        self.settings.lang = lang;
        self.settings.save();
        self.tx = self.settings.texts();
        // The chip on the screen and its editor are still in the old one
        self.hide_chip();
        if let Some(e) = &mut self.last {
            e.tx = self.tx;
        }
        self.saves.iter_mut().for_each(|s| s.editor.tx = self.tx);
        self.add_tray();
    }

    // ---------- updates ----------

    /// Not right away: starting Windows is busy enough.
    fn start_updates(&mut self) {
        // Only setup can update, and only what it has installed
        if self.settings.updates && setup::is_installed() {
            let wait = if update::testing() { 500 } else { 120_000 };
            unsafe { SetTimer(Some(self.main), UPDATES, wait, None) };
        }
    }
    /// Every hour: is there something to say, and is it time to look again? Neither while
    /// someone is taking or editing a screenshot.
    fn update_tick(&mut self) {
        let capturing = !matches!(self.stage, Stage::Idle) || self.recorder.is_some();
        let busy = capturing || self.shelf.is_some();
        let mut wait = 60 * 60 * 1000;
        if busy {
            wait = 60 * 1000;
        } else {
            let news = self.offer.filter(|v| self.settings.offered != Some(*v));
            if let Some(v) = news {
                self.notify(&(self.tx.update_ready)(&v.to_string()));
                self.settings.offered = news;
                self.settings.save();
            }
            if self.checked.is_none_or(|t| t.elapsed() >= DAY) {
                self.checked = Some(Instant::now());
                update::check(self.main);
            }
        }
        unsafe { SetTimer(Some(self.main), UPDATES, wait, None) };
    }
    fn update_found(&mut self, v: Version) {
        if self.settings.updates && v > Version::own() {
            self.offer = Some(v);
            self.update_tick();
        }
    }
    fn get_update(&mut self) {
        if let Some(v) = self.offer {
            self.notify(&(self.tx.updating)(&v.to_string()));
            update::get();
        }
    }
    fn switch_updates(&mut self) {
        self.settings.updates = !self.settings.updates;
        self.settings.save();
        self.offer = None;
        self.checked = None;
        if self.settings.updates {
            self.update_tick();
        } else {
            let _ = unsafe { KillTimer(Some(self.main), UPDATES) };
        }
    }

    // ---------- choosing a hotkey ----------

    fn open_setup(&mut self) {
        // Free it, so pressing the current one arrives here instead of capturing
        let _ = unsafe { UnregisterHotKey(Some(self.main), HOTKEY) };
        self.setup_note = match self.active {
            Some(h) => (self.tx.esc_keeps)(&h.name(self.tx)),
            None => self.tx.esc_cancels.into(),
        };
        let (screen, k) = capture::monitor_at(pointer());
        let (w, h) = ((380.0 * k).round(), (110.0 * k).round());
        let c = screen.center();
        let area = r((c.x - w / 2.0).round(), (c.y - h / 2.0).round(), w, h);
        self.setup_canvas = Canvas::new(&self.gfx, area).ok();
        self.paint_setup();
        unsafe {
            let (x, y) = (area.x as i32, area.y as i32);
            let top = Some(HWND_TOPMOST);
            let _ = SetWindowPos(self.setup, top, x, y, w as i32, h as i32, SWP_SHOWWINDOW);
            let _ = SetForegroundWindow(self.setup);
            let _ = SetFocus(Some(self.setup));
        }
    }
    fn paint_setup(&mut self) {
        let Some(cv) = &mut self.setup_canvas else {
            return;
        };
        let area = cv.rect();
        let k = area.w / 380.0;
        cv.draw(area, |cv| {
            cv.fill(area, 0xffffff, 1.0);
            let c = area.center();
            let at = |dy: f32| c + p(0.0, dy * k);
            cv.label(
                self.tx.press_shortcut,
                at(-14.0),
                18.0 * k,
                true,
                Align::Center,
                INK,
            );
            cv.label(
                &self.setup_note,
                at(18.0),
                14.0 * k,
                false,
                Align::Center,
                0x53625f,
            );
        });
        let _ = unsafe { InvalidateRect(Some(self.setup), None, false) };
    }
    fn setup_key(&mut self, key: u32) {
        if key == u32::from(VK_ESCAPE.0) {
            return self.close_setup();
        }
        let bit = |k, b| if down(k) { b } else { 0 };
        let win = bit(VK_LWIN, 8) | bit(VK_RWIN, 8);
        let mods = bit(VK_MENU, 1) | bit(VK_CONTROL, 2) | bit(VK_SHIFT, 4) | win;
        let h = Hotkey { mods, key };
        if matches!(key, 0x10..=0x12 | 0x5b | 0x5c) {
            return;
        }
        if !h.allowed() {
            self.setup_note = self.tx.add_modifier.into();
            return self.paint_setup();
        }
        let before = self.active;
        let snipping = h == PRTSC && snipping::has_prtsc();
        if !snipping && self.register(h) {
            self.settings.hotkey = h;
            self.settings.save();
            self.close_setup();
        } else {
            self.active = before;
            self.setup_note = (self.tx.shortcut_taken)(&h.name(self.tx));
            self.paint_setup();
        }
    }
    fn close_setup(&mut self) {
        self.setup_canvas = None;
        let _ = unsafe { ShowWindow(self.setup, SW_HIDE) };
        if let Some(h) = self.active {
            self.register(h);
        }
        self.add_tray();
    }
}

/// The finished picture.
fn output(e: &Editor) -> Option<Canvas> {
    paint::flatten(&e.gfx, &e.frame, &e.doc, e.k)
}
fn canvas_of(gfx: &Rc<Gfx>, i: &Image) -> Option<Canvas> {
    let mut cv = Canvas::new(gfx, r(0.0, 0.0, i.w as f32, i.h as f32)).ok()?;
    cv.put(i, P::default());
    Some(cv)
}
fn is_video(file: &std::path::Path) -> bool {
    file.extension().is_some_and(|e| e == "mp4")
}
/// Open with whatever Windows uses for it. Can take a while, so not on this thread.
fn open_file(path: std::path::PathBuf) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let file = HSTRING::from(path.as_os_str());
        ShellExecuteW(None, w!("open"), &file, None, None, SW_SHOWNORMAL);
    });
}

fn fill(to: &mut [u16], s: &str) {
    let n = to.len() - 1;
    for (o, c) in to[..n].iter_mut().zip(s.encode_utf16()) {
        *o = c;
    }
}

fn cloak(h: HWND, on: bool) {
    let v = BOOL::from(on);
    let _ = unsafe { DwmSetWindowAttribute(h, DWMWA_CLOAK, (&raw const v).cast(), 4) };
}

/// Light on a dark taskbar and dark on a light one, or whatever a contrast theme uses for text.
fn tray_ink() -> u32 {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let at = Some((&raw mut contrast).cast());
    let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETHIGHCONTRAST, contrast.cbSize, at, flags);
        if contrast.dwFlags.contains(HCF_HIGHCONTRASTON) {
            // Blue, green, red
            return GetSysColor(COLOR_WINDOWTEXT).swap_bytes() >> 8;
        }
    }
    let theme = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
    match snipping::number(theme, "SystemUsesLightTheme") {
        Some(0) => 0xffffff,
        _ => 0,
    }
}
/// An icon of the size the taskbar shows.
fn tray_icon(gfx: &Rc<Gfx>, ink: u32, recording: bool) -> Option<HICON> {
    unsafe {
        let taskbar = FindWindowW(w!("Shell_TrayWnd"), None).unwrap_or_default();
        let dpi = match GetDpiForWindow(taskbar) {
            0 => GetDpiForSystem(),
            dpi => dpi,
        };
        let n = GetSystemMetricsForDpi(SM_CXSMICON, dpi);
        let px = icons::tray(gfx, n as usize, ink, recording).ok()?;
        // Not used because the picture has alpha, but there must be one
        let mask = vec![0u8; (n as usize).div_ceil(16) * 2 * n as usize];
        let mask = CreateBitmap(n, n, 1, 1, Some(mask.as_ptr().cast()));
        let color = CreateBitmap(n, n, 1, 32, Some(px.as_ptr().cast()));
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            hbmMask: mask,
            hbmColor: color,
            ..Default::default()
        });
        let _ = DeleteObject(mask.into());
        let _ = DeleteObject(color.into());
        icon.ok()
    }
}

/// What Windows says after a change between light and dark.
fn changed_colors(what: LPARAM) -> bool {
    let what = PCWSTR(std::ptr::with_exposed_provenance(what.0 as usize));
    // SAFETY: with this message it is a text or null
    !what.is_null() && unsafe { what.as_wide() == w!("ImmersiveColorSet").as_wide() }
}

/// Runs its own message loop, so the app must not be borrowed meanwhile.
fn tray_menu(main: HWND) {
    let state = with(|a| (a.tx, a.active, a.store.is_some(), a.settings.lang));
    let updates = with(|a| (a.offer, a.settings.updates));
    let video = with(|a| (a.busy_recording(), a.settings.smooth));
    let (Some((tx, hotkey, recent, lang)), Some((offer, updates))) = (state, updates) else {
        return;
    };
    let (recording, smooth) = video.unwrap_or_default();
    let capture = match hotkey {
        Some(h) => format!("{}\t{}", tx.capture, h.name(tx)),
        None => tx.capture.into(),
    };
    let picked = unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let add_to = |m, flags, id, s: &str| {
            let s = wide(s);
            let _ = AppendMenuW(m, flags, id, PCWSTR(s.as_ptr()));
        };
        let add = |flags, id, s: &str| add_to(m, flags, id, s);
        let ticked = |on| if on { MF_CHECKED } else { MF_UNCHECKED };
        if recording {
            add(MF_STRING, M_STOP, tx.stop_recording);
            add(MF_SEPARATOR, 0, "");
        }
        if let Some(v) = offer.filter(|_| !recording) {
            add(MF_STRING, M_UPDATE, &(tx.update_to)(&v.to_string()));
            add(MF_SEPARATOR, 0, "");
        }
        if !recording {
            add(MF_STRING, M_CAPTURE, &capture);
            add(MF_STRING, M_RECORD, tx.record_video);
        }
        if recent {
            add(MF_STRING, M_RECENT, tx.recent);
        }
        add(MF_SEPARATOR, 0, "");
        add(MF_STRING, M_HOTKEY, tx.change_shortcut);
        if hotkey != Some(PRTSC) && snipping::has_prtsc() {
            add(MF_STRING, M_PRTSC, tx.take_prtsc);
        }
        // Goes away together with the menu it is in
        if let Ok(langs) = CreatePopupMenu() {
            add_to(langs, ticked(lang.is_none()), M_LANG, tx.like_windows);
            add_to(langs, MF_SEPARATOR, 0, "");
            for (i, l) in LANGS.into_iter().enumerate() {
                let tick = ticked(lang == Some(l));
                add_to(langs, tick, M_LANG + 1 + i, l.texts().language);
            }
            add(MF_POPUP, langs.0 as usize, tx.choose_language);
        }
        add(ticked(smooth), M_SMOOTH, tx.smooth_video);
        let tick = ticked(setup::starts_with_windows(setup::NAME));
        add(tick, M_STARTUP, tx.start_with_windows);
        if setup::is_installed() {
            add(ticked(updates), M_UPDATES, tx.check_updates);
        }
        add(MF_SEPARATOR, 0, "");
        add(MF_STRING, M_EXIT, tx.exit);
        let first = match recording {
            true => M_STOP,
            false if recent => M_RECENT,
            false => M_CAPTURE,
        };
        let _ = SetMenuDefaultItem(m, first as u32, 0);
        let q = pointer();
        // Without this the menu stays open when clicking elsewhere
        let _ = SetForegroundWindow(main);
        let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
        let id = TrackPopupMenu(m, flags, q.x as i32, q.y as i32, None, main, None);
        let _ = DestroyMenu(m);
        id.0 as usize
    };
    match picked {
        // Posted, so the menu is gone from the screen first
        M_CAPTURE | M_RECORD => unsafe {
            with(|a| a.record_next = picked == M_RECORD);
            SetTimer(Some(main), TIMER, 150, None);
        },
        M_STOP => {
            with(App::stop_recording);
        }
        M_SMOOTH => {
            with(|a| {
                a.settings.smooth = !a.settings.smooth;
                a.settings.save();
            });
        }
        M_RECENT => unsafe {
            let _ = PostMessageW(Some(main), RECENT, WPARAM(0), LPARAM(0));
        },
        M_HOTKEY => unsafe {
            let _ = PostMessageW(Some(main), SETUP, WPARAM(0), LPARAM(0));
        },
        M_PRTSC => {
            with(App::take_prtsc);
        }
        M_STARTUP => {
            let on = setup::starts_with_windows(setup::NAME);
            let exe = std::env::current_exe().ok().filter(|_| !on);
            setup::start_with_windows(setup::NAME, exe.as_deref());
        }
        M_UPDATE => {
            with(App::get_update);
        }
        M_UPDATES => {
            with(App::switch_updates);
        }
        M_LANG.. => {
            let lang = (picked - M_LANG).checked_sub(1).map(|i| LANGS[i]);
            with(|a| a.set_language(lang));
        }
        M_EXIT => unsafe {
            let _ = DestroyWindow(main);
        },
        _ => {}
    }
}

// ---------- window procedures ----------

unsafe extern "system" fn main_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_HOTKEY => {
                with(App::hotkey_pressed);
            }
            CAPTURE => {
                with(App::start_capture);
            }
            RECENT => {
                with(App::open_shelf);
            }
            SETUP => {
                with(App::open_setup);
            }
            WM_TIMER if w.0 == RETRY => {
                with(App::retry_hotkey);
            }
            WM_TIMER if w.0 == UPDATES => {
                with(App::update_tick);
            }
            WM_TIMER if w.0 == RECORDER => {
                with(App::give_up_waiting);
            }
            save::DONE => {
                with(|a| a.save_done(w.0));
            }
            record::HELLO..=record::RESCUED => {
                with(|a| a.recorder_says(m, w.0, l.0));
            }
            update::FOUND => {
                with(|a| a.update_found(Version::unpack(l.0)));
            }
            WM_TIMER => {
                let _ = KillTimer(Some(h), TIMER);
                with(App::start_capture);
            }
            TRAY => match l.0 as u32 {
                WM_LBUTTONUP => {
                    with(|a| {
                        // The click that closed the panel by taking the focus
                        let just = Duration::from_millis(400);
                        if a.busy_recording() {
                            a.stop_recording();
                        } else if a.shelf_closed.is_some_and(|t| t.elapsed() < just) {
                            a.shelf_closed = None;
                        } else if a.store.is_some() {
                            a.open_shelf();
                        } else {
                            a.start_capture();
                        }
                    });
                }
                WM_RBUTTONUP => tray_menu(h),
                NIN_BALLOONUSERCLICK => {
                    with(|a| {
                        if std::mem::take(&mut a.offers_prtsc) {
                            a.take_prtsc();
                        }
                    });
                }
                _ => {}
            },
            WM_DISPLAYCHANGE => {
                with(|a| {
                    a.grabber = Grabber::new();
                    a.theme_changed();
                });
            }
            WM_SETTINGCHANGE if changed_colors(l) => {
                with(App::theme_changed);
            }
            WM_CLOSE => {
                // An update or Windows wants it closed: keep what is being edited
                with(|a| {
                    if matches!(a.stage, Stage::Edit(_)) {
                        a.leave_editor(false);
                    }
                });
                // A recording finishes by itself
                let _ = DestroyWindow(h);
            }
            WM_DESTROY => {
                with(|a| {
                    a.dismiss_recorder();
                    let _ = Shell_NotifyIconW(NIM_DELETE, &a.tray_data());
                });
                PostQuitMessage(0);
            }
            _ if with(|a| a.taskbar_created) == Some(m) => {
                // Explorer restarted and forgot the icon
                with(|a| a.add_tray());
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

unsafe extern "system" fn overlay_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let here = |a: &App| at(l) + a.canvas.as_ref().map_or(P::default(), |c| c.origin);
        match m {
            WM_MOUSEMOVE => {
                with(|a| {
                    let q = here(a);
                    match &mut a.stage {
                        Stage::Idle | Stage::Wait => return,
                        Stage::Select(s) => {
                            let (screen, k) = capture::monitor_at(q);
                            (s.screen, s.k) = (screen, k);
                            s.moved(q);
                        }
                        Stage::Edit(e) => e.moved(q, mods()),
                    }
                    a.settle();
                });
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => {
                with(|a| {
                    let q = here(a);
                    let right = m == WM_RBUTTONDOWN || m == WM_RBUTTONDBLCLK;
                    SetCapture(h);
                    match &mut a.stage {
                        Stage::Idle | Stage::Wait => {}
                        Stage::Select(_) if right => a.close_overlay(),
                        Stage::Select(s) => s.down(q),
                        Stage::Edit(e) => {
                            if m != WM_LBUTTONDBLCLK || !e.double(q) {
                                e.down(q, right, mods());
                            }
                        }
                    }
                    a.settle();
                });
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                with(|a| {
                    let q = here(a);
                    let right = m == WM_RBUTTONUP;
                    let _ = ReleaseCapture();
                    let mut chosen = None;
                    match &mut a.stage {
                        Stage::Idle | Stage::Wait => {}
                        Stage::Select(s) if !right => chosen = s.up(q),
                        Stage::Select(_) => {}
                        Stage::Edit(e) => e.up(q, right),
                    }
                    match chosen {
                        Some(area) => a.take(area),
                        None => a.settle(),
                    }
                });
            }
            WM_CAPTURECHANGED => {
                with(|a| {
                    if let Stage::Edit(e) = &mut a.stage {
                        e.cancel();
                        a.settle();
                    }
                });
            }
            WM_MOUSEWHEEL => {
                with(|a| {
                    if let Stage::Edit(e) = &mut a.stage {
                        e.wheel((w.0 >> 16) as i16 as f32, mods());
                        a.settle();
                    }
                });
            }
            WM_KEYDOWN => {
                with(|a| {
                    let (key, repeat) = (w.0 as u16, l.0 & (1 << 30) != 0);
                    match &mut a.stage {
                        Stage::Idle | Stage::Wait => {}
                        Stage::Select(_) if key == VK_ESCAPE.0 => a.close_overlay(),
                        Stage::Select(s) => {
                            // The same key in every keyboard layout
                            if key == VK_R.0 && !repeat && !s.dragging() {
                                s.video = !s.video;
                                a.settle();
                            }
                        }
                        Stage::Edit(e) => {
                            e.key(key, mods(), repeat);
                            a.settle();
                        }
                    }
                });
            }
            WM_KEYUP => {
                with(|a| {
                    if let Stage::Edit(e) = &mut a.stage {
                        e.key_up(w.0 as u16);
                        a.settle();
                    }
                });
            }
            WM_CHAR => {
                with(|a| {
                    if let Stage::Edit(e) = &mut a.stage {
                        // Characters beyond the basic plane arrive as two halves
                        thread_local!(static HALF: std::cell::Cell<u16> = const { std::cell::Cell::new(0) });
                        let c = w.0 as u16;
                        if (0xd800..0xdc00).contains(&c) {
                            HALF.set(c);
                            return;
                        }
                        let pair = [HALF.replace(0), c];
                        let units = if pair[0] == 0 { &pair[1..] } else { &pair[..] };
                        for c in char::decode_utf16(units.iter().copied()).flatten() {
                            e.char(c);
                        }
                        a.settle();
                    }
                });
            }
            WM_TIMER if w.0 == AWAY => {
                with(App::look_for_others);
            }
            WM_TIMER => {
                with(|a| {
                    if let Stage::Edit(e) = &mut a.stage {
                        e.tick(Instant::now());
                        a.settle();
                    }
                });
            }
            WM_ACTIVATE if w.0 & 0xffff == 0 => {
                // Alt+Tab or the Windows key: get out of the way, keeping the work
                with(|a| match a.stage {
                    Stage::Idle | Stage::Wait => {}
                    Stage::Select(_) => a.close_overlay(),
                    // To the save dialog
                    Stage::Edit(_) if a.asking.is_some() => {}
                    Stage::Edit(_) => a.leave_editor(true),
                });
            }
            WM_CLOSE => {
                with(|a| match a.stage {
                    Stage::Edit(_) => a.leave_editor(false),
                    _ => a.close_overlay(),
                });
            }
            WM_SETCURSOR => {
                with(|a| a.set_cursor());
                return LRESULT(1);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                with(|a| {
                    if let Some(cv) = &mut a.canvas {
                        let all = cv.rect();
                        blit(cv, dc, all);
                    }
                });
                let _ = EndPaint(h, &ps);
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

unsafe extern "system" fn shelf_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_MOUSEMOVE => {
                with(|a| {
                    // Windows also reports a pointer that merely lies where the panel opened
                    if a.shelf_pointer.is_some_and(|q| q == pointer()) {
                        return;
                    }
                    a.shelf_pointer = None;
                    a.shelf_input(|s| {
                        s.moved(at(l) + p(s.area.x, s.area.y));
                        None
                    });
                });
            }
            WM_LBUTTONUP => {
                with(|a| a.shelf_input(|s| s.press(at(l) + p(s.area.x, s.area.y))));
            }
            WM_MOUSEWHEEL => {
                with(|a| {
                    a.shelf_input(|s| {
                        s.wheel((w.0 >> 16) as i16 as f32 / 120.0, at(l));
                        None
                    });
                });
            }
            WM_KEYDOWN => {
                with(|a| a.shelf_input(|s| s.key(w.0 as u16, mods())));
            }
            WM_TIMER | WM_CLOSE => {
                with(App::close_shelf);
            }
            WM_ACTIVATE if w.0 & 0xffff == 0 => {
                with(App::close_shelf);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                with(|a| {
                    if let Some(cv) = &mut a.shelf_canvas {
                        let all = cv.rect();
                        blit(cv, dc, all);
                    }
                });
                let _ = EndPaint(h, &ps);
            }
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(None, IDC_ARROW).ok());
                return LRESULT(1);
            }
            WM_ERASEBKGND => return LRESULT(1),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

fn paint_small(h: HWND, pick: fn(&mut App) -> &mut Option<Canvas>) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        with(|a| {
            if let Some(cv) = pick(a) {
                let all = cv.rect();
                blit(cv, dc, all);
            }
        });
        let _ = EndPaint(h, &ps);
    }
}

/// Whether what the mouse reports is that a button went down.
fn is_press(l: LPARAM) -> bool {
    let mut input = RAWINPUT::default();
    let mut n = size_of_val(&input) as u32;
    let head = size_of::<RAWINPUTHEADER>() as u32;
    let from = HRAWINPUT(std::ptr::with_exposed_provenance_mut(l.0 as usize));
    let to = (&raw mut input).cast();
    let got = unsafe { GetRawInputData(from, RID_INPUT, Some(to), &mut n, head) };
    if got == u32::MAX || input.header.dwType != RIM_TYPEMOUSE.0 {
        return false;
    }
    // SAFETY: it is from a mouse
    let buttons = unsafe { input.data.mouse.Anonymous.Anonymous.usButtonFlags };
    let any = RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN | RI_MOUSE_MIDDLE_BUTTON_DOWN;
    u32::from(buttons) & any != 0
}

unsafe extern "system" fn chip_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_PAINT => paint_small(h, |a| &mut a.chip_canvas),
            WM_LBUTTONUP => {
                with(|a| a.chip_clicked(at(l)));
            }
            WM_RBUTTONUP => {
                with(App::dismiss_chip);
            }
            WM_MOUSEMOVE => {
                // Stay while the pointer is on it
                let _ = KillTimer(Some(h), TIMER);
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut t);
                with(|a| a.chip_moved(Some(at(l))));
            }
            WM_MOUSELEAVE => {
                with(|a| {
                    a.chip_moved(None);
                    if a.face.is_some() {
                        SetTimer(Some(h), TIMER, 2500, None);
                    }
                });
            }
            WM_INPUT => {
                if is_press(l) {
                    with(App::clicked_somewhere);
                }
                return DefWindowProcW(h, m, w, l);
            }
            WM_TIMER => {
                with(App::dismiss_chip);
            }
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(None, IDC_HAND).ok());
                return LRESULT(1);
            }
            WM_ERASEBKGND => return LRESULT(1),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

/// The window for choosing a shortcut.
unsafe extern "system" fn setup_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_PAINT => paint_small(h, |a| &mut a.setup_canvas),
            // Windows only reports the release of PrtSc
            WM_KEYUP | WM_SYSKEYUP if w.0 == PRINT_SCREEN as usize => {
                with(|a| a.setup_key(PRINT_SCREEN));
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                with(|a| a.setup_key(w.0 as u32));
            }
            WM_ACTIVATE if w.0 & 0xffff == 0 => {
                with(App::close_setup);
            }
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(None, IDC_ARROW).ok());
                return LRESULT(1);
            }
            WM_ERASEBKGND => return LRESULT(1),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

// ---------- starting ----------

pub(crate) fn window(class: PCWSTR, proc: WNDPROC, ex: WINDOW_EX_STYLE) -> Result<HWND> {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: proc,
            hInstance: inst,
            lpszClassName: class,
            ..Default::default()
        });
        let h = CreateWindowExW(
            ex,
            class,
            w!("FlintScreen"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(inst),
            None,
        )?;
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&raw const on).cast(),
            4,
        );
        Ok(h)
    }
}

fn create() -> Result<()> {
    let gfx = Gfx::new()?;
    let tool = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    let main = window(MAIN, Some(main_proc), WS_EX_TOOLWINDOW)?;
    let overlay = window(w!("FlintOverlay"), Some(overlay_proc), tool)?;
    let chip = window(w!("FlintChip"), Some(chip_proc), tool | WS_EX_NOACTIVATE)?;
    let setup = window(w!("FlintSetup"), Some(setup_proc), tool)?;
    let shelf_window = window(w!("FlintRecent"), Some(shelf_proc), tool)?;
    for h in [chip, setup, shelf_window] {
        let round = DWMWCP_ROUND;
        let at = (&raw const round).cast();
        let _ = unsafe { DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, at, 4) };
    }
    let settings = Settings::load();
    let dir = std::env::current_exe().map(|e| e.with_file_name("recent"));
    let store = (dir.ok().filter(|_| settings.recent > 0)).map(|d| Store::new(d, settings.recent));
    let app = App {
        tray: [false, true].map(|r| tray_icon(&gfx, tray_ink(), r).unwrap_or_default()),
        gfx,
        tx: settings.texts(),
        main,
        overlay,
        chip,
        setup,
        stage: Stage::Idle,
        grabber: Grabber::new(),
        canvas: None,
        last: None,
        video: None,
        recorder: None,
        recordings: 0,
        record_next: false,
        chip_canvas: None,
        face: None,
        chip_near: P::default(),
        chip_copied: false,
        saves: vec![],
        asking: None,
        dialogs: 0,
        setup_canvas: None,
        setup_note: String::new(),
        settings,
        store,
        shelf_window,
        shelf: None,
        shelf_canvas: None,
        shelf_pointer: None,
        shelf_closed: None,
        active: None,
        snipping: false,
        let_go: false,
        offers_prtsc: false,
        copy_at: None,
        edited: false,
        cursor: Cursor::Arrow,
        taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        offer: None,
        checked: None,
        times: vec![],
        started: Instant::now(),
    };
    APP.with(|a| *a.borrow_mut() = Some(app));
    Ok(())
}

fn pump() {
    unsafe {
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if setup::run() || update::run() || record::run() || save::run() {
            return Ok(());
        }
        if setup::has_arg("--bench") {
            return bench();
        }
        let once = CreateMutexW(None, false, w!("FlintScreenshotTool"));
        let already = GetLastError() == ERROR_ALREADY_EXISTS;
        // For testing next to one in daily use
        let apart = setup::has_arg("--apart");
        if once.is_ok() && already && !apart {
            // Starting it again means "take a screenshot"
            if let Ok(h) = FindWindowW(MAIN, None) {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let _ = PostMessageW(Some(h), CAPTURE, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }
    }
    create()?;
    with(|a| {
        // First, because without an icon messages don't show; then again with the shortcut
        a.add_tray();
        a.start_hotkey();
        a.add_tray();
        // Otherwise there is a message about the shortcut already
        if setup::has_arg("--installed") && a.active == Some(a.settings.hotkey) {
            a.notify(&(a.tx.ready)(&a.settings.hotkey.name(a.tx)));
        }
        if setup::has_arg("--updated") && a.active == Some(a.settings.hotkey) {
            a.notify(&(a.tx.updated)(&Version::own().to_string()));
        }
        a.start_updates();
        // The computer or the program stopped in the middle of a recording
        record::launch_rescue(a.main);
    });
    pump();
    // Release the graphics objects now: during thread shutdown it is too late and crashes
    drop(APP.with(|a| a.borrow_mut().take()));
    Ok(())
}

/// Measure on the real screen: `FlintScreen --bench`. Shows the overlay a few times for a moment and
/// leaves the clipboard alone.
fn bench() -> Result<()> {
    use windows::Win32::System::ProcessStatus::*;
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mem = || unsafe {
        let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
        let n = size_of_val(&c) as u32;
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut c).cast(), n);
        (
            c.PrivateUsage as f64 / 1048576.0,
            c.WorkingSetSize as f64 / 1048576.0,
        )
    };
    let t = Instant::now();
    create()?;
    println!("start          {:6.1} ms", t.elapsed().as_secs_f64() * 1e3);
    println!(
        "idle           {:6.1} MB private, {:.1} MB in use",
        mem().0,
        mem().1
    );
    with(|a| {
        let w = a.grabber.begin();
        let all = w.all;
        if let (Some(f), Some(g)) = (a.grabber.fast(w), capture::gdi(all)) {
            let same = f.px.iter().zip(&g.px).filter(|(a, b)| a == b).count();
            println!(
                "fast copy equals GDI copy in {:.1}% of pixels",
                same as f64 / f.px.len() as f64 * 100.0
            );
        } else {
            println!("fast copy not available, using GDI");
        }
    });
    for i in 0..6 {
        std::thread::sleep(Duration::from_millis(250));
        with(|a| {
            a.start_capture();
            let _ = unsafe { DwmFlush() };
            a.mark("next frame");
            let s: Vec<_> = a
                .times
                .iter()
                .map(|t| format!("{} {:.1}", t.0, t.1))
                .collect();
            println!("capture {i}      {}", s.join(", "));
            if i == 5 {
                let Stage::Select(s) = &mut a.stage else {
                    return;
                };
                let c = s.screen.center();
                let t = Instant::now();
                for j in 0..60 {
                    if let Stage::Select(s) = &mut a.stage {
                        if j == 20 {
                            s.down(c);
                        }
                        s.moved(c + p(j as f32 * 9.0 - 180.0, j as f32 * 5.0 - 100.0));
                    }
                    a.repaint(true);
                }
                println!(
                    "pointer move   {:6.2} ms each",
                    t.elapsed().as_secs_f64() * 1e3 / 60.0
                );
                println!("overlay open   {:6.1} MB private", mem().0);
                let Stage::Select(s) = &a.stage else { return };
                let doc = Doc {
                    crop: s.screen,
                    objs: vec![],
                };
                let mut e = Editor::new(&a.gfx, a.tx, s.frame.clone(), doc, s.screen, s.k);
                let t = Instant::now();
                let mut cv = paint::flatten(&e.gfx, &e.frame, &e.doc, 1.0).expect("a canvas");
                let n = clip::dib(&mut cv).len();
                println!(
                    "copy {:.0} MB     {:6.1} ms (whole screen, without the clipboard itself)",
                    n as f64 / 1e6,
                    t.elapsed().as_secs_f64() * 1e3
                );
                drop(cv);
                e.damage();
                e.down(c, false, Mods::default());
                let t = Instant::now();
                for j in 0..60 {
                    e.moved(c + p(j as f32 * 8.0, j as f32 * 4.0), Mods::default());
                    if let Some(cv) = &mut a.canvas {
                        e.damage().iter().for_each(|q| e.paint(cv, *q));
                    }
                }
                println!(
                    "draw an arrow  {:6.2} ms per step",
                    t.elapsed().as_secs_f64() * 1e3 / 60.0
                );
            }
            a.close_overlay();
        });
    }
    std::thread::sleep(Duration::from_millis(500));
    println!(
        "idle again     {:6.1} MB private, {:.1} MB in use",
        mem().0,
        mem().1
    );
    Ok(())
}
