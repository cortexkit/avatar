//! The grown skin: small features of the outline itself, a shoulder, a
//! notch, a hump.
//!
//! Every version moves the outline by two dozen knots along its length, but
//! only by a unit or two, too little to see. Version 4 reads the same knots
//! again and makes the few strongest real features. Between them a smooth
//! creature has long calm curves: its knots move it less than they did.

use super::Grow;
use crate::coat::{cumulative, skin_half};
use crate::geom::{clamp, max, smooth01, unit, P};

/// How far the strongest feature moves the skin, in frame units.
const REACH: f64 = 9.0;
/// The first of the knots every version reads, and how many there are.
const KNOTS: usize = 2433;
const COUNT: usize = 24;

/// The right half of the outline (frame units, crown to base) with the skin
/// every version gives it and the grown features on top. `depth(x, y)` is how
/// far inside the body a point lies: a thin limb or a small lobe moves less
/// than a broad flank, so it never closes on itself or becomes a wing. A coat hides
/// most of what the skin does, and what still shows under it only looks
/// untidy, so there the skin stays calmer. `eyes` is the height of the eye
/// line.
pub fn grow_skin(
    g: &Grow,
    half: &[P],
    bottom_y: f64,
    coated: bool,
    eyes: f64,
    depth: &dyn Fn(f64, f64) -> f64,
) -> Vec<P> {
    let skin = skin_half(&g.r, half, bottom_y, if coated { 1.0 } else { 0.5 });
    let features = g.features(KNOTS, COUNT, if coated { 0.5 * REACH } else { REACH });
    let cum = cumulative(&skin);
    let total = max(cum[cum.len() - 1], 1e-9);
    let n = skin.len();
    skin.iter()
        .enumerate()
        .map(|(i, &q)| {
            let a = skin[i.saturating_sub(2)];
            let b = skin[(i + 2).min(n - 1)];
            let t = unit(b[0] - a[0], b[1] - a[1]);
            let (nx, ny) = (t[1], -t[0]);
            const PROBE: f64 = 24.0;
            let thick = clamp(
                depth(q[0] - nx * PROBE, q[1] - ny * PROBE) / PROBE,
                0.0,
                1.0,
            );
            // The base stays flat on the ground, and the crown falls round
            // from the axis: a hump on its shoulder would make a flat top or
            // a corner of it.
            let base = 1.0 - smooth01((q[1] - (bottom_y - 16.0)) / 8.0);
            let crown = smooth01((cum[i] - 6.0) / 48.0);
            // A narrow dome keeps its form too: a hollow as deep as a broad
            // flank has would make a knob of it.
            let most = 0.11 * (q[0] - 120.0);
            // Beside the eyes the skin does not move in, nor just above them,
            // where extra eyes are.
            let near = (q[1] - eyes).abs() / g.picks.eye_size;
            let near = if q[1] < eyes { near / 2.4 } else { near };
            let least = -most * smooth01((near - 1.3) / 1.2);
            let d = clamp(features.at(cum[i] / total), least, most) * thick * base * crown;
            if i == 0 || i == n - 1 {
                q
            } else {
                [q[0] + nx * d, q[1] + ny * d]
            }
        })
        .collect()
}
