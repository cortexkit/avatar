//! Where version 6's genes are: one fixed region of the genome for each
//! part, all in bytes 2,048 to 3,071, which no earlier version reads.
//!
//! Every gene has a fixed byte that does not depend on any other gene's
//! value. A region is larger than what its part reads today, so a part can
//! take more genes later without moving another part's. Bytes 6,144 to
//! 6,175 and 12,288 to 12,479 (the 3D depth genes) and 16,000 to 16,002
//! (the colours) are never read here.

use crate::wild::GENOME_LEN;

/// How lopsided the creature is and in what way ([`super::lopsided`]). 16
/// bytes.
pub(super) const LOPSIDED: usize = 2048;
/// The trunk's outline: broad genes, then the knots down its side
/// ([`super::trunk`]). 96 bytes.
pub(super) const TRUNK: usize = 2064;

/// The genes of one region, read by their place in it.
#[derive(Clone, Copy)]
pub(super) struct Genes<'a> {
    bytes: &'a [u8; GENOME_LEN],
    at: usize,
}

impl<'a> Genes<'a> {
    pub(super) fn new(bytes: &'a [u8; GENOME_LEN], region: usize) -> Self {
        Self { bytes, at: region }
    }

    /// Byte `i` of the region.
    pub(super) fn byte(&self, i: usize) -> u8 {
        self.bytes[self.at + i]
    }

    /// Byte `i` as a number from 0 to 1.
    pub(super) fn unit(&self, i: usize) -> f64 {
        f64::from(self.byte(i)) / 255.0
    }

    /// Byte `i` as a number from -1 to 1, 0 in the middle of its range.
    pub(super) fn centred(&self, i: usize) -> f64 {
        self.unit(i) * 2.0 - 1.0
    }

    /// Byte `i` as a number from `lo` to `hi`.
    pub(super) fn lin(&self, i: usize, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit(i)
    }
}
