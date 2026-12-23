//! Lopsided creatures. A creature may lean to one side, swell on one side,
//! or carry one shoulder higher than the other, and some have a second,
//! weaker one of these as well. How strongly, from not at all to plainly,
//! one number in the genome says ([`strength`]), so that a slight difference
//! between left and right is common and a crooked creature is rare.
//!
//! A creature is built symmetric first, limbs and all. Its form is then one
//! smooth bend of the whole plane, which the trunk, the limbs, the belly and
//! the hide pattern all go through, so whatever starts on the body still
//! starts on it. The bend is large and even: it never moves a single knot,
//! because a small crooked feature looks like a mistake and a large one
//! looks like the creature. The face is not bent. Its features move sideways
//! as whole pieces ([`super::place`]). The ground stays where it is, so the
//! creature still stands.

use super::genes::{Genes, LOPSIDED};
use super::trunk::smooth;
use super::Pt;
use crate::wild::lopsided::strength;
use crate::wild::GENOME_LEN;

/// The three ways a creature is lopsided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormKind {
    /// It leans to one side, more the higher up.
    Lean,
    /// One side swells, most at one height.
    Bulge,
    /// One shoulder, or one side of the crown, is higher than the other.
    Shoulders,
}

const KINDS: [FormKind; 3] = [FormKind::Lean, FormKind::Bulge, FormKind::Shoulders];

/// The most a form dares, as a share of the trunk's half-width.
const MOST: f64 = 0.36;

/// One form of a lopsided creature.
#[derive(Clone, Copy, Debug)]
pub struct Form {
    pub kind: FormKind,
    /// The side it bends towards: -1 left, 1 right.
    pub side: f64,
    /// How far, in canvas units.
    pub amount: f64,
    /// Where on the body, from 0 to 1: the height of a bulge, or how low a
    /// raised shoulder begins. A lean ignores it.
    pub at: f64,
}

/// How a lopsided creature is bent.
#[derive(Clone, Debug)]
pub struct Lopsided {
    pub forms: Vec<Form>,
    /// The height of the ground and of the highest point above it, and the
    /// trunk's half-width, before the bend.
    ground: f64,
    height: f64,
    half_width: f64,
}

impl Lopsided {
    /// The form of a creature standing on `ground`, `height` units high with
    /// its limbs, whose trunk reaches `half_width` to each side, or `None`
    /// for a creature that is its own mirror image.
    pub(super) fn read(
        bytes: &[u8; GENOME_LEN],
        ground: f64,
        height: f64,
        half_width: f64,
    ) -> Option<Self> {
        let g = Genes::new(bytes, LOPSIDED);
        // A flat, wide creature is bent by its height: bent by its width, it
        // would be sheared nearly flat.
        let most = strength(g.byte(0), g.byte(3)) * MOST * half_width.min(0.6 * height);
        if most == 0.0 {
            return None;
        }
        let side = |i: usize| if g.byte(i) >= 128 { 1.0 } else { -1.0 };
        let main = KINDS[usize::from(g.byte(1)) * 3 / 256];
        let mut forms = vec![Form {
            kind: main,
            side: side(2),
            amount: most,
            at: g.unit(4),
        }];
        // Two in five also have a second, weaker form of another kind.
        if g.byte(5) < 102 {
            let others: Vec<FormKind> = KINDS.iter().copied().filter(|&k| k != main).collect();
            forms.push(Form {
                kind: others[usize::from(g.byte(6)) * 2 / 256],
                side: side(7),
                amount: most * g.lin(8, 0.2, 0.6),
                at: g.unit(9),
            });
        }
        Some(Self {
            forms,
            ground,
            height,
            half_width,
        })
    }

    /// Where the bend takes a point of the body, a limb, the belly or the
    /// hide.
    pub fn bend(&self, p: Pt) -> Pt {
        self.forms.iter().fold(p, |q, f| self.bend_by(f, q))
    }

    fn bend_by(&self, f: &Form, p: Pt) -> Pt {
        // The height above the ground, as a share of the creature's height,
        // and the place across it towards the form's side.
        let t = ((self.ground - p.1) / self.height).max(0.0);
        let u = f.side * p.0 / self.half_width;
        match f.kind {
            FormKind::Lean => {
                // Nothing at the ground and all of it at the top, more and
                // more the higher up. The curve matters: a body slanted
                // evenly from bottom to top looks as if it were falling.
                (p.0 + f.side * f.amount * t * t, p.1)
            }
            FormKind::Bulge => {
                // The swelling side moves out by the whole amount and the
                // other side not at all, so the middle, where the face is,
                // moves half as far. Beyond the trunk, a limb moves with the
                // skin it grows on.
                let far = if u > 0.0 { 1.0 } else { -1.0 } * smooth((u.abs() - 0.2) / 0.6);
                let at = 0.22 + 0.4 * f.at;
                let d = (t - at) / 0.42;
                let hump = if d.abs() < 1.0 {
                    let w = 1.0 - d * d;
                    w * w
                } else {
                    0.0
                };
                (p.0 + f.side * f.amount * hump * (0.5 + 0.5 * far), p.1)
            }
            FormKind::Shoulders => {
                // One side of the upper body stands higher and a little
                // wider: a raised shoulder, not a tilt of the whole top. The
                // other side stays.
                let from = 0.3 + 0.2 * f.at;
                let up = smooth((t - from) / 0.45) * smooth((u + 0.35) / 1.1);
                (p.0 + f.side * 0.4 * f.amount * up, p.1 - f.amount * up)
            }
        }
    }
}
