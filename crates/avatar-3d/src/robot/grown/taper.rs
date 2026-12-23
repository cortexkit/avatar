//! How deep a flat hull is at each height.
//!
//! An outline pulled straight back is a bar: from the side every hull would
//! be the same rectangle. So a hull that is narrower at some height is also
//! less deep there, by half as much, and a head that narrows to its top does
//! so from the side as well. The depth runs straight between rounded knees,
//! as on the outline: robots are built. Only depth changes, so the front
//! looks as it is drawn.

use super::shapes::simplified;

/// How much of what a hull lacks in width at a height it lacks in depth, and
/// the least share of its depth it keeps.
const SHARE: f64 = 0.5;
const LEAST: f64 = 0.75;
/// How much the depth may change over the face, which would fold otherwise:
/// with the most the straight runs stray added to each side, 0.05.
const CALM: f64 = 0.02;
/// The steepest the front may lean away from upright, as depth lost for a
/// unit of height.
const STEEPEST: f64 = 0.7;
/// How far the depth may stray from following the outline, as a share of
/// the depth: straight runs instead of waves.
const STRAY: f64 = 0.015;
/// How far to each side of a knee its rounding reaches, in robot units.
const KNEE: f64 = 5.0;
/// The least height between two cuts, in robot units: every cut through a
/// hull costs triangles all the way round it.
const APART: f64 = 1.0;
/// How many heights are looked at.
const HEIGHTS: usize = 64;

/// The share of its half depth a flat hull with this outline has at each
/// height, as heights with shares, between which it runs straight. `calm` is
/// the span of heights its face takes, if it has one.
pub fn profile(outline: &[[f64; 2]], half_depth: f64, calm: Option<[f64; 2]>) -> Vec<[f64; 2]> {
    let (lo, hi) = outline
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p[1]), hi.max(p[1]))
        });
    let step = (hi - lo) / (HEIGHTS - 1) as f64;
    let heights: Vec<f64> = (0..HEIGHTS).map(|i| lo + step * i as f64).collect();
    // Just inside the ends, where the outline still has a width.
    let widths: Vec<f64> = heights
        .iter()
        .map(|y| width_at(outline, y.clamp(lo + 0.02 * step, hi - 0.02 * step)))
        .collect();
    let widest = widths.iter().copied().fold(0.0, f64::max).max(1e-9);
    let mut share: Vec<f64> = widths
        .iter()
        .map(|w| (1.0 - SHARE * (1.0 - w / widest)).max(LEAST))
        .collect();
    if let Some([from, to]) = calm {
        flatten(&heights, &mut share, from.max(lo), to.min(hi));
    }
    // Nowhere steeper than allowed: the less deep side is raised.
    let most = STEEPEST * step / half_depth.max(1e-9);
    for i in 1..HEIGHTS {
        share[i] = share[i].max(share[i - 1] - most);
    }
    for i in (0..HEIGHTS - 1).rev() {
        share[i] = share[i].max(share[i + 1] - most);
    }
    // Straight runs: the line is simplified with shares and heights in one
    // measure.
    let scale = half_depth.max(1.0);
    let line: Vec<[f64; 2]> = heights
        .iter()
        .zip(&share)
        .map(|(y, q)| [*y, q * scale])
        .collect();
    let runs = simplified(&line, STRAY * scale);
    rounded(&runs)
        .into_iter()
        .map(|[y, d]| [y, d / scale])
        .collect()
}

/// How wide a closed outline is at a height.
fn width_at(outline: &[[f64; 2]], y: f64) -> f64 {
    let n = outline.len();
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..n {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        if (a[1] > y) != (b[1] > y) {
            let x = a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            (lo, hi) = (lo.min(x), hi.max(x));
        }
    }
    (hi - lo).max(0.0)
}

/// Raises the shares between `from` and `to` so that they change by no more
/// than [`CALM`], and those beyond so that they run on from there and reach
/// their own again at the hull's ends.
fn flatten(heights: &[f64], share: &mut [f64], from: f64, to: f64) {
    let inside: Vec<usize> = (0..heights.len())
        .filter(|&i| heights[i] >= from && heights[i] <= to)
        .collect();
    let (Some(&first), Some(&last)) = (inside.first(), inside.last()) else {
        return;
    };
    // One height more to each side, so that the whole span is calm.
    let (first, last) = (first.saturating_sub(1), (last + 1).min(share.len() - 1));
    let span = &share[first..=last];
    let most = span.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let least = span.iter().copied().fold(f64::INFINITY, f64::min);
    let keep = (CALM / (most - least).max(1e-9)).min(1.0);
    let calmed = |q: f64| most - (most - q) * keep;
    let raised = [
        calmed(share[first]) - share[first],
        calmed(share[last]) - share[last],
    ];
    for (i, q) in share.iter_mut().enumerate() {
        if i < first {
            *q += raised[0] * i as f64 / first as f64;
        } else if i > last {
            *q += raised[1] * (heights.len() - 1 - i) as f64 / (heights.len() - 1 - last) as f64;
        } else {
            *q = calmed(*q);
        }
    }
}

/// A line of straight runs with its knees cut by a short piece each, which
/// the normals smooth into a curve.
fn rounded(runs: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mix = |a: [f64; 2], b: [f64; 2], t: f64| [0, 1].map(|k| a[k] + (b[k] - a[k]) * t);
    let mut out = vec![runs[0]];
    for w in runs.windows(3) {
        let [a, k, b] = [w[0], w[1], w[2]];
        let reach = |end: [f64; 2]| {
            let run = (end[0] - k[0]).abs();
            (KNEE.min(0.4 * run) / run).min(1.0)
        };
        out.extend([mix(k, a, reach(a)), mix(k, b, reach(b))]);
    }
    let end = runs[runs.len() - 1];
    out.dedup_by(|b, a| b[0] - a[0] <= APART);
    while out.len() > 1 && end[0] - out[out.len() - 1][0] <= APART {
        out.pop();
    }
    out.push(end);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A trapezoid 100 wide at its base and 40 at its top, y down.
    const NARROWING: [[f64; 2]; 4] = [[-50.0, 0.0], [50.0, 0.0], [20.0, -90.0], [-20.0, -90.0]];

    fn at(profile: &[[f64; 2]], y: f64) -> f64 {
        profile
            .windows(2)
            .find(|w| y >= w[0][0] && y <= w[1][0])
            .map(|w| w[0][1] + (w[1][1] - w[0][1]) * (y - w[0][0]) / (w[1][0] - w[0][0]))
            .expect("a height of the hull")
    }

    #[test]
    fn a_narrowing_hull_loses_half_as_much_depth_and_never_too_much() {
        let p = profile(&NARROWING, 40.0, None);
        assert!((at(&p, -0.5) - 1.0).abs() < 0.03);
        // At a third of the way up it is 80 wide.
        assert!((at(&p, -30.0) - 0.9).abs() < 0.03);
        assert!((at(&p, -89.0) - LEAST).abs() < 0.03);
    }

    #[test]
    fn the_depth_hardly_changes_over_the_face() {
        let p = profile(&NARROWING, 40.0, Some([-70.0, -20.0]));
        let over: Vec<f64> = (0..=50).map(|i| at(&p, -70.0 + f64::from(i))).collect();
        let most = over.iter().copied().fold(0.0, f64::max);
        let least = over.iter().copied().fold(1.0, f64::min);
        assert!(most - least <= 0.05, "{least} to {most}");
        assert!(at(&p, -89.0) < least);
    }
}
