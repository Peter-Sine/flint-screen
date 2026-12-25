//! Updates from the releases on GitHub.
//!
//! The program itself never touches the network. It starts a second copy of itself that lives
//! for a moment: `--check-update` looks which version is the newest and tells the main window,
//! `--get-update` downloads the setup file, checks it and runs it.
//!
//! Every release has a file `latest.txt` with its version and the SHA-256 of its setup file.
//! That finds damaged downloads. It can't find a release made by someone who has taken over the
//! GitHub account.

use crate::app::wide;
use crate::settings::Settings;
use crate::setup::{self, has_arg};
use std::path::PathBuf;
use std::process::Command;
use windows::Win32::Foundation::*;
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const RELEASES: &str = "https://github.com/PeterSinelnikov/flint-screen/releases/";
/// Message to the main window: the packed version is in `lParam`.
pub const FOUND: u32 = WM_APP + 5;
/// Folders in the temporary one start with this.
const FOLDER: &str = "flintscreen-update-";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u16; 3]);

impl Version {
    /// Exactly three numbers, as in "1.2.3".
    pub fn parse(s: &str) -> Option<Version> {
        let mut parts = s.split('.').map(|n| {
            let digits = !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
            n.parse().ok().filter(|_| digits)
        });
        let v = Version([parts.next()??, parts.next()??, parts.next()??]);
        parts.next().is_none().then_some(v)
    }
    pub fn own() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version([0; 3]))
    }
    fn pack(self) -> isize {
        self.0.iter().fold(0, |n, v| n << 16 | *v as isize)
    }
    pub fn unpack(n: isize) -> Version {
        Version([(n >> 32) as u16, (n >> 16) as u16, n as u16])
    }
}
impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let [a, b, c] = self.0;
        write!(f, "{a}.{b}.{c}")
    }
}

/// What `latest.txt` says.
#[derive(Debug, PartialEq)]
struct Latest {
    version: Version,
    sha256: [u8; 32],
}
impl Latest {
    fn parse(text: &str) -> Option<Latest> {
        let mut words = text.lines().next()?.split_whitespace();
        let version = Version::parse(words.next()?)?;
        let hex = words.next().filter(|h| h.len() == 64 && h.is_ascii())?;
        let mut sha256 = [0; 32];
        for (i, b) in sha256.iter_mut().enumerate() {
            *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(Latest { version, sha256 })
    }
}

// ---------- in the program ----------

/// Look for a newer version. It answers with `FOUND`, or not at all.
pub fn check(main: HWND) {
    start(vec!["--check-update".into(), (main.0 as usize).to_string()]);
}
/// Download the newest version and hand over to its setup.
pub fn get() {
    start(vec!["--get-update".into()]);
}
/// Not on this thread: a virus scanner may look at the program for a while first.
fn start(mut args: Vec<String>) {
    if has_arg("--apart") {
        args.extend(["--apart".into(), "--feed".into(), releases()]);
    }
    std::thread::spawn(move || {
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new(exe).args(args).spawn();
        }
    });
}
/// Only a copy for testing can be told to look elsewhere.
fn releases() -> String {
    let other = value_of("--feed").filter(|_| has_arg("--apart"));
    other.unwrap_or_else(|| RELEASES.into())
}
/// Whether this copy was told where to look, which means a test that can't wait.
pub fn testing() -> bool {
    releases() != RELEASES
}
fn value_of(arg: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != arg).nth(1)
}

// ---------- in the second copy ----------

/// Do what this copy was started for, if that is about updates.
pub fn run() -> bool {
    if let Some(main) = value_of("--check-update") {
        unsafe {
            // Neither the processor nor the disk is taken from anyone else
            let _ = SetPriorityClass(GetCurrentProcess(), PROCESS_MODE_BACKGROUND_BEGIN);
        }
        tidy();
        let newer = latest().filter(|l| l.version > Version::own());
        if let (Some(l), Ok(main)) = (newer, main.parse::<usize>()) {
            let main = HWND(std::ptr::with_exposed_provenance_mut(main));
            let at = LPARAM(l.version.pack());
            let _ = unsafe { PostMessageW(Some(main), FOUND, WPARAM(0), at) };
        }
        return true;
    }
    if !has_arg("--get-update") {
        return false;
    }
    unsafe {
        // A second click while the first is still at it
        let one = CreateMutexW(None, false, w!("FlintScreenUpdate"));
        if one.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            return true;
        }
    }
    if let Err(why) = install() {
        setup::say(&why, MB_OK | MB_ICONWARNING);
    }
    true
}

fn latest() -> Option<Latest> {
    let text = fetch("latest/download/latest.txt", 1000).ok()?;
    Latest::parse(std::str::from_utf8(&text).ok()?)
}

fn install() -> std::result::Result<(), String> {
    let tx = Settings::load().texts();
    let l = latest().ok_or(tx.update_failed)?;
    let own = Version::own();
    // Taken back since it was offered. Never an older one, whatever the file says.
    if l.version <= own {
        return Err((tx.up_to_date)(&own.to_string()));
    }
    // By its version: "latest" may be another one by now
    let file = format!("download/v{}/FlintScreen-Setup.exe", l.version);
    let program = fetch(&file, 50 << 20).map_err(|_| tx.update_failed)?;
    if sha256(&program) != Some(l.sha256) {
        return Err(tx.update_damaged.into());
    }
    let run = || {
        let dir = std::env::temp_dir().join(format!("{FOLDER}{}", std::process::id()));
        std::fs::create_dir(&dir)?;
        // The name makes it install itself
        let file = dir.join("FlintScreen Setup.exe");
        std::fs::write(&file, &program)?;
        let mut setup = Command::new(file);
        setup.arg("--update").current_dir(std::env::temp_dir());
        if has_arg("--apart") {
            setup.arg("--apart");
        }
        setup.spawn()
    };
    // Then this copy has to go, so that the program can be replaced
    run().map_err(|e| (tx.install_failed)(&e.to_string()))?;
    Ok(())
}

/// Delete the setup files of earlier updates. They can't do that themselves.
fn tidy() {
    let temp = std::env::temp_dir();
    for f in std::fs::read_dir(temp).into_iter().flatten().flatten() {
        if is_ours(&f.file_name().to_string_lossy()) {
            let dir: PathBuf = f.path();
            // Only the file we put there, and the folder only if that leaves it empty
            let _ = std::fs::remove_file(dir.join("FlintScreen Setup.exe"));
            let _ = std::fs::remove_dir(dir);
        }
    }
}
fn is_ours(folder: &str) -> bool {
    folder
        .strip_prefix(FOLDER)
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    let done = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) };
    done.is_ok().then_some(out)
}

// ---------- network ----------

struct Net(*mut core::ffi::c_void);
impl Net {
    fn new(h: *mut core::ffi::c_void) -> Result<Net> {
        if h.is_null() {
            return Err(Error::from_thread());
        }
        Ok(Net(h))
    }
}
impl Drop for Net {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Download a file of a release, unless it is larger than `most`. Follows redirects, but never
/// from https to http: that is how WinHTTP comes.
fn fetch(file: &str, most: usize) -> Result<Vec<u8>> {
    let url: Vec<u16> = format!("{}{file}", releases()).encode_utf16().collect();
    unsafe {
        let mut parts = URL_COMPONENTS {
            dwStructSize: size_of::<URL_COMPONENTS>() as u32,
            dwHostNameLength: u32::MAX,
            dwUrlPathLength: u32::MAX,
            ..Default::default()
        };
        WinHttpCrackUrl(&url, 0, &mut parts)?;
        let part = |s: PWSTR, n: u32| {
            let s = std::slice::from_raw_parts(s.0, n as usize);
            wide(&String::from_utf16_lossy(s))
        };
        let host = part(parts.lpszHostName, parts.dwHostNameLength);
        let path = part(parts.lpszUrlPath, parts.dwUrlPathLength);
        let secure = match parts.nScheme {
            WINHTTP_INTERNET_SCHEME_HTTPS => WINHTTP_FLAG_SECURE,
            _ => Default::default(),
        };
        // Says what program asks, not who or which version
        let how = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
        let net = Net::new(WinHttpOpen(w!("FlintScreen"), how, None, None, 0))?;
        WinHttpSetTimeouts(net.0, 10_000, 10_000, 10_000, 10_000)?;
        let host = WinHttpConnect(net.0, PCWSTR(host.as_ptr()), parts.nPort, 0);
        let host = Net::new(host)?;
        let path = PCWSTR(path.as_ptr());
        let none = std::ptr::null();
        let ask = WinHttpOpenRequest(host.0, w!("GET"), path, None, None, none, secure);
        let ask = Net::new(ask)?;
        WinHttpSendRequest(ask.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(ask.0, std::ptr::null_mut())?;
        let (mut status, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(
            ask.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some((&raw mut status).cast()),
            &mut n,
            std::ptr::null_mut(),
        )?;
        if status != 200 {
            return Err(E_FAIL.into());
        }
        let mut out = vec![];
        let mut part = [0u8; 16384];
        loop {
            let mut n = 0;
            let to = part.as_mut_ptr().cast();
            WinHttpReadData(ask.0, to, part.len() as u32, &mut n)?;
            if n == 0 {
                return Ok(out);
            }
            out.extend(&part[..n as usize]);
            if out.len() > most {
                return Err(E_FAIL.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        let v = |s| Version::parse(s);
        assert!(v("0.10.0") > v("0.9.9") && v("1.0.0") > v("0.99.99"));
        assert_eq!(v("0.5.0").unwrap().to_string(), "0.5.0");
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "1..3",
            "+1.2.3",
            "1.2.70000",
            "v1.2.3",
        ] {
            assert_eq!(v(bad), None, "{bad}");
        }
        for s in ["0.0.0", "0.5.1", "65535.65535.65535"] {
            let v = v(s).unwrap();
            assert_eq!(Version::unpack(v.pack()), v);
        }
        assert!(Version::own() > Version([0; 3]));
    }

    #[test]
    fn latest_is_read_strictly() {
        let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let l = Latest::parse(&format!("0.6.0 {hash}\r\n")).unwrap();
        assert_eq!(l.version, Version([0, 6, 0]));
        assert_eq!(Some(l.sha256), sha256(b"abc"));
        for bad in [
            "",
            "0.6.0",
            "<html>",
            &hash[1..],
            &format!("0.6.0 {}", &hash[1..]),
            &format!("0.6 {hash}"),
            &format!("0.6.0 {}zz", &hash[2..]),
        ] {
            assert_eq!(Latest::parse(bad), None, "{bad}");
        }
    }

    /// Needs the internet: `cargo test --lib github -- --ignored`
    #[test]
    #[ignore]
    fn downloads_from_github() {
        let l =
            Latest::parse("0.4.0 5ce8ffd4b9760abaaf898692e68a1c57ff660c4fbd789a373080e22b66efbc4b");
        let file = fetch("download/v0.4.0/FlintScreen-Setup.exe", 50 << 20).unwrap();
        assert_eq!(sha256(&file), l.map(|l| l.sha256));
        assert!(fetch("download/v0.4.0/FlintScreen-Setup.exe", 1000).is_err());
        assert!(fetch("download/v0.4.0/nothing.txt", 1000).is_err());
    }

    #[test]
    fn deletes_only_its_own_folders() {
        assert!(is_ours("flintscreen-update-123"));
        for other in ["flintscreen-update-", "flintscreen-update-1a", "flint"] {
            assert!(!is_ours(other));
        }
    }
}
