//! Renders the editor to shots/*.png for a person to look at.
mod common;
use common::*;
use flint::editor::*;
use flint::geom::*;
use flint::model::*;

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
                color: COLORS[3].1,
                ..st
            };
            let o = p(125.0 + kind as f32 * 80.0, 400.0 + fill as f32 * 62.0);
            put(Tool::Shape, s, Geo::Box(o, o + p(66.0, 46.0)));
        }
    }
    for (i, c) in COLORS.iter().enumerate().take(3) {
        put(
            Tool::Step,
            Style { color: c.1, ..st },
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
                color: c.1,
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
