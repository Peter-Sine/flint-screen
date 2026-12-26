use flint_screen::canvas::*;
use flint_screen::editor::{Mods, vk};
use flint_screen::geom::*;
use flint_screen::image::Image;
use flint_screen::lang::*;
use flint_screen::recent::*;
use flint_screen::shelf::*;
use std::path::PathBuf;

static EN: &Texts = Lang::English.texts();
const NONE: Mods = Mods {
    shift: false,
    ctrl: false,
};

fn entries(n: usize) -> Vec<Entry> {
    (0..n)
        .map(|i| Entry {
            name: format!("FlintScreen 2026-12-25 1000{:02}", 99 - i),
            when: ["14:32", "Yesterday 09:05", "23 Dec 14:32"][i % 3].into(),
            size: (1200 + i as u32, 800),
            // One in five
            video: (i % 5 == 2).then_some((34 + 700 * i as u64, 2_400_000 * (1 + i as u64))),
        })
        .collect()
}
fn shelf(n: usize) -> Shelf {
    let screen = r(0.0, 0.0, 1920.0, 1080.0);
    let gfx = Gfx::new().unwrap();
    Shelf::new(
        &gfx,
        EN,
        entries(n),
        screen,
        1.0,
        screen.center(),
        "PrtSc".into(),
    )
}

#[test]
fn keys_reach_every_screenshot() {
    let mut s = shelf(50);
    assert_eq!(
        s.key(vk::ENTER, NONE),
        Some(Act::Copy),
        "the newest is ready"
    );
    for _ in 0..60 {
        s.key(vk::RIGHT, NONE);
    }
    assert_eq!(s.sel, 49);
    s.key(vk::UP, NONE);
    assert_eq!(s.sel, 45);
    // Down into a shorter last row lands on its end
    s.key(vk::LEFT, NONE);
    s.key(vk::RIGHT, NONE);
    s.key(vk::HOME, NONE);
    for _ in 0..3 {
        s.key(vk::RIGHT, NONE);
    }
    for _ in 0..20 {
        s.key(vk::DOWN, NONE);
    }
    assert_eq!(s.sel, 49);
    assert_eq!(s.key(b'E'.into(), NONE), Some(Act::Edit));
    // A video is played instead
    s.key(vk::LEFT, NONE);
    s.key(vk::LEFT, NONE);
    assert_eq!(s.key(b'E'.into(), NONE), Some(Act::Open));
    assert_eq!(s.key(b'O'.into(), NONE), Some(Act::Open));
    assert_eq!(s.key(vk::ESC, NONE), Some(Act::Close));
}

#[test]
fn pointer_wheel_and_delete() {
    let mut s = shelf(30);
    let first = p(s.area.x + 60.0, s.area.y + 100.0);
    assert_eq!(s.press(first), Some(Act::Copy));
    s.wheel(-2.0, first);
    assert_eq!(s.sel, 8);
    s.wheel(-99.0, first);
    s.wheel(99.0, p(0.0, 0.0));
    assert!(s.sel < 12);
    assert_eq!(s.press(p(s.area.x + 2.0, s.area.y + 2.0)), None);
    for left in (0..30).rev() {
        s.key(vk::END, NONE);
        s.drop_selected();
        assert_eq!(s.len(), left);
    }
    // Empty: nothing to act on, and nothing breaks
    s.drop_selected();
    s.wheel(1.0, first);
    assert_eq!((s.key(vk::ENTER, NONE), s.press(first)), (None, None));
    assert!(s.name().is_none());
}

#[test]
fn render() {
    let gfx = Gfx::new().unwrap();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("shelf");
    let _ = std::fs::remove_dir_all(&dir);
    let store = Store::new(dir, 50);
    let list = entries(30);
    for (i, e) in list.iter().enumerate() {
        let (w, h) = [(1200, 800), (300, 900), (1600, 200), (90, 40)][i % 4];
        let b = r(0.0, 0.0, w as f32, h as f32);
        let mut cv = Canvas::new(&gfx, b).unwrap();
        cv.draw(b, |cv| {
            cv.fill(b, [0xffffff, 0x35605f, 0xfff3b0][i % 3], 1.0);
            cv.text(
                "Text",
                p(20.0, 5.0),
                h as f32 / 5.0,
                true,
                Align::Left,
                0x1769e0,
                1.0,
            );
        });
        let image: Image = cv.image();
        store.save(Shot {
            name: e.name.clone(),
            image,
            work: None,
            thumb: thumb_size(1.0),
        });
    }
    store.flush();
    std::fs::create_dir_all("shots").unwrap();
    for (n, file, lang) in [
        (30, "10-recent", Lang::English),
        (0, "11-recent-empty", Lang::English),
        (30, "10-recent-ru", Lang::Russian),
        (0, "11-recent-empty-ru", Lang::Russian),
    ] {
        let screen = r(0.0, 0.0, 1920.0, 1080.0);
        let mut s = Shelf::new(
            &gfx,
            lang.texts(),
            entries(n),
            screen,
            1.0,
            screen.center(),
            "PrtSc".into(),
        );
        s.key(vk::RIGHT, NONE);
        if lang == Lang::Russian {
            // A video this time
            s.key(vk::RIGHT, NONE);
        }
        s.deleted = usize::from(n > 0);
        s.load(&store);
        let mut cv = Canvas::new(&gfx, s.area).unwrap();
        s.paint(&mut cv);
        cv.save_png(&format!("shots/{file}.png")).unwrap();
    }
}

#[test]
fn opens_at_the_pointer_and_stays_on_the_screen() {
    let gfx = Gfx::new().unwrap();
    // A second monitor to the left, with its taskbar already taken off
    let screen = r(-1920.0, 0.0, 1920.0, 1032.0);
    for k in [1.0, 1.5, 3.0] {
        for n in [0, 1, 5, 50] {
            let open = |q| Shelf::new(&gfx, EN, entries(n), screen, k, q, "PrtSc".into());
            for x in [-1920.0, -1500.0, -900.0, -200.0, -1.0] {
                for y in [0.0, 300.0, 700.0, 1060.0] {
                    let a = open(p(x, y)).area;
                    assert_eq!(a.meet(screen), a, "scale {k}, {n} shots, pointer {x} {y}");
                }
            }
            // Clicking the tray, on the taskbar in the corner: right above it
            let a = open(p(-150.0, 1060.0)).area;
            assert!(screen.right() - a.right() <= 8.0 * k + 1.0);
            assert!(screen.bottom() - a.bottom() <= 8.0 * k + 1.0);
        }
    }
    // With room, a click without moving copies the newest
    let q = p(-1500.0, 200.0);
    let mut s = Shelf::new(&gfx, EN, entries(30), screen, 1.0, q, "PrtSc".into());
    assert_eq!((s.press(q), s.sel), (Some(Act::Copy), 0));
}

#[test]
fn undo_is_offered_only_after_deleting() {
    let ctrl = Mods {
        shift: false,
        ctrl: true,
    };
    let mut s = shelf(5);
    let find = |s: &mut Shelf| {
        let x = (0..s.area.w as i32).map(|x| p(s.area.x + x as f32, s.area.y + 24.0));
        x.collect::<Vec<_>>()
            .into_iter()
            .find(|q| s.press(*q) == Some(Act::Undo))
    };
    assert_eq!((find(&mut s), s.key(b'Z'.into(), ctrl)), (None, None));
    let before = s.state();
    s.deleted = 1;
    assert!(s.state() != before, "has to be painted");
    assert!(find(&mut s).is_some());
    assert_eq!(s.key(b'Z'.into(), ctrl), Some(Act::Undo));
    // Opened with one row, then many come back: the last can still be reached
    let mut s = shelf(1);
    let all = entries(30);
    let last = all[29].name.clone();
    s.refill(all, &last);
    assert_eq!(s.name(), Some(last.as_str()));
    let q = p(s.area.x + 60.0, s.area.y + 100.0);
    s.moved(q);
    assert_eq!(s.sel, 28, "its row is the one shown");
}
