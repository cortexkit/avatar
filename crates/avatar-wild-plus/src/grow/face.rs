//! Fine amounts of the face: the size of the nose, the muzzle and the shine
//! in the eyes, how far the pupils look in, the arch of the brows, the
//! blush, and each whisker's length and bend.
//!
//! The kind of nose, brows and mouth and the size of the eyes stay version
//! 3's, because a creature is known by them. These only take the stamped look off them.

use super::genes::{FACE, WHISKERS};
use super::Grow;

/// The fine amounts of one face. [`Self::PLAIN`] leaves it as version 3
/// draws it.
#[derive(Clone, Copy, Debug)]
pub struct FaceGrow {
    /// Factors on the nose's width and height.
    pub nose: [f64; 2],
    /// Factors on the width and height of a muzzle or of whisker pads.
    pub muzzle: [f64; 2],
    /// The factor on the shine in an eye.
    pub shine: f64,
    /// How far each pupil looks toward the nose, in eye radii.
    pub look: f64,
    /// How far a brow arches in its middle, in eye radii, and the factor on
    /// its length. It hardly dips: a brow that sags toward its eye scowls.
    pub arch: f64,
    pub brow: f64,
    /// Factors on the blush's width and height, how far down it moves in eye
    /// radii, and how far out.
    pub blush: [f64; 2],
    pub blush_down: f64,
    pub blush_out: f64,
    /// The factor on the size of teeth and tusks.
    pub teeth: f64,
    /// Each whisker's length as a factor, from the top one down, its lean
    /// and how far it bends, both as shares of its length.
    pub whiskers: [[f64; 3]; 3],
}

impl FaceGrow {
    pub const PLAIN: FaceGrow = FaceGrow {
        nose: [1.0; 2],
        muzzle: [1.0; 2],
        shine: 1.0,
        look: 0.0,
        arch: 0.0,
        brow: 1.0,
        blush: [1.0; 2],
        blush_down: 0.0,
        blush_out: 0.0,
        teeth: 1.0,
        whiskers: [[1.0, 0.0, 0.0]; 3],
    };

    pub fn read(g: &Grow) -> Self {
        let o = FACE;
        Self {
            nose: [g.fine(o, 0.78, 1.25), g.fine(o + 1, 0.8, 1.25)],
            muzzle: [g.fine(o + 2, 0.86, 1.16), g.fine(o + 3, 0.86, 1.14)],
            shine: g.fine(o + 4, 0.65, 1.35),
            look: 0.13 * g.signed(o + 5),
            arch: 0.1 + 0.26 * g.signed(o + 6),
            brow: g.fine(o + 7, 0.8, 1.2),
            blush: [g.fine(o + 8, 0.7, 1.3), g.fine(o + 9, 0.7, 1.35)],
            blush_down: 0.22 * g.signed(o + 10),
            blush_out: 0.16 * g.signed(o + 11),
            teeth: g.fine(o + 12, 0.8, 1.25),
            whiskers: std::array::from_fn(|i| {
                let w = WHISKERS + 3 * i;
                [
                    g.fine(w, 0.6, 1.35),
                    0.12 * g.signed(w + 1),
                    0.24 * g.signed(w + 2),
                ]
            }),
        }
    }
}
