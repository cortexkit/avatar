//! Lopsided toys. A stuffed toy slumps: it leans to one side, has more
//! stuffing on one side, or one side of its top stands higher, and some have
//! a second, weaker one of these as well. How strongly, from not at all to
//! plainly, one number in the genome says ([`strength`]), so that most toys
//! are even or nearly so and a crooked one is rare.
//!
//! A toy is built even first, every part of it in place. Its form is then
//! one smooth bend. The outlines of the stuffed pieces go through it point
//! by point, and their rows are laid across the bent outlines. What is sewn
//! on moves as a whole piece to wherever the bend takes the spot it is sewn
//! to, so nothing floats, tears or is squeezed out of shape. The face is not
//! bent either: each feature moves sideways to the middle of the piece at
//! its height, so the eyes stay level. The base stays on the ground where it
//! was, so the toy still sits firmly.

use avatar_svg::wild::lopsided::strength;

use super::genes::Genes;
use crate::geom::{clamp, hyp, lerp, max, smooth, Pt};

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

/// The most a form dares, as a share of the toy's half-width. Each form
/// stretches it a little ([`Bend::warp`]), so that the most lopsided toys
/// of every form look equally crooked.
const MOST: f64 = 0.18;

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
    /// Whether the toy's eyes stand on its crown.
    mounts: bool,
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
    /// Whether the face is on a head of its own.
    stacked: bool,
    mounts: bool,
}

impl Lopsided {
    /// Reads the region, or gives `None` for a toy that is its own mirror
    /// image. Bytes 0 and 1 are the strength, 2 the main form's kind, 3 its
    /// side, 4 its place and 5 its piece; 6 to 11 the same of the second
    /// form, with byte 6 saying whether there is one and byte 7 its share.
    /// `mounts` says whether the toy's eyes stand on its crown, on stalks or
    /// bumps. On such a toy no side of the top rises, which would put one eye
    /// higher than the other: one side swells instead.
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
            mounts,
        })
    }

    /// The bend for a toy whose pieces have these extents.
    pub fn bend(&self, body: Extent, face: Extent, stacked: bool) -> Bend {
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
            stacked,
            mounts: self.mounts,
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

/// A piece with more stuffing on one side: everything round a middle on
/// that side, `at` of the way up the piece, is pushed away from it by
/// `amount`, less the farther it is, and the far side not at all. Pushing
/// outwards all round, not only sideways, makes the swelling a round lobe;
/// pushed sideways alone it comes to a point. What is on the ground moves
/// sideways only.
fn swell(e: &Extent, side: f64, at: f64, amount: f64, p: Pt) -> Pt {
    let c = [side * 0.42 * e.w, e.base - at * (e.base - e.top)];
    let d = [p[0] - c[0], p[1] - c[1]];
    let l = hyp(d[0], d[1]);
    if l < 1e-9 {
        return p;
    }
    let push =
        amount * (1.0 - step(0.4, 1.25, l / e.w)) * smooth(clamp(l / (0.45 * e.w), 0.0, 1.0));
    let t = (e.base - p[1]) / (e.base - e.top);
    [
        p[0] + d[0] / l * push,
        p[1] + d[1] / l * push * step(0.0, 0.3, t) * 0.8,
    ]
}

/// Which of a toy's pieces a point is on, or sewn to. A one-piece toy's
/// body carries its face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Body,
    Face,
}

impl Bend {
    /// Where the bend takes a point of the toy that is on, or sewn to, the
    /// piece `on`. A toy that leans leans as a whole, but only one piece of
    /// a two-piece toy swells: the head covers the top of the body, so the
    /// two need not match where they meet.
    pub fn warp(&self, on: On, p: Pt) -> Pt {
        self.forms.iter().flatten().fold(p, |q, f| {
            let whole = !self.stacked || f.kind == FormKind::Lean;
            let head = f.head || f.kind == FormKind::Rise;
            if whole || head == (on == On::Face) {
                self.one(f, q)
            } else {
                q
            }
        })
    }

    fn one(&self, f: &Form, p: Pt) -> Pt {
        match f.kind {
            FormKind::Lean => {
                // Nothing at the base and all of it at the top, more and
                // more the higher up, and on at the same slope above it. The
                // curve matters: a toy slanted evenly from base to top reads
                // as one that is falling over.
                let high = self.body.base - self.face.top;
                let t = clamp((self.body.base - p[1]) / high, 0.0, 1.6);
                let (r, slope) = if t <= 1.0 {
                    (t * (0.3 + 0.7 * t), 0.3 + 1.4 * t)
                } else {
                    (1.0 + 1.7 * (t - 1.0), 1.7)
                };
                // A stuffed thing that bends turns its top with it: the side
                // it leans to dips and the other rises. A head sewn on a
                // body turns the most, and its seam with it.
                let (much, turns) = if self.stacked {
                    let neck = (self.body.base - self.face.base) / high;
                    (1.5, 0.9 * step(neck - 0.08, neck + 0.12, t))
                } else {
                    (1.85, 0.55 * step(0.3, 0.8, t))
                };
                // Under eyes that stand on the crown it turns less, so that
                // they can stay level.
                let turns = if self.mounts { 0.45 * turns } else { turns };
                let a = f.amount * much;
                [
                    p[0] + f.side * a * r,
                    p[1] + f.side * p[0] * a * slope / high * turns,
                ]
            }
            FormKind::Bulge => {
                let e = if f.head { &self.face } else { &self.body };
                let at = lerp(0.3, 0.6, f.at);
                let q = swell(e, f.side, at, 1.5 * f.amount, p);
                // The other side follows a little, so that it caves in where
                // this one swells.
                let t = (e.base - p[1]) / (e.base - e.top);
                let far = step(0.0, 0.8, -f.side * p[0] / e.w);
                [
                    q[0] + f.side * 0.5 * f.amount * hump(t, at, 0.6) * far,
                    q[1],
                ]
            }
            FormKind::Rise => {
                // A swelling high up on one side lifts that side of the top
                // as a round shoulder. The other side dips a little.
                let e = &self.face;
                let q = swell(e, f.side, lerp(0.62, 0.74, f.at), 1.4 * f.amount, p);
                let t = (e.base - p[1]) / (e.base - e.top);
                let u = clamp(f.side * p[0] / e.w, -1.2, 1.2);
                [q[0], q[1] - 0.45 * f.amount * step(0.4, 1.0, t) * u]
            }
        }
    }
}
