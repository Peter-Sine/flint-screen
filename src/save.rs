//! "Save as…": the save dialog of Windows, in a process of its own. The dialog loads the shell with
//! everything other programs have added to it, and none of that ever leaves a process again. The
//! one that captures stays small, and nothing in there can stop it.
//!
//! The picture goes to that process through its standard input, and what became of it comes back
//! through its standard output.

use crate::image::{self, Image};
use crate::{app, capture};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// To the main window: the save dialog with this number is done. `outcome` has the rest.
pub const DONE: u32 = WM_APP + 15;
/// The hidden window behind the dialog, for setup to find.
pub const WINDOW: PCWSTR = w!("FlintSave");
/// Under this Windows remembers the last folder.
const PLACE: GUID = GUID::from_u128(0x5d0b7c52_3f0e_4a57_9c1b_6e1f0a7d2b94);

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Saved(PathBuf),
    Cancelled,
    /// And why.
    Failed(String),
}
static OUTCOMES: Mutex<Vec<(usize, Outcome)>> = Mutex::new(vec![]);

/// Take what became of the dialog with this number.
pub fn outcome(id: usize) -> Option<Outcome> {
    let mut all = OUTCOMES.lock().ok()?;
    let i = all.iter().position(|o| o.0 == id)?;
    Some(all.swap_remove(i).1)
}

/// Ask where to save `picture`. `over` is a window that covers the screen: the dialog stays above
/// it and gives it the keyboard back. Returns the process with the dialog.
pub fn launch(
    main: HWND,
    id: usize,
    picture: Image,
    name: &str,
    over: Option<HWND>,
) -> std::io::Result<u32> {
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--save-as")
        .args([picture.w.to_string(), picture.h.to_string()])
        .arg(over.map_or(0, |h| h.0 as usize).to_string())
        .arg(name)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let pid = child.id();
    // The click was for us, so only we can let it come to the front
    let _ = unsafe { AllowSetForegroundWindow(pid) };
    let main = main.0 as usize;
    std::thread::spawn(move || {
        if let Some(mut to) = child.stdin.take() {
            // If it is gone already its answer says so
            let _ = to.write_all(image::bytes(&picture.px));
        }
        drop(picture);
        let answer = child.wait_with_output();
        let outcome = answer.map_or_else(
            |why| Outcome::Failed(why.to_string()),
            |a| read_answer(a.status.success(), &String::from_utf8_lossy(&a.stdout)),
        );
        if let Ok(mut all) = OUTCOMES.lock() {
            all.push((id, outcome));
        }
        let main = HWND(std::ptr::with_exposed_provenance_mut(main));
        let _ = unsafe { PostMessageW(Some(main), DONE, WPARAM(id), LPARAM(0)) };
    });
    Ok(pid)
}

fn answer(o: &Outcome) -> String {
    match o {
        Outcome::Saved(file) => format!("saved {}", file.display()),
        Outcome::Cancelled => "cancelled ".into(),
        Outcome::Failed(why) => format!("failed {why}"),
    }
}
fn read_answer(ended_well: bool, s: &str) -> Outcome {
    match s.split_once(' ') {
        Some(("saved", file)) => Outcome::Saved(file.into()),
        Some(("cancelled", _)) => Outcome::Cancelled,
        Some(("failed", why)) => Outcome::Failed(why.into()),
        // Closed from outside, as setup does
        _ if ended_well => Outcome::Cancelled,
        _ => Outcome::Failed(String::new()),
    }
}

/// Do what this copy was started for, if that is saving.
pub fn run() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ["--save-as", w, h, over, name] = args[..] else {
        return false;
    };
    let (Ok(w), Ok(h), Ok(over)) = (w.parse(), h.parse(), over.parse::<usize>()) else {
        return true;
    };
    let over = (over != 0).then(|| HWND(std::ptr::with_exposed_provenance_mut(over)));
    // Read while the dialog is open, so it doesn't wait for a large picture
    let picture = std::thread::spawn(move || read_picture(w, h, &mut std::io::stdin().lock()));
    let picked = pick(name, over);
    if let Some(h) = over {
        // Back to the editor at once, not when the file is written
        unsafe {
            let _ = EnableWindow(h, true);
            let _ = SetForegroundWindow(h);
        }
    }
    let outcome = match picked {
        Ok(None) => Outcome::Cancelled,
        Err(why) => Outcome::Failed(why.message()),
        Ok(Some(file)) => {
            let picture = picture.join().ok().flatten();
            let done = (picture.ok_or_else(|| Error::from(E_FAIL)))
                .and_then(|p| write(&p, &file).map(|()| file));
            done.map_or_else(|why| Outcome::Failed(why.message()), Outcome::Saved)
        }
    };
    let _ = std::io::stdout().write_all(answer(&outcome).as_bytes());
    // Whatever the shell still has going on doesn't matter any more
    std::process::exit(0)
}

fn read_picture(w: usize, h: usize, from: &mut impl Read) -> Option<Image> {
    let mut px = vec![0; w.checked_mul(h)?];
    from.read_exact(image::bytes_mut(&mut px)).ok()?;
    Some(Image { w, h, px })
}

unsafe extern "system" fn owner_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_CLOSE {
        // Setup wants to replace the program
        std::process::exit(0);
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// Left to itself the dialog opens in the corner of the first screen. This moves it to the middle of
/// the screen with the pointer, when it is about to be seen: before that Windows moves it too.
unsafe extern "system" fn center(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    static DONE: AtomicBool = AtomicBool::new(false);
    unsafe {
        // SAFETY: that is what this kind of hook is given
        let m = &*(l.0 as *const CWPRETSTRUCT);
        let h = m.hwnd;
        let mut class = [0; 16];
        let n = GetClassNameW(h, &mut class) as usize;
        let dialog = String::from_utf16_lossy(&class[..n]) == "#32770";
        let shows = m.message == WM_SHOWWINDOW && m.wParam.0 != 0;
        if shows && dialog && !DONE.swap(true, Ordering::Relaxed) {
            let (screen, _) = capture::work_area_at(app::pointer());
            let mid = screen.center();
            let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            // On a screen with another scale its size changes with the first move
            for _ in 0..2 {
                let mut at = RECT::default();
                let _ = GetWindowRect(h, &mut at);
                let x = mid.x as i32 - (at.right - at.left) / 2;
                let y = mid.y as i32 - (at.bottom - at.top) / 2;
                let (x, y) = (x.max(screen.x as i32), y.max(screen.y as i32));
                let _ = SetWindowPos(h, None, x, y, 0, 0, flags);
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

/// The dialog. None if it was cancelled.
fn pick(name: &str, over: Option<HWND>) -> Result<Option<PathBuf>> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
        let behind = app::window(WINDOW, Some(owner_proc), WS_EX_TOOLWINDOW)?;
        if over.is_some() {
            // What belongs to it is above everything too
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            SetWindowPos(behind, Some(HWND_TOPMOST), 0, 0, 0, 0, flags)?;
        }
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetClientGuid(&PLACE)?;
        d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT)?;
        d.SetFileTypes(&[
            COMDLG_FILTERSPEC {
                pszName: w!("PNG"),
                pszSpec: w!("*.png"),
            },
            COMDLG_FILTERSPEC {
                pszName: w!("JPG"),
                pszSpec: w!("*.jpg;*.jpeg"),
            },
        ])?;
        d.SetDefaultExtension(w!("png"))?;
        d.SetFileName(&HSTRING::from(name))?;
        if let Ok(place) = pictures() {
            // Only until something was saved somewhere else
            let place: Result<IShellItem> =
                SHCreateItemFromParsingName(&HSTRING::from(place.as_path()), None);
            if let Ok(place) = place {
                let _ = d.SetDefaultFolder(&place);
            }
        }
        let _ = SetWindowsHookExW(WH_CALLWNDPROCRET, Some(center), None, GetCurrentThreadId());
        // Above the editor, or a window like any other
        match d.Show(over.map(|_| behind)) {
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            shown => shown?,
        }
        let chosen = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let file = PathBuf::from(chosen.to_string()?);
        CoTaskMemFree(Some(chosen.0.cast()));
        Ok(Some(with_ending(file, d.GetFileTypeIndex()? == 2)))
    }
}

/// The Screenshots folder.
fn pictures() -> Result<PathBuf> {
    let known = |id| unsafe {
        let w = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let s = w.to_string();
        CoTaskMemFree(Some(w.0.cast()));
        Ok::<_, Error>(PathBuf::from(s?))
    };
    let dir = known(&FOLDERID_Screenshots)
        .or_else(|_| Ok::<_, Error>(known(&FOLDERID_Pictures)?.join("Screenshots")))?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn is_jpg(file: &Path) -> bool {
    let e = file.extension().unwrap_or_default().to_string_lossy();
    e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg")
}
/// What the file ends in says what is written. Any other ending gets one that is right, under a
/// name that is still free, as nobody was asked about replacing that one.
fn with_ending(file: PathBuf, jpg: bool) -> PathBuf {
    let png = |f: &Path| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
    if is_jpg(&file) || png(&file) {
        return file;
    }
    let ending = if jpg { "jpg" } else { "png" };
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    (1..)
        .map(|i| match i {
            1 => file.with_file_name(format!("{name}.{ending}")),
            _ => file.with_file_name(format!("{name} ({i}).{ending}")),
        })
        .find(|f| !f.exists())
        .expect("a free name")
}

fn write(picture: &Image, file: &Path) -> Result<()> {
    let new = !file.exists();
    let done = picture.save(&image::factory()?, &file.to_string_lossy(), is_jpg(file));
    if done.is_err() && new {
        // Half a file is of no use
        let _ = std::fs::remove_file(file);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_survive() {
        for o in [
            Outcome::Saved(r"C:\Übung\Снимок 1 (2).png".into()),
            Outcome::Cancelled,
            Outcome::Failed("There is not enough space on the disk.".into()),
        ] {
            assert_eq!(read_answer(true, &answer(&o)), o);
        }
        assert_eq!(read_answer(true, ""), Outcome::Cancelled);
        assert_eq!(read_answer(false, ""), Outcome::Failed(String::new()));
    }

    #[test]
    fn a_picture_arrives_whole_or_not_at_all() {
        let px: Vec<u32> = (0..12).map(|i| 0xff000000 | (i * 70_001)).collect();
        let bytes = image::bytes(&px).to_vec();
        let got = read_picture(4, 3, &mut &bytes[..]).unwrap();
        assert_eq!((got.w, got.h, &got.px), (4, 3, &px));
        assert!(read_picture(4, 3, &mut &bytes[..47]).is_none());
        assert!(read_picture(usize::MAX, 2, &mut &bytes[..]).is_none());
    }

    #[test]
    fn the_ending_fits_what_is_written() {
        let dir = std::env::temp_dir().join(format!("flint-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let to = |name: &str, jpg| with_ending(dir.join(name), jpg);
        assert_eq!(to("a.png", true), dir.join("a.png"));
        assert_eq!(to("a.JPEG", false), dir.join("a.JPEG"));
        assert_eq!(to("a", false), dir.join("a.png"));
        assert_eq!(to("version 1.2", true), dir.join("version 1.2.jpg"));
        std::fs::write(dir.join("a.gif.png"), "x").unwrap();
        assert_eq!(to("a.gif", false), dir.join("a.gif (2).png"));

        // Both kinds can be read again
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let wic = image::factory().unwrap();
        let px = (0..64 * 48)
            .map(|i| 0xff204060 | ((i % 64) << 17))
            .collect();
        let picture = Image { w: 64, h: 48, px };
        let load = |f: &Path| Image::load(&wic, &f.to_string_lossy()).unwrap();
        let (png, jpg) = (to("p.png", false), to("p.jpg", false));
        write(&picture, &png).unwrap();
        write(&picture, &jpg).unwrap();
        assert_eq!(load(&png), picture);
        let got = load(&jpg);
        assert_eq!((got.w, got.h), (64, 48));
        let off = |a: u32, b: u32| {
            let part = |s: u32| ((a >> s) & 255).abs_diff((b >> s) & 255);
            part(0).max(part(8)).max(part(16))
        };
        let worst = got.px.iter().zip(&picture.px).map(|(a, b)| off(*a, *b));
        assert!(worst.max().unwrap() < 24);
        assert_eq!(&std::fs::read(&jpg).unwrap()[..2], [0xff, 0xd8]);
        assert_eq!(&std::fs::read(&png).unwrap()[1..4], b"PNG");

        // Nothing is left behind where nothing can be written
        assert!(write(&picture, &dir.join("missing").join("p.png")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
