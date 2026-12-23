//! Where version 4's genes are: one fixed region of the genome for each
//! part, all in bytes 2,048 to 3,071, which no earlier version reads.
//!
//! Every gene has a fixed byte that does not depend on any other gene's
//! value. A region is larger than what its part reads today, so a part can
//! take more genes later without moving another part's. Bytes 6,144 to
//! 6,175 and 12,288 to 12,479 (the 3D depth genes) and 16,000 to 16,002
//! (the colours) are never read here.

use avatar_svg::wild::GENOME_LEN;

/// The fine genes: one byte for each byte of version 3's own block (1,024
/// to 1,279), in the same order. Where version 3 reads an amount from a few
/// bits, the fine gene moves it by up to half a step either way.
/// [`crate::dna::Reader`] applies them. 256 bytes.
pub const FINE: usize = 2048;
/// How lopsided the toy is, and in what way ([`super::lopsided`]). 16 bytes.
pub const LOPSIDED: usize = 2304;
/// The piece that carries the face, a one-piece toy or a head: broad genes
/// and the knots down its side ([`super::piece`]). 32 bytes.
pub const MAIN: usize = 2320;
/// The body of a two-piece toy, read as the main piece is. 32 bytes.
pub const BODY: usize = 2352;
/// What grows at the head's sides: three tube forms, one for each gill,
/// tentacle or frill fin of a side, then the lean and the lining. 32 bytes.
pub const EARS: usize = 2384;
/// The crown: three tube forms (a horn, a beam, a stalk or each spine of a
/// crest), then four bytes for each tine, loop or leaf. 48 bytes.
pub const TOP: usize = 2416;
/// The stalks of eyes on stalks: one tube form. 16 bytes.
pub const STALKS: usize = 2464;
/// The arms: a tube form for each pair, then where each pair starts and how
/// far it is raised, and the paws' yarn. 32 bytes.
pub const ARMS: usize = 2480;
/// The legs: a tube form for a leg, or for each of up to three pairs of
/// tentacles, then where they stand. 32 bytes.
pub const LEGS: usize = 2512;
/// The tail: one tube form, its place and its tip's yarn. 16 bytes.
pub const TAIL: usize = 2544;
/// Feet and their pads: outlines, sizes and places. 48 bytes.
pub const FEET: usize = 2560;
/// The snout: its outline and nostrils. 16 bytes.
pub const SNOUT: usize = 2608;
/// The belly patch: its outline, proportions and place. 16 bytes.
pub const BELLY: usize = 2624;
/// Up to five pairs of spots, eight bytes each, then the heart. 48 bytes.
pub const SPOTS: usize = 2640;
/// The yarn: the stripes' rhythm, tips and rings. 48 bytes.
pub const YARN: usize = 2688;
/// The face: eyes, brows, mouth, nose and cheeks. 96 bytes.
pub const FACE: usize = 2736;
/// How the rounds of each stuffed piece are worked: 24 bytes for the piece
/// that carries the face, then 24 for a two-piece toy's body.
pub const ROUNDS: usize = 2832;
/// The first byte after version 4's genes. What lies between the rounds'
/// region and here is free.
pub const END: usize = 3072;

/// The genes of one region, read by their place in it: whole bytes.
#[derive(Clone, Copy)]
pub struct Genes<'a> {
    bytes: &'a [u8; GENOME_LEN],
    at: usize,
}

impl<'a> Genes<'a> {
    pub fn new(bytes: &'a [u8; GENOME_LEN], region: usize) -> Self {
        Self { bytes, at: region }
    }

    pub fn byte(&self, i: usize) -> u8 {
        let at = self.at + i;
        debug_assert!(
            (FINE..END).contains(&at),
            "byte {at} lies outside version 4's genes"
        );
        self.bytes[at]
    }

    /// Byte `i` as a number from 0 to 1.
    pub fn unit(&self, i: usize) -> f64 {
        f64::from(self.byte(i)) / 255.0
    }

    /// Byte `i` as a number from -1 to 1, 0 in the middle of its range.
    pub fn signed(&self, i: usize) -> f64 {
        self.unit(i) * 2.0 - 1.0
    }

    /// Byte `i` as a number from `lo` to `hi`.
    pub fn lin(&self, i: usize, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit(i)
    }

    /// `N` knots from -1 to 1, one byte each from `i` on. Each byte's value
    /// is first squared, keeping its sign, so that most knots stay small and
    /// only the bytes nearer either end of their range give a clear event:
    /// knots that are all equally strong make every outline the same wobbly
    /// pebble. Then each
    /// knot takes a quarter of each neighbour, so that noise cannot make a
    /// saw edge. A knot at an end counts itself in place of the neighbour it
    /// lacks.
    pub fn knots<const N: usize>(&self, i: usize) -> [f64; N] {
        let raw: [f64; N] = std::array::from_fn(|k| {
            let v = self.signed(i + k);
            v * v.abs()
        });
        std::array::from_fn(|k| {
            let left = raw[k.saturating_sub(1)];
            let right = raw[(k + 1).min(N - 1)];
            (raw[k] + 0.25 * (left + right)) / 1.5
        })
    }
}
