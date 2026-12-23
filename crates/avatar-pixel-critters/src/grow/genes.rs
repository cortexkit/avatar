//! Where version 4's genes are: one fixed region of the genome for each
//! part, all in bytes 2,048 to 3,071, which no earlier version reads.
//!
//! A sprite's cell is on or off, so a gene that moved an edge by a third of a
//! cell would change nothing. The genes are bit fields instead: a bit or two
//! decide one thing about one row, one step or one cell. Every gene has a
//! fixed place that does not depend on any other gene's value, and a region
//! is larger than what its part reads, so a part can take more genes later
//! without moving another part's. Bytes 6,144 to 6,175 and 12,288 to 12,479
//! (the 3D depth genes) and 16,000 to 16,002 (the colours) are never read
//! here.

/// How lopsided the creature is, and in what way
/// ([`crate::grow::lopsided`]). 16 bytes.
pub(crate) const LOPSIDED: usize = 2048;
/// The outline of the body's lobes, row by row ([`crate::grow::outline`]):
/// the head's genes from byte 0 of the region, the second lobe's from byte
/// 12, and those for the body's height in byte 23. 24 bytes.
pub(crate) const BODY: usize = 2064;
/// What grows on top of the head: the walk of an ear, a horn or an antenna.
/// 16 bytes.
pub(crate) const TOP: usize = 2088;
/// The walk of an arm, and the form of its hand. 16 bytes.
pub(crate) const ARMS: usize = 2104;
/// The edges of a wing, column by column. 16 bytes.
pub(crate) const WINGS: usize = 2120;
/// The walks of the legs, and the form of the feet. 16 bytes.
pub(crate) const LEGS: usize = 2136;
/// The walk of the tail, and the form of its tip. 16 bytes.
pub(crate) const TAIL: usize = 2152;
/// The map the markings are cut from ([`crate::grow::coat::Map`]). 16 bytes.
pub(crate) const MARKS: usize = 2168;
/// The edge of the belly. 4 bytes.
pub(crate) const BELLY: usize = 2184;
/// Where light and shade end on the body and the limbs. 20 bytes.
pub(crate) const SHADE: usize = 2188;
/// Where the spines, tufts or warts of a coat stand. 4 bytes.
pub(crate) const COAT: usize = 2208;
/// The face's single cells ([`crate::grow::look`]). 4 bytes.
pub(crate) const FACE: usize = 2212;
/// The first byte after the regions: everything up to 3,071 is free.
#[cfg(test)]
pub(crate) const END: usize = 2216;

/// The genes of one region, read by their place in it, lowest bit first.
#[derive(Clone, Copy)]
pub(crate) struct Region<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Region<'a> {
    pub(crate) fn new(bytes: &'a [u8], region: usize) -> Self {
        Region { bytes, at: region }
    }

    /// Byte `i` of the region.
    pub(crate) fn byte(&self, i: usize) -> u8 {
        self.bytes[self.at + i]
    }

    /// The `n` bits from bit `at` of the region on, as a number.
    pub(crate) fn bits(&self, at: usize, n: usize) -> i32 {
        (0..n)
            .map(|k| {
                let p = at + k;
                i32::from(self.byte(p >> 3) >> (p & 7) & 1) << k
            })
            .sum()
    }

    pub(crate) fn bit(&self, at: usize) -> bool {
        self.bits(at, 1) != 0
    }

    /// Two bits as a step: 1, -1, or twice 0. Flipping either bit always
    /// gives another step.
    pub(crate) fn step(&self, at: usize) -> i32 {
        [0, 1, -1, 0][self.bits(at, 2) as usize]
    }
}
