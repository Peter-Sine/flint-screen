//! Drawing the frozen screen and the annotations on it.

use crate::canvas::*;
use crate::geom::*;
use crate::model::*;

/// Blocks used to hide what is under a pixelated area, in unscaled pixels.
const BLOCK: f32 = 10.0;

/// Copy the frozen screen within `area`: as it was inside `clear`, dimmed elsewhere.
pub fn backdrop(cv: &mut Canvas, frame: &Frame, area: R, clear: R, dim: u32) {
    let (ox, oy) = (
        (cv.origin.x - frame.origin.x) as usize,
        (cv.origin.y - frame.origin.y) as usize,
    );
    let c = clear.shift(p(-cv.origin.x, -cv.origin.y)).outward();
    let (cx0, cx1) = (c.x.max(0.0) as usize, c.right().max(0.0) as usize);
    let (cy0, cy1) = (c.y.max(0.0) as usize, c.bottom().max(0.0) as usize);
    cv.rows(area, |x, y, row| {
        let src = &frame.px[(y + oy) * frame.w + x + ox..][..row.len()];
        let (a, b) = if (cy0..cy1).contains(&y) {
            let a = cx0.saturating_sub(x).min(row.len());
            (a, cx1.saturating_sub(x).clamp(a, row.len()))
        } else {
            (0, 0)
        };
        shade(&mut row[..a], &src[..a], dim);
        row[a..b].copy_from_slice(&src[a..b]);
        shade(&mut row[b..], &src[b..], dim);
    });
}

/// Mix towards the dark ink; `keep` of 256 is the untouched screen.
fn shade(out: &mut [u32], src: &[u32], keep: u32) {
    let (r0, g0, b0) = (
        0x06 * (256 - keep),
        0x20 * (256 - keep),
        0x1f * (256 - keep),
    );
    let add_rb = (r0 << 16) | b0;
    for (o, s) in out.iter_mut().zip(src) {
        // Two channels at a time; each sum stays below 2^16
        let rb = (((s & 0xff00ff) as u64 * keep as u64 + add_rb as u64) >> 8) as u32 & 0xff00ff;
        let g = (((s >> 8) & 0xff) * keep + g0) & 0xff00;
        *o = 0xff000000 | rb | g;
    }
}

pub fn objects(cv: &mut Canvas, frame: &Frame, doc: &Doc, skip: Option<usize>, k: f32) {
    for (i, (o, step)) in doc.objs.iter().zip(doc.numbers()).enumerate() {
        if Some(i) != skip && cv.shows(o.painted(k)) {
            object(cv, frame, o, step, k);
        }
    }
}

/// Black or white, whichever reads on `c`.
pub fn on(c: u32) -> u32 {
    if c == YELLOW { INK } else { 0xffffff }
}

pub fn object(cv: &mut Canvas, frame: &Frame, o: &Obj, step: u32, k: f32) {
    let (st, c, w) = (o.style, o.style.color, o.px(k));
    let area = o.painted(k);
    match (&o.geo, o.tool) {
        (Geo::Path(n), _) => {
            let parts = arrow(n, &st, k);
            cv.group(area, st.opacity, |cv| {
                for (dy, c, a) in shadowed(c, k) {
                    for part in &parts {
                        let mv = |q: &[P]| q.iter().map(|q| *q + p(0.0, dy)).collect::<Vec<_>>();
                        match part {
                            Part::Fill(q) => cv.fill_poly(&mv(q), c, a),
                            Part::Dot(q, r0) => cv.dot(*q + p(0.0, dy), *r0, c, a),
                            Part::Stroke(q, lw, line) => {
                                cv.stroke(&mv(q), false, *lw, *line, true, k, c, a)
                            }
                        }
                    }
                }
            });
        }
        (Geo::Box(a, b), Tool::Shape) => {
            let b = R::span(*a, *b);
            let w = (w * 0.62).max(1.5 * k);
            let pts = outline(st.kind, b);
            let round = matches!(st.kind, ROUNDED | ELLIPSE);
            let line = if st.fill == FILLED { SOLID } else { st.line };
            cv.group(area, st.opacity, |cv| {
                for (dy, c, a) in shadowed(c, k) {
                    // A tinted shape has no shadow: it would show through
                    if st.fill == TINT && dy > 0.0 {
                        continue;
                    }
                    let q: Vec<P> = pts.iter().map(|q| *q + p(0.0, dy)).collect();
                    match st.fill {
                        TINT => cv.fill_poly(&q, c, 0.2),
                        FILLED => cv.fill_poly(&q, c, a),
                        _ => {}
                    }
                    cv.stroke(&q, true, w, line, round, k, c, a);
                }
            });
        }
        (Geo::Box(a, b), Tool::Highlight) => highlight(cv, R::span(*a, *b), c, st.opacity),
        (Geo::Box(a, b), _) => pixelate(cv, frame, R::span(*a, *b), k),
        (Geo::At(q) | Geo::Numbered(q, _), _) => cv.group(area, st.opacity, |cv| {
            let rad = o.radius(k);
            for (dy, c, a) in shadowed(c, k) {
                cv.dot(*q + p(0.0, dy), rad, c, a);
            }
            cv.circle(*q, rad, 2.0 * k, 0xffffff, 1.0);
            let s = step.to_string();
            cv.label(&s, *q, step_font(&s, rad), true, Align::Center, on(c));
        }),
        (Geo::Text(q, s, _), _) => cv.group(area, st.opacity, |cv| words(cv, s, *q, o, k)),
    }
}

/// Three digits only fit when they are smaller.
pub fn step_font(number: &str, radius: f32) -> f32 {
    (radius * if number.len() > 2 { 0.9 } else { 1.15 }).round()
}

/// The passes that draw a soft shadow and then the thing itself: offset, color, strength.
fn shadowed(c: u32, k: f32) -> [(f32, u32, f32); 4] {
    [
        (3.0 * k, 0, 0.06),
        (2.0 * k, 0, 0.09),
        (1.0 * k, 0, 0.12),
        (0.0, c, 1.0),
    ]
}

/// The box behind text and the letters on it: white on the color, or the color on a light box.
pub fn text_colors(o: &Obj) -> (u32, u32) {
    match (o.style.fill, o.style.color) {
        (FILLED, c) => (c, on(c)),
        (_, YELLOW) => (PALE_YELLOW, INK),
        (_, c) => (0xffffff, c),
    }
}
const PALE_YELLOW: u32 = 0xfff3b0;

/// Text on a box or with a halo, so it reads on any background.
pub fn words(cv: &Canvas, s: &str, at: P, o: &Obj, k: f32) {
    let c = o.style.color;
    if o.style.fill != 0 {
        let (b, (back, ink)) = (o.bounds(k), text_colors(o));
        let round = (o.font(k) * 0.22).round();
        // A white box would vanish on a white page
        for (dy, c, a) in shadowed(back, k) {
            cv.round(b.shift(p(0.0, dy)), round, c, a);
        }
        cv.text(s, at, o.font(k), true, Align::Left, ink, 1.0);
        return;
    }
    let halo = if c == YELLOW { INK } else { 0xffffff };
    for i in 0..16 {
        let a = i as f32 * std::f32::consts::TAU / 16.0;
        let q = at + p(a.cos(), a.sin()) * (2.2 * k);
        cv.text(s, q, o.font(k), true, Align::Left, halo, 1.0);
    }
    cv.text(s, at, o.font(k), true, Align::Left, o.style.color, 1.0);
}

fn highlight(cv: &mut Canvas, b: R, c: u32, a: f32) {
    // Multiply, like a marker: per channel, dst * (1 - a + a * color)
    let m = [0, 8, 16].map(|s| {
        let ch = ((c >> s) & 255) as f32 / 255.0;
        ((1.0 - a + a * ch) * 256.0) as u32
    });
    cv.rows(b, |_, _, row| {
        for q in row {
            let f = |i: usize| ((((*q >> (i * 8)) & 255) * m[i]) >> 8) << (i * 8);
            *q = 0xff000000 | f(0) | f(1) | f(2);
        }
    });
}

/// Replace the area with averaged blocks of the frozen screen.
fn pixelate(cv: &mut Canvas, frame: &Frame, b: R, k: f32) {
    let b = b.outward().meet(frame.rect());
    if b.is_empty() {
        return;
    }
    let n = (BLOCK * k).round().max(2.0) as usize;
    let (fx, fy) = (
        (b.x - frame.origin.x) as usize,
        (b.y - frame.origin.y) as usize,
    );
    let (bw, bh) = (b.w as usize, b.h as usize);
    let (cols, rows) = (bw.div_ceil(n), bh.div_ceil(n));
    let mut cells = Vec::with_capacity(cols * rows);
    for cy in 0..rows {
        for cx in 0..cols {
            let (mut sum, mut count) = ([0u32; 3], 0);
            for y in cy * n..((cy + 1) * n).min(bh) {
                let row = &frame.px[(fy + y) * frame.w + fx..][..bw];
                for q in &row[cx * n..((cx + 1) * n).min(bw)] {
                    for (i, s) in sum.iter_mut().enumerate() {
                        *s += (q >> (i * 8)) & 255;
                    }
                    count += 1;
                }
            }
            let f = |i: usize| (sum[i] / count) << (i * 8);
            cells.push(0xff000000 | f(0) | f(1) | f(2));
        }
    }
    let (dx, dy) = ((b.x - cv.origin.x) as i32, (b.y - cv.origin.y) as i32);
    cv.rows(b, |x, y, row| {
        let line = &cells[(y as i32 - dy) as usize / n * cols..][..cols];
        for (i, q) in row.iter_mut().enumerate() {
            *q = line[((x + i) as i32 - dx) as usize / n];
        }
    });
}

/// The finished image: the crop with its annotations and nothing else.
pub fn flatten(gfx: &std::rc::Rc<Gfx>, frame: &Frame, doc: &Doc, k: f32) -> Option<Canvas> {
    let mut cv = Canvas::new(gfx, doc.crop).ok()?;
    backdrop(&mut cv, frame, doc.crop, doc.crop, 256);
    let all = cv.rect();
    cv.draw(all, |cv| objects(cv, frame, doc, None, k));
    Some(cv)
}

/// What to repaint when the bright area moves from `a` to `b`: a strip for every edge that moved.
pub fn strips(a: R, b: R, m: f32) -> Vec<R> {
    if a == b {
        return vec![];
    }
    let u = a.union(b);
    let mut out = vec![];
    for (s, t) in [(a.x, b.x), (a.right(), b.right())] {
        if s != t {
            out.push(r(s.min(t), u.y, (s - t).abs(), u.h).grow(m));
        }
    }
    for (s, t) in [(a.y, b.y), (a.bottom(), b.bottom())] {
        if s != t {
            out.push(r(u.x, s.min(t), u.w, (s - t).abs()).grow(m));
        }
    }
    out
}
