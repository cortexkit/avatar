//! The rhythm of the yarn: how high each stripe is, where a colour change at
//! a tip falls, how far apart a horn's rings are, and how the rounds of a
//! stuffed piece are worked. A plain toy stays plain: these genes only shape
//! stripes, tips and rings that the toy's traits already give it.

use super::genes::{self, Genes};
use crate::geom::lerp;

/// How many stripes, and gaps between them, have a gene of their own. A
/// longer row of stripes starts again from the first.
const STRIPES: usize = 8;
/// How many stretches of a piece are worked in their own way.
const TIGHT: usize = 8;

/// The yarn genes.
#[derive(Clone, Copy, Debug)]
pub struct YarnForm {
    /// Each stripe's height and the gap after it, from 0 to 1.
    stripes: [[f64; 2]; STRIPES],
    /// How many rows more or fewer a tipped ear, a tipped tail and a paw
    /// have in the other yarn, as factors.
    pub tips: [f64; 3],
    /// The gap after each ring of a horn, from 0 to 1.
    rings: [f64; 6],
}

/// How the rounds of one stuffed piece are worked. A maker's hand is not a
/// machine's: some stretches come out tighter than others, the columns of
/// stitches wander a little to one side and back, and the rounds hang more
/// or less.
#[derive(Clone, Copy, Debug)]
pub struct Rounds {
    /// Where each stretch's first round lies, as shares of the way down.
    tight: [f64; TIGHT + 1],
    /// How far the columns lean in each stretch, in columns a round.
    lean: [f64; TIGHT],
    /// How much more the rounds of each stretch bow down, as factors.
    bow: [f64; TIGHT],
}

/// Reads the yarn's region: bytes 0 to 15 the stripes, 16 to 18 the tips and
/// 19 to 24 the rings.
pub fn read(bytes: &[u8; avatar_svg::wild::GENOME_LEN]) -> YarnForm {
    let g = Genes::new(bytes, genes::YARN);
    YarnForm {
        stripes: std::array::from_fn(|k| [g.unit(2 * k), g.unit(2 * k + 1)]),
        tips: [16, 17, 18].map(|i| 1.0 + 0.45 * g.signed(i)),
        rings: std::array::from_fn(|k| g.unit(19 + k)),
    }
}

impl YarnForm {
    /// Which of `n` rows are in the stripes' yarn. `period` and `phase` are
    /// the toy's stripe traits: without these genes a stripe one row high
    /// would come every `period` rows, the first at row `period - phase`.
    /// Rows are whole, so each stripe is one to three rows high; what a
    /// stripe is short of a whole row is carried to the next.
    pub fn striped(&self, n: usize, period: u32, phase: u32) -> Vec<bool> {
        let mut out = vec![false; n];
        let mut at = f64::from((period - phase) % period);
        let mut k = 0;
        while at < n as f64 {
            let [high, gap] = self.stripes[k % STRIPES];
            let end = at + 0.75 + 2.0 * high * high;
            let from = (at + 0.5) as usize;
            for slot in out.iter_mut().take((end + 0.5) as usize).skip(from) {
                *slot = true;
            }
            at = end + 0.55 + 1.9 * gap * gap + 0.5 * f64::from(period - 2);
            k += 1;
        }
        out
    }

    /// Which of `n` rows of a horn are its rings.
    pub fn ringed(&self, n: usize) -> Vec<bool> {
        let mut out = vec![false; n];
        let mut at = 1.0 + 1.5 * self.rings[5];
        let mut k = 0;
        while at < n as f64 {
            out[at as usize] = true;
            at += 2.0 + 2.4 * self.rings[k % self.rings.len()];
            k += 1;
        }
        out
    }
}

impl Rounds {
    /// Reads 24 bytes: how tight each stretch is, how far its columns lean
    /// and how far its rounds bow.
    pub fn read(g: Genes) -> Self {
        let mut tight = [0.0; TIGHT + 1];
        for i in 0..TIGHT {
            tight[i + 1] = tight[i] + 1.0 + 0.16 * g.signed(i);
        }
        let all = tight[TIGHT];
        Self {
            tight: tight.map(|v| v / all),
            lean: std::array::from_fn(|i| 0.22 * g.signed(8 + i)),
            bow: std::array::from_fn(|i| 1.0 + 0.4 * g.signed(16 + i)),
        }
    }

    /// How far the columns lean and how far the rounds bow at the share `u`
    /// of the rounds, smooth from stretch to stretch.
    pub fn hang(&self, u: f64) -> (f64, f64) {
        let at = (u.clamp(0.0, 1.0) * TIGHT as f64 - 0.5).clamp(0.0, (TIGHT - 1) as f64);
        let i = (at as usize).min(TIGHT - 2);
        let k = at - i as f64;
        (
            lerp(self.lean[i], self.lean[i + 1], k),
            lerp(self.bow[i], self.bow[i + 1], k),
        )
    }

    /// The share of the way down a piece at which the share `u` of its
    /// rounds is worked.
    pub fn round_at(&self, u: f64) -> f64 {
        let at = u.clamp(0.0, 1.0) * TIGHT as f64;
        let i = (at as usize).min(TIGHT - 1);
        self.tight[i] + (self.tight[i + 1] - self.tight[i]) * (at - i as f64)
    }

    /// The other way round: the share of the rounds worked by the share `v`
    /// of the way down.
    pub fn rounds_by(&self, v: f64) -> f64 {
        let mut i = 0;
        while i + 1 < TIGHT && self.tight[i + 1] < v {
            i += 1;
        }
        let part = (v - self.tight[i]) / (self.tight[i + 1] - self.tight[i]);
        (i as f64 + part) / TIGHT as f64
    }
}
