//! Version 4: the same sprout as version 3, grown from far more of its
//! genome.
//!
//! Version 3 draws every leaf of a plant alike, and its body, stems and
//! roots from a few numbers each. Version 4 first builds the sprout version
//! 3 draws and keeps every choice it made: the kinds, whether a part is
//! there, how many there are, every colour and every mood. It then reads
//! bytes 2,048 to 3,071 ([`genes`]) and builds the same sprout again with
//! grown parts, in two ways:
//!
//! * **Grown curves.** The body's outline gets a few broad genes that reach
//!   far, so that bodies differ at icon size, and a knot at each of twelve
//!   heights that gives it its own small turns at full size.
//! * **Its own shape for every part.** Each leaf, stem, root, petal, thorn
//!   and mark has bytes of its own that move its length, width, bend and
//!   place away from what the plant's other parts share. Parts of one plant
//!   stay related, and no two are the same.
//!
//! The middle of every gene's range draws what version 3 draws.
//!
//! A sprout may also be lopsided ([`lopsided`]), most a little or not at
//! all: it leans, swells on one side or rises on one side, and everything
//! that grows on it follows.
//!
//! Every shape is worked out when the creature is decoded and kept in its
//! structures; the drawing code only draws what is there.

pub(crate) mod body;
pub(crate) mod coat;
pub(crate) mod face;
pub(crate) mod lopsided;
pub(crate) mod plant;
pub(crate) mod roots;
pub(crate) mod skin;
#[cfg(test)]
mod tests;

use crate::reader::GENOME_LEN;

/// Where version 4's genes are: one fixed region for each part. Every gene
/// has a fixed byte that does not depend on any other gene's value, and a
/// region has room to spare, so that a part can take more genes without
/// moving another's. No region touches bytes 6,144 to 6,175 and 12,288 to
/// 12,479 (the depth genes of 3D creatures) or 16,000 to 16,002 (colours).
pub(crate) mod genes {
    /// How lopsided the sprout is, and in what way: 16 bytes.
    pub(crate) const LOPSIDED: usize = 2048;
    /// The body's outline: eight broad genes, then twelve knots from the top
    /// down. 32 bytes.
    pub(crate) const BODY: usize = 2064;
    /// What is welded to the body: a tuber's knobs, a berry's drupelets, a
    /// shrub's and a rosette's lobes, and the curled tip of a pod or a
    /// taproot. 64 bytes.
    pub(crate) const LUMPS: usize = 2096;
    /// The face's fine amounts. 48 bytes.
    #[allow(dead_code)]
    pub(crate) const FACE: usize = 2160;
    /// Eight bytes for every organ of the plant ([`super::plant::SLOTS`]):
    /// the shape of one leaf, fruit, thorn or tendril. 208 bytes.
    pub(crate) const ORGANS: usize = 2208;
    /// Eight bytes for every stem ([`super::plant`]). 96 bytes.
    pub(crate) const STEMS: usize = 2416;
    /// How far below its node each organ grows. 26 bytes, and 6 to spare.
    pub(crate) const BELOW: usize = 2512;
    /// How the arms are held: both together, and where each leaves the
    /// body. 8 bytes.
    pub(crate) const ARMS: usize = 2544;
    /// The flowers of the top shoot, the right side, the left side and the
    /// tail: five bytes for each flower, then nineteen for its petals, half
    /// a byte for a petal's length and half for its width. 96 bytes.
    pub(crate) const FLOWERS: usize = 2552;
    /// The legs: for each of up to four pairs, twenty bytes, then how long
    /// they all are. 88 bytes.
    pub(crate) const ROOTS: usize = 2648;
    /// The coat. 160 bytes.
    pub(crate) const COAT: usize = 2736;
    /// The skin's marks. 160 bytes.
    pub(crate) const SKIN: usize = 2896;
    /// The first byte after the regions: everything up to 3,071 is free.
    #[allow(dead_code)]
    pub(crate) const END: usize = 3072;
}

/// The genes only version 4 reads, each byte a number.
#[derive(Clone, Copy)]
pub(crate) struct Grow<'a> {
    bytes: &'a [u8; GENOME_LEN],
}

impl<'a> Grow<'a> {
    pub(crate) fn new(bytes: &'a [u8; GENOME_LEN]) -> Self {
        Self { bytes }
    }

    pub(crate) fn byte(&self, at: usize) -> u8 {
        debug_assert!(
            (genes::LOPSIDED..genes::END).contains(&at),
            "byte {at} lies outside version 4's genes"
        );
        self.bytes[at]
    }

    /// The byte as a number from 0 to 1.
    pub(crate) fn unit(&self, at: usize) -> f64 {
        f64::from(self.byte(at)) / 255.0
    }

    /// The byte as a number from -1 to 1.
    pub(crate) fn signed(&self, at: usize) -> f64 {
        self.unit(at) * 2.0 - 1.0
    }

    /// The byte as a number from `lo` to `hi`.
    pub(crate) fn lin(&self, at: usize, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit(at)
    }

    /// `n` knots from -1 to 1, one byte each from `at` on. The cube of each
    /// byte's value counts, so that most knots barely move and a few make a
    /// clear event: even knots would turn every outline into the same wobbly
    /// pebble. Each knot takes a quarter of each neighbour, and the sum is
    /// scaled back so that knots that agree keep their full reach.
    pub(crate) fn knots(&self, at: usize, n: usize) -> Vec<f64> {
        let raw: Vec<f64> = (0..n)
            .map(|i| {
                let v = self.signed(at + i);
                v * v * v
            })
            .collect();
        (0..n)
            .map(|i| {
                let before = raw[i.saturating_sub(1)];
                let after = raw[(i + 1).min(n - 1)];
                (raw[i] + 0.25 * (before + after)) / 1.5
            })
            .collect()
    }
}

/// 0 at and below `a`, 1 at and above `b`, smooth between.
pub(crate) fn step(a: f64, b: f64, x: f64) -> f64 {
    let t = crate::maths::clamp((x - a) / (b - a), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 1 at `at`, falling smoothly to 0 at `reach` to either side.
pub(crate) fn hump(x: f64, at: f64, reach: f64) -> f64 {
    let d = (x - at) / reach;
    if d.abs() >= 1.0 {
        0.0
    } else {
        (1.0 - d * d) * (1.0 - d * d)
    }
}
