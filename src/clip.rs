//! The clipboard, and saving to a file.

use crate::canvas::Canvas;
use crate::capture::bitmap_info;
use crate::recent::time_name;
use std::path::PathBuf;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::Shell::*;
use windows::core::*;

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;

/// The image as a 24-bit bitmap, the format every Windows program can paste.
pub fn dib(cv: &mut Canvas) -> Vec<u8> {
    const HEAD: usize = size_of::<BITMAPINFOHEADER>();
    let (w, h) = (cv.w, cv.h);
    let stride = (w * 3).next_multiple_of(4);
    let mut out = vec![0u8; HEAD + stride * h];
    let mut info = bitmap_info(w as i32, h as i32, 24).bmiHeader;
    info.biSizeImage = (stride * h) as u32;
    // SAFETY: a plain struct of integers, HEAD bytes long
    let head = unsafe { std::slice::from_raw_parts((&raw const info).cast::<u8>(), HEAD) };
    out[..HEAD].copy_from_slice(head);
    cv.rows(cv.rect(), |_, y, row| {
        let to = &mut out[HEAD + (h - 1 - y) * stride..][..w * 3];
        for (o, q) in to.as_chunks_mut::<3>().0.iter_mut().zip(row) {
            o.copy_from_slice(&q.to_le_bytes()[..3]);
        }
    });
    out
}

/// Another program may be holding the clipboard for a moment, so try for a while.
fn open(owner: HWND) -> Result<()> {
    let mut last = Ok(());
    for _ in 0..20 {
        last = unsafe { OpenClipboard(Some(owner)) };
        if last.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    last
}

fn put(format: u32, data: &[u8]) -> Result<()> {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
        let at = GlobalLock(h);
        if at.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), at.cast(), data.len());
        let _ = GlobalUnlock(h);
        SetClipboardData(format, Some(HANDLE(h.0))).map(|_| ())
    }
}

/// `last` is false for the updates while editing, which should not fill up the Win+V history.
pub fn copy(owner: HWND, cv: &mut Canvas, last: bool) -> Result<()> {
    let data = dib(cv);
    open(owner)?;
    unsafe {
        let done = EmptyClipboard().and_then(|()| put(CF_DIB, &data));
        if !last {
            let f = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
            let _ = put(f, &0u32.to_le_bytes());
        }
        let _ = CloseClipboard();
        done
    }
}

pub fn text(owner: HWND) -> Option<String> {
    open(owner).ok()?;
    unsafe {
        let s = GetClipboardData(CF_UNICODETEXT).ok().and_then(|h| {
            let h = HGLOBAL(h.0);
            let at = GlobalLock(h) as *const u16;
            if at.is_null() {
                return None;
            }
            let max = GlobalSize(h) / 2;
            // SAFETY: the block is max characters long and locked
            let all = std::slice::from_raw_parts(at, max);
            let n = all.iter().position(|c| *c == 0).unwrap_or(max);
            let s = String::from_utf16_lossy(&all[..n]);
            let _ = GlobalUnlock(h);
            Some(s)
        });
        let _ = CloseClipboard();
        s
    }
}

/// Write a PNG to the Screenshots folder and say where.
pub fn save(cv: &Canvas) -> std::result::Result<PathBuf, String> {
    let known = |id| unsafe {
        let w = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = w.to_string().ok();
        CoTaskMemFree(Some(w.0.cast()));
        s.map(PathBuf::from)
    };
    let dir = known(&FOLDERID_Screenshots)
        .or_else(|| Some(known(&FOLDERID_Pictures)?.join("Screenshots")))
        .ok_or("no Pictures folder")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = time_name();
    let file = (1..)
        .map(|i| match i {
            1 => dir.join(format!("{name}.png")),
            _ => dir.join(format!("{name} ({i}).png")),
        })
        .find(|f| !f.exists())
        .ok_or("no free name")?;
    cv.save_png(&file.to_string_lossy())
        .map_err(|e| e.message())?;
    Ok(file)
}
