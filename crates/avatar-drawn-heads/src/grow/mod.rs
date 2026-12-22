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
//! About one head in twelve is also lopsided ([`lopsided`]): its body leans,
//! swells on one side or rises on one side, and everything on it follows.

pub mod lopsided;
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
        let raw: Vec<f64> = (0..n).map(|i| self.signed(at + i)).collect();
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
}
