//! Version 4: the creature version 3 builds, grown from more of its genome.
//!
//! Version 4 keeps every choice version 3 makes, and every colour, and
//! gives the shapes genes of their own ([`genes`] says where they are).
//! Two kinds of gene do it:
//!
//! - **Broad genes** multiply the sizes of whole masses: a narrow crown, a
//!   heavy bottom, a long neck. They make creatures differ at a glance.
//! - **Features** are a few clear bumps and hollows along a curve. Most
//!   genes of a row give none and a few give a strong one, because one clear
//!   waist reads as a character and ten small dents read as dirt.
//!
//! A gene in the middle of its range leaves the shape as version 3 draws it.
//!
//! This type already draws more parts than any other, so the danger is a
//! pile of parts. New genes never add one, and the more a creature already
//! has, the less they move ([`Grow::calm`]).

pub mod coat;
pub mod crest;
pub mod face;
pub mod genes;
pub mod hiding;
pub mod limbs;
pub mod lopsided;
pub mod masses;
pub mod picks;
pub mod skin;
#[cfg(test)]
mod tests;

use avatar_svg::wild::tog::TogColour;

use crate::creature::{compose, creature, finish, Built, Masses};
use crate::genes::Reader;
use crate::geom::{clamp, lerp, max, min, smooth01};
use crate::mood::Version;
use crate::parts::Part;
use hiding::Hiding;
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
    /// Whether the creature must leave the face its room: the head keeps its
    /// width where the face is, and nothing round it grows past its version 3
    /// size, because a larger trunk or longer limbs make the head smaller in
    /// the frame.
    pub guard: bool,
    /// How much the body hides that it is lopsided.
    pub hiding: Hiding,
}

impl Grow<'_> {
    /// The factor broad gene `at` gives: `lo` at 0, 1 in the middle of the
    /// gene's range and `hi` at 255.
    pub fn broad(&self, at: usize, lo: f64, hi: f64) -> f64 {
        let s = self.r.sgn(at) * self.ease * lerp(1.0, self.calm, 0.5);
        1.0 + s * (if s < 0.0 { 1.0 - lo } else { hi - 1.0 })
    }

    /// A factor on the size of something round the head, held to 1 where the
    /// face needs the room.
    pub fn held(&self, factor: f64) -> f64 {
        if self.guard {
            min(factor, 1.0)
        } else {
            factor
        }
    }

    /// The factor gene `at` gives a part of the body: as [`Self::broad`],
    /// but calmer on a busy creature.
    pub fn fine(&self, at: usize, lo: f64, hi: f64) -> f64 {
        let s = self.signed(at);
        1.0 + s * (if s < 0.0 { 1.0 - lo } else { hi - 1.0 })
    }

    /// Gene `at` from -1 to 1, 0 in the middle of its range, less on a busy
    /// creature.
    pub fn signed(&self, at: usize) -> f64 {
        self.r.sgn(at) * self.calm
    }

    /// The features `n` genes from byte `at` on give a curve: most genes
    /// give none, and about one in six gives one of up to `reach` either
    /// way, spread softly over its neighbours. A curve on which every gene
    /// moves a little undulates evenly and reads as melting; one with two or
    /// three clear features has a shoulder, a hump or a hip.
    pub fn features(&self, at: usize, n: usize, reach: f64) -> Features {
        Features {
            reach: reach * self.calm,
            strengths: (at..at + n)
                .map(|i| {
                    let s = self.r.sgn(i);
                    smooth01((s.abs() - 0.7) / 0.3) * (if s < 0.0 { -1.0 } else { 1.0 })
                })
                .collect(),
        }
    }
}

/// A row of soft features along a curve, one for each gene, most of them 0.
pub struct Features {
    reach: f64,
    /// Each feature's strength, from -1 to 1.
    strengths: Vec<f64>,
}

impl Features {
    /// How far a feature spreads to either side, in steps between genes.
    const SPREAD: f64 = 2.2;

    /// The features' height at `t`, from 0 at the curve's start to 1 at its
    /// end. Where several lie on each other they share the reach: a run of
    /// strong genes makes a longer feature, not a deeper one.
    pub fn at(&self, t: f64) -> f64 {
        let u = t * (self.strengths.len() - 1) as f64;
        let (mut sum, mut weight) = (0.0, 0.0);
        for (i, v) in self.strengths.iter().enumerate() {
            let away = clamp((u - i as f64).abs() / Self::SPREAD, 0.0, 1.0);
            let near = 1.0 - smooth01(away);
            sum += near * v;
            weight += near * v.abs();
        }
        self.reach * sum / max(weight, 1.0)
    }
}

/// How much smaller than version 3's a grown creature's eyes may come out
/// before its masses are grown less.
const FACE_SLACK: f64 = 0.9;
/// The same for a creature bent further than others to look lopsided.
const BENT_SLACK: f64 = 0.8;
/// How far the body's width over its height may move from version 3's before
/// its masses are grown less.
const BUILD_SLACK: f64 = 1.16;

/// The width of a box over its height.
pub fn ratio(bx: [f64; 4]) -> f64 {
    (bx[2] - bx[0]) / (bx[3] - bx[1])
}

/// The version 4 creature of a genome, in the TOG colours `tog` when it is
/// set and in today's colours when it is `None`.
///
/// A grown body must still hold a face as large as version 3's: where a
/// heavy trunk or a narrow head leaves the eyes too small, the masses are
/// grown again with the face's room guarded, then with less reach, and in the
/// end at version 3's own sizes. Masses that come out much wider or taller
/// than version 3's are grown again with less reach too.
pub fn grown(bytes: &[u8], tog: Option<TogColour>) -> Built {
    let picks = Picks::of(&creature(bytes, tog, Version::V3));
    let calm = clamp(1.12 - 0.11 * picks.busy, 0.5, 1.0);
    let mut g = Grow {
        r: Reader::new(bytes),
        picks,
        calm,
        ease: 1.0,
        guard: false,
        hiding: Hiding::NONE,
    };
    for _ in 0..8 {
        let masses = compose(bytes, tog, Some(&g));
        if !g.same_build(masses.b.mass) {
            g.ease -= 0.2;
        } else {
            let c = g.finish(bytes, masses.clone());
            if g.holds_face(&c) {
                return g.shown(bytes, masses, c);
            }
            if g.guard {
                g.ease -= 0.5;
            }
            g.guard = true;
        }
        if g.ease < 0.1 {
            break;
        }
    }
    g.ease = 0.0;
    let masses = compose(bytes, tog, Some(&g));
    let c = g.finish(bytes, masses.clone());
    g.shown(bytes, masses, c)
}

impl Grow<'_> {
    fn finish(&self, bytes: &[u8], masses: Masses) -> Built {
        finish(bytes, masses, self.picks.spread, Version::V4, Some(self))
    }

    /// The creature `c` of `masses`, bent further where its finished outline
    /// hides that it is lopsided. A stronger bend takes more room in the
    /// frame, so it is held back where the drawing would shrink much.
    fn shown(&mut self, bytes: &[u8], masses: Masses, c: Built) -> Built {
        let Some(l) = &c.lopsided else {
            return c;
        };
        let least = min(BENT_SLACK * self.picks.eye_size, 0.95 * eye_size(&c));
        for share in [1.0, 0.7, 0.4] {
            self.hiding = c.hiding.times(share);
            if l.forms
                .iter()
                .all(|f| self.hiding.push(f.kind, f.at) < 1.02)
            {
                break;
            }
            let bent = self.finish(bytes, masses.clone());
            if self.same_face(&bent) && eye_size(&bent) >= least {
                return bent;
            }
        }
        c
    }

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

    /// Whether masses that fill `bx` have nearly version 3's width for their
    /// height: a creature much wider or taller for its size is another one.
    fn same_build(&self, bx: [f64; 4]) -> bool {
        let k = ratio(bx) / self.picks.ratio;
        (1.0 / BUILD_SLACK..=BUILD_SLACK).contains(&k)
    }

    /// Whether `c` has version 3's face, at nearly its size.
    fn holds_face(&self, c: &Built) -> bool {
        self.same_face(c) && eye_size(c) >= FACE_SLACK * self.picks.eye_size
    }

    /// Whether `c` is all in one piece and has version 3's eyes and mouth.
    fn same_face(&self, c: &Built) -> bool {
        let f = &c.face;
        let k = &self.picks;
        // The outline follows the piece the head belongs to. A mass that has
        // come loose from it leaves the outline hanging over the ground.
        let hangs = c.ground_y - c.bbox[3];
        (c.b.plan == 6 || hangs < k.hangs + 6.0)
            && f.eyes.len() == k.eyes
            && f.p.mouth_fits == k.mouth_fits
            && f.mouth_plan == k.mouth_plan
            && f.eye_plan == k.eye_plan
    }
}

/// The radius of a creature's main eyes.
fn eye_size(c: &Built) -> f64 {
    if c.face.eye_plan == 1 {
        c.face.p.big
    } else {
        c.face.p.r
    }
}
