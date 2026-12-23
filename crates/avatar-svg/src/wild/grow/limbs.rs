//! Grown limbs.

use super::trunk::nearest;
use super::Pt;
use crate::wild::merge::Poly;
use crate::wild::shape::{extremity_outline, Extremity};

/// The right copy of limb `e`, whose root is on a body of radius `ring_r`.
/// `body` is the trunk's closed outline.
///
/// Its root reaches further into the body than version 5's. The earlier
/// limb starts just under the skin with a square end, which a knot that
/// draws the skin in beside it would bare. And on a body that misses its
/// own ring's middle the earlier limb starts outside the skin, a gap away
/// from it.
pub(super) fn outline(e: &Extremity, ring_r: f64, mean_r: f64, body: &[Pt]) -> Vec<Pt> {
    let mut out = extremity_outline(e, ring_r, mean_r, false);
    let (first, last) = (out[0], out[out.len() - 1]);
    let root = ((first.0 + last.0) / 2.0, (first.1 + last.1) / 2.0);
    let depth = -Poly::new(body, 1).sdf(root.0, root.1);
    // Towards the ring's middle from inside the skin, and through the
    // nearest skin from outside it.
    let inner = if depth > 0.0 {
        (0.5 * root.0, 0.5 * root.1)
    } else {
        let skin = nearest(body, root);
        let further = 1.0 + 0.2 * mean_r / depth.abs().max(1e-9);
        (
            root.0 + (skin.0 - root.0) * further,
            root.1 + (skin.1 - root.1) * further,
        )
    };
    let shift = |p: Pt| {
        (
            inner.0 + 0.6 * (p.0 - root.0),
            inner.1 + 0.6 * (p.1 - root.1),
        )
    };
    out.insert(0, shift(first));
    out.push(shift(last));
    out
}
