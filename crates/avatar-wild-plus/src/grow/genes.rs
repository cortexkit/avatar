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
/// The limb slots: each slot's length, widths, bend and pieces
/// ([`super::limbs::LimbGrow`]), 24 bytes a slot. 96 bytes.
pub const LIMBS: usize = 3152;
/// The arms, read as a limb slot is. 24 bytes.
pub const ARMS: usize = 3248;
/// The tail, read as a limb slot is. 24 bytes.
pub const TAIL: usize = 3272;
/// The legs under a head that stands on them, three pairs read as limb
/// slots are. 72 bytes.
pub const LEGS: usize = 3296;
/// The feet of the plans that sit on the ground, read as a limb slot is. 24
/// bytes.
pub const FEET: usize = 3368;
/// The tentacles under a head cut off square, three pairs read as limb
/// slots are. 72 bytes.
pub const TENTACLES: usize = 3392;
/// The stalks that carry eyes, read as a limb slot is. 24 bytes.
pub const STALKS: usize = 3464;
/// The coat: how long it is and how it leans down the side of the body. 24
/// bytes.
pub const COAT: usize = 3488;
/// The crest: its height and spread, each piece's height, width and tilt,
/// and how its stem bends. 48 bytes.
pub const CREST: usize = 3512;
/// The face's fine amounts. 24 bytes.
pub const FACE: usize = 3560;
/// The whiskers: each one's length, lean and bend. 16 bytes.
pub const WHISKERS: usize = 3584;
/// The belly patch and the markings' own amounts. 24 bytes.
pub const HIDE: usize = 3600;
/// The first byte after the regions.
#[cfg(test)]
pub const END: usize = 3624;
