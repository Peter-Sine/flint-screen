//! The area about to be recorded: live, with everything around it darkened, and still to be moved
//! or resized. Like the editor it knows nothing about windows.

use crate::canvas::*;
use crate::editor::Cursor;
use crate::geom::*;
use crate::model::INK;
use crate::paint;

/// While choosing and before recording.
pub const RED: u32 = 0xff4a43;
/// Smaller ones are of no use, and some encoders can't do them.
const LEAST: f32 = 60.0;
/// Half transparent, as (alpha, red, green, blue) already multiplied.
const DARK: u32 = 0x8003_1010;
/// Not to be seen, but Windows gives us the mouse where a window isn't fully transparent.
const CLEAR: u32 = 0x0100_0000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grip {
    Move,
    /// Which edges follow the pointer: 0, 0.5 or 1 across and down.
    Edge(P),
}

pub struct Aim {
    pub area: R,
    /// The monitor it is on, and its scale.
    pub screen: R,
    k: f32,
    drag: Option<(Grip, P, R)>,
    seen: Option<R>,
}

impl Aim {
    pub fn new(area: R, screen: R, k: f32) -> Aim {
        // At least so large, and all of it on one monitor
        let w = area.w.max(LEAST * k).min(screen.w);
        let h = area.h.max(LEAST * k).min(screen.h);
        let x = area.x.min(screen.right() - w).max(screen.x);
        let y = area.y.min(screen.bottom() - h).max(screen.y);
        let mut area = r(x, y, w, h).outward().meet(screen);
        if area.w >= screen.w - 3.0 && area.h >= screen.h - 3.0 {
            area = screen;
        }
        Aim {
            area,
            screen,
            k,
            drag: None,
            seen: None,
        }
    }

    pub fn whole(&self) -> bool {
        self.area == self.screen
    }
    fn grips(&self) -> Vec<(P, P)> {
        if self.whole() {
            return vec![];
        }
        let a = self.area;
        [0.0, 0.5, 1.0]
            .into_iter()
            .flat_map(|x| [0.0, 0.5, 1.0].map(|y| p(x, y)))
            .filter(|e| *e != p(0.5, 0.5))
            .map(|e| (p(a.x + a.w * e.x, a.y + a.h * e.y), e))
            .collect()
    }
    fn grip(&self, q: P) -> Option<Grip> {
        if self.whole() {
            return None;
        }
        let near = |g: &(P, P)| g.0.dist(q) < 12.0 * self.k;
        let edge = self.grips().into_iter().find(near).map(|g| Grip::Edge(g.1));
        edge.or(self.area.has(q).then_some(Grip::Move))
    }
    pub fn cursor(&self, q: P) -> Cursor {
        match self.drag.map(|d| d.0).or_else(|| self.grip(q)) {
            None => Cursor::Arrow,
            Some(Grip::Move) => Cursor::Move,
            Some(Grip::Edge(e)) if e.x == 0.5 => Cursor::SizeNS,
            Some(Grip::Edge(e)) if e.y == 0.5 => Cursor::SizeWE,
            Some(Grip::Edge(e)) if e.x == e.y => Cursor::SizeNWSE,
            Some(Grip::Edge(_)) => Cursor::SizeNESW,
        }
    }

    pub fn down(&mut self, q: P) {
        self.drag = self.grip(q).map(|g| (g, q, self.area));
    }
    pub fn up(&mut self) {
        self.drag = None;
    }
    pub fn moved(&mut self, q: P) {
        let Some((grip, from, a)) = self.drag else {
            return;
        };
        let (d, s, least) = ((q - from).round(), self.screen, LEAST * self.k);
        self.area = match grip {
            Grip::Move => r(
                (a.x + d.x).min(s.right() - a.w).max(s.x),
                (a.y + d.y).min(s.bottom() - a.h).max(s.y),
                a.w,
                a.h,
            ),
            Grip::Edge(e) => {
                let side = |e: f32, d: f32, low: f32, high: f32, min: f32, max: f32| match e {
                    0.0 => ((low + d).min(high - least).max(min), high),
                    1.0 => (low, (high + d).max(low + least).min(max)),
                    _ => (low, high),
                };
                let (x0, x1) = side(e.x, d.x, a.x, a.right(), s.x, s.right());
                let (y0, y1) = side(e.y, d.y, a.y, a.bottom(), s.y, s.bottom());
                R::span(p(x0, y0), p(x1, y1))
            }
        };
    }

    // ---------- painting ----------

    /// The parts that look different since the last call. Everything the first time.
    pub fn damage(&mut self) -> Vec<R> {
        let Some(old) = self.seen.replace(self.area) else {
            return vec![self.screen];
        };
        let mut out = paint::strips(old, self.area, 8.0 * self.k);
        if old != self.area {
            // The knobs in the middle of the sides move even if their side doesn't
            for a in [old, self.area] {
                for q in [
                    p(a.center().x, a.y),
                    p(a.center().x, a.bottom()),
                    p(a.x, a.center().y),
                    p(a.right(), a.center().y),
                ] {
                    out.push(r(q.x, q.y, 0.0, 0.0).grow(8.0 * self.k));
                }
            }
        }
        (out.iter_mut()).for_each(|q| *q = q.outward().meet(self.screen));
        out.retain(|q| !q.is_empty());
        merge(&mut out);
        out
    }

    /// Onto a transparent canvas.
    pub fn paint(&self, cv: &mut Canvas, part: R) {
        let (k, o) = (self.k, cv.origin);
        let a = self.area.shift(p(-o.x, -o.y));
        cv.rows(part, |x, y, row| {
            let inside = (y as f32) >= a.y && (y as f32) < a.bottom();
            for (i, q) in row.iter_mut().enumerate() {
                let x = (x + i) as f32;
                let clear = inside && x >= a.x && x < a.right();
                *q = if clear { CLEAR } else { DARK };
            }
        });
        cv.draw(part, |cv| {
            if self.whole() {
                let w = (4.0 * k).round();
                return cv.frame(self.area.grow(-w / 2.0), w, RED, 1.0);
            }
            let w = (2.0 * k).round();
            cv.frame(self.area.grow(w / 2.0), w, RED, 1.0);
            for (q, _) in self.grips() {
                cv.dot(q, 6.25 * k, INK, 1.0);
                cv.dot(q, 4.75 * k, 0xffffff, 1.0);
            }
        });
    }
}
