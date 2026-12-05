//! The depth traits: genome bytes 6144 to 6167, which the 2D type reads at
//! neither version, give the 3D creature its depth without changing its
//! front view or which parts it has.
//!
//! The 2D Sprouts' trait reads lie below 256 and from 1024 to the end of
//! its extra genes near 1530, with bit 0 of byte 16,002 and bytes 161 and
//! 162 at version 2; the motion bytes are 14336 to 14345. The range is
//! outside all of them. Bytes 6154 to 6167 are reserved and unread.

use avatar_sprouts::GENOME_LEN;

/// The first depth byte.
pub const FIRST_BYTE: usize = 6144;

/// The last depth byte. Bytes 6154 to 6167 are reserved and unread.
pub const LAST_BYTE: usize = 6167;

/// A Sprout's depth traits. Each byte k gives `low + (high − low) · k /
/// 255` over its trait's range. None of them adds or removes a part: each
/// scales geometry that is built whatever its value.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Depth {
    /// Byte 6144: the body's front depth over the radius of the largest
    /// disc inside its outline, 0.78 to 0.98, as Wild's.
    pub front: f64,
    /// Byte 6145: the body's back depth over its front's, 0.84 to 1.04.
    pub back: f64,
    /// Byte 6146: a stem's, root's or curl's depth over its width, 0.8 to
    /// 1.0.
    pub roundness: f64,
    /// Byte 6147: the gloss within the finishes' ranges, 0 to 1.
    pub gloss: f64,
    /// Byte 6148: a thin sheet's (a blade's, a leaflet's, a petal's) depth
    /// on each side of its middle over its half-width, 0.12 to 0.22.
    pub sheet: f64,
    /// Byte 6149: how far a blade's or a leaflet's edges cup toward the
    /// viewer, over its half-width, 0 to 0.32.
    pub leaf_cup: f64,
    /// Byte 6150: how far a petal's edges cup toward (positive) or away
    /// from the viewer, over its half-width, −0.22 to 0.34.
    pub petal_cup: f64,
    /// Byte 6151: a flower centre's height over its radius, 0.35 to 0.7.
    pub dome: f64,
    /// Byte 6152: a berry's depth over its width, 0.8 to 1.0.
    pub berry: f64,
    /// Byte 6153: a drop's, a bean's or a bell's depth on each side of its
    /// middle over the radius of the largest disc inside it, 0.45 to 0.8.
    pub soft: f64,
}

fn map(genome: &[u8; GENOME_LEN], byte: usize, low: f64, high: f64) -> f64 {
    low + (high - low) * f64::from(genome[byte]) / 255.0
}

impl Depth {
    /// The depth traits a genome's depth bytes give.
    pub fn new(genome: &[u8; GENOME_LEN]) -> Self {
        Self {
            front: map(genome, FIRST_BYTE, 0.78, 0.98),
            back: map(genome, FIRST_BYTE + 1, 0.84, 1.04),
            roundness: map(genome, FIRST_BYTE + 2, 0.8, 1.0),
            gloss: map(genome, FIRST_BYTE + 3, 0.0, 1.0),
            sheet: map(genome, FIRST_BYTE + 4, 0.12, 0.22),
            leaf_cup: map(genome, FIRST_BYTE + 5, 0.0, 0.32),
            petal_cup: map(genome, FIRST_BYTE + 6, -0.22, 0.34),
            dome: map(genome, FIRST_BYTE + 7, 0.35, 0.7),
            berry: map(genome, FIRST_BYTE + 8, 0.8, 1.0),
            soft: map(genome, FIRST_BYTE + 9, 0.45, 0.8),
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
            (low.front, high.front, 0.78, 0.98),
            (low.back, high.back, 0.84, 1.04),
            (low.roundness, high.roundness, 0.8, 1.0),
            (low.gloss, high.gloss, 0.0, 1.0),
            (low.sheet, high.sheet, 0.12, 0.22),
            (low.leaf_cup, high.leaf_cup, 0.0, 0.32),
            (low.petal_cup, high.petal_cup, -0.22, 0.34),
            (low.dome, high.dome, 0.35, 0.7),
            (low.berry, high.berry, 0.8, 1.0),
            (low.soft, high.soft, 0.45, 0.8),
        ];
        for (a, b, lo, hi) in pairs {
            assert_eq!(a, lo);
            assert!((b - hi).abs() < 1e-12, "{b} {hi}");
        }
    }

    /// Bytes past the last trait change nothing.
    #[test]
    fn the_reserved_bytes_are_unread() {
        let genome = [7_u8; GENOME_LEN];
        let mut other = genome;
        other[FIRST_BYTE + 10..=LAST_BYTE].fill(200);
        assert_eq!(Depth::new(&genome), Depth::new(&other));
    }
}
