//! Lopsided heads. About one head in twelve has a body that is not its own
//! mirror image: it leans to one side, swells on one side, or rises higher
//! on one side over the top, and some have a second, weaker one of these as
//! well.
//!
//! A head is built symmetric first, every part of it in place. Its form is
//! then one smooth bend of the whole plane, which the outline, the ears, the
//! hair and the beard all go through, so that whatever starts on the skin
//! still starts on it: nothing floats, tears or leaves a gap. The bend never
//! moves single knots. The face is not bent: each feature moves sideways as
//! a whole, by as much as the middle of the head moves at its height, so
//! the eyes stay level and the face sits halfway between the two edges of
//! the head where it is drawn. The chin and the neck stay where they are, so
//! the head still stands on its neck.

use super::Grow;
use crate::genes::grown::LOPSIDED;
use crate::geom::{hump, lerp, max, pt, step, Pt};

/// A head is lopsided when its gate byte is below this: 21 of 256, about one
/// in twelve.
pub const GATE: u8 = 21;

/// The three ways a head is lopsided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormKind {
    /// The head leans to one side, more the higher up.
    Lean,
    /// One side swells, most at one height.
    Bulge,
    /// One side of the top of the head rises higher than the other.
    Rise,
}

const KINDS: [FormKind; 3] = [FormKind::Lean, FormKind::Bulge, FormKind::Rise];

/// The most each form dares, as a share of the head's half-width: what a
/// cartoonist would draw and no more. Lean is measured at the crown, and is
/// half as much at the eyes.
fn greatest(kind: FormKind) -> f64 {
    match kind {
        FormKind::Lean => 0.18,
        FormKind::Bulge => 0.18,
        FormKind::Rise => 0.18,
    }
}

/// One form of a lopsided head.
#[derive(Clone, Copy, Debug)]
pub struct Form {
    pub kind: FormKind,
    /// The side it bends towards: -1 left, 1 right.
    pub side: f64,
    /// How far, in frame units.
    pub amount: f64,
    /// Where on the head, from 0 to 1: the height of a bulge, or how low a
    /// rise begins. A lean ignores it.
    pub at: f64,
}

/// How a lopsided head is bent.
#[derive(Clone, Debug)]
pub struct Lopsided {
    pub forms: Vec<Form>,
    /// The head's height, and its greatest half-width before the bend.
    h: f64,
    w: f64,
}

impl Lopsided {
    /// The form of a head `h` units high and `w` units wide on each side, or
    /// `None` for the eleven in twelve heads that are their own mirror image.
    pub fn read(gr: &Grow, h: f64, w: f64) -> Option<Self> {
        let o = LOPSIDED;
        if gr.byte(o) >= GATE {
            return None;
        }
        let side = |at: usize| if gr.byte(at) >= 128 { 1.0 } else { -1.0 };
        let main = KINDS[usize::from(gr.byte(o + 1)) * 3 / 256];
        // The main form always shows clearly: 60% to 100% of the most it dares.
        let mut forms = vec![Form {
            kind: main,
            side: side(o + 2),
            amount: lerp(0.6, 1.0, gr.unit(o + 3)) * greatest(main) * w,
            at: gr.unit(o + 4),
        }];
        // Two in five also have a second, weaker form of another kind.
        if gr.byte(o + 5) < 102 {
            let others: Vec<FormKind> = KINDS.iter().copied().filter(|&k| k != main).collect();
            let kind = others[usize::from(gr.byte(o + 6)) * 2 / 256];
            forms.push(Form {
                kind,
                side: side(o + 7),
                amount: lerp(0.35, 0.55, gr.unit(o + 8)) * greatest(kind) * w,
                at: gr.unit(o + 9),
            });
        }
        Some(Self { forms, h, w })
    }

    /// Where the bend takes a point of the head, its hair or its beard.
    pub fn warp(&self, p: Pt) -> Pt {
        self.forms
            .iter()
            .fold(p, |q, f| self.bend(f, q).with_sharp(p.sharp))
    }

    /// How far the middle of the head moves sideways at height `y`: the
    /// whole face at that height moves this far.
    pub fn shift(&self, y: f64) -> f64 {
        self.warp(pt(0.0, y)).x
    }

    fn bend(&self, f: &Form, p: Pt) -> Pt {
        // The height above the chin, as a share of the head's height.
        let t = -p.y / self.h;
        let u = f.side * p.x / self.w;
        match f.kind {
            FormKind::Lean => {
                // Nothing at the chin, all of it at the crown, and on at the
                // same slope over the hair above it.
                let r = max(t, 0.0);
                pt(p.x + f.side * f.amount * r, p.y)
            }
            FormKind::Bulge => {
                // The swelling side moves out by the whole amount and the
                // other side not at all. The middle of the head, where the
                // face is, moves half as far, as one piece. A bulge swells
                // the jaw and cheek or the temple, never the eyes' own
                // height, where the face moving over would crowd the far eye.
                let far = if u > 0.0 { 1.0 } else { -1.0 } * step(0.45, 1.0, u.abs());
                let share = 0.5 + 0.5 * far;
                let at = if f.at < 0.5 {
                    lerp(0.14, 0.3, f.at * 2.0)
                } else {
                    lerp(0.72, 0.86, f.at * 2.0 - 1.0)
                };
                pt(p.x + f.side * f.amount * hump(t, at, 0.3) * share, p.y)
            }
            FormKind::Rise => {
                // Above the brows, one side of the skull, and the hair on it,
                // stands higher; the far side stays.
                let from = lerp(0.56, 0.68, f.at);
                let up = step(from, from + 0.32, t) * step(-0.6, 0.7, u);
                pt(p.x, p.y - f.amount * up)
            }
        }
    }
}
