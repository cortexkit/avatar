//! The depth traits: genome bytes 6160 to 6175, which the 2D type reads at
//! neither version, give the 3D creature its depth without changing its
//! front view or which parts it has.
//!
//! Bytes 6160 to 6168 mean what they mean for a Wild creature
//! ([`crate::wild::Depth`]); a Wild++ creature's parts other than its body
//! take the place of Wild's layered limbs. Bytes 6169 and 6170 are Wild++'s
//! own, and bytes 6171 to 6175 are reserved and unread. The 2D type reads
//! no byte past 2763 but bits 0 of bytes 16,000 to 16,002, and the motion
//! bytes are 14336 to 14345, so the range is outside both.

use avatar_svg::wild::GENOME_LEN;

/// The first depth byte.
pub const FIRST_BYTE: usize = 6160;

/// The last depth byte. Bytes 6171 to 6175 are reserved and unread.
pub const LAST_BYTE: usize = 6175;

/// The groups of parts with a tilt byte of their own; groups past the last
/// share its byte.
const TILT_BYTES: usize = 4;

/// A Wild++ creature's depth traits. Each byte k gives `low + (high − low)
/// · k / 255` over its trait's range. None of them adds or removes a part:
/// each scales or turns geometry that is built whatever its value.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Depth {
    /// Byte 6160: the front's depth over that of a ball as wide as the
    /// trunk's thickest part (the radius of the largest disc inside it),
    /// 0.78 to 0.98.
    pub front: f64,
    /// Byte 6161: the back's depth over the front's, 0.84 to 1.04.
    pub back: f64,
    /// Bytes 6162 to 6165: how far the parts drawn behind the body in part
    /// groups 0 to 3 ([`avatar_wild_plus::layout::AnatomyPart::pair`]) tilt
    /// toward the viewer, in degrees, −28 to +14; groups past 3 take byte
    /// 6165's. A part that reaches the floor is never tilted.
    pub tilts: [f64; TILT_BYTES],
    /// Byte 6166: a tube's depth front to back over its width, 0.62 to 1.0.
    pub thickness: f64,
    /// Byte 6167: the forward lean, −0.05 to 0.10: each point moves toward
    /// the viewer by this times its height above the ground cut.
    pub lean: f64,
    /// Byte 6168: the gloss within the palette recipe's range, 0 to 1.
    pub gloss: f64,
    /// Byte 6169: a thin sheet's depth on each side of its middle over the
    /// radius of the largest disc inside it, 0.22 to 0.42.
    pub sheet: f64,
    /// Byte 6170: a soft part's depth on each side of its middle over the
    /// radius of the largest disc inside it, 0.70 to 0.95.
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
            tilts: [0, 1, 2, 3].map(|k| map(genome, FIRST_BYTE + 2 + k, -28.0, 14.0)),
            thickness: map(genome, FIRST_BYTE + 6, 0.62, 1.0),
            lean: map(genome, FIRST_BYTE + 7, -0.05, 0.10),
            gloss: map(genome, FIRST_BYTE + 8, 0.0, 1.0),
            sheet: map(genome, FIRST_BYTE + 9, 0.22, 0.42),
            soft: map(genome, FIRST_BYTE + 10, 0.70, 0.95),
        }
    }

    /// The tilt of the parts of group `pair` toward the viewer, in degrees.
    pub fn tilt(&self, pair: usize) -> f64 {
        self.tilts[pair.min(TILT_BYTES - 1)]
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
        assert_eq!(
            (
                low.front,
                low.back,
                low.thickness,
                low.lean,
                low.gloss,
                low.sheet,
                low.soft
            ),
            (0.78, 0.84, 0.62, -0.05, 0.0, 0.22, 0.70)
        );
        let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
        let tops = [
            (high.front, 0.98),
            (high.back, 1.04),
            (high.thickness, 1.0),
            (high.lean, 0.10),
            (high.gloss, 1.0),
            (high.sheet, 0.42),
            (high.soft, 0.95),
        ];
        assert!(tops.iter().all(|(a, b)| near(*a, *b)), "{tops:?}");
        assert_eq!(low.tilts, [-28.0; 4]);
        assert_eq!(high.tilts, [14.0; 4]);
        assert_eq!(high.tilt(7), high.tilts[3]);
    }

    /// Bytes 6160 to 6168 mean what Wild's depth bytes mean.
    #[test]
    fn the_first_nine_bytes_are_wilds() {
        for k in [0_u8, 77, 255] {
            let genome = [k; GENOME_LEN];
            let (ours, wild) = (Depth::new(&genome), crate::wild::Depth::new(&genome));
            assert_eq!(
                (ours.front, ours.back, ours.tilts, ours.thickness),
                (wild.front, wild.back, wild.tilts, wild.thickness)
            );
            assert_eq!((ours.lean, ours.gloss), (wild.lean, wild.gloss));
        }
        assert_eq!(FIRST_BYTE, crate::wild::FIRST_DEPTH_BYTE);
    }
}
