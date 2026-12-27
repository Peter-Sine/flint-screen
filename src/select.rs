//! Choosing what to capture on the frozen screen: click a window or drag an area. A switch at the
//! top decides between a picture and a video.

use crate::aim::RED;
use crate::canvas::*;
use crate::editor::Cursor;
use crate::geom::*;
use crate::icons;
use crate::lang::Texts;
use crate::model::INK;
use crate::paint;
use std::rc::Rc;

/// The loupe shows this many screen pixels each way from the pointer, this many times larger.
const REACH: f32 = 15.0;
const CELLS: f32 = 2.0 * REACH + 1.0;
const CELL: f32 = 4.0;
const SOFT: u32 = 0xe9efed;
const FONT: f32 = 15.0;

/// Everything besides the pointer that can be seen: what is chosen, whether by dragging, the
/// scale, the switch, whether it says Video, and which side of it the pointer is on.
type Look = (R, bool, f32, [R; 2], bool, Option<bool>);

pub struct Select {
    pub tx: &'static Texts,
    pub frame: Rc<Frame>,
    /// Front to back.
    pub windows: Vec<R>,
    /// The monitor under the pointer, and its scale.
    pub screen: R,
    pub k: f32,
    pub mouse: P,
    /// Record instead of taking a picture.
    pub video: bool,
    start: Option<P>,
    /// The button went down on the switch.
    switching: bool,
    /// How wide its two sides are at scale 1.
    wide: [f32; 2],
    seen: Option<(P, Look)>,
}

impl Select {
    pub fn new(
        gfx: &Gfx,
        tx: &'static Texts,
        frame: Rc<Frame>,
        windows: Vec<R>,
        (screen, k): (R, f32),
        mouse: P,
    ) -> Select {
        Select {
            tx,
            frame,
            windows,
            screen,
            k,
            mouse,
            video: false,
            start: None,
            switching: false,
            // An icon, the word and the key
            wide: [tx.picture, tx.video].map(|s| gfx.measure(s, FONT, true).x + 65.0),
            seen: None,
        }
    }

    pub fn dragging(&self) -> bool {
        self.start
            .is_some_and(|s| (s.x - self.mouse.x).abs().max((s.y - self.mouse.y).abs()) >= 6.0)
    }
    /// What would be captured now.
    pub fn area(&self) -> R {
        let full = self.frame.rect();
        if let Some(s) = self.start.filter(|_| self.dragging()) {
            // Both the first and the last pixel belong to it
            let b = R::span(s, self.mouse);
            return r(b.x, b.y, b.w + 1.0, b.h + 1.0).meet(full);
        }
        let hit = self.windows.iter().find(|w| w.has(self.mouse));
        let area = hit.copied().unwrap_or(self.screen).meet(full);
        if area.is_empty() { full } else { area }
    }

    pub fn moved(&mut self, q: P) {
        self.mouse = q;
    }
    pub fn down(&mut self, q: P) {
        self.mouse = q;
        if let Some(video) = self.side_at(q) {
            // Either side does what the pointer is on
            self.video = video;
            self.switching = true;
            return;
        }
        self.start = Some(q);
    }
    /// The chosen area, when the button is let go.
    pub fn up(&mut self, q: P) -> Option<R> {
        self.mouse = q;
        if std::mem::take(&mut self.switching) {
            return None;
        }
        self.start?;
        Some(self.area())
    }
    pub fn cursor(&self) -> Cursor {
        match self.side_at(self.mouse) {
            Some(_) => Cursor::Hand,
            None => Cursor::Hidden,
        }
    }

    // ---------- the switch ----------

    /// Picture and Video, side by side at the top of the monitor.
    fn sides(&self) -> [R; 2] {
        let (k, s, [a, b]) = (self.k, self.screen, self.wide);
        let x = s.center().x - (a + b + 2.0) / 2.0 * k;
        let (y, h) = (s.y + 18.0 * k, 38.0 * k);
        [
            r(x.round(), y.round(), (a * k).round(), h.round()),
            r(
                (x + (a + 2.0) * k).round(),
                y.round(),
                (b * k).round(),
                h.round(),
            ),
        ]
    }
    /// The one under the pointer, unless an area is being dragged.
    fn side_at(&self, q: P) -> Option<bool> {
        let [a, b] = self.sides();
        if self.start.is_some() || !a.union(b).grow(4.0 * self.k).has(q) {
            return None;
        }
        Some(q.x >= b.x)
    }
    fn look(&self) -> Look {
        let hot = self.side_at(self.mouse);
        let dragging = self.dragging();
        (self.area(), dragging, self.k, self.sides(), self.video, hot)
    }

    fn paint_switch(&self, cv: &mut Canvas) {
        let (k, [a, b]) = (self.k, self.sides());
        let all = a.union(b).grow(4.0 * k);
        if !cv.shows(all.grow(18.0 * k)) {
            return;
        }
        let hot = self.side_at(self.mouse);
        // Nearly gone while dragging, to see what is behind
        let there = if self.dragging() { 0.15 } else { 1.0 };
        cv.group(all.grow(18.0 * k), there, |cv| {
            cv.panel(all, 12.0 * k, k);
            for (b, video) in [(a, false), (b, true)] {
                let on = video == self.video;
                let ink = if on { 0xffffff } else { INK };
                if on {
                    cv.round(b, 8.0 * k, INK, 1.0);
                } else if hot == Some(video) {
                    cv.round(b, 8.0 * k, SOFT, 1.0);
                }
                let (icon, name) = match video {
                    false => (icons::PICTURE, self.tx.picture),
                    true => (icons::VIDEO, self.tx.video),
                };
                let y = b.center().y;
                icons::draw(cv, icon, p(b.x + 21.0 * k, y), k * 0.83, ink, 1.0);
                let x = b.x + 37.0 * k;
                cv.label(name, p(x, y), FONT * k, on, Align::Left, ink);
                if !on {
                    let at = p(b.right() - 10.0 * k, y);
                    cv.label("R", at, 12.0 * k, false, Align::Right, 0x53625f);
                }
            }
        });
    }

    // ---------- painting ----------

    fn cross(&self, q: P) -> [R; 2] {
        let f = self.frame.rect();
        [r(f.x, q.y, f.w, 1.0), r(q.x, f.y, 1.0, f.h)]
    }
    fn loupe(&self, q: P, k: f32) -> R {
        let (side, s) = (CELLS * CELL * k, self.screen);
        let (w, h) = (side + 6.0 * k, side + 34.0 * k);
        let gap = 16.0 * k;
        let x = if q.x + gap + w + 10.0 * k > s.right() {
            q.x - gap - w
        } else {
            q.x + gap
        };
        let y = if q.y + gap + h + 10.0 * k > s.bottom() {
            q.y - gap - h
        } else {
            q.y + gap
        };
        r(x.round(), y.round(), w.round(), h.round())
    }

    pub fn damage(&mut self) -> Vec<R> {
        let full = self.frame.rect();
        let now = (self.mouse, self.look());
        let Some(old) = self.seen.replace(now) else {
            return vec![full];
        };
        if old == now {
            return vec![];
        }
        let (was, is) = (old.1, now.1);
        let mut out = paint::strips(was.0, is.0, 4.0);
        if was.1 != is.1 || was.4 != is.4 {
            // The frame around a window is thicker than around a dragged area, and red for videos
            for b in [was.0, is.0] {
                let m = 4.0;
                out.push(r(b.x, b.y, b.w, m));
                out.push(r(b.x, b.bottom() - m, b.w, m));
                out.push(r(b.x, b.y, m, b.h));
                out.push(r(b.right() - m, b.y, m, b.h));
            }
        }
        let switch = |l: &Look| (l.1, l.3, l.4, l.5);
        if switch(&was) != switch(&is) {
            for l in [was, is] {
                out.push(l.3[0].union(l.3[1]).grow(22.0 * l.2));
            }
        }
        for (q, k) in [(old.0, was.2), (now.0, is.2)] {
            out.extend(self.cross(q).map(|l| l.grow(1.0)));
            out.push(self.loupe(q, k).grow(18.0 * k));
        }
        out.iter_mut().for_each(|q| *q = q.outward().meet(full));
        out.retain(|q| !q.is_empty());
        out
    }

    pub fn paint(&self, cv: &mut Canvas, part: R) {
        let (k, b) = (self.k, self.area());
        paint::backdrop(cv, &self.frame, part, b, 128);
        cv.draw(part, |cv| {
            let w = if self.dragging() && !self.video {
                1.0
            } else {
                3.0
            };
            let color = if self.video { RED } else { 0xffffff };
            cv.frame(b.grow(-w / 2.0), w, color, 1.0);
            self.paint_switch(cv);
            if self.side_at(self.mouse).is_some() {
                return;
            }
            // With dark edges, or it can't be seen on a white window
            let [across, down] = self.cross(self.mouse);
            for d in [-1.0, 1.0] {
                cv.fill(across.shift(p(0.0, d)), INK, 0.4);
                cv.fill(down.shift(p(d, 0.0)), INK, 0.4);
            }
            cv.fill(across, 0xffffff, 0.63);
            cv.fill(down, 0xffffff, 0.63);
            let l = self.loupe(self.mouse, k);
            if cv.shows(l.grow(18.0 * k)) {
                self.paint_loupe(cv, l, b);
            }
        });
    }

    fn paint_loupe(&self, cv: &mut Canvas, l: R, area: R) {
        let (k, f) = (self.k, &self.frame);
        cv.panel(l, 9.0 * k, k);
        let cell = CELL * k;
        let o = p(l.x + 3.0 * k, l.y + 3.0 * k).round();
        let first = self.mouse - f.origin - p(REACH, REACH);
        let (left, top) = (first.x as i32, first.y as i32);
        let side = (CELLS * cell).round();
        // Written straight into the picture: drawing a thousand squares would be slow
        let from = p(o.x - cv.rect().x, o.y - cv.rect().y);
        cv.rows(r(o.x, o.y, side, side), |x, y, row| {
            let at = |v: usize, from: f32| ((v as f32 - from + 0.5) / cell) as i32;
            let y = top + at(y, from.y);
            for (i, q) in row.iter_mut().enumerate() {
                let x = left + at(x + i, from.x);
                let inside = x >= 0 && y >= 0 && x < f.w as i32 && y < f.h as i32;
                let c = if inside {
                    f.px[y as usize * f.w + x as usize]
                } else {
                    INK
                };
                *q = 0xff000000 | c;
            }
        });
        // Around the pixel under the pointer, not over it
        let c = R::span(
            (o + p(REACH, REACH) * cell).round(),
            (o + p(REACH + 1.0, REACH + 1.0) * cell).round(),
        );
        cv.frame(c.grow(1.5), 1.0, 0xffffff, 1.0);
        cv.frame(c.grow(0.5), 1.0, INK, 1.0);
        let s = if self.dragging() {
            format!("{} × {}", area.w, area.h)
        } else {
            format!("{}, {}", self.mouse.x, self.mouse.y)
        };
        let at = p(l.center().x, l.bottom() - 15.0 * k);
        cv.label(&s, at, 14.0 * k, true, Align::Center, INK);
    }
}
