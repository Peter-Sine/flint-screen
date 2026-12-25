//! Curves: a Catmull-Rom spline through nodes, and fitting a freehand stroke to few nodes.

use crate::geom::*;

/// A phantom node beyond the end `b`, so the end tangent follows the bend and three nodes
/// describe a whole arc.
fn beyond(b: P, c: P, d: P) -> P {
    let k = (c.dist(b) / d.dist(c).max(1.0)).min(1.0);
    c - (c - b) * 3.0 + (d - c) * k
}

/// Points along the curve through `n` nodes. Two nodes give a straight line.
pub fn spline(n: &[P]) -> Vec<P> {
    if n.len() < 2 {
        return n.to_vec();
    }
    if n.len() == 2 {
        return (0..=20).map(|i| n[0].lerp(n[1], i as f32 / 20.0)).collect();
    }
    let mut out = Vec::with_capacity(n.len() * 16);
    for i in 0..n.len() - 1 {
        let (b, c) = (n[i], n[i + 1]);
        let a = if i > 0 { n[i - 1] } else { beyond(b, c, n[2]) };
        let d = n.get(i + 2).copied().unwrap_or_else(|| beyond(c, b, a));
        for j in usize::from(i > 0)..=16 {
            let t = j as f32 / 16.0;
            let q = b * 2.0
                + (c - a) * t
                + (a * 2.0 - b * 5.0 + c * 4.0 - d) * (t * t)
                + (b * 3.0 - a - c * 3.0 + d) * (t * t * t);
            out.push(q * 0.5);
        }
    }
    out
}

/// The point halfway along each stretch between nodes, where a new node can be pulled out.
pub fn midpoints(n: &[P]) -> Vec<P> {
    let s = spline(n);
    let per = (s.len() - 1) as f32 / (n.len() - 1) as f32;
    (0..n.len() - 1)
        .map(|i| s[((i as f32 + 0.5) * per).round() as usize])
        .collect()
}

/// Running length at each point.
pub fn lengths(line: &[P]) -> Vec<f32> {
    let mut l = 0.0;
    (0..line.len())
        .map(|i| {
            if i > 0 {
                l += line[i].dist(line[i - 1]);
            }
            l
        })
        .collect()
}

/// The point `d` along the line.
pub fn at(line: &[P], cum: &[f32], d: f32) -> P {
    let i = cum.partition_point(|&c| c < d).min(line.len() - 1);
    if i == 0 {
        return line[0];
    }
    let seg = cum[i] - cum[i - 1];
    line[i - 1].lerp(
        line[i],
        if seg > 0.0 {
            ((d - cum[i - 1]) / seg).min(1.0)
        } else {
            0.0
        },
    )
}

fn smooth(raw: &[P]) -> Vec<P> {
    (0..raw.len())
        .map(|i| {
            let m = 3.min(i).min(raw.len() - 1 - i);
            let win = &raw[i - m..=i + m];
            win.iter().fold(P::default(), |a, &q| a + q) * (1.0 / win.len() as f32)
        })
        .collect()
}

fn evenly(line: &[P], cum: &[f32], stretches: usize) -> Vec<P> {
    let len = cum[cum.len() - 1];
    (0..=stretches)
        .map(|k| at(line, cum, len * k as f32 / stretches as f32))
        .collect()
}

/// Detailed nodes to show while the stroke is still being drawn.
pub fn trace(raw: &[P]) -> Vec<P> {
    let line = smooth(raw);
    let cum = lengths(&line);
    let n = (cum[cum.len() - 1] / 30.0).round() as usize;
    evenly(&line, &cum, n.clamp(1, 60))
}

/// The fewest evenly spaced nodes whose curve stays close to the stroke. `k` is the display scale.
pub fn fit(raw: &[P], k: f32) -> Vec<P> {
    let line = smooth(raw);
    let cum = lengths(&line);
    let len = cum[cum.len() - 1];
    let tol = (len * 0.018).clamp(5.0 * k, 10.0 * k);
    for n in 1..10 {
        let nodes = evenly(&line, &cum, n);
        let curve = spline(&nodes);
        if line.iter().all(|&q| dist_to_line(q, &curve) <= tol) {
            return nodes;
        }
    }
    evenly(&line, &cum, 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(n: usize, f: impl Fn(f32) -> (f32, f32)) -> Vec<P> {
        (0..n)
            .map(|i| f(i as f32 / (n - 1) as f32))
            .map(|(x, y)| p(x, y))
            .collect()
    }

    #[test]
    fn strokes_get_few_handles() {
        let tau = std::f32::consts::TAU;
        let straight = stroke(60, |t| (t * 400.0, t * 90.0));
        let arc = stroke(60, |t| {
            (
                14.0 + 404.0 * t,
                318.0 - 269.0 * (1.0 - (1.0 - t).powf(1.7)),
            )
        });
        let s = stroke(60, |t| (t * 400.0, 70.0 * (t * tau).sin()));
        assert_eq!(fit(&straight, 1.0).len(), 2);
        assert_eq!(fit(&arc, 1.0).len(), 3);
        assert!(fit(&s, 1.0).len() <= 5);
    }

    #[test]
    fn fit_keeps_both_ends_and_survives_no_movement() {
        let arc = stroke(30, |t| (t * 300.0, 80.0 * (t * 3.0).sin()));
        let f = fit(&arc, 1.0);
        assert!(f[0].dist(arc[0]) < 0.01 && f[f.len() - 1].dist(arc[29]) < 0.01);
        let still = fit(&[p(5.0, 5.0); 4], 1.0);
        assert!(still.iter().all(|q| q.x.is_finite() && q.y.is_finite()));
    }

    #[test]
    fn spline_passes_through_its_nodes() {
        let n = [p(0.0, 0.0), p(50.0, 80.0), p(120.0, 20.0), p(200.0, 90.0)];
        let s = spline(&n);
        for q in n {
            assert!(s.iter().any(|z| z.dist(q) < 0.01));
        }
        assert_eq!(midpoints(&n).len(), 3);
    }
}
