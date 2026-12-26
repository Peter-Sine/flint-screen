//! Windows gives PrtSc to its Snipping Tool by default. While it does, Windows still says yes to
//! another program that asks for the key, but never tells it about a press. So being told yes
//! means nothing for PrtSc: this setting has to be off first, and only then the key asked for.
//!
//! Windows notices a change at once, without signing out.

use crate::app::wide;
use crate::settings::{Hotkey, PRINT_SCREEN};
use windows::Win32::System::Registry::*;
use windows::core::*;

const KEY: &str = "Control Panel\\Keyboard";
const NAME: &str = "PrintScreenKeyForSnippingEnabled";
/// Where people can change it themselves.
pub const PAGE: PCWSTR = w!("ms-settings:devices-keyboard");
pub const PRTSC: Hotkey = Hotkey {
    mods: 0,
    key: PRINT_SCREEN,
};

/// Whether PrtSc alone opens the Snipping Tool.
pub fn has_prtsc() -> bool {
    // Without a value it does in Windows 11 and doesn't in Windows 10
    number(KEY, NAME).map_or_else(windows_11, |n| n != 0)
}

/// Give PrtSc to the Snipping Tool, or make it let go. False if Windows doesn't allow that.
pub fn set(on: bool) -> bool {
    put_number(KEY, NAME, u32::from(on)) && has_prtsc() == on
}

fn windows_11() -> bool {
    let (key, name) = (
        w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
        w!("CurrentBuildNumber"),
    );
    let mut s = [0u16; 16];
    let mut n = size_of_val(&s) as u32;
    let to = Some(s.as_mut_ptr().cast());
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            name,
            RRF_RT_REG_SZ,
            None,
            to,
            Some(&mut n),
        )
    };
    let text = String::from_utf16_lossy(s.split(|c| *c == 0).next().unwrap_or_default());
    r.is_ok() && text.parse::<u32>().is_ok_and(|build| build >= 22000)
}

/// A number the current user has in the registry.
pub fn number(key: &str, name: &str) -> Option<u32> {
    let (key, name) = (wide(key), wide(name));
    let (key, name) = (PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()));
    let mut v = 0u32;
    let mut n = 4;
    let to = Some((&raw mut v).cast());
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            RRF_RT_REG_DWORD,
            None,
            to,
            Some(&mut n),
        )
    };
    r.is_ok().then_some(v)
}
pub fn put_number(key: &str, name: &str, v: u32) -> bool {
    let (key, name) = (wide(key), wide(name));
    let (key, name) = (PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()));
    let at = Some((&raw const v).cast());
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_DWORD.0, at, 4).is_ok() }
}
