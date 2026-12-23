//! The form of a tube: an ear, a horn, an arm, a leg, a tentacle, an eye
//! stalk or a tail.
//!
//! Each kind of tube has one formula for its course and its widths, which
//! versions 1 to 3 draw in a few sizes. A grown tube keeps its kind's
//! formula and takes from the genome how long it is, how wide it is at four places along it, how it bends in
//! its first and its second half, and how it ends: on one scale from a point
//! over the kind's own tip and a blunt one to a ball. Pairs are mirror
//! images, so one form serves both.

use super::genes::Genes;
use crate::geom::{clamp, cos, lerp, max, max_of, min, sin, smooth, sq, Pt, PI};
use crate::piece::{arc_spine, make_tube, Tube};

/// How many bytes one tube's form takes.
pub const TUBE: usize = 8;

/// How far a kind of tube lets its form go.
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    /// The shortest and the longest, as multiples of the kind's length.
    pub len: [f64; 2],
    /// The most a width differs from the kind's.
    pub width: f64,
    /// The most each half turns away from the kind's course, in radians.
    pub bend: f64,
    /// The tips the kind takes, from -1 (a point) over 0 (the kind's own)
    /// and 0.5 (blunt) to 1 (a ball).
    pub tip: [f64; 2],
}

/// One tube's form.
#[derive(Clone, Copy, Debug)]
pub struct TubeForm {
    pub len: f64,
    /// How many times as wide as its kind the tube is at its base, at a
    /// third and two thirds of its length, and at its tip.
    pub widths: [f64; 4],
    /// How much more than its kind it turns in its first and second half.
    pub bends: [f64; 2],
    pub tip: f64,
}

/// Where a tube starts, which way it goes and how its kind curls: what
/// [`arc_spine`] takes.
#[derive(Clone, Copy, Debug)]
pub struct Course {
    pub base: Pt,
    pub ang: f64,
    pub len: f64,
    pub curl: f64,
    pub n: Option<usize>,
    pub late: f64,
}

/// A number from -1 to 1 as a factor from `lo` over 1 to `hi`.
fn factor(v: f64, [lo, hi]: [f64; 2]) -> f64 {
    if v < 0.0 {
        1.0 + v * (1.0 - lo)
    } else {
        1.0 + v * (hi - 1.0)
    }
}

impl TubeForm {
    /// Reads a form from the eight bytes of `g` from `i` on: the length, the
    /// four widths, the two bends and the tip.
    pub fn read(g: Genes, i: usize, reach: Reach) -> Self {
        let tip = g.signed(i + 7);
        Self {
            len: factor(g.signed(i), reach.len),
            widths: [1, 2, 3, 4].map(|k| 1.0 + reach.width * g.signed(i + k)),
            bends: [5, 6].map(|k| reach.bend * g.signed(i + k)),
            tip: if tip < 0.0 {
                -tip * reach.tip[0]
            } else {
                tip * reach.tip[1]
            },
        }
    }

    /// The form with its bends scaled by `k`.
    pub fn straighter(mut self, k: f64) -> Self {
        self.bends = self.bends.map(|b| b * k);
        self
    }

    /// How many times as wide as its kind the tube is at the share `t` of
    /// its length: a smooth curve through the four widths.
    pub fn width(&self, t: f64) -> f64 {
        let at = clamp(t * 3.0, 0.0, 3.0);
        let i = (at as usize).min(2);
        lerp(self.widths[i], self.widths[i + 1], smooth(at - i as f64))
    }

    /// The largest of the four widths.
    pub fn widest(&self) -> f64 {
        max_of(self.widths)
    }

    fn spine(&self, c: Course) -> Vec<Pt> {
        let n = c.n.unwrap_or(22);
        let nf = n as f64;
        let l = c.len * self.len;
        let mut out = vec![c.base];
        let mut a = c.ang;
        let mut p = c.base;
        for i in 0..n {
            let u = (i as f64 + 0.5) / nf;
            a += if c.late == 0.0 {
                c.curl / nf
            } else if u > c.late {
                c.curl / (nf * (1.0 - c.late))
            } else {
                0.0
            };
            // Each half turns most in its own middle, so that the two bends
            // run into each other without a kink.
            let (half, v) = if u < 0.5 {
                (0, 2.0 * u)
            } else {
                (1, 2.0 * u - 1.0)
            };
            a += self.bends[half] * 12.0 * v * (1.0 - v) / nf;
            p = [p[0] + cos(a) * l / nf, p[1] + sin(a) * l / nf];
            out.push(p);
        }
        out
    }

    /// The half-width at the share `t` of a tube `l` long whose kind is `w`
    /// times `prof` wide.
    fn half_width(&self, prof: &dyn Fn(f64) -> f64, w: f64, l: f64, t: f64) -> f64 {
        let own = w * prof(t) * self.width(t);
        if self.tip < 0.0 {
            // Towards a point over the last half.
            let s = smooth(clamp((t - 0.45) / 0.55, 0.0, 1.0));
            return own * (1.0 + self.tip * 0.88 * s);
        }
        // Towards a blunt end as wide as the tube's middle.
        let blunt = min(1.0, self.tip * 2.0);
        let middle = w * prof(0.55) * self.width(0.6);
        let s = smooth(clamp((t - 0.5) / 0.5, 0.0, 1.0));
        let v = lerp(own, max(own, middle * 0.9), blunt * s);
        // Towards a ball on the end: the inner half of a circle about the
        // tip, whose outer half is the tube's round cap.
        let ball = clamp(self.tip * 2.0 - 1.0, 0.0, 1.0);
        if ball == 0.0 {
            return v;
        }
        let r = max(middle, w * 0.6) * lerp(1.0, 1.75, ball);
        let away = (1.0 - t) * l;
        let round = max(0.0, 1.0 - sq(away / (r * 1.15))).sqrt() * r;
        // The ball grows out of the tube through a short soft neck.
        let d = v - round;
        (v + round + (d * d + sq(0.2 * w)).sqrt() - 0.2 * w) / 2.0
    }
}

/// A tube of its kind's course and widths, in the form the genome gives it
/// where the toy is grown.
pub fn tube(form: Option<&TubeForm>, c: Course, prof: &dyn Fn(f64) -> f64, w: f64) -> Tube {
    let Some(form) = form else {
        return make_tube(
            arc_spine(c.base, c.ang, c.len, c.curl, c.n, c.late),
            prof,
            w,
            false,
        );
    };
    let l = c.len * form.len;
    make_tube(
        form.spine(c),
        &|t| form.half_width(prof, w, l, t),
        1.0,
        false,
    )
}

/// The outline of a round patch or a sewn-on round: how much farther from
/// its middle than an ellipse it reaches at eight places round it, from the
/// right clockwise.
#[derive(Clone, Copy, Debug, Default)]
pub struct Blob(pub [f64; 8]);

impl Blob {
    /// Reads eight bytes from `i` on, each moving the edge by up to `reach`
    /// of its distance from the middle.
    pub fn read(g: Genes, i: usize, reach: f64) -> Self {
        Self(std::array::from_fn(|k| reach * g.signed(i + k)))
    }

    /// As [`Blob::read`], from five bytes and the same left and right: for
    /// what sits in the middle of the toy's face.
    pub fn even(g: Genes, i: usize, reach: f64) -> Self {
        let [right, low, bottom, high, top] = std::array::from_fn(|k| reach * g.signed(i + k));
        Self([right, low, bottom, low, right, high, top, high])
    }

    /// The same outline mirrored left to right.
    pub fn flipped(&self) -> Self {
        let k = &self.0;
        Self([k[4], k[3], k[2], k[1], k[0], k[7], k[6], k[5]])
    }

    /// The factor the edge's distance takes at the angle `a`: a closed cubic
    /// B-spline, smooth all the way round.
    pub fn at(&self, a: f64) -> f64 {
        let at = (a / PI * 4.0).rem_euclid(8.0);
        let i = (at as usize).min(7);
        let u = at - i as f64;
        let v = 1.0 - u;
        let k = |j: usize| self.0[j % 8];
        1.0 + (k(i + 7) * v * v * v
            + k(i) * (3.0 * u * u * u - 6.0 * u * u + 4.0)
            + k(i + 1) * (3.0 * v * v * v - 6.0 * v * v + 4.0)
            + k(i + 2) * u * u * u)
            / 6.0
    }

    /// `n` points round an ellipse with this outline, turned by `tilt`.
    pub fn points(&self, c: Pt, rx: f64, ry: f64, n: usize, tilt: f64) -> Vec<Pt> {
        crate::geom::ellipse_pts([0.0, 0.0], rx, ry, n, 0.0)
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let k = self.at(i as f64 / n as f64 * 2.0 * PI);
                let q = [p[0] * k, p[1] * k];
                let q = if tilt == 0.0 {
                    q
                } else {
                    crate::geom::rot(q, tilt, None)
                };
                [c[0] + q[0], c[1] + q[1]]
            })
            .collect()
    }
}
