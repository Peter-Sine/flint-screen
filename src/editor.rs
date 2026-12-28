//! The in-place editor: state and input. It knows nothing about windows, so tests can drive it.
//! Painting the panels is in `ui.rs`, the radial menu in `ring.rs`.

use crate::canvas::{Frame, Gfx};
use crate::geom::*;
use crate::lang::Texts;
use crate::model::*;
use crate::ring::Ring;
use crate::spline;
use crate::ui::Btn;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Arrow,
    Cross,
    Move,
    Hand,
    Text,
    SizeNS,
    SizeWE,
    SizeNWSE,
    SizeNESW,
    Hidden,
}

/// Keys that arrive as key codes rather than characters.
pub mod vk {
    pub const BACK: u16 = 0x08;
    pub const ENTER: u16 = 0x0d;
    pub const ESC: u16 = 0x1b;
    pub const END: u16 = 0x23;
    pub const HOME: u16 = 0x24;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const DELETE: u16 = 0x2e;
}

#[derive(Clone, Debug)]
pub enum Drag {
    /// Drawing: the stroke so far, whether it ever left the start, and what was under the start.
    New {
        raw: Vec<P>,
        moved: bool,
        under: Option<usize>,
    },
    Point {
        i: usize,
        start: P,
        added: bool,
    },
    Corner(P),
    Move(P),
    /// Which edges follow the pointer (0, 0.5 or 1 across and down) and the crop at the start.
    Crop(P, R),
    CropMove(P, R),
    Slider(Prop),
}

#[derive(Clone, Debug)]
pub struct Typing {
    pub i: usize,
    /// Byte offset into the text.
    pub caret: usize,
    /// For the number on a step: whether it is still selected, so that the first digit replaces it.
    pub number: Option<bool>,
}

/// What the window around the editor has to do after an event.
#[derive(Debug, Default, PartialEq)]
pub struct Asks {
    pub copy: bool,
    pub copy_now: bool,
    pub save: bool,
    pub close: bool,
    pub paste: bool,
}

pub struct Editor {
    pub gfx: Rc<Gfx>,
    pub tx: &'static Texts,
    pub frame: Rc<Frame>,
    /// The monitor the panels must stay on, and its scale (1 at 96 dpi).
    pub screen: R,
    pub k: f32,
    pub doc: Doc,
    /// The part of the frame the crop can cover, if not all: a picture from the recent ones.
    pub limit: Option<R>,
    /// What it is called among the recent ones.
    pub name: String,
    pub hist: History,
    pub styles: Styles,
    pub tool: Tool,
    pub sel: Option<usize>,
    /// Selected by clicking it, not by drawing it: its body can be dragged.
    pub picked: Option<usize>,
    pub hover: Option<usize>,
    pub drag: Option<Drag>,
    pub typing: Option<Typing>,
    pub ring: Option<Ring>,
    pub pop: bool,
    pub hot: Option<Btn>,
    pub tip: bool,
    pub mouse: P,
    pub cursor: Cursor,
    pub hud: Option<String>,
    pub toast: Option<String>,
    pub asks: Asks,
    pub(crate) seen: Vec<(R, u64)>,
    pub(crate) seen_view: Option<(R, bool)>,
    hud_until: Option<Instant>,
    toast_until: Option<Instant>,
    tip_at: Option<Instant>,
    live_until: Option<Instant>,
    nudged: Option<Instant>,
    wheel: f32,
}

const MS: fn(u64) -> Duration = Duration::from_millis;

impl Editor {
    pub fn new(
        gfx: &Rc<Gfx>,
        tx: &'static Texts,
        frame: Rc<Frame>,
        doc: Doc,
        screen: R,
        k: f32,
    ) -> Editor {
        Editor {
            gfx: gfx.clone(),
            tx,
            frame,
            screen,
            k,
            hist: History::new(&doc),
            doc,
            limit: None,
            name: String::new(),
            styles: Styles::default(),
            tool: Tool::Arrow,
            sel: None,
            picked: None,
            hover: None,
            drag: None,
            typing: None,
            ring: None,
            pop: false,
            hot: None,
            tip: false,
            mouse: p(-1e4, -1e4),
            cursor: Cursor::Cross,
            hud: None,
            toast: None,
            asks: Asks::default(),
            seen: vec![],
            seen_view: None,
            hud_until: None,
            toast_until: None,
            tip_at: None,
            live_until: None,
            nudged: None,
            wheel: 0.0,
        }
    }

    /// Get ready to be shown again with the same annotations.
    pub fn reopen(&mut self) {
        self.pick(Tool::Arrow);
        self.seen_view = None;
        self.asks = Asks::default();
    }

    // ---------- what the controls act on ----------

    fn target(&self) -> Option<usize> {
        self.typing.as_ref().map(|t| t.i).or(self.sel)
    }
    /// The tool whose style is being edited: the selected annotation's, or the current one.
    pub fn kind(&self) -> Tool {
        self.target().map_or(self.tool, |i| self.doc.objs[i].tool)
    }
    pub fn style(&self) -> Style {
        self.target()
            .map_or(*self.styles.get(self.tool), |i| self.doc.objs[i].style)
    }
    /// Whether the current tool or selection has any style at all.
    pub fn styled(&self) -> bool {
        self.kind().has(Prop::Opacity)
    }

    pub fn get(&self, prop: Prop) -> f32 {
        let s = self.style();
        match prop {
            Prop::Kind => s.kind as f32,
            Prop::Line => s.line as f32,
            Prop::Fill => s.fill as f32,
            Prop::Width => s.width,
            Prop::Opacity => s.opacity,
            Prop::Color => COLORS
                .iter()
                .position(|c| *c == s.color)
                .map_or(-1.0, |i| i as f32),
        }
    }

    /// Change the tool's remembered style and the selected annotation with it.
    fn set(&mut self, prop: Prop, v: f32) -> bool {
        let kind = self.kind();
        if !kind.has(prop) {
            return false;
        }
        let change = |s: &mut Style| match prop {
            Prop::Kind => s.kind = v as usize,
            Prop::Line => s.line = v as usize,
            Prop::Fill => s.fill = v as usize,
            Prop::Width => s.width = v.round().clamp(2.0, 24.0),
            Prop::Opacity => s.opacity = ((v * 20.0).round() / 20.0).clamp(0.1, 1.0),
            Prop::Color => s.color = COLORS[v as usize],
        };
        change(self.styles.get_mut(kind));
        if let Some(i) = self.target() {
            change(&mut self.doc.objs[i].style);
            self.remeasure(i);
        }
        true
    }
    pub fn apply(&mut self, prop: Prop, v: f32) {
        self.flush();
        if self.set(prop, v) && self.drag.is_none() && self.typing.is_none() {
            self.commit();
        }
    }
    /// Like `apply`, but a run of quick changes becomes a single undo step.
    pub fn live(&mut self, prop: Prop, v: f32) {
        if self.set(prop, v) {
            self.live_until = Some(Instant::now() + MS(250));
        }
    }
    fn flush(&mut self) {
        if self.live_until.take().is_some() && self.drag.is_none() && self.typing.is_none() {
            self.commit();
        }
    }
    fn bump(&mut self, prop: Prop, n: f32) {
        if !self.kind().has(prop) {
            return;
        }
        let step = if prop == Prop::Width { 1.0 } else { 0.05 };
        self.live(prop, self.get(prop) + n * step);
        let v = self.get(prop);
        self.show_hud(if prop == Prop::Width {
            let t = self.kind();
            format!("{} {}", self.tx.width_of(t), t.size(v).round())
        } else {
            format!("{} {:.0}%", self.tx.opacity, v * 100.0)
        });
    }
    fn cycle(&mut self, prop: Prop) {
        let (kind, tx) = (self.kind(), self.tx);
        let names = match prop {
            Prop::Kind => tx.kinds(kind),
            Prop::Line => &tx.lines,
            _ => tx.fills(kind),
        };
        if kind.has(prop) && !names.is_empty() {
            let i = (self.get(prop) as usize + 1) % names.len();
            self.apply(prop, i as f32);
            self.show_hud(names[i].to_string());
        }
    }
    fn show_hud(&mut self, s: String) {
        self.hud = Some(s);
        self.hud_until = Some(Instant::now() + MS(900));
    }
    pub fn say(&mut self, s: &str) {
        self.toast = Some(s.to_string());
        self.toast_until = Some(Instant::now() + MS(2600));
    }

    fn remeasure(&mut self, i: usize) {
        let k = self.k;
        let o = &mut self.doc.objs[i];
        let font = o.font(k);
        if let Geo::Text(_, s, size) = &mut o.geo {
            *size = self.gfx.measure(s, font, true);
        }
    }

    pub fn commit(&mut self) {
        self.commit_as(false);
    }
    fn commit_as(&mut self, merge: bool) {
        if self.hist.commit(&self.doc, merge) {
            self.asks.copy = true;
        }
    }
    fn undo(&mut self, back: bool) {
        self.end_typing();
        self.flush();
        if let Some(d) = self.hist.go(back) {
            self.doc = d;
            self.deselect();
            self.asks.copy = true;
        }
    }

    pub fn pick(&mut self, t: Tool) {
        self.flush();
        self.end_typing();
        self.tool = t;
        self.hover = None;
        if t == Tool::Select {
            self.picked = self.sel;
        } else {
            self.deselect();
        }
        self.pop &= self.styled();
        self.cursor = self.idle_cursor();
    }
    fn deselect(&mut self) {
        self.sel = None;
        self.picked = None;
        self.hover = None;
    }
    pub fn duplicate(&mut self) {
        if let Some(i) = self.sel {
            let mut o = self.doc.objs[i].clone();
            o.shift(p(18.0, 18.0) * self.k);
            if let Geo::Numbered(q, _) = o.geo {
                // The next step, not the same one again
                o.geo = Geo::At(q);
            }
            self.doc.objs.push(o);
            self.sel = Some(self.doc.objs.len() - 1);
            self.picked = self.sel;
            self.commit();
        }
    }
    pub fn remove(&mut self) {
        if let Some(i) = self.sel {
            self.doc.remove(i);
            self.deselect();
            self.commit();
        }
    }
    pub fn close(&mut self) {
        self.flush();
        self.end_typing();
        self.ring = None;
        self.pop = false;
        self.asks.close = true;
    }

    // ---------- finding things under the pointer ----------

    pub fn top(&self, q: P) -> Option<usize> {
        self.doc.objs.iter().rposition(|o| o.hit(q, self.k))
    }
    /// Like `top`, but text and steps go on top of areas instead of picking them.
    fn reach(&self, q: P) -> Option<usize> {
        self.top(q).filter(|&i| {
            !(matches!(self.tool, Tool::Text | Tool::Step) && self.doc.objs[i].is_area())
        })
    }
    /// Crop handles: position, and which edges they move.
    pub fn crop_handles(&self) -> [(P, P); 8] {
        let c = self.doc.crop;
        [
            (0.0, 0.0),
            (0.5, 0.0),
            (1.0, 0.0),
            (1.0, 0.5),
            (1.0, 1.0),
            (0.5, 1.0),
            (0.0, 1.0),
            (0.0, 0.5),
        ]
        .map(|(a, b)| (p(c.x + c.w * a, c.y + c.h * b), p(a, b)))
    }
    fn near(&self, a: P, b: P) -> bool {
        a.dist(b) < 10.0 * self.k
    }
    fn idle_cursor(&self) -> Cursor {
        match self.tool {
            Tool::Select | Tool::Crop => Cursor::Arrow,
            Tool::Text => Cursor::Text,
            _ => Cursor::Cross,
        }
    }

    // ---------- pointer ----------

    pub fn down(&mut self, q: P, right: bool, m: Mods) {
        self.mouse = q;
        self.nudged = None;
        self.tip = false;
        self.tip_at = None;
        if right {
            if self.ring.is_some() {
                self.close_ring();
            } else if self.drag.is_none() {
                self.open_ring(q, false, false);
            }
            return;
        }
        if self.ring.is_some() {
            self.move_ring(q);
            if !self.choose_ring() && self.ring.as_ref().is_some_and(|g| g.main.is_none()) {
                self.close_ring();
            }
            return;
        }
        if let Some(b) = self.button_at(q) {
            return self.press(b, q);
        }
        if self.on_panel(q) {
            return;
        }
        self.pop = false;
        self.flush();
        if self.typing.is_some() {
            self.end_typing();
            if self.tool == Tool::Text {
                return;
            }
        }
        self.hover = None;
        if self.tool == Tool::Crop {
            let c = self.doc.crop;
            let h = self.crop_handles().into_iter().find(|h| self.near(h.0, q));
            self.drag = match h {
                Some(h) => Some(Drag::Crop(h.1, c)),
                None if c.has(q) => Some(Drag::CropMove(q, c)),
                None => None,
            };
            return;
        }
        let grab = self.tool == Tool::Select || m.ctrl;
        if self.grab_selected(q, grab) {
            return;
        }
        if grab {
            self.sel = self.top(q);
            self.picked = self.sel;
            self.drag = self.sel.map(|_| Drag::Move(q));
        } else if self.doc.crop.has(q) {
            self.start_new(q);
        }
    }

    /// Start dragging a handle or the body of the selected annotation, if one is under `q`.
    fn grab_selected(&mut self, q: P, grab: bool) -> bool {
        let Some(s) = self.sel else { return false };
        let o = &self.doc.objs[s];
        let (main, mid) = o.handles();
        let at = |l: &[P]| l.iter().position(|h| self.near(*h, q));
        let drag = if let Some(i) = at(&main) {
            Some(match o.geo {
                Geo::Path(_) => Drag::Point {
                    i,
                    start: q,
                    added: false,
                },
                _ => Drag::Corner(main[(i + 2) % 4]),
            })
        } else if let Some(i) = at(&mid) {
            Some(Drag::Point {
                i: i + 1,
                start: q,
                added: true,
            })
        } else {
            let body = grab || self.picked == Some(s) || matches!(o.tool, Tool::Step | Tool::Text);
            let edits = self.tool == Tool::Text && o.tool == Tool::Text && !grab;
            (body && !edits && o.hit(q, self.k)).then_some(Drag::Move(q))
        };
        if let Some(Drag::Point { i, added: true, .. }) = drag
            && let Geo::Path(n) = &mut self.doc.objs[s].geo
        {
            n.insert(i, q);
        }
        self.drag = drag;
        self.drag.is_some()
    }

    fn start_new(&mut self, q: P) {
        let under = self.reach(q);
        let on_text = under.is_some_and(|i| self.doc.objs[i].tool == Tool::Text);
        if self.tool == Tool::Text && (under.is_none() || on_text) {
            return self.start_typing(under, q);
        }
        if matches!(self.tool, Tool::Text | Tool::Step) && under.is_some() {
            self.sel = under;
            self.picked = under;
            self.drag = Some(Drag::Move(q));
            return;
        }
        self.picked = None;
        self.doc.objs.push(Obj {
            tool: self.tool,
            style: *self.styles.get(self.tool),
            geo: match self.tool {
                Tool::Arrow | Tool::Curve => Geo::Path(vec![q, q]),
                Tool::Step => Geo::At(q),
                _ => Geo::Box(q, q),
            },
        });
        self.sel = Some(self.doc.objs.len() - 1);
        self.drag = Some(if self.tool == Tool::Step {
            Drag::Move(q)
        } else {
            Drag::New {
                raw: vec![q],
                moved: false,
                under,
            }
        });
    }

    pub fn moved(&mut self, q: P, m: Mods) {
        self.mouse = q;
        if self.ring.is_some() {
            return self.move_ring(q);
        }
        let Some(mut drag) = self.drag.take() else {
            return self.hovering(q, m);
        };
        let (k, full) = (self.k, self.limit.unwrap_or(self.frame.rect()));
        match &mut drag {
            Drag::New { raw, moved, .. } => {
                *moved |= q.dist(raw[0]) >= 5.0 * k;
                let start = raw[0];
                let o = self.doc.objs.last_mut().expect("the new annotation");
                match &mut o.geo {
                    Geo::Path(n) if self.tool == Tool::Curve => {
                        if raw[raw.len() - 1].dist(q) >= 1.0 {
                            raw.push(q);
                        }
                        *n = spline::trace(raw);
                    }
                    Geo::Path(n) => n[1] = if m.shift { snap45(start, q) } else { q },
                    Geo::Box(a, b) => {
                        *a = start;
                        *b = corner(o.tool, start, q, m);
                    }
                    _ => {}
                }
            }
            Drag::Point { i, .. } => {
                if let Some(Geo::Path(n)) = self.sel.map(|s| &mut self.doc.objs[s].geo) {
                    let i = *i;
                    n[i] = if m.shift && n.len() == 2 {
                        snap45(n[1 - i], q)
                    } else {
                        q
                    };
                }
            }
            Drag::Corner(fixed) => {
                if let Some(s) = self.sel {
                    let o = &mut self.doc.objs[s];
                    o.geo = Geo::Box(*fixed, corner(o.tool, *fixed, q, m));
                }
            }
            Drag::Move(last) => {
                if let Some(s) = self.sel {
                    self.doc.objs[s].shift(q - *last);
                }
                *last = q;
            }
            Drag::CropMove(start, from) => {
                let to = from.shift(p(
                    (q.x - start.x).clamp(full.x - from.x, full.right() - from.right()),
                    (q.y - start.y).clamp(full.y - from.y, full.bottom() - from.bottom()),
                ));
                self.doc.crop = r(to.x.round(), to.y.round(), to.w, to.h);
            }
            Drag::Crop(edges, c) => {
                let min = 20.0;
                let (mut a, mut b) = (p(c.x, c.y), p(c.right(), c.bottom()));
                let q = p(q.x.round(), q.y.round());
                if edges.x == 0.0 {
                    a.x = q.x.min(b.x - min).max(full.x);
                } else if edges.x == 1.0 {
                    b.x = q.x.max(a.x + min).min(full.right());
                }
                if edges.y == 0.0 {
                    a.y = q.y.min(b.y - min).max(full.y);
                } else if edges.y == 1.0 {
                    b.y = q.y.max(a.y + min).min(full.bottom());
                }
                self.doc.crop = R::span(a, b);
            }
            Drag::Slider(prop) => self.slide(*prop, q),
        }
        self.drag = Some(drag);
    }

    fn hovering(&mut self, q: P, m: Mods) {
        let hot = self.button_at(q);
        if hot != self.hot {
            self.hot = hot;
            self.tip = false;
            self.tip_at = hot.map(|_| Instant::now() + MS(450));
        }
        if hot.is_some() || self.on_panel(q) {
            self.hover = None;
            self.cursor = if hot.is_some() {
                Cursor::Hand
            } else {
                Cursor::Arrow
            };
            return;
        }
        if self.tool == Tool::Crop {
            let h = self.crop_handles().into_iter().find(|h| self.near(h.0, q));
            self.cursor = match h.map(|h| h.1) {
                Some(e) if e.x == 0.5 => Cursor::SizeNS,
                Some(e) if e.y == 0.5 => Cursor::SizeWE,
                Some(e) if e.x == e.y => Cursor::SizeNWSE,
                Some(_) => Cursor::SizeNESW,
                None if self.doc.crop.has(q) => Cursor::Move,
                None => Cursor::Arrow,
            };
            return;
        }
        let grab = self.tool == Tool::Select || m.ctrl;
        self.hover = if self.typing.is_some() {
            None
        } else if grab {
            self.top(q)
        } else if self.doc.crop.has(q) {
            self.reach(q)
        } else {
            None
        };
        self.cursor = self.idle_cursor();
        if let Some(s) = self.sel {
            let o = &self.doc.objs[s];
            let (main, mid) = o.handles();
            if main.iter().chain(&mid).any(|h| self.near(*h, q)) {
                self.cursor = Cursor::Hand;
                return;
            }
            if (grab || self.picked == Some(s)) && o.hit(q, self.k) {
                self.cursor = Cursor::Move;
                return;
            }
        }
        if let Some(i) = self.hover {
            if grab {
                self.cursor = Cursor::Move;
            } else if !self.doc.objs[i].is_area() {
                self.cursor = Cursor::Hand;
            }
        }
    }

    pub fn up(&mut self, q: P, right: bool) {
        if right {
            if self.ring.as_ref().is_some_and(|g| !g.sticky) {
                self.move_ring(q);
                self.release_ring();
            }
            return;
        }
        let Some(drag) = self.drag.take() else { return };
        let k = self.k;
        match drag {
            Drag::New { moved, under, .. } if !moved => {
                // A click, not a stroke: pick what is there
                self.doc.objs.pop();
                self.sel = under;
                self.picked = under;
            }
            Drag::New { raw, .. } => {
                let o = self.doc.objs.last_mut().expect("the new annotation");
                let small = match &mut o.geo {
                    Geo::Path(n) => {
                        if self.tool == Tool::Curve && raw.len() > 2 {
                            *n = spline::fit(&raw, k);
                        }
                        n.len() < 3 && n[0].dist(n[1]) < 6.0 * k
                    }
                    Geo::Box(a, b) => (a.x - b.x).abs() < 4.0 * k || (a.y - b.y).abs() < 4.0 * k,
                    _ => false,
                };
                if small {
                    self.doc.objs.pop();
                    self.sel = None;
                }
            }
            Drag::Point {
                i,
                start,
                added: true,
            } if q.dist(start) < 3.0 * k => {
                if let Some(Geo::Path(n)) = self.sel.map(|s| &mut self.doc.objs[s].geo) {
                    n.remove(i);
                }
            }
            Drag::Slider(_) => return self.flush(),
            _ => {}
        }
        self.commit();
    }

    /// The second press of a double click. False if it means nothing special here.
    pub fn double(&mut self, q: P) -> bool {
        if self.tool == Tool::Crop
            || self.ring.is_some()
            || self.typing.is_some()
            || self.on_panel(q)
        {
            return false;
        }
        if let Some(s) = self.sel {
            let near = |n: &[P]| n.iter().position(|h| self.near(*h, q));
            if let Geo::Path(n) = &self.doc.objs[s].geo
                && let Some(i) = near(n)
                && i > 0
                && i < n.len() - 1
            {
                if let Geo::Path(n) = &mut self.doc.objs[s].geo {
                    n.remove(i);
                }
                self.commit();
                return true;
            }
        }
        match self.top(q) {
            Some(i) if self.doc.objs[i].tool == Tool::Text => {
                self.start_typing(Some(i), q);
                true
            }
            Some(i) if self.doc.objs[i].tool == Tool::Step => {
                self.start_number(i);
                true
            }
            _ => false,
        }
    }

    /// The pointer was taken away in the middle of something.
    pub fn cancel(&mut self) {
        match self.drag.take() {
            None => {}
            Some(Drag::Slider(_)) => self.flush(),
            Some(_) => {
                self.doc = self.hist.current().clone();
                self.deselect();
            }
        }
    }

    /// One wheel notch is 120.
    pub fn wheel(&mut self, delta: f32, m: Mods) {
        if self.ring.is_some() || self.drag.is_some() {
            return;
        }
        self.wheel += delta / 120.0;
        let n = self.wheel.trunc();
        if n != 0.0 {
            self.wheel -= n;
            self.bump(if m.shift { Prop::Opacity } else { Prop::Width }, n);
        }
    }

    // ---------- toolbar and popover ----------

    fn press(&mut self, b: Btn, q: P) {
        match b {
            Btn::Tool(t) if t == self.tool && self.styled() && self.typing.is_none() => {
                self.pop = !self.pop;
            }
            Btn::Tool(t) => self.pick(t),
            Btn::Color(i) => self.apply(Prop::Color, i as f32),
            Btn::Style => self.pop = !self.pop && self.styled(),
            Btn::Undo => self.undo(true),
            Btn::Redo => self.undo(false),
            Btn::Save => self.save(),
            Btn::Done => self.close(),
            Btn::Opt(prop, i) => self.apply(prop, i as f32),
            Btn::Slider(prop) => {
                self.drag = Some(Drag::Slider(prop));
                self.slide(prop, q);
            }
        }
    }
    fn slide(&mut self, prop: Prop, q: P) {
        let t = self.slider_at(prop, q);
        let v = if prop == Prop::Width {
            2.0 + 22.0 * t
        } else {
            0.1 + 0.9 * t
        };
        if self.set(prop, v) {
            // Committed on release
            self.live_until = Some(Instant::now() + MS(60_000));
        }
    }
    fn save(&mut self) {
        self.flush();
        self.end_typing();
        self.asks.save = true;
    }

    // ---------- typing ----------

    fn start_typing(&mut self, on: Option<usize>, q: P) {
        self.end_typing();
        let i = on.unwrap_or_else(|| {
            let style = *self.styles.get(Tool::Text);
            let mut o = Obj {
                tool: Tool::Text,
                style,
                geo: Geo::At(q),
            };
            let size = self.gfx.measure("", o.font(self.k), true);
            o.geo = Geo::Text(p(q.x, q.y - size.y / 2.0).round(), String::new(), size);
            self.doc.objs.push(o);
            self.doc.objs.len() - 1
        });
        let caret = match &self.doc.objs[i].geo {
            Geo::Text(_, s, _) => s.len(),
            _ => return,
        };
        self.sel = None;
        self.picked = None;
        self.hover = None;
        self.typing = Some(Typing {
            i,
            caret,
            number: None,
        });
    }
    /// Give a step another number.
    fn start_number(&mut self, i: usize) {
        self.flush();
        self.end_typing();
        self.deselect();
        self.typing = Some(Typing {
            i,
            caret: 0,
            number: Some(true),
        });
    }
    /// Another digit, or None to take the last one away. Without any it counts by itself again.
    fn digit(&mut self, d: Option<u32>) {
        let Some(t) = &mut self.typing else { return };
        let (Some(selected), geo) = (t.number, &mut self.doc.objs[t.i].geo) else {
            return;
        };
        let (at, old) = match *geo {
            Geo::Numbered(q, n) => (q, (!selected).then_some(n)),
            Geo::At(q) => (q, None),
            _ => return,
        };
        let new = match d {
            Some(d) => Some(old.unwrap_or(0) * 10 + d),
            None => old.map(|n| n / 10).filter(|n| *n > 0),
        };
        if new.is_none_or(|n| n <= MOST) {
            *geo = new.map_or(Geo::At(at), |n| Geo::Numbered(at, n));
            t.number = Some(new.is_none());
        }
    }
    pub fn end_typing(&mut self) {
        let Some(t) = self.typing.take() else { return };
        if let Geo::Text(_, s, _) = &mut self.doc.objs[t.i].geo {
            s.truncate(s.trim_end().len());
            if s.is_empty() {
                self.doc.objs.remove(t.i);
            } else {
                self.remeasure(t.i);
            }
        }
        self.live_until = None;
        self.commit();
    }
    /// Replace the text between `from` and the caret.
    fn edit_text(&mut self, from: usize, to: usize, with: &str) {
        let Some(t) = &mut self.typing else { return };
        let i = t.i;
        if let Geo::Text(_, s, _) = &mut self.doc.objs[i].geo {
            s.replace_range(from..to, with);
            t.caret = from + with.len();
        }
        self.remeasure(i);
    }
    pub fn insert(&mut self, text: &str) {
        if let Some(t) = &self.typing {
            if t.number.is_some() {
                let digits = text.chars().filter_map(|c| c.to_digit(10));
                return digits.for_each(|d| self.digit(Some(d)));
            }
            let clean: String = text
                .replace("\r\n", "\n")
                .chars()
                .filter(|c| !c.is_control() || *c == '\n')
                .take(2000)
                .collect();
            self.edit_text(t.caret, t.caret, &clean);
        }
    }
    fn typing_key(&mut self, key: u16, m: Mods) {
        let Some(t) = self.typing.clone() else { return };
        if t.number.is_some() {
            return match key {
                vk::ENTER | vk::ESC => self.end_typing(),
                vk::BACK | vk::DELETE => self.digit(None),
                _ => {}
            };
        }
        let Geo::Text(_, s, _) = &self.doc.objs[t.i].geo else {
            return;
        };
        let word = |mut it: Box<dyn Iterator<Item = (usize, char)> + '_>, end: usize| {
            let mut seen = false;
            it.find(|(_, c)| {
                let gap = c.is_whitespace();
                let stop = seen && gap;
                seen |= !gap;
                stop
            })
            .map_or(end, |(i, _)| i)
        };
        let (left, right) = (&s[..t.caret], &s[t.caret..]);
        let back = if m.ctrl {
            let i = word(Box::new(left.char_indices().rev()), 0);
            if i > 0 || left.starts_with(' ') {
                i + 1
            } else {
                0
            }
        } else {
            left.char_indices().next_back().map_or(0, |c| c.0)
        };
        let ahead = t.caret
            + if m.ctrl {
                word(Box::new(right.char_indices()), right.len())
            } else {
                right.chars().next().map_or(0, char::len_utf8)
            };
        let start = left.rfind('\n').map_or(0, |i| i + 1);
        let end = t.caret + right.find('\n').unwrap_or(right.len());
        let to = match key {
            vk::ENTER if m.shift => return self.insert("\n"),
            vk::ENTER | vk::ESC => return self.end_typing(),
            vk::BACK => return self.edit_text(back.min(t.caret), t.caret, ""),
            vk::DELETE => {
                self.edit_text(t.caret, ahead, "");
                return;
            }
            vk::LEFT => back.min(t.caret),
            vk::RIGHT => ahead,
            vk::HOME => start,
            vk::END => end,
            _ => return,
        };
        if let Some(t) = &mut self.typing {
            t.caret = to;
        }
    }

    // ---------- keyboard ----------

    /// Printable characters.
    pub fn char(&mut self, c: char) {
        if self.typing.is_some() {
            if !c.is_control() {
                self.insert(c.encode_utf8(&mut [0; 4]));
            }
        } else if self.ring.is_none() {
            match c {
                '[' => self.bump(Prop::Width, -1.0),
                ']' => self.bump(Prop::Width, 1.0),
                '{' => self.bump(Prop::Opacity, -1.0),
                '}' => self.bump(Prop::Opacity, 1.0),
                _ => {}
            }
        }
    }

    pub fn key(&mut self, key: u16, m: Mods, repeat: bool) {
        let letter = u8::try_from(key).map_or('\0', char::from);
        if self.ring.is_some() {
            if key == vk::ESC {
                self.close_ring();
            }
            return;
        }
        if m.ctrl && letter.is_ascii_uppercase() {
            if self.drag.is_some() {
                return;
            }
            match letter {
                'V' if self.typing.is_some() => self.asks.paste = true,
                'Z' => self.undo(!m.shift),
                'Y' => self.undo(false),
                'S' => self.save(),
                'D' => self.duplicate(),
                'C' => {
                    self.flush();
                    self.end_typing();
                    self.asks.copy_now = true;
                    self.say(self.tx.copied);
                }
                _ => {}
            }
            return;
        }
        if self.typing.is_some() {
            return self.typing_key(key, m);
        }
        if self.drag.is_some() {
            if key == vk::ESC {
                self.cancel();
            }
            return;
        }
        let nudge = match key {
            vk::LEFT => p(-1.0, 0.0),
            vk::RIGHT => p(1.0, 0.0),
            vk::UP => p(0.0, -1.0),
            vk::DOWN => p(0.0, 1.0),
            _ => P::default(),
        };
        if nudge != P::default() {
            if let Some(i) = self.sel {
                self.flush();
                self.doc.objs[i].shift(nudge * if m.shift { 10.0 } else { 1.0 });
                // Keep holding an arrow key: one undo step
                let run = self.nudged.is_some_and(|t| t.elapsed() < MS(700));
                self.commit_as(run);
                self.nudged = Some(Instant::now());
            }
            return;
        }
        self.nudged = None;
        match key {
            vk::ESC if self.pop => self.pop = false,
            vk::ESC if self.tool != Tool::Select => {
                // Keep an annotation that was picked with a click at hand
                self.pick(Tool::Select);
            }
            vk::ESC if self.sel.is_some() => self.deselect(),
            vk::ESC => self.close(),
            vk::ENTER if self.tool == Tool::Crop => self.pick(Tool::Arrow),
            vk::ENTER => self.close(),
            vk::DELETE | vk::BACK => self.remove(),
            _ if repeat => {}
            _ => match letter {
                'Q' => self.open_ring(self.mouse, true, false),
                'D' => self.cycle(Prop::Line),
                'F' => self.cycle(Prop::Fill),
                '1'..='5' => self.apply(Prop::Color, (key - 0x31) as f32),
                _ => {
                    if let Some(t) = TOOLS.into_iter().find(|t| t.key() == letter) {
                        if t == self.kind() && t.has(Prop::Kind) {
                            self.cycle(Prop::Kind);
                        } else {
                            self.pick(t);
                        }
                    }
                }
            },
        }
    }
    pub fn key_up(&mut self, key: u16) {
        if key == u16::from(b'Q') && self.ring.as_ref().is_some_and(|g| !g.sticky) {
            self.release_ring();
        }
    }

    // ---------- time ----------

    pub fn deadline(&self) -> Option<Instant> {
        [
            self.hud_until,
            self.toast_until,
            self.tip_at,
            self.live_until,
        ]
        .into_iter()
        .flatten()
        .min()
    }
    pub fn tick(&mut self, now: Instant) {
        let due = |t: &mut Option<Instant>| t.take_if(|t| *t <= now).is_some();
        if due(&mut self.hud_until) {
            self.hud = None;
        }
        if due(&mut self.toast_until) {
            self.toast = None;
        }
        if due(&mut self.tip_at) {
            self.tip = self.hot.is_some() && self.drag.is_none();
        }
        if self.live_until.is_some_and(|t| t <= now) {
            self.flush();
        }
    }

    pub(crate) fn before_ring(&mut self) {
        self.flush();
        self.end_typing();
        self.pop = false;
        self.hud = None;
        self.hover = None;
        self.tip = false;
    }
    pub(crate) fn after_ring(&mut self) {
        self.cursor = self.idle_cursor();
    }
}

fn snap45(a: P, q: P) -> P {
    let step = std::f32::consts::FRAC_PI_4;
    let d = q - a;
    let t = (d.y.atan2(d.x) / step).round() * step;
    a + p(t.cos(), t.sin()) * d.len()
}

fn corner(tool: Tool, fixed: P, q: P, m: Mods) -> P {
    if !m.shift || tool != Tool::Shape {
        return q;
    }
    let d = q - fixed;
    let s = d.x.abs().max(d.y.abs());
    fixed + p(s.copysign(d.x), s.copysign(d.y))
}
