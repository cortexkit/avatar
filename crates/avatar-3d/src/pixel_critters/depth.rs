//! The depth traits: how deep, how round and how swept a Pixel critter's
//! parts are, read from genome bytes 12288 to 12479, which the 2D type
//! never reads at either version.
//!
//! Each trait reads the low bits of its own byte (two bits for a table of
//! four values, one for a table of two), in blocks of 32 bytes by the part
//! it shapes, as the Pixel critters 3D prototype laid them out, and a trait
//! is read only when the creature's grid has a part for it to shape. The
//! traits only reshape the parts the grid has: none adds or removes a
//! part. Every byte of the range not listed in [`TRAITS`] is reserved and
//! never read; that includes the prototype's 12386 (a second row of
//! tentacles) and 12448 (spikes down the back), which added parts, and,
//! past the range, its face relief bytes 12480 and 12481 ([`RESERVED`]).

use avatar_pixel_critters::GENOME_LEN;

/// The first byte of the depth traits.
pub const FIRST_BYTE: usize = 12_288;

/// The last byte of the depth traits.
pub const LAST_BYTE: usize = 12_479;

/// Bytes the prototype read that this builder leaves unread: a second row
/// of tentacles (12386) and spikes down the back (12448), which added
/// parts the sprite does not have, and the face relief (12480 and 12481,
/// past the range), since the face is a flat texture.
pub const RESERVED: [usize; 4] = [12_386, 12_448, 12_480, 12_481];

/// Every byte the depth traits read, with what it sets and when it is read.
pub const TRAITS: [(usize, &str); 23] = [
    (
        12_288,
        "body depth over its width at the middle: 0.78, 0.86, 0.94, 1.02 (one lobe: 0.86, 0.92, 0.97, 1.02); always",
    ),
    (
        12_289,
        "body roundness, the cross-section's exponent: 2.0, 2.3, 2.6, 2.9; always",
    ),
    (
        12_290,
        "belly bulge, of the front depth: 0, 0.08, 0.16, 0.24; always",
    ),
    (
        12_291,
        "share of a mass's depth in front of its mid-plane: 0.42, 0.46, 0.5, 0.54; always",
    ),
    (
        12_292,
        "head depth over its width at the middle: 0.8, 0.88, 0.96, 1.04; a head on a torso",
    ),
    (
        12_293,
        "head roundness: 2.2, 2.5, 2.8, 3.1; a head on a torso",
    ),
    (
        12_294,
        "head forward of the body, voxels: 0, 1, 2, 3; a head on a torso",
    ),
    (
        12_320,
        "ear root depth, from the head's back (0) to its front (1): 0.28, 0.42, 0.56, 0.7; ears",
    ),
    (
        12_321,
        "ear lean back, voxels per cell: 0, 0.14, 0.28, 0.42; ears",
    ),
    (
        12_322,
        "ear thickness over a round tube: 0.38, 0.55 (one bit); ears",
    ),
    (
        12_323,
        "horn lean, voxels per cell, positive forward: -0.3, -0.1, 0.12, 0.3; horns or antlers",
    ),
    (
        12_324,
        "antenna lean, voxels per cell, positive forward: -0.35, -0.15, 0.1, 0.3; antennae",
    ),
    (
        12_325,
        "crown parts' root depth: 0.45, 0.58, 0.7, 0.82; antennae or a frill",
    ),
    (
        12_352,
        "arm root depth (an arm behind the body: 1 minus it): 0.5, 0.62, 0.74, 0.86; arms",
    ),
    (
        12_353,
        "arm reach forward, voxels per cell (behind the body: back, half): 0, 0.12, 0.24, 0.36; arms",
    ),
    (
        12_384,
        "leg root depth (tentacles: the ring's depth): 0.52, 0.6, 0.68, 0.76; feet, legs or tentacles",
    ),
    (
        12_385,
        "foot length, toes forward, voxels: 1, 1.5, 2, 2.5; feet or legs",
    ),
    (
        12_416,
        "tail tip behind its root, voxels: 2, 3.5, 5, 6.5; a tail",
    ),
    (
        12_417,
        "tail root, share of the way from its host's mid-plane to its back: 0.55, 0.7, 0.85, 1.0; a tail",
    ),
    (
        12_418,
        "tail roundness over a round tube: 0.8, 1.0, 1.2, 1.4; a tail",
    ),
    (
        12_424,
        "wing tips behind their root, voxels: 3, 4.5, 6, 7.5; wings",
    ),
    (
        12_425,
        "wing root, share of the way from its host's mid-plane to its back: 0.5, 0.7, 0.85, 1.0; wings",
    ),
    (
        12_426,
        "wing thickness over the inner half, voxels: 1, 2, 2, 2 (insect wings: 1, 1, 1, 2); wings",
    ),
];

/// Which parts a creature's grid has, which decides which traits are read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Has {
    /// A body of one lobe, which carries the face.
    pub one_lobe: bool,
    /// Ears.
    pub ears: bool,
    /// Horns or antlers.
    pub horns: bool,
    /// Antennae.
    pub antennae: bool,
    /// A frill on the head.
    pub frill: bool,
    /// Arms.
    pub arms: bool,
    /// Feet or legs.
    pub legs: bool,
    /// Tentacles under the body.
    pub tentacles: bool,
    /// A tail.
    pub tail: bool,
    /// Wings.
    pub wings: bool,
    /// Insect wings.
    pub insect_wings: bool,
}

/// The depth traits of one creature; see the module documentation. A
/// trait the creature has nothing for keeps its table's first value and
/// is never read.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Depth {
    /// The body's depth over its width at its middle (byte 12288).
    pub body_depth: f64,
    /// The body's cross-section exponent (12289).
    pub body_round: f64,
    /// How far the belly bulges, over the front depth (12290).
    pub belly: f64,
    /// The share of a mass's depth in front of its mid-plane (12291).
    pub front_share: f64,
    /// The head's depth over its width at its middle (12292).
    pub head_depth: f64,
    /// The head's cross-section exponent (12293).
    pub head_round: f64,
    /// How many voxels the head stands forward of the body (12294).
    pub head_forward: f64,
    /// Where an ear's root sits in the head's depth (12320).
    pub ear_root: f64,
    /// How far ears lean back, in voxels per cell (12321).
    pub ear_lean: f64,
    /// An ear's thickness over a round tube's (12322).
    pub ear_thickness: f64,
    /// How far horns lean forward, in voxels per cell (12323).
    pub horn_lean: f64,
    /// How far antennae lean forward, in voxels per cell (12324).
    pub antenna_lean: f64,
    /// Where antennae and frills root in the head's depth (12325).
    pub crown_root: f64,
    /// Where an arm's root sits in its host's depth (12352).
    pub arm_root: f64,
    /// How far arms reach forward, in voxels per cell (12353).
    pub arm_reach: f64,
    /// Where legs root in the body's depth (12384).
    pub leg_root: f64,
    /// How many voxels toes reach forward (12385).
    pub foot_length: f64,
    /// How many voxels the tail's tip lies behind its root (12416).
    pub tail_sweep: f64,
    /// Where the tail roots, from its host's mid-plane to its back (12417).
    pub tail_root: f64,
    /// The tail's thickness over a round tube's (12418).
    pub tail_round: f64,
    /// How many voxels the wing tips lie behind their root (12424).
    pub wing_sweep: f64,
    /// Where the wings root, from the host's mid-plane to its back (12425).
    pub wing_root: f64,
    /// How many voxels thick the inner half of a wing is (12426).
    pub wing_thickness: f64,
    /// The bytes read, in reading order.
    pub read: Vec<usize>,
}

impl Depth {
    /// The traits `genome` gives a creature whose grid has the parts `has`
    /// lists.
    pub fn new(genome: &[u8; GENOME_LEN], has: Has) -> Self {
        let mut read = Vec::new();
        let mut pick = |byte: usize, table: &[f64], when: bool| -> f64 {
            debug_assert!((FIRST_BYTE..=LAST_BYTE).contains(&byte));
            if !when {
                return table[0];
            }
            read.push(byte);
            table[usize::from(genome[byte]) & (table.len() - 1)]
        };
        let body_table: &[f64] = if has.one_lobe {
            &[0.86, 0.92, 0.97, 1.02]
        } else {
            &[0.78, 0.86, 0.94, 1.02]
        };
        let head = !has.one_lobe;
        let wing_table: &[f64] = if has.insect_wings {
            &[1.0, 1.0, 1.0, 2.0]
        } else {
            &[1.0, 2.0, 2.0, 2.0]
        };
        Self {
            body_depth: pick(12_288, body_table, true),
            body_round: pick(12_289, &[2.0, 2.3, 2.6, 2.9], true),
            belly: pick(12_290, &[0.0, 0.08, 0.16, 0.24], true),
            front_share: pick(12_291, &[0.42, 0.46, 0.5, 0.54], true),
            head_depth: pick(12_292, &[0.8, 0.88, 0.96, 1.04], head),
            head_round: pick(12_293, &[2.2, 2.5, 2.8, 3.1], head),
            head_forward: pick(12_294, &[0.0, 1.0, 2.0, 3.0], head),
            ear_root: pick(12_320, &[0.28, 0.42, 0.56, 0.7], has.ears),
            ear_lean: pick(12_321, &[0.0, 0.14, 0.28, 0.42], has.ears),
            ear_thickness: pick(12_322, &[0.38, 0.55], has.ears),
            horn_lean: pick(12_323, &[-0.3, -0.1, 0.12, 0.3], has.horns),
            antenna_lean: pick(12_324, &[-0.35, -0.15, 0.1, 0.3], has.antennae),
            crown_root: pick(12_325, &[0.45, 0.58, 0.7, 0.82], has.antennae || has.frill),
            arm_root: pick(12_352, &[0.5, 0.62, 0.74, 0.86], has.arms),
            arm_reach: pick(12_353, &[0.0, 0.12, 0.24, 0.36], has.arms),
            leg_root: pick(12_384, &[0.52, 0.6, 0.68, 0.76], has.legs || has.tentacles),
            foot_length: pick(12_385, &[1.0, 1.5, 2.0, 2.5], has.legs),
            tail_sweep: pick(12_416, &[2.0, 3.5, 5.0, 6.5], has.tail),
            tail_root: pick(12_417, &[0.55, 0.7, 0.85, 1.0], has.tail),
            tail_round: pick(12_418, &[0.8, 1.0, 1.2, 1.4], has.tail),
            wing_sweep: pick(12_424, &[3.0, 4.5, 6.0, 7.5], has.wings),
            wing_root: pick(12_425, &[0.5, 0.7, 0.85, 1.0], has.wings),
            wing_thickness: pick(12_426, wing_table, has.wings),
            read,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The documented bytes are the bytes read, inside the range and clear
    /// of the reserved ones, and a creature with every part reads them
    /// all.
    #[test]
    fn the_documented_bytes_are_the_bytes_read() {
        let all = Has {
            one_lobe: false,
            ears: true,
            horns: true,
            antennae: true,
            frill: true,
            arms: true,
            legs: true,
            tentacles: true,
            tail: true,
            wings: true,
            insect_wings: false,
        };
        let depth = Depth::new(&[0; GENOME_LEN], all);
        let documented: Vec<usize> = TRAITS.iter().map(|(b, _)| *b).collect();
        assert_eq!(depth.read, documented);
        for byte in documented {
            assert!((FIRST_BYTE..=LAST_BYTE).contains(&byte));
            assert!(!RESERVED.contains(&byte));
        }
        let bare = Depth::new(&[0; GENOME_LEN], Has::default());
        assert_eq!(
            bare.read,
            [12_288, 12_289, 12_290, 12_291, 12_292, 12_293, 12_294]
        );
        let blob = Depth::new(
            &[0; GENOME_LEN],
            Has {
                one_lobe: true,
                ..Has::default()
            },
        );
        assert_eq!(blob.read, [12_288, 12_289, 12_290, 12_291]);
        assert_eq!(blob.body_depth, 0.86);
    }
}
