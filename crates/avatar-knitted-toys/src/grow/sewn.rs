//! The grown forms of what is sewn on flat: the snout, the belly patch, the
//! spots and the heart. Each keeps its kind's shape and takes its own
//! proportions, its own place and an outline of its own: a slightly uneven
//! round, as cut by hand, never a jagged one.

use super::genes::{self, Genes};
use super::tubes::Blob;

/// A snout: a muzzle, a pig's snout, a bill or a beak.
#[derive(Clone, Copy, Debug)]
pub struct SnoutForm {
    /// The outline, the same left and right.
    pub edge: Blob,
    /// Five numbers from -1 to 1 that shape a beak, which is cut from felt
    /// and has corners.
    pub beak: [f64; 5],
    /// The size, and the height over the width, as multiples of the kind's.
    pub size: f64,
    pub tall: f64,
    /// A pig's nostrils: how far apart, how wide, how tall and how high they
    /// are, as multiples of the kind's, and how far they slant.
    pub nostrils: [f64; 5],
}

/// The belly patch.
#[derive(Clone, Copy, Debug)]
pub struct BellyForm {
    pub edge: Blob,
    /// The width and height, as multiples of the kind's.
    pub wide: f64,
    pub tall: f64,
    /// How far down it sits, as a share of its own height.
    pub down: f64,
}

/// One pair of spots.
#[derive(Clone, Copy, Debug)]
pub struct SpotForm {
    pub edge: Blob,
    /// How far round the body and how far in from its edge the spot moves,
    /// as shares of its own radius.
    pub along: f64,
    pub depth: f64,
    /// The size and the height over the width, as multiples of the kind's,
    /// and the tilt in radians.
    pub size: f64,
    pub tall: f64,
    pub tilt: f64,
}

/// The heart: its size, width and the depth of its tip as multiples of the
/// kind's, its extra turn, and how far it moves across and down as shares of
/// its size.
#[derive(Clone, Copy, Debug)]
pub struct HeartForm {
    pub size: f64,
    pub wide: f64,
    pub tip: f64,
    pub turn: f64,
    pub shift: [f64; 2],
}

/// Everything sewn on flat.
#[derive(Clone, Copy, Debug)]
pub struct Sewn {
    pub snout: SnoutForm,
    pub belly: BellyForm,
    pub spots: [SpotForm; 5],
    pub heart: HeartForm,
}

/// Reads the regions of what is sewn on flat.
pub fn read(bytes: &[u8; avatar_svg::wild::GENOME_LEN]) -> Sewn {
    let snout = Genes::new(bytes, genes::SNOUT);
    let belly = Genes::new(bytes, genes::BELLY);
    let spots = Genes::new(bytes, genes::SPOTS);
    let near = |g: Genes, i: usize, r: f64| 1.0 + r * g.signed(i);
    Sewn {
        snout: SnoutForm {
            edge: Blob::even(snout, 0, 0.13),
            beak: std::array::from_fn(|k| snout.signed(k)),
            size: near(snout, 5, 0.12),
            tall: near(snout, 6, 0.14),
            nostrils: [
                near(snout, 7, 0.25),
                near(snout, 8, 0.4),
                near(snout, 9, 0.35),
                0.18 * snout.signed(10),
                0.5 * snout.signed(11),
            ],
        },
        belly: BellyForm {
            edge: Blob::read(belly, 0, 0.22),
            wide: near(belly, 8, 0.26),
            tall: near(belly, 9, 0.24),
            down: 0.18 * belly.signed(10),
        },
        spots: std::array::from_fn(|k| {
            let i = 8 * k;
            let [a, b, c] = [5, 6, 7].map(|j| 0.26 * spots.signed(i + j));
            SpotForm {
                edge: Blob([a, b, c, -b, -a, b, -c, c]),
                along: 0.9 * spots.signed(i),
                depth: 0.9 * spots.signed(i + 1),
                size: near(spots, i + 2, 0.38),
                tall: near(spots, i + 3, 0.25),
                tilt: 1.2 * spots.signed(i + 4),
            }
        }),
        heart: HeartForm {
            size: near(spots, 40, 0.25),
            wide: near(spots, 41, 0.18),
            tip: near(spots, 42, 0.25),
            turn: 0.3 * spots.signed(43),
            shift: [0.5 * spots.signed(44), 0.5 * spots.signed(45)],
        },
    }
}
