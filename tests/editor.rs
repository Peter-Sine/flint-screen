mod common;
use common::*;
use flint_screen::canvas::Canvas;
use flint_screen::editor::*;
use flint_screen::geom::*;
use flint_screen::model::*;
use flint_screen::paint;

fn path(e: &Editor, i: usize) -> Vec<P> {
    match &e.doc.objs[i].geo {
        Geo::Path(n) => n.clone(),
        g => panic!("not a path: {g:?}"),
    }
}

#[test]
fn draw_undo_redo() {
    let mut e = editor();
    drag(&mut e, &[p(200.0, 300.0), p(400.0, 200.0)], NONE);
    assert_eq!(e.doc.objs.len(), 1);
    assert!(std::mem::take(&mut e.asks).copy);
    e.key(b'Z'.into(), CTRL, false);
    assert!(e.doc.objs.is_empty() && e.asks.copy);
    e.key(b'Y'.into(), CTRL, false);
    assert_eq!(e.doc.objs.len(), 1);
}

#[test]
fn click_picks_and_drag_moves_without_leaving_the_tool() {
    let mut e = editor();
    drag(&mut e, &[p(200.0, 300.0), p(400.0, 300.0)], NONE);
    drag(&mut e, &[p(200.0, 500.0), p(400.0, 500.0)], NONE);
    click(&mut e, p(300.0, 300.0));
    assert_eq!((e.sel, e.picked, e.tool), (Some(0), Some(0), Tool::Arrow));
    assert_eq!(e.doc.objs.len(), 2);
    // Away from the handles in the middle and at the ends
    drag(&mut e, &[p(250.0, 300.0), p(260.0, 340.0)], NONE);
    assert_eq!(path(&e, 0)[0], p(210.0, 340.0));
    assert_eq!(e.doc.objs.len(), 2);
}

#[test]
fn drawing_across_an_annotation_draws() {
    let mut e = editor();
    key(&mut e, 'H');
    drag(&mut e, &[p(200.0, 200.0), p(500.0, 400.0)], NONE);
    key(&mut e, 'A');
    drag(&mut e, &[p(300.0, 300.0), p(400.0, 350.0)], NONE);
    assert_eq!(e.doc.objs.len(), 2);
    e.key(b'A'.into(), CTRL, false);
    drag(&mut e, &[p(220.0, 220.0), p(240.0, 220.0)], CTRL);
    assert_eq!(e.doc.objs[0].bounds(1.0).x, 220.0);
}

#[test]
fn curves_get_few_handles_and_can_be_bent() {
    let mut e = editor();
    key(&mut e, 'S');
    let arc: Vec<P> = (0..40)
        .map(|i| i as f32 / 39.0)
        .map(|t| p(200.0 + 400.0 * t, 450.0 - 180.0 * (t * 3.0).sin()))
        .collect();
    drag(&mut e, &arc, NONE);
    let n = path(&e, 0).len();
    assert!((3..=4).contains(&n), "{n} handles");
    // Pull a midpoint: one more handle. Click a midpoint: no change.
    let mid = e.doc.objs[0].handles().1[0];
    click(&mut e, mid);
    assert_eq!(path(&e, 0).len(), n);
    drag(&mut e, &[mid, mid + p(0.0, 30.0)], NONE);
    assert_eq!(path(&e, 0).len(), n + 1);
    assert!(e.double(mid + p(0.0, 30.0)));
    assert_eq!(path(&e, 0).len(), n);
}

#[test]
fn shift_constrains() {
    let mut e = editor();
    drag(&mut e, &[p(200.0, 300.0), p(400.0, 310.0)], SHIFT);
    assert!((path(&e, 0)[1].y - 300.0).abs() < 0.01);
    key(&mut e, 'R');
    drag(&mut e, &[p(300.0, 400.0), p(360.0, 500.0)], SHIFT);
    let b = e.doc.objs[1].bounds(1.0);
    assert_eq!((b.w, b.h), (100.0, 100.0));
}

#[test]
fn text_entry() {
    let mut e = editor();
    key(&mut e, 'T');
    click(&mut e, p(300.0, 300.0));
    write(&mut e, "Spike hre");
    e.key(vk::LEFT, NONE, false);
    e.key(vk::LEFT, NONE, false);
    write(&mut e, "e");
    // Letters are text now, not tool keys, and Esc finishes the text only
    assert_eq!(e.tool, Tool::Text);
    e.key(vk::ESC, NONE, false);
    let Geo::Text(_, s, size) = &e.doc.objs[0].geo else {
        panic!()
    };
    assert_eq!(s, "Spike here");
    assert!(size.x > 50.0);
    assert!(!e.asks.close);
    // Click it to edit, ctrl+backspace removes the last word
    click(&mut e, p(310.0, 300.0));
    e.key(vk::BACK, CTRL, false);
    e.insert("é ok");
    e.key(vk::BACK, NONE, false);
    e.key(vk::ENTER, NONE, false);
    let Geo::Text(_, s, _) = &e.doc.objs[0].geo else {
        panic!()
    };
    assert_eq!(s, "Spike é o");
    // Nothing typed leaves nothing behind
    click(&mut e, p(300.0, 500.0));
    e.key(vk::ENTER, NONE, false);
    assert_eq!(e.doc.objs.len(), 1);
}

#[test]
fn word_keys_never_split_characters() {
    let mut e = editor();
    key(&mut e, 'T');
    click(&mut e, p(300.0, 300.0));
    e.insert("  añ—b 日本 x\nü  ");
    for k in [vk::LEFT, vk::RIGHT, vk::HOME, vk::END] {
        for m in [NONE, CTRL] {
            for _ in 0..20 {
                e.key(k, m, false);
            }
        }
    }
    for _ in 0..20 {
        e.key(vk::BACK, CTRL, false);
        e.key(vk::DELETE, CTRL, false);
    }
    e.key(vk::ENTER, NONE, false);
    assert!(e.doc.objs.is_empty());
}

#[test]
fn escape_steps_out_one_level_at_a_time() {
    let mut e = editor();
    drag(&mut e, &[p(200.0, 300.0), p(400.0, 300.0)], NONE);
    e.pop = true;
    e.key(vk::ESC, NONE, false);
    assert!(!e.pop && e.tool == Tool::Arrow);
    e.key(vk::ESC, NONE, false);
    assert!(e.tool == Tool::Select && e.sel.is_some());
    e.key(vk::ESC, NONE, false);
    assert!(e.sel.is_none() && !e.asks.close);
    e.key(vk::ESC, NONE, false);
    assert!(e.asks.close);
}

#[test]
fn styles_are_remembered_per_tool_and_change_the_selection() {
    let mut e = editor();
    key(&mut e, 'A');
    assert_eq!(e.styles.get(Tool::Arrow).kind, 1);
    drag(&mut e, &[p(200.0, 300.0), p(400.0, 300.0)], NONE);
    e.wheel(240.0, NONE);
    e.wheel(-120.0, SHIFT);
    key(&mut e, 'D');
    key(&mut e, '4');
    let s = e.doc.objs[0].style;
    assert_eq!((s.kind, s.width, s.line), (1, 9.0, DASHED));
    assert_eq!(s.opacity, 0.95);
    assert_eq!(s.color, COLORS[3]);
    assert_eq!(*e.styles.get(Tool::Arrow), s);
    assert_eq!(e.styles.get(Tool::Shape).color, RED);
}

#[test]
fn ring_flick_and_click() {
    let mut e = editor();
    let c = p(600.0, 400.0);
    // Hold, flick right and slightly up: shapes, then an option
    e.down(c, true, NONE);
    e.moved(c + p(70.0, 0.0), NONE);
    e.up(c + p(70.0, 0.0), true);
    assert_eq!(e.tool, Tool::Shape);
    e.down(c, true, NONE);
    e.moved(c + p(70.0, 0.0), NONE);
    e.moved(c + p(130.0, 0.0), NONE);
    e.up(c + p(130.0, 0.0), true);
    assert_eq!((e.tool, e.styles.get(Tool::Shape).kind), (Tool::Shape, 2));
    // Plain right-click stays open, then a click chooses
    e.down(c, true, NONE);
    e.up(c, true);
    assert!(e.ring.is_some());
    click(&mut e, c + p(0.0, 70.0));
    assert_eq!(e.tool, Tool::Crop);
    // On an annotation: styles; delete is at the bottom
    key(&mut e, 'A');
    drag(&mut e, &[p(200.0, 300.0), p(400.0, 300.0)], NONE);
    e.down(p(300.0, 300.0), true, NONE);
    e.moved(p(300.0, 370.0), NONE);
    e.up(p(300.0, 370.0), true);
    assert!(e.doc.objs.is_empty());
}

#[test]
fn crop_reaches_beyond_the_first_selection() {
    let mut e = editor();
    key(&mut e, 'C');
    drag(&mut e, &[p(868.0, 600.0), p(1500.0, 700.0)], NONE);
    assert_eq!(e.doc.crop, r(100.0, 80.0, 1180.0, 620.0));
    drag(&mut e, &[p(100.0, 80.0), p(5000.0, 90.0)], NONE);
    assert_eq!(e.doc.crop.w, 20.0);
    e.key(vk::ENTER, NONE, false);
    assert!(e.tool == Tool::Arrow && !e.asks.close);
}

fn steps(n: usize) -> Editor {
    let mut e = editor();
    key(&mut e, 'N');
    (0..n).for_each(|i| click(&mut e, step_at(i)));
    e
}
fn step_at(i: usize) -> P {
    p(200.0 + 60.0 * i as f32, 300.0)
}
fn numbers(e: &Editor) -> Vec<u32> {
    e.doc.numbers().collect()
}
fn renumber(e: &mut Editor, i: usize, s: &str) {
    assert!(e.double(step_at(i)));
    write(e, s);
    e.key(vk::ENTER, NONE, false);
}

#[test]
fn a_step_can_get_another_number() {
    let mut e = steps(4);
    assert_eq!(numbers(&e), [1, 2, 3, 4]);
    renumber(&mut e, 0, "5");
    assert_eq!(numbers(&e), [5, 6, 7, 8]);
    assert!(e.asks.copy);
    // More of them go on counting
    click(&mut e, step_at(4));
    assert_eq!(numbers(&e), [5, 6, 7, 8, 9]);
    renumber(&mut e, 2, "20");
    assert_eq!(numbers(&e), [5, 6, 20, 21, 22]);
    // Each is one undo step
    e.key(b'Z'.into(), CTRL, false);
    assert_eq!(numbers(&e), [5, 6, 7, 8, 9]);
    // Without a number it counts by itself again
    assert!(e.double(step_at(0)));
    e.key(vk::BACK, NONE, false);
    e.key(vk::ENTER, NONE, false);
    assert_eq!(numbers(&e), [1, 2, 3, 4, 5]);
    assert_eq!(e.doc.objs[0].geo, Geo::At(step_at(0)));
}

#[test]
fn a_number_used_twice_leaves_the_others_alone() {
    let mut e = steps(8);
    renumber(&mut e, 4, "2");
    assert_eq!(numbers(&e), [1, 2, 3, 4, 2, 5, 6, 7]);
    // Also after the last one
    renumber(&mut e, 7, "3");
    click(&mut e, step_at(8));
    assert_eq!(numbers(&e), [1, 2, 3, 4, 2, 5, 6, 3, 7]);
    // And when it is deleted again
    key(&mut e, 'V');
    click(&mut e, step_at(4));
    e.key(vk::DELETE, NONE, false);
    assert_eq!(numbers(&e), [1, 2, 3, 4, 5, 6, 3, 7]);
}

#[test]
fn only_digits_and_not_too_many() {
    let mut e = steps(2);
    renumber(&mut e, 0, "a1 2-3x4");
    assert_eq!(numbers(&e), [123, 124]);
    renumber(&mut e, 0, "0");
    assert_eq!(numbers(&e), [0, 1]);
    // The first digit replaces, Backspace takes one away
    assert!(e.double(step_at(0)));
    write(&mut e, "47");
    assert_eq!(numbers(&e), [47, 48]);
    e.key(vk::BACK, NONE, false);
    assert_eq!(numbers(&e), [4, 5]);
    e.insert("Ticket 21");
    assert_eq!(numbers(&e), [421, 422]);
}

#[test]
fn looking_at_a_number_changes_nothing() {
    let mut e = steps(3);
    let before = e.doc.clone();
    e.asks = Asks::default();
    for end in [vk::ENTER, vk::ESC] {
        assert!(e.double(step_at(1)));
        e.key(end, NONE, false);
        assert!(e.typing.is_none());
    }
    assert_eq!(e.doc, before);
    assert!(!e.asks.copy && !e.asks.close);
}

#[test]
fn a_number_is_handed_on_but_not_doubled() {
    let mut e = steps(4);
    renumber(&mut e, 1, "7");
    assert_eq!(numbers(&e), [1, 7, 8, 9]);
    // The ones after a deleted step stay what they were meant to be
    key(&mut e, 'V');
    click(&mut e, step_at(1));
    e.key(vk::DELETE, NONE, false);
    assert_eq!(numbers(&e), [1, 7, 8]);
    click(&mut e, step_at(2));
    e.key(b'D'.into(), CTRL, false);
    assert_eq!(numbers(&e), [1, 7, 8, 9]);
    // Moving one keeps its number
    drag(&mut e, &[step_at(2), p(400.0, 400.0)], NONE);
    assert_eq!(numbers(&e), [1, 7, 8, 9]);
}

#[test]
fn placing_goes_on_right_after_typing_a_number() {
    let mut e = steps(1);
    assert!(e.double(step_at(0)));
    write(&mut e, "5");
    click(&mut e, step_at(1));
    assert_eq!(numbers(&e), [5, 6]);
}

#[test]
fn only_what_changed_is_repainted_and_nothing_is_missed() {
    for k in [1.0, 1.5] {
        let mut e = scaled(k);
        let all = e.frame.rect();
        let mut cv = Canvas::new(&e.gfx, all).unwrap();
        let mut small = 0;
        let mut step = |e: &mut Editor, what: &str| {
            for q in e.damage() {
                small += usize::from(q.w * q.h < all.w * all.h / 4.0);
                e.paint(&mut cv, q);
            }
            let mut fresh = Canvas::new(&e.gfx, all).unwrap();
            e.paint(&mut fresh, all);
            // Antialiasing may differ by a hair where a clip edge cuts a shape
            let (a, b) = (pixels(&mut cv), pixels(&mut fresh));
            let off = (a.iter().zip(&b))
                .filter(|(a, b)| {
                    (0..3).any(|i| ((*a >> (i * 8)) & 255).abs_diff((*b >> (i * 8)) & 255) > 24)
                })
                .count();
            let at: Vec<P> = (0..a.len())
                .filter(|&i| {
                    (0..3).any(|c| ((a[i] >> (c * 8)) & 255).abs_diff((b[i] >> (c * 8)) & 255) > 24)
                })
                .map(|i| p((i % 1280) as f32, (i / 1280) as f32))
                .collect();
            assert_eq!(off, 0, "{what} at scale {k}: stale in {:?}", R::around(&at));
        };
        step(&mut e, "open");
        e.styles.get_mut(Tool::Text).fill = 2;
        for (i, tool) in "ASRHTNB".chars().enumerate() {
            let y = 130.0 + i as f32 * 60.0;
            key(&mut e, tool);
            step(&mut e, "pick tool");
            e.down(p(200.0, y), false, NONE);
            e.moved(p(260.0, y + 30.0), NONE);
            step(&mut e, "drawing");
            e.moved(p(420.0, y + 50.0), NONE);
            e.up(p(420.0, y + 50.0), false);
            write(&mut e, "Hi");
            step(&mut e, "drawn");
        }
        key(&mut e, 'V');
        for q in [p(230.0, 142.0), p(300.0, 160.0), p(600.0, 500.0)] {
            e.moved(q, NONE);
            step(&mut e, "hover");
            click(&mut e, q);
            step(&mut e, "click");
            e.wheel(360.0, NONE);
            step(&mut e, "wheel");
        }
        for at in [p(560.0, 200.0), p(640.0, 200.0), p(720.0, 200.0)] {
            key(&mut e, 'N');
            click(&mut e, at);
            step(&mut e, "a step");
        }
        assert!(e.double(p(560.0, 200.0)));
        step(&mut e, "number selected");
        for c in ["1", "2", "8"] {
            write(&mut e, c);
            step(&mut e, "a digit, and all steps after it");
        }
        e.key(vk::BACK, NONE, false);
        step(&mut e, "a digit less");
        e.wheel(360.0, NONE);
        step(&mut e, "larger with its number selected");
        e.key(vk::ENTER, NONE, false);
        step(&mut e, "number done");
        key(&mut e, 'V');
        e.down(p(600.0, 300.0), true, NONE);
        step(&mut e, "ring");
        e.moved(p(740.0, 300.0), NONE);
        step(&mut e, "ring option");
        e.up(p(740.0, 300.0), true);
        step(&mut e, "ring closed");
        key(&mut e, 'C');
        step(&mut e, "crop tool");
        e.down(p(868.0, 600.0), false, NONE);
        for q in [p(700.0, 500.0), p(1000.0, 650.0)] {
            e.moved(q, NONE);
            step(&mut e, "cropping");
        }
        e.up(p(1000.0, 650.0), false);
        step(&mut e, "cropped");
        for _ in 0..4 {
            e.key(b'Z'.into(), CTRL, false);
            step(&mut e, "undo");
        }
        assert!(small > 30);
    }
}

#[test]
fn random_input_never_panics() {
    let mut e = editor();
    let mut s = 7u32;
    let mut rnd = |n: u32| {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        s % n
    };
    let keys = b"VASRHTNBCQDF12345ZYSDC\x08\x0d\x1b\x23\x24\x25\x26\x27\x28\x2e";
    for _ in 0..30_000 {
        let q = p(rnd(1300) as f32 - 10.0, rnd(820) as f32 - 10.0);
        let m = Mods {
            shift: rnd(4) == 0,
            ctrl: rnd(5) == 0,
        };
        match rnd(12) {
            0 | 1 => e.down(q, rnd(5) == 0, m),
            2..=4 => e.moved(q, m),
            5 | 6 => e.up(q, rnd(5) == 0),
            7 => e.wheel(rnd(500) as f32 - 250.0, m),
            8 => e.key(keys[rnd(keys.len() as u32) as usize].into(), m, rnd(3) == 0),
            9 => e.char(['a', '[', ' ', 'é', '}', '0', '7'][rnd(7) as usize]),
            10 if rnd(20) == 0 => e.cancel(),
            10 => e.key_up(b'Q'.into()),
            _ => {
                if !e.double(q) {
                    e.tick(std::time::Instant::now());
                }
            }
        }
        if e.doc.objs.len() > 40 {
            while e.hist.can(true) {
                e.key(vk::ESC, NONE, false);
                e.key(b'Z'.into(), CTRL, false);
            }
        }
        e.damage();
    }
}

#[test]
fn output_has_no_handles_or_panels() {
    let mut e = editor();
    let plain = pixels(&mut paint::flatten(&e.gfx, &e.frame, &e.doc, 1.0).unwrap());
    let crop = e.doc.crop;
    for (i, px) in plain.iter().enumerate() {
        let (x, y) = (i % crop.w as usize + 100, i / crop.w as usize + 80);
        assert_eq!(*px, e.frame.px[y * e.frame.w + x]);
    }
    drag(&mut e, &[p(300.0, 300.0), p(400.0, 300.0)], NONE);
    let mut cv = paint::flatten(&e.gfx, &e.frame, &e.doc, 1.0).unwrap();
    let area = e.doc.objs[0].painted(1.0);
    for (i, px) in pixels(&mut cv).iter().enumerate() {
        let q = p(
            (i % crop.w as usize + 100) as f32,
            (i / crop.w as usize + 80) as f32,
        );
        assert!(area.has(q) || *px == plain[i], "changed at {q:?}");
    }
}

#[test]
fn text_can_get_a_box_from_the_ring_and_keys() {
    let mut e = editor();
    key(&mut e, 'T');
    click(&mut e, p(300.0, 300.0));
    write(&mut e, "Spike");
    e.key(vk::ENTER, NONE, false);
    let bare = e.doc.objs[0].bounds(1.0);
    // Right button on the text, flick up and left to Fill, on to the last option
    let c = bare.center();
    e.down(c, true, NONE);
    let polar = |d: f32, a: f32| c + p(a.to_radians().sin() * d, -a.to_radians().cos() * d);
    e.moved(polar(80.0, -45.0), NONE);
    e.moved(polar(130.0, -45.0 + 26.0), NONE);
    e.up(polar(130.0, -45.0 + 26.0), true);
    assert_eq!(e.doc.objs[0].style.fill, FILLED);
    let boxed = e.doc.objs[0].bounds(1.0);
    assert!(boxed.x < bare.x && boxed.bottom() > bare.bottom());
    assert_eq!(boxed.center(), bare.center());
    // The whole box can be grabbed, and the painted area covers it
    assert!(e.doc.objs[0].hit(p(boxed.x, boxed.y), 1.0));
    for width in [2.0, 7.0, 24.0] {
        e.apply(Prop::Width, width);
        let o = &e.doc.objs[0];
        assert_eq!(
            o.painted(1.0).union(o.bounds(1.0).grow(4.0)),
            o.painted(1.0)
        );
    }
    key(&mut e, 'F');
    assert_eq!(e.doc.objs[0].style.fill, 0);
}

#[test]
fn size_is_shown_as_what_it_means() {
    let mut e = editor();
    e.char(']');
    assert_eq!(e.hud.as_deref(), Some("Width 8"));
    // Letters: the real size in pixels, not the width of a line
    key(&mut e, 'T');
    e.char(']');
    let mut o = Obj {
        tool: Tool::Text,
        style: *e.styles.get(Tool::Text),
        geo: Geo::At(P::default()),
    };
    assert_eq!(e.hud, Some(format!("Size {}", o.font(1.0))));
    key(&mut e, 'N');
    e.char(']');
    o.tool = Tool::Step;
    o.style = *e.styles.get(Tool::Step);
    assert_eq!(e.hud, Some(format!("Size {}", o.bounds(1.0).w)));
}
