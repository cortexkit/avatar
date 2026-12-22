//! Where version 4's genes are: one fixed region of the genome for each
//! part, all in bytes 2,048 to 3,071, which no earlier version reads.
//!
//! Every gene has a fixed byte that does not depend on any other gene's
//! value. A region is larger than what its part reads today, so a part can
//! take more genes later without moving another part's. Bytes 6,144 to
//! 6,175 and 12,288 to 12,479 (the 3D depth genes) and 16,000 to 16,002
//! (the colours) are never read here.

use crate::GENOME_LEN;

/// The fine genes: one byte for each amount version 3 reads from two or
/// more bits of bytes 1,024 to 1,151 (its whole gene block), four to a
/// version 3 byte. The byte for an amount whose bits start `shift` bits up
/// byte `b` is `FINE + (b - 1024) * 4 + shift / 2`: two amounts never start
/// in the same pair of bits, so no two share a fine gene.
pub(crate) const FINE: usize = 2048;
/// The block of version 3's genes that fine genes are kept for.
const OLD_GENES: std::ops::Range<usize> = 1024..1152;

/// Whether the robot is lopsided, and how: the gate, the forms, the side,
/// the amounts and the height of a swelling. 8 bytes.
pub(crate) const LOPSIDED: usize = 2560;
/// The head's outline: broad genes, the knots down its side, its top and
/// its underside ([`crate::grow::outline`]). 32 bytes.
pub(crate) const HEAD: usize = 2568;
/// The chassis outline, read as the head's is. 32 bytes.
pub(crate) const CHASSIS: usize = 2600;
/// The outline of a stack's lower segment. 24 bytes.
pub(crate) const PELVIS: usize = 2632;
/// The neck: its widths along its length, its rings and their spacing,
/// and the waist joint of a stack. 16 bytes.
pub(crate) const NECK: usize = 2656;
/// The arms: the thickness of each part along it, the joints, and the
/// rings and bands. 32 bytes.
pub(crate) const ARMS: usize = 2672;
/// The hands: palm, fingers, and the proportions of the hands that have
/// none. 48 bytes.
pub(crate) const HANDS: usize = 2704;
/// The running gear: legs, feet, wheels, tracks and nozzles. 64 bytes.
pub(crate) const GEAR: usize = 2752;
/// What stands on top of the head: each mast's line and tip. 48 bytes.
pub(crate) const TOP: usize = 2816;
/// The fittings bolted to the sides of the head. 16 bytes.
pub(crate) const SIDES: usize = 2864;
/// The cable or pipe behind. 16 bytes.
pub(crate) const BACK: usize = 2880;
/// The face: eye housings, brows, the mouth's panel and teeth. 64 bytes.
pub(crate) const FACE: usize = 2896;
/// The panels a hull's skin is divided into, and what follows their
/// edges: the head's from byte 0 of the region, the chassis's from byte
/// 20 ([`crate::grow::panels::cut`]). 48 bytes.
pub(crate) const PANELS: usize = 2960;
/// The first byte after the regions: everything up to 3,071 is free.
#[cfg(test)]
pub(crate) const END: usize = 3008;

/// The fine gene of the amount whose bits start `shift` bits up `byte`, if
/// version 4 keeps one for it.
pub(crate) fn fine_byte(byte: usize, shift: u32) -> Option<usize> {
    OLD_GENES
        .contains(&byte)
        .then(|| FINE + (byte - OLD_GENES.start) * 4 + shift as usize / 2)
}

/// The genes of one region, read by their place in it.
#[derive(Clone, Copy)]
pub(crate) struct Genes<'a> {
    bytes: &'a [u8; GENOME_LEN],
    at: usize,
}

impl<'a> Genes<'a> {
    pub(crate) fn new(bytes: &'a [u8; GENOME_LEN], region: usize) -> Self {
        Self { bytes, at: region }
    }

    /// The genes of the same region from its byte `i` on.
    pub(crate) fn from(self, i: usize) -> Self {
        Self {
            bytes: self.bytes,
            at: self.at + i,
        }
    }

    /// Byte `i` of the region.
    pub(crate) fn byte(&self, i: usize) -> u8 {
        self.bytes[self.at + i]
    }

    /// Byte `i` as a number from 0 to 1.
    pub(crate) fn unit(&self, i: usize) -> f64 {
        f64::from(self.byte(i)) / 255.0
    }

    /// Byte `i` as a number from -1 to 1, 0 in the middle of its range.
    pub(crate) fn centred(&self, i: usize) -> f64 {
        self.unit(i) * 2.0 - 1.0
    }

    /// Byte `i` as a number from `lo` to `hi`.
    pub(crate) fn lin(&self, i: usize, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit(i)
    }

    /// Byte `i` as a move from the middle of its range: up to `down` below
    /// it and up to `up` above it, so that the middle byte moves nothing.
    pub(crate) fn reach(&self, i: usize, down: f64, up: f64) -> f64 {
        let c = self.centred(i);
        if c < 0.0 {
            c * down
        } else {
            c * up
        }
    }

    /// Bit `bit` of byte `i`.
    pub(crate) fn flag(&self, i: usize, bit: u32) -> bool {
        self.byte(i) >> bit & 1 == 1
    }
}
