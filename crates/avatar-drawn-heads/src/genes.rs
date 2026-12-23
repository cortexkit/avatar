//! Reading genes from the stored genome, as the reference reads them.

use avatar_svg::wild::GENOME_LEN;

/// Where each group of genes starts. Bytes 256 to 1023 are never read.
pub mod dna {
    /// 1024 outline and size, 1025 to 1026 its proportions, 1027 its line.
    pub const HEAD: usize = 1024;
    pub const NECK: usize = 1030;
    pub const EARS: usize = 1032;
    /// Where the features sit.
    pub const FACE: usize = 1036;
    pub const EYES: usize = 1040;
    pub const BROWS: usize = 1046;
    pub const NOSE: usize = 1050;
    pub const MOUTH: usize = 1054;
    /// 1060 to 1063 style, hairline and volume; 1064 to 1079 one byte per lock.
    pub const HAIR: usize = 1060;
    /// 1084 hair colour, 1085 iris and lips.
    pub const COLOUR: usize = 1084;
    /// 1088 to 1090 facial hair and its shade; 1091 to 1098 one byte per tuft.
    pub const BEARD: usize = 1088;
    /// Age and its lines, cheeks, a mole, the chin.
    pub const MARKS: usize = 1102;
    /// How the head carries its moods.
    pub const TEMPER: usize = 1108;
}

/// Where the genes that only version 4 reads lie: bytes 2048 to 2911, inside
/// the stretch from 2048 to 3071 that no earlier version reads. Every region
/// has a fixed start and some room left at its end, and every gene in it
/// has a fixed place, whatever the value of any other gene. Bytes 6144 to
/// 6175 and 12288 to 12479 (kept for depth) and 16000 to 16002 (colours) are
/// never read here.
pub mod grown {
    /// How lopsided the head is (byte 2048 and the top five bits of 2051),
    /// and the kind, side and height of its main form and of a weaker
    /// second one, with the second one's size (2049 to 2057).
    pub const LOPSIDED: usize = 2048;
    /// The skull: six broad genes (cranium, cheek and jaw width, jaw height,
    /// where the chin's corner lies, height over width) at 2064 to 2069, the
    /// chin's width, its cleft and how round the top is at 2070 to 2072,
    /// where the pen presses hardest at 2073, twelve knots down the side at
    /// 2080 to 2091, and the pen's pressure at six places round the outline
    /// at 2094 to 2099.
    pub const SKULL: usize = 2064;
    /// Fine genes: one byte each that moves an amount version 3 reads in
    /// steps by up to half a step either way. Their places are listed in
    /// [`crate::grow::fine`].
    pub const FINE: usize = 2112;
    /// The neck: from a stalk to jaw-wide, its width at the top and the
    /// middle, how its foot flares and its length (2176 to 2180), and fine
    /// genes for version 3's width and length (2181, 2182).
    pub const NECK: usize = 2176;
    /// The ears: size, how far they stand out and how high they sit (2192,
    /// 2193, 2197); then six points round the ear, the tilt and the curl for
    /// both ears (2200 to 2208), and the same again for an ear that sits
    /// higher than the other (2212 to 2220).
    pub const EARS: usize = 2192;
    /// Hair over the whole head: how far it stands off the skull at 13
    /// angles, one side fuller, all of it fuller (2240 to 2254), 9 knots
    /// along the hairline (2256 to 2264), how wide long hair opens under its
    /// parting (2265), each side of long hair (2266 to 2271), and a bend for
    /// each of 32 strands (2272 to 2303).
    pub const HAIR: usize = 2240;
    /// Thirty-two locks of hair, 8 bytes each: where a lock starts, its
    /// length, its direction, two bends, its width at root and tip, and a
    /// flick at its end.
    pub const LOCKS: usize = 2304;
    /// The rounds of curly hair and an afro: the size and the place of each
    /// of up to 48, two bytes each.
    pub const CURLS: usize = 2560;
    /// The beard: 9 knots along its lower edge (2656 to 2664), the
    /// moustache's thickness, width, droop and tips, how full a beard along
    /// the jaw stands, and a goatee's width and length (2665 to 2671).
    pub const BEARD: usize = 2656;
    /// Eight tufts of beard, 8 bytes each, read as the locks are.
    pub const TUFTS: usize = 2688;
    /// The face: the nose's width, bridge, tip, nostrils and bend (2752 to
    /// 2757), the eyes' roundness and width (2760, 2761), the brows' ends
    /// and arch (2762 to 2764) and the mouth's sag (2765).
    pub const FACE: usize = 2752;
    /// Lines and marks: the bend, length and place of each line of age
    /// (2816 to 2866), each freckle's place (2867 to 2880), the mole's
    /// place (2881, 2882) and the blush's place and size (2883 to 2885).
    pub const MARKS: usize = 2816;
    /// The first byte past the last region.
    pub const END: usize = 2912;
}

/// The genome, read a few bits at a time.
#[derive(Clone, Copy)]
pub struct Genes<'a> {
    bytes: &'a [u8; GENOME_LEN],
}

/// The fixed one-to-one scramble a choice gene's bits go through, by width,
/// so that every bit of a choice gene can change the choice.
const SCRAMBLE: [u32; 7] = [1, 1, 3, 3, 5, 11, 19];

impl<'a> Genes<'a> {
    pub fn new(bytes: &'a [u8; GENOME_LEN]) -> Self {
        Self { bytes }
    }

    /// `n` bits of the byte at `byte`, starting `shift` bits above its lowest bit.
    pub fn raw(&self, byte: usize, shift: u32, n: u32) -> u32 {
        (u32::from(self.bytes[byte]) >> shift) & ((1 << n) - 1)
    }

    /// The bits as a number from 0 to 1.
    pub fn unit(&self, byte: usize, shift: u32, n: u32) -> f64 {
        f64::from(self.raw(byte, shift, n)) / f64::from((1u32 << n) - 1)
    }

    pub fn lin(&self, byte: usize, shift: u32, n: u32, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit(byte, shift, n)
    }

    /// The bits as a number from -1 to 1.
    pub fn signed(&self, byte: usize, shift: u32, n: u32) -> f64 {
        self.unit(byte, shift, n) * 2.0 - 1.0
    }

    pub fn flag(&self, byte: usize, shift: u32) -> bool {
        self.raw(byte, shift, 1) == 1
    }

    /// 1 or -1.
    pub fn side(&self, byte: usize, shift: u32) -> f64 {
        if self.flag(byte, shift) {
            1.0
        } else {
            -1.0
        }
    }

    /// An index chosen in proportion to whole-number weights that add up to
    /// a power of two, so that every bit pattern is a choice.
    pub fn pick(&self, byte: usize, shift: u32, weights: &[u32]) -> usize {
        let total: u32 = weights.iter().sum();
        let n = total.trailing_zeros();
        assert_eq!(
            1 << n,
            total,
            "choice weights must add up to a power of two"
        );
        let mut t = (self.raw(byte, shift, n) * SCRAMBLE[n as usize]) as i64 & i64::from(total - 1);
        for (i, &w) in weights.iter().enumerate() {
            t -= i64::from(w);
            if t < 0 {
                return i;
            }
        }
        weights.len() - 1
    }
}
