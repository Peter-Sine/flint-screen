//! Draws the program icon: `cargo run --example icon` writes `assets/icon.ico`, and `shots/icon.png`
//! to look at, with the ones for the tray that the program draws itself.

use flint_screen::canvas::*;
use flint_screen::geom::*;
use flint_screen::icons;
use flint_screen::image::Image;
use flint_screen::model::INK;

const TILE: u32 = 0xffc93c;
const SIZES: [usize; 9] = [16, 20, 24, 28, 32, 40, 48, 64, 256];

fn icon(cv: &Canvas, at: P, n: usize) {
    let s = n as f32;
    cv.round(r(at.x, at.y, s, s), 5.5 * s / 24.0, TILE, 1.0);
    icons::logo(cv, at, n, 3.2, 0.86, INK);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let gfx = Gfx::new()?;
    // A header, one entry per size, then the pictures
    let (mut head, mut body) = (vec![0, 0, 1, 0, SIZES.len() as u8, 0], vec![]);
    for n in SIZES {
        let area = r(0.0, 0.0, n as f32, n as f32);
        let mut cv = Canvas::new(&gfx, area)?;
        cv.draw(area, |cv| icon(cv, P::default(), n));
        let mut px: Vec<u32> = vec![];
        cv.rows(area, |_, _, row| px.extend_from_slice(row));
        let data = pixels(n, &px);
        head.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        head.extend((data.len() as u32).to_le_bytes());
        head.extend(((6 + 16 * SIZES.len() + body.len()) as u32).to_le_bytes());
        body.extend(data);
    }
    head.extend(body);
    std::fs::create_dir_all("assets")?;
    std::fs::write("assets/icon.ico", head)?;

    let area = r(0.0, 0.0, 1300.0, 300.0);
    let mut cv = Canvas::new(&gfx, area)?;
    cv.draw(area, |cv| {
        cv.fill(area, 0xf0f3f2, 1.0);
        cv.fill(r(650.0, 0.0, 650.0, 300.0), 0x1c1c1c, 1.0);
        for left in [20.0, 670.0] {
            let mut x = left;
            for n in SIZES {
                icon(cv, p(x, 20.0), n);
                x += n as f32 + 10.0;
            }
        }
    });
    for (left, ink, back) in [(20.0, 0, 0xf0f3f2), (670.0, 0xffffff, 0x1c1c1c)] {
        for (y, recording) in [(110.0, false), (170.0, true)] {
            let mut x = left;
            for n in &SIZES[..7] {
                let mut px = icons::tray(&gfx, *n, ink, recording)?;
                px.iter_mut().for_each(|q| *q = over(*q, back));
                cv.put(&Image { w: *n, h: *n, px }, p(x, y));
                x += *n as f32 + 10.0;
            }
        }
    }
    std::fs::create_dir_all("shots")?;
    cv.save_png("shots/icon.png")?;
    Ok(())
}

fn over(q: u32, back: u32) -> u32 {
    let a = q >> 24;
    let part = |c: u32, i: u32| (c >> i) & 255;
    let mix = |i| (part(q, i) * a + part(back, i) * (255 - a)) / 255;
    0xff00_0000 | mix(16) << 16 | mix(8) << 8 | mix(0)
}

/// A bitmap as icons store it: bottom row first, straight alpha, then an unused mask.
fn pixels(n: usize, px: &[u32]) -> Vec<u8> {
    let mut out = vec![];
    for v in [40, n as u32, n as u32 * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    for row in px.chunks_exact(n).rev() {
        for q in row {
            let a = q >> 24;
            let c = |i: u32| (((q >> i) & 255) * 255 + a / 2).checked_div(a).unwrap_or(0);
            let c = |i| c(i).min(255);
            out.extend((a << 24 | c(16) << 16 | c(8) << 8 | c(0)).to_le_bytes());
        }
    }
    out.resize(out.len() + n * n.div_ceil(32) * 4, 0);
    out
}
