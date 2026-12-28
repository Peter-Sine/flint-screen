//! Icons as SVG paths on a 24x24 grid.

use crate::canvas::{Canvas, Gfx};
use crate::geom::*;
use crate::model::*;
use std::rc::Rc;
use windows::core::Result;

/// Path, fill strength (0 to 1), stroke width (0 for none), line style.
pub type Icon = &'static [(&'static str, f32, f32, usize)];

const S: f32 = 1.8;

pub fn draw(cv: &Canvas, icon: Icon, at: P, k: f32, c: u32, a: f32) {
    for (d, fill, w, line) in icon {
        cv.svg(d, at, k, *fill, *w, *line, c, a);
    }
}

pub fn tool(t: Tool) -> Icon {
    match t {
        Tool::Select => &[("M5 3l13 8-6 1.5-3 6z", 0.0, S, 0)],
        Tool::Arrow => ARROWS[1],
        Tool::Curve => &[("M4 19C5 8 14 18 18 6M12.5 8L18 5l2.5 6", 0.0, S, 0)],
        Tool::Shape => SHAPES[0],
        Tool::Highlight => &[(
            "M9 14l-3 3v2h4l1.5-1.5M9 14l8-10 4 3.5-9.5 10zM3 22h18",
            0.0,
            S,
            0,
        )],
        Tool::Text => &[("M5 7V4.5h14V7M12 4.5V20M9 20h6", 0.0, S, 0)],
        Tool::Step => &[
            ("M21 12A9 9 0 1 1 3 12A9 9 0 1 1 21 12z", 0.0, S, 0),
            ("M10 9.5l2.5-1.5v8", 0.0, S, 0),
        ],
        Tool::Pixelate => &[
            ("M4 4h16v16h-16z", 0.0, S, 0),
            (
                "M4 4h5.3v5.3H4zM14.7 4H20v5.3h-5.3zM9.3 9.3h5.4v5.4H9.3zM4 14.7h5.3V20H4zM14.7 14.7H20V20h-5.3z",
                1.0,
                0.0,
                0,
            ),
        ],
        Tool::Crop => &[("M7 2v15h15M2 7h15v15", 0.0, S, 0)],
    }
}

pub const ARROWS: [Icon; 6] = [
    &[
        ("M3 21L14 10", 0.0, 2.6, 0),
        ("M21 3l-3.5 11-7.5-7.5z", 1.0, S, 0),
    ],
    &[("M3 21L15 9", 0.0, S, 0), ("M21 3l-3 9-6-6z", 1.0, S, 0)],
    &[("M3 21L20 4M10 4h10v10", 0.0, S, 0)],
    &[
        ("M8 16l8-8", 0.0, S, 0),
        ("M21 3l-3 8-5-5zM3 21l3-8 5 5z", 1.0, S, 0),
    ],
    &[
        ("M5 19L15 9", 0.0, S, 0),
        ("M21 3l-3 9-6-6z", 1.0, S, 0),
        (
            "M7.5 19A2.5 2.5 0 1 1 2.5 19A2.5 2.5 0 1 1 7.5 19z",
            1.0,
            S,
            0,
        ),
    ],
    &[("M4 20L20 4", 0.0, S, 0)],
];
pub const SHAPES: [Icon; 5] = [
    &[("M3.5 5.5h17v13h-17z", 0.0, S, 0)],
    &[(
        "M8 5.5h8a4.5 4.5 0 0 1 4.5 4.5v4a4.5 4.5 0 0 1 -4.5 4.5h-8a4.5 4.5 0 0 1 -4.5 -4.5v-4a4.5 4.5 0 0 1 4.5 -4.5z",
        0.0,
        S,
        0,
    )],
    &[("M21 12A9 7 0 1 1 3 12A9 7 0 1 1 21 12z", 0.0, S, 0)],
    &[("M12 3l9 9-9 9-9-9z", 0.0, S, 0)],
    &[("M12 4l9 16H3z", 0.0, S, 0)],
];
pub const LINE_ICONS: [Icon; 3] = [
    &[("M3 12h18", 0.0, S, SOLID)],
    &[("M2 12h20", 0.0, S, DASHED)],
    &[("M3 12h18", 0.0, 2.6, DOTTED)],
];
pub const FILL_ICONS: [Icon; 3] = [
    &[("M4 5h16v14h-16z", 0.0, S, 0)],
    &[("M4 5h16v14h-16z", 0.3, S, 0)],
    &[("M4 5h16v14h-16z", 1.0, S, 0)],
];
pub const UNDO: Icon = &[("M8 5L4 9l4 4M4 9h10a5.5 5.5 0 0 1 0 11h-3", 0.0, S, 0)];
pub const REDO: Icon = &[("M16 5l4 4-4 4M20 9H10a5.5 5.5 0 0 0 0 11h3", 0.0, S, 0)];
pub const TYPE: Icon = &[
    ("M4 20L15 9", 0.0, S, 0),
    ("M20 4l-2.5 8-5.5-5.5z", 1.0, S, 0),
];
pub const OPACITY: Icon = &[
    ("M20 12A8 8 0 1 1 4 12A8 8 0 1 1 20 12z", 0.0, S, 0),
    ("M12 4a8 8 0 0 1 0 16z", 1.0, 0.0, 0),
];
pub const WIDTH: Icon = &[("M4 7h16", 0.0, 1.5, 0), ("M4 15h16", 0.0, 5.0, 0)];
/// Size of letters.
pub const LETTERS: Icon = &[(
    "M2.5 19L8.5 5l6 14M4.8 14h7.4M15 19l3.2-7.5 3.3 7.5M16.2 16.5h4",
    0.0,
    S,
    0,
)];
/// Size of step badges.
pub const DOTS: Icon = &[(
    "M8 16A2.5 2.5 0 1 1 3 16A2.5 2.5 0 1 1 8 16zM21.5 12A5.5 5.5 0 1 1 10.5 12A5.5 5.5 0 1 1 21.5 12z",
    1.0,
    0.0,
    0,
)];
pub const DELETE: Icon = &[("M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13", 0.0, S, 0)];
pub const DUPLICATE: Icon = &[("M4 4h11v11h-11zM19 9v10H9", 0.0, S, 0)];
pub const EDIT: Icon = &[(
    "M4 20l1-4.5L16.5 4l3.5 3.5L8.5 19zM14 6.5l3.5 3.5",
    0.0,
    S,
    0,
)];
pub const SAVE: Icon = &[("M5 4h11l3 3v13H5zM8 4v5h7V4M8 20v-6h8v6", 0.0, S, 0)];
pub const OPEN: Icon = &[("M10 5H5v14h14v-5M14 4h6v6M20 4l-9 9", 0.0, S, 0)];
pub const FOLDER: Icon = &[("M3.5 19V5.5h6l2 2.5h9v11z", 0.0, S, 0)];
pub const COLOR: Icon = &[(
    "M12 3c4 5 6 7.5 6 11a6 6 0 0 1 -12 0c0-3.5 2-6 6-11z",
    1.0,
    0.0,
    0,
)];
pub const CLOSE: Icon = &[("M7 7l10 10M17 7L7 17", 0.0, S, 0)];
pub const CHEVRON: Icon = &[("M7 10l5 5 5-5", 0.0, S, 0)];
pub const PICTURE: Icon = &[(
    "M4 8h3l1.5-2.5h7L17 8h3v11H4zM15.3 13A3.3 3.3 0 1 1 8.7 13A3.3 3.3 0 1 1 15.3 13z",
    0.0,
    S,
    0,
)];
pub const VIDEO: Icon = &[(
    "M5 6.5h8a2 2 0 0 1 2 2v7a2 2 0 0 1 -2 2h-8a2 2 0 0 1 -2 -2v-7a2 2 0 0 1 2 -2zM15 10.5l6-3v9l-6-3z",
    0.0,
    S,
    0,
)];
const SPEAKER: &str = "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z";
pub const SOUND: Icon = &[
    (SPEAKER, 0.0, S, 0),
    ("M15.5 9a4.5 4.5 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11", 0.0, S, 0),
];
pub const SOUND_OFF: Icon = &[(SPEAKER, 0.0, S, 0), ("M16 9.5l5 5M21 9.5l-5 5", 0.0, S, 0)];
const MICROPHONE: &str =
    "M12 3a3 3 0 0 1 3 3v5a3 3 0 0 1 -6 0v-5a3 3 0 0 1 3 -3zM5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3";
pub const MIC: Icon = &[(MICROPHONE, 0.0, S, 0)];
pub const MIC_OFF: Icon = &[(MICROPHONE, 0.0, S, 0), ("M4 3l16 18", 0.0, S, 0)];
pub const PAUSE: Icon = &[("M8.5 5.5v13M15.5 5.5v13", 0.0, 3.0, 0)];
pub const PLAY: Icon = &[("M8 5l11 7-11 7z", 1.0, S, 0)];

/// From corner to corner of a 24x24 grid, which leaves room for the two crop marks.
pub const BOLT: &str = "M14 2L4 13.5h7L9 22l11-12.5h-7z";

/// The bolt between its crop marks, `n` pixels large. `inset` and `bolt` are for a size of 24.
pub fn logo(cv: &Canvas, at: P, n: usize, inset: f32, bolt: f32, ink: u32) {
    let s = n as f32;
    let k = s / 24.0;
    let center = at + p(s / 2.0, s / 2.0);
    cv.svg(BOLT, center, k * bolt, 1.0, 0.0, 0, ink, 1.0);
    // Whole pixels, so the marks stay sharp in the tray
    let w = (2.1 * k).round().max(1.0);
    let inset = (inset * k).round();
    let arm = (6.0 * k).round();
    let far = s - inset;
    for (x, y, w, h) in [
        (inset, inset, arm, w),
        (inset, inset, w, arm),
        (far - arm, far - w, arm, w),
        (far - w, far - arm, w, arm),
    ] {
        cv.fill(r(at.x + x, at.y + y, w, h), ink, 1.0);
    }
}

/// For the tray: in one color without a tile, like the icons of Windows next to it. The pixels have
/// straight alpha.
pub fn tray(gfx: &Rc<Gfx>, n: usize, ink: u32, recording: bool) -> Result<Vec<u32>> {
    let area = r(0.0, 0.0, n as f32, n as f32);
    let mut cv = Canvas::new(gfx, area)?;
    cv.draw(area, |cv| logo(cv, P::default(), n, 1.0, 1.0, ink));
    let k = n as f32 / 24.0;
    let (dot, size) = (p(18.0, 6.0) * k, 5.2 * k);
    let mut out = vec![];
    cv.rows(area, |_, y, row| {
        for (x, q) in row.iter().enumerate() {
            let far = p(x as f32 + 0.5, y as f32 + 0.5).dist(dot);
            // How much of the pixel a circle covers
            let covers = |size: f32| (size + 0.5 - far).clamp(0.0, 1.0);
            let alpha = (q >> 24) as f32;
            out.push(match recording {
                false => (alpha as u32) << 24 | ink,
                true if covers(size) > 0.0 => ((covers(size) * 255.0) as u32) << 24 | 0xf0443e,
                // A gap around the dot
                true => ((alpha * (1.0 - covers(size + 1.6 * k))) as u32) << 24 | ink,
            });
        }
    });
    Ok(out)
}
