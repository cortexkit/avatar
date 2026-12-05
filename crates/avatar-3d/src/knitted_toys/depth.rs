//! The depth traits: genome bytes 6144 to 6164, which the 2D type reads at
//! neither version, give the 3D toy its depth without changing its front
//! view or which parts it has.
//!
//! The 2D Knitted toys' trait reads lie in bytes 1024 to 1279 and 160 to
//! 163, with bit 0 of byte 16,002 and bytes 161 and 162 at version 2; the
//! motion bytes are 14336 to 14345. The range is outside all of them. The
//! traits and their ranges are the Knitted toys 3D prototype's, one byte
//! each. Bytes 6150 and 6162, which the 3D prototype gave the head's nod and
//! the yarn's sheen, shape nothing at rest and are unread.

use avatar_knitted_toys::layout::Layout;

/// The genome's length in bytes.
const GENOME_LEN: usize = 16_384;

/// The first depth byte.
pub const FIRST_BYTE: usize = 6144;

/// The last depth byte.
pub const LAST_BYTE: usize = 6164;

/// A toy's depth traits. Each byte k gives `low + (high − low) · k / 255`
/// over its trait's range. None of them adds or removes a part: each
/// scales or places geometry that is built whatever its value.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Depth {
    /// Byte 6144: the face piece's front half-depth over its half-width,
    /// 0.86 to 1.04.
    pub depth: f64,
    /// Byte 6145: every piece's back half-depth over its front's, 0.94 to
    /// 1.12.
    pub back: f64,
    /// Byte 6146: the face piece's stuffing fullness, 0 (each round an
    /// ellipse) to 1 (the fullest round, as a superellipse of exponent 2.5
    /// is).
    pub full: f64,
    /// Byte 6147: a stacked toy's body front half-depth over its
    /// half-width, 0.88 to 1.06.
    pub body_depth: f64,
    /// Byte 6148: a stacked toy's body stuffing fullness, 0 to 1.
    pub body_full: f64,
    /// Byte 6149: how far a stacked head sits forward of its body, over its
    /// own front half-depth, 0.04 to 0.2.
    pub head_forward: f64,
    /// Byte 6151: how far an ear's root sits forward (positive) or back of
    /// the head's middle, over the head's front half-depth, −0.32 to 0.22.
    pub ear_set: f64,
    /// Byte 6152: how far ears lean back from their roots, in degrees, −10
    /// to 26.
    pub ear_lean: f64,
    /// Byte 6153: an ear's depth over its width, 0.34 to 0.56.
    pub ear_flat: f64,
    /// Byte 6154: how far arms reach forward, in degrees, −4 to 26.
    pub arm_reach: f64,
    /// Byte 6155: a limb's (an arm's, a leg's, a tentacle's) depth over its
    /// width, 0.8 to 1.0.
    pub limb_round: f64,
    /// Byte 6156: a sitting foot's depth over its width, 0.55 to 1.
    pub foot_out: f64,
    /// Byte 6157: how far a tail points back, in degrees, 18 to 52.
    pub tail_back: f64,
    /// Byte 6158: a snout's height over its smaller radius, 0.5 to 0.95.
    pub snout_out: f64,
    /// Byte 6159: an eye bump's or an eye ball's depth over its radius,
    /// 0.42 to 0.68 past the surface it rises from.
    pub eye_bulge: f64,
    /// Byte 6160: how far what grows on the crown leans back, in degrees,
    /// −12 to 22.
    pub top_tilt: f64,
    /// Byte 6161: how far wings sweep back, in degrees, 14 to 44.
    pub wing_sweep: f64,
    /// Byte 6163: how far leg tentacles splay in depth, over the body's
    /// front half-depth, 0.25 to 0.6.
    pub tentacle_splay: f64,
    /// Byte 6164: how far standing legs sit forward, over the body's front
    /// half-depth, −0.05 to 0.22.
    pub leg_set: f64,
}

fn map(genome: &[u8; GENOME_LEN], byte: usize, low: f64, high: f64) -> f64 {
    low + (high - low) * f64::from(genome[byte]) / 255.0
}

impl Depth {
    /// The depth traits a genome's depth bytes give.
    pub fn new(genome: &[u8; GENOME_LEN]) -> Self {
        let at = |k: usize, low, high| map(genome, FIRST_BYTE + k, low, high);
        Self {
            depth: at(0, 0.86, 1.04),
            back: at(1, 0.94, 1.12),
            full: at(2, 0.0, 1.0),
            body_depth: at(3, 0.88, 1.06),
            body_full: at(4, 0.0, 1.0),
            head_forward: at(5, 0.04, 0.2),
            ear_set: at(7, -0.32, 0.22),
            ear_lean: at(8, -10.0, 26.0),
            ear_flat: at(9, 0.34, 0.56),
            arm_reach: at(10, -4.0, 26.0),
            limb_round: at(11, 0.8, 1.0),
            foot_out: at(12, 0.55, 1.0),
            tail_back: at(13, 18.0, 52.0),
            snout_out: at(14, 0.5, 0.95),
            eye_bulge: at(15, 0.42, 0.68),
            top_tilt: at(16, -12.0, 22.0),
            wing_sweep: at(17, 14.0, 44.0),
            tentacle_splay: at(19, 0.25, 0.6),
            leg_set: at(20, -0.05, 0.22),
        }
    }

    /// The front half-depth over half-width and the fullness of `piece`
    /// (an index into [`Layout::pieces`]): the face piece's own, or a
    /// stacked toy's body's.
    pub fn of_piece(&self, layout: &Layout, piece: usize) -> (f64, f64) {
        if piece == layout.face_piece() {
            (self.depth, self.full)
        } else {
            (self.body_depth, self.body_full)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_byte_spans_its_range() {
        let mut genome = [0_u8; GENOME_LEN];
        let low = Depth::new(&genome);
        genome[FIRST_BYTE..=LAST_BYTE].fill(255);
        let high = Depth::new(&genome);
        let pairs = [
            (low.depth, high.depth, 0.86, 1.04),
            (low.back, high.back, 0.94, 1.12),
            (low.full, high.full, 0.0, 1.0),
            (low.head_forward, high.head_forward, 0.04, 0.2),
            (low.ear_lean, high.ear_lean, -10.0, 26.0),
            (low.tail_back, high.tail_back, 18.0, 52.0),
            (low.leg_set, high.leg_set, -0.05, 0.22),
        ];
        for (a, b, lo, hi) in pairs {
            assert_eq!(a, lo);
            assert!((b - hi).abs() < 1e-12, "{b} {hi}");
        }
    }

    /// Bytes 6150 and 6162 change nothing.
    #[test]
    fn the_unread_bytes_change_nothing() {
        let genome = [7_u8; GENOME_LEN];
        let mut other = genome;
        other[FIRST_BYTE + 6] = 200;
        other[FIRST_BYTE + 18] = 200;
        assert_eq!(Depth::new(&genome), Depth::new(&other));
    }
}
