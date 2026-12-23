//! The grown coat: how long the wool, fur, spines or scales are, and which
//! way they lean, along the body's side.
//!
//! Version 3's coat is the same all round. Version 4 gives it a course: a
//! mane, bare flanks, a tufted foot. A coat stays a coat, so somewhere it is
//! always at least as long as version 3's, and where it is longer its teeth
//! are wider too, as longer locks are.

use super::genes::COAT;
use super::masses::along;
use super::Grow;
use crate::geom::{clamp, lerp, max, min};

/// Genes for the length down the side, crown to base.
const LENGTHS: usize = 8;
/// Genes for the lean.
const LEANS: usize = 5;

/// How a coat runs down the side of a body.
pub struct Course {
    /// The factor on the coat's length at each of a row of places.
    length: Vec<f64>,
    /// What is added to its lean.
    lean: Vec<f64>,
}

impl Course {
    /// The course of a coat in `region`: everywhere (0), on the crown only (1)
    /// or on the lower body only (2).
    pub fn read(g: &Grow, region: usize) -> Self {
        let raw: Vec<f64> = (0..LENGTHS)
            .map(|i| {
                // Bent toward the ends of the range, so that long and short
                // stretches both come out clearly.
                let s = g.signed(COAT + i);
                let s = s * (1.5 - 0.5 * s * s);
                1.0 + s * (if s < 0.0 { 0.82 } else { 0.7 })
            })
            .collect();
        // The coat is long somewhere, and where it grows at all.
        let grows = [0..LENGTHS, 0..3, LENGTHS - 4..LENGTHS][region].clone();
        let longest = raw[grows].iter().fold(0.0, |m, &v| max(m, v));
        let up = max(1.0, 1.15 / longest);
        Self {
            length: raw
                .iter()
                .map(|v| min(v * up, if g.guard { 1.15 } else { 1.7 }))
                .collect(),
            lean: (0..LEANS).map(|i| 0.4 * g.signed(COAT + 12 + i)).collect(),
        }
    }

    /// The factor on the coat's length at the share `t` of the way down.
    pub fn length(&self, t: f64) -> f64 {
        along(&self.length, t)
    }

    /// The coat's lean there, `lean` being version 3's.
    pub fn lean(&self, t: f64, lean: f64) -> f64 {
        clamp(lean + along(&self.lean, t), 0.0, 1.0)
    }

    /// The factor on the width of its teeth there.
    fn width(&self, t: f64) -> f64 {
        lerp(0.72, 1.12, min(self.length(t) / 1.4, 1.0))
    }

    /// The most the coat stands out past version 3's, over the crown and
    /// down the side, which the fit into the frame makes room for.
    pub fn most(&self) -> [f64; 2] {
        let over =
            |from: usize, to: usize| self.length[from..to].iter().fold(0.0, |m, &v| max(m, v));
        [over(0, 3), over(2, LENGTHS)]
    }

    /// Where the teeth of a coat begin and end along a side `total` long,
    /// `chord` the width of one of version 3's.
    pub fn teeth(&self, total: f64, chord: f64) -> Vec<f64> {
        const STEPS: usize = 160;
        // How many teeth fit up to each of a row of places.
        let mut count = vec![0.0];
        for i in 0..STEPS {
            let t = (i as f64 + 0.5) / STEPS as f64;
            count.push(count[i] + total / STEPS as f64 / (chord * self.width(t)));
        }
        let n = max(4.0, count[STEPS].round());
        let k = count[STEPS] / n;
        let mut ends = vec![0.0];
        let mut i = 0;
        for tooth in 1..n as usize {
            let want = tooth as f64 * k;
            while count[i + 1] < want {
                i += 1;
            }
            let part = (want - count[i]) / (count[i + 1] - count[i]);
            ends.push(total * (i as f64 + part) / STEPS as f64);
        }
        ends.push(total);
        ends
    }
}
