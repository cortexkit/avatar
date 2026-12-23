//! The grown face: small amounts of its own for every feature. The eyes keep
//! their kind and their size, because they are what a creature is known by;
//! the brows, the mouth and the cheeks take their own curves within their
//! kinds, and the nose its own outline.

use super::genes::{self, Genes};
use super::tubes::Blob;

/// The amounts, each 0 or 1 for an ungrown face.
#[derive(Clone, Copy, Debug)]
pub struct FaceForm {
    pub eyes: EyeForm,
    pub brows: BrowForm,
    pub mouth: MouthForm,
    pub nose: NoseForm,
    pub cheeks: CheekForm,
}

/// The eyes. Factors but for the shifts, which are shares of the eye's
/// radius, and the angles, in radians.
#[derive(Clone, Copy, Debug)]
pub struct EyeForm {
    /// The highlight's place round the eye, its size and its height over
    /// its width.
    pub shine_turn: f64,
    pub shine: f64,
    pub shine_tall: f64,
    /// The small second highlight's size.
    pub glint: f64,
    /// The pupil of an iris, or the dark of a felt eye: its size, and how
    /// far it looks aside (outwards) and down.
    pub pupil: f64,
    pub look: [f64; 2],
    /// A felt eye's white: its width, its height and its tilt.
    pub white: [f64; 2],
    pub tilt: f64,
    /// A resting lid: how much more of the eye it covers, how it slants and
    /// how far its cut bows.
    pub lid: f64,
    pub lid_slant: f64,
    pub lid_bow: f64,
}

/// The brows.
#[derive(Clone, Copy, Debug)]
pub struct BrowForm {
    /// How far they move up or down and apart, in eye radii.
    pub drop: f64,
    pub apart: f64,
    /// Their extra slant in radians, and extra arch.
    pub slant: f64,
    pub arch: f64,
    /// Where along the brow the arch is highest: 0 in the middle.
    pub peak: f64,
    pub length: f64,
    pub weight: f64,
    /// How much thicker a felt brow's inner end is than its outer end.
    pub heavy: f64,
}

/// The mouth.
#[derive(Clone, Copy, Debug)]
pub struct MouthForm {
    pub width: f64,
    pub weight: f64,
    /// How far each corner is lifted (negative) or lowered at rest, as
    /// shares of the mouth's width: the left one, then the right.
    pub corners: [f64; 2],
    /// How much deeper the curve is, and how far its lowest point lies to
    /// one side.
    pub depth: f64,
    pub lean: f64,
    /// The teeth or fangs: how far apart, how wide, and how long the left
    /// and the right one are.
    pub apart: f64,
    pub tooth: f64,
    pub teeth: [f64; 2],
}

/// The nose.
#[derive(Clone, Copy, Debug)]
pub struct NoseForm {
    pub edge: Option<Blob>,
    pub wide: f64,
    pub tall: f64,
    /// How far down it sits, as a share of its size.
    pub down: f64,
}

/// The cheeks.
#[derive(Clone, Copy, Debug)]
pub struct CheekForm {
    pub edge: Option<Blob>,
    pub size: f64,
    pub tall: f64,
    pub tilt: f64,
    /// How far each moves out and down, as shares of its half-width.
    pub shift: [f64; 2],
    /// Stitched cheeks: the slant of the stitches, how far apart they are,
    /// and the length of each.
    pub slant: f64,
    pub spread: f64,
    pub stitches: [f64; 3],
}

/// What an ungrown face draws.
pub const PLAIN: FaceForm = FaceForm {
    eyes: EyeForm {
        shine_turn: 0.0,
        shine: 1.0,
        shine_tall: 1.0,
        glint: 1.0,
        pupil: 1.0,
        look: [0.0, 0.0],
        white: [1.0, 1.0],
        tilt: 0.0,
        lid: 0.0,
        lid_slant: 0.0,
        lid_bow: 1.0,
    },
    brows: BrowForm {
        drop: 0.0,
        apart: 0.0,
        slant: 0.0,
        arch: 0.0,
        peak: 0.0,
        length: 1.0,
        weight: 1.0,
        heavy: 0.0,
    },
    mouth: MouthForm {
        width: 1.0,
        weight: 1.0,
        corners: [0.0, 0.0],
        depth: 1.0,
        lean: 0.0,
        apart: 1.0,
        tooth: 1.0,
        teeth: [1.0, 1.0],
    },
    nose: NoseForm {
        edge: None,
        wide: 1.0,
        tall: 1.0,
        down: 0.0,
    },
    cheeks: CheekForm {
        edge: None,
        size: 1.0,
        tall: 1.0,
        tilt: 0.0,
        shift: [0.0, 0.0],
        slant: 0.0,
        spread: 1.0,
        stitches: [1.0; 3],
    },
};

/// Reads the face's region: bytes 0 to 13 the eyes, 16 to 23 the brows, 24
/// to 33 the mouth, 40 to 47 the nose and 50 to 64 the cheeks.
pub fn read(bytes: &[u8; avatar_svg::wild::GENOME_LEN]) -> FaceForm {
    let g = Genes::new(bytes, genes::FACE);
    let near = |i: usize, r: f64| 1.0 + r * g.signed(i);
    let by = |i: usize, r: f64| r * g.signed(i);
    FaceForm {
        eyes: EyeForm {
            shine_turn: by(0, 0.45),
            shine: near(1, 0.24),
            shine_tall: near(2, 0.22),
            glint: near(3, 0.6),
            pupil: near(4, 0.13),
            look: [by(5, 0.13), by(6, 0.1)],
            white: [near(7, 0.07), near(8, 0.07)],
            tilt: by(9, 0.3),
            lid: by(10, 0.07),
            lid_slant: by(11, 0.17),
            lid_bow: near(12, 0.6),
        },
        brows: BrowForm {
            drop: by(16, 0.24),
            apart: by(17, 0.22),
            slant: by(18, 0.22),
            arch: by(19, 0.26),
            peak: by(20, 0.5),
            length: near(21, 0.22),
            weight: near(22, 0.28),
            heavy: by(23, 0.4),
        },
        mouth: MouthForm {
            width: near(24, 0.16),
            weight: near(25, 0.2),
            corners: [by(26, 0.17), by(27, 0.17)],
            depth: near(28, 0.32),
            lean: by(29, 0.3),
            apart: near(30, 0.35),
            tooth: near(31, 0.3),
            teeth: [near(32, 0.32), near(33, 0.32)],
        },
        nose: NoseForm {
            edge: Some(Blob::even(g, 40, 0.18)),
            wide: near(45, 0.2),
            tall: near(46, 0.22),
            down: by(47, 0.25),
        },
        cheeks: CheekForm {
            edge: Some(Blob::read(g, 50, 0.2)),
            size: near(58, 0.16),
            tall: near(59, 0.28),
            tilt: by(60, 0.5),
            shift: [by(61, 0.3), by(62, 0.35)],
            slant: by(63, 0.5),
            spread: near(64, 0.22),
            stitches: [near(65, 0.35), near(66, 0.35), near(67, 0.35)],
        },
    }
}
