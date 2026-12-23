//! The grown outline of a stuffed piece.
//!
//! A crocheted body is a stack of rounds: its maker shapes it by adding or
//! skipping stitches in each round. So a grown piece keeps its plan's shape
//! and its spokes, and each height of it is made wider or narrower by a
//! factor. The heights themselves never move, so rows stay level and the
//! base still rests flat.
//!
//! Three broad genes widen or narrow the crown, the middle and the hips by
//! up to 18% each, which gives waists, shoulders and heavy bottoms that show
//! at icon size. Sixteen knots down the side add smaller turns.
//!
//! The top is the danger: a top that is flared, flat or pointed reads as a
//! lampshade, a pot or an onion. So the top half of a piece is held inside a
//! full dome ([`Widths::of`]), and its crown neither peaks nor dips.

use super::genes::Genes;
use crate::decode::PieceGenes;
use crate::geom::{clamp, lerp, max, min, smooth, sq, PI, TAU};

/// How many knots run down a piece's side, evenly spaced by angle from the
/// crown to the base.
const KNOTS: usize = 16;
/// The most a broad gene widens or narrows its third of the piece.
const BROAD: f64 = 0.18;
/// The most the knots widen or narrow a height, when several agree. One
/// strong knot between two weak ones gives somewhat less than half of it.
const KNOT: f64 = 0.33;
/// How far each knot reaches of [`KNOT`]. Near the crown a knot would make a
/// teat, a notch or a flared rim, which read as an onion, a lid or a hat, so
/// the top keeps the smooth fall its plan gives it.
const REACH: [f64; KNOTS] = [
    0.0, 0.0, 0.15, 0.4, 0.75, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.8, 0.5,
];
/// No piece is grown wider than this share of its height: a flat wide toy
/// reads as a beret or a cushion.
const WIDEST: f64 = 1.34;

/// How far the round bulge at a piece's widest place reaches at least, up
/// and down from it: as a share of the piece's half-width, held between the
/// two shares of its height. It follows the width because the end of a wide,
/// low ellipse is as sharp as a lemon's.
const BULGE: f64 = 0.62;
const BULGE_TALL: [f64; 2] = [0.3, 0.46];

/// What a piece's own genes make of its plan's shape.
#[derive(Clone, Debug)]
pub struct PieceForm {
    /// How much wider (positive) or narrower the crown, the middle and the
    /// hips are.
    broad: [f64; 3],
    knots: [f64; KNOTS],
    /// How far below the middle of the piece the crown gives way to the hips
    /// (positive) or above it, as an angle.
    waist: f64,
    /// How much wider (positive) or narrower the lowest part is, just above
    /// where the piece is pressed flat: a square seat or a rounded one.
    seat: f64,
    /// Height over width, as a multiple of the plan's.
    pub tall: f64,
    /// The band of the piece kept wide for the face, when the piece grown
    /// from its genes alone could not hold the face at its full size.
    guard: Option<Guard>,
    /// How much of its height the pressed base of the piece keeps.
    pub flat: f64,
}

/// A band of a piece that may not be narrower than its plan's shape.
#[derive(Clone, Copy, Debug)]
struct Guard {
    /// The angle from the crown the band is centred on.
    at: f64,
    /// The least factor the band's widths take.
    least: f64,
}

/// 0 up to `lo`, 1 from `hi` on, and smooth between.
fn step(lo: f64, hi: f64, x: f64) -> f64 {
    smooth(clamp((x - lo) / (hi - lo), 0.0, 1.0))
}

impl PieceForm {
    /// Reads a piece's region: bytes 0 to 2 the broad genes, 3 height over
    /// width, 4 where the waist is, 5 the seat, 8 to 23 the knots.
    pub fn read(g: Genes) -> Self {
        let knots = g.knots::<KNOTS>(8);
        let mut broad = [0, 1, 2].map(|i| BROAD * g.signed(i));
        // A crown may stick out over the middle only a little: a wide top
        // on a narrow middle reads as a mushroom or a chef's hat.
        broad[0] = min(broad[0], broad[1] + 0.12);
        Self {
            broad,
            knots: std::array::from_fn(|i| knots[i] * KNOT * REACH[i]),
            waist: 0.1 * PI * g.signed(4),
            seat: 0.16 * g.signed(5),
            tall: 1.0 + BROAD * g.signed(3),
            guard: None,
            flat: 0.32,
        }
    }

    /// Shapes a body that stands on leg tubes instead of sitting on its
    /// base: hips that are not wide, and a base that is rounder than one
    /// pressed on a table. A wide flat hem over two legs reads as a dress.
    pub fn stand(&mut self) {
        self.broad[2] = min(self.broad[2], 0.03);
        self.seat = min(self.seat, 0.0);
        self.flat = 0.62;
    }

    /// Changes the plan's genes a form changes: the piece's height over its
    /// width, and a crown that is neither pointed nor dented.
    pub fn apply(&self, p: &mut PieceGenes) {
        let wide = 1.0 + max(0.0, max(self.broad[1], self.broad[2]));
        p.aspect = min(p.aspect / self.tall, WIDEST / wide);
        p.a = p.aspect * (p.b_t + p.b_b) / 2.0;
        let beside = p.spokes[1].dev;
        p.spokes[0].dev = clamp(p.spokes[0].dev, beside - 0.05, beside + 0.045);
    }

    /// Keeps the band round the angle `at` from the crown at least `least`
    /// times as wide as the plan's shape.
    pub fn guard(&mut self, at: f64, least: f64) {
        self.guard = Some(Guard { at, least });
    }

    /// How much wider than its plan's shape the genes make the piece at the
    /// angle `t` from its crown.
    fn width(&self, t: f64) -> f64 {
        let waist = 0.5 * PI + self.waist;
        let crown = 1.0 - step(waist - 0.26 * PI, waist, t);
        let hips = step(waist, waist + 0.26 * PI, t);
        let [c, m, h] = self.broad;
        let k = 1.0
            + c * crown
            + m * (1.0 - crown - hips)
            + h * hips
            + self.seat * step(0.7 * PI, 0.88 * PI, t)
            + self.knot_at(t);
        match self.guard {
            None => k,
            Some(Guard { at, least }) => {
                let band = 1.0 - step(0.16 * PI, 0.36 * PI, (t - at).abs());
                let short = least - k;
                // The shortfall, rounded where it starts so that the
                // outline has no corner there.
                k + band * (short + (sq(short) + 0.0016).sqrt()) / 2.0
            }
        }
    }

    /// The knots' curve at the angle `t`: a uniform cubic B-spline, which
    /// has no corners even beside a single strong knot.
    fn knot_at(&self, t: f64) -> f64 {
        let at = clamp(t / PI * KNOTS as f64 - 0.5, 0.0, (KNOTS - 1) as f64);
        let i = (at as usize).min(KNOTS - 2);
        let u = at - i as f64;
        let k = |j: usize| self.knots[j.min(KNOTS - 1)];
        let (p0, p1, p2, p3) = (k(i.saturating_sub(1)), k(i), k(i + 1), k(i + 2));
        let v = 1.0 - u;
        (p0 * v * v * v
            + p1 * (3.0 * u * u * u - 6.0 * u * u + 4.0)
            + p2 * (3.0 * v * v * v - 6.0 * v * v + 4.0)
            + p3 * u * u * u)
            / 6.0
    }
}

/// How many steps from the crown to the base a piece's widths are kept at.
const STEPS: usize = 72;

/// How much wider than its plan's shape a grown piece is at each angle from
/// its crown, in even steps of [`STEPS`] to the base.
#[derive(Clone, Debug)]
pub struct Widths(Vec<f64>);

/// The smaller of two numbers, rounded by about `r` where they cross.
fn soft_min(a: f64, b: f64, r: f64) -> f64 {
    let d = a - b;
    (a + b - (d * d + r * r).sqrt()) / 2.0
}

impl Widths {
    /// The widths `form` gives a piece whose plan's right side is `plan`
    /// (points from the piece's centre, by angle from the crown).
    ///
    /// The widest place is a round bulge, never a corner: a head that comes
    /// to a point at both sides reads as a hat's brim.
    ///
    /// Above the middle of the piece they are held to a dome as wide as the
    /// piece's middle: at each height neither much wider than it, as a pot
    /// or a mushroom is, nor much narrower, as a pointed hat is.
    pub fn of(form: &PieceForm, plan: impl Fn(f64) -> [f64; 2]) -> Self {
        let at = |i: usize| i as f64 / STEPS as f64 * PI;
        let plan: Vec<[f64; 2]> = (0..=STEPS).map(|i| plan(at(i))).collect();
        let mut k: Vec<f64> = (0..=STEPS).map(|i| form.width(at(i))).collect();
        let (top, base) = (plan[0][1], plan[STEPS][1]);
        let down = |i: usize| (plan[i][1] - top) / (base - top);
        let widest = (0..=STEPS)
            .max_by(|&a, &b| (plan[a][0] * k[a]).total_cmp(&(plan[b][0] * k[b])))
            .unwrap_or(0);
        let (most, height) = (plan[widest][0] * k[widest], down(widest));
        let bulge = clamp(BULGE * most / (base - top), BULGE_TALL[0], BULGE_TALL[1]);
        for i in 1..STEPS {
            let v = down(i);
            let reach = min(bulge, if v < height { height } else { 1.0 - height });
            let d = (v - height) / max(reach, 1e-6);
            let x = plan[i][0] * k[i];
            if d.abs() < 1.0 && x > 0.0 {
                let round = most * (1.0 - d * d).sqrt();
                k[i] *= max(x, -soft_min(-x, -round, 0.04 * most) - 0.02 * most) / x;
            }
        }
        let middle: Vec<f64> = (0..=STEPS)
            .filter(|&i| (0.46..=0.68).contains(&down(i)))
            .map(|i| plan[i][0] * k[i])
            .collect();
        let middle = middle.iter().sum::<f64>() / max(1.0, middle.len() as f64);
        for i in 1..STEPS {
            let v = down(i) / 0.5;
            if v >= 1.0 {
                break;
            }
            let u = max(0.0, 1.0 - max(v, 0.0));
            // u to the power 2.5: a dome fuller than a circle.
            let dome = (1.0 - u * u * u.sqrt()).sqrt();
            let rest = smooth(max(v, 0.0));
            let most = lerp(1.1, 1.25, rest) * middle * dome;
            let least = lerp(0.8, 0.6, rest) * middle * dome;
            let x = plan[i][0] * k[i];
            if x > 0.0 {
                let r = 0.05 * middle;
                let held = -soft_min(-soft_min(x, most, r), -least, r);
                k[i] *= max(held, 0.0) / x;
            }
        }
        Self(k)
    }

    /// The factor at the angle `t` from the crown, the same on both sides:
    /// Catmull-Rom between the steps.
    pub fn at(&self, t: f64) -> f64 {
        let t = if t > PI { TAU - t } else { t };
        let at = clamp(t / PI * STEPS as f64, 0.0, STEPS as f64);
        let i = (at as usize).min(STEPS - 1);
        let u = at - i as f64;
        let k = |j: usize| self.0[j.min(STEPS)];
        let (p0, p1, p2, p3) = (k(i.saturating_sub(1)), k(i), k(i + 1), k(i + 2));
        0.5 * (2.0 * p1
            + (p2 - p0) * u
            + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * u * u
            + (3.0 * p1 - p0 - 3.0 * p2 + p3) * u * u * u)
    }
}

/// The angle from the crown at which a piece's outline `curve` reaches
/// height `y`, to the nearest of 90 steps.
pub fn angle_of(curve: impl Fn(f64) -> [f64; 2], y: f64) -> f64 {
    let mut best = (f64::INFINITY, 0.0);
    for i in 0..=90 {
        let t = f64::from(i) / 90.0 * PI;
        let d = (curve(t)[1] - y).abs();
        if d < best.0 {
            best = (d, t);
        }
    }
    max(0.0, best.1)
}
