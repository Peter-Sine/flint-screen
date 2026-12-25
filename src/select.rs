//! Choosing what to capture on the frozen screen: click a window or drag an area.

use crate::canvas::*;
use crate::geom::*;
use crate::model::INK;
use crate::paint;
use std::rc::Rc;

/// The loupe shows this many screen pixels each way from the pointer, this many times larger.
const REACH: f32 = 15.0;
const CELLS: f32 = 2.0 * REACH + 1.0;
const CELL: f32 = 4.0;

pub struct Select {
    pub frame: Rc<Frame>,
    /// Front to back.
    pub windows: Vec<R>,
    /// The monitor under the pointer, and its scale.
    pub screen: R,
    pub k: f32,
    pub mouse: P,
    start: Option<P>,
    seen: Option<(R, P, bool, f32)>,
}

impl Select {
    pub fn new(frame: Rc<Frame>, windows: Vec<R>, screen: R, k: f32, mouse: P) -> Select {
        Select {
            frame,
            windows,
            screen,
            k,
            mouse,
            start: None,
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
        self.start = Some(q);
    }
    /// The chosen area, when the button is let go.
    pub fn up(&mut self, q: P) -> Option<R> {
        self.mouse = q;
        self.start?;
        Some(self.area())
    }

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
        let (area, full) = (self.area(), self.frame.rect());
        let now = (area, self.mouse, self.dragging(), self.k);
        let Some(old) = self.seen.replace(now) else {
            return vec![full];
        };
        if old == now {
            return vec![];
        }
        let mut out = paint::strips(old.0, area, 4.0);
        if old.2 != now.2 {
            // The frame around a window is thicker than around a dragged area
            for b in [old.0, area] {
                let m = 4.0;
                out.push(r(b.x, b.y, b.w, m));
                out.push(r(b.x, b.bottom() - m, b.w, m));
                out.push(r(b.x, b.y, m, b.h));
                out.push(r(b.right() - m, b.y, m, b.h));
            }
        }
        for (q, k) in [(old.1, old.3), (now.1, now.3)] {
            out.extend(self.cross(q));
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
            let w = if self.dragging() { 1.0 } else { 3.0 };
            cv.frame(b.grow(-w / 2.0), w, 0xffffff, 1.0);
            for q in self.cross(self.mouse) {
                cv.fill(q, 0xffffff, 0.63);
            }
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
