//! Installing, updating and uninstalling. There is no separate installer: a copy of the program
//! with "setup" in its file name installs itself. Everything is for the current user only, so
//! no administrator is needed.
//!
//! `--quiet` asks nothing. `--apart` uses other names everywhere, for testing next to the
//! installed one.

use crate::app::{MAIN, wide};
use crate::recent;
use crate::settings::INI;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

type Outcome<T> = std::result::Result<T, String>;

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const UNINSTALL: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
pub const NAME: &str = "FlintScreen";
/// What it was called up to version 0.2.
const OLD_NAME: &str = "Flint";
const OLD_INI: &str = "flint.ini";
const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn has_arg(name: &str) -> bool {
    std::env::args().skip(1).any(|a| a == name)
}

/// Do what this copy was started for, if that is installing or uninstalling.
pub fn run() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let named_setup =
        (exe.file_stem()).is_some_and(|n| n.to_string_lossy().to_lowercase().contains("setup"));
    let remove = has_arg("--uninstall");
    if !named_setup && !remove {
        return false;
    }
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let name = if has_arg("--apart") {
        "FlintScreen Test"
    } else {
        NAME
    };
    let quiet = has_arg("--quiet");
    let done = Place::new(name).and_then(|p| match remove {
        true => p.uninstall(&exe, quiet),
        false => p.install(&exe, quiet),
    });
    if let Err(why) = done {
        if quiet {
            std::process::exit(1);
        }
        say(&why, MB_OK | MB_ICONWARNING);
    }
    true
}

fn say(s: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let (s, title) = (wide(s), w!("FlintScreen"));
    unsafe { MessageBoxW(None, PCWSTR(s.as_ptr()), title, style | MB_SETFOREGROUND) }
}

/// Where everything goes.
struct Place {
    name: String,
    dir: PathBuf,
    exe: PathBuf,
    shortcut: PathBuf,
    key: String,
}

impl Place {
    fn new(name: &'static str) -> Outcome<Place> {
        Place::at(name.to_string(), "FlintScreen.exe")
    }
    fn at(name: String, exe: &str) -> Outcome<Place> {
        let dir = known(&FOLDERID_UserProgramFiles)?.join(&name);
        Ok(Place {
            exe: dir.join(exe),
            shortcut: known(&FOLDERID_Programs)?.join(format!("{name}.lnk")),
            key: format!("{UNINSTALL}\\{name}"),
            dir,
            name,
        })
    }

    // ---------- installing ----------

    fn install(&self, setup: &Path, quiet: bool) -> Outcome<()> {
        let fresh = !self.exe.exists();
        // Only one can have the shortcut, so copies elsewhere have to make room too
        let mut running = self.running(self.name == NAME);
        let old = Place::at(self.name.replace(NAME, OLD_NAME), "flint.exe")?;
        if self.name != NAME {
            running.extend(old.running(false));
        }
        let renamed = fresh && old.exe.exists();
        let old_data = if fresh && !has_data(&self.dir) {
            self.find_data(&old, setup, &running)
        } else {
            None
        };
        if !quiet {
            let before = read(&self.key, "DisplayVersion").unwrap_or_default();
            let come = if old_data.is_some() {
                "\n\nYour settings and recent screenshots come along."
            } else {
                ""
            };
            let ask = if renamed {
                format!(
                    "Flint is now called FlintScreen. Update to {VERSION}?\n\nYour settings and \
                     recent screenshots move along, and the old version is removed."
                )
            } else if fresh {
                format!(
                    "Install FlintScreen {VERSION}?\n\nIt goes in {} and starts with Windows, which you \
                     can turn off in its tray menu.{come}",
                    self.dir.display()
                )
            } else {
                format!(
                    "{}\n\nSettings and recent screenshots stay.",
                    change(&before)
                )
            };
            if say(&ask, MB_OKCANCEL | MB_ICONQUESTION) != IDOK {
                return Ok(());
            }
        }
        // Reading and writing instead of copying leaves the "from the internet" mark behind,
        // which would make Windows ask at every start
        let program = std::fs::read(setup).map_err(|e| format!("Setup can't be read. {e}"))?;
        self.close(&running)?;
        let fail = |e: std::io::Error| format!("FlintScreen could not be installed. {e}");
        std::fs::create_dir_all(&self.dir).map_err(fail)?;
        // Never half a program: the finished file takes the place of the old one
        let new = self.dir.join("FlintScreen.new");
        std::fs::write(&new, &program).map_err(fail)?;
        patiently(|| std::fs::rename(&new, &self.exe)).map_err(fail)?;
        if let Some(from) = &old_data {
            copy_data(from, &self.dir).map_err(|e| {
                format!(
                    "FlintScreen is installed, but not everything could be brought over from {}. {e}",
                    from.display()
                )
            })?;
        }
        self.register(program.len())?;
        let start = if renamed {
            starts_with_windows(&old.name)
        } else {
            fresh || starts_with_windows(&self.name)
        };
        if start {
            start_with_windows(&self.name, Some(&self.exe));
        }
        // Only now that everything is in the new place
        if renamed {
            old.retire(old_data.is_some_and(|d| d == old.dir));
        }
        let mut start = std::process::Command::new(&self.exe);
        start.arg("--installed").current_dir(&self.dir);
        if self.name != NAME {
            start.arg("--apart");
        }
        start
            .spawn()
            .map_err(|e| format!("FlintScreen is installed but did not start. {e}"))?;
        Ok(())
    }

    /// Settings and screenshots from before it was installed.
    fn find_data(&self, old: &Place, setup: &Path, running: &[(u32, PathBuf)]) -> Option<PathBuf> {
        let autostart = read(RUN, &old.name).map(|s| PathBuf::from(s.trim_matches('"')));
        let programs = running.iter().map(|r| r.1.clone());
        std::iter::once(old.exe.clone())
            .chain(programs)
            .chain(autostart)
            .chain([setup.to_path_buf()])
            .filter_map(|f| Some(f.parent()?.to_path_buf()))
            .find(|d| *d != self.dir && has_data(d))
    }

    /// The Start menu and the list of installed apps.
    fn register(&self, size: usize) -> Outcome<()> {
        let exe = self.exe.display();
        let texts = [
            ("DisplayName", self.name.clone()),
            ("DisplayVersion", VERSION.to_string()),
            ("DisplayIcon", exe.to_string()),
            ("InstallLocation", self.dir.display().to_string()),
            ("UninstallString", self.uninstall_command("")),
            ("QuietUninstallString", self.uninstall_command(" --quiet")),
        ];
        let numbers = [
            ("NoModify", 1),
            ("NoRepair", 1),
            ("EstimatedSize", size as u32 / 1024),
        ];
        let ok = texts.iter().all(|(n, v)| write(&self.key, n, v))
            && (numbers.iter()).all(|(n, v)| put(&self.key, n, REG_DWORD, &v.to_le_bytes()));
        let link = || unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(&HSTRING::from(self.exe.as_os_str()))?;
            l.SetWorkingDirectory(&HSTRING::from(self.dir.as_os_str()))?;
            l.SetDescription(w!("Take a screenshot"))?;
            let to = HSTRING::from(self.shortcut.as_os_str());
            l.cast::<IPersistFile>()?.Save(&to, true)
        };
        match (ok, link()) {
            (true, Ok(())) => Ok(()),
            _ => Err(
                "FlintScreen is installed, but could not be added to the Start menu or the list \
                      of installed apps."
                    .into(),
            ),
        }
    }
    fn uninstall_command(&self, more: &str) -> String {
        let apart = if self.name == NAME { "" } else { " --apart" };
        format!("\"{}\" --uninstall{apart}{more}", self.exe.display())
    }

    /// Remove the version with the old name. If its data was moved, that goes too. Whatever does
    /// not belong to it stays, and nothing here is worth failing for.
    fn retire(&self, moved: bool) {
        self.unregister();
        let _ = patiently(|| std::fs::remove_file(&self.exe));
        if moved {
            for part in ["recent\\data", "recent"] {
                let dir = self.dir.join(part);
                for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    if f.file_type().is_ok_and(|t| t.is_file()) {
                        let _ = std::fs::remove_file(f.path());
                    }
                }
                let _ = std::fs::remove_dir(dir);
            }
            let _ = std::fs::remove_file(self.dir.join(OLD_INI));
        }
        let _ = std::fs::remove_dir(&self.dir);
    }
    fn unregister(&self) {
        start_with_windows(&self.name, None);
        let _ = std::fs::remove_file(&self.shortcut);
        let key = wide(&self.key);
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr())) };
    }

    // ---------- uninstalling ----------

    fn uninstall(&self, me: &Path, quiet: bool) -> Outcome<()> {
        if *me != self.exe {
            return Err(
                "This copy of FlintScreen is not installed, so there is nothing to uninstall. \
                        Its files can simply be deleted."
                    .into(),
            );
        }
        if !quiet && say("Uninstall FlintScreen?", MB_OKCANCEL | MB_ICONQUESTION) != IDOK {
            return Ok(());
        }
        let ask = "Also delete your FlintScreen settings and recent screenshots?\n\nThis can't be undone.";
        let style = MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2;
        let erase = !quiet && has_data(&self.dir) && say(ask, style) == IDYES;
        self.close(&self.running(false))?;
        self.unregister();
        if erase {
            recent::erase(&self.dir.join("recent"));
            let _ = std::fs::remove_file(self.dir.join(INI));
        }
        // A running program can't delete itself, but it can move out of the way
        let temp = std::env::temp_dir();
        let _ = std::env::set_current_dir(&temp);
        let away = temp.join(format!("flint-removed-{}.exe", std::process::id()));
        std::fs::rename(me, away)
            .map_err(|e| format!("{} could not be deleted. {e}", me.display()))?;
        // Goes only if it is empty
        let _ = std::fs::remove_dir(&self.dir);
        if !quiet {
            say("FlintScreen is uninstalled.", MB_OK | MB_ICONINFORMATION);
        }
        Ok(())
    }

    // ---------- running copies ----------

    /// Process id and program of the installed copy if it runs, or of `all` copies.
    fn running(&self, all: bool) -> Vec<(u32, PathBuf)> {
        let mut out = vec![];
        let mut h = None;
        while let Ok(next) = unsafe { FindWindowExW(None, h, MAIN, None) } {
            h = Some(next);
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(next, Some(&mut pid)) };
            let ours = |exe: &PathBuf| all || *exe == self.exe;
            if let Some(exe) = program_of(pid).filter(ours) {
                out.push((pid, exe));
            }
        }
        out
    }

    /// Ask them to exit, which also finishes writing screenshots, and wait until they have.
    fn close(&self, running: &[(u32, PathBuf)]) -> Outcome<()> {
        let mut h = None;
        while let Ok(next) = unsafe { FindWindowExW(None, h, MAIN, None) } {
            h = Some(next);
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(next, Some(&mut pid)) };
            if running.iter().any(|r| r.0 == pid) {
                let _ = unsafe { PostMessageW(Some(next), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
        }
        for (pid, _) in running {
            unsafe {
                // No handle means it is gone already
                let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, *pid) else {
                    continue;
                };
                let done = WaitForSingleObject(p, 10_000) == WAIT_OBJECT_0;
                let _ = CloseHandle(p);
                if !done {
                    return Err(
                        "FlintScreen is still running. Exit it from its tray icon, then try \
                                again."
                            .into(),
                    );
                }
            }
        }
        Ok(())
    }
}

fn program_of(pid: u32) -> Option<PathBuf> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut name = [0u16; 1024];
        let mut n = name.len() as u32;
        let got =
            QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        got.ok()?;
        Some(OsString::from_wide(&name[..n as usize]).into())
    }
}

/// "Update FlintScreen 0.1.0 to 0.2.0?", or the like.
fn change(before: &str) -> String {
    let parts = |s: &str| -> Vec<u32> { s.split('.').filter_map(|n| n.parse().ok()).collect() };
    match parts(before).cmp(&parts(VERSION)) {
        _ if before.is_empty() => format!("Update FlintScreen to {VERSION}?"),
        std::cmp::Ordering::Less => format!("Update FlintScreen {before} to {VERSION}?"),
        std::cmp::Ordering::Equal => {
            format!("FlintScreen {VERSION} is already installed. Install it again?")
        }
        std::cmp::Ordering::Greater => {
            format!("FlintScreen {before} is installed, which is newer. Go back to {VERSION}?")
        }
    }
}

// ---------- files ----------

fn known(id: &GUID) -> Outcome<PathBuf> {
    unsafe {
        let s = SHGetKnownFolderPath(id, KF_FLAG_CREATE, None)
            .map_err(|e| format!("Windows did not say where programs go. {e}"))?;
        let path = OsString::from_wide(s.as_wide()).into();
        CoTaskMemFree(Some(s.0.cast()));
        Ok(path)
    }
}

fn has_data(dir: &Path) -> bool {
    dir.join(INI).exists() || dir.join(OLD_INI).exists() || dir.join("recent").exists()
}

/// Copies, so the old place stays as it was.
fn copy_data(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(ini) = [INI, OLD_INI].iter().find(|f| from.join(f).exists()) {
        std::fs::copy(from.join(ini), to.join(INI))?;
    }
    for part in ["recent", "recent\\data"] {
        let (from, to) = (from.join(part), to.join(part));
        if !from.exists() {
            continue;
        }
        std::fs::create_dir_all(&to)?;
        for f in std::fs::read_dir(from)? {
            let f = f?;
            if f.file_type()?.is_file() {
                let name = f.file_name().to_string_lossy().into_owned();
                // Screenshots carry the name of the program
                let name = match name.strip_prefix("Flint 2") {
                    Some(rest) => format!("{NAME} 2{rest}"),
                    None => name,
                };
                std::fs::copy(f.path(), to.join(name))?;
            }
        }
    }
    Ok(())
}

/// Virus scanners hold on to a new or just closed program for a moment.
fn patiently(mut f: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    for _ in 0..20 {
        if f().is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    f()
}

// ---------- registry ----------

fn put(key: &str, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> bool {
    let (key, name) = (wide(key), wide(name));
    let (key, name) = (PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()));
    let (at, n) = (Some(data.as_ptr().cast()), data.len() as u32);
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, kind.0, at, n).is_ok() }
}
fn write(key: &str, name: &str, value: &str) -> bool {
    let bytes: Vec<u8> = wide(value).iter().flat_map(|c| c.to_le_bytes()).collect();
    put(key, name, REG_SZ, &bytes)
}
fn read(key: &str, name: &str) -> Option<String> {
    let (key, name) = (wide(key), wide(name));
    let (key, name) = (PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()));
    let mut s = [0u16; 1024];
    let mut n = size_of_val(&s) as u32;
    let to = Some(s.as_mut_ptr().cast());
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            RRF_RT_REG_SZ,
            None,
            to,
            Some(&mut n),
        )
    };
    let text = s.split(|c| *c == 0).next()?;
    r.is_ok().then(|| String::from_utf16_lossy(text))
}

pub fn starts_with_windows(name: &str) -> bool {
    read(RUN, name).is_some()
}
/// With this program, or not at all.
pub fn start_with_windows(name: &str, exe: Option<&Path>) {
    match exe {
        Some(exe) => {
            write(RUN, name, &format!("\"{}\"", exe.display()));
        }
        None => {
            let (key, name) = (wide(RUN), wide(name));
            let (key, name) = (PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()));
            let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_will_change() {
        assert!(change(VERSION).contains("already installed"));
        assert!(change("0.0.9").starts_with("Update FlintScreen 0.0.9 to"));
        assert!(change("999.0.10").contains("Go back"));
        assert!(change("").starts_with("Update FlintScreen to"));
    }
}
