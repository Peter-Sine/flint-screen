//! The panel with the last screenshots and videos: a grid to copy, edit, open or delete them from.
//! Like the editor it knows nothing about windows.

use crate::bar::{clock, megabytes};
use crate::canvas::*;
use crate::editor::{Mods, vk};
use crate::geom::*;
use crate::icons::{self, Icon};
use crate::image::Image;
use crate::lang::Texts;
use crate::model::INK;
use crate::recent::{Entry, Store};
use std::rc::Rc;

const SOFT: u32 = 0xe9efed;
const MUTE: u32 = 0x53625f;
const COLUMNS: usize = 4;
const ROWS: usize = 3;
// Sizes at scale 1
const PAD: f32 = 12.0;
const HEAD: f32 = 48.0;
const GAP: f32 = 8.0;
const CARD: P = p(208.0, 166.0);
const THUMB: P = p(200.0, 124.0);
/// Text on the buttons, as large as the size under a thumbnail.
const SMALL: f32 = 13.0;
const ICON: f32 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Copy,
    Edit,
    Open,
    Delete,
    Undo,
    Folder,
    Close,
}

pub fn thumb_size(k: f32) -> P {
    (THUMB * k).round()
}

pub struct Shelf {
    gfx: Rc<Gfx>,
    tx: &'static Texts,
    pub area: R,
    k: f32,
    entries: Vec<Entry>,
    /// Loaded when first shown.
    thumbs: Vec<Option<Image>>,
    pub sel: usize,
    /// How many deleted ones can be brought back.
    pub deleted: usize,
    /// Rows that fit.
    shown: usize,
    /// First visible row.
    top: usize,
    hot: Option<Act>,
    /// Shows "Copied" on this one while the panel closes.
    pub copied: Option<usize>,
    hotkey: String,
}

impl Shelf {
    /// Opens with the newest screenshot under the pointer, as far as `screen` (the monitor
    /// without its taskbar) allows. From the tray icon that is right above the tray.
    pub fn new(
        gfx: &Rc<Gfx>,
        tx: &'static Texts,
        entries: Vec<Entry>,
        screen: R,
        k: f32,
        pointer: P,
        hotkey: String,
    ) -> Shelf {
        let shown = entries.len().div_ceil(COLUMNS).clamp(1, ROWS);
        let rows = shown as f32;
        let columns = COLUMNS as f32;
        let w = PAD * 2.0 + columns * CARD.x + (columns - 1.0) * GAP;
        let h = HEAD + rows * CARD.y + (rows - 1.0) * GAP + PAD;
        let k = k.min(screen.w / (w + 20.0)).min(screen.h / (h + 20.0));
        let (w, h) = ((w * k).round(), (h * k).round());
        let edge = 8.0 * k;
        let first = p(PAD + CARD.x / 2.0, HEAD + THUMB.y / 2.0) * k;
        let x = (pointer.x - first.x)
            .min(screen.right() - w - edge)
            .max(screen.x + edge);
        let y = (pointer.y - first.y)
            .min(screen.bottom() - h - edge)
            .max(screen.y + edge);
        Shelf {
            gfx: gfx.clone(),
            tx,
            area: r(x.round(), y.round(), w, h),
            k,
            thumbs: vec![None; entries.len()],
            entries,
            sel: 0,
            deleted: 0,
            shown,
            top: 0,
            hot: None,
            copied: None,
            hotkey,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn name(&self) -> Option<&str> {
        self.entries.get(self.sel).map(|e| e.name.as_str())
    }
    fn is_video(&self, i: usize) -> bool {
        self.entries.get(i).is_some_and(|e| e.video.is_some())
    }
    /// Take the selected one off the list.
    pub fn drop_selected(&mut self) {
        if self.sel < self.entries.len() {
            self.entries.remove(self.sel);
            self.thumbs.remove(self.sel);
            self.select(self.sel.min(self.entries.len().saturating_sub(1)));
        }
    }

    /// Show this list instead, with `name` selected.
    pub fn refill(&mut self, entries: Vec<Entry>, name: &str) {
        self.thumbs = vec![None; entries.len()];
        self.entries = entries;
        let at = self.entries.iter().position(|e| e.name == name);
        self.select(at.unwrap_or(0));
        self.hot = None;
    }

    // ---------- layout ----------

    fn rows(&self) -> usize {
        self.entries.len().div_ceil(COLUMNS)
    }
    fn visible(&self) -> std::ops::Range<usize> {
        let first = self.top * COLUMNS;
        first..(first + self.shown * COLUMNS).min(self.entries.len())
    }
    fn card(&self, i: usize) -> R {
        let (x, y) = ((i % COLUMNS) as f32, (i / COLUMNS) as f32 - self.top as f32);
        let at = p(PAD + x * (CARD.x + GAP), HEAD + y * (CARD.y + GAP)) * self.k;
        let at = (p(self.area.x, self.area.y) + at).round();
        r(
            at.x,
            at.y,
            (CARD.x * self.k).round(),
            (CARD.y * self.k).round(),
        )
    }
    fn folder_button(&self) -> R {
        let (k, a) = (self.k, self.area);
        let w = self.gfx.measure(self.tx.open_folder, SMALL * k, false).x + (ICON + 21.0) * k;
        r(a.right() - PAD * k - w, a.y + 8.0 * k, w, 32.0 * k)
    }
    /// Left of the folder, as long as there is something to bring back.
    fn undo_button(&self) -> Option<R> {
        let (k, b) = (self.k, self.folder_button());
        let w = self.gfx.measure(self.tx.undo_delete, SMALL * k, false).x + (ICON + 21.0) * k;
        (self.deleted > 0).then(|| r(b.x - w - 4.0 * k, b.y, w, b.h))
    }
    /// The buttons on the selected card. Where the words are too long, the last ones have only
    /// their icon.
    fn buttons(&self) -> Vec<(Act, Icon, &'static str, R)> {
        let (k, c) = (self.k, self.card(self.sel));
        let (y, h) = (c.bottom() - 35.0 * k, 30.0 * k);
        let mut x = c.x + 4.0 * k;
        let mut out = vec![];
        let bin = r(c.right() - 32.0 * k, y, 28.0 * k, h);
        let copy = (Act::Copy, icons::DUPLICATE, self.tx.copy);
        let all: &[_] = if self.is_video(self.sel) {
            &[copy, (Act::Open, icons::PLAY, self.tx.play)]
        } else {
            &[
                copy,
                (Act::Edit, icons::EDIT, self.tx.edit),
                (Act::Open, icons::OPEN, self.tx.open),
            ]
        };
        let bare = (ICON + 14.0) * k;
        let wide = |name| self.gfx.measure(name, SMALL * k, false).x + bare;
        for (i, (act, icon, name)) in all.iter().copied().enumerate() {
            let after = (all.len() - 1 - i) as f32 * bare;
            // In a language where they all fit, they all have their word
            let full: f32 = all[i..].iter().map(|b| wide(b.2)).sum();
            let room = bin.x - x;
            let fits = full <= room || i == 0 && wide(name) + after <= room;
            let (name, w) = if fits { (name, wide(name)) } else { ("", bare) };
            out.push((act, icon, name, r(x, y, w, h)));
            x += w;
        }
        out.push((Act::Delete, icons::DELETE, "", bin));
        out
    }

    // ---------- input ----------

    fn select(&mut self, i: usize) {
        self.sel = i;
        let row = i / COLUMNS;
        self.top = self.top.clamp((row + 1).saturating_sub(self.shown), row);
    }

    pub fn moved(&mut self, q: P) {
        if let Some(i) = self.visible().find(|&i| self.card(i).has(q)) {
            self.sel = i;
        }
        self.hot = self.act_at(q);
    }
    fn act_at(&self, q: P) -> Option<Act> {
        if self.folder_button().has(q) {
            return Some(Act::Folder);
        }
        if self.undo_button().is_some_and(|b| b.has(q)) {
            return Some(Act::Undo);
        }
        if self.is_empty() || !self.card(self.sel).has(q) {
            return None;
        }
        let b = self.buttons();
        // Anywhere else on the card copies
        Some(b.iter().find(|b| b.3.has(q)).map_or(Act::Copy, |b| b.0))
    }
    pub fn press(&mut self, q: P) -> Option<Act> {
        self.moved(q);
        self.hot
    }

    /// `notches` up (positive) or down.
    pub fn wheel(&mut self, notches: f32, q: P) {
        let last = self.rows().saturating_sub(self.shown) as f32;
        self.top = (self.top as f32 - notches).round().clamp(0.0, last) as usize;
        self.moved(q);
        // Keep the selection in view when the pointer is between cards
        if !self.is_empty() && !self.visible().contains(&self.sel) {
            let v = self.visible();
            self.sel = self.sel.clamp(v.start, v.end - 1);
        }
    }

    pub fn key(&mut self, key: u16, m: Mods) -> Option<Act> {
        self.hot = None;
        let last = self.entries.len().saturating_sub(1);
        let to = match key {
            vk::ESC => return Some(Act::Close),
            _ if m.ctrl && key == u16::from(b'Z') => {
                return (self.deleted > 0).then_some(Act::Undo);
            }
            _ if self.is_empty() => return None,
            vk::LEFT => self.sel.saturating_sub(1),
            vk::RIGHT => self.sel + 1,
            vk::UP if self.sel >= COLUMNS => self.sel - COLUMNS,
            vk::DOWN if self.sel / COLUMNS < last / COLUMNS => self.sel + COLUMNS,
            vk::HOME => 0,
            vk::END => last,
            vk::ENTER => return Some(Act::Copy),
            vk::DELETE => return Some(Act::Delete),
            _ => {
                return match u8::try_from(key).map_or('\0', char::from) {
                    'C' => Some(Act::Copy),
                    // There is nothing to edit in a video
                    'E' | 'P' if !m.ctrl && self.is_video(self.sel) => Some(Act::Open),
                    'E' if !m.ctrl => Some(Act::Edit),
                    'O' if !m.ctrl => Some(Act::Open),
                    _ => None,
                };
            }
        };
        self.select(to.min(last));
        None
    }

    // ---------- painting ----------

    /// Changes whenever the panel has to be drawn again.
    pub fn state(&self) -> impl PartialEq + use<> {
        let look = (self.sel, self.top, self.hot, self.copied);
        (self.len(), self.deleted, look)
    }

    /// Read the thumbnails about to be shown.
    pub fn load(&mut self, store: &Store) {
        let size = thumb_size(self.k);
        for i in self.visible() {
            if self.thumbs[i].is_none() {
                let t = store.thumb(&self.gfx.wic, &self.entries[i].name, size);
                self.thumbs[i] = Some(t.unwrap_or_default());
            }
        }
    }

    pub fn paint(&self, cv: &mut Canvas) {
        let (k, a) = (self.k, self.area);
        cv.draw(a, |cv| {
            cv.fill(a, 0xffffff, 1.0);
            let y = a.y + 24.0 * k;
            let title = self.tx.recent;
            let x = a.x + (PAD + 4.0) * k;
            cv.label(title, p(x, y), 17.0 * k, true, Align::Left, INK);
            if !self.is_empty() {
                let x = x + self.gfx.measure(title, 17.0 * k, true).x + 14.0 * k;
                let hint = self.hint();
                cv.label(hint, p(x, y), 14.0 * k, false, Align::Left, MUTE);
            }
            let b = self.folder_button();
            if self.hot == Some(Act::Folder) {
                cv.round(b, 8.0 * k, SOFT, 1.0);
            }
            self.button(cv, icons::FOLDER, self.tx.open_folder, b, INK);
            if let Some(b) = self.undo_button() {
                // Tinted, to be found right after a slip
                let hot = self.hot == Some(Act::Undo);
                cv.round(b, 8.0 * k, if hot { 0xffd98a } else { 0xffedc2 }, 1.0);
                self.button(cv, icons::UNDO, self.tx.undo_delete, b, INK);
            }
            if self.is_empty() {
                let c = p(a.center().x, a.y + (HEAD + CARD.y / 2.0) * k - 12.0 * k);
                let s = if self.deleted > 0 {
                    self.tx.none_left.to_string()
                } else {
                    (self.tx.none_yet)(&self.hotkey)
                };
                cv.label(&s, c, 15.0 * k, false, Align::Center, MUTE);
            }
            for i in self.visible() {
                self.paint_card(cv, i);
            }
            if self.rows() > self.shown {
                let track = (a.bottom() - PAD * k) - (a.y + HEAD * k);
                let part = track / self.rows() as f32;
                let x = a.right() - 8.0 * k;
                let y = a.y + HEAD * k + part * self.top as f32;
                cv.round(
                    r(x, y, 4.0 * k, part * self.shown as f32),
                    2.0 * k,
                    0xa9b7b3,
                    1.0,
                );
            }
        });
    }

    /// What a click does. Says the word that a button has no room for.
    fn hint(&self) -> &'static str {
        match self.hot {
            Some(Act::Edit) => self.tx.edit,
            Some(Act::Open) if self.is_video(self.sel) => self.tx.play,
            Some(Act::Open) => self.tx.open,
            Some(Act::Delete) => self.tx.delete,
            _ => self.tx.click_to_copy,
        }
    }

    fn paint_card(&self, cv: &mut Canvas, i: usize) {
        let (k, c, e) = (self.k, self.card(i), &self.entries[i]);
        let on = i == self.sel;
        if on {
            cv.round(c, 9.0 * k, INK, 1.0);
        }
        let size = thumb_size(k);
        let well = r(
            c.x + (4.0 * k).round(),
            c.y + (4.0 * k).round(),
            size.x,
            size.y,
        );
        cv.fill(well, SOFT, 1.0);
        if let Some(t) = self.thumbs[i].as_ref().filter(|t| t.w > 0) {
            let (w, h) = (t.w as f32, t.h as f32);
            let at = (well.center() - p(w / 2.0, h / 2.0)).round();
            cv.clip(well, |cv| cv.put(t, at));
            // White screenshots need an edge
            cv.frame(r(at.x, at.y, w, h).meet(well).grow(-0.5), 1.0, 0, 0.14);
        }
        if let Some((seconds, _)) = e.video {
            self.paint_length(cv, well, seconds);
        }
        if self.copied == Some(i) {
            cv.fill(well, INK, 0.72);
            cv.label(
                self.tx.copied,
                well.center(),
                20.0 * k,
                true,
                Align::Center,
                0xffffff,
            );
        }
        let y = c.bottom() - 20.0 * k;
        if !on {
            let at = p(c.x + 8.0 * k, y);
            cv.label(&e.when, at, 14.0 * k, false, Align::Left, INK);
            let s = match e.video {
                Some((_, bytes)) => megabytes(bytes, self.tx),
                None => format!("{} × {}", e.size.0, e.size.1),
            };
            let at = p(c.right() - 8.0 * k, y);
            cv.label(&s, at, 13.0 * k, false, Align::Right, MUTE);
            return;
        }
        for (act, icon, name, b) in self.buttons() {
            if self.hot == Some(act) {
                cv.round(b, 7.0 * k, 0x3a504b, 1.0);
            }
            self.button(cv, icon, name, b, 0xffffff);
        }
    }

    /// A sign on a video, with its length.
    fn paint_length(&self, cv: &Canvas, well: R, seconds: u64) {
        let (k, s) = (self.k, clock(seconds));
        let w = self.gfx.measure(&s, SMALL * k, false).x + 26.0 * k;
        let b = r(well.x + 6.0 * k, well.bottom() - 28.0 * k, w, 22.0 * k);
        cv.round(b, 5.0 * k, INK, 1.0);
        let (x, y) = (b.x + 6.0 * k, b.center().y);
        let sign = [p(x, y - 5.0 * k), p(x + 9.0 * k, y), p(x, y + 5.0 * k)];
        cv.fill_poly(&sign, 0xffffff, 1.0);
        let at = p(x + 14.0 * k, y);
        cv.label(&s, at, SMALL * k, false, Align::Left, 0xffffff);
    }

    /// An icon and a word next to it.
    fn button(&self, cv: &Canvas, icon: Icon, name: &str, b: R, c: u32) {
        let (k, mid) = (self.k, b.center());
        let (side, gap) = (ICON * k, 4.0 * k);
        let mut x = mid.x;
        if !name.is_empty() {
            let text = self.gfx.measure(name, SMALL * k, false).x;
            x -= (gap + text) / 2.0;
            let at = p(x + side / 2.0 + gap, mid.y);
            cv.label(name, at, SMALL * k, false, Align::Left, c);
        }
        icons::draw(cv, icon, p(x, mid.y), side / 24.0, c, 1.0);
    }
}
