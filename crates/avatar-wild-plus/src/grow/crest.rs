//! What stands on the crown: each plate of a ridge, lobe of a comb, ray of a
//! sail and leaf of a sprout gets a height, a width and a tilt of its own.

use super::genes::CREST;
use super::limbs::LimbGrow;
use super::Grow;
use crate::geom::clamp;

/// How one crest is grown. [`Self::PLAIN`] leaves it as version 3 draws it.
#[derive(Clone, Copy, Debug)]
pub struct CrestGrow {
    /// Factors on the crest's height and on its width or spread.
    pub tall: f64,
    pub wide: f64,
    /// Each piece's height and width as factors, and its tilt in radians.
    pub pieces: [[f64; 3]; 6],
    /// How a crest with a stem or a single body bends and thins.
    pub stem: LimbGrow,
}

impl CrestGrow {
    pub const PLAIN: CrestGrow = CrestGrow {
        tall: 1.0,
        wide: 1.0,
        pieces: [[1.0, 1.0, 0.0]; 6],
        stem: LimbGrow::PLAIN,
    };

    /// The growth of a crest: a `comb` keeps close to the middle of the
    /// crown and rises there, because a row of even lobes from ear to ear
    /// reads as a cap of hair.
    pub fn read(g: &Grow, comb: bool) -> Self {
        let o = CREST;
        // A stem may bend more than the horn or the peak a crest can also
        // be, which stay close to upright.
        let mut stem = LimbGrow::read(g, o + 24, 1);
        stem.len = 1.0;
        Self {
            tall: g.fine(o, 0.72, 1.25),
            wide: g.fine(o + 1, 0.74, if comb { 1.0 } else { 1.22 })
                * (if comb { 0.8 } else { 1.0 }),
            pieces: std::array::from_fn(|i| {
                let p = o + 4 + 3 * i;
                [
                    g.fine(p, 0.58, 1.4),
                    g.fine(p + 1, 0.76, 1.25),
                    0.2 * g.signed(p + 2),
                ]
            }),
            stem,
        }
    }

    /// The factor on the height of a comb's lobe at `u`, from -1 at one end
    /// of the comb to 1 at the other: the comb rises to its middle.
    pub fn rise(u: f64) -> f64 {
        clamp(1.28 - 0.5 * u * u, 0.7, 1.3)
    }
}
