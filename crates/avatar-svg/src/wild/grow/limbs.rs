//! Grown limbs.
//!
//! Version 5 draws every limb as the same tapered capsule, cut off at its
//! end. Here a limb keeps its place, its length and its curl, and has a form
//! of its own: a width at four places down its length, so that it can be a
//! paddle, a club, a drumstick or a horn; a second bend, so that it can have
//! a knee or a wave; and a tip on one scale that runs from pointed over
//! round to forked. The whole outline is one smooth curve.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::genes::{Genes, LIMBS};
use super::trunk::{nearest, smooth, soften, unloop};
use super::Pt;
use crate::wild::math;
use crate::wild::merge::Poly;
use crate::wild::shape::Extremity;
use crate::wild::GENOME_LEN;

/// Bytes each limb pair has.
const SLOT: usize = 20;
/// Steps down a limb's middle line, and points round its tip.
const STEPS: usize = 26;
const TIP: usize = 20;

/// The form of one limb pair.
#[derive(Clone, Copy, Debug)]
pub struct LimbForm {
    /// How many times as wide as version 5's limb it is at its root, a third
    /// and two thirds of the way down, and at its end.
    pub widths: [f64; 4],
    /// The second bend, in radians: the first part of the limb turns this
    /// way and the rest turns back.
    pub bend: f64,
    /// Where down the limb it turns back, from 0 to 1.
    pub knee: f64,
    /// The tip: pointed at 0, round from about a third, forked towards 1.
    pub tip: f64,
    /// How long a pointed tip is, from 0 to 1.
    pub long: f64,
    /// How far a pointed tip hooks to one side, from -1 to 1.
    pub hook: f64,
}

/// The tip gene above which a tip forks.
const FORK: f64 = 0.86;

impl LimbForm {
    /// Limb pair `pair`'s genes: bytes 0 to 3 of its slot are the widths, 4
    /// and 5 the bend and its place, 6 to 8 the tip.
    pub(super) fn read(bytes: &[u8; GENOME_LEN], pair: usize, e: &Extremity) -> Self {
        let g = Genes::new(bytes, LIMBS + SLOT * pair);
        // The middle of the range is version 5's width; either end is as
        // many times wider as the other is narrower.
        let times = |i: usize, most: f64| {
            let v = g.centred(i);
            if v < 0.0 {
                1.0 / (1.0 - v * (most - 1.0))
            } else {
                1.0 + v * (most - 1.0)
            }
        };
        // Version 5's taper says how blunt the limb is, so it has a say in
        // the tip: a horn mostly stays a horn, and never forks.
        let blunt = (e.taper - 0.15) / 0.7;
        // An end much wider than what carries it reads as a ball on a stick,
        // or, beside the head, as an earmuff.
        let widths = [
            times(0, 1.25),
            times(1, 1.45),
            times(2, 1.6),
            times(3, 1.3 + 0.45 * blunt),
        ];
        let carried = |i: usize, w: f64, by: f64| {
            let tapered = |k: usize| 1.0 - (1.0 - e.taper) * k as f64 / 3.0;
            w.min(1.15 * by * tapered(i - 1) / tapered(i))
        };
        let second = carried(2, widths[2], widths[1].max(0.9));
        let end = carried(3, widths[3], second);
        let gene = g.unit(6);
        let tip = if gene > FORK && blunt > 0.3 {
            gene
        } else {
            (0.6 * gene + 0.4 * blunt).min(FORK)
        };
        Self {
            widths: [widths[0], widths[1], second, end],
            bend: 0.6 * g.centred(4) * g.centred(4).abs(),
            knee: g.lin(5, 0.35, 0.65),
            tip,
            long: g.unit(7),
            hook: g.centred(8),
        }
    }

    /// How round the tip is: 0 for a point, 1 for a round or a forked one.
    pub(super) fn round(&self) -> f64 {
        smooth(self.tip / 0.34)
    }

    /// How far the tip is forked, from 0 to 1.
    pub(super) fn forked(&self) -> f64 {
        ((self.tip - FORK) / (1.0 - FORK)).max(0.0)
    }

    /// How far the second bend turns the limb at `t` down it: a wave that
    /// ends where it began, so the tip stays about where version 5's is.
    pub(super) fn turn(&self, t: f64) -> f64 {
        let w = if t < self.knee {
            0.5 * t / self.knee
        } else {
            0.5 + 0.5 * (t - self.knee) / (1.0 - self.knee)
        };
        self.bend * math::sin(TAU * w)
    }

    /// The width at `t` down the limb, as a multiple of version 5's: a
    /// smooth curve through the four.
    pub(super) fn width(&self, t: f64) -> f64 {
        let w = self.widths;
        let at = t.clamp(0.0, 1.0) * 3.0;
        let i = (at as usize).min(2);
        let u = at - i as f64;
        let (b, c) = (w[i], w[i + 1]);
        let a = if i == 0 { 2.0 * b - c } else { w[i - 1] };
        let d = if i == 2 { 2.0 * c - b } else { w[i + 2] };
        // A smooth curve through all four widths, kept from going past the
        // two it runs between.
        let v = b + 0.5
            * u
            * (c - a + u * (2.0 * a - 5.0 * b + 4.0 * c - d + u * (3.0 * (b - c) + d - a)));
        v.clamp(0.92 * b.min(c), 1.08 * b.max(c))
    }
}

/// A line with the half-width of what is drawn along it at each point.
#[derive(Clone, Debug, Default)]
pub struct Spine {
    pub points: Vec<Pt>,
    pub half_widths: Vec<f64>,
}

impl Spine {
    /// Adds the point halfway between the two edge points `a` and `b`.
    pub(super) fn between(&mut self, a: Pt, b: Pt) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        self.points.push(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0));
        self.half_widths.push((dx * dx + dy * dy).sqrt() / 2.0);
    }

    /// The same line on another scale: `place` moves a point there and
    /// `scale` is how much larger a length gets.
    pub(super) fn placed(&self, place: &impl Fn(&[Pt]) -> Vec<Pt>, scale: f64) -> Self {
        Self {
            points: place(&self.points),
            half_widths: self.half_widths.iter().map(|w| w * scale).collect(),
        }
    }
}

/// One limb's shape, for the drawing and for whoever builds it in depth.
#[derive(Clone, Debug, Default)]
pub struct LimbShape {
    /// Its closed outline.
    pub outline: Vec<Pt>,
    /// Its middle line from the root to the end of its tip, where the
    /// half-width is 0. On a forked limb it ends in the fork's notch.
    pub spine: Spine,
    /// The point inside the body the outline's root reaches back to, and its
    /// half-width there. `None` for a limb that is part of the body.
    pub root: Option<(Pt, f64)>,
    /// The two prongs of a forked tip, each from inside the limb to its own
    /// end; none on any other.
    pub prongs: Vec<Spine>,
}

impl LimbShape {
    /// The same shape on another scale, as [`Spine::placed`].
    pub(super) fn placed(&self, place: &impl Fn(&[Pt]) -> Vec<Pt>, scale: f64) -> Self {
        Self {
            outline: place(&self.outline),
            spine: self.spine.placed(place, scale),
            root: self.root.map(|(p, w)| (place(&[p])[0], w * scale)),
            prongs: self
                .prongs
                .iter()
                .map(|prong| prong.placed(place, scale))
                .collect(),
        }
    }
}

/// The right copy of limb `e`, whose root is `root` units from the ring's
/// middle, on the closed trunk `outline`, grown to `form`. `mean_r` is
/// the ring's mean radius, which limbs are sized by.
///
/// Its root reaches further into the body than version 5's. The earlier
/// limb starts just under the skin with a square end, which a knot that
/// draws the skin in beside it would bare. And version 5 can start a limb
/// outside the skin; it is then joined to the body here.
pub(super) fn grow(
    e: &Extremity,
    form: &LimbForm,
    root: f64,
    mean_r: f64,
    outline: &[Pt],
) -> LimbShape {
    let len = e.len * mean_r;
    let base = e.width * mean_r;
    let widest = 0.36 * mean_r;
    let narrowest = (0.055 * mean_r).min(0.5 * base);
    let width =
        |t: f64| (base * (1.0 - (1.0 - e.taper) * t) * form.width(t)).clamp(narrowest, widest);

    // The tip takes up the end of the limb, so that a long point does not
    // make the limb longer.
    let round = form.round();
    let end = width(1.0);
    let tip_long = (end * (1.0 + (1.0 - round) * (1.4 + 1.8 * form.long))).min(0.5 * len);
    let stem = 1.0 - ((tip_long - end * e.taper.min(0.5)) / len).clamp(0.0, 0.45);

    // The middle line.
    let start = (
        math::cos(e.theta) * root * 0.85,
        math::sin(e.theta) * root * 0.85,
    );
    let turn = |t: f64| e.theta + e.curl * t + form.turn(t);
    let step = stem / STEPS as f64;
    let mut line = Vec::with_capacity(STEPS + 1);
    let mut p = start;
    for i in 0..=STEPS {
        let t = i as f64 * step;
        let dir = turn(t);
        // A limb no wider than it bends tightly: a wider one would fold
        // over itself on the inside of the bend.
        let bend = (turn((t + step).min(1.0)) - turn((t - step).max(0.0))).abs();
        let tight = 0.8 * len * 2.0 * step / bend.max(1e-6);
        line.push((p, dir, width(t).min(tight)));
        let ahead = turn(t + 0.5 * step);
        p = (
            p.0 + math::cos(ahead) * len * step,
            p.1 + math::sin(ahead) * len * step,
        );
    }
    let body = Poly::new(outline, 1);
    let mut widths: Vec<f64> = line.iter().map(|l| l.2).collect();
    // Where only the end of a wide limb shows, a round end would be a ball
    // stuck to the body, and a pair of them over the head a bow or a bobble.
    // The end then gets slimmer the less of the limb stands out.
    let hidden = line
        .iter()
        .rposition(|l| body.sdf(l.0 .0, l.0 .1) < 0.0)
        .unwrap_or(0);
    let stands_out = (STEPS - hidden) as f64 * step * len + tip_long;
    let slim = (stands_out / (4.2 * widths[STEPS])).clamp(0.45, 1.0);
    for (i, w) in widths.iter_mut().enumerate().skip(hidden) {
        let t = (i - hidden) as f64 / (STEPS - hidden).max(1) as f64;
        *w *= 1.0 - (1.0 - slim) * smooth(t);
    }
    // The bend's limit comes and goes suddenly; the width follows smoothly.
    for _ in 0..3 {
        soften(&mut widths);
    }
    for (w, l) in widths.iter_mut().zip(&line) {
        *w = w.min(l.2);
    }

    let side = |s: f64| {
        line.iter().zip(&widths).map(move |(&(p, dir, _), &w)| {
            (p.0 - math::sin(dir) * w * s, p.1 + math::cos(dir) * w * s)
        })
    };
    let (tip_at, dir, _) = line[STEPS];
    let w = widths[STEPS];
    // A fork needs air round it: half hidden behind the body, or crossed with
    // its mirror image over the head, it reads as a torn edge or a bow.
    let reaches = |p: Pt, wide: f64| {
        let (dx, dy) = (p.0 - tip_at.0, p.1 - tip_at.1);
        (dx * dx + dy * dy).sqrt() < wide + 2.2 * w
    };
    let clear = slim >= 1.0
        && body.sdf(tip_at.0, tip_at.1) > 2.2 * w
        && !line.iter().zip(&widths).enumerate().any(|(i, (l, &wide))| {
            reaches((-l.0 .0, l.0 .1), wide) || (2 * i < STEPS && reaches(l.0, wide))
        });
    let forked = if clear { form.forked() } else { 0.0 };

    // On the inside of a bend, a side that is still too far out folds over
    // itself; the fold would be drawn as a squiggle on the limb.
    let mut out = unloop(side(1.0).collect(), 0.6 * len);
    // A short end is more of a point as well.
    let round = round * smooth((slim - 0.25) / 0.6);
    let tip = Tip {
        hook: form.hook,
        at: tip_at,
        dir,
        w,
        long: tip_long,
        round,
        forked,
    };
    out.extend((1..TIP).map(|i| tip.point(1.0 - 2.0 * i as f64 / TIP as f64)));
    let mut right = unloop(side(-1.0).collect(), 0.6 * len);
    right.reverse();
    out.extend(right);

    // The root: towards the ring's middle from inside the skin, and through
    // the nearest skin from outside it.
    let depth = -body.sdf(start.0, start.1);
    let inner = if depth > 0.0 {
        (0.5 * start.0, 0.5 * start.1)
    } else {
        let skin = nearest(outline, start);
        let further = 1.0 + 0.2 * mean_r / depth.abs().max(1e-9);
        (
            start.0 + (skin.0 - start.0) * further,
            start.1 + (skin.1 - start.1) * further,
        )
    };
    let (first, last) = (out[0], out[out.len() - 1]);
    // Deep inside, the root gets narrower, so that it can't show on the other
    // side of a thin body. Near the skin it keeps its width: a narrower one
    // would leave the limb's own first corners standing out.
    let share = if depth > widths[0] { 0.6 } else { 1.0 };
    let shift = |p: Pt| {
        (
            inner.0 + share * (p.0 - start.0),
            inner.1 + share * (p.1 - start.1),
        )
    };
    out.insert(0, shift(first));
    out.push(shift(last));
    let mut spine = Spine {
        points: line.iter().map(|l| l.0).collect(),
        half_widths: widths.clone(),
    };
    tip.extend(&mut spine);
    LimbShape {
        outline: out,
        spine,
        root: Some((inner, share * widths[0])),
        prongs: tip.prongs(),
    }
}

/// The end of a limb.
struct Tip {
    /// How far it hooks to one side, from -1 to 1.
    hook: f64,
    /// Where the limb's sides end, the direction it runs in there, and how
    /// wide it is there to each side.
    at: Pt,
    dir: f64,
    w: f64,
    /// How far a pointed end reaches on.
    long: f64,
    /// From 0, a point, to 1, a round end.
    round: f64,
    /// How deep it is forked, from 0 to 1.
    forked: f64,
}

/// Where a prong of a fork ends, as [`Tip::point`] counts the way round the
/// tip.
const PRONG: f64 = 0.48;

impl Tip {
    /// The point of the outline round the tip at `f`, which runs from 1 on
    /// the left side to -1 on the right.
    fn point(&self, f: f64) -> Pt {
        let Self { w, round, .. } = *self;
        let sharp = 1.0 - round;
        let (s, k) = (math::sin(self.dir), math::cos(self.dir));
        let angle = FRAC_PI_2 * f;
        // A round end is a half circle. In a fork two prongs grow out
        // either side of its middle, and the middle sinks.
        let a = angle.abs() / PI;
        let prong = smooth(1.0 - (a - PRONG / 2.0).abs() / 0.2);
        let notch = smooth(1.0 - a / 0.13);
        let r = 1.0 + self.forked * (0.95 * prong - 0.45 * notch);
        let (round_across, round_along) = (math::sin(angle) * r, math::cos(angle) * r);
        // A pointed one is two gentle curves that meet, hooked sideways.
        let u = 1.0 - f.abs();
        let sharp_across = f.signum() * (1.0 - u * u) * (1.0 - 0.15 * u);
        let across = w * (round_across * round + sharp_across * sharp)
            + self.hook * 0.25 * self.long * sharp * u * u;
        let along = if round < 1.0 {
            self.long.max(w * round)
        } else {
            w
        };
        let along = along * (round_along * round + u * sharp);
        (
            self.at.0 + k * along - s * across,
            self.at.1 + s * along + k * across,
        )
    }

    /// Carries the limb's middle line `spine` on to the end of the tip, or
    /// to the notch of a fork. Each point lies halfway between the two
    /// points of the outline across from each other.
    fn extend(&self, spine: &mut Spine) {
        // Without its prongs a forked tip is a round one, flattened by its
        // notch.
        let end = self.point(0.0);
        let sides = |f: f64| {
            if self.forked == 0.0 {
                return (self.point(f), self.point(-f));
            }
            let (s, k) = (math::sin(self.dir), math::cos(self.dir));
            let out = math::cos(FRAC_PI_2 * f);
            let middle = (
                self.at.0 + (end.0 - self.at.0) * out,
                self.at.1 + (end.1 - self.at.1) * out,
            );
            let across = self.w * math::sin(FRAC_PI_2 * f);
            (
                (middle.0 - s * across, middle.1 + k * across),
                (middle.0 + s * across, middle.1 - k * across),
            )
        };
        for f in [0.8, 0.6, 0.4, 0.2, 0.08] {
            let (left, right) = sides(f);
            spine.between(left, right);
        }
        spine.points.push(end);
        spine.half_widths.push(0.0);
    }

    /// The middle lines of a fork's two prongs, left then right.
    fn prongs(&self) -> Vec<Spine> {
        if self.forked == 0.0 {
            return Vec::new();
        }
        [1.0, -1.0]
            .map(|side| {
                let mut prong = Spine::default();
                // It starts inside the limb, halfway from its middle to its
                // side.
                let (s, k) = (math::sin(self.dir), math::cos(self.dir));
                let half = 0.5 * side * self.w;
                prong.points.push((
                    self.at.0 - 0.4 * self.w * k - s * half,
                    self.at.1 - 0.4 * self.w * s + k * half,
                ));
                prong.half_widths.push(0.45 * self.w);
                for apart in [0.44, 0.33, 0.22, 0.12, 0.05] {
                    prong.between(
                        self.point(side * (PRONG + apart)),
                        self.point(side * (PRONG - apart)),
                    );
                }
                prong.points.push(self.point(side * PRONG));
                prong.half_widths.push(0.0);
                prong
            })
            .to_vec()
    }
}
