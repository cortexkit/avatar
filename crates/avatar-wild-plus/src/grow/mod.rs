//! Version 4: the creature version 3 builds, grown from more of its genome.
//!
//! Version 4 keeps every choice version 3 makes, and every colour, and
//! gives the shapes genes of their own ([`genes`] says where they are).
//! Two kinds of gene do it:
//!
//! - **Broad genes** multiply the sizes of whole masses: a narrow crown, a
//!   heavy bottom, a long neck. They make creatures differ at a glance.
//! - **Knots** give a curve its own value at each of a row of places. Most
//!   stay small and a few are strong, because one clear waist reads as a
//!   character and ten small dents read as dirt.
//!
//! A gene in the middle of its range leaves the shape as version 3 draws it.
//!
//! This type already draws more parts than any other, so the danger is a
//! pile of parts. New genes never add one, and the more a creature already
//! has, the less they move ([`Grow::calm`]).

pub mod genes;
pub mod lopsided;
pub mod masses;
pub mod picks;
pub mod skin;
#[cfg(test)]
mod tests;

use avatar_svg::wild::tog::TogColour;

use crate::creature::{build, creature, Built};
use crate::genes::Reader;
use crate::geom::{clamp, lerp};
use crate::mood::Version;
use crate::parts::Part;
use picks::Picks;

/// The genes that grow one creature, and what tempers them.
pub struct Grow<'a> {
    pub r: Reader<'a>,
    pub picks: Picks,
    /// How far small features reach, from 0.5 on the busiest creature to 1
    /// on a plain one.
    calm: f64,
    /// How far broad genes reach: 1, or less where the full reach left the
    /// face too little room.
    ease: f64,
}

impl Grow<'_> {
    /// The factor broad gene `at` gives: `lo` at 0, 1 in the middle of the
    /// gene's range and `hi` at 255.
    pub fn broad(&self, at: usize, lo: f64, hi: f64) -> f64 {
        let s = self.r.sgn(at) * self.ease * lerp(1.0, self.calm, 0.5);
        1.0 + s * (if s < 0.0 { 1.0 - lo } else { hi - 1.0 })
    }

    /// `n` knots from byte `at` on, most of them small and a few strong, up
    /// to `reach` either way. Neighbours are smoothed into each other, so
    /// that no run of genes can make a saw edge.
    pub fn events(&self, at: usize, n: usize, reach: f64) -> Vec<f64> {
        let raw: Vec<f64> = (at..at + n)
            .map(|i| {
                let s = self.r.sgn(i);
                reach * self.calm * (0.25 * s + 0.75 * s * s * s)
            })
            .collect();
        (0..n)
            .map(|i| {
                let near = raw[i.saturating_sub(1)] + raw[(i + 1).min(n - 1)];
                0.5 * raw[i] + 0.25 * near
            })
            .collect()
    }
}

/// How much smaller than version 3's a grown creature's eyes may come out
/// before its masses are grown less.
const FACE_SLACK: f64 = 0.9;

/// The version 4 creature of a genome, in the TOG colours `tog` when it is
/// set and in today's colours when it is `None`.
///
/// A grown body must still hold a face as large as version 3's: where a
/// heavy trunk or a narrow head leaves the eyes too small, the masses are
/// grown again with less reach, and in the end at version 3's own sizes.
pub fn grown(bytes: &[u8], tog: Option<TogColour>) -> Built {
    let picks = Picks::of(&creature(bytes, tog, Version::V3));
    let calm = clamp(1.12 - 0.11 * picks.busy, 0.5, 1.0);
    let mut g = Grow {
        r: Reader::new(bytes),
        picks,
        calm,
        ease: 1.0,
    };
    for ease in [1.0, 0.5] {
        g.ease = ease;
        let c = build(bytes, g.picks.spread, tog, Version::V4, Some(&g));
        if g.holds_face(&c) {
            return c;
        }
    }
    g.ease = 0.0;
    build(bytes, g.picks.spread, tog, Version::V4, Some(&g))
}

impl Grow<'_> {
    /// Gives the parts the fills version 3 gave them. A limb that shows only
    /// as a low bump, or that has to go behind the body, takes a shade that
    /// fits there, and which limbs do depends on their size.
    pub fn keep_fills(&self, parts: &mut [Part]) {
        for part in parts {
            let old = self.picks.fills.iter().find(|(name, _)| *name == part.name);
            if let Some((_, fills)) = old.filter(|(_, f)| f.len() == part.layers.len()) {
                for (layer, &fill) in part.layers.iter_mut().zip(fills) {
                    layer.fill = fill;
                }
            }
        }
    }

    /// Whether `c` has version 3's eyes and mouth, at nearly their size.
    fn holds_face(&self, c: &Built) -> bool {
        let f = &c.face;
        let k = &self.picks;
        let size = if f.eye_plan == 1 { f.p.big } else { f.p.r };
        f.eyes.len() == k.eyes
            && f.p.mouth_fits == k.mouth_fits
            && f.mouth_plan == k.mouth_plan
            && f.eye_plan == k.eye_plan
            && size >= FACE_SLACK * k.eye_size
    }
}
