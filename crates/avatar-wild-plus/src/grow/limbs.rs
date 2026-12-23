//! Grown limbs: ears, horns, antennae, fins, arms, tentacles, legs and tails.
//!
//! The kind of a limb stays, and so do its place, its direction and its
//! curl. Its genes give it a length of its own, a width at four places along
//! it, so a stub can be a paddle, a club or a drumstick, and a second bend.
//! A limb made of pieces (the rays of a fin, the feathers of a wing, the
//! quills, the tines) gives each piece its own length and place.
//!
//! No limb grows past about one and a quarter times its version 3 size, so
//! the creature stays the one it was.

use super::Grow;
use crate::geom::{clamp, ellipse_poly, fluff_poly, lerp, max, min, smooth01, P};
use crate::parts::{limb_shape, LimbOpts};

/// How one limb is grown. Every factor of [`Self::PLAIN`] is 1 and every
/// turn 0, which leaves a limb as version 3 draws it.
#[derive(Clone, Copy, Debug)]
pub struct LimbGrow {
    /// The limb's length.
    pub len: f64,
    /// Its width at the root, at a third and two thirds of its length and at
    /// the tip.
    pub width: [f64; 4],
    /// The second bend, in radians: the limb turns by this much up to the
    /// share `turn_at` of its length and back again after it.
    pub bend: f64,
    pub turn_at: f64,
    /// What the pieces of the limb read, from -1 to 1.
    pub piece: [f64; 12],
}

/// The bytes a limb's region takes.
pub const LIMB_GENES: usize = 24;

/// How far a limb's genes reach.
struct Reach {
    len: [f64; 2],
    root: [f64; 2],
    /// At a third and two thirds of the length.
    middle: [f64; 2],
    tip: [f64; 2],
    bend: f64,
}

/// Soft limbs: stubs, tentacles, claws' arms and flippers.
const FLESH: Reach = Reach {
    len: [0.76, 1.25],
    root: [0.8, 1.15],
    middle: [0.62, 1.45],
    tip: [0.5, 1.9],
    bend: 0.65,
};
/// Hard ones: horns, antlers and quills. They stay straight and pointed.
const HARD: Reach = Reach {
    len: [0.76, 1.25],
    root: [0.82, 1.18],
    middle: [0.74, 1.28],
    tip: [0.8, 1.2],
    bend: 0.38,
};
/// Ears and leaves.
const BLADE: Reach = Reach {
    len: [0.78, 1.25],
    root: [0.75, 1.2],
    middle: [0.72, 1.35],
    tip: [0.6, 1.7],
    bend: 0.42,
};
/// Thin stalks, whose width does not show.
const STALK: Reach = Reach {
    len: [0.72, 1.25],
    root: [1.0, 1.0],
    middle: [1.0, 1.0],
    tip: [1.0, 1.0],
    bend: 0.75,
};

impl LimbGrow {
    pub const PLAIN: LimbGrow = LimbGrow {
        len: 1.0,
        width: [1.0; 4],
        bend: 0.0,
        turn_at: 0.5,
        piece: [0.0; 12],
    };

    /// The growth of a limb of `kind`, an index into the limb kinds, from
    /// the region at `at`.
    pub fn read(g: &Grow, at: usize, kind: usize) -> Self {
        let reach = match kind {
            1 | 10 | 11 => HARD,
            2 | 12 => STALK,
            3..=7 | 9 => BLADE,
            _ => FLESH,
        };
        Self::with(g, at, &reach)
    }

    fn with(g: &Grow, at: usize, reach: &Reach) -> Self {
        let f = |i: usize, r: [f64; 2]| g.fine(at + i, r[0], r[1]);
        Self {
            len: g.held(f(0, reach.len)),
            width: [
                f(1, reach.root),
                f(2, reach.middle),
                f(3, reach.middle),
                f(4, reach.tip),
            ],
            bend: reach.bend * g.signed(at + 5),
            turn_at: g.r.lin(at + 6, 0.35, 0.65),
            piece: std::array::from_fn(|i| g.signed(at + 8 + i)),
        }
    }

    /// The same widths on a limb that keeps its own length and bend.
    pub fn unbent(self) -> Self {
        Self {
            len: 1.0,
            bend: 0.0,
            ..self
        }
    }

    /// The factor on the limb's width at the share `t` of its length.
    pub fn width_at(&self, t: f64) -> f64 {
        let u = clamp(t, 0.0, 1.0) * 3.0;
        let i = (u.floor() as usize).min(2);
        lerp(self.width[i], self.width[i + 1], smooth01(u - i as f64))
    }

    /// How fast the second bend turns the limb at `t`, in radians a length.
    pub fn turn(&self, t: f64) -> f64 {
        if t < self.turn_at {
            self.bend / self.turn_at
        } else {
            -self.bend / (1.0 - self.turn_at)
        }
    }

    /// Piece `i`'s factor: `1 - by` to `1 + by`.
    pub fn times(&self, i: usize, by: f64) -> f64 {
        1.0 + by * self.piece[i % 12]
    }
}

/// A round ear as a closed curve about `c`, `rr` its radius and `dir` the way
/// it points: longer or wider than round, and a little fuller at its top or
/// its foot. It keeps to one egg, because a round ear with dents reads as a
/// flower.
pub fn ear_poly(g: &LimbGrow, c: P, dir: P, rr: f64) -> Vec<P> {
    let long = clamp(g.len, 0.82, 1.24);
    let wide = clamp(g.width[1], 0.82, 1.2);
    let full = 0.22 * g.piece[0];
    ellipse_poly(0.0, 0.0, rr * long, rr * wide, [1.0, 0.0], 24)
        .into_iter()
        .map(|p| {
            let y = p[1] * (1.0 + full * p[0] / rr);
            [
                c[0] + dir[0] * p[0] - dir[1] * y,
                c[1] + dir[1] * p[0] + dir[0] * y,
            ]
        })
        .collect()
}

/// A leg from `hip` to `ankle` as a closed polygon: `ra` and `rb` its
/// half-widths at the two ends, with its own thigh, knee, calf and ankle and
/// a knee a little to one side.
pub fn leg_poly(g: &LimbGrow, hip: P, ankle: P, ra: f64, rb: f64) -> Vec<P> {
    let (dx, dy) = (ankle[0] - hip[0], ankle[1] - hip[1]);
    let l = max((dx * dx + dy * dy).sqrt(), 1e-9);
    let dir = [dx / l, dy / l];
    // Only the lower half of the leg shows below the body, so the four
    // widths are spread over that half.
    let prof = |t: f64| lerp(ra, rb, t) * g.width_at((t - 0.3) / 0.7);
    let bent = LimbGrow {
        width: [1.0; 4],
        bend: clamp(g.bend, -0.32, 0.32),
        ..*g
    };
    let s = limb_shape(
        &LimbOpts::new(hip, dir, l, 0.0, 1.0, &prof)
            .round()
            .grown(Some(&bent)),
    );
    s.outline
}

/// A foot: an oval `rx` by `ry` at `c`, its toes pointing to `side`. The
/// toes, the heel and the instep get sizes of their own; the sole stays
/// flat enough to stand on.
pub fn foot_poly(g: &LimbGrow, c: P, rx: f64, ry: f64, side: f64) -> Vec<P> {
    let toe = g.times(8, 0.24);
    let heel = g.times(9, 0.2);
    let instep = g.times(10, 0.26);
    let high = 0.35 * g.piece[11];
    let ring: Vec<P> = ellipse_poly(0.0, 0.0, 1.0, 1.0, [1.0, 0.0], 18)
        .into_iter()
        .map(|p| {
            let x = p[0] * (if p[0] > 0.0 { toe } else { heel });
            // The instep is highest toward the toes or toward the heel.
            let y = if p[1] < 0.0 {
                p[1] * instep * (1.0 + high * p[0])
            } else {
                p[1]
            };
            [c[0] + side * rx * x, c[1] + ry * y]
        })
        .collect();
    ring
}

/// A fluffy ball. Where `grow` is set its bumps each stand out by their own
/// amount.
pub fn fluff(
    grow: Option<&LimbGrow>,
    cx: f64,
    cy: f64,
    r: f64,
    bumps: usize,
    depth: f64,
) -> Vec<P> {
    let mut pts = fluff_poly(cx, cy, r, bumps, depth);
    let Some(g) = grow else {
        return pts;
    };
    let n = pts.len();
    for (i, p) in pts.iter_mut().enumerate() {
        let u = i as f64 / n as f64 * bumps as f64;
        let k = u.floor() as usize % bumps;
        // Half a sine a bump, so that the cusps between bumps stay put.
        let lift = 4.0 * (u - u.floor()) * (1.0 - (u - u.floor()));
        let f = 1.0 + 0.16 * lift * g.piece[k % 12];
        *p = [cx + (p[0] - cx) * f, cy + (p[1] - cy) * f];
    }
    pts
}

/// A blade of a leaf or a petal is widest where its genes say; `peak` moves
/// that place along it by up to a sixth of its length.
pub fn slid(t: f64, peak: f64) -> f64 {
    let k = peak / 6.0;
    clamp(t + k * 4.0 * t * (1.0 - t), 0.0, 1.0)
}

/// The largest half-width a grown limb may have where it turns by `turn`
/// radians over the length `step`: past it the inner edge folds over itself.
pub fn fold_cap(turn: f64, step: f64) -> f64 {
    if turn.abs() > 1e-6 {
        0.85 * step / turn.abs()
    } else {
        f64::INFINITY
    }
}

/// How far to the side a grown tail may reach, in half-widths of the body,
/// unless version 3's already did.
pub const TAIL_REACH: f64 = 1.15;

/// The widest a grown limb may be, given version 3's greatest half-width.
pub fn width_cap(v3: f64) -> f64 {
    1.25 * v3
}

/// The smaller of two limits, for a limb's half-width `w`.
pub fn held(w: f64, a: f64, b: f64) -> f64 {
    min(w, min(a, b))
}
