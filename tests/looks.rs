//! Renders the editor to shots/*.png for a person to look at.
mod common;
use common::*;
use flint_screen::editor::*;
use flint_screen::geom::*;
use flint_screen::lang::*;
use flint_screen::model::*;

fn busy_scene(k: f32) -> Editor {
    let mut e = scaled(k);
    let mut put = |tool: Tool, style: Style, geo: Geo| e.doc.objs.push(Obj { tool, style, geo });
    let st = Style::default();
    let hl = Style {
        color: YELLOW,
        opacity: 0.75,
        ..st
    };
    put(
        Tool::Highlight,
        hl,
        Geo::Box(p(120.0, 195.0), p(500.0, 228.0)),
    );
    put(
        Tool::Pixelate,
        st,
        Geo::Box(p(280.0, 262.0), p(450.0, 296.0)),
    );
    for kind in 0..6 {
        for line in 0..3 {
            let s = Style {
                kind,
                line,
                width: 6.0,
                ..st
            };
            let o = p(480.0 + line as f32 * 125.0, 110.0 + kind as f32 * 46.0);
            put(
                Tool::Arrow,
                s,
                Geo::Path(vec![o + p(0.0, 26.0), o + p(50.0, 0.0), o + p(105.0, 20.0)]),
            );
        }
    }
    for kind in 0..5 {
        for fill in 0..3 {
            let s = Style {
                kind,
                fill,
                line: fill,
                color: COLORS[3],
                ..st
            };
            let o = p(125.0 + kind as f32 * 80.0, 400.0 + fill as f32 * 62.0);
            put(Tool::Shape, s, Geo::Box(o, o + p(66.0, 46.0)));
        }
    }
    for (i, c) in COLORS.iter().enumerate().take(3) {
        put(
            Tool::Step,
            Style { color: *c, ..st },
            Geo::At(p(560.0 + i as f32 * 60.0, 430.0)),
        );
    }
    let s = Style {
        opacity: 0.5,
        width: 18.0,
        ..st
    };
    put(
        Tool::Arrow,
        s,
        Geo::Path(vec![p(560.0, 560.0), p(840.0, 500.0)]),
    );
    e.commit();
    e
}

#[test]
fn render() {
    let mut e = busy_scene(1.0);
    e.sel = Some(2);
    shot(&e, "1-everything");

    let mut e = busy_scene(1.0);
    key(&mut e, 'T');
    click(&mut e, p(560.0, 330.0));
    write(&mut e, "Spike starts here");
    e.key(vk::ENTER, NONE, false);
    key(&mut e, 'R');
    e.pop = true;
    e.moved(p(130.0, 300.0), NONE);
    shot(&e, "2-popover");

    let mut e = editor();
    e.down(p(300.0, 400.0), true, NONE);
    e.moved(p(368.0, 400.0), NONE);
    e.moved(p(425.0, 430.0), NONE);
    shot(&e, "3-ring-tools");

    let mut e = busy_scene(1.0);
    e.down(p(690.0, 530.0), true, NONE);
    e.moved(p(690.0, 590.0), NONE);
    shot(&e, "4-ring-styles");

    let mut e = scaled(1.5);
    key(&mut e, 'T');
    click(&mut e, p(300.0, 300.0));
    write(&mut e, "Scale 150%");
    shot(&e, "5-scale-150");
    e.key(vk::ENTER, NONE, false);
    key(&mut e, 'C');
    e.say("Saved to Pictures\\Screenshots");
    shot(&e, "6-crop");
}

#[test]
fn text_boxes() {
    let mut e = editor();
    for (i, c) in COLORS.iter().enumerate() {
        for fill in 0..3 {
            let style = Style {
                color: *c,
                fill,
                width: [5.0, 7.0, 14.0][fill],
                ..Style::default()
            };
            let at = p(130.0 + fill as f32 * 230.0, 180.0 + i as f32 * 80.0);
            let mut o = Obj {
                tool: Tool::Text,
                style,
                geo: Geo::At(at),
            };
            let s = "Spike here".to_string();
            let size = e.gfx.measure(&s, o.font(1.0), true);
            o.geo = Geo::Text(at, s, size);
            e.doc.objs.push(o);
        }
    }
    e.sel = Some(1);
    e.commit();
    shot(&e, "8-text-boxes");
    e.styles.get_mut(Tool::Text).fill = 2;
    key(&mut e, 'T');
    click(&mut e, p(640.0, 130.0));
    write(&mut e, "Typing");
    e.pop = true;
    shot(&e, "9-text-typing");
}

/// Steps with numbers of one to three digits, one of them being changed.
#[test]
fn step_numbers() {
    for (k, name) in [(1.0, "11-steps"), (2.0, "12-steps-200")] {
        let mut e = scaled(k);
        key(&mut e, 'N');
        for (row, width) in [3.0, 7.0, 11.0, 18.0].into_iter().enumerate() {
            e.styles.get_mut(Tool::Step).width = width;
            e.styles.get_mut(Tool::Step).color = COLORS[row];
            for i in 0..6 {
                click(
                    &mut e,
                    p(170.0 + 110.0 * i as f32, 200.0 + 105.0 * row as f32),
                );
            }
        }
        for (i, n) in [
            (1, "10"),
            (2, "128"),
            (7, "10"),
            (8, "128"),
            (14, "128"),
            (20, "128"),
        ] {
            let at = p(
                170.0 + 110.0 * (i % 6) as f32,
                200.0 + 105.0 * (i / 6) as f32,
            );
            e.end_typing();
            assert!(e.double(at), "{i} at {k}");
            write(&mut e, n);
        }
        shot(&e, name);
        e.end_typing();
        assert!(e.double(p(170.0 + 220.0, 305.0)));
        shot(&e, &format!("{name}-selected"));
    }
}

/// The picture in the README.
#[test]
fn readme() {
    let mut e = editor();
    let mut put = |tool, st: Style, geo| {
        e.doc.objs.push(Obj {
            tool,
            style: st,
            geo,
        })
    };
    let st = Style::default();
    let color = |i: usize| COLORS[i];
    let yellow = Style {
        color: color(1),
        ..st
    };
    put(
        Tool::Highlight,
        yellow,
        Geo::Box(p(120.0, 195.0), p(280.0, 228.0)),
    );
    put(
        Tool::Pixelate,
        st,
        Geo::Box(p(283.0, 230.0), p(455.0, 262.0)),
    );
    let blue = Style {
        color: color(3),
        width: 5.0,
        ..st
    };
    put(
        Tool::Shape,
        Style {
            kind: ROUNDED,
            ..blue
        },
        Geo::Box(p(122.0, 298.0), p(462.0, 364.0)),
    );
    put(
        Tool::Arrow,
        st,
        Geo::Path(vec![p(600.0, 300.0), p(500.0, 235.0), p(290.0, 212.0)]),
    );
    put(Tool::Step, blue, Geo::At(p(490.0, 330.0)));
    let s = "Slow since Monday".to_string();
    let boxed = Style { fill: 2, ..st };
    let mut o = Obj {
        tool: Tool::Text,
        style: boxed,
        geo: Geo::At(P::default()),
    };
    let size = e.gfx.measure(&s, o.font(1.0), true);
    o.geo = Geo::Text(p(560.0, 312.0), s, size);
    let c = o.bounds(1.0).center();
    e.doc.objs.push(o);
    e.commit();
    e.down(c, true, NONE);
    e.moved(c + p(57.0, 57.0), NONE);
    e.moved(c + p(92.0, 92.0), NONE);
    shot(&e, "12-readme");
}

#[test]
fn russian() {
    let new = || speaking(Lang::Russian, 1.0);
    let mut e = new();
    key(&mut e, 'R');
    drag(&mut e, &[p(150.0, 200.0), p(400.0, 300.0)], NONE);
    e.pop = true;
    e.hot = Some(flint_screen::ui::Btn::Opt(Prop::Kind, 0));
    e.tip = true;
    shot(&e, "13-ru-popover");

    let mut e = new();
    e.down(p(300.0, 400.0), true, NONE);
    e.moved(p(360.0, 400.0), NONE);
    e.moved(p(381.0, 297.0), NONE);
    shot(&e, "14-ru-ring-tools");

    let mut e = new();
    key(&mut e, 'R');
    drag(&mut e, &[p(300.0, 250.0), p(500.0, 350.0)], NONE);
    e.down(p(300.0, 300.0), true, NONE);
    e.moved(p(300.0 - 70.0, 300.0 - 130.0), NONE);
    e.moved(p(250.0, 170.0), NONE);
    shot(&e, "15-ru-ring-styles");
}
