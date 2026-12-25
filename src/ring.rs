//! The radial menu. Hold the right button, move, release; or right-click and then click.

use crate::canvas::*;
use crate::editor::*;
use crate::geom::*;
use crate::icons::{self, Icon};
use crate::model::*;

/// Radii of the hub, the inner ring and the outer ring; degrees per outer option.
const R0: f32 = 30.0;
const R1: f32 = 104.0;
const R2: f32 = 158.0;
const FAN: f32 = 26.0;

/// Icon and label centre of each wedge, clockwise from the top, chosen so every label stays
/// inside its wedge.
const SPOT: [(P, P); 8] = [
    (p(0.0, -77.0), p(0.0, -54.0)),
    (p(51.0, -61.0), p(50.0, -40.0)),
    (p(68.0, -11.0), p(69.0, 12.0)),
    (p(45.0, 34.0), p(53.0, 54.0)),
    (p(0.0, 56.0), p(0.0, 80.0)),
    (p(-45.0, 34.0), p(-53.0, 54.0)),
    (p(-68.0, -11.0), p(-69.0, 12.0)),
    (p(-51.0, -61.0), p(-50.0, -40.0)),
];

/// Whether a label of this size, centred on `at`, stays inside wedge `i`.
fn inside(i: usize, at: P, size: P) -> bool {
    // Letters are lower than their line
    let (x, y) = (size.x / 2.0, size.y / 2.0 - 4.0);
    let (sin, cos) = (i as f32 * 45.0).to_radians().sin_cos();
    [p(-x, -y), p(x, -y), p(x, y), p(-x, y)]
        .into_iter()
        .all(|q| {
            // Turned so that the wedge points up
            let q = at + q;
            let q = p(q.x * cos + q.y * sin, q.y * cos - q.x * sin);
            let half = 22.5f32.to_radians().tan();
            q.x.abs() <= -q.y * half && (R0..=R1).contains(&q.len())
        })
}
#[derive(Clone, Copy, Debug)]
pub enum Act {
    Pick(Tool, Option<usize>),
    Set(Prop, f32),
    Delete,
    Duplicate,
}

#[derive(Clone, Copy)]
enum Look {
    Icon(Icon),
    Name,
    Stroke(f32),
    /// A letter or badge this large.
    Letter(f32),
    Dot(f32),
    Color(u32),
}

struct Opt {
    name: &'static str,
    look: Look,
    on: bool,
    act: Act,
}

struct Wedge {
    name: &'static str,
    icon: Icon,
    off: bool,
    act: Option<Act>,
    opts: Vec<Opt>,
}

pub struct Ring {
    start: P,
    center: P,
    /// Pointer offset from the start.
    v: P,
    wedges: Vec<Wedge>,
    pub main: Option<usize>,
    pub opt: Option<usize>,
    pub sticky: bool,
}

impl Ring {
    pub fn bounds(&self, k: f32) -> R {
        r(self.center.x, self.center.y, 0.0, 0.0).grow((R2 + 18.0) * k)
    }
    /// Everything that changes how it looks.
    pub fn state(&self) -> impl std::fmt::Debug {
        (self.center, self.v.round(), self.main, self.opt)
    }
}

impl Editor {
    pub fn kind_icon(t: Tool, kind: usize) -> Icon {
        if t == Tool::Shape {
            icons::SHAPES[kind]
        } else {
            icons::ARROWS[kind]
        }
    }

    fn tool_wedges(&self) -> Vec<Wedge> {
        use Tool::*;
        [Arrow, Curve, Shape, Highlight, Crop, Pixelate, Text, Step]
            .into_iter()
            .map(|t| {
                let now = self.styles.get(t).kind;
                Wedge {
                    name: self.tx.tool(t),
                    icon: match t {
                        Arrow | Shape => Self::kind_icon(t, now),
                        _ => icons::tool(t),
                    },
                    off: false,
                    act: Some(Act::Pick(t, None)),
                    opts: (self.tx.kinds(t).iter().enumerate())
                        .map(|(i, name)| Opt {
                            name,
                            look: Look::Icon(Self::kind_icon(t, i)),
                            on: now == i,
                            act: Act::Pick(t, Some(i)),
                        })
                        .collect(),
                }
            })
            .collect()
    }

    fn style_wedges(&self) -> Vec<Wedge> {
        let (kind, tx) = (self.kind(), self.tx);
        let wedge = |name, icon, prop: Prop, list: Vec<(&'static str, Look, f32)>| Wedge {
            name,
            icon,
            off: !kind.has(prop),
            act: None,
            opts: list
                .into_iter()
                .map(|(name, look, v)| Opt {
                    name,
                    look,
                    on: (self.get(prop) - v).abs() < 0.01,
                    act: Act::Set(prop, v),
                })
                .collect(),
        };
        let icons_of = |names: &[&'static str], icon: &dyn Fn(usize) -> Icon| {
            (names.iter().enumerate())
                .map(|(i, n)| (*n, Look::Icon(icon(i)), i as f32))
                .collect::<Vec<_>>()
        };
        let act = |name, icon, a| Wedge {
            name,
            icon,
            off: false,
            act: Some(a),
            opts: vec![],
        };
        let names = match kind {
            Tool::Text | Tool::Step => tx.sizes,
            _ => tx.widths,
        };
        vec![
            wedge(
                tx.kind,
                icons::TYPE,
                Prop::Kind,
                icons_of(tx.kinds(kind), &|i| Self::kind_icon(kind, i)),
            ),
            wedge(
                tx.line,
                icons::LINE_ICONS[1],
                Prop::Line,
                icons_of(&tx.lines, &|i| icons::LINE_ICONS[i]),
            ),
            wedge(
                tx.opacity,
                icons::OPACITY,
                Prop::Opacity,
                [("100%", 1.0), ("75%", 0.75), ("50%", 0.5), ("25%", 0.25)]
                    .map(|(n, v)| (n, Look::Name, v))
                    .to_vec(),
            ),
            wedge(
                tx.width_of(kind),
                match kind {
                    Tool::Text => icons::LETTERS,
                    Tool::Step => icons::DOTS,
                    _ => icons::WIDTH,
                },
                Prop::Width,
                (names.into_iter().zip([3.0, 5.0, 7.0, 11.0, 18.0]))
                    .map(|(n, v)| {
                        let look = match kind {
                            Tool::Text => Look::Letter(8.0 + v),
                            Tool::Step => Look::Dot(4.0 + v * 0.45),
                            _ => Look::Stroke(v),
                        };
                        (n, look, v)
                    })
                    .collect(),
            ),
            act(tx.delete, icons::DELETE, Act::Delete),
            act(tx.duplicate, icons::DUPLICATE, Act::Duplicate),
            wedge(
                tx.color,
                icons::COLOR,
                Prop::Color,
                (tx.colors.into_iter().zip(COLORS).enumerate())
                    .map(|(i, (n, c))| (n, Look::Color(c), i as f32))
                    .collect(),
            ),
            wedge(
                tx.fill,
                icons::FILL_ICONS[1],
                Prop::Fill,
                icons_of(tx.fills(kind), &|i| icons::FILL_ICONS[i]),
            ),
        ]
    }

    /// Tools on an empty spot, or styles when an annotation is under the pointer.
    pub fn open_ring(&mut self, q: P, tools: bool, sticky: bool) {
        self.before_ring();
        if !tools {
            let still = (self.sel).filter(|&i| self.doc.objs[i].hit(q, self.k));
            self.sel = still.or_else(|| self.top(q));
            self.picked = self.sel;
        }
        let m = (R2 + 6.0) * self.k;
        let fit = |v: f32, a: f32, size: f32| {
            if size < m * 2.0 {
                a + size / 2.0
            } else {
                v.clamp(a + m, a + size - m)
            }
        };
        let s = self.screen;
        self.ring = Some(Ring {
            start: q,
            center: p(fit(q.x, s.x, s.w), fit(q.y, s.y, s.h)),
            v: P::default(),
            wedges: if !tools && self.sel.is_some() {
                self.style_wedges()
            } else {
                self.tool_wedges()
            },
            main: None,
            opt: None,
            sticky,
        });
        self.cursor = Cursor::Hidden;
    }

    pub fn close_ring(&mut self) {
        self.ring = None;
        self.after_ring();
    }

    pub fn move_ring(&mut self, q: P) {
        let k = self.k;
        let Some(g) = &mut self.ring else { return };
        g.v = q - g.start;
        let d = g.v.len() / k;
        if d < R0 {
            g.main = None;
            g.opt = None;
            return;
        }
        let a = g.v.y.atan2(g.v.x).to_degrees() + 90.0;
        let slot = |w: &Wedge, i: usize| {
            let n = w.opts.len();
            if n == 0 || w.off {
                return None;
            }
            let off = (a - i as f32 * 45.0 + 540.0).rem_euclid(360.0) - 180.0;
            let s = off / FAN + (n as f32 - 1.0) / 2.0;
            (s >= -0.9 && s <= n as f32 - 0.1).then(|| (s.round().max(0.0) as usize).min(n - 1))
        };
        // Outside the inner ring the wedge stays open while the pointer is on its options
        let kept = g
            .main
            .filter(|&i| d >= R1 && slot(&g.wedges[i], i).is_some());
        let sector = ((a / 45.0).round() as i32).rem_euclid(8) as usize;
        g.main = Some(kept.unwrap_or(sector)).filter(|&i| !g.wedges[i].off);
        g.opt = g
            .main
            .filter(|_| d >= R1)
            .and_then(|i| slot(&g.wedges[i], i));
    }

    /// Run what is pointed at. False if that is nothing.
    pub fn choose_ring(&mut self) -> bool {
        let Some(g) = &self.ring else { return false };
        let Some(w) = g.main.map(|i| &g.wedges[i]) else {
            return false;
        };
        let Some(act) = g.opt.map(|i| w.opts[i].act).or(w.act) else {
            return false;
        };
        self.close_ring();
        match act {
            Act::Pick(t, kind) => {
                self.pick(t);
                if let Some(i) = kind {
                    self.apply(Prop::Kind, i as f32);
                }
            }
            Act::Set(prop, v) => self.apply(prop, v),
            Act::Delete => self.remove(),
            Act::Duplicate => self.duplicate(),
        }
        true
    }
    /// Let go of the button or key that opened it: choose, or stay open for a click.
    pub fn release_ring(&mut self) {
        if !self.choose_ring()
            && let Some(g) = &mut self.ring
        {
            g.sticky = true;
        }
    }

    /// Font size, icon and label centre for this wedge. Long words are a little smaller.
    fn wedge_label(&self, i: usize, name: &str) -> (f32, P, P) {
        let k = self.k;
        let (icon, label) = SPOT[i];
        let mut spots = vec![(icon, label)];
        if i == 0 {
            // The label at the top is at the narrow end. Outside, as at the bottom, is more room.
            spots.push((SPOT[4].0 * -1.0, SPOT[4].1 * -1.0));
        }
        for font in [13.0, 12.5, 12.0] {
            let size = self.gfx.measure(name, font * k, false) * (1.0 / k);
            if let Some(q) = spots.iter().find(|q| inside(i, q.1, size)) {
                return (font, q.0, q.1);
            }
        }
        (11.0, icon, label)
    }

    /// How a name fits in the middle: broken if that helps, then smaller.
    fn hub(&self, name: &str) -> (String, f32) {
        let k = self.k;
        let share = |s: &str| 52.0 * k / self.gfx.measure(s, 13.0 * k, true).x;
        let mut s = name.to_string();
        if share(&s) < 1.0 && s.contains('\u{ad}') {
            s = s.replace('\u{ad}', "-\n");
        }
        let size = (13.0 * share(&s).min(1.0) * k * 4.0).floor() / 4.0;
        (s, size)
    }

    /// Names too long for their place in the ring.
    #[doc(hidden)]
    pub fn ring_misfits(&self) -> Vec<&'static str> {
        let Some(g) = &self.ring else { return vec![] };
        let k = self.k;
        let mut out = vec![];
        for (i, w) in g.wedges.iter().enumerate() {
            if self.wedge_label(i, w.name).0 < 12.0 {
                out.push(w.name);
            }
            let small = |o: &&Opt| self.hub(o.name).1 < 10.0 * k;
            out.extend(w.opts.iter().filter(small).map(|o| o.name));
        }
        out
    }

    pub fn paint_ring(&self, cv: &Canvas) {
        let Some(g) = &self.ring else { return };
        let (k, c) = (self.k, g.center);
        let polar = |rad: f32, a: f32| {
            let t = (a - 90.0).to_radians();
            c + p(t.cos(), t.sin()) * (rad * k)
        };
        let wedge = |r0: f32, r1: f32, a: f32, half: f32| {
            let n = (half / 1.5).ceil() as i32;
            let arc = |rad: f32, i: i32| polar(rad, a + half * i as f32 / n as f32);
            let mut q: Vec<P> = (-n..=n).map(|i| arc(r1, i)).collect();
            q.extend((-n..=n).rev().map(|i| arc(r0, i)));
            q
        };
        let shell = |r0: f32, r1: f32, a: f32, half: f32, on: bool| {
            let q = wedge(r0, r1, a, half);
            cv.fill_poly(&q, if on { INK } else { 0xffffff }, 1.0);
            cv.stroke(&q, true, k.max(1.0), SOLID, true, k, 0xd5dedc, 1.0);
        };
        for i in (1..=6).rev() {
            cv.dot(c + p(0.0, 4.0 * k), (R1 + i as f32 * 2.0) * k, 0, 0.05);
        }
        if let Some(i) = g.main.filter(|&i| !g.wedges[i].opts.is_empty()) {
            let half = g.wedges[i].opts.len() as f32 * FAN / 2.0;
            for j in (1..=5).rev().map(|j| j as f32) {
                let mut q = wedge(R1, R2 + j * 2.0, i as f32 * 45.0, half + j * 0.8);
                q.iter_mut().for_each(|q| q.y += 3.0 * k);
                cv.fill_poly(&q, 0, 0.05);
            }
        }
        for i in 0..g.wedges.len() {
            shell(R0, R1, i as f32 * 45.0, 22.5, g.main == Some(i));
        }
        for (i, w) in g.wedges.iter().enumerate() {
            let ink = if g.main == Some(i) { 0xffffff } else { INK };
            let a = if w.off { 0.28 } else { 1.0 };
            let (font, icon, label) = self.wedge_label(i, w.name);
            icons::draw(cv, w.icon, c + icon * k, k, ink, a);
            let at = c + label * k - p(0.0, self.gfx.measure(w.name, font * k, false).y / 2.0);
            cv.text(w.name, at, font * k, false, Align::Center, ink, a);
        }
        let mut hub = "";
        if let Some(i) = g.main {
            let opts = &g.wedges[i].opts;
            for (j, o) in opts.iter().enumerate() {
                let a = i as f32 * 45.0 + (j as f32 - (opts.len() as f32 - 1.0) / 2.0) * FAN;
                let on = g.opt == Some(j);
                shell(R1 + 4.0, R2, a, FAN / 2.0, on);
                let ink = if on { 0xffffff } else { INK };
                let at = polar((R1 + R2) / 2.0, a);
                match o.look {
                    Look::Icon(icon) => icons::draw(cv, icon, at - p(0.0, 2.0 * k), k, ink, 1.0),
                    Look::Name => {
                        cv.label(o.name, at, 13.0 * k, true, Align::Center, ink);
                    }
                    Look::Stroke(w) => {
                        let h = p(8.0 * k, 0.0);
                        let line = [at - h, at + h];
                        cv.stroke(&line, false, w * 0.62 * k, SOLID, true, k, ink, 1.0);
                    }
                    Look::Letter(size) => {
                        cv.label("A", at, size * k, true, Align::Center, ink);
                    }
                    Look::Dot(size) => cv.dot(at, size * k, ink, 1.0),
                    Look::Color(color) => {
                        cv.dot(at, 9.0 * k, color, 1.0);
                        cv.circle(at, 9.0 * k, 1.5 * k, 0xffffff, 1.0);
                    }
                }
                if o.on {
                    cv.dot(at + p(0.0, 18.0 * k), 2.5 * k, ink, 1.0);
                }
                if on {
                    hub = o.name;
                }
            }
        }
        cv.dot(c, (R0 - 1.0) * k, 0xffffff, 1.0);
        cv.circle(c, (R0 - 1.0) * k, k.max(1.0), 0xd5dedc, 1.0);
        if hub.is_empty() {
            icons::draw(cv, icons::CLOSE, c, k, 0x53625f, 1.0);
            let q = c + g.v;
            cv.dot(q, 6.0 * k, 0xffffff, 1.0);
            cv.dot(q, 5.0 * k, RED, 1.0);
        } else {
            let (s, size) = self.hub(hub);
            cv.label(&s, c, size, true, Align::Center, INK);
        }
    }
}
