//! Lopsided creatures. A body may lean to one side, swell on one side, or
//! rise higher on one side of the head, and some have a second, weaker one
//! of these as well. One number in the genome says how strongly, from not at
//! all to plainly (`avatar_svg::wild::lopsided`).
//!
//! The creature is built symmetric first, every part in place. Its form is
//! then one smooth bend of the whole plane, so whatever starts on the skin
//! still starts on it: nothing floats, tears or leaves a gap. The outline,
//! what is painted on it and what lies on it are bent point by point. A limb
//! that grows out of the body moves and turns as a whole with the place it
//! grows from, so a round ball stays round. The face is not bent: each
//! feature moves sideways as a whole to the middle of the head at its
//! height, so the eyes stay level and the face sits halfway between the two
//! edges where it is drawn. The ground stays where it is, so
//! the creature still stands firmly.

use avatar_svg::wild::lopsided::strength;
use avatar_svg::{Primitive, Segment, Shape};

use super::genes::LOPSIDED;
use super::Grow;
use crate::coat::Seg;
use crate::creature::Built;
use crate::face::{out_k, FaceEye};
use crate::geom::{clamp, lerp, max, min, poly_sdf, smooth01, span_through, P};
use crate::parts::{map_part, Eye, Part};

/// The three ways a body is lopsided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormKind {
    /// The body leans to one side, more the higher up.
    Lean,
    /// One side swells, most at one height.
    Bulge,
    /// One side of the top of the head rises higher than the other.
    Rise,
}

const KINDS: [FormKind; 3] = [FormKind::Lean, FormKind::Bulge, FormKind::Rise];

/// The most a form dares on a smooth, broad body, as a share of the body's
/// half-width: how far the top of the head moves over in a lean, or how much
/// further one side reaches than the other in a bulge, about. A body that
/// hides its form goes further ([`super::hiding`]).
const MOST: f64 = 0.18;

/// One form of a lopsided body.
#[derive(Clone, Copy, Debug)]
pub struct Form {
    pub kind: FormKind,
    /// The side it goes to: -1 left, 1 right.
    pub side: f64,
    /// How far, as a share of the body's half-width.
    pub amount: f64,
    /// A bulge's height as a share of the body's, or how low a rise begins.
    pub at: f64,
}

/// How a lopsided creature is bent.
#[derive(Clone, Debug)]
pub struct Lopsided {
    pub forms: Vec<Form>,
}

/// The body a bend is measured on: the line it stands on, its height, its
/// greatest half-width, the half-widths of the head and of its crown, and
/// its axis, in model or in frame units.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub axis: f64,
    pub ground: f64,
    pub h: f64,
    pub w: f64,
    pub head: f64,
    pub crown: f64,
}

/// How a bend moves one part of the creature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    /// Point by point, as it bends the skin.
    Bent,
    /// As a whole: its root goes from `from` to `to`, and the part turns
    /// about it by the angle whose cosine and sine are `turn`, clockwise on
    /// the page.
    Carried { from: P, to: P, turn: [f64; 2] },
    /// An eye stalk's: what stands on the height `foot` moves by `foot_by`,
    /// what stands `reach` above it by `eye_by`, and what is between them
    /// by a smooth share of each.
    Stalk {
        foot: f64,
        reach: f64,
        foot_by: [f64; 2],
        eye_by: [f64; 2],
    },
}

impl Move {
    /// Where the bend `l`, measured on `f`, takes the point `p` of the part.
    pub fn at(&self, l: &Lopsided, f: &Frame, p: P) -> P {
        match *self {
            Move::Bent => l.warp(f, p),
            Move::Carried {
                from: o,
                to,
                turn: [c, s],
            } => {
                let (x, y) = (p[0] - o[0], p[1] - o[1]);
                [to[0] + x * c - y * s, to[1] + x * s + y * c]
            }
            Move::Stalk {
                foot,
                reach,
                foot_by,
                eye_by,
            } => {
                let k = smooth01((foot - p[1]) / reach);
                [
                    p[0] + lerp(foot_by[0], eye_by[0], k),
                    p[1] + lerp(foot_by[1], eye_by[1], k),
                ]
            }
        }
    }
}

/// 0 below `a`, 1 above `b`, smooth between.
fn step(a: f64, b: f64, x: f64) -> f64 {
    smooth01((x - a) / (b - a))
}

/// A smooth hill of height 1 at `at`, 0 from `wide` away on.
fn hill(x: f64, at: f64, wide: f64) -> f64 {
    let t = clamp((x - at).abs() / wide, 0.0, 1.0);
    1.0 - smooth01(t)
}

impl Lopsided {
    /// The form of the creature `g` grows, or `None` for one that is its own
    /// mirror image. `eyes` is the height of its eye line and `foot` that of
    /// the underside of its body, as shares of the body's height above the
    /// ground. `domed` says that the top of its head is round. A head with a
    /// hollow between two ears of its own never rises on one side: its top
    /// would run slanted from ear to ear, as if it were cut off.
    pub fn read(g: &Grow, eyes: f64, foot: f64, domed: bool) -> Option<Self> {
        let o = LOPSIDED;
        let most = strength(g.r.u8(o), g.r.u8(o + 1)) * MOST;
        if most == 0.0 {
            return None;
        }
        let side = |at: usize| if g.r.u8(at) >= 128 { 1.0 } else { -1.0 };
        // A bulge swells the body below the face, or its top above it, never
        // the eyes' own height, where a face moving over crowds the far eye.
        let height = |kind: FormKind, x: f64| match kind {
            FormKind::Lean => 0.0,
            FormKind::Bulge => {
                let from = foot + 0.14;
                let (low, high) = (max(eyes - 0.24, from), eyes + 0.26);
                if high < 0.95 && x > 0.7 {
                    lerp(high, 0.95, (x - 0.7) / 0.3)
                } else {
                    lerp(from, low, x / 0.7)
                }
            }
            FormKind::Rise => clamp(eyes + lerp(-0.04, 0.06, x), 0.42, 0.64),
        };
        let kinds = if domed { &KINDS[..] } else { &KINDS[..2] };
        let main = kinds[usize::from(g.r.u8(o + 2)) * kinds.len() / 256];
        let at = height(main, g.r.unit(o + 4));
        let mut forms = vec![Form {
            kind: main,
            side: side(o + 3),
            amount: most * g.hiding.push(main, at),
            at,
        }];
        // Two in five also have a second, weaker form of another kind.
        if g.r.u8(o + 5) < 102 {
            let others: Vec<FormKind> = kinds.iter().copied().filter(|&k| k != main).collect();
            let kind = others[usize::from(g.r.u8(o + 6)) * others.len() / 256];
            let at = height(kind, g.r.unit(o + 9));
            forms.push(Form {
                kind,
                side: side(o + 7),
                amount: most * lerp(0.2, 0.6, g.r.unit(o + 8)) * g.hiding.push(kind, at),
                at,
            });
        }
        Some(Self { forms })
    }

    /// Where the bend takes a point.
    pub fn warp(&self, f: &Frame, p: P) -> P {
        self.forms.iter().fold(p, |q, form| bend(form, f, q))
    }

    /// How far the middle of the body moves sideways at height `y`: the
    /// whole face at that height moves this far.
    pub fn shift(&self, f: &Frame, y: f64) -> f64 {
        self.warp(f, [f.axis, y])[0] - f.axis
    }

    /// A part of the creature where the bend leaves it.
    pub fn part(&self, f: &Frame, part: &Part, way: f64) -> Part {
        let to = self.part_move(f, part);
        let mut out = map_part(part, &|p| to.at(self, f, p), 1.0);
        out.way = Some(way);
        out
    }

    /// How the bend moves the part `part`.
    pub fn part_move(&self, f: &Frame, part: &Part) -> Move {
        if let Some(eye) = part.eye {
            self.stalk(f, part, eye)
        } else if part.over || part.side == 0.0 || part.name.contains("leg") {
            // What lies on the skin or along the crown, and a leg between
            // the body and the ground, bends point by point.
            Move::Bent
        } else {
            self.carried(f, part)
        }
    }

    /// A part moved and turned as a whole with the place it grows from.
    fn carried(&self, f: &Frame, part: &Part) -> Move {
        let o = part.root;
        let to = self.warp(f, o);
        // The turn of the bend at the root, from where a point just above
        // the root goes. A foot does not turn: it stands flat on the ground.
        let e = 0.02 * f.h;
        let up = if part.kind == "foot" {
            [to[0], to[1] - e]
        } else {
            self.warp(f, [o[0], o[1] - e])
        };
        let (dx, dy) = (up[0] - to[0], to[1] - up[1]);
        let l = max((dx * dx + dy * dy).sqrt(), 1e-9);
        Move::Carried {
            from: o,
            to,
            turn: [dy / l, dx / l],
        }
    }

    /// An eye stalk: its foot goes with the skin, and its eye sideways, so
    /// that the two eyes stay level however the head is bent. Where one side
    /// of the head rises, both eyes rise by as much, or the head would cover
    /// one of them.
    fn stalk(&self, f: &Frame, part: &Part, eye: Eye) -> Move {
        let o = part.root;
        let to = self.warp(f, o);
        let over = self.shift(f, o[1]);
        let twin = [2.0 * f.axis - o[0], o[1]];
        let up = min(min(to[1] - o[1], self.warp(f, twin)[1] - o[1]), 0.0);
        let reach = max(o[1] - eye.y, 1e-9);
        Move::Stalk {
            foot: o[1],
            reach,
            foot_by: [to[0] - o[0], to[1] - o[1]],
            eye_by: [over, up],
        }
    }

    /// Bends what is already in the frame: the outline, the head and what is
    /// painted on the skin, and moves the face over. The parts are bent
    /// before they are brought into the frame.
    pub fn apply(&self, f: &Frame, c: &mut Built) {
        let to = |p: P| self.warp(f, p);
        c.body_start = to(c.body_start);
        for seg in c.body_segs.iter_mut() {
            *seg = match *seg {
                Seg::L(p) => Seg::L(to(p)),
                Seg::C(a, b, p) => Seg::C(to(a), to(b), to(p)),
            };
        }
        for p in c.head.iter_mut() {
            *p = to(*p);
        }
        let skin: Vec<P> = c.body_segs.iter().map(Seg::end).collect();
        let s = &mut c.surface;
        for prim in s
            .flat
            .iter_mut()
            .chain(&mut s.pattern)
            .chain(&mut s.belly)
            .chain(&mut s.creases)
        {
            self.paint(f, prim);
        }
        s.fade[0] += (self.shift(f, s.fade[1] as f64 / 100.0) * 100.0).round() as i64;
        let face = &mut c.face;
        // Halfway between the two edges of the head at a height, over a few
        // rows so that one spike does not pull the face aside.
        let head = &c.head;
        let size = face.p.r;
        let middle = |y: f64| {
            let over = self.shift(f, y);
            let (mut sum, mut n) = (0.0, 0.0);
            for i in -2..=2 {
                let row = y + 0.4 * f64::from(i) * size;
                if let Some(s) = span_through(head, row, f.axis + over) {
                    sum += (s[0] + s[1]) / 2.0 - f.axis;
                    n += 1.0;
                }
            }
            if n == 0.0 {
                over
            } else {
                sum / n
            }
        };
        let eyes = middle(face.p.eye_y);
        let mouth = middle(face.p.mouth_y);
        for e in face.eyes.iter_mut().filter(|e| e.part.is_none()) {
            // An extra eye higher on the head moves over with the head
            // there. The two eyes of a row share a height, so they stay
            // level and as far apart.
            e.x += if e.main { eyes } else { middle(e.y) };
        }
        face.p.fx += eyes;
        face.mouth_over = mouth - eyes;
        // The brows lie about an eye's height above the eyes' middle.
        let size = if face.p.big > 0.0 {
            face.p.big
        } else {
            face.p.r
        };
        face.brow_over = middle(face.p.eye_y - 1.5 * size) - eyes;
        for p in face.sparse.iter_mut() {
            *p = to(*p);
        }
        // Where the bend has made the head narrower than the pair is wide,
        // both its eyes shrink a little, and a small extra eye by as much as
        // it needs to stay on the head.
        let out = 1.06 * out_k(face.style);
        let fits = |e: &FaceEye| {
            let room = min(face.inside(e.x, e.y), -poly_sdf(&skin, e.x, e.y));
            room / (e.r * out)
        };
        let main = |e: &&FaceEye| e.part.is_none() && e.main;
        let pair = face.eyes.iter().filter(main).map(fits).fold(1.0, min);
        let shrink: Vec<f64> = face
            .eyes
            .iter()
            .map(|e| {
                if e.main {
                    max(pair, 0.78)
                } else {
                    clamp(fits(e), 0.5, 1.0)
                }
            })
            .collect();
        for (e, k) in face.eyes.iter_mut().zip(shrink) {
            if e.part.is_none() {
                e.r *= k;
            }
        }
    }

    /// Bends one painted shape: a path point by point, a disc by its centre.
    fn paint(&self, f: &Frame, prim: &mut Primitive) {
        let to = |x: &mut i64, y: &mut i64| {
            let p = self.warp(f, [*x as f64 / 100.0, *y as f64 / 100.0]);
            *x = (p[0] * 100.0).round() as i64;
            *y = (p[1] * 100.0).round() as i64;
        };
        let bend = |segments: &mut Vec<Segment>| {
            for s in segments {
                match s {
                    Segment::MoveTo { x, y } | Segment::LineTo { x, y } => to(x, y),
                    Segment::CubicTo {
                        cp1x,
                        cp1y,
                        cp2x,
                        cp2y,
                        x,
                        y,
                    } => {
                        to(cp1x, cp1y);
                        to(cp2x, cp2y);
                        to(x, y);
                    }
                }
            }
        };
        match &mut prim.shape {
            Shape::Circle { cx, cy, .. } | Shape::Ellipse { cx, cy, .. } => to(cx, cy),
            Shape::Path { segments, .. } => bend(segments),
            Shape::CompoundPath { subpaths, .. } => {
                for s in subpaths {
                    bend(&mut s.segments);
                }
            }
            // The rectangle a body-wide shade is painted on already reaches
            // past the body on every side.
            Shape::Rect { x, w, .. } => {
                let far = self.forms.iter().fold(MOST, |m, form| max(m, form.amount));
                let more = (far * f.w * 100.0) as i64;
                *x -= more;
                *w += 2 * more;
            }
        }
    }
}

fn bend(form: &Form, f: &Frame, p: P) -> P {
    // The height above the ground as a share of the body's, and how far out
    // to the form's own side.
    let t = (f.ground - p[1]) / f.h;
    let u = form.side * (p[0] - f.axis) / f.w;
    let far = form.side * form.amount * f.w;
    match form.kind {
        FormKind::Lean => {
            // Nothing at the ground, all of it at the brow, and on at the
            // same slope over the crown and what stands on it. The curve
            // matters: a body slanted evenly from foot to crown reads as one
            // that is falling over.
            let v = max(t, 0.0) / 0.8;
            let r = if v <= 1.0 {
                v * v.sqrt()
            } else {
                1.0 + 1.5 * (v - 1.0)
            };
            [p[0] + far * r, p[1]]
        }
        FormKind::Bulge => {
            // The swelling side moves out, the other side hardly, and the
            // middle, where the face is, by half the amount. A swelling is
            // spread over so much of the side that it needs to be larger
            // than the amount to be seen as clearly as a lean of that much.
            let out = step(0.15, 0.7, u.abs()) * (if u > 0.0 { 1.1 } else { -0.4 });
            [p[0] + far * hill(t, form.at, 0.45) * (0.5 + out), p[1]]
        }
        FormKind::Rise => {
            // Above the eyes one side of the head, with what stands on it,
            // rises higher and a little wider. It rises most near its middle and
            // less toward its edge: a square head raised by its corner gets
            // a point there that reads as a single ear. The far side sinks a
            // little, but only well above the eyes, which need their room.
            let u = form.side * (p[0] - f.axis) / f.crown;
            let most = form.amount * min(f.w, 1.6 * f.crown);
            let rise = step(form.at, form.at + 0.34, t) * hill(u, 0.4, 1.12);
            let sink = step(form.at + 0.14, form.at + 0.44, t) * hill(u, -0.8, 0.9);
            // A pointed or narrow crown that only rises gets taller and looks
            // as even as before, so it tips over to that side.
            let tip = 1.0 - smooth01((f.crown / f.head - 0.5) / 0.15);
            let over = 0.7 * form.amount * f.head * step(form.at, form.at + 0.34, t);
            [
                p[0] + form.side * lerp(0.6 * most * rise, over, tip),
                p[1] - most * (1.2 * rise - 0.4 * sink),
            ]
        }
    }
}
