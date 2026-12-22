//! Grown faces: the housings round the eyes, the brows and the mouth's
//! panel and teeth of version 4.
//!
//! The eyes keep their kind and nearly their size. Each housing takes its
//! own rim (how thick, how square), sometimes a thin ring round it and
//! screws at places of its own; each brow its own length, thickness, gap,
//! slant and arch; a display mouth its own panel; a grille its own band and
//! teeth; a screen its own corners and bezel.

use crate::grow::genes::Genes;

/// The grown proportions of a face. Every number is a multiple of version
/// 3's unless it says otherwise.
#[derive(Clone, Debug)]
pub(crate) struct FaceShape {
    /// How far the glass of a lens moves into or out of its rim, as a
    /// share of its radius.
    pub(crate) glass: f64,
    /// How square the rim of a housing is: its corners, as a multiple.
    pub(crate) rim: f64,
    /// The gap from a housing to a thin ring round it, in units; 0 for
    /// none.
    pub(crate) ring: f64,
    /// Screws on each rim, and where the first one is, in degrees.
    pub(crate) screws: u32,
    pub(crate) screw_at: f64,
    /// A brow's length, thickness and gap over the eye, its slant at rest
    /// (a share of its length) and how far its middle arches up (a share of
    /// its length; below 0 it dips).
    pub(crate) brow: [f64; 5],
    /// A display mouth's panel: its margin, its half-height and its corner.
    pub(crate) panel: [f64; 3],
    /// A grille's band and the width of its bars.
    pub(crate) teeth: [f64; 2],
    /// A slot's depth.
    pub(crate) slot: f64,
    /// A screen's corner and its bezel.
    pub(crate) screen: [f64; 2],
}

impl FaceShape {
    /// Reads the face region: 0 the glass, 1 the rim, 2 the ring (it is
    /// there from 150 up), 3 and 4 the screws, 5 to 9 the brow, 10 to 12
    /// the panel, 13 and 14 the teeth, 15 the slot, 16 and 17 the screen.
    pub(crate) fn read(g: Genes) -> Self {
        Self {
            glass: 0.05 * g.centred(0),
            rim: g.lin(1, 0.55, 1.35),
            ring: if g.byte(2) >= 150 {
                g.lin(2, 1.6, 3.6)
            } else {
                0.0
            },
            screws: u32::from(g.byte(3)) * 5 / 256,
            screw_at: g.lin(4, 0.0, 90.0),
            brow: [
                g.lin(5, 0.8, 1.25),
                g.lin(6, 0.8, 1.3),
                g.lin(7, 0.75, 1.3),
                0.1 * g.centred(8),
                0.16 * g.centred(9),
            ],
            panel: [
                g.lin(10, 0.65, 1.45),
                g.lin(11, 0.82, 1.2),
                g.lin(12, 0.3, 1.3),
            ],
            teeth: [g.lin(13, 0.8, 1.25), g.lin(14, 0.75, 1.5)],
            slot: g.lin(15, 0.8, 1.25),
            screen: [g.lin(16, 0.6, 1.4), g.lin(17, 0.75, 1.35)],
        }
    }
}
