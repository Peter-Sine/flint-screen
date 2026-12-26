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
