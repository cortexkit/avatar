//! The grown skin: small features of the outline itself, a shoulder, a
//! notch, a hump.
//!
//! Every version moves the outline by two dozen knots along its length, but
//! only by a unit or two, too little to see. Version 4 reads the same knots
//! again and makes the few strongest real features. Between them a smooth
//! creature has long calm curves: its knots move it less than they did.

use super::Grow;
use crate::coat::{cumulative, skin_half};
use crate::geom::{clamp, max, min, smooth01, unit, P};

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
/// untidy, so there the skin stays calmer.
pub fn grow_skin(
    g: &Grow,
    half: &[P],
    bottom_y: f64,
    coated: bool,
    depth: &dyn Fn(f64, f64) -> f64,
) -> Vec<P> {
    let skin = skin_half(&g.r, half, bottom_y, if coated { 1.0 } else { 0.5 });
    let features = g.features(KNOTS, COUNT, if coated { 0.5 * REACH } else { REACH });
    let cum = cumulative(&skin);
    let total = max(cum[cum.len() - 1], 1e-9);
    let n = skin.len();
    let top = skin[0][1];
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
            // The base stays flat on the ground, and the crown round: it
            // hardly rises or dips where it crosses the axis.
            let base = 1.0 - smooth01((q[1] - (bottom_y - 16.0)) / 8.0);
            let crown = smooth01((q[0] - 120.0) / 12.0 + min((q[1] - top) / 12.0, 1.0));
            let d = features.at(cum[i] / total) * thick * base * crown;
            if i == 0 || i == n - 1 {
                q
            } else {
                [q[0] + nx * d, q[1] + ny * d]
            }
        })
        .collect()
}
