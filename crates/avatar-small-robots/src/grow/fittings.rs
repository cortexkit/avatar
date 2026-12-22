//! Grown fittings: what version 4 shapes on top of the head, at its
//! sides, behind it and between it and the chassis.
//!
//! Each fitting keeps the kind version 3 picks and takes proportions of its
//! own. A mast is a line with its own height, two bends and a thickness
//! that changes along it, ending in a tip of its own proportions. A side
//! fitting is a turned part, its widths along its axis moved by the genes.
//! A cable and a pipe follow curves of their own, and a neck has its own
//! widths along it and its own rings.

use crate::grow::genes::Genes;

/// One mast's shape: how much longer, its lower and upper half's bends in
/// degrees, and its thickness at the root and at the tip.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MastShape {
    pub(crate) len: f64,
    pub(crate) bend: [f64; 2],
    pub(crate) w: [f64; 2],
}

/// What stands on top of the head, grown: up to three masts (in the order
/// version 3 lays them out), the proportions of their tips, and those of
/// the fittings that stand on a stem.
#[derive(Clone, Debug)]
pub(crate) struct TopShape {
    pub(crate) masts: [MastShape; 3],
    /// A ball tip's size, a fork's spread and length, an arrow's width and
    /// length, as multiples of version 3's.
    pub(crate) tip: [f64; 5],
    /// A dish's width and depth, a bulb's size, a beacon's width and
    /// height, and a loop's size, as multiples.
    pub(crate) stem: [f64; 6],
    /// A zigzag's or a coil's amplitude, as a multiple, and how many turns
    /// it has more or fewer than version 3's.
    pub(crate) coil: [f64; 2],
    /// The collar each mast stands in: its half-width and height in units
    /// (a half-width of 0 for none).
    pub(crate) collars: [[f64; 2]; 3],
}

impl TopShape {
    /// Reads the top region: five bytes for each mast (length, the two
    /// bends, the two thicknesses), then the tips (15 to 19), the stems (20
    /// to 25), the coil (26, 27) and two bytes for each mast's collar (28
    /// to 33; a collar is there from 90 up).
    pub(crate) fn read(g: Genes) -> Self {
        let mast = |i: usize| MastShape {
            len: g.lin(i, 0.78, 1.3),
            bend: [g.centred(i + 1) * 14.0, g.centred(i + 2) * 22.0],
            w: [g.lin(i + 3, 2.6, 5.2), g.lin(i + 4, 1.8, 3.6)],
        };
        Self {
            masts: [mast(0), mast(5), mast(10)],
            tip: [15, 16, 17, 18, 19].map(|i| g.lin(i, 0.75, 1.35)),
            stem: [20, 21, 22, 23, 24, 25].map(|i| g.lin(i, 0.78, 1.28)),
            coil: [g.lin(26, 0.7, 1.35), g.centred(27)],
            collars: [28, 30, 32].map(|i| {
                if g.byte(i) >= 90 {
                    [g.lin(i, 3.0, 6.0), g.lin(i + 1, 2.0, 4.5)]
                } else {
                    [0.0, 0.0]
                }
            }),
        }
    }
}

/// A side fitting grown as a turned part: its length along its axis, the
/// widths of its stages, how far its rod rises, the size of what ends it,
/// and how many slots or ribs it has more or fewer than version 3's.
#[derive(Clone, Debug)]
pub(crate) struct SideShape {
    pub(crate) len: f64,
    pub(crate) widths: [f64; 3],
    pub(crate) rise: f64,
    pub(crate) end: f64,
    pub(crate) count: f64,
}

impl SideShape {
    /// Reads the side region: 0 the length, 1 to 3 the stages' widths, 4
    /// the rise, 5 the end, 6 the count.
    pub(crate) fn read(g: Genes) -> Self {
        Self {
            len: g.lin(0, 0.75, 1.35),
            widths: [1, 2, 3].map(|i| g.lin(i, 0.7, 1.35)),
            rise: g.centred(4),
            end: g.lin(5, 0.75, 1.35),
            count: g.centred(6),
        }
    }
}

/// A cable's or a pipe's own curve: how far a cable sags or swings out, its
/// thickness and its plug, and how high a pipe rises before it bends, how
/// far it leans, its thickness and its cap.
#[derive(Clone, Debug)]
pub(crate) struct BackShape {
    pub(crate) sag: f64,
    pub(crate) reach: f64,
    pub(crate) thick: f64,
    pub(crate) plug: f64,
    pub(crate) rise: f64,
    pub(crate) lean: f64,
    pub(crate) cap: f64,
}

impl BackShape {
    /// Reads the back region: 0 to 3 the cable's sag, reach, thickness and
    /// plug, 4 to 6 the pipe's rise, lean and cap (the thickness is shared).
    pub(crate) fn read(g: Genes) -> Self {
        Self {
            sag: g.centred(0),
            reach: g.lin(1, 0.85, 1.25),
            thick: g.lin(2, 0.75, 1.35),
            plug: g.lin(3, 0.8, 1.3),
            rise: g.lin(4, 0.7, 1.45),
            lean: g.lin(5, 0.6, 1.5),
            cap: g.lin(6, 0.75, 1.4),
        }
    }
}

/// A neck's widths at its top, middle and base, as multiples of its width,
/// how many rings it has more or fewer than version 3's, and how the stages
/// of a piston or a collar are split.
#[derive(Clone, Debug)]
pub(crate) struct NeckShape {
    pub(crate) widths: [f64; 3],
    pub(crate) rings: f64,
    pub(crate) split: f64,
    pub(crate) waist: f64,
}

impl NeckShape {
    /// Reads the neck region: 0 to 2 the widths, 3 the rings, 4 the split,
    /// 5 the width of a stack's waist joint.
    pub(crate) fn read(g: Genes) -> Self {
        Self {
            widths: [0, 1, 2].map(|i| g.lin(i, 0.72, 1.3)),
            rings: g.centred(3),
            split: g.lin(4, 0.3, 0.7),
            waist: g.lin(5, 0.75, 1.3),
        }
    }
}
