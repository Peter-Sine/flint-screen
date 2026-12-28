//! Annotations: what they are, their shape, hit testing and undo history. No drawing, no Windows.

use crate::geom::*;
use crate::spline::*;

pub const RED: u32 = 0xe5322d;
pub const YELLOW: u32 = 0xffd60a;
pub const INK: u32 = 0x14211f;
pub const COLORS: [u32; 5] = [RED, YELLOW, 0x16924c, 0x1769e0, INK];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Arrow,
    Curve,
    Shape,
    Highlight,
    Text,
    Step,
    Pixelate,
    Crop,
}
use Tool::*;

pub const TOOLS: [Tool; 9] = [
    Select, Arrow, Curve, Shape, Highlight, Text, Step, Pixelate, Crop,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prop {
    Kind,
    Line,
    Fill,
    Width,
    Opacity,
    Color,
}

impl Tool {
    /// Its name in files. Never changes; people see `Texts::tool`.
    pub fn id(self) -> &'static str {
        [
            "Select",
            "Arrow",
            "Curve",
            "Shape",
            "Highlight",
            "Text",
            "Step",
            "Pixelate",
            "Crop",
        ][self as usize]
    }
    pub fn key(self) -> char {
        ['V', 'A', 'S', 'R', 'H', 'T', 'N', 'B', 'C'][self as usize]
    }
    pub fn has(self, prop: Prop) -> bool {
        use Prop::*;
        match self {
            Arrow | Curve => prop != Fill,
            Shape => true,
            Highlight => matches!(prop, Opacity | Color),
            Text => matches!(prop, Fill | Width | Opacity | Color),
            Step => matches!(prop, Width | Opacity | Color),
            // See-through pixels would defeat the point of hiding them
            Pixelate | Crop | Select => false,
        }
    }
    /// What a width means for this tool, in pixels at scale 1: the size of letters, how wide a
    /// step is, or the width of a line.
    pub fn size(self, width: f32) -> f32 {
        match self {
            Text => 13.0 + width * 1.7,
            Step => 20.0 + width * 2.0,
            _ => width,
        }
    }
    /// How many there are to choose from.
    pub fn fills(self) -> usize {
        match self {
            // Behind text: only a thin halo, a light box, or a box in the color
            Shape | Text => FILLS,
            _ => 0,
        }
    }
    pub fn kinds(self) -> usize {
        match self {
            Arrow | Curve => ARROWS,
            Shape => SHAPES,
            _ => 0,
        }
    }
}

// Kinds of arrows and curves
pub const ARROWS: usize = 6;
pub const TAPER: usize = 0;
pub const OPEN: usize = 2;
pub const DOUBLE: usize = 3;
pub const DOT: usize = 4;
pub const PLAIN: usize = 5;
// Kinds of shapes
pub const SHAPES: usize = 5;
pub const ROUNDED: usize = 1;
pub const ELLIPSE: usize = 2;
pub const DIAMOND: usize = 3;
pub const TRIANGLE: usize = 4;

pub const LINES: usize = 3;
pub const SOLID: usize = 0;
pub const DASHED: usize = 1;
pub const DOTTED: usize = 2;
pub const FILLS: usize = 3;
pub const TINT: usize = 1;
pub const FILLED: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub kind: usize,
    pub line: usize,
    pub fill: usize,
    pub width: f32,
    pub opacity: f32,
    pub color: u32,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            kind: 0,
            line: SOLID,
            fill: 0,
            width: 7.0,
            opacity: 1.0,
            color: RED,
        }
    }
}

impl Style {
    /// Whether `tool` can have this style; files may contain anything.
    pub fn fits(&self, tool: Tool) -> bool {
        self.kind < tool.kinds().max(1)
            && self.line < LINES
            && self.fill < tool.fills().max(1)
            && COLORS.contains(&self.color)
    }
}

/// Every tool remembers its own style.
#[derive(Clone, Debug, PartialEq)]
pub struct Styles([Style; 9]);

impl Default for Styles {
    fn default() -> Self {
        let mut s = [Style::default(); 9];
        s[Highlight as usize].color = YELLOW;
        s[Highlight as usize].opacity = 0.75;
        Styles(s)
    }
}
impl Styles {
    pub fn get(&self, t: Tool) -> &Style {
        &self.0[t as usize]
    }
    pub fn get_mut(&mut self, t: Tool) -> &mut Style {
        &mut self.0[t as usize]
    }
}

/// The largest number that can be given to a step.
pub const MOST: u32 = 999;

#[derive(Clone, Debug, PartialEq)]
pub enum Geo {
    Path(Vec<P>),
    /// May have negative sizes while it is being dragged out.
    Box(P, P),
    At(P),
    /// A step that doesn't just go on counting but has a number of its own.
    Numbered(P, u32),
    /// Top left, words, and their measured size.
    Text(P, String, P),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Obj {
    pub tool: Tool,
    pub style: Style,
    pub geo: Geo,
}

impl Obj {
    /// Stroke width in pixels at display scale `k`.
    pub fn px(&self, k: f32) -> f32 {
        self.style.width * k
    }
    pub fn font(&self, k: f32) -> f32 {
        (Text.size(self.style.width) * k).round()
    }
    pub fn radius(&self, k: f32) -> f32 {
        Step.size(self.style.width) / 2.0 * k
    }
    /// The bare extent, without stroke width.
    pub fn bounds(&self, k: f32) -> R {
        match &self.geo {
            Geo::Path(n) => R::around(&spline(n)),
            Geo::Box(a, b) => R::span(*a, *b),
            Geo::At(q) | Geo::Numbered(q, _) => r(q.x, q.y, 0.0, 0.0).grow(self.radius(k)),
            Geo::Text(q, _, size) => {
                let b = r(q.x, q.y, size.x, size.y);
                if self.style.fill == 0 {
                    return b;
                }
                let m = self.font(k);
                let (x, y) = ((m * 0.32).round(), (m * 0.1).round());
                r(b.x - x, b.y - y, b.w + x * 2.0, b.h + y * 2.0)
            }
        }
    }
    /// Everything the annotation can paint, shadow included.
    pub fn painted(&self, k: f32) -> R {
        let m = match self.tool {
            Arrow | Curve => self.px(k) * 2.0 + 14.0 * k,
            Pixelate | Highlight => 1.0,
            _ => self.px(k) + 6.0 * k,
        };
        self.bounds(k).grow(m)
    }
    /// Covers an area, so people often draw or label on top of it.
    pub fn is_area(&self) -> bool {
        matches!(self.tool, Highlight | Pixelate) || self.tool == Shape && self.style.fill != 0
    }
    pub fn hit(&self, q: P, k: f32) -> bool {
        match &self.geo {
            Geo::Path(n) => dist_to_line(q, &spline(n)) < self.px(k) / 2.0 + 7.0 * k,
            Geo::Box(a, b) if self.tool == Shape => {
                let mut o = outline(self.style.kind, R::span(*a, *b));
                let inside = self.style.fill != 0 && in_polygon(q, &o);
                o.push(o[0]);
                inside || dist_to_line(q, &o) < self.px(k) / 2.0 + 6.0 * k
            }
            _ => self.bounds(k).grow(6.0 * k).has(q),
        }
    }
    pub fn shift(&mut self, d: P) {
        match &mut self.geo {
            Geo::Path(n) => n.iter_mut().for_each(|q| *q = *q + d),
            Geo::Box(a, b) => {
                *a = *a + d;
                *b = *b + d;
            }
            Geo::At(q) | Geo::Numbered(q, _) | Geo::Text(q, ..) => *q = *q + d,
        }
    }
    /// Main handles and, for paths, the small ones between them.
    pub fn handles(&self) -> (Vec<P>, Vec<P>) {
        match &self.geo {
            Geo::Path(n) => (n.clone(), midpoints(n)),
            Geo::Box(a, b) => (R::span(*a, *b).corners().to_vec(), vec![]),
            _ => (vec![], vec![]),
        }
    }
}

pub fn round_radius(b: R) -> f32 {
    b.w.min(b.h) * 0.22
}

/// A shape's outline as a polygon.
pub fn outline(kind: usize, b: R) -> Vec<P> {
    let c = b.center();
    let arc = |o: P, rx: f32, ry: f32, from: f32, to: f32, n: usize| {
        (0..=n).map(move |i| {
            let a = (from + (to - from) * i as f32 / n as f32).to_radians();
            p(o.x + a.cos() * rx, o.y + a.sin() * ry)
        })
    };
    match kind {
        ROUNDED => {
            let q = round_radius(b);
            let i = b.grow(-q).corners();
            (0..4)
                .flat_map(|n| {
                    let from = 180.0 + 90.0 * n as f32;
                    arc(i[n], q, q, from, from + 90.0, 6)
                })
                .collect()
        }
        ELLIPSE => arc(c, b.w / 2.0, b.h / 2.0, 0.0, 352.5, 47).collect(),
        DIAMOND => vec![
            p(c.x, b.y),
            p(b.right(), c.y),
            p(c.x, b.bottom()),
            p(b.x, c.y),
        ],
        TRIANGLE => vec![p(c.x, b.y), p(b.right(), b.bottom()), p(b.x, b.bottom())],
        _ => b.corners().to_vec(),
    }
}

/// What an arrow is made of, ready to draw in one color.
#[derive(Debug)]
pub enum Part {
    Fill(Vec<P>),
    Dot(P, f32),
    Stroke(Vec<P>, f32, usize),
}

pub fn arrow(nodes: &[P], st: &Style, k: f32) -> Vec<Part> {
    let s = spline(nodes);
    let cum = lengths(&s);
    let len = *cum.last().unwrap_or(&0.0);
    let mut out = vec![];
    if len < 3.0 {
        return out;
    }
    let w = st.width * k;
    let lw = (w * 0.62).max(1.5 * k);
    let filled = st.kind != OPEN && st.kind != PLAIN;
    let head = if filled {
        (len * if st.kind == DOUBLE { 0.42 } else { 0.6 }).min(9.0 * k + w * 2.9)
    } else {
        0.0
    };
    let (from, to) = (
        if st.kind == DOUBLE { head * 0.8 } else { 0.0 },
        len - head * 0.8,
    );
    let point = |d: f32| at(&s, &cum, d);
    let cut = |a: f32, b: f32| {
        let mut o = vec![(point(a), a)];
        o.extend(
            s.iter()
                .zip(&cum)
                .filter(|(_, d)| **d > a + 0.01 && **d < b - 0.01)
                .map(|(q, d)| (*q, *d)),
        );
        o.push((point(b), b));
        o
    };
    if st.kind == TAPER {
        let half = |d: f32| w * (0.2 + 0.32 * d / len);
        let piece = |a: f32, b: f32| {
            let q = cut(a, b);
            let (mut l, mut m) = (vec![], vec![]);
            for i in 0..q.len() {
                let t = q[(i + 1).min(q.len() - 1)].0 - q[i.saturating_sub(1)].0;
                let n = p(-t.y, t.x) * (half(q[i].1) / t.len().max(0.001));
                l.push(q[i].0 + n);
                m.push(q[i].0 - n);
            }
            m.reverse();
            l.extend(m);
            Part::Fill(l)
        };
        match st.line {
            DASHED => {
                let mut d = 0.0;
                while d < to {
                    out.push(piece(d, to.min(d + w * 1.5 + 3.0 * k)));
                    d += w * 2.4 + 6.0 * k;
                }
            }
            DOTTED => {
                let mut d = half(0.0);
                while d < to {
                    out.push(Part::Dot(point(d), half(d) * 1.1));
                    d += half(d) * 3.4 + 2.0 * k;
                }
            }
            _ => out.push(piece(0.0, to)),
        }
    } else {
        let body = cut(from, to).into_iter().map(|q| q.0).collect();
        out.push(Part::Stroke(body, lw, st.line));
    }
    let barb = |tip: P, back: P| {
        let d = tip - back;
        let u = d * (1.0 / d.len().max(0.001));
        let b = tip - u * head;
        let n = p(u.y, -u.x) * (head * 0.5);
        Part::Fill(vec![tip, b + n, b + u * (head * 0.2), b - n])
    };
    let tip = s[s.len() - 1];
    if filled {
        out.push(barb(tip, point(len - head)));
    }
    if st.kind == DOUBLE {
        out.push(barb(s[0], point(head)));
    }
    if st.kind == DOT {
        out.push(Part::Dot(s[0], lw * 1.3 + 2.0 * k));
    }
    if st.kind == OPEN {
        let h = (len * 0.5).min(8.0 * k + w * 1.9);
        let d = tip - point(len - h);
        let a = d.y.atan2(d.x);
        let wing = |o: f32| tip - p((a + o).cos(), (a + o).sin()) * h;
        out.push(Part::Stroke(vec![wing(-0.55), tip, wing(0.55)], lw, SOLID));
    }
    out
}

/// The crop and the annotations on one frozen screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    pub crop: R,
    pub objs: Vec<Obj>,
}

impl Doc {
    pub fn moved(&self, d: P) -> Doc {
        let mut out = self.clone();
        out.crop = out.crop.shift(d);
        out.objs.iter_mut().for_each(|o| o.shift(d));
        out
    }
    /// The number on every step; everything else has the highest so far. A step is one more than
    /// the highest before it unless it has a number of its own, so a number that is there twice
    /// changes nothing for the steps after it.
    pub fn numbers(&self) -> impl Iterator<Item = u32> {
        self.objs.iter().scan(0, |top: &mut u32, o| {
            let n = match o.geo {
                Geo::Numbered(_, own) => own,
                _ => *top + u32::from(o.tool == Step),
            };
            *top = n.max(*top);
            Some(n)
        })
    }
    /// Take one away. If the steps after it counted on from its number, the next one gets that.
    pub fn remove(&mut self, i: usize) {
        let before = self.numbers().take(i).max().unwrap_or(0);
        if let Geo::Numbered(_, n) = self.objs.remove(i).geo
            && n > before
            && let Some(o) = self.objs[i..].iter_mut().find(|o| o.tool == Step)
            && let Geo::At(q) = o.geo
        {
            o.geo = Geo::Numbered(q, n);
        }
    }
}

/// Undo history of whole documents; they are small.
pub struct History {
    steps: Vec<Doc>,
    at: usize,
}

impl History {
    pub fn new(doc: &Doc) -> Self {
        History {
            steps: vec![doc.clone()],
            at: 0,
        }
    }
    /// Record the document if it changed. `merge` replaces the last step instead of adding one.
    pub fn commit(&mut self, doc: &Doc, merge: bool) -> bool {
        if *doc == self.steps[self.at] {
            return false;
        }
        self.steps.truncate(self.at + 1);
        if merge && self.at > 0 {
            self.steps.pop();
        }
        self.steps.push(doc.clone());
        self.at = self.steps.len() - 1;
        true
    }
    pub fn current(&self) -> &Doc {
        &self.steps[self.at]
    }
    pub fn can(&self, back: bool) -> bool {
        if back {
            self.at > 0
        } else {
            self.at + 1 < self.steps.len()
        }
    }
    pub fn go(&mut self, back: bool) -> Option<Doc> {
        if !self.can(back) {
            return None;
        }
        self.at = if back { self.at - 1 } else { self.at + 1 };
        Some(self.steps[self.at].clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(kind: usize, fill: usize) -> Obj {
        Obj {
            tool: Shape,
            style: Style {
                kind,
                fill,
                ..Style::default()
            },
            geo: Geo::Box(p(0.0, 0.0), p(200.0, 100.0)),
        }
    }

    #[test]
    fn outlined_shapes_are_hit_on_the_line_only() {
        for kind in 0..5 {
            assert!(!shape(kind, 0).hit(p(100.0, 55.0), 1.0), "kind {kind}");
            assert!(shape(kind, FILLED).hit(p(100.0, 55.0), 1.0), "kind {kind}");
            assert!(shape(kind, 0).hit(outline(kind, r(0.0, 0.0, 200.0, 100.0))[0], 1.0));
        }
    }

    #[test]
    fn outlines_stay_in_their_box() {
        for kind in 0..5 {
            let b = R::around(&outline(kind, r(10.0, 20.0, 200.0, 100.0)));
            assert!((b.x - 10.0).abs() < 1.0 && (b.right() - 210.0).abs() < 1.0);
            assert!((b.y - 20.0).abs() < 1.0 && (b.bottom() - 120.0).abs() < 1.0);
        }
    }

    #[test]
    fn every_arrow_stays_inside_what_it_says_it_paints() {
        for kind in 0..6 {
            for line in 0..3 {
                for width in [2.0, 7.0, 24.0] {
                    let o = Obj {
                        tool: Arrow,
                        style: Style {
                            kind,
                            line,
                            width,
                            ..Style::default()
                        },
                        geo: Geo::Path(vec![p(0.0, 0.0), p(80.0, 60.0), p(200.0, 40.0)]),
                    };
                    let area = o.painted(1.0);
                    let Geo::Path(n) = &o.geo else { unreachable!() };
                    let parts = arrow(n, &o.style, 1.0);
                    assert!(!parts.is_empty());
                    for part in parts {
                        let b = match part {
                            Part::Fill(q) => R::around(&q),
                            Part::Dot(q, r0) => r(q.x, q.y, 0.0, 0.0).grow(r0),
                            Part::Stroke(q, w, _) => R::around(&q).grow(w / 2.0),
                        };
                        assert_eq!(b.union(area), area, "kind {kind} line {line} width {width}");
                    }
                }
            }
        }
    }

    #[test]
    fn history_undoes_redoes_and_merges() {
        let mut d = Doc {
            crop: r(0.0, 0.0, 10.0, 10.0),
            objs: vec![],
        };
        let mut h = History::new(&d);
        assert!(!h.commit(&d, false));
        d.objs.push(shape(0, 0));
        assert!(h.commit(&d, false));
        d.objs[0].style.width = 9.0;
        assert!(h.commit(&d, true));
        assert_eq!(h.go(true).unwrap().objs.len(), 0);
        assert_eq!(h.go(false).unwrap().objs[0].style.width, 9.0);
        assert!(h.go(false).is_none());
    }
}
