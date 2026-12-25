//! A made-up screen and helpers for driving the editor.
#![allow(dead_code)]
use flint_screen::canvas::*;
use flint_screen::editor::*;
use flint_screen::geom::*;
use flint_screen::lang::*;
use flint_screen::model::*;
use std::rc::Rc;

pub const NONE: Mods = Mods {
    shift: false,
    ctrl: false,
};
pub const SHIFT: Mods = Mods {
    shift: true,
    ctrl: false,
};
pub const CTRL: Mods = Mods {
    shift: false,
    ctrl: true,
};

pub fn frame(gfx: &Rc<Gfx>, w: f32, h: f32) -> Rc<Frame> {
    let mut cv = Canvas::new(gfx, r(0.0, 0.0, w, h)).unwrap();
    cv.draw(r(0.0, 0.0, w, h), |cv| {
        cv.fill(r(0.0, 0.0, w, h), 0x35605f, 1.0);
        cv.fill(r(100.0, 80.0, w * 0.6, h * 0.65), 0xffffff, 1.0);
        cv.text(
            "Checkout service",
            p(130.0, 100.0),
            26.0,
            true,
            Align::Left,
            INK,
            1.0,
        );
        for i in 0..9 {
            let y = 160.0 + i as f32 * 34.0;
            cv.fill(r(100.0, y, w * 0.6, 1.0), 0xd5dedc, 1.0);
            let s = "p95 latency   1,840 ms   someone@example.com";
            cv.text(s, p(130.0, y + 7.0), 15.0, false, Align::Left, INK, 1.0);
        }
    });
    let mut px = Vec::new();
    cv.rows(cv.rect(), |_, _, row| px.extend_from_slice(row));
    Rc::new(Frame {
        w: w as usize,
        h: h as usize,
        origin: p(0.0, 0.0),
        px,
    })
}

pub fn editor() -> Editor {
    scaled(1.0)
}
pub fn scaled(k: f32) -> Editor {
    speaking(Lang::English, k)
}
pub fn speaking(lang: Lang, k: f32) -> Editor {
    let tx = lang.texts();
    let gfx = Gfx::new().unwrap();
    let screen = r(0.0, 0.0, 1280.0, 800.0);
    let doc = Doc {
        crop: r(100.0, 80.0, 768.0, 520.0),
        objs: vec![],
    };
    Editor::new(&gfx, tx, frame(&gfx, 1280.0, 800.0), doc, screen, k)
}

pub fn drag(e: &mut Editor, pts: &[P], m: Mods) {
    e.down(pts[0], false, m);
    for s in pts.windows(2) {
        for i in 1..=8 {
            e.moved(s[0].lerp(s[1], i as f32 / 8.0), m);
        }
    }
    e.up(pts[pts.len() - 1], false);
}
pub fn click(e: &mut Editor, q: P) {
    e.moved(q, NONE);
    e.down(q, false, NONE);
    e.up(q, false);
}
pub fn key(e: &mut Editor, c: char) {
    e.key(c as u16, NONE, false);
}
pub fn write(e: &mut Editor, s: &str) {
    s.chars().for_each(|c| e.char(c));
}
pub fn shot(e: &Editor, name: &str) {
    let all = e.frame.rect();
    let mut cv = Canvas::new(&e.gfx, all).unwrap();
    e.paint(&mut cv, all);
    std::fs::create_dir_all("shots").unwrap();
    cv.save_png(&format!("shots/{name}.png")).unwrap();
}
pub fn pixels(cv: &mut Canvas) -> Vec<u32> {
    let mut v = vec![];
    cv.rows(cv.rect(), |_, _, row| v.extend_from_slice(row));
    v
}
