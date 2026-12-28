//! The little window after a screenshot, with made-up input.
mod common;
use common::*;
use flint_screen::canvas::*;
use flint_screen::chip::*;
use flint_screen::geom::*;
use flint_screen::image::Image;
use flint_screen::lang::*;

const SCREEN: R = R {
    x: 0.0,
    y: 0.0,
    w: 1280.0,
    h: 800.0,
};

fn chip(lang: Lang, k: f32, video: bool, near: P) -> Chip {
    let gfx = Gfx::new().unwrap();
    let tx = lang.texts();
    let (w, h) = (640, 360);
    let px = vec![0xff35605f; w * h];
    let says = Says {
        title: tx.copied,
        size: if video { "0:34, 2.4 MB" } else { "640 × 360" },
        main: if video { tx.play } else { tx.edit },
        save: !video,
    };
    Chip::new(&gfx, tx, Some(Image { w, h, px }), says, near, (SCREEN, k))
}
/// The parts along the middle, from left to right, and how wide they are.
fn parts(c: &Chip) -> Vec<(Part, usize)> {
    let a = c.area;
    let mut out: Vec<(Part, usize)> = vec![];
    for x in 0..a.w as usize {
        let q = p(a.x + x as f32 + 0.5, a.center().y);
        let part = c.part_at(q).expect("every pixel does something");
        match out.last_mut() {
            Some(l) if l.0 == part => l.1 += 1,
            _ => out.push((part, 1)),
        }
    }
    out
}

#[test]
fn every_part_can_be_hit() {
    for lang in LANGS {
        for k in [1.0, 1.25, 2.0] {
            let c = chip(lang, k, false, p(300.0, 300.0));
            let all = parts(&c);
            let order: Vec<_> = all.iter().map(|q| q.0).collect();
            assert_eq!(order, [Part::Main, Part::Save, Part::Main, Part::Close]);
            assert!(all.iter().all(|q| q.1 as f32 >= 32.0 * k), "{all:?}");
            // A video is not saved as another file
            let c = chip(lang, k, true, p(300.0, 300.0));
            let order: Vec<_> = parts(&c).iter().map(|q| q.0).collect();
            assert_eq!(order, [Part::Main, Part::Close]);
        }
    }
}

#[test]
fn close_reaches_the_corner() {
    let c = chip(Lang::English, 1.0, false, p(300.0, 300.0));
    let a = c.area;
    assert_eq!(c.part_at(p(a.right() - 1.0, a.y + 1.0)), Some(Part::Close));
    assert_eq!(c.part_at(p(a.right() + 1.0, a.y + 1.0)), None);
}

#[test]
fn stays_on_the_screen_above_the_taskbar() {
    for near in [p(0.0, 0.0), p(1279.0, 799.0), p(1279.0, 0.0)] {
        let a = chip(Lang::Russian, 1.0, false, near).area;
        assert!(a.x >= 8.0 && a.y >= 8.0, "{a:?}");
        assert!(a.right() <= 1272.0 && a.bottom() <= 744.0, "{a:?}");
    }
}

#[test]
fn repaints_exactly_when_it_looks_different() {
    let mut c = chip(Lang::English, 1.0, false, p(300.0, 300.0));
    let mut cv = Canvas::new(&Gfx::new().unwrap(), c.area).unwrap();
    c.paint(&mut cv);
    let mut before = pixels(&mut cv);
    let (y, left) = (c.area.center().y, c.area.x);
    let steps = (0..c.area.w as i32).step_by(5);
    let mut seen = 0;
    for x in steps.map(|x| Some(p(left + x as f32, y))).chain([None]) {
        let says = c.moved(x);
        c.paint(&mut cv);
        let now = pixels(&mut cv);
        assert_eq!(says, now != before, "at {x:?}");
        seen += usize::from(says);
        before = now;
    }
    // On the text, save, Edit, close, and away
    assert_eq!(seen, 5);
}

/// For a person to look at.
#[test]
fn render() {
    let all: Vec<Chip> = [(1.0, false), (1.0, true), (1.5, false)]
        .into_iter()
        .flat_map(|(k, video)| LANGS.map(|l| (l, k, video)))
        .enumerate()
        .map(|(i, (l, k, video))| {
            let near = p(6.0 + 560.0 * (i % 2) as f32, 6.0 + 100.0 * (i / 2) as f32);
            let mut c = chip(l, k, video, near);
            let over = [None, Some(Part::Save), Some(Part::Close)][i % 3];
            let a = c.area;
            let at = (0..a.w as i32).map(|x| p(a.x + x as f32, a.center().y));
            let q = at.into_iter().find(|q| over == c.part_at(*q));
            c.moved(q);
            c
        })
        .collect();
    let area = r(0.0, 0.0, 1120.0, 340.0);
    let mut cv = Canvas::new(&Gfx::new().unwrap(), area).unwrap();
    cv.draw(area, |cv| cv.fill(area, 0x8aa39e, 1.0));
    std::fs::create_dir_all("shots").unwrap();
    for c in &all {
        let mut one = Canvas::new(&Gfx::new().unwrap(), c.area).unwrap();
        c.paint(&mut one);
        cv.put(&one.image(), p(c.area.x, c.area.y));
    }
    cv.save_png("shots/10-little-window.png").unwrap();
}
