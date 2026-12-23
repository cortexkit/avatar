//! Lopsided toys. A stuffed toy slumps: it leans to one side, has more
//! stuffing on one side, or one side of its top stands higher, and some have
//! a second, weaker one of these as well. How strongly, from not at all to
//! plainly, one number in the genome says ([`strength`]), so that most toys
//! are even or nearly so and a crooked one is rare.
//!
//! A toy is built even first, every part of it in place. Its form is then
//! one smooth bend of the whole plane. The stuffed pieces and the rows
//! knitted on them go through it point by point. What is sewn on moves as a
//! whole piece to wherever the bend takes the spot it is sewn to, so nothing
//! floats, tears or is squeezed out of shape. The face is not bent either:
//! each feature moves sideways to the middle of the piece at its height, so
//! the eyes stay level. The base stays on the ground where it was, so the
//! toy still sits firmly.

use avatar_svg::wild::lopsided::strength;

use super::genes::Genes;
use crate::geom::{clamp, lerp, max, smooth, Pt};

/// The three ways a toy is lopsided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormKind {
    /// The toy leans to one side, more the higher up.
    Lean,
    /// One side swells, most at one height.
    Bulge,
    /// One side of the top stands higher than the other.
    Rise,
}

const KINDS: [FormKind; 3] = [FormKind::Lean, FormKind::Bulge, FormKind::Rise];

/// The most a form dares, as a share of the toy's half-width.
const MOST: f64 = 0.36;

/// One form as the genome gives it: its share of the greatest amount, its
/// side (-1 left, 1 right) and where on the piece it is, from 0 to 1.
#[derive(Clone, Copy, Debug)]
struct Form {
    kind: FormKind,
    side: f64,
    amount: f64,
    at: f64,
    /// Whether a swelling on a two-piece toy is on the head.
    head: bool,
}

/// How a lopsided toy is bent, before the toy it bends is known.
#[derive(Clone, Copy, Debug)]
pub struct Lopsided {
    forms: [Option<Form>; 2],
}

/// The upright extent of a piece: its top, its base and its half-width.
#[derive(Clone, Copy, Debug)]
pub struct Extent {
    pub top: f64,
    pub base: f64,
    pub w: f64,
}

/// The bend of one built toy.
#[derive(Clone, Copy, Debug)]
pub struct Bend {
    forms: [Option<Form>; 2],
    body: Extent,
    /// The piece that carries the face: a two-piece toy's head, or the body.
    face: Extent,
}

impl Lopsided {
    /// Reads the region, or gives `None` for a toy that is its own mirror
    /// image. Bytes 0 and 1 are the strength, 2 the main form's kind, 3 its
    /// side, 4 its place and 5 its piece; 6 to 11 the same of the second
    /// form, with byte 6 saying whether there is one and byte 7 its share.
    /// On a toy with its eyes on `mounts` no side of the top rises, which
    /// would put one eye higher than the other: one side swells instead.
    pub fn read(g: Genes, mounts: bool) -> Option<Self> {
        let most = strength(g.byte(0), g.byte(1)) * MOST;
        if most == 0.0 {
            return None;
        }
        let side = |i: usize| if g.byte(i) >= 128 { 1.0 } else { -1.0 };
        let kinds = |kind: FormKind| {
            if mounts && kind == FormKind::Rise {
                FormKind::Bulge
            } else {
                kind
            }
        };
        let main = usize::from(g.byte(2)) * 3 / 256;
        let first = Form {
            kind: kinds(KINDS[main]),
            side: side(3),
            amount: most,
            at: g.unit(4),
            head: g.byte(5) >= 128,
        };
        // Two in five also have a second, weaker form of another kind.
        let second = (g.byte(6) < 102).then(|| {
            let other = (main + 1 + usize::from(g.byte(8) >= 128)) % 3;
            Form {
                kind: kinds(KINDS[other]),
                side: side(9),
                amount: most * g.lin(7, 0.2, 0.6),
                at: g.unit(10),
                head: g.byte(11) >= 128,
            }
        });
        Some(Self {
            forms: [Some(first), second],
        })
    }

    /// The bend for a toy whose pieces have these extents.
    pub fn bend(&self, body: Extent, face: Extent) -> Bend {
        let w = max(body.w, face.w);
        Bend {
            forms: self.forms.map(|f| {
                f.map(|f| Form {
                    amount: f.amount * w,
                    ..f
                })
            }),
            body,
            face,
        }
    }
}

/// 0 up to `lo`, 1 from `hi` on, and smooth between.
fn step(lo: f64, hi: f64, x: f64) -> f64 {
    smooth(clamp((x - lo) / (hi - lo), 0.0, 1.0))
}

/// A smooth hill, 1 at `at` and 0 from `reach` away on.
fn hump(x: f64, at: f64, reach: f64) -> f64 {
    let d = clamp((x - at) / reach, -1.0, 1.0);
    let k = 1.0 - d * d;
    k * k
}

impl Bend {
    /// Where the bend takes a point of the toy.
    pub fn warp(&self, p: Pt) -> Pt {
        self.forms.iter().flatten().fold(p, |q, f| self.one(f, q))
    }

    fn one(&self, f: &Form, p: Pt) -> Pt {
        match f.kind {
            FormKind::Lean => {
                // Nothing at the base and all of it at the top, more and
                // more the higher up, and on at the same slope above it. The
                // curve matters: a toy slanted evenly from base to top reads
                // as one that is falling over.
                let t = (self.body.base - p[1]) / (self.body.base - self.face.top);
                let r = if t <= 0.0 {
                    0.0
                } else if t <= 1.0 {
                    t * t
                } else {
                    1.0 + 2.0 * (t - 1.0)
                };
                [p[0] + f.side * f.amount * r, p[1]]
            }
            FormKind::Bulge => {
                // The swelling side moves out by the whole amount and the
                // other side not at all; the middle moves half as far.
                let e = if f.head { &self.face } else { &self.body };
                let t = (e.base - p[1]) / (e.base - e.top);
                let u = f.side * p[0] / e.w;
                let far = if u > 0.0 { 1.0 } else { -1.0 } * step(0.3, 0.95, u.abs());
                let at = lerp(0.24, 0.72, f.at);
                [
                    p[0] + f.side * f.amount * hump(t, at, 0.5) * (0.5 + 0.5 * far),
                    p[1],
                ]
            }
            FormKind::Rise => {
                // Above the eyes one side stands higher and a little wider.
                // The rise grows evenly across the top, so that the top
                // slants as one dome and has no corner.
                let e = &self.face;
                let t = (e.base - p[1]) / (e.base - e.top);
                let u = f.side * p[0] / e.w;
                let from = lerp(0.42, 0.58, f.at);
                let up = step(from, from + 0.55, t) * step(-0.95, 0.9, u);
                [p[0] + f.side * 0.15 * f.amount * up, p[1] - f.amount * up]
            }
        }
    }
}
