mod common;
use common::*;
use flint_screen::canvas::*;
use flint_screen::clip;
use flint_screen::editor::Cursor;
use flint_screen::geom::*;
use flint_screen::lang::*;
use flint_screen::select::Select;

fn select(gfx: &std::rc::Rc<Gfx>) -> Select {
    let f = frame(gfx, 1280.0, 800.0);
    let windows = vec![r(50.0, 50.0, 300.0, 200.0), r(100.0, 100.0, 700.0, 500.0)];
    let tx = Lang::English.texts();
    let screen = r(0.0, 0.0, 1280.0, 800.0);
    Select::new(gfx, tx, f, windows, (screen, 1.0), p(640.0, 400.0))
}

#[test]
fn a_click_on_the_switch_chooses_video_and_nothing_else() {
    let gfx = Gfx::new().unwrap();
    let mut s = select(&gfx);
    let (picture, video) = (p(600.0, 37.0), p(700.0, 37.0));
    for (at, want) in [(video, true), (video, true), (picture, false)] {
        s.down(at);
        assert_eq!((s.up(at), s.video), (None, want));
        assert_eq!(s.cursor(), Cursor::Hand);
    }
    // While dragging it is not in the way
    s.down(p(300.0, 300.0));
    s.moved(video);
    assert_eq!(s.cursor(), Cursor::Hidden);
    assert_eq!(s.up(video), Some(r(300.0, 37.0, 401.0, 264.0)));
    assert!(!s.video);
}

#[test]
fn click_takes_the_front_window_and_drag_takes_the_area() {
    let mut s = select(&Gfx::new().unwrap());
    let q = p(120.0, 120.0);
    s.down(q);
    s.moved(q + p(3.0, 2.0));
    assert_eq!(s.up(q + p(3.0, 2.0)), Some(r(50.0, 50.0, 300.0, 200.0)));

    let mut s = select(&Gfx::new().unwrap());
    s.moved(p(1200.0, 700.0));
    assert_eq!(
        s.area(),
        r(0.0, 0.0, 1280.0, 800.0),
        "no window: the monitor"
    );
    // Backwards, to the very corner: the last pixels are included
    s.down(p(1279.0, 799.0));
    s.moved(p(1000.0, 600.0));
    assert_eq!(s.up(p(1000.0, 600.0)), Some(r(1000.0, 600.0, 280.0, 200.0)));
    let mut idle = select(&Gfx::new().unwrap());
    assert_eq!(idle.up(q), None, "a release without a press");
}

#[test]
fn only_what_changed_is_repainted() {
    let gfx = Gfx::new().unwrap();
    let mut s = select(&gfx);
    let all = s.frame.rect();
    let mut cv = Canvas::new(&gfx, all).unwrap();
    let path = [
        (120, 120),
        (130, 140),
        (600, 300),
        (1270, 790),
        (5, 5),
        (700, 20),
        (600, 30),
        (30, 700),
    ];
    for round in 0..3 {
        for (i, (x, y)) in path.into_iter().enumerate() {
            s.moved(p(x as f32, y as f32));
            if round == 1 && i == 1 {
                s.down(s.mouse);
            }
            // As with the key, at a different place each time
            if round == 2 && i % 2 == 0 {
                s.video = !s.video;
            }
            s.damage().iter().for_each(|q| s.paint(&mut cv, *q));
            let mut fresh = Canvas::new(&gfx, all).unwrap();
            s.paint(&mut fresh, all);
            let (a, b) = (pixels(&mut cv), pixels(&mut fresh));
            let bad = (a.iter().zip(&b))
                .filter(|(a, b)| {
                    (0..3).any(|i| ((*a >> (i * 8)) & 255).abs_diff((*b >> (i * 8)) & 255) > 24)
                })
                .count();
            assert_eq!(bad, 0, "round {round} step {i}");
        }
    }
    cv.save_png("shots/7-select.png").unwrap();
    let mut s = select(&gfx);
    s.video = true;
    s.moved(p(300.0, 420.0));
    s.paint(&mut cv, all);
    cv.save_png("shots/7-select-video.png").unwrap();
}

#[test]
fn the_cross_is_seen_on_every_color() {
    let gfx = Gfx::new().unwrap();
    let light = |c: u32| ((c >> 8) & 255) as i32;
    for color in [0xffffff, 0xf4f4f4, 0x808080, 0x202020, 0x000000] {
        let mut s = select(&gfx);
        let mut f = Frame {
            w: s.frame.w,
            h: s.frame.h,
            origin: s.frame.origin,
            px: s.frame.px.clone(),
        };
        f.px.fill(0xff000000 | color);
        s.frame = std::rc::Rc::new(f);
        s.moved(p(400.0, 300.0));
        let mut cv = Canvas::new(&gfx, s.frame.rect()).unwrap();
        s.paint(&mut cv, s.frame.rect());
        let px = pixels(&mut cv);
        let at = |x: usize, y: usize| light(px[y * 1280 + x]);
        // In the bright window under the pointer, and in the dark around it
        for v in [150, 700] {
            let lines: [[i32; 5]; 2] = [
                std::array::from_fn(|i| at(398 + i, v)),
                std::array::from_fn(|i| at(v, 298 + i)),
            ];
            for l in lines {
                let seen = l[1..4].iter().map(|c| (c - l[0]).abs()).max().unwrap();
                assert!(seen > 60, "{color:06x} at {v}: {l:?}");
                assert_eq!(l[0], l[4], "no wider than three pixels");
                assert!(l[2] > l[1] && l[1] == l[3], "bright in the middle: {l:?}");
            }
        }
        if color == 0xffffff {
            cv.save_png("shots/7-select-white.png").unwrap();
        }
    }
}

#[test]
fn clipboard_bitmap_is_upside_down_bgr() {
    let gfx = Gfx::new().unwrap();
    let mut cv = Canvas::new(&gfx, r(0.0, 0.0, 3.0, 2.0)).unwrap();
    cv.draw(r(0.0, 0.0, 3.0, 2.0), |cv| {
        cv.fill(r(0.0, 0.0, 3.0, 2.0), 0x112233, 1.0);
        cv.fill(r(0.0, 0.0, 1.0, 1.0), 0xff8000, 1.0);
    });
    let d = clip::dib(&mut cv);
    assert_eq!(d.len(), 40 + 12 * 2);
    assert_eq!(&d[40..43], &[0x33, 0x22, 0x11]);
    assert_eq!(&d[52..55], &[0x00, 0x80, 0xff], "the top row comes last");
}
