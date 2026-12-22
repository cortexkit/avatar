//! Grown outlines: the hulls of version 4.
//!
//! A hull starts as the outline its kind draws in version 3, and is then
//! reshaped the way a turned or pressed part is: wider or narrower at the
//! bottom, at the top and in the middle (the broad genes, which change it
//! enough to tell apart at icon size), stepped in and out at knots down its
//! side, raised or sunk along its top and its underside. Each knot carries
//! two genes: how far it moves the outline, and how round or sharp the
//! corner it makes is, so a robot is made of straight runs, bevels and
//! rounded steps rather than soft lumps. Neighbouring knots are smoothed (each
//! keeps half its own move and takes a quarter of each neighbour's) so that
//! no gene can make a saw edge. Every outline is mirror-symmetric, except a
//! lopsided head ([`Lopsided`]).
//!
//! The middle of every gene's range draws the kind's version 3 outline; the
//! extremes are the new shapes.

use crate::geom::{box_of, cp, poly_sample, Cp};
use crate::grow::genes::Genes;
use crate::hull::{hull_pts, tee_jaw, Hull};
use crate::kit::{clamp, hyp, max, min, P2};

/// How far a hull in one place on the robot may be grown from its kind's
/// outline. Widths are shares of the half-width, heights of the height.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reach {
    /// The reach of each broad gene: lower, upper and middle width, and
    /// height over width.
    pub(crate) broad: f64,
    /// How many knots run down each side.
    pub(crate) knots: usize,
    /// How far a side knot may move the outline, before smoothing.
    pub(crate) knot: f64,
    /// How far the middle of the top may sink and rise.
    pub(crate) top: [f64; 2],
    /// How far the middle of the underside may rise and sink.
    pub(crate) under: [f64; 2],
}

/// The head: the largest outline, so the boldest.
pub(crate) const HEAD: Reach = Reach {
    broad: 0.14,
    knots: 6,
    knot: 0.17,
    top: [0.03, 0.13],
    under: [0.03, 0.06],
};

/// A chassis, which carries the head and the arms.
pub(crate) const CHASSIS: Reach = Reach {
    broad: 0.14,
    knots: 5,
    knot: 0.15,
    top: [0.03, 0.08],
    under: [0.03, 0.07],
};

/// The lower segment of a stack.
pub(crate) const PELVIS: Reach = Reach {
    broad: 0.12,
    knots: 3,
    knot: 0.12,
    top: [0.03, 0.07],
    under: [0.02, 0.06],
};

/// One knot: how far it moves the outline (-1 to 1 of its reach) and how
/// round its corner is (0 sharp, 1 as round as its neighbours allow).
#[derive(Clone, Copy, Debug)]
struct Knot {
    shift: f64,
    round: f64,
}

/// The profile of a top or an underside, from the middle out: level at
/// its height `rise` (-1 to 1 of its reach) out to `flat`, then falling to
/// the kind's own line at `edge` (both shares of the half-width), with the
/// corner at each end of the fall as round as `round` says (0 sharp, 1
/// smooth). It never rises again on its way out, so a top is flat, domed,
/// stepped or ridged, never wavy.
#[derive(Clone, Copy, Debug)]
struct Crown {
    rise: f64,
    flat: f64,
    edge: f64,
    round: [f64; 2],
}

impl Crown {
    /// Reads five genes from byte `i` on: the rise, the level part, where
    /// the fall ends, and the two corners.
    fn read(g: Genes, i: usize) -> Self {
        let flat = max(0.0, g.lin(i + 1, -0.2, 0.62));
        Self {
            rise: g.centred(i),
            flat,
            edge: flat + (1.04 - flat) * g.lin(i + 2, 0.3, 1.0),
            round: [g.unit(i + 3), g.unit(i + 4)],
        }
    }

    /// The same profile with each corner at least as round as `least`
    /// says, the rest of its gene's range kept above it.
    fn softened(self, least: [f64; 2]) -> Self {
        Self {
            round: [
                least[0] + (1.0 - least[0]) * self.round[0],
                least[1] + (1.0 - least[1]) * self.round[1],
            ],
            ..self
        }
    }

    /// The profile's height at `u` (a share of the half-width out from the
    /// middle), when the rise reaches `reach` down and up.
    fn at(&self, u: f64, reach: [f64; 2], inward_ok: bool) -> f64 {
        let mut h = if self.rise < 0.0 {
            self.rise * reach[0]
        } else {
            self.rise * reach[1]
        };
        if !inward_ok {
            h = max(h, 0.0);
        }
        let u = u.abs();
        if u <= self.flat {
            return h;
        }
        if u >= self.edge {
            return 0.0;
        }
        // A cubic from the level part down to the kind's line, its slope at
        // each end that of a straight fall made gentler by that corner's
        // roundness: a straight bevel when both are sharp, a dome or a
        // smooth shoulder when they are round. It falls all the way.
        let s = (u - self.flat) / (self.edge - self.flat);
        let m0 = -(1.0 - self.round[0]);
        let m1 = -(1.0 - self.round[1]);
        let s2 = s * s;
        let s3 = s2 * s;
        h * ((2.0 * s3 - 3.0 * s2 + 1.0) + (s3 - 2.0 * s2 + s) * m0 + (s3 - s2) * m1)
    }
}

/// The outline genes of one hull. In its region, byte 0 is the lower
/// width, 1 the upper width, 2 the middle (a waist or a belly), 3 height
/// over width and 4 how round the kind's own corners are; then a pair for
/// each side knot from the bottom up (its move, its corner), five genes for
/// the top's profile and five for the underside's ([`Crown`]).
#[derive(Clone, Debug)]
pub(crate) struct Outline {
    lower: f64,
    upper: f64,
    middle: f64,
    tall: f64,
    soft: f64,
    side: Vec<Knot>,
    top: Crown,
    under: Crown,
}

impl Outline {
    pub(crate) fn read(g: Genes, reach: &Reach) -> Self {
        let n = reach.knots;
        let side = (0..n)
            .map(|k| Knot {
                shift: g.centred(5 + 2 * k),
                round: g.unit(6 + 2 * k),
            })
            .collect();
        Self {
            lower: g.centred(0),
            upper: g.centred(1),
            middle: g.centred(2),
            tall: g.centred(3),
            soft: g.centred(4),
            side,
            top: Crown::read(g, 5 + 2 * n),
            under: Crown::read(g, 10 + 2 * n),
        }
    }

    /// How much taller for its width the hull is grown: the hull keeps its
    /// area, so its width is divided by the square root of this and its
    /// height multiplied by it.
    pub(crate) fn tall(&self, reach: &Reach) -> f64 {
        1.0 + self.tall * reach.broad
    }
}

/// A piecewise straight line through knots, each corner rounded by its own
/// amount, and level beyond the first and the last knot.
struct Profile {
    /// Each knot's place, value and the half-width of its rounding.
    knots: Vec<[f64; 3]>,
}

impl Profile {
    /// The straight line, without the rounding.
    fn line(&self, x: f64) -> f64 {
        let k = &self.knots;
        if x <= k[0][0] {
            return k[0][1];
        }
        for w in k.windows(2) {
            if x <= w[1][0] {
                let f = (x - w[0][0]) / (w[1][0] - w[0][0]);
                return w[0][1] + (w[1][1] - w[0][1]) * f;
            }
        }
        k[k.len() - 1][1]
    }

    fn at(&self, x: f64) -> f64 {
        for k in &self.knots {
            let r = k[2];
            if r > 1e-6 && (x - k[0]).abs() < r {
                // A quadratic from one end of the rounding to the other that
                // bends towards the knot: it meets both straight runs without
                // a corner.
                let a = self.line(k[0] - r);
                let b = self.line(k[0] + r);
                let s = (x - (k[0] - r)) / (2.0 * r);
                return (1.0 - s) * (1.0 - s) * a + 2.0 * s * (1.0 - s) * k[1] + s * s * b;
            }
        }
        self.line(x)
    }

    /// A profile through knots at `places` with moves `values` and corner
    /// genes `rounds`, each corner rounded at most `most` of the way to the
    /// nearer neighbour.
    fn new(places: &[f64], values: &[f64], rounds: &[f64], most: f64) -> Self {
        let n = places.len();
        let knots = (0..n)
            .map(|i| {
                let before = if i > 0 {
                    places[i] - places[i - 1]
                } else {
                    f64::INFINITY
                };
                let after = if i + 1 < n {
                    places[i + 1] - places[i]
                } else {
                    f64::INFINITY
                };
                [places[i], values[i], rounds[i] * most * min(before, after)]
            })
            .collect();
        Self { knots }
    }
}

/// Each value keeps half its own move and takes a quarter of each
/// neighbour's; past an end, the neighbour is `edge`.
fn smoothed(v: &[f64], first: f64, last: f64) -> Vec<f64> {
    let n = v.len();
    (0..n)
        .map(|i| {
            let a = if i > 0 { v[i - 1] } else { first };
            let b = if i + 1 < n { v[i + 1] } else { last };
            0.5 * v[i] + 0.25 * a + 0.25 * b
        })
        .collect()
}

/// Smoothstep: 0 at or under 0, 1 at or over 1, with no corner at either.
fn ease(x: f64) -> f64 {
    let x = clamp(x, 0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Points along a closed polyline, so that no piece of it is longer than
/// `step`: a profile can then bend a straight edge anywhere along it.
fn densify(poly: &[P2], step: f64) -> Vec<P2> {
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let p = poly[i];
        let q = poly[(i + 1) % poly.len()];
        let n = max(1.0, (hyp(q[0] - p[0], q[1] - p[1]) / step).ceil()) as usize;
        for k in 0..n {
            let f = k as f64 / n as f64;
            out.push([p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f]);
        }
    }
    out
}

/// How far `p` is from the line through `a` and `b`.
fn off_line(p: P2, a: P2, b: P2) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let l = hyp(dx, dy);
    if l < 1e-9 {
        return hyp(p[0] - a[0], p[1] - a[1]);
    }
    ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / l
}

/// The points of `poly[from..=to]` that are needed to keep within `tol` of
/// it, without `poly[from]`.
fn keep(poly: &[P2], from: usize, to: usize, tol: f64, out: &mut Vec<P2>) {
    let mut far = from;
    let mut most = 0.0;
    for i in from + 1..to {
        let d = off_line(poly[i], poly[from], poly[to]);
        if d > most {
            most = d;
            far = i;
        }
    }
    if most > tol {
        keep(poly, from, far, tol, out);
        keep(poly, far, to, tol, out);
    } else {
        out.push(poly[to]);
    }
}

/// A closed polyline with every point left out that lies within `tol` of
/// the line its neighbours make: straight runs become single pieces.
fn simplified(poly: &[P2], tol: f64) -> Vec<P2> {
    let n = poly.len();
    if n < 4 {
        return poly.to_vec();
    }
    // Split the loop at its first point and the point furthest from it.
    let far = (1..n)
        .max_by(|&a, &b| {
            let da = hyp(poly[a][0] - poly[0][0], poly[a][1] - poly[0][1]);
            let db = hyp(poly[b][0] - poly[0][0], poly[b][1] - poly[0][1]);
            da.total_cmp(&db)
        })
        .unwrap_or(n / 2);
    let mut ring = poly.to_vec();
    ring.push(poly[0]);
    let mut out = vec![poly[0]];
    keep(&ring, 0, far, tol, &mut out);
    keep(&ring, far, n, tol, &mut out);
    out.pop();
    out
}

/// What a lopsided body does, one form after the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    /// The body leans to one side, more the higher up it is.
    Lean,
    /// One side swells, at a height of its own.
    Bulge,
    /// One side's top is higher than the other's.
    Shoulders,
}

/// One form of a lopsided body: which, to which side, how strongly (a share
/// of the half-width) and, for a swelling, at what share of the height.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lop {
    pub(crate) form: Form,
    pub(crate) side: f64,
    pub(crate) amount: f64,
    pub(crate) at: f64,
}

/// A lopsided head: one main form, and sometimes a second, weaker one.
///
/// About one robot in twelve is lopsided. Every other robot's head, and
/// every chassis and pelvis, is exactly its own mirror image. The forms
/// are smooth, never a single knot, and leave the base of the head where it
/// was, so the robot still stands on its gear as it did.
#[derive(Clone, Debug)]
pub(crate) struct Lopsided {
    pub(crate) forms: Vec<Lop>,
}

/// The greatest lean, swelling or rise a lopsided head is given: about what
/// a cartoonist would dare, as a share of its half-width. Its gene gives 60%
/// to 100% of it, so that a lopsided head is always plainly lopsided.
const LOP_MOST: f64 = 0.17;
/// The gate: a gate byte under this makes a lopsided robot, 21 in 256.
const LOP_GATE: u8 = 21;

impl Lopsided {
    /// Reads the lopsided region: byte 0 is the gate, 1 the main form, 2
    /// its side (bit 0) and the second form's side (bit 1), 3 the main
    /// amount, 4 the height of a swelling, 5 whether there is a second
    /// form (128 and over) and which (bit 0), 6 its amount and 7 its height.
    pub(crate) fn read(g: Genes) -> Option<Self> {
        if g.byte(0) >= LOP_GATE {
            return None;
        }
        let forms = [Form::Lean, Form::Bulge, Form::Shoulders];
        let main = usize::from(g.byte(1)) * 3 / 256;
        let side = if g.flag(2, 0) { 1.0 } else { -1.0 };
        let mut list = vec![Lop {
            form: forms[main],
            side,
            amount: LOP_MOST * g.lin(3, 0.6, 1.0),
            at: g.lin(4, 0.42, 0.74),
        }];
        if g.byte(5) >= 128 {
            let second = (main + 1 + usize::from(g.flag(5, 0))) % 3;
            list.push(Lop {
                form: forms[second],
                side: if g.flag(2, 1) { side } else { -side },
                amount: LOP_MOST * g.lin(6, 0.3, 0.5),
                at: g.lin(7, 0.42, 0.74),
            });
        }
        Some(Self { forms: list })
    }

    /// Moves the points of an outline `h` tall and `w` wide to each side,
    /// standing on y = 0.
    fn apply(&self, poly: &mut [P2], h: f64, w: f64) {
        for f in &self.forms {
            let s = f.side;
            for p in poly.iter_mut() {
                let t = clamp(-p[1] / h, 0.0, 1.0);
                let out = s * p[0] / w;
                match f.form {
                    Form::Lean => p[0] += s * f.amount * w * t,
                    Form::Bulge => {
                        if out > 0.0 {
                            let d = (t - f.at) / 0.34;
                            let bell = if d.abs() < 1.0 {
                                (1.0 - d * d) * (1.0 - d * d)
                            } else {
                                0.0
                            };
                            p[0] *= 1.0 + f.amount * 1.3 * bell;
                        }
                    }
                    Form::Shoulders => {
                        if out > 0.0 {
                            p[1] -= f.amount * w * min(out, 1.0) * ease((t - 0.45) / 0.5);
                        }
                    }
                }
            }
        }
    }
}

/// What a grown head must keep room for: the band of heights (shares of
/// the height from the base up) where version 3 lays out its face. Inside
/// it the outline only moves out, and the top and underside do not move in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Guard {
    pub(crate) band: [f64; 2],
}

/// Grows the hull of `kind`, `w` wide to each side and `h` tall, with the
/// shape genes `a` and `b` version 3 reads, from the outline genes `o`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn grow(
    kind: &'static str,
    w: f64,
    h: f64,
    a: f64,
    b: f64,
    o: &Outline,
    reach: &Reach,
    guard: Option<Guard>,
    lop: Option<&Lopsided>,
) -> Hull {
    // How round the kind's own corners are: a corner that cannot be any
    // rounder stays as it is.
    let soft = 1.0 + 0.3 * o.soft;
    let pts: Vec<Cp> = hull_pts(kind, w, h, a, b)
        .iter()
        .map(|p| Cp {
            cin: p.cin * soft,
            cout: p.cout.map(|c| c * soft),
            ..*p
        })
        .collect();
    let mut poly = densify(&poly_sample(&pts, 12), 2.0);
    let bx = box_of(&poly);
    let base = bx[3];
    let h0 = bx[3] - bx[1];
    let w0 = max(bx[2], -bx[0]);

    // A crest on a round hull reads as an onion, and a sharp knot or
    // shoulder on it as a dent: a round kind keeps its corners round. A
    // sharp ridge on any hull reads as a roof, so the middle of every top
    // is a little round.
    let round = matches!(
        kind,
        "ball" | "egg" | "acorn" | "soft" | "capsule" | "dome" | "cup"
    );
    let least = if round { [0.65, 0.6] } else { [0.3, 0.0] };
    let side_least = if round { 0.55 } else { 0.0 };
    let n = reach.knots;
    let places: Vec<f64> = (0..n).map(|k| (k as f64 + 0.5) / n as f64).collect();
    let moves: Vec<f64> = o.side.iter().map(|k| k.shift * reach.knot).collect();
    let rounds: Vec<f64> = o
        .side
        .iter()
        .map(|k| side_least + (1.0 - side_least) * k.round)
        .collect();
    let side = Profile::new(
        &places,
        &smoothed(&moves, moves[0], moves[n - 1]),
        &rounds,
        0.49,
    );
    let broad = |t: f64| {
        1.0 + reach.broad * (o.lower * (1.0 - t) + o.upper * t + o.middle * 4.0 * t * (1.0 - t))
    };
    let free = guard.is_none();
    let top = o.top.softened(least);
    let under = o.under.softened(least);
    for p in poly.iter_mut() {
        let t = clamp((base - p[1]) / h0, 0.0, 1.0);
        let u = p[0].abs() / w0;
        let mut s = broad(t) * (1.0 + side.at(t));
        if let Some(g) = guard {
            if t >= g.band[0] && t <= g.band[1] {
                s = max(s, 1.0);
            }
        }
        p[0] *= s;
        p[1] -= h0 * top.at(u, reach.top, free) * ease((t - 0.5) / 0.45);
        p[1] += h0 * under.at(u, reach.under, free) * ease((0.5 - t) / 0.45);
    }
    // A tee's jaw moves with the side at its middle height.
    let (jaw_w, jaw_h) = tee_jaw(kind, w, h, a, b);
    let jt = jaw_h * 0.5 / h0;
    let jaw = (jaw_w * broad(jt) * (1.0 + side.at(jt)), jaw_h);
    if let Some(l) = lop {
        let bx = box_of(&poly);
        for p in poly.iter_mut() {
            p[1] -= bx[3];
        }
        l.apply(&mut poly, bx[3] - bx[1], max(bx[2], -bx[0]));
    }
    let poly = simplified(&poly, 0.05);
    let pts = poly.iter().map(|q| cp(q[0], q[1], 0.0)).collect();
    Hull::measured(kind, a, pts, poly, jaw, lop.is_some())
}
