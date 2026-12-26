//! Draws the program icon: `cargo run --example icon` writes `assets/icon.ico`, the same with a red
//! dot for the tray while recording as `assets/recording.ico`, and `shots/icon.png` to look at.

use flint_screen::canvas::*;
use flint_screen::geom::*;
use flint_screen::model::INK;

const TILE: u32 = 0xffc93c;
// On a 24x24 grid. It runs from corner to corner, which leaves room for the two crop marks.
const BOLT: &str = "M14 2L4 13.5h7L9 22l11-12.5h-7z";
const SIZES: [usize; 9] = [16, 20, 24, 28, 32, 40, 48, 64, 256];

fn icon(cv: &Canvas, at: P, n: usize, recording: bool) {
    let s = n as f32;
    let k = s / 24.0;
    let tile = r(at.x, at.y, s, s);
    cv.round(tile, 5.5 * k, TILE, 1.0);
    cv.svg(BOLT, tile.center(), k * 0.86, 1.0, 0.0, 0, INK, 1.0);
    // Whole pixels, so the marks stay sharp in the tray
    let w = (2.1 * k).round().max(1.0);
    let inset = (3.2 * k).round();
    let arm = (6.0 * k).round();
    let far = s - inset;
    for (x, y, w, h) in [
        (inset, inset, arm, w),
        (inset, inset, w, arm),
        (far - arm, far - w, arm, w),
        (far - w, far - arm, w, arm),
    ] {
        cv.fill(r(at.x + x, at.y + y, w, h), INK, 1.0);
    }
    if recording {
        let c = at + p(17.5, 6.5) * k;
        cv.dot(c, 6.5 * k, 0xffffff, 1.0);
        cv.dot(c, 5.3 * k, 0xe5322d, 1.0);
    }
}

fn write(
    gfx: &std::rc::Rc<Gfx>,
    sizes: &[usize],
    recording: bool,
    file: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    // A header, one entry per size, then the pictures
    let (mut head, mut body) = (vec![0, 0, 1, 0, sizes.len() as u8, 0], vec![]);
    for &n in sizes {
        let area = r(0.0, 0.0, n as f32, n as f32);
        let mut cv = Canvas::new(gfx, area)?;
        cv.draw(area, |cv| icon(cv, P::default(), n, recording));
        let mut px: Vec<u32> = vec![];
        cv.rows(area, |_, _, row| px.extend_from_slice(row));
        let data = pixels(n, &px);
        head.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        head.extend((data.len() as u32).to_le_bytes());
        head.extend(((6 + 16 * sizes.len() + body.len()) as u32).to_le_bytes());
        body.extend(data);
    }
    head.extend(body);
    std::fs::create_dir_all("assets")?;
    std::fs::write(file, head)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let gfx = Gfx::new()?;
    write(&gfx, &SIZES, false, "assets/icon.ico")?;
    // Only ever in the tray, so without the large ones
    write(&gfx, &SIZES[..6], true, "assets/recording.ico")?;

    let area = r(0.0, 0.0, 1300.0, 300.0);
    let mut cv = Canvas::new(&gfx, area)?;
    cv.draw(area, |cv| {
        cv.fill(area, 0xf0f3f2, 1.0);
        cv.fill(r(650.0, 0.0, 650.0, 300.0), 0x1c1c1c, 1.0);
        for left in [20.0, 670.0] {
            let mut x = left;
            for n in SIZES {
                icon(cv, p(x, 20.0), n, false);
                if n <= 48 {
                    icon(cv, p(x, 30.0 + n as f32), n, true);
                }
                x += n as f32 + 10.0;
            }
        }
    });
    std::fs::create_dir_all("shots")?;
    cv.save_png("shots/icon.png")?;
    Ok(())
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
