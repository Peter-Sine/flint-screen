//! The little window after a screenshot or a video: that it was copied, and what can be done next.
//! Like the editor it never touches a window, so tests can drive it.

use crate::canvas::*;
use crate::geom::*;
use crate::icons;
use crate::image::Image;
use crate::lang::Texts;
use crate::model::*;

const FONT: f32 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Save,
    /// Edit or play: the button, and everything around the others.
    Main,
    Close,
}

/// What it says.
pub struct Says<'a> {
    pub title: &'a str,
    pub size: &'a str,
    /// On the button.
    pub main: &'a str,
    /// Only pictures can be saved as another file.
    pub save: bool,
}

pub struct Chip {
    pub area: R,
    k: f32,
    tx: &'static Texts,
    picture: Image,
    title: String,
    size: String,
    main: String,
    save_button: Option<R>,
    main_button: R,
    close_button: R,
    hot: Option<Part>,
}

impl Chip {
    /// Next to `near`, on the screen `screen`.
    pub fn new(
        gfx: &Gfx,
        tx: &'static Texts,
        picture: Option<Image>,
        says: Says,
        near: P,
        (screen, k): (R, f32),
    ) -> Chip {
        let picture = picture.map_or_else(Image::default, |i| i.shrink(96.0 * k, 54.0 * k));
        let (tw, th) = (picture.w as f32, picture.h as f32);
        let wide = |s: &str, bold| gfx.measure(s, FONT * k, bold).x;
        let mut text = wide(says.title, true).max(wide(says.size, false));
        if says.save {
            // Shown instead of the size
            text = text.max(wide(tx.save, false));
        }
        let button = wide(says.main, true) + 28.0 * k;
        let save = if says.save { 42.0 * k } else { 0.0 };
        let left = 8.0 * k + tw + 10.0 * k + text + 14.0 * k;
        let w = (left + save + button + 6.0 * k + 32.0 * k + 6.0 * k).ceil();
        let h = (th + 16.0 * k).max(56.0 * k).ceil();
        let x = (near.x + 14.0 * k)
            .min(screen.right() - w - 8.0 * k)
            .max(screen.x + 8.0 * k);
        // Above the taskbar
        let y = (near.y + 14.0 * k)
            .min(screen.bottom() - h - 56.0 * k)
            .max(screen.y + 8.0 * k);
        let area = r(x.round(), y.round(), w, h);
        let top = area.center().y - 20.0 * k;
        let at = |x: f32, w: f32| r(area.x + x, top, w, 40.0 * k);
        Chip {
            area,
            k,
            tx,
            picture,
            title: says.title.into(),
            size: says.size.into(),
            main: says.main.into(),
            save_button: says.save.then(|| at(left, 40.0 * k)),
            main_button: at(left + save, button),
            close_button: r(area.right() - 38.0 * k, top, 32.0 * k, 40.0 * k),
            hot: None,
        }
    }

    pub fn part_at(&self, q: P) -> Option<Part> {
        // Up to the edges, so that nothing close to the cross opens the editor
        if !self.area.has(q) {
            None
        } else if q.x >= self.close_button.x {
            Some(Part::Close)
        } else if self.save_button.is_some_and(|b| b.has(q)) {
            Some(Part::Save)
        } else {
            Some(Part::Main)
        }
    }
    /// The pointer moved, or left with None. Whether it looks different now.
    pub fn moved(&mut self, q: Option<P>) -> bool {
        let hot = q.and_then(|q| self.part_at(q));
        std::mem::replace(&mut self.hot, hot) != hot
    }

    pub fn paint(&self, cv: &mut Canvas) {
        let (k, area) = (self.k, self.area);
        let hot = |p| self.hot == Some(p);
        let (tw, th) = (self.picture.w as f32, self.picture.h as f32);
        cv.draw(area, |cv| {
            cv.fill(area, 0xffffff, 1.0);
            let x = area.x + 8.0 * k + tw + 10.0 * k;
            let at = |dy: f32| p(x, area.center().y + dy * k);
            cv.label(&self.title, at(-10.0), FONT * k, true, Align::Left, INK);
            // The icon alone doesn't say that it asks where
            let below = if hot(Part::Save) {
                self.tx.save
            } else {
                &self.size
            };
            cv.label(below, at(10.0), FONT * k, false, Align::Left, 0x53625f);
            let icon = |icon, b: R, on: bool, c| {
                if on {
                    cv.round(b, 8.0 * k, 0xedf2f1, 1.0);
                }
                icons::draw(
                    cv,
                    icon,
                    b.center(),
                    k * 0.83,
                    if on { INK } else { c },
                    1.0,
                );
            };
            if let Some(b) = self.save_button {
                icon(icons::SAVE, b, hot(Part::Save), INK);
            }
            icon(icons::CLOSE, self.close_button, hot(Part::Close), 0x53625f);
            let (b, c) = (self.main_button, self.main_button.center());
            let ink = if hot(Part::Main) { 0x2c423d } else { INK };
            cv.round(b, 8.0 * k, ink, 1.0);
            cv.label(&self.main, c, FONT * k, true, Align::Center, 0xffffff);
        });
        let at = p(area.x + 8.0 * k, area.center().y - th / 2.0).round();
        if self.picture.w > 0 {
            cv.put(&self.picture, at);
        }
    }
}
