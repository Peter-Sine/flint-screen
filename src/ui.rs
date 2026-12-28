//! The editor's panels: toolbar, style popover, size tag and hints, plus deciding what to repaint.

use crate::canvas::*;
use crate::editor::*;
use crate::geom::*;
use crate::icons;
use crate::lang::Texts;
use crate::model::*;
use crate::paint;
use std::hash::{DefaultHasher, Hash, Hasher};

const SOFT: u32 = 0xe9efed;
const MUTE: u32 = 0x53625f;
const BLUE: u32 = 0x1769e0;
const FONT: f32 = 15.0;
/// How far a panel's shadow reaches.
const SHADOW: f32 = 17.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Btn {
    Tool(Tool),
    Color(usize),
    Style,
    Undo,
    Redo,
    Save,
    Done,
    Opt(Prop, usize),
    Slider(Prop),
}

/// On a screen less wide than this the editor shrinks, so that the whole toolbar fits.
pub const NARROWEST: f32 = 960.0;

/// A row of toolbar items: item, width, height at scale 1.
fn toolbar(gfx: &Gfx, tx: &Texts, k: f32) -> Vec<(Btn, f32, f32, f32)> {
    const GROUP: f32 = 10.0;
    let mut out: Vec<(Btn, f32, f32, f32)> = vec![];
    for t in TOOLS {
        out.push((Btn::Tool(t), 40.0, 46.0, 1.0));
    }
    for i in 0..COLORS.len() {
        out.push((Btn::Color(i), 32.0, 40.0, if i == 0 { GROUP } else { 1.0 }));
    }
    out.push((Btn::Style, 66.0, 40.0, GROUP));
    out.push((Btn::Undo, 32.0, 40.0, GROUP));
    out.push((Btn::Redo, 32.0, 40.0, 1.0));
    let wide = |s: &str| gfx.measure(s, FONT * k, true).x / k;
    out.push((Btn::Save, wide(tx.save) + 24.0, 40.0, GROUP));
    out.push((Btn::Done, wide(tx.done) + 28.0, 40.0, 1.0));
    out[0].3 = 0.0;
    out
}

impl Editor {
    // ---------- layout ----------

    pub fn bar(&self) -> R {
        let k = self.k;
        let w: f32 = toolbar(&self.gfx, self.tx, k)
            .iter()
            .map(|b| b.1 + b.3)
            .sum();
        let (w, h) = ((w + 14.0) * k, 56.0 * k);
        let (c, s) = (self.doc.crop, self.screen);
        let below = c.bottom() + 10.0 * k;
        let above = c.y - h - 10.0 * k;
        let y = if below + h <= s.bottom() - 6.0 * k {
            below
        } else if above >= s.y + 6.0 * k {
            above
        } else {
            s.bottom() - h - 8.0 * k
        };
        let edge = 8.0 * k;
        let x = (c.center().x - w / 2.0)
            .min(s.right() - w - edge)
            .max(s.x + edge);
        r(x.round(), y.round(), w.round(), h)
    }

    fn bar_buttons(&self) -> Vec<(Btn, R)> {
        let (k, b) = (self.k, self.bar());
        let mut x = b.x + 7.0 * k;
        toolbar(&self.gfx, self.tx, k)
            .into_iter()
            .map(|(id, w, h, gap)| {
                x += gap * k;
                let q = r(x, b.center().y - h * k / 2.0, w * k, h * k);
                x += w * k;
                (id, q)
            })
            .collect()
    }

    /// Rows of the popover: caption, property, how many options (none for a slider).
    fn pop_rows(&self) -> Vec<(&'static str, Prop, usize)> {
        let (t, tx) = (self.kind(), self.tx);
        [
            (tx.kind, Prop::Kind, t.kinds()),
            (tx.line, Prop::Line, LINES),
            (tx.fill, Prop::Fill, t.fills()),
            (tx.width_of(t), Prop::Width, 0),
            (tx.opacity, Prop::Opacity, 0),
        ]
        .into_iter()
        .filter(|q| t.has(q.1))
        .collect()
    }
    /// Where the options start, right of the widest caption any tool has.
    fn pop_left(&self) -> f32 {
        let (k, tx) = (self.k, self.tx);
        let all = [tx.kind, tx.line, tx.fill, tx.width, tx.size, tx.opacity];
        let w = |s| self.gfx.measure(s, FONT * k, false).x;
        (all.into_iter().map(w).fold(0.0, f32::max) + 16.0 * k).max(72.0 * k)
    }
    fn pop_box(&self) -> R {
        let k = self.k;
        let rows = self.pop_rows();
        let h: f32 = (rows.iter())
            .map(|q| if q.2 == 0 { 32.0 } else { 36.0 } + 6.0)
            .sum();
        let (w, h) = (self.pop_left() + 220.0 * k, (h + 14.0) * k);
        let (b, s) = (self.bar(), self.screen);
        let at = self
            .bar_buttons()
            .iter()
            .find(|q| q.0 == Btn::Style)
            .map_or(b, |q| q.1);
        let below = b.bottom() + 8.0 * k;
        let y = if below + h <= s.bottom() - 6.0 * k {
            below
        } else {
            (b.y - h - 8.0 * k).max(s.y + 6.0 * k)
        };
        let x = (at.center().x - w / 2.0)
            .min(s.right() - w - 8.0 * k)
            .max(s.x + 8.0 * k);
        r(x.round(), y.round(), w, h)
    }
    fn pop_buttons(&self) -> Vec<(Btn, R)> {
        let (k, b) = (self.k, self.pop_box());
        let (x, mut y) = (b.x + self.pop_left(), b.y + 10.0 * k);
        let mut out = vec![];
        for (_, prop, n) in self.pop_rows() {
            if n == 0 {
                out.push((Btn::Slider(prop), r(x, y, 156.0 * k, 32.0 * k)));
                y += 38.0 * k;
            } else {
                for i in 0..n {
                    let q = r(x + i as f32 * 34.0 * k, y, 33.0 * k, 36.0 * k);
                    out.push((Btn::Opt(prop, i), q));
                }
                y += 42.0 * k;
            }
        }
        out
    }

    pub fn button_at(&self, q: P) -> Option<Btn> {
        let find = |l: Vec<(Btn, R)>| l.into_iter().find(|b| b.1.has(q)).map(|b| b.0);
        if self.pop && self.pop_box().has(q) {
            return find(self.pop_buttons());
        }
        if self.bar().has(q) {
            return find(self.bar_buttons()).filter(|b| self.enabled(*b));
        }
        None
    }
    pub fn on_panel(&self, q: P) -> bool {
        self.bar().has(q) || self.pop && self.pop_box().has(q)
    }
    /// Where on a slider `q` is, 0 to 1.
    pub fn slider_at(&self, prop: Prop, q: P) -> f32 {
        let b = self.pop_buttons();
        let Some(b) = b.iter().find(|b| b.0 == Btn::Slider(prop)) else {
            return 0.0;
        };
        let m = 8.0 * self.k;
        ((q.x - b.1.x - m) / (b.1.w - m * 2.0)).clamp(0.0, 1.0)
    }
    fn enabled(&self, b: Btn) -> bool {
        match b {
            Btn::Undo => self.hist.can(true),
            Btn::Redo => self.hist.can(false),
            Btn::Style => self.styled(),
            _ => true,
        }
    }

    fn size_text(&self) -> String {
        format!("{} × {}", self.doc.crop.w, self.doc.crop.h)
    }
    fn tag(&self) -> R {
        let (k, c, s) = (self.k, self.doc.crop, self.screen);
        let w = self.gfx.measure(&self.size_text(), FONT * k, true).x
            + self.gfx.measure(self.tx.on_clipboard, FONT * k, false).x
            + 28.0 * k;
        let h = 29.0 * k;
        let above = c.y - h - 7.0 * k;
        let bar = self.bar();
        let y = if above >= s.y + 6.0 * k && bar.y > c.y {
            above
        } else {
            (c.y + 8.0 * k).max(s.y + 6.0 * k)
        };
        let x = c.x.min(s.right() - w - 8.0 * k).max(s.x + 8.0 * k);
        r(x.round(), y.round(), w.round(), h)
    }
    /// A small panel near the pointer, `w` wide, kept on the screen.
    fn near_mouse(&self, w: f32, h: f32) -> R {
        let (k, s) = (self.k, self.screen);
        let x = (self.mouse.x + 16.0 * k).min(s.right() - w - 6.0 * k);
        let y = (self.mouse.y + 18.0 * k).min(s.bottom() - h - 6.0 * k);
        r(x.round(), y.round(), w, h)
    }
    fn hud_box(&self) -> Option<R> {
        let k = self.k;
        let w = self.gfx.measure(self.hud.as_ref()?, FONT * k, false).x;
        Some(self.near_mouse(w + 74.0 * k, 34.0 * k))
    }
    fn toast_box(&self) -> Option<R> {
        let (k, s) = (self.k, self.screen);
        let w = self.gfx.measure(self.toast.as_ref()?, FONT * k, false).x + 28.0 * k;
        Some(r(
            (s.center().x - w / 2.0).round(),
            s.y + 14.0 * k,
            w,
            38.0 * k,
        ))
    }
    fn tip_text(&self) -> Option<(String, R)> {
        let b = self.hot.filter(|_| self.tip)?;
        let all = self.bar_buttons().into_iter().chain(self.pop_buttons());
        let at = all.into_iter().find(|q| q.0 == b)?.1;
        let (kind, tx) = (self.kind(), self.tx);
        let s = match b {
            Btn::Tool(Tool::Step) => tx.tip_step.into(),
            Btn::Tool(t) => format!("{} ({})", tx.tool(t), t.key()),
            Btn::Color(i) => format!("{} ({})", tx.colors[i], i + 1),
            Btn::Style => tx.tip_style.into(),
            Btn::Undo => tx.tip_undo.into(),
            Btn::Redo => tx.tip_redo.into(),
            Btn::Save => tx.tip_save.into(),
            Btn::Done => tx.tip_done.into(),
            Btn::Opt(Prop::Kind, i) => tx.kinds(kind).get(i)?.to_string(),
            Btn::Opt(Prop::Line, i) => tx.lines[i].into(),
            Btn::Opt(_, i) => tx.fills(kind).get(i)?.to_string(),
            Btn::Slider(_) => return None,
        };
        let (k, sc) = (self.k, self.screen);
        let w = self.gfx.measure(&s, 13.0 * k, false).x + 16.0 * k;
        let x = (at.center().x - w / 2.0)
            .min(sc.right() - w - 4.0 * k)
            .max(sc.x + 4.0 * k);
        let below = at.bottom() + 9.0 * k;
        let h = 26.0 * k;
        let y = if below + h < sc.bottom() {
            below
        } else {
            at.y - h - 9.0 * k
        };
        Some((s, r(x.round(), y.round(), w, h)))
    }

    // ---------- what changed ----------

    /// The areas that look different since the last call. Everything the first time.
    pub fn damage(&mut self) -> Vec<R> {
        let k = self.k;
        let busy = self.busy();
        let mut now: Vec<(R, u64)> = vec![];
        let mut add = |b: R, state: &dyn std::fmt::Debug| {
            let mut h = DefaultHasher::new();
            format!("{state:?}").hash(&mut h);
            now.push((b, h.finish()));
        };
        let gone = R::default();
        let shadow = SHADOW * k;
        add(
            self.bar().grow(shadow),
            &(
                (self.tool, self.kind(), self.style(), self.pop, busy),
                (self.hist.can(true), self.hist.can(false), self.hot),
                TOOLS.map(|t| self.styles.get(t).kind),
            ),
        );
        add(
            if self.pop {
                self.pop_box().grow(shadow)
            } else {
                gone
            },
            &(self.kind(), self.style(), self.hot),
        );
        add(self.tag().grow(shadow), &self.size_text());
        add(
            self.hud_box().unwrap_or(gone).grow(shadow),
            &(&self.hud, self.kind(), self.style()),
        );
        add(self.toast_box().unwrap_or(gone).grow(shadow), &self.toast);
        let tip = self.tip_text();
        add(tip.as_ref().map_or(gone, |t| t.1.grow(2.0)), &tip);
        match &self.ring {
            Some(g) => add(g.bounds(k), &g.state()),
            None => add(gone, &()),
        }
        let outer =
            |i: Option<usize>| i.map_or(gone, |i| self.doc.objs[i].painted(k).grow(12.0 * k));
        let hover = self.hover.filter(|_| self.outlined());
        add(outer(hover), &hover);
        let sel = self.sel.filter(|_| self.handled());
        add(outer(sel), &sel.map(|i| &self.doc.objs[i]));
        let crop = self.tool == Tool::Crop;
        for (q, _) in self.crop_handles() {
            let q = if crop {
                r(q.x, q.y, 0.0, 0.0).grow(9.0 * k)
            } else {
                gone
            };
            add(q, &());
        }
        let typing = self.typing.as_ref().map(|t| (t.i, t.caret, t.number));
        for (i, (o, step)) in self.doc.objs.iter().zip(self.doc.numbers()).enumerate() {
            let caret = typing.filter(|t| t.0 == i);
            let area = if caret.is_some_and(|t| t.2.is_none()) {
                self.field(o)
            } else {
                o.painted(k)
            };
            add(area, &(o, step, caret));
        }

        let view = (self.doc.crop, crop);
        let old = std::mem::replace(&mut self.seen, now);
        let was = self.seen_view.replace(view);
        let all = self.frame.rect();
        let Some(was) = was.filter(|w| w.1 == crop) else {
            return vec![all];
        };
        let mut out = paint::strips(was.0, view.0, 3.0);
        for i in 0..old.len().max(self.seen.len()) {
            let (a, b) = (old.get(i), self.seen.get(i));
            if a != b {
                out.extend(a.into_iter().chain(b).map(|q| q.0));
            }
        }
        out.iter_mut().for_each(|q| *q = q.outward().meet(all));
        out.retain(|q| !q.is_empty());
        merge(&mut out);
        out
    }

    fn busy(&self) -> bool {
        self.drag.is_some() && !matches!(self.drag, Some(Drag::Slider(_)))
    }
    fn outlined(&self) -> bool {
        self.drag.is_none() && self.ring.is_none() && self.hover != self.sel
    }
    fn handled(&self) -> bool {
        !matches!(self.drag, Some(Drag::New { .. }))
    }

    // ---------- painting ----------

    pub fn paint(&self, cv: &mut Canvas, area: R) {
        let (k, crop) = (self.k, self.doc.crop);
        let cropping = self.tool == Tool::Crop;
        paint::backdrop(cv, &self.frame, area, crop, if cropping { 141 } else { 87 });
        cv.draw(area, |cv| {
            let text = self.typing.as_ref().filter(|t| t.number.is_none());
            let skip = text.map(|t| t.i);
            cv.clip(crop, |cv| {
                paint::objects(cv, &self.frame, &self.doc, skip, k);
            });
            cv.frame(crop.grow(0.5), 1.0, 0xffffff, 1.0);
            if cropping {
                for (q, _) in self.crop_handles() {
                    self.knob(cv, q, false);
                }
            } else {
                self.paint_hover(cv);
                self.paint_selection(cv);
            }
            self.paint_typing(cv);
            self.paint_tag(cv);
            let bar = self.bar().grow(SHADOW * k);
            if cv.shows(bar) {
                cv.group(bar, if self.busy() { 0.25 } else { 1.0 }, |cv| {
                    self.paint_bar(cv)
                });
            }
            if self.pop {
                self.paint_pop(cv);
            }
            if let (Some(s), Some(b)) = (&self.hud, self.hud_box()) {
                cv.panel(b, 12.0 * k, k);
                self.sample(cv, r(b.x + 8.0 * k, b.y, 46.0 * k, b.h));
                let at = p(b.x + 62.0 * k, b.center().y);
                cv.label(s, at, FONT * k, false, Align::Left, INK);
            }
            if let Some((s, b)) = self.tip_text() {
                cv.round(b, 6.0 * k, INK, 1.0);
                cv.label(&s, b.center(), 13.0 * k, false, Align::Center, 0xffffff);
            }
            self.paint_ring(cv);
            if let (Some(s), Some(b)) = (&self.toast, self.toast_box()) {
                cv.panel(b, 12.0 * k, k);
                cv.round(b, 12.0 * k, INK, 1.0);
                cv.label(s, b.center(), FONT * k, false, Align::Center, 0xffffff);
            }
        });
    }

    fn knob(&self, cv: &Canvas, q: P, small: bool) {
        let k = self.k;
        let rad = if small { 3.5 } else { 6.0 } * k;
        cv.dot(q, rad + 0.75 * k, INK, if small { 0.55 } else { 1.0 });
        cv.dot(q, rad - 0.75 * k, 0xffffff, 1.0);
    }

    fn paint_hover(&self, cv: &Canvas) {
        let Some(i) = self.hover.filter(|_| self.outlined()) else {
            return;
        };
        let (k, o) = (self.k, &self.doc.objs[i]);
        let halo = |pts: &[P], closed, w| {
            cv.stroke(pts, closed, w, SOLID, true, k, BLUE, 0.5);
        };
        match &o.geo {
            Geo::Path(n) => halo(&crate::spline::spline(n), false, o.px(k) + 7.0 * k),
            Geo::Box(a, b) if o.tool == Tool::Shape => {
                let w = o.px(k) * 0.62 + 6.0 * k;
                halo(&outline(o.style.kind, R::span(*a, *b)), true, w);
            }
            _ => halo(&o.bounds(k).grow(3.0 * k).corners(), true, 3.0 * k),
        }
    }

    fn paint_selection(&self, cv: &Canvas) {
        let Some(i) = self.sel.filter(|_| self.handled()) else {
            return;
        };
        let (k, o) = (self.k, &self.doc.objs[i]);
        if !matches!(o.geo, Geo::Path(_)) {
            let b = o.bounds(k).grow(3.0 * k);
            cv.frame(b, k.max(1.0), 0xffffff, 0.8);
            cv.stroke(&b.corners(), true, k.max(1.0), DASHED, false, k, INK, 1.0);
        }
        let (main, mid) = o.handles();
        mid.iter().for_each(|q| self.knob(cv, *q, true));
        main.iter().for_each(|q| self.knob(cv, *q, false));
    }

    /// The field shown while typing a text annotation.
    fn field(&self, o: &Obj) -> R {
        let k = self.k;
        match &o.geo {
            Geo::Text(q, _, s) => r(q.x, q.y, s.x.max(46.0 * k) + 14.0 * k, s.y).grow(4.0 * k),
            _ => R::default(),
        }
    }

    fn paint_typing(&self, cv: &Canvas) {
        let Some(t) = &self.typing else { return };
        let (k, o) = (self.k, &self.doc.objs[t.i]);
        if let Some(selected) = t.number {
            return self.paint_number(cv, t.i, selected);
        }
        let Geo::Text(at, s, _) = &o.geo else {
            return;
        };
        let b = self.field(o);
        // The field already looks like the box the text will get
        let (back, ink) = paint::text_colors(o);
        cv.round(b, 3.0 * k, INK, 1.0);
        cv.round(b.grow(-k), 2.0 * k, 0xffffff, 1.0);
        cv.round(b.grow(-2.0 * k), 2.0 * k, back, 1.0);
        cv.text(s, *at, o.font(k), true, Align::Left, ink, 1.0);
        let before = &s[..t.caret];
        let line = before.rfind('\n').map_or(0, |i| i + 1);
        let one = self.gfx.measure("X", o.font(k), true).y;
        let row = before.matches('\n').count() as f32;
        let x = at.x + self.gfx.measure(&before[line..], o.font(k), true).x;
        cv.fill(r(x, at.y + row * one, (1.5 * k).round(), one), ink, 1.0);
    }

    /// A step whose number is being changed: a ring around it, and the number is selected or has a
    /// caret behind it.
    fn paint_number(&self, cv: &Canvas, i: usize, selected: bool) {
        let (k, o) = (self.k, &self.doc.objs[i]);
        let (b, rad) = (o.bounds(k), o.radius(k));
        cv.circle(b.center(), rad + 3.5 * k, 2.0 * k, INK, 1.0);
        let s = self.doc.numbers().nth(i).unwrap_or(0).to_string();
        let size = self.gfx.measure(&s, paint::step_font(&s, rad), true);
        let field = r(0.0, 0.0, size.x, size.y).shift(b.center() - size * 0.5);
        let ink = paint::on(o.style.color);
        if selected {
            cv.round(field.grow(k), 2.0 * k, ink, 0.3);
        } else {
            let y = field.center().y - rad * 0.55;
            cv.fill(
                r(field.right() + k, y, (1.5 * k).round(), rad * 1.1),
                ink,
                1.0,
            );
        }
    }

    fn paint_tag(&self, cv: &Canvas) {
        let (k, b) = (self.k, self.tag());
        if !cv.shows(b.grow(SHADOW * k)) {
            return;
        }
        cv.panel(b, 7.0 * k, k);
        let s = self.size_text();
        let at = p(b.x + 10.0 * k, b.center().y);
        cv.label(&s, at, FONT * k, true, Align::Left, INK);
        let at = p(b.right() - 10.0 * k, b.center().y);
        cv.label(self.tx.on_clipboard, at, FONT * k, false, Align::Right, INK);
    }

    /// A short line in the current style.
    fn sample(&self, cv: &mut Canvas, b: R) {
        let (k, s) = (self.k, self.style());
        if matches!(self.kind(), Tool::Text | Tool::Step) {
            return self.small_sample(cv, b);
        }
        let has = |q| self.kind().has(q);
        let w = if has(Prop::Width) { s.width } else { 16.0 };
        let w = (w * 0.62).clamp(2.0, 14.0) * k;
        let line = if has(Prop::Line) { s.line } else { SOLID };
        let (x, y) = (6.0 * k, b.center().y);
        let pts = [p(b.x + x, y), p(b.right() - x, y)];
        let a = if self.styled() { s.opacity } else { 0.3 };
        // Dashes shrink with the width here, so several fit
        let dash = if line == SOLID { k } else { k * 0.5 };
        let w = if line == SOLID { w } else { w.min(4.0 * k) };
        cv.stroke(&pts, false, w, line, true, dash, s.color, a);
    }

    /// The real thing, smaller: letters for text and a badge for steps.
    fn small_sample(&self, cv: &mut Canvas, b: R) {
        let (tool, mut style) = (self.kind(), self.style());
        // The largest ones would not fit
        style.width = style.width.min(11.0);
        let geo = Geo::At(b.center());
        let mut o = Obj { tool, style, geo };
        let mut k = self.k * 0.5;
        if tool == Tool::Text {
            k = self.k * 0.55;
            let size = self.gfx.measure("Aa", o.font(k), true);
            let at = (b.center() - size * 0.5).round();
            o.geo = Geo::Text(at, "Aa".into(), size);
        }
        paint::object(cv, &self.frame, &o, 1, k);
    }

    fn paint_bar(&self, cv: &mut Canvas) {
        let k = self.k;
        cv.panel(self.bar(), 12.0 * k, k);
        for (id, b) in self.bar_buttons() {
            let c = b.center();
            let hot = self.hot == Some(id);
            let on = match id {
                Btn::Tool(t) => t == self.tool,
                Btn::Style => self.pop,
                _ => false,
            };
            let a = if self.enabled(id) { 1.0 } else { 0.3 };
            if on && id != Btn::Style {
                cv.round(b, 8.0 * k, INK, 1.0);
            } else if (hot || on) && id != Btn::Done {
                cv.round(b, 8.0 * k, SOFT, 1.0);
            }
            match id {
                Btn::Tool(t) => {
                    let ink = if on { 0xffffff } else { INK };
                    let icon = match t {
                        Tool::Arrow | Tool::Shape => Self::kind_icon(t, self.styles.get(t).kind),
                        _ => icons::tool(t),
                    };
                    icons::draw(cv, icon, c - p(0.0, 7.0 * k), k * 0.83, ink, 1.0);
                    let sub = if on { 0xc6d3d0 } else { MUTE };
                    let key = t.key().to_string();
                    let at = c + p(0.0, 13.0 * k);
                    cv.label(&key, at, 12.0 * k, false, Align::Center, sub);
                    if t.has(Prop::Kind) {
                        let q = p(b.right() - 4.0 * k, b.bottom() - 5.0 * k);
                        let s = 5.0 * k;
                        cv.fill_poly(&[q, q - p(s, 0.0), q - p(0.0, s)], ink, 0.7);
                    }
                }
                Btn::Color(i) => {
                    let color = COLORS[i];
                    if self.styled() && self.style().color == color {
                        cv.dot(c, 13.0 * k, INK, 1.0);
                        cv.dot(c, 11.0 * k, 0xffffff, 1.0);
                    }
                    cv.dot(c, 9.0 * k, color, 1.0);
                }
                Btn::Style => {
                    self.sample(cv, r(b.x + 8.0 * k, b.y, 34.0 * k, b.h));
                    let at = p(b.right() - 13.0 * k, c.y);
                    icons::draw(cv, icons::CHEVRON, at, k * 0.8, INK, a);
                }
                Btn::Undo => icons::draw(cv, icons::UNDO, c, k * 0.83, INK, a),
                Btn::Redo => icons::draw(cv, icons::REDO, c, k * 0.83, INK, a),
                Btn::Save => cv.label(self.tx.save, c, FONT * k, true, Align::Center, INK),
                Btn::Done => {
                    cv.round(b, 8.0 * k, if hot { 0x2c423d } else { INK }, 1.0);
                    cv.label(self.tx.done, c, FONT * k, true, Align::Center, 0xffffff);
                }
                _ => {}
            }
        }
    }

    fn paint_pop(&self, cv: &Canvas) {
        let (k, b) = (self.k, self.pop_box());
        cv.panel(b, 12.0 * k, k);
        let mut y = b.y + 10.0 * k;
        for (name, _, opts) in self.pop_rows() {
            let h = if opts == 0 { 32.0 } else { 36.0 } * k;
            let at = p(b.x + 12.0 * k, y + h / 2.0);
            cv.label(name, at, FONT * k, false, Align::Left, MUTE);
            y += h + 6.0 * k;
        }
        for (id, q) in self.pop_buttons() {
            match id {
                Btn::Opt(prop, i) => {
                    let on = self.get(prop) == i as f32;
                    if on {
                        cv.round(q, 8.0 * k, INK, 1.0);
                    } else if self.hot == Some(id) {
                        cv.round(q, 8.0 * k, SOFT, 1.0);
                    }
                    let icon = match prop {
                        Prop::Kind => Self::kind_icon(self.kind(), i),
                        Prop::Line => icons::LINE_ICONS[i],
                        _ => icons::FILL_ICONS[i],
                    };
                    let ink = if on { 0xffffff } else { INK };
                    icons::draw(cv, icon, q.center(), k * 0.92, ink, 1.0);
                }
                Btn::Slider(prop) => {
                    let v = self.get(prop);
                    let (t, s) = if prop == Prop::Width {
                        ((v - 2.0) / 22.0, format!("{}", self.kind().size(v).round()))
                    } else {
                        ((v - 0.1) / 0.9, format!("{:.0}%", v * 100.0))
                    };
                    let m = 8.0 * k;
                    let y = q.center().y;
                    let x = q.x + m + (q.w - m * 2.0) * t;
                    let track = r(q.x + m, y - 2.0 * k, q.w - m * 2.0, 4.0 * k);
                    cv.round(track, 2.0 * k, 0xc3cfcc, 1.0);
                    cv.round(r(track.x, track.y, x - track.x, track.h), 2.0 * k, INK, 1.0);
                    cv.dot(p(x, y), 8.0 * k, INK, 1.0);
                    let at = p(b.right() - 14.0 * k, y);
                    cv.label(&s, at, FONT * k, false, Align::Right, INK);
                }
                _ => {}
            }
        }
    }
}
