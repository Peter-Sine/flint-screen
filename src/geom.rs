//! Points and rectangles, in physical screen pixels.

use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct P {
    pub x: f32,
    pub y: f32,
}

pub const fn p(x: f32, y: f32) -> P {
    P { x, y }
}

impl P {
    pub fn dist(self, o: P) -> f32 {
        (self.x - o.x).hypot(self.y - o.y)
    }
    pub fn len(self) -> f32 {
        self.x.hypot(self.y)
    }
    pub fn round(self) -> P {
        p(self.x.round(), self.y.round())
    }
    pub fn lerp(self, o: P, t: f32) -> P {
        self + (o - self) * t
    }
}
impl Add for P {
    type Output = P;
    fn add(self, o: P) -> P {
        p(self.x + o.x, self.y + o.y)
    }
}
impl Sub for P {
    type Output = P;
    fn sub(self, o: P) -> P {
        p(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f32> for P {
    type Output = P;
    fn mul(self, k: f32) -> P {
        p(self.x * k, self.y * k)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}

impl R {
    /// The rectangle spanned by two opposite corners, in any order.
    pub fn span(a: P, b: P) -> R {
        r(
            a.x.min(b.x),
            a.y.min(b.y),
            (a.x - b.x).abs(),
            (a.y - b.y).abs(),
        )
    }
    pub fn around(pts: &[P]) -> R {
        let (mut a, mut b) = (p(f32::MAX, f32::MAX), p(f32::MIN, f32::MIN));
        for q in pts {
            a = p(a.x.min(q.x), a.y.min(q.y));
            b = p(b.x.max(q.x), b.y.max(q.y));
        }
        if pts.is_empty() {
            R::default()
        } else {
            R::span(a, b)
        }
    }
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub fn center(self) -> P {
        p(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    /// Clockwise from the top left.
    pub fn corners(self) -> [P; 4] {
        [
            p(self.x, self.y),
            p(self.right(), self.y),
            p(self.right(), self.bottom()),
            p(self.x, self.bottom()),
        ]
    }
    pub fn grow(self, m: f32) -> R {
        r(self.x - m, self.y - m, self.w + m * 2.0, self.h + m * 2.0)
    }
    pub fn has(self, q: P) -> bool {
        q.x >= self.x && q.y >= self.y && q.x < self.right() && q.y < self.bottom()
    }
    pub fn is_empty(self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }
    pub fn union(self, o: R) -> R {
        if self.is_empty() {
            return o;
        }
        if o.is_empty() {
            return self;
        }
        R::span(
            p(self.x.min(o.x), self.y.min(o.y)),
            p(self.right().max(o.right()), self.bottom().max(o.bottom())),
        )
    }
    pub fn meet(self, o: R) -> R {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        r(
            x,
            y,
            (self.right().min(o.right()) - x).max(0.0),
            (self.bottom().min(o.bottom()) - y).max(0.0),
        )
    }
    pub fn touches(self, o: R) -> bool {
        !self.meet(o).is_empty()
    }
    pub fn shift(self, d: P) -> R {
        r(self.x + d.x, self.y + d.y, self.w, self.h)
    }
    /// Whole pixels, growing outward.
    pub fn outward(self) -> R {
        let (x, y) = (self.x.floor(), self.y.floor());
        r(x, y, self.right().ceil() - x, self.bottom().ceil() - y)
    }
}

/// Merge overlapping rectangles so nothing is drawn twice.
pub fn merge(rects: &mut Vec<R>) {
    let mut i = 0;
    while i < rects.len() {
        let mut j = i + 1;
        let mut grew = false;
        while j < rects.len() {
            if rects[i].touches(rects[j]) {
                rects[i] = rects[i].union(rects[j]);
                rects.swap_remove(j);
                grew = true;
            } else {
                j += 1;
            }
        }
        if !grew {
            i += 1;
        }
    }
}

pub fn dist_to_segment(q: P, a: P, b: P) -> f32 {
    let d = b - a;
    let l = d.x * d.x + d.y * d.y;
    let t = if l > 0.0 {
        (((q.x - a.x) * d.x + (q.y - a.y) * d.y) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    q.dist(a + d * t)
}

pub fn dist_to_line(q: P, line: &[P]) -> f32 {
    line.windows(2)
        .map(|s| dist_to_segment(q, s[0], s[1]))
        .fold(f32::MAX, f32::min)
}

pub fn in_polygon(q: P, poly: &[P]) -> bool {
    let mut inside = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}
