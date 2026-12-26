//! Whatever the language, every text has to fit its place.
mod common;
use common::*;
use flint_screen::canvas::Gfx;
use flint_screen::geom::*;
use flint_screen::lang::*;
use flint_screen::model::*;
use flint_screen::settings::*;

/// Sizes like in the program, at several display scales.
fn each(mut f: impl FnMut(Lang, f32)) {
    for lang in LANGS {
        for k in [1.0, 1.25, 1.5, 2.0] {
            f(lang, k);
        }
    }
}

#[test]
fn toolbar_fits_a_narrow_screen() {
    // The program scales the editor so that the screen is at least 940 wide
    each(|lang, k| {
        let w = speaking(lang, k).bar().w / k;
        assert!(w <= 940.0 - 16.0, "{lang:?} at {k}: {w}");
    });
}

#[test]
fn names_fit_the_ring() {
    each(|lang, k| {
        let mut e = speaking(lang, k);
        e.open_ring(p(400.0, 400.0), true, true);
        assert_eq!(e.ring_misfits(), [""; 0], "{lang:?} tools at {k}");
        for tool in [Tool::Arrow, Tool::Shape, Tool::Text, Tool::Step] {
            let mut e = speaking(lang, k);
            let geo = match tool {
                Tool::Arrow => Geo::Path(vec![p(300.0, 300.0), p(500.0, 300.0)]),
                Tool::Text => Geo::Text(p(300.0, 280.0), "Text".into(), p(200.0, 40.0)),
                Tool::Step => Geo::At(p(400.0, 300.0)),
                _ => Geo::Box(p(300.0, 200.0), p(500.0, 300.0)),
            };
            let style = Style {
                fill: usize::from(tool == Tool::Shape) * FILLED,
                ..Style::default()
            };
            e.doc.objs.push(Obj { tool, style, geo });
            e.open_ring(p(400.0, 300.0), false, true);
            assert_eq!(e.sel, Some(0));
            assert_eq!(e.ring_misfits(), [""; 0], "{lang:?} {tool:?} at {k}");
        }
    });
}

#[test]
fn messages_fit() {
    let gfx = Gfx::new().unwrap();
    let long = Hotkey {
        mods: 6,
        key: PRINT_SCREEN,
    };
    for lang in LANGS {
        let tx = lang.texts();
        let key = &long.name(tx);
        // About as long as Windows makes them
        let reason = "The GPU device instance has been suspended. Use GetDeviceRemovedReason to \
                      determine the appropriate action.";
        // Windows cuts off longer ones
        for s in [
            (tx.tray)(key),
            (tx.tray_with_recent)(key),
            (tx.tray_recording)(key),
        ] {
            assert!(s.encode_utf16().count() < 128, "{s}");
        }
        for s in [
            (tx.using_other)(key, key),
            (tx.using_none)(key),
            (tx.prtsc_not_ours)(key),
            (tx.ready)(key),
            (tx.update_ready)("10.10.10"),
            (tx.updating)("10.10.10"),
            (tx.updated)("10.10.10"),
            tx.no_capture.into(),
            tx.no_copy.into(),
            tx.no_open.into(),
            (tx.no_video)(reason),
            (tx.video_cut)(reason),
            tx.video_rescued.into(),
        ] {
            assert!(s.encode_utf16().count() < 256, "{s}");
        }
        // The window for choosing a shortcut is 380 wide
        let w = gfx.measure(tx.press_shortcut, 18.0, true).x;
        assert!(w <= 356.0, "{lang:?}: {w}");
        for s in [
            (tx.esc_keeps)(key),
            tx.esc_cancels.into(),
            tx.add_modifier.into(),
            (tx.shortcut_taken)(key),
        ] {
            let w = gfx.measure(&s, 14.0, false).x;
            assert!(w <= 356.0, "{s}: {w}");
        }
    }
}

#[test]
fn values_reach_the_message() {
    for lang in LANGS {
        let tx = lang.texts();
        for f in [
            tx.saved,
            tx.not_saved,
            tx.none_yet,
            tx.yesterday,
            tx.tray,
            tx.tray_with_recent,
            tx.ready,
            tx.update_to,
            tx.update_ready,
            tx.updating,
            tx.updated,
            tx.up_to_date,
            tx.esc_keeps,
            tx.shortcut_taken,
            tx.using_none,
            tx.prtsc_not_ours,
            tx.key_other,
            tx.renamed,
            tx.update,
            tx.again,
            tx.setup_unreadable,
            tx.install_failed,
            tx.start_failed,
            tx.no_folder,
            tx.megabytes,
            tx.mic_used,
            tx.no_video,
            tx.video_cut,
            tx.tray_recording,
        ] {
            assert!(f("@1").contains("@1"), "{}", f("@1"));
        }
        for f in [
            tx.using_other,
            tx.install,
            tx.update_from,
            tx.go_back,
            tx.data_failed,
            tx.delete_failed,
        ] {
            let s = f("@1", "@2");
            assert!(s.contains("@1") && s.contains("@2"), "{s}");
        }
    }
}
