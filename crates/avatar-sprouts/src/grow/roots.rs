//! Grown legs: each root a sprout stands on has a length, two bends, a
//! thickness at three places and toes of its own.
//!
//! The two legs of a pair share most of their shape and differ a little.
//! Every foot stays on the ground, so a sprout still stands on all of them.

use super::{genes, Grow};
use crate::maths::clamp;
use crate::roots::{LegOwn, Roots, ROOT_LAYOUTS};

/// How many bytes a pair of legs has: eight for the pair and six for each
/// of the two.
const BYTES: usize = 20;

/// Gives every leg its own shape, and the sprout longer or shorter legs.
pub(crate) fn shape_legs(gr: &Grow, roots: &mut Roots) {
    // Two pairs on each side stay apart: the hind feet move only outwards
    // and the fore feet only inwards.
    let hind = roots.legs.iter().any(|l| l.back);
    // Prop roots leave the flanks. A thick one there makes a thigh of the
    // whole side of the body.
    let flank = matches!(ROOT_LAYOUTS[roots.layout], "stilt" | "tripod");
    for (i, leg) in roots.legs.iter_mut().enumerate() {
        let back = leg.back;
        let o = genes::ROOTS + BYTES * (i % 4);
        // A leg's own number from its pair's gene and its own.
        let mix = |pair: usize, own: usize| 0.72 * gr.signed(o + pair) + 0.4 * gr.signed(own);
        let shape = |own: usize| {
            let foot = mix(0, own);
            let wide = mix(3, own + 1);
            LegOwn {
                foot: match (hind, back) {
                    (true, true) => 2.5 * (1.0 + foot),
                    (true, false) => -1.5 * (1.0 + foot),
                    _ => 4.5 * foot,
                },
                slack: if flank { 0.02 } else { 0.06 } * (1.0 + mix(1, own + 2)),
                knee: 0.5 + 0.14 * clamp(mix(2, own + 3), -1.0, 1.0),
                bow: [0.09 * mix(4, own + 4), -0.09 * mix(4, own + 5)],
                wide: [
                    if flank {
                        0.92 + 0.1 * wide
                    } else {
                        1.0 + 0.24 * wide
                    },
                    1.0 + 0.24 * mix(5, own + 3),
                    1.0 + 0.24 * mix(6, own + 4),
                ],
                toe: [1.0 + 0.3 * mix(7, own + 5), 1.0 + 0.2 * mix(5, own + 2)],
                toe_up: 0.22 * (1.0 + mix(6, own)),
            }
        };
        leg.own = Some([shape(o + 8), shape(o + 14)]);
    }
}

/// How much longer or shorter the legs are than version 3's.
pub(crate) fn length(gr: &Grow) -> f64 {
    gr.lin(genes::ROOTS + 80, 0.82, 1.4)
}
