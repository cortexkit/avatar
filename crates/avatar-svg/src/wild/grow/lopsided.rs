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
use super::trunk::{smooth, soften};
use super::Pt;
use crate::wild::lopsided::strength;
use crate::wild::shape::{bbox, extents_at};
use crate::wild::{math, GENOME_LEN};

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
const MOST: f64 = 0.18;

/// One form of a lopsided creature.
#[derive(Clone, Copy, Debug)]
pub struct Form {
    pub kind: FormKind,
    /// The side it bends towards: -1 left, 1 right.
    pub side: f64,
    /// How far, in canvas units.
    pub amount: f64,
    /// The height of a bulge as a share of the trunk's height, or how low a
    /// raised shoulder begins, from 0 to 1. A lean ignores it.
    pub at: f64,
}

/// How a lopsided creature is bent. It is measured on the trunk, not on the
/// limbs, so that a form acts where the body itself shows it: a lean
/// measured to the tips of tall horns would hardly move the head under them.
#[derive(Clone, Debug)]
pub struct Lopsided {
    pub forms: Vec<Form>,
    /// The height of the ground, and of the trunk above it, before the bend.
    ground: f64,
    height: f64,
    /// How far the trunk reaches to each side at even steps from the ground
    /// to its top, smoothed.
    widths: Vec<f64>,
    /// How far its upper half reaches to each side.
    upper: f64,
    /// How much smaller the whole creature is drawn, about the middle of the
    /// ground under it, so that a raised horn stays on the canvas: 1 for most.
    pub scale: f64,
}

/// How far from its middle, up and to the sides, a bent creature may reach
/// on the canvas.
const EDGE: f64 = 112.0;

/// How many steps [`Lopsided`] measures the trunk's width in.
const STEPS: usize = 32;

impl Lopsided {
    /// The form of a creature whose trunk is `trunk` before the bend, or
    /// `None` for a creature that is its own mirror image.
    pub(super) fn read(bytes: &[u8; GENOME_LEN], trunk: &[Pt]) -> Option<Self> {
        let g = Genes::new(bytes, LOPSIDED);
        let strength = strength(g.byte(0), g.byte(3));
        if strength == 0.0 {
            return None;
        }
        let (_, top, half_width, ground) = bbox(trunk);
        let height = (ground - top).max(1e-6);
        // The outermost edge at each height, smoothed so that a spike does
        // not count as a wide body, and never less than a third of the body.
        let mut widths: Vec<f64> = (0..=STEPS)
            .map(|i| {
                let t = (i as f64).clamp(0.5, STEPS as f64 - 0.5) / STEPS as f64;
                extents_at(trunk, ground - t * height)
                    .last()
                    .map_or(0.0, |&(_, r)| r)
                    .max(half_width / 3.0)
            })
            .collect();
        for _ in 0..4 {
            soften(&mut widths);
        }
        let upper = widths[STEPS * 6 / 10..]
            .iter()
            .fold(0.0_f64, |m, &w| m.max(w));

        // A flat, wide creature is bent by its height: bent by its width, it
        // would be sheared nearly flat. And a tall, narrow one is bent as if
        // it were wider, because on a tall body the same shift is a smaller
        // angle, which nobody would see.
        let most = strength * MOST * half_width.max(0.5 * height).min(0.9 * height);
        let side = |i: usize| if g.byte(i) >= 128 { 1.0 } else { -1.0 };
        let form = |kind, side, amount, at: f64| Form {
            kind,
            side,
            amount,
            at: match kind {
                FormKind::Bulge => broad_height(&widths, 0.2 + 0.5 * at),
                _ => at,
            },
        };
        let main = KINDS[usize::from(g.byte(1)) * 3 / 256];
        let mut forms = vec![form(main, side(2), most, g.unit(4))];
        // Two in five also have a second, weaker form of another kind.
        if g.byte(5) < 102 {
            let others: Vec<FormKind> = KINDS.iter().copied().filter(|&k| k != main).collect();
            let kind = others[usize::from(g.byte(6)) * 2 / 256];
            forms.push(form(kind, side(7), most * g.lin(8, 0.2, 0.6), g.unit(9)));
        }
        Some(Self {
            forms,
            ground,
            height,
            widths,
            upper,
            scale: 1.0,
        })
    }

    /// The same bend for a creature that would reach over the canvas's edge
    /// with it, made smaller until it does not. `points` are the creature's
    /// points on the right of the axis; the other side mirrors them.
    pub(super) fn within_canvas<'a>(mut self, points: impl Iterator<Item = &'a Pt>) -> Self {
        let (mut wide, mut high) = (0.0_f64, 0.0_f64);
        for &(x, y) in points {
            for p in [(x, y), (-x, y)] {
                let q = self.bend(p);
                wide = wide.max(q.0.abs());
                high = high.max(self.ground - q.1);
            }
        }
        self.scale = (EDGE / wide.max(1e-6))
            .min((self.ground + EDGE) / high.max(1e-6))
            .min(1.0);
        self
    }

    /// Where the bend takes a point of the body, a limb, the belly or the
    /// hide.
    pub fn bend(&self, p: Pt) -> Pt {
        let q = self.forms.iter().fold(p, |q, f| self.bend_by(f, q));
        (
            q.0 * self.scale,
            self.ground + (q.1 - self.ground) * self.scale,
        )
    }

    /// Where the bend takes the point of the axis at height `y`: its x, and
    /// its height as drawn. The face keeps to the height it has on the even
    /// creature, whatever the bend lifts beside it.
    pub(super) fn bend_axis(&self, y: f64) -> (f64, f64) {
        let drawn = self.ground + (y - self.ground) * self.scale;
        (self.bend((0.0, y)).0, drawn)
    }

    /// How far to the right the axis is at the height `drawn` on the bent
    /// creature.
    pub(super) fn axis_at(&self, drawn: f64) -> f64 {
        self.bend((0.0, self.ground + (drawn - self.ground) / self.scale))
            .0
    }

    /// How far the trunk reaches to each side at height `t`.
    fn width(&self, t: f64) -> f64 {
        let at = t.clamp(0.0, 1.0) * STEPS as f64;
        let i = (at as usize).min(STEPS - 1);
        let (a, b) = (self.widths[i], self.widths[i + 1]);
        a + (b - a) * (at - i as f64)
    }

    fn bend_by(&self, f: &Form, p: Pt) -> Pt {
        // The height above the ground, as a share of the trunk's height.
        let t = ((self.ground - p.1) / self.height).max(0.0);
        match f.kind {
            FormKind::Lean => {
                // Nothing at the ground and all of it at the trunk's top,
                // more and more the higher up, and evenly on along the horns
                // above it. The curve matters: a body slanted evenly from
                // bottom to top looks as if it were falling. The crown tips
                // over with it, down on the side it leans to.
                let r = if t < 1.0 {
                    t * (0.3 + 0.7 * t)
                } else {
                    1.0 + 1.1 * (t - 1.0)
                };
                let u = (f.side * p.0 / self.upper).clamp(-1.3, 1.3);
                let tip = 0.42 * f.amount * u * smooth((t - 0.25) / 0.75);
                (p.0 + f.side * f.amount * r, p.1 + tip)
            }
            FormKind::Bulge => {
                // The swelling side moves out by the whole amount and the
                // other side follows it a little. The middle, where the face
                // is, moves half way between the two. What is above it on that
                // side is pushed up, as over a full cheek. A limb moves with
                // the skin it grows on.
                let u = f.side * p.0 / self.width(t);
                let far = if u > 0.0 { 1.0 } else { -1.0 } * smooth((u.abs() - 0.15) / 0.7);
                let d = (t - f.at) / 0.4;
                let hump = if d.abs() < 1.0 {
                    let w = 1.0 - d * d;
                    w * w
                } else {
                    0.0
                };
                (
                    p.0 + f.side * f.amount * hump * (0.6 + 0.4 * far),
                    p.1 - 0.55 * f.amount * far.max(0.0) * smooth((t - f.at) / 0.4),
                )
            }
            FormKind::Shoulders => {
                // One side of the upper body stands higher and a little
                // wider: a raised shoulder, not a tilt of the whole top. The
                // other side stays.
                let u = f.side * p.0 / self.upper;
                let from = 0.3 + 0.2 * f.at;
                let up = smooth((t - from) / 0.4) * smooth((u + 0.4) / 1.2);
                (p.0 + f.side * 0.45 * f.amount * up, p.1 - f.amount * up)
            }
        }
    }
}

/// The height nearest to `wanted` at which the body is broad enough to show
/// a swelling as one, given its widths from the ground up. On a waist, a
/// swollen side only looks like the waist moving over.
fn broad_height(widths: &[f64], wanted: f64) -> f64 {
    let widest = widths.iter().fold(0.0_f64, |m, &w| m.max(w));
    let steps = widths.len() - 1;
    (steps / 6..=steps * 4 / 5)
        .filter(|&i| widths[i] >= 0.7 * widest)
        .map(|i| i as f64 / steps as f64)
        .min_by(|a, b| math::compare((a - wanted).abs(), (b - wanted).abs()))
        .unwrap_or(wanted)
}
