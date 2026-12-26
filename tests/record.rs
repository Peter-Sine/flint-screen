//! The area and the controls for recording, driven without a window.
mod common;
use common::*;
use flint_screen::aim::Aim;
use flint_screen::bar::*;
use flint_screen::canvas::*;
use flint_screen::editor::{Cursor, vk};
use flint_screen::geom::*;
use flint_screen::lang::*;

const SCREEN: R = r(0.0, 0.0, 1280.0, 800.0);
const WORK: R = r(0.0, 0.0, 1280.0, 752.0);
const AREA: R = r(300.0, 200.0, 600.0, 300.0);

fn bar(lang: Lang, k: f32, area: R) -> Bar {
    let gfx = Gfx::new().unwrap();
    let at = (SCREEN, WORK, k);
    Bar::new(&gfx, lang.texts(), at, area, true, "PrtSc".into())
}
/// Where a button is.
fn find(b: &mut Bar, id: Btn) -> P {
    let all = b.rect();
    let mut at = p(all.x, all.center().y);
    while at.x < all.right() {
        if b.press(at) == Some(id) {
            return at;
        }
        at.x += 2.0;
    }
    panic!("no {id:?}");
}

#[test]
fn the_microphone_is_off_until_asked_for_and_never_hidden() {
    let mut b = bar(Lang::English, 1.0, SCREEN);
    assert_eq!(b.on, [true, false]);
    b.phase = Phase::Recording;
    b.small = true;
    let w = b.rect().w;
    b.on[1] = true;
    assert!(b.rect().w > w, "there is room for the sign");
    let mut cv = Canvas::new(&Gfx::new().unwrap(), b.rect()).unwrap();
    b.glow = 0.0;
    b.paint(&mut cv);
    let red = |p: &&u32| (*p >> 16 & 255) > 180 && (*p >> 8 & 255) < 70;
    assert!(pixels(&mut cv).iter().filter(red).count() > 20);
}

#[test]
fn keys_and_clicks_do_the_same_until_recording_starts() {
    let mut b = bar(Lang::English, 1.0, AREA);
    for (key, id) in [
        (vk::ENTER, Btn::Record),
        (vk::ESC, Btn::Cancel),
        (b'S'.into(), Btn::Sound),
        (b'M'.into(), Btn::Mic),
    ] {
        assert_eq!(b.key(key), Some(id));
        find(&mut b, id);
    }
    b.phase = Phase::Recording;
    assert_eq!(b.key(vk::ENTER), None);
    for id in [Btn::Pause, Btn::Stop, Btn::Sound, Btn::Mic] {
        find(&mut b, id);
    }
    b.phase = Phase::Saving;
    assert_eq!(b.press(b.rect().center()), None);
}

#[test]
fn the_bar_is_next_to_the_area_and_always_on_the_screen() {
    for lang in LANGS {
        for k in [1.0, 1.5, 2.0] {
            for area in [
                AREA,
                r(0.0, 0.0, 60.0, 60.0),
                r(1200.0, 700.0, 80.0, 100.0),
                r(1200.0, 10.0, 80.0, 780.0),
                SCREEN,
            ] {
                let mut b = bar(lang, k, area);
                for phase in [Phase::Ready, Phase::Recording, Phase::Paused, Phase::Saving] {
                    b.phase = phase;
                    b.seconds = 3 * 3600;
                    b.bytes = 1_234_000_000;
                    let q = b.rect();
                    assert_eq!(q.meet(SCREEN), q, "{lang:?} {k} {area:?} {phase:?}");
                    let free = area.h < 400.0;
                    assert!(!free || !q.touches(area), "{lang:?} {k} {area:?}");
                    let note = b.beside(300.0, 34.0, Some(Btn::Mic));
                    assert_eq!(note.meet(SCREEN), note);
                    assert!(!note.touches(q));
                }
            }
        }
    }
}

#[test]
fn numbers_people_can_read() {
    let all = [5, 65, 3600, 36125].map(clock);
    assert_eq!(all, ["0:05", "1:05", "1:00:00", "10:02:05"]);
    let (en, ru) = (Lang::English.texts(), Lang::Russian.texts());
    assert_eq!(megabytes(2_440_000, en), "2.4 MB");
    assert_eq!(megabytes(2_440_000, ru), "2,4 МБ");
    assert_eq!(megabytes(9_960_000, en), "10 MB");
}

#[test]
fn the_width_stays_while_time_runs() {
    let mut b = bar(Lang::English, 1.0, AREA);
    b.phase = Phase::Recording;
    let w = b.rect();
    for (seconds, bytes) in [(11, 100_000), (44, 8_400_000), (599, 9_900_000)] {
        (b.seconds, b.bytes) = (seconds, bytes);
        assert_eq!(b.rect(), w);
    }
}

#[test]
fn the_area_can_be_moved_and_resized_within_its_monitor() {
    let mut a = Aim::new(AREA, SCREEN, 1.0);
    let drag = |a: &mut Aim, from: P, to: P| {
        a.down(from);
        a.moved(to);
        a.up();
        a.moved(p(1.0, 1.0));
    };
    drag(&mut a, p(600.0, 300.0), p(610.0, 320.0));
    assert_eq!(a.area, AREA.shift(p(10.0, 20.0)));
    drag(&mut a, p(600.0, 300.0), p(-900.0, 9000.0));
    assert_eq!(a.area, r(0.0, 500.0, 600.0, 300.0));
    let mut a = Aim::new(AREA, SCREEN, 1.0);
    assert_eq!(a.cursor(p(900.0, 350.0)), Cursor::SizeWE);
    drag(&mut a, p(900.0, 350.0), p(100.0, 0.0));
    assert_eq!(a.area, r(300.0, 200.0, 60.0, 300.0), "not too narrow");
    drag(&mut a, p(300.0, 200.0), p(-50.0, -50.0));
    assert_eq!(a.area, r(0.0, 0.0, 360.0, 500.0), "not off the screen");
    drag(&mut a, p(1000.0, 700.0), p(900.0, 600.0));
    assert_eq!(a.area, r(0.0, 0.0, 360.0, 500.0), "outside does nothing");
    // A window that hangs over the edge, or is maximized
    let a = Aim::new(r(-50.0, 100.0, 200.0, 5.0), SCREEN, 1.0);
    assert_eq!(a.area, r(0.0, 100.0, 200.0, 60.0));
    let mut a = Aim::new(SCREEN, SCREEN, 1.0);
    assert!(a.whole());
    drag(&mut a, p(0.0, 0.0), p(300.0, 300.0));
    assert!(a.whole());
}

#[test]
fn only_what_changed_is_repainted() {
    let gfx = Gfx::new().unwrap();
    let mut a = Aim::new(AREA, SCREEN, 1.0);
    let mut cv = Canvas::new(&gfx, SCREEN).unwrap();
    let moves = [
        (p(600.0, 300.0), p(640.0, 310.0)),
        (p(340.0, 210.0), p(200.0, 100.0)),
        (p(940.0, 305.0), p(1200.0, 100.0)),
        (p(500.0, 300.0), p(900.0, 790.0)),
    ];
    for (from, to) in moves {
        a.down(from);
        for i in 0..=4 {
            a.moved(from.lerp(to, i as f32 / 4.0));
            a.damage().iter().for_each(|q| a.paint(&mut cv, *q));
            let mut fresh = Canvas::new(&gfx, SCREEN).unwrap();
            a.paint(&mut fresh, SCREEN);
            let (x, y) = (pixels(&mut cv), pixels(&mut fresh));
            let differs = |(a, b): &(&u32, &u32)| {
                (0..4).any(|i| (**a >> (i * 8) & 255).abs_diff(**b >> (i * 8) & 255) > 24)
            };
            assert_eq!(x.iter().zip(&y).filter(differs).count(), 0, "{from:?} {i}");
        }
        a.up();
    }
}

#[test]
fn render() {
    let gfx = Gfx::new().unwrap();
    let all = r(0.0, 0.0, 1280.0, 800.0);
    let mut cv = Canvas::new(&gfx, all).unwrap();
    cv.draw(all, |cv| cv.fill(all, 0x8fa39f, 1.0));
    for (i, lang) in [Lang::English, Lang::Russian].into_iter().enumerate() {
        for (j, phase) in [
            Phase::Ready,
            Phase::Ready,
            Phase::Recording,
            Phase::Paused,
            Phase::Saving,
            Phase::Recording,
        ]
        .into_iter()
        .enumerate()
        {
            let k = 1.0 + 0.25 * i as f32;
            let at = r(40.0 + 580.0 * i as f32, 20.0 + 105.0 * j as f32, 560.0, 1.0);
            let mut b = bar(lang, k, at);
            b.phase = phase;
            b.on[1] = j > 0;
            b.level = [0.6, 0.3];
            (b.seconds, b.bytes) = (34, 2_430_000);
            b.small = j == 5;
            if j == 1 {
                find(&mut b, Btn::Record);
            }
            let mut own = Canvas::new(&gfx, b.rect()).unwrap();
            b.paint(&mut own);
            let q = b.rect();
            cv.put(&own.image(), q.corners()[0]);
        }
    }
    std::fs::create_dir_all("shots").unwrap();
    cv.save_png("shots/9-recording.png").unwrap();
}
