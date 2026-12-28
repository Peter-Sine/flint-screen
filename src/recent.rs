//! The last screenshots, and all videos, kept as files in `recent` next to the program.
//!
//! `recent\FlintScreen 2026-12-25 143205.png` is the finished picture. `recent\data` has a thumbnail
//! for each, and for annotated ones the picture without annotations plus the annotations, so
//! they can still be changed. Deleted ones wait in `recent\deleted` until the program ends, so
//! they can be brought back. A thread of its own writes the files: a PNG takes longer than
//! taking the screenshot. Videos are written by the process that records them (`record.rs`).

use crate::geom::*;
use crate::image::{self, Image};
use crate::lang::Texts;
use crate::model::*;
use crate::sink;
use std::cell::RefCell;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Graphics::Imaging::IWICImagingFactory;
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemInformation::GetLocalTime;

/// What is needed to go on editing. Coordinates start at the top left of `source`.
#[derive(Clone, Debug, PartialEq)]
pub struct Work {
    pub source: Image,
    pub doc: Doc,
    /// The display scale it was drawn at.
    pub k: f32,
}

pub struct Shot {
    pub name: String,
    pub image: Image,
    pub work: Option<Work>,
    /// Largest thumbnail that will be shown.
    pub thumb: P,
}

enum Job {
    Save(Box<Shot>),
    /// Put it with the deleted ones.
    Delete(String),
    Restore(String),
    /// Gone for good.
    Forget(String),
    /// Answer when everything before this is done.
    Flush(Sender<()>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub when: String,
    pub size: (u32, u32),
    /// Seconds and bytes, for a video.
    pub video: Option<(u64, u64)>,
}

pub struct Store {
    dir: PathBuf,
    jobs: Option<Sender<Job>>,
    worker: Option<JoinHandle<()>>,
    /// Names given out, in case the file isn't there yet.
    given: RefCell<Vec<String>>,
    /// Can be brought back, the last one first.
    deleted: RefCell<Vec<String>>,
}

/// How many deleted ones can be brought back.
const UNDO: usize = 20;

pub fn now() -> SYSTEMTIME {
    unsafe { GetLocalTime() }
}
/// The name of a screenshot taken now, without an ending. Sorts by time.
pub fn time_name() -> String {
    let t = now();
    format!(
        "FlintScreen {}-{:02}-{:02} {:02}{:02}{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

impl Store {
    /// Keeps the newest `keep`; the older ones are deleted. Videos stay until someone deletes them.
    pub fn new(dir: PathBuf, keep: usize) -> Store {
        let (tx, rx) = channel();
        let at = dir.clone();
        let worker = std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let Ok(wic) = image::factory() else { return };
            // Left behind if the program was stopped last time
            erase(&at.join(DELETED));
            for job in rx {
                match job {
                    Job::Save(s) => {
                        // A full disk or a read-only folder must not get in the way of capturing
                        if save(&wic, &at, &s).is_some() {
                            let pictures = names(&at).into_iter().filter(|n| !n.1);
                            pictures.skip(keep).for_each(|old| remove(&at, &old.0));
                        }
                    }
                    Job::Delete(name) => shift(&at, &at.join(DELETED), &name),
                    Job::Restore(name) => shift(&at.join(DELETED), &at, &name),
                    Job::Forget(name) => remove(&at.join(DELETED), &name),
                    Job::Flush(done) => {
                        let _ = done.send(());
                    }
                }
            }
            erase(&at.join(DELETED));
        });
        Store {
            dir,
            jobs: Some(tx),
            worker: Some(worker),
            given: RefCell::default(),
            deleted: RefCell::default(),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
    pub fn file(&self, name: &str) -> PathBuf {
        let video = self.dir.join(format!("{name}.mp4"));
        if video.exists() {
            return video;
        }
        self.dir.join(format!("{name}.png"))
    }

    pub fn new_name(&self) -> String {
        let base = time_name();
        let mut given = self.given.borrow_mut();
        let taken = |n: &String| given.contains(n) || self.file(n).exists();
        let name = (1..)
            .map(|i| match i {
                1 => base.clone(),
                _ => format!("{base} ({i})"),
            })
            .find(|n| !taken(n))
            .unwrap_or_default();
        given.retain(|n| n.starts_with(&base));
        given.push(name.clone());
        name
    }

    fn send(&self, job: Job) {
        if let Some(tx) = &self.jobs {
            let _ = tx.send(job);
        }
    }
    pub fn save(&self, shot: Shot) {
        self.send(Job::Save(Box::new(shot)));
    }
    pub fn delete(&self, name: &str) {
        let mut d = self.deleted.borrow_mut();
        d.push(name.to_string());
        self.send(Job::Delete(name.to_string()));
        if d.len() > UNDO {
            self.send(Job::Forget(d.remove(0)));
        }
    }
    /// How many can be brought back.
    pub fn deleted(&self) -> usize {
        self.deleted.borrow().len()
    }
    /// Bring back the one deleted last.
    pub fn restore(&self) -> Option<String> {
        let name = self.deleted.borrow_mut().pop()?;
        self.send(Job::Restore(name.clone()));
        Some(name)
    }
    /// Wait until everything handed over so far is on disk.
    pub fn flush(&self) {
        let (tx, rx) = channel();
        self.send(Job::Flush(tx));
        let _ = rx.recv();
    }

    /// Newest first.
    pub fn list(&self, tx: &Texts) -> Vec<Entry> {
        let today = now();
        (names(&self.dir).into_iter())
            .filter_map(|(name, video)| {
                let file = self.file(&name);
                let (size, video) = match video {
                    true => {
                        let bytes = file.metadata().ok()?.len();
                        ((0, 0), Some((sink::length(&file)?.round() as u64, bytes)))
                    }
                    false => (png_size(&file)?, None),
                };
                Some(Entry {
                    size,
                    video,
                    when: when(&name, &today, tx),
                    name,
                })
            })
            .collect()
    }

    pub fn image(&self, wic: &IWICImagingFactory, name: &str) -> Option<Image> {
        Image::load(wic, &self.file(name).to_string_lossy()).ok()
    }
    pub fn thumb(&self, wic: &IWICImagingFactory, name: &str, size: P) -> Option<Image> {
        let small = data(&self.dir, name, "thumb.png");
        let img = Image::load(wic, &small.to_string_lossy()).ok();
        Some(
            img.or_else(|| self.image(wic, name))?
                .shrink(size.x, size.y),
        )
    }
    /// The picture to edit, with its annotations if it has any.
    pub fn work(&self, wic: &IWICImagingFactory, name: &str) -> Option<Work> {
        let saved = || {
            let text = std::fs::read_to_string(data(&self.dir, name, "txt")).ok()?;
            let source = data(&self.dir, name, "source.png");
            let source = Image::load(wic, &source.to_string_lossy()).ok()?;
            let (doc, k) = parse(&text, r(0.0, 0.0, source.w as f32, source.h as f32))?;
            Some(Work { source, doc, k })
        };
        saved().or_else(|| {
            let source = self.image(wic, name)?;
            let crop = r(0.0, 0.0, source.w as f32, source.h as f32);
            let doc = Doc { crop, objs: vec![] };
            Some(Work {
                source,
                doc,
                k: 0.0,
            })
        })
    }
}

impl Drop for Store {
    /// Finish writing before the program ends.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

/// Delete every screenshot and video in `dir`, and the folder if nothing else is in it.
pub fn erase(dir: &Path) {
    if dir.join(DELETED).exists() {
        erase(&dir.join(DELETED));
    }
    names(dir).iter().for_each(|n| remove(dir, &n.0));
    // What belongs to nothing any more, such as an interrupted recording
    for f in std::fs::read_dir(dir.join("data"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = f.file_name().to_string_lossy().into_owned();
        if name.split('.').next().is_some_and(is_ours) {
            let _ = std::fs::remove_file(f.path());
        }
    }
    let _ = std::fs::remove_dir(dir.join("data"));
    let _ = std::fs::remove_dir(dir);
}

// ---------- files ----------

const DELETED: &str = "deleted";

fn data(dir: &Path, name: &str, ending: &str) -> PathBuf {
    dir.join("data").join(format!("{name}.{ending}"))
}

const SHAPE: &str = "FlintScreen 0000-00-00 000000";
/// Where the date starts.
const DATE: usize = 12;

/// Only files that look like ours, so nothing else put in the folder is ever deleted.
pub fn is_ours(name: &str) -> bool {
    let (head, tail) = name.split_at_checked(SHAPE.len()).unwrap_or(("", ""));
    let same = |(a, b): (char, char)| if b == '0' { a.is_ascii_digit() } else { a == b };
    let number = tail.strip_prefix(" (").and_then(|t| t.strip_suffix(')'));
    !head.is_empty()
        && head.chars().zip(SHAPE.chars()).all(same)
        && (tail.is_empty() || number.is_some_and(|n| n.parse::<u32>().is_ok()))
}

/// Newest first, and whether it is a video.
fn names(dir: &Path) -> Vec<(String, bool)> {
    let Ok(files) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut out: Vec<(String, bool)> = files
        .filter_map(|f| f.ok()?.file_name().into_string().ok())
        .filter_map(|f| {
            let picture = f.strip_suffix(".png").map(|n| (n, false));
            let (name, video) = picture.or_else(|| Some((f.strip_suffix(".mp4")?, true)))?;
            Some((name.to_string(), video))
        })
        .filter(|n| is_ours(&n.0))
        .collect();
    // "(10)" comes after "(9)"
    out.sort_by_key(|(n, _)| (n[..SHAPE.len()].to_string(), n.len(), n.clone()));
    out.reverse();
    out
}

fn save(wic: &IWICImagingFactory, dir: &Path, s: &Shot) -> Option<()> {
    std::fs::create_dir_all(dir.join("data")).ok()?;
    // Written under another name first: a half-written picture never shows up
    let put = |img: &Image, to: &Path| {
        let tmp = dir.join("data").join("writing.tmp");
        img.save(wic, &tmp.to_string_lossy(), false).ok()?;
        std::fs::rename(&tmp, to).ok()
    };
    put(
        &s.image.shrink(s.thumb.x, s.thumb.y),
        &data(dir, &s.name, "thumb.png"),
    )?;
    let (source, text) = (data(dir, &s.name, "source.png"), data(dir, &s.name, "txt"));
    let _ = std::fs::remove_file(&text);
    if let Some(w) = &s.work {
        put(&w.source, &source)?;
        std::fs::write(&text, write(&w.doc, w.k)).ok()?;
    } else {
        let _ = std::fs::remove_file(&source);
    }
    put(&s.image, &dir.join(format!("{}.png", s.name)))
}

fn remove(dir: &Path, name: &str) {
    if is_ours(name) {
        for ending in ["png", "mp4"] {
            let _ = std::fs::remove_file(dir.join(format!("{name}.{ending}")));
        }
        for ending in ["thumb.png", "source.png", "txt"] {
            let _ = std::fs::remove_file(data(dir, name, ending));
        }
    }
}

/// Move everything that belongs to a screenshot. The picture itself comes last, so what is
/// listed is complete.
fn shift(from: &Path, to: &Path, name: &str) {
    if is_ours(name) && std::fs::create_dir_all(to.join("data")).is_ok() {
        for ending in ["thumb.png", "source.png", "txt"] {
            let _ = std::fs::rename(data(from, name, ending), data(to, name, ending));
        }
        for ending in ["png", "mp4"] {
            let file = format!("{name}.{ending}");
            let _ = std::fs::rename(from.join(&file), to.join(&file));
        }
    }
}

fn png_size(file: &Path) -> Option<(u32, u32)> {
    use std::io::Read;
    let mut b = [0u8; 24];
    std::fs::File::open(file).ok()?.read_exact(&mut b).ok()?;
    let n = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    (b[1..4] == *b"PNG").then(|| (n(16), n(20)))
}

fn day_number(y: i32, m: i32, d: i32) -> i32 {
    let (y, m) = if m < 3 { (y - 1, m + 12) } else { (y, m) };
    365 * y + y / 4 - y / 100 + y / 400 + (153 * (m - 3) + 2) / 5 + d
}

/// "14:32", "Yesterday 14:32" or "23 Dec 14:32".
fn when(name: &str, today: &SYSTEMTIME, tx: &Texts) -> String {
    let at = &name[DATE..];
    let n = |a: usize, b: usize| at[a..b].parse::<i32>().unwrap_or(0);
    let (y, m, d) = (n(0, 4), n(5, 7), n(8, 10));
    let time = format!("{}:{}", &at[11..13], &at[13..15]);
    let now = day_number(today.wYear.into(), today.wMonth.into(), today.wDay.into());
    match now - day_number(y, m, d) {
        0 => time,
        1 => (tx.yesterday)(&time),
        _ => {
            let month = tx.months[m.clamp(1, 12) as usize - 1];
            format!("{d} {month} {time}")
        }
    }
}

// ---------- annotations as text ----------

fn write(doc: &Doc, k: f32) -> String {
    let c = doc.crop;
    let mut s = format!("flint 1 {k} {} {} {} {}\n", c.x, c.y, c.w, c.h);
    for o in &doc.objs {
        let q = o.style;
        let _ = write!(
            s,
            "{} {} {} {} {} {} {:06x}",
            o.tool.id(),
            q.kind,
            q.line,
            q.fill,
            q.width,
            q.opacity,
            q.color
        );
        let mut put = |q: &P| {
            let _ = write!(s, " {} {}", q.x, q.y);
        };
        match &o.geo {
            Geo::Path(n) => n.iter().for_each(put),
            Geo::Box(a, b) => [a, b].into_iter().for_each(put),
            Geo::At(q) => put(q),
            Geo::Numbered(q, n) => {
                put(q);
                let _ = write!(s, "|{n}");
            }
            Geo::Text(q, t, size) => {
                put(q);
                put(size);
                let t = t.replace('\\', "\\\\").replace('\n', "\\n");
                let _ = write!(s, "|{t}");
            }
        }
        s.push('\n');
    }
    s
}

/// None if anything is wrong with it.
fn parse(text: &str, full: R) -> Option<(Doc, f32)> {
    let mut lines = text.lines();
    let head = lines.next()?.strip_prefix("flint 1 ")?;
    let nums = |s: &str| -> Option<Vec<f32>> {
        s.split_whitespace()
            .map(|n| n.parse::<f32>().ok().filter(|n| n.abs() < 1e6))
            .collect()
    };
    let h: [f32; 5] = nums(head)?.try_into().ok()?;
    let crop = r(h[1], h[2], h[3], h[4]);
    if !(0.1..=8.0).contains(&h[0]) || crop.w < 1.0 || crop.h < 1.0 || crop.meet(full) != crop {
        return None;
    }
    let mut objs = vec![];
    for line in lines {
        let (line, words) = match line.split_once('|') {
            Some((a, b)) => (a, Some(b)),
            None => (line, None),
        };
        let mut it = line.splitn(8, ' ');
        let name = it.next()?;
        let tool = TOOLS.into_iter().find(|t| t.id() == name)?;
        let mut num = || it.next()?.parse::<f32>().ok().filter(|n| n.is_finite());
        let (kind, line, fill) = (num()? as usize, num()? as usize, num()? as usize);
        let (width, opacity) = (num()?.clamp(2.0, 24.0), num()?.clamp(0.1, 1.0));
        let color = u32::from_str_radix(it.next()?, 16).ok()? & 0xffffff;
        let v = nums(it.next()?)?;
        let pts: Vec<P> = v.as_chunks().0.iter().map(|[x, y]| p(*x, *y)).collect();
        let style = Style {
            kind,
            line,
            fill,
            width,
            opacity,
            color,
        };
        if !style.fits(tool) {
            return None;
        }
        let geo = match (tool, pts.as_slice(), words) {
            (Tool::Arrow | Tool::Curve, [_, _, ..], None) => Geo::Path(pts),
            (Tool::Shape | Tool::Highlight | Tool::Pixelate, [a, b], None) => Geo::Box(*a, *b),
            (Tool::Step, [q], None) => Geo::At(*q),
            (Tool::Step, [q], Some(n)) => Geo::Numbered(*q, n.parse().ok().filter(|n| *n <= MOST)?),
            (Tool::Text, [q, size], Some(t)) => {
                let mut s = String::new();
                let mut it = t.chars();
                while let Some(c) = it.next() {
                    s.push(match c {
                        '\\' if it.next()? == 'n' => '\n',
                        c => c,
                    });
                }
                Geo::Text(*q, s, *size)
            }
            _ => return None,
        };
        objs.push(Obj { tool, style, geo });
    }
    Some((Doc { crop, objs }, h[0]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::Lang;

    fn scene() -> Doc {
        let st = Style::default();
        let mut objs = vec![];
        let mut put = |tool, geo| {
            objs.push(Obj {
                tool,
                style: st,
                geo,
            })
        };
        put(
            Tool::Curve,
            Geo::Path(vec![p(1.25, -2.0), p(3.0, 4.5), p(9.0, 9.0)]),
        );
        put(Tool::Pixelate, Geo::Box(p(5.0, 5.0), p(1.0, 1.0)));
        put(Tool::Step, Geo::At(p(7.0, 7.0)));
        put(Tool::Step, Geo::Numbered(p(8.0, 7.0), 40));
        let words = "a|b \\n c\nsecond \\ line é".to_string();
        put(Tool::Text, Geo::Text(p(1.0, 2.0), words, p(30.0, 20.0)));
        Doc {
            crop: r(2.0, 3.0, 10.0, 11.0),
            objs,
        }
    }

    #[test]
    fn annotations_survive_as_text_and_nonsense_is_refused() {
        let full = r(0.0, 0.0, 40.0, 30.0);
        let s = write(&scene(), 1.25);
        assert_eq!(parse(&s, full), Some((scene(), 1.25)));
        assert_eq!(parse(&s, r(0.0, 0.0, 5.0, 5.0)), None, "crop outside");
        // Cutting it anywhere or changing any byte gives an answer, never a panic
        for i in 0..s.len() {
            let mut b = s.clone().into_bytes();
            let _ = parse(&String::from_utf8_lossy(&b[..i]), full);
            for c in *b"9 -|N\n\\" {
                b[i] = c;
                let _ = parse(&String::from_utf8_lossy(&b), full);
            }
        }
    }

    #[test]
    fn names_and_times() {
        assert!(
            is_ours("FlintScreen 2026-12-25 143205")
                && is_ours("FlintScreen 2026-12-25 143205 (12)")
        );
        for n in [
            "FlintScreen",
            "Flint 2026-12-25 143205",
            "holiday",
            "FlintScreen 2026-12-25 143205 copy",
            "FlintScreen 2026-12-25 14320é",
            "",
        ] {
            assert!(!is_ours(n), "{n}");
        }
        let day = |y, m, d| SYSTEMTIME {
            wYear: y,
            wMonth: m,
            wDay: d,
            ..Default::default()
        };
        let when = |n, today: &SYSTEMTIME| when(n, today, Lang::English.texts());
        let n = "FlintScreen 2024-02-29 090500";
        assert_eq!(when(n, &day(2024, 2, 29)), "09:05");
        assert_eq!(when(n, &day(2024, 3, 1)), "Yesterday 09:05");
        assert_eq!(when(n, &day(2025, 3, 1)), "29 Feb 09:05");
        assert_eq!(
            when("FlintScreen 2026-12-31 235959", &day(2027, 1, 1)),
            "Yesterday 23:59"
        );
    }
}
