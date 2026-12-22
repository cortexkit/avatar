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
use crate::geom::{box_of, edges_at, hump, lerp, max, min, pt, step, Pt};
use crate::hair::HairStyle;
use crate::palette::sparse as bare_crown;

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

/// The most each form dares, as a share of the head's half-width: as much
/// as a cartoonist would draw for the form to read at a glance, and no more.
/// Lean is measured at the crown, and is a quarter as much at the eyes.
fn greatest(kind: FormKind) -> f64 {
    match kind {
        FormKind::Lean => 0.26,
        FormKind::Bulge => 0.26,
        FormKind::Rise => 0.26,
    }
}

/// The least a lopsided outline strays from its own mirror image: see
/// [`stray`]. A form that strays less is drawn stronger until it passes.
/// Hair is never even, so a form it covers is taken for the way the hair
/// falls, and has to stray further to be seen: a little further under short
/// hair, and further still under hair that hides the skull.
pub fn floor(style: HairStyle) -> f64 {
    if bare_crown(style) {
        0.078
    } else if style.hides_skull() && style != HairStyle::Dreads {
        0.105
    } else {
        0.085
    }
}

/// How far a closed outline strays from being its own mirror image, as a
/// person sees it: one less the share of it that its mirror image covers,
/// measured along level lines from its top to its bottom. An outline that
/// is only slanted reads as a head held at a tilt, not as a lopsided one,
/// so the mirror is taken about the straight line that best follows the
/// middles of the level lines, not about the upright axis.
pub fn stray(poly: &[Pt]) -> f64 {
    let b = box_of(poly);
    let rows: Vec<(f64, f64, f64)> = (0..=48)
        .map(|i| {
            let y = lerp(b[1], b[3], lerp(0.01, 0.99, f64::from(i) / 48.0));
            let (left, right) = edges_at(poly, y);
            (y, left, right)
        })
        .collect();
    // The straight line x = a + k y through the middles, each row weighed by its width.
    let (mut sw, mut sy, mut sm, mut syy, mut sym) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for &(y, l, r) in &rows {
        let w = r - l;
        let m = (l + r) / 2.0;
        sw += w;
        sy += w * y;
        sm += w * m;
        syy += w * y * y;
        sym += w * y * m;
    }
    if sw <= 0.0 {
        return 0.0;
    }
    let var = syy - sy * sy / sw;
    let k = if var > 1e-9 {
        (sym - sy * sm / sw) / var
    } else {
        0.0
    };
    let a = (sm - k * sy) / sw;
    let mut both = 0.0;
    let mut either = 0.0;
    for &(y, l, r) in &rows {
        let (l, r) = (l - a - k * y, r - a - k * y);
        let common = max(0.0, min(r, -l) - max(l, -r));
        both += common;
        either += 2.0 * (r - l) - common;
    }
    if either > 0.0 {
        1.0 - both / either
    } else {
        0.0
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
    /// Whether the hair hides the top of the skull, so that a bulge shows
    /// only below it.
    hidden: bool,
}

impl Lopsided {
    /// The form of a head `h` units high and `w` units wide on each side,
    /// with hair in `style`, or `None` for the eleven in twelve heads that are their own mirror image.
    pub fn read(gr: &Grow, style: HairStyle, h: f64, w: f64) -> Option<Self> {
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
        Some(Self {
            forms,
            h,
            w,
            hidden: style.hides_skull(),
        })
    }

    /// The same bend, the second form turned to the other side.
    pub fn turned(&self) -> Self {
        let mut s = self.clone();
        for f in s.forms.iter_mut().skip(1) {
            f.side = -f.side;
        }
        s
    }

    /// The same bend, every form `k` times as strong, but never past what a
    /// cartoonist would dare at most: two fifths of the half-width.
    pub fn stronger(&self, k: f64) -> Self {
        let mut s = self.clone();
        for f in &mut s.forms {
            f.amount = min(f.amount * k, 0.4 * self.w);
        }
        s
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
                // Nothing at the chin and all of it at the crown, more and
                // more the higher up, and on at the same slope over the hair
                // above it. The curve matters: a head slanted evenly from
                // chin to crown reads as one held at a tilt.
                let r = if t <= 0.0 {
                    0.0
                } else if t <= 1.0 {
                    t * t
                } else {
                    1.0 + 2.0 * (t - 1.0)
                };
                pt(p.x + f.side * f.amount * r, p.y)
            }
            FormKind::Bulge => {
                // The swelling side moves out by the whole amount and the
                // other side not at all. The middle of the head, where the
                // face is, moves half as far, as one piece. A bulge swells
                // the jaw and cheek or the temple, never the eyes' own
                // height, where the face moving over would crowd the far eye.
                // Hair that hides the skull would hide a swollen temple too.
                let far = if u > 0.0 { 1.0 } else { -1.0 } * step(0.45, 1.0, u.abs());
                let share = 0.5 + 0.5 * far;
                let at = if self.hidden {
                    lerp(0.14, 0.32, f.at)
                } else if f.at < 0.5 {
                    lerp(0.14, 0.3, f.at * 2.0)
                } else {
                    lerp(0.72, 0.86, f.at * 2.0 - 1.0)
                };
                pt(p.x + f.side * f.amount * hump(t, at, 0.3) * share, p.y)
            }
            FormKind::Rise => {
                // Above the brows, one side of the skull, and the hair on it,
                // stands higher and a little wider: a raised shoulder, not a
                // tilt of the whole top. The far side stays.
                let from = lerp(0.56, 0.68, f.at);
                let up = step(from, from + 0.32, t) * step(-0.15, 0.75, u);
                pt(p.x + f.side * 0.45 * f.amount * up, p.y - f.amount * up)
            }
        }
    }
}
