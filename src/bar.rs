//! The controls for recording: a small bar near the area. Like the editor it knows nothing about
//! windows, so tests can drive it.

use crate::canvas::*;
use crate::editor::vk;
use crate::geom::*;
use crate::icons::{self, Icon};
use crate::lang::Texts;
use crate::model::INK;
use std::rc::Rc;

const SOFT: u32 = 0xe9efed;
const MUTE: u32 = 0x53625f;
const FONT: f32 = 15.0;
/// Under the icons.
const SMALL: f32 = 12.0;
const DOT: f32 = 12.0;
const RED: u32 = 0xe5322d;
const STOP: u32 = 0xc9211c;
const GREEN: u32 = 0x6fdc98;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Btn {
    Sound,
    Mic,
    Record,
    Cancel,
    Pause,
    Stop,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Ready,
    /// Record was pressed, but there is no picture yet.
    Starting,
    Recording,
    Paused,
    Saving,
}

pub struct Bar {
    gfx: Rc<Gfx>,
    pub tx: &'static Texts,
    pub k: f32,
    /// The monitor, and the same without its taskbar.
    screen: R,
    work: R,
    /// What is recorded.
    pub area: R,
    pub phase: Phase,
    /// The computer's sound, the microphone, and how loud they are, 0 to 1.
    pub on: [bool; 2],
    pub level: [f32; 2],
    pub seconds: u64,
    pub bytes: u64,
    /// The red dot fades in and out, 0 to 1.
    pub glow: f32,
    /// Only the time, to be out of the way.
    pub small: bool,
    pub hot: Option<Btn>,
    /// The shortcut that stops.
    key: String,
}

/// Everything that can be seen. When it changes the bar has to be drawn again.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    phase: Phase,
    on: [bool; 2],
    level: [u32; 2],
    glow: u32,
    small: bool,
    hot: Option<Btn>,
    seconds: u64,
    size: String,
    area: R,
}

/// "0:34", "12:05" or "1:02:03".
pub fn clock(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match h {
        0 => format!("{m}:{s:02}"),
        _ => format!("{h}:{m:02}:{s:02}"),
    }
}
/// "2.4 MB" or "31 MB".
pub fn megabytes(bytes: u64, tx: &Texts) -> String {
    let n = bytes as f64 / 1e6;
    (tx.megabytes)(&match n {
        ..9.95 => format!("{n:.1}"),
        _ => format!("{n:.0}"),
    })
}

/// What is in the bar, in its order.
#[derive(Clone, Copy, PartialEq)]
enum Item {
    Time,
    Size,
    Saving,
    Btn(Btn),
}

impl Bar {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        gfx: &Rc<Gfx>,
        tx: &'static Texts,
        (screen, work, k): (R, R, f32),
        area: R,
        sound: bool,
        key: String,
    ) -> Bar {
        Bar {
            gfx: gfx.clone(),
            tx,
            k: k.min(screen.w / 700.0),
            screen,
            work,
            area,
            phase: Phase::Ready,
            // The microphone is never on without being asked for
            on: [sound, false],
            level: [0.0; 2],
            seconds: 0,
            bytes: 0,
            glow: 1.0,
            small: false,
            hot: None,
            key,
        }
    }

    pub fn running(&self) -> bool {
        matches!(
            self.phase,
            Phase::Starting | Phase::Recording | Phase::Paused
        )
    }
    fn size_text(&self) -> String {
        match self.phase {
            Phase::Paused => self.tx.paused.into(),
            Phase::Starting => self.tx.starting.into(),
            _ => megabytes(self.bytes, self.tx),
        }
    }

    // ---------- layout ----------

    /// Items with the space before each and their width, at scale 1.
    fn items(&self) -> Vec<(Item, f32, f32)> {
        let tx = self.tx;
        let wide = |s: &str, size, bold| self.gfx.measure(s, size * self.k, bold).x / self.k;
        let tool = |name: &str| (wide(name, SMALL, false) + 10.0).max(50.0);
        // As wide as the widest number, so that nothing moves about
        let digits = |s: String| s.replace(|c: char| c.is_ascii_digit(), "0");
        let time = 9.0 + DOT + 8.0 + wide(&digits(clock(self.seconds)), FONT, true) + 4.0;
        let sound = [
            (Item::Btn(Btn::Sound), 0.0, tool(tx.off)),
            (Item::Btn(Btn::Mic), 1.0, tool(tx.off)),
        ];
        let button = |s: &str| 14.0 + DOT + 8.0 + wide(s, FONT, true) + 14.0;
        match self.phase {
            Phase::Saving => vec![(Item::Saving, 0.0, wide(tx.saving, FONT, true) + 20.0)],
            Phase::Ready => {
                let mut v = sound.to_vec();
                v.push((Item::Btn(Btn::Record), 8.0, button(tx.record)));
                v.push((Item::Btn(Btn::Cancel), 8.0, 32.0));
                v
            }
            _ if self.small => {
                let open = if self.on[1] { 24.0 } else { 0.0 };
                vec![(Item::Time, 0.0, time + open)]
            }
            _ => {
                let size = wide(&digits(self.size_text()), FONT, false);
                let words = wide(tx.paused, FONT, false).max(wide(tx.starting, FONT, false));
                let size = size.max(words).max(62.0) + 4.0;
                let mut v = vec![(Item::Time, 0.0, time.max(72.0)), (Item::Size, 8.0, size)];
                v.extend(sound);
                v[2].1 = 8.0;
                let pause = tool(tx.pause).max(tool(tx.go_on));
                v.push((Item::Btn(Btn::Pause), 1.0, pause));
                let stop = button(tx.stop) + 8.0 + wide(&self.key, 13.0, false);
                v.push((Item::Btn(Btn::Stop), 8.0, stop));
                v
            }
        }
    }

    /// Below the area, above it, or in it.
    pub fn rect(&self) -> R {
        let (k, a, s) = (self.k, self.area, self.screen);
        let w: f32 = self.items().iter().map(|i| i.1 + i.2).sum();
        let small = self.small && self.running();
        let (w, h) = match small {
            true => ((w + 10.0) * k, 36.0 * k),
            false => ((w + 14.0) * k, 56.0 * k),
        };
        let (w, h) = (w.round(), h.round());
        let gap = 12.0 * k;
        let (below, above) = (a.bottom() + gap, a.y - h - gap);
        let y = if below + h <= s.bottom() - 6.0 * k {
            below
        } else if above >= s.y + 6.0 * k {
            above
        } else {
            self.work.bottom() - h - gap
        };
        let edge = 8.0 * k;
        let x = (a.center().x - w / 2.0)
            .min(s.right() - w - edge)
            .max(s.x + edge);
        r(x.round(), y.round(), w, h)
    }
    fn places(&self) -> Vec<(Item, R)> {
        let (k, b) = (self.k, self.rect());
        let small = self.small && self.running();
        let mut x = b.x + if small { 2.0 } else { 7.0 } * k;
        (self.items().into_iter())
            .map(|(item, gap, w)| {
                x += gap * k;
                let h = match item {
                    Item::Btn(Btn::Sound | Btn::Mic | Btn::Pause) => 46.0,
                    _ => 40.0,
                } * k;
                let q = r(x, b.center().y - h / 2.0, w * k, h);
                x += w * k;
                (item, q)
            })
            .collect()
    }
    /// Whether it lies on what is recorded.
    pub fn inside(&self) -> bool {
        self.rect().touches(self.area)
    }
    /// Where a note `w` by `h` goes, centered on `on` or on the bar.
    pub fn beside(&self, w: f32, h: f32, on: Option<Btn>) -> R {
        let (k, b, s) = (self.k, self.rect(), self.screen);
        let at = self.places().into_iter();
        let at = (at.filter(|i| on.is_some_and(|o| i.0 == Item::Btn(o))))
            .map(|i| i.1)
            .next();
        let x = (at.unwrap_or(b).center().x - w / 2.0)
            .min(s.right() - w - 8.0 * k)
            .max(s.x + 8.0 * k);
        let below = b.bottom() + 8.0 * k;
        let y = if below + h < s.bottom() - 4.0 * k {
            below
        } else {
            b.y - h - 8.0 * k
        };
        r(x.round(), y.round(), w.round(), h.round())
    }

    // ---------- input ----------

    fn button_at(&self, q: P) -> Option<Btn> {
        self.places().into_iter().find_map(|(i, b)| match i {
            Item::Btn(id) if b.has(q) => Some(id),
            _ => None,
        })
    }
    pub fn moved(&mut self, q: P) {
        self.hot = self.button_at(q);
    }
    pub fn press(&mut self, q: P) -> Option<Btn> {
        self.moved(q);
        self.hot
    }
    /// Only before recording: afterwards the keys belong to other programs.
    pub fn key(&self, key: u16) -> Option<Btn> {
        if self.phase != Phase::Ready {
            return None;
        }
        match key {
            vk::ENTER => Some(Btn::Record),
            vk::ESC => Some(Btn::Cancel),
            0x53 => Some(Btn::Sound),
            0x4d => Some(Btn::Mic),
            _ => None,
        }
    }

    /// What the button under the pointer is.
    pub fn tip(&self) -> Option<String> {
        let tx = self.tx;
        let ready = self.phase == Phase::Ready;
        let named = |name: &str, on: bool, key: &str| {
            let state = if on { tx.is_on } else { tx.is_off };
            match ready {
                true => format!("{name}: {state} ({key})"),
                false => format!("{name}: {state}"),
            }
        };
        Some(match self.hot? {
            Btn::Sound => named(tx.computer_sound, self.on[0], "S"),
            Btn::Mic => named(tx.microphone, self.on[1], "M"),
            Btn::Record => "Enter".into(),
            Btn::Cancel => tx.tip_cancel.into(),
            Btn::Pause | Btn::Stop => return None,
        })
    }

    // ---------- painting ----------

    pub fn look(&self) -> Look {
        let level = [0, 1].map(|i| match self.on[i] && self.phase != Phase::Saving {
            true => self.level_shown(i) as u32,
            false => 0,
        });
        let glow = match self.phase {
            Phase::Recording => (self.glow * 16.0) as u32,
            _ => 0,
        };
        Look {
            phase: self.phase,
            on: self.on,
            level,
            glow,
            small: self.small,
            hot: self.hot,
            seconds: self.seconds,
            size: self.size_text(),
            area: self.area,
        }
    }
    /// How long the bar of a level is.
    fn level_shown(&self, i: usize) -> f32 {
        let l = match self.phase {
            Phase::Paused => 0.0,
            _ => self.level[i],
        };
        (l.clamp(0.0, 1.0) * 26.0 * self.k).round()
    }

    pub fn paint(&self, cv: &mut Canvas) {
        let b = self.rect();
        cv.draw(b, |cv| {
            cv.fill(b, 0xffffff, 1.0);
            for (item, q) in self.places() {
                match item {
                    Item::Time => self.paint_time(cv, q),
                    Item::Size => {
                        let at = p(q.x, q.center().y);
                        let s = self.size_text();
                        cv.label(&s, at, FONT * self.k, false, Align::Left, MUTE);
                    }
                    Item::Saving => {
                        let s = self.tx.saving;
                        cv.label(s, q.center(), FONT * self.k, true, Align::Center, INK);
                    }
                    Item::Btn(id) => self.paint_button(cv, id, q),
                }
            }
        });
    }

    fn paint_time(&self, cv: &Canvas, q: R) {
        let k = self.k;
        let c = p(q.x + (9.0 + DOT / 2.0) * k, q.center().y);
        let rad = DOT / 2.0 * k;
        if self.phase != Phase::Recording {
            cv.circle(c, rad - k, 2.0 * k, MUTE, 1.0);
        } else {
            cv.dot(c, rad, RED, 0.25 + 0.75 * self.glow);
        }
        let s = clock(self.seconds);
        let x = c.x + rad + 8.0 * k;
        cv.label(&s, p(x, c.y), FONT * k, true, Align::Left, INK);
        if self.small && self.on[1] {
            // Never listening without a sign of it
            let at = p(q.right() - 10.0 * k, c.y);
            icons::draw(cv, icons::MIC, at, k * 0.83, STOP, 1.0);
        }
    }

    fn paint_button(&self, cv: &Canvas, id: Btn, q: R) {
        let (k, c, tx) = (self.k, q.center(), self.tx);
        let hot = self.hot == Some(id);
        let tool = |icon: Icon, ink| {
            icons::draw(cv, icon, c - p(0.0, 7.0 * k), k * 0.83, ink, 1.0);
        };
        let word = |s: &str| {
            let at = c + p(0.0, 13.0 * k);
            cv.label(s, at, SMALL * k, false, Align::Center, MUTE);
        };
        match id {
            Btn::Sound | Btn::Mic => {
                let i = usize::from(id == Btn::Mic);
                let icons = [
                    [icons::SOUND_OFF, icons::SOUND],
                    [icons::MIC_OFF, icons::MIC],
                ];
                let icon = icons[i][usize::from(self.on[i])];
                if !self.on[i] {
                    if hot {
                        cv.round(q, 8.0 * k, SOFT, 1.0);
                    }
                    tool(icon, INK);
                    return word(tx.off);
                }
                cv.round(q, 8.0 * k, if hot { 0x2c423d } else { INK }, 1.0);
                tool(icon, 0xffffff);
                let (w, h) = (26.0 * k, 4.0 * k);
                let track = r(c.x - w / 2.0, c.y + 11.0 * k, w, h);
                cv.round(track, h / 2.0, 0xffffff, 0.25);
                let w = self.level_shown(i);
                if w > 0.0 {
                    cv.round(r(track.x, track.y, w.max(h), h), h / 2.0, GREEN, 1.0);
                }
            }
            Btn::Pause => {
                if hot {
                    cv.round(q, 8.0 * k, SOFT, 1.0);
                }
                let paused = self.phase == Phase::Paused;
                tool([icons::PAUSE, icons::PLAY][usize::from(paused)], INK);
                word(if paused { tx.go_on } else { tx.pause });
            }
            Btn::Cancel => {
                if hot {
                    cv.round(q, 8.0 * k, SOFT, 1.0);
                }
                icons::draw(cv, icons::CLOSE, c, k * 0.83, INK, 1.0);
            }
            Btn::Record | Btn::Stop => {
                let stop = id == Btn::Stop;
                let colors = [[INK, 0x2c423d], [STOP, 0xa81914]];
                let back = colors[usize::from(stop)][usize::from(hot)];
                cv.round(q, 8.0 * k, back, 1.0);
                let sign = p(q.x + (14.0 + DOT / 2.0) * k, c.y);
                if stop {
                    let half = DOT / 2.0 * k;
                    cv.round(r(sign.x, c.y, 0.0, 0.0).grow(half), 2.0 * k, 0xffffff, 1.0);
                } else {
                    cv.dot(sign, DOT / 2.0 * k, 0xff5a52, 1.0);
                }
                let x = q.x + (14.0 + DOT + 8.0) * k;
                let s = if stop { tx.stop } else { tx.record };
                cv.label(s, p(x, c.y), FONT * k, true, Align::Left, 0xffffff);
                if stop {
                    let at = p(q.right() - 14.0 * k, c.y);
                    cv.label(&self.key, at, 13.0 * k, false, Align::Right, 0xffffff);
                }
            }
        }
    }
}
