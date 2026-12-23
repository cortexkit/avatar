//! Where version 4's own genes are: one fixed region of the genome for each
//! part, all in bytes 3,072 to 4,095. Earlier versions read up to byte
//! 2,751 and never these.
//!
//! Every gene has a fixed byte that does not depend on any other gene's
//! value. A region is larger than what its part reads today, so a part can
//! take more genes later without moving another part's. Bytes 6,144 to
//! 6,175 and 12,288 to 12,479 (the 3D depth genes) and 16,000 and 16,001
//! (the background's colour) are never read here.

/// How lopsided the creature is, and in what way: the strength's high and
/// low byte, the main form with its side and height, and a second one.
/// 16 bytes.
pub const LOPSIDED: usize = 3072;
/// The head: broad genes, then knots down its side. 24 bytes.
pub const HEAD: usize = 3088;
/// The masses under the head: broad genes, then the size of each segment,
/// lobe or tentacle, and the neck. 40 bytes.
pub const TRUNK: usize = 3112;
/// The first byte after the regions.
#[cfg(test)]
pub const END: usize = 3152;
