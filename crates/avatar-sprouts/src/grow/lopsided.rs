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

use super::plant::TRUNK;
use super::{genes, hump, step, Grow};
use crate::body::{measure, Body, Kind, Weld};
use crate::creature::Creature;
use crate::face::Face;
use crate::geometry::Pt;
use crate::maths::{clamp, cos, lerp, max, min, sin, unit, TAU, V};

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

/// The greatest amount of a form, as a share of the body's half-width,
/// before [`share`].
const MOST: f64 = 0.36;

/// How much of [`MOST`] the form `form` gets on the body `b`, so that each
/// form is about as plain to see on every body as the others. `half` is the
/// body's half-width where a bulge swells it.
fn share(form: Form, b: &Body, half: f64) -> f64 {
    let slim = b.h / (2.0 * b.w);
    match form {
        // A tall body has to lean further before it looks bent.
        Form::Lean => clamp(1.25 * slim, 1.35, 1.75),
        // A swelling has to stand out from the curve the body has anyway. It
        // is in proportion to the part that swells, and no longer than it is
        // high: on a low body it would be a snout.
        Form::Bulge => 2.1 * (0.4 + 0.6 * half / b.w) * min(slim, 1.35),
        // A lumpy edge hides a small rise, and a narrow or a round top does
        // not show it soon.
        Form::Rise => match b.kind {
            Kind::Berry | Kind::Bush => 1.6,
            Kind::Column => 1.75,
            Kind::Seed | Kind::Taproot => 1.5,
            _ => 1.2,
        },
    }
}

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
                        lerp(0.24, max(0.32, eye - 0.16), min(1.0, 2.0 * u))
                    }
                }
                Form::Rise => lerp(0.46, 0.6, u),
            };
            Bend {
                form,
                side: if gr.byte(side) >= 128 { 1.0 } else { -1.0 },
                amount: amount * share(form, b, half(place)),
                at: place,
            }
        };
        // A body that comes to a point has no shoulders to raise.
        let pointed = matches!(b.kind, Kind::Bulb | Kind::Cone | Kind::Gourd | Kind::Pod);
        let forms = if pointed { 2 } else { 3 };
        let main = usize::from(gr.byte(o + 1)) * forms / 256;
        let mut bends = vec![bend(FORMS[main], o + 2, o + 4, most)];
        // Two in five also have a second, weaker form of another kind.
        if gr.byte(o + 5) < 102 {
            let second = (main + 1 + usize::from(gr.byte(o + 6)) * (forms - 1) / 256) % forms;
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
                // other side in by a third of it; the middle, where the face
                // is, moves halfway between the two.
                let u = x / self.w;
                let far = if u > 0.0 { 1.0 } else { -1.0 } * step(0.3, 0.8, u.abs());
                let share = 0.67 + 0.33 * far;
                [p[0] + f.side * f.amount * hump(t, f.at, 0.47) * share, p[1]]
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

/// Moves the face sideways until both eyes lie on the bent body `b`. The
/// edge slants across the height of an eye, so the middle of the body at
/// the eyes' own height is not always where they fit; where no place is wide
/// enough, they move a little closer together or get a little smaller.
fn settle_eyes(f: &mut Face, b: &Body) {
    for _ in 0..12 {
        // How far the eyes reach over the left and the right edge.
        let mut over = [f64::NEG_INFINITY; 2];
        for e in &f.eyes {
            for k in 0..12 {
                let a = TAU * f64::from(k) / 12.0;
                let x = e.x + 1.05 * f.rx * e.k * cos(a);
                let y = e.y + 1.05 * f.ry * e.k * sin(a);
                let [left, right] = edges(&b.poly, y);
                over[0] = max(over[0], left + 1.0 - x);
                over[1] = max(over[1], x + 1.0 - right);
            }
        }
        if max(over[0], over[1]) <= 0.0 {
            return;
        }
        let short = (over[0] + over[1]) / 2.0;
        let move_by = (over[0] - over[1]) / 2.0;
        let closer = if short > 0.0 && f.ex > 0.0 {
            max(1.0 - (short + 0.2) / f.ex, min(1.0, 1.06 * f.rx / f.ex))
        } else {
            1.0
        };
        f.ex *= closer;
        // Eyes that already stand close get smaller instead.
        if short > 0.0 && closer > 1.0 - 0.5 * short / max(f.ex, 1.0) {
            f.rx *= 0.97;
            f.ry *= 0.97;
            f.r *= 0.97;
        }
        let dx = f.dx;
        for e in f.eyes.iter_mut() {
            e.x = dx + move_by + (e.x - dx) * closer;
        }
        f.dx += move_by;
    }
}

/// The left and the right edge of the outline `poly` at the height `y`.
fn edges(poly: &[V], y: f64) -> V {
    let mut out = [f64::INFINITY, f64::NEG_INFINITY];
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a[1] > y) != (b[1] > y) {
            let x = a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]);
            out = [min(out[0], x), max(out[1], x)];
        }
    }
    out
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
    settle_eyes(&mut c.f, b);
    for w in b.welds.iter_mut() {
        match w {
            Weld::Disc(d) => {
                // The lumps on the side it bends to are larger too.
                let main = &l.bends[0];
                let k = 0.55 * main.amount / l.w * main.side * clamp(d[0] / l.w, -1.0, 1.0);
                let q = l.map([d[0], d[1]]);
                *d = [q[0], q[1], d[2] * (1.0 + k)];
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
        // Round and ringed with lobes, a rosette hides what its body does:
        // its lobes grow longer on the side it bends to, and shorter on the
        // other.
        let main = &l.bends[0];
        for (p, own) in lobes.at.iter_mut().zip(lobes.own.iter_mut()) {
            let k = 0.75 * main.amount / l.w * main.side * p[0] / l.w;
            own.len *= 1.0 + k;
            own.wide *= 1.0 + 0.4 * k;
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
            // It bends to the new direction on its way up, as it does to
            // its own lean, and does not tip at its foot.
            let more = l.turn(root, s.dir)[0] - s.dir[0];
            if let Some(own) = s.own.as_mut() {
                for stem in own.stems.iter_mut().filter_map(|s| s.first_mut()) {
                    stem.bend[0] = clamp(stem.bend[0] + more, -1.2 * TRUNK, 1.2 * TRUNK);
                }
            }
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
