//! The grown face: the features version 3 picks, each with finer amounts of
//! its own. The eyes keep their kind and almost their size, because a
//! sprout is recognised by them; what varies is how they are set, where
//! they shine and look, and the course of the brows, cheeks and mouth.

use super::{genes, Grow};
use crate::face::FaceOwn;

/// The amounts of one face.
pub(crate) fn read(gr: &Grow) -> FaceOwn {
    let o = genes::FACE;
    let s = |i: usize| gr.signed(o + i);
    FaceOwn {
        size: gr.lin(o, 0.97, 1.05),
        aspect: 0.07 * s(1),
        gap: 0.12 * s(2),
        drop: 0.14 * s(3),
        wide: 0.16 * s(4),
        pupil: gr.lin(o + 5, 0.92, 1.12),
        look_in: gr.lin(o + 6, -0.08, 0.3),
        shine: gr.lin(o + 7, 0.78, 1.4),
        shine_turn: 0.7 * s(8),
        cheek: [gr.lin(o + 9, 0.72, 1.3), gr.lin(o + 10, 0.75, 1.35)],
        cheek_at: [0.14 * s(11), 0.16 * s(12)],
        brow: [0.09 * s(13), 0.14 * s(14), 0.14 * s(15), 0.12 * s(16)],
        brow_long: gr.lin(o + 17, 0.78, 1.18),
        brow_weight: gr.lin(o + 18, 0.75, 1.3),
        mouth_deep: gr.lin(o + 19, 0.7, 1.35),
        mouth_lift: 0.3 * s(20),
        tooth_at: 0.16 * s(21),
        tooth_long: gr.lin(o + 22, 0.7, 1.3),
        freckles: std::array::from_fn(|i| [0.12 * s(23 + 2 * i), 0.1 * s(24 + 2 * i)]),
        lid: 0.07 * s(29),
        iris: gr.lin(o + 30, 0.92, 1.1),
    }
}
