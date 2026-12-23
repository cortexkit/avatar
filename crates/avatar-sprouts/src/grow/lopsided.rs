//! Lopsided sprouts. A plant grows towards the light, so a sprout may lean
//! to one side, swell on one side or stand higher on one side, and some do
//! a second, weaker one of these as well. How strongly, from not at all to
//! plainly, one number in the genome says ([`strength`]), so that small
//! differences between left and right are common and a crooked sprout is
//! rare.
//!
//! A sprout is built even first, every part of it in place. Its form is
//! then one smooth bend of the whole plane, which the outline, what is
//! welded to it, its marks and its coat all go through, and which moves the
//! place each shoot and each root grows from. So whatever starts on the
//! skin still starts on it. The bend never moves single knots. The face is
//! not bent: its features move sideways as whole pieces, to halfway between
//! the two edges of the body at their height, so the eyes stay level. The
//! foot of the body and the feet stay where they are, so the sprout still
//! stands firmly.

use avatar_svg::wild::lopsided::strength;

use super::{genes, hump, step, Grow};
use crate::body::{measure, Body, Kind, Weld};
use crate::creature::Creature;
use crate::geometry::Pt;
use crate::maths::{lerp, max, min, unit, V};

/// The three ways a sprout is lopsided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    /// The body leans to one side, more the higher up.
    Lean,
    /// One side swells, most at one height.
    Bulge,
    /// One shoulder stands higher than the other.
    Rise,
}

const FORMS: [Form; 3] = [Form::Lean, Form::Bulge, Form::Rise];

/// The most a form dares, as a share of the body's half-width.
const MOST: f64 = 0.36;

/// One form of a lopsided sprout.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bend {
    pub(crate) form: Form,
    /// The side it goes to: -1 left, 1 right.
    side: f64,
    /// How far, in the body's units.
    amount: f64,
    /// Where on the body, as a height from its bottom (0) to its top (1):
    /// the middle of a bulge, or where a rise begins.
    at: f64,
}

/// How a lopsided sprout is bent.
#[derive(Clone, Debug)]
pub(crate) struct Lopsided {
    pub(crate) bends: Vec<Bend>,
    /// The bottom, the height and the half-width of the even body, and its
    /// half-width at the shoulders.
    bottom: f64,
    h: f64,
    w: f64,
    shoulder: f64,
}

impl Lopsided {
    /// The forms of the even body `b` whose eyes are at `eye`, or `None` for
    /// a sprout that is its own mirror image.
    pub(crate) fn read(gr: &Grow, b: &Body, eye: f64) -> Option<Self> {
        let o = genes::LOPSIDED;
        let most = strength(gr.byte(o), gr.byte(o + 3)) * MOST * b.w;
        if most == 0.0 {
            return None;
        }
        let eye = (b.bottom - eye) / b.h;
        let half = |t: f64| b.hw(b.bottom - t * b.h);
        let bend = |form: Form, side: usize, at: usize, amount: f64| {
            let u = gr.unit(at);
            let place = match form {
                Form::Lean => 0.0,
                // A bulge swells the belly or the brow, never the eyes' own
                // height, where the face moving over would crowd the far
                // eye. A taproot has no belly so low down.
                Form::Bulge => {
                    if u >= 0.5 && eye < 0.56 && !matches!(b.kind, Kind::Bulb | Kind::Gourd) {
                        eye + lerp(0.22, 0.32, 2.0 * u - 1.0)
                    } else if b.kind == Kind::Taproot {
                        lerp(0.4, 0.5, min(1.0, 2.0 * u))
                    } else {
                        lerp(0.18, max(0.24, eye - 0.2), min(1.0, 2.0 * u))
                    }
                }
                Form::Rise => lerp(0.46, 0.6, u),
            };
            Bend {
                form,
                side: if gr.byte(side) >= 128 { 1.0 } else { -1.0 },
                // A swelling is in proportion to the part that swells.
                amount: if form == Form::Bulge {
                    amount * (0.3 + 0.7 * half(place) / b.w)
                } else {
                    amount
                },
                at: place,
            }
        };
        let main = usize::from(gr.byte(o + 1)) * 3 / 256;
        let mut bends = vec![bend(FORMS[main], o + 2, o + 4, most)];
        // Two in five also have a second, weaker form of another kind.
        if gr.byte(o + 5) < 102 {
            let second = (main + 1 + usize::from(gr.byte(o + 6)) * 2 / 256) % 3;
            bends.push(bend(
                FORMS[second],
                o + 7,
                o + 9,
                most * gr.lin(o + 8, 0.2, 0.6),
            ));
        }
        Some(Self {
            bends,
            bottom: b.bottom,
            h: b.h,
            w: b.w,
            shoulder: max(half(0.8), 0.4 * b.w),
        })
    }

    /// Where the bend takes a point of the even sprout.
    pub(crate) fn map(&self, p: V) -> V {
        self.bends.iter().fold(p, |q, f| self.bend(f, q))
    }

    fn bend(&self, f: &Bend, p: V) -> V {
        let t = (self.bottom - p[1]) / self.h;
        let x = f.side * p[0];
        match f.form {
            Form::Lean => {
                // Nothing at the ground and all of it at the top, more and
                // more the higher up, and on at the same slope above the
                // top: a stem that bends to the light, not one that tips.
                let r = if t <= 0.0 {
                    0.0
                } else if t <= 1.0 {
                    t * t
                } else {
                    1.0 + 2.0 * (t - 1.0)
                };
                [p[0] + f.side * f.amount * r, p[1]]
            }
            Form::Bulge => {
                // The swelling side moves out by the whole amount and the
                // other side not at all; the middle, where the face is,
                // moves half as far.
                let u = x / self.w;
                let far = if u > 0.0 { 1.0 } else { -1.0 } * step(0.3, 0.8, u.abs());
                let share = 0.5 + 0.5 * far;
                [p[0] + f.side * f.amount * hump(t, f.at, 0.32) * share, p[1]]
            }
            Form::Rise => {
                // One shoulder stands higher and a little wider. The top is
                // highest over the middle of that side and falls again to
                // its edge: a top raised all the way to its edge would
                // stick up there in a point.
                let up = step(f.at, f.at + 0.4, t) * hump(x / self.shoulder, 0.5, 0.95);
                [
                    p[0] + f.side * 0.3 * f.amount * up,
                    p[1] - 1.1 * f.amount * up,
                ]
            }
        }
    }

    /// The direction `d` at `p` after the bend.
    fn turn(&self, p: V, d: V) -> V {
        let a = self.map(p);
        let b = self.map([p[0] + 4.0 * d[0], p[1] + 4.0 * d[1]]);
        unit(b[0] - a[0], b[1] - a[1])
    }

    /// How far a feature of the face at height `y` moves sideways: to
    /// halfway between the two edges of the body there.
    fn shift(&self, b: &Body, y: f64) -> f64 {
        let w = b.hw(y);
        (self.map([w, y])[0] + self.map([-w, y])[0]) / 2.0
    }
}

/// Bends a whole sprout that was built even.
pub(crate) fn bend(c: &mut Creature, l: &Lopsided) {
    c.f.shift_by(l.shift(&c.b, c.f.ey), l.shift(&c.b, c.f.my));
    let b = &mut c.b;
    for p in b.ctrl.iter_mut() {
        let q = l.map(p.v());
        *p = Pt {
            x: q[0],
            y: q[1],
            t: p.t,
        };
    }
    let m = measure(&b.ctrl, b.per);
    b.poly = m.poly;
    b.d = m.d;
    b.bx = m.bx;
    for w in b.welds.iter_mut() {
        match w {
            Weld::Disc(d) => {
                let q = l.map([d[0], d[1]]);
                *d = [q[0], q[1], d[2]];
            }
            Weld::Axis(axis) => {
                for p in axis.iter_mut() {
                    let q = l.map([p[0], p[1]]);
                    *p = [q[0], q[1], p[2]];
                }
            }
        }
    }
    if let Some(lobes) = c.lobes.as_mut() {
        for p in lobes.at.iter_mut() {
            *p = l.map(*p);
        }
        for q in lobes.quads.iter_mut().flatten() {
            *q = l.map(*q);
        }
    }
    for s in c.s.iter_mut() {
        let root = s.root;
        let left = s.root_l.unwrap_or([-root[0], root[1]]);
        s.root = l.map(root);
        if s.pair {
            // One direction serves both sides, so it stays as it is.
            s.root_l = Some(l.map(left));
        } else {
            // Only part of the way: a trunk that tips further than the neck
            // it grows from leaves one edge of the neck sticking out.
            let turned = l.turn(root, s.dir);
            s.dir = unit(
                s.dir[0] + 0.4 * (turned[0] - s.dir[0]),
                s.dir[1] + 0.4 * (turned[1] - s.dir[1]),
            );
        }
    }
    for leg in c.rt.legs.iter_mut() {
        let hip = leg.hip;
        leg.hip = l.map(hip);
        leg.hip_l = Some(l.map([-hip[0], hip[1]]));
    }
    c.k.bend(|p| l.map(p), |p, d| l.turn(p, d));
    for item in c.skin.items.iter_mut() {
        item.map(&|p| l.map(p));
    }
}
