//! Version 4: the same head as version 3, grown from far more of its genome.
//!
//! Version 3 picks most parts from lists and draws each the same every time.
//! Version 4 keeps every choice version 3 makes, every colour and every
//! mood, and reads bytes 2048 to 3071 (see [`crate::genes::grown`]) to grow
//! the parts instead, in three ways:
//!
//! * **Fine genes.** An amount version 3 reads from a few bits moves in
//!   steps. A new byte moves it by up to half a step either way, so the steps
//!   disappear and the proportions stay.
//! * **Grown curves.** An outline that was a formula of a few numbers gets
//!   knots at fixed places along it, one byte each, smoothed against their
//!   neighbours so that noise cannot make a saw edge, and a few broad genes
//!   with a longer reach.
//! * **Kinds as places on a scale.** A kind that differs from its neighbours
//!   only in proportion becomes a set of numbers that genes move away from
//!   the kind's own.
//!
//! A head may also be lopsided ([`lopsided`]), most a little or not at all:
//! it leans, swells on one side or rises on one side, and everything on it
//! follows.

pub mod beard;
pub mod ears;
pub mod face;
pub mod gaps;
pub mod hair;
pub mod lopsided;
pub mod marks;
pub mod skull;
#[cfg(test)]
mod tests;

use avatar_svg::wild::GENOME_LEN;

use crate::genes::grown;

/// The genes only version 4 reads: whole bytes, each a number from 0 to 1.
#[derive(Clone, Copy)]
pub struct Grow<'a> {
    bytes: &'a [u8; GENOME_LEN],
}

impl<'a> Grow<'a> {
    pub fn new(bytes: &'a [u8; GENOME_LEN]) -> Self {
        Self { bytes }
    }

    pub fn byte(&self, at: usize) -> u8 {
        debug_assert!(
            (grown::LOPSIDED..grown::END).contains(&at),
            "byte {at} lies outside version 4's genes"
        );
        self.bytes[at]
    }

    /// The byte as a number from 0 to 1.
    pub fn unit(&self, at: usize) -> f64 {
        f64::from(self.byte(at)) / 255.0
    }

    /// The byte as a number from -1 to 1.
    pub fn signed(&self, at: usize) -> f64 {
        self.unit(at) * 2.0 - 1.0
    }

    /// `n` knots from -1 to 1, one byte each from `at` on, smoothed: each
    /// knot takes a quarter of each neighbour, and the sum is scaled back so
    /// that knots that all agree keep their full reach. A knot at an end
    /// counts itself in place of the neighbour it lacks.
    pub fn knots(&self, at: usize, n: usize) -> Vec<f64> {
        self.knots_shaped(at, n, |v| v)
    }

    /// As [`Grow::knots`], with each byte's value from -1 to 1 first put
    /// through `shape`: a shape such as `v * |v|` keeps most knots modest and
    /// leaves the full reach to the few bytes near either end.
    pub fn knots_shaped(&self, at: usize, n: usize, shape: impl Fn(f64) -> f64) -> Vec<f64> {
        let raw: Vec<f64> = (0..n).map(|i| shape(self.signed(at + i))).collect();
        (0..n)
            .map(|i| {
                let left = raw[i.saturating_sub(1)];
                let right = raw[(i + 1).min(n - 1)];
                (raw[i] + 0.25 * (left + right)) / 1.5
            })
            .collect()
    }
}

/// The share of its range one step of an `n`-bit amount is.
pub fn step_of(n: u32) -> f64 {
    1.0 / f64::from((1u32 << n) - 1)
}

/// An amount version 3 reads in steps of `step`, moved by the fine gene at
/// `slot` by up to half a step either way. Without version 4's genes it is
/// the amount itself.
pub fn tune(gr: Option<&Grow>, slot: usize, value: f64, step: f64) -> f64 {
    match gr {
        None => value,
        Some(gr) => value + (gr.unit(slot) - 0.5) * step,
    }
}

/// Where each fine gene lies. The first block belongs to the skull, the
/// rest are filled part by part.
pub mod fine {
    use crate::genes::grown::FINE;

    pub const HEAD_SIZE: usize = FINE;
    pub const HEAD_LONG: usize = FINE + 1;
    pub const HEAD_JAW: usize = FINE + 2;
    pub const HEAD_CHEEK: usize = FINE + 3;
    pub const HEAD_CHIN: usize = FINE + 4;
    pub const HEAD_CROWN: usize = FINE + 5;
    pub const HEAD_FLAT: usize = FINE + 6;
    /// Where the eyes sit, how far down the mouth is, where the nose's base is.
    pub const FACE_EYES: usize = FINE + 7;
    pub const FACE_MOUTH: usize = FINE + 8;
    pub const FACE_NOSE: usize = FINE + 9;
    /// The eyes' size, height, spacing, slant, tilt, pupils and lids.
    pub const EYE_SIZE: usize = FINE + 10;
    pub const EYE_TALL: usize = FINE + 11;
    pub const EYE_APART: usize = FINE + 12;
    pub const EYE_SLANT: usize = FINE + 13;
    pub const EYE_TILT: usize = FINE + 14;
    pub const EYE_PUPIL: usize = FINE + 15;
    pub const EYE_LID: usize = FINE + 16;
    /// The brows' weight, slope, gap over the eye, length and bow.
    pub const BROW_WEIGHT: usize = FINE + 17;
    pub const BROW_TILT: usize = FINE + 18;
    pub const BROW_GAP: usize = FINE + 19;
    pub const BROW_LENGTH: usize = FINE + 20;
    pub const BROW_BOW: usize = FINE + 21;
    /// The nose's width, the height of its bridge and the size of its tip.
    pub const NOSE_WIDTH: usize = FINE + 22;
    pub const NOSE_HIGH: usize = FINE + 23;
    pub const NOSE_TIP: usize = FINE + 24;
    /// The mouth's width, curve, lift at one corner and lips.
    pub const MOUTH_WIDTH: usize = FINE + 25;
    pub const MOUTH_CURVE: usize = FINE + 26;
    pub const MOUTH_SKEW: usize = FINE + 27;
    pub const MOUTH_FULL: usize = FINE + 28;
    /// The hair's volume, hairline, parting, sideburns and length.
    pub const HAIR_VOLUME: usize = FINE + 29;
    pub const HAIR_FORE: usize = FINE + 30;
    pub const HAIR_PART: usize = FINE + 31;
    pub const HAIR_BURNS: usize = FINE + 32;
    pub const HAIR_LENGTH: usize = FINE + 33;
    /// The beard's length, thickness, how high it climbs the cheek, and the
    /// moustache's size.
    pub const BEARD_LONG: usize = FINE + 34;
    pub const BEARD_THICK: usize = FINE + 35;
    pub const BEARD_CHEEK: usize = FINE + 36;
    pub const BEARD_TASH: usize = FINE + 37;
    /// The ears' size, height and how far they stand out.
    pub const EAR_SIZE: usize = FINE + 38;
    pub const EAR_LOW: usize = FINE + 39;
    pub const EAR_STICK: usize = FINE + 40;
}
