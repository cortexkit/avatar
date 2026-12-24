//! The stuffed pieces: a body, and a stacked toy's head on it, each worked
//! in rounds about its vertical axis.
//!
//! Each round is a ring whose half-width is the 2D outline's at its height,
//! so seen from the front the piece's silhouette is the 2D outline. Its
//! front reaches the piece's depth ratio times that half-width toward the
//! viewer and its back the back ratio times as far behind, and its section
//! is as full as the depth traits make it ([`super::rings::FULLNESS`]).
//! The rings follow the outline from the crown down to the base, so a
//! piece the 2D presses flat where it sits keeps that flat seat.
//!
//! Three things move a piece's surface from that: a body whose toy sits on
//! its feet has its base lowered onto the floor the feet stand on, so the
//! toy sits on the floor rather than perching on its feet; the face
//! piece's front is flattened under the head's face ink, so the drawing
//! lies on it with little stretch; and a stacked toy's body is pressed in
//! under its head, wherever it would show in front of or behind the head
//! within the head's outline, with a soft collar outside it, so the body
//! never shows through the head and rises again smoothly round it.
//!
//! A lopsided toy's piece is laid out even and bent. Its rounds keep their
//! place in the knitting, but each lies where the bend takes its two ends
//! ([`super::grown::Chord`]); the flattening and the press are worked out
//! there, over the face as it is drawn and under the bent head.

use avatar_knitted_toys::layout::Piece;

use super::grown::{self, Chord};
use super::parts::Heights;
use super::rings::{columns, ellipse_perimeter, loop_of, surface, Ring, Shape};
use super::Space;
use crate::inflated::smoothstep;
use crate::mesh::{Mesh, MeshError};

/// How far, in canvas units, the face piece's flattening reaches past the
/// head's face ink before it fades out.
pub const FLAT_MARGIN: f64 = 6.0;

/// How much of the way toward its round's foremost point the front under
/// the face ink is brought.
pub const FLATTENING: f64 = 0.5;

/// The press of a stacked toy's body under its head, in canvas units: the
/// gap left inside the head's outline, how steeply the collar rises
/// outside it, and how softly the press meets the free surface.
const PRESS_GAP: f64 = 0.8;
const PRESS_SLOPE: f64 = 1.35;
const PRESS_SOFT: f64 = 2.0;

/// The least room, in canvas units, between the head's front and back
/// (less the gaps) the press keeps the body within; where the head leaves
/// less, the body is held only behind its front.
const PRESS_THICK: f64 = 1.0;

/// The least half-width, in canvas units, of the first round of a grown body
/// under its head.
const HIDDEN_ROUND: f64 = 5.0;

/// A piece's outline as half-widths by height.
#[derive(Clone, Debug)]
pub(super) struct Profile {
    /// (y, half-width) from the crown to the base.
    pub points: Vec<(f64, f64)>,
}

impl Profile {
    /// The profile of `piece`, its crown and base on the axis, its base
    /// lowered by `drop` so a toy seated on its feet sits on the floor.
    pub fn new(piece: &Piece, drop: f64) -> Self {
        let mut points: Vec<(f64, f64)> = piece
            .profile
            .iter()
            .map(|&(y, w)| (y, w.max(0.0)))
            .collect();
        let n = points.len();
        if n >= 2 {
            points[0].1 = 0.0;
            points[n - 1].1 = 0.0;
            // The base sits on the outline's lowest line, which a lumpy
            // outline's middle point may miss by a little.
            points[n - 1].0 = piece.bottom;
        }
        if drop > 0.0 {
            let centre = 0.5 * (piece.top + piece.bottom);
            let from = centre + 0.15 * (piece.bottom - centre);
            let span = (piece.bottom - from).max(1e-9);
            for p in &mut points {
                if p.0 > from {
                    let t = (p.0 - from) / span;
                    p.0 += drop * t * t;
                }
            }
        }
        // Points that repeat their predecessor would make rings of no
        // length.
        points.dedup_by(|b, a| (b.0 - a.0).abs() < 1e-9 && (b.1 - a.1).abs() < 1e-9);
        Self { points }
    }

    /// The half-width at height `y`: the widest any part of the outline
    /// reaches there, 0 off the piece.
    pub fn half_width(&self, y: f64) -> f64 {
        let mut best: f64 = 0.0;
        for w in self.points.windows(2) {
            let ((y0, a0), (y1, a1)) = (w[0], w[1]);
            let (lo, hi) = (y0.min(y1), y0.max(y1));
            if y < lo || y > hi {
                continue;
            }
            let a = if hi - lo > 1e-12 {
                a0 + (a1 - a0) * (y - y0) / (y1 - y0)
            } else {
                a0.max(a1)
            };
            best = best.max(a);
        }
        best
    }

    /// The signed distance of the point `half` across from the axis at
    /// height `y` from the outline: negative inside.
    pub fn signed_distance(&self, half: f64, y: f64) -> f64 {
        let mut best = f64::INFINITY;
        for w in self.points.windows(2) {
            let (a, b) = ([w[0].1, w[0].0], [w[1].1, w[1].0]);
            let ab = [b[0] - a[0], b[1] - a[1]];
            let ap = [half - a[0], y - a[1]];
            let l = ab[0] * ab[0] + ab[1] * ab[1];
            let t = if l > 0.0 {
                ((ap[0] * ab[0] + ap[1] * ab[1]) / l).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = [ap[0] - t * ab[0], ap[1] - t * ab[1]];
            best = best.min(d[0] * d[0] + d[1] * d[1]);
        }
        let d = best.sqrt();
        if half < self.half_width(y) {
            -d
        } else {
            d
        }
    }

    /// The outline's length from the crown to the base.
    fn length(&self) -> f64 {
        self.points
            .windows(2)
            .map(|w| {
                let (dy, dw) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
                (dy * dy + dw * dw).sqrt()
            })
            .sum()
    }
}

/// How deep a piece is and where its middle lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Section {
    /// The middle plane's z.
    pub zoff: f64,
    /// The front's reach over the half-width.
    pub front: f64,
    /// The back's reach over the half-width.
    pub back: f64,
    /// The stuffing fullness, 0 to 1.
    pub full: f64,
}

/// The head's outline as its body is pressed by it.
pub(super) enum Cover<'a> {
    /// An even head's, mirrored about the axis.
    Even(&'a Profile),
    /// A lopsided toy's head's, as it is drawn: a closed run of canvas
    /// points.
    Drawn(&'a [(f64, f64)]),
}

/// What a stacked toy's head presses its body by.
pub(super) struct Press<'a> {
    pub cover: Cover<'a>,
    pub section: Section,
    /// How far, in canvas units, round each body vertex the head's front
    /// and back are read, and how far outside the head's outline the press
    /// holds before the collar rises: the body's mesh spacing.
    pub margin: f64,
    /// The head's front and back as built.
    pub heights: &'a Heights,
    /// The canvas x of the toy's axis.
    pub axis: f64,
    /// Whether the press leaves the body's back alone, as a grown toy's does.
    /// Its back is round under the head and goes up into it, as two stuffed
    /// pieces sewn together are. Pressed in at the back too, a body whose
    /// neck is as wide as its head stands out behind it in a sharp ledge
    /// where the head is too thin to hold it.
    pub back_free: bool,
}

impl Press<'_> {
    /// The z range the body may reach at toy-space point `p` (canvas height
    /// `y`): behind the head's front and in front of its back, by the gap,
    /// over the head and within [`Self::margin`] of it, opening out beyond.
    /// The head's front and back are its mesh's, the nearest and farthest
    /// within the margin (its rim's where the margin straddles its rim), so
    /// a body triangle, which reaches no further than the margin from its
    /// corners, keeps behind the head; an even head's are read on the right
    /// of the axis alone, so the press is mirror-exact.
    fn range(&self, p: [f64; 3], y: f64) -> (f64, f64) {
        let s = self.section;
        let half = p[0].abs();
        let m = self.margin;
        let (x, least) = match self.cover {
            Cover::Even(_) => (half, 0.0),
            Cover::Drawn(_) => (p[0], f64::NEG_INFINITY),
        };
        let distance = match self.cover {
            Cover::Even(profile) => profile.signed_distance(half, y),
            Cover::Drawn(outline) => outside(outline, (p[0] + self.axis, y)),
        };
        let steps = [-1.0, -0.5, 0.0, 0.5, 1.0];
        let mut fronts = Vec::new();
        let mut backs = Vec::new();
        let mut missed = false;
        for dy in steps {
            for dx in steps {
                let q = [(x + dx * m).max(least), p[1] + dy * m];
                match (self.heights.front(q), self.heights.back(q)) {
                    (Some(f), Some(b)) => {
                        fronts.push(f);
                        backs.push(b);
                    }
                    _ => missed = true,
                }
            }
        }
        let inside = distance < 0.0;
        let (mut lo, hi) = if fronts.is_empty() && !inside {
            // Beyond the margin the body rises again in a collar.
            let sd = (distance - m).max(0.0);
            (
                s.zoff + PRESS_GAP - PRESS_SLOPE * sd,
                s.zoff - PRESS_GAP + PRESS_SLOPE * sd,
            )
        } else {
            if missed || fronts.is_empty() {
                fronts.push(s.zoff);
                backs.push(s.zoff);
            }
            let front = fronts.into_iter().fold(f64::INFINITY, f64::min);
            let back = backs.into_iter().fold(f64::NEG_INFINITY, f64::max);
            (back + PRESS_GAP, front - PRESS_GAP)
        };
        if self.back_free || lo > hi - PRESS_THICK {
            // The head is too thin here to hold the body: the body keeps
            // behind the head's front and lets its back show behind the
            // head's, rather than be flattened into a sheet.
            lo = f64::NEG_INFINITY;
        }
        (lo, hi)
    }

    fn apply(&self, p: [f64; 3], y: f64) -> f64 {
        let (lo, hi) = self.range(p, y);
        squeeze(p[2], lo, hi, PRESS_SOFT)
    }
}

/// How far canvas point `p` lies outside the closed outline `poly`, negative
/// inside it.
fn outside(poly: &[(f64, f64)], p: (f64, f64)) -> f64 {
    let n = poly.len();
    let mut best = f64::INFINITY;
    let mut odd = false;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        best = best.min(grown::off(p, a, b));
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) {
            odd = !odd;
        }
    }
    if odd {
        -best
    } else {
        best
    }
}

/// `z` brought within `lo` to `hi`: unchanged more than `soft` (or a
/// quarter of the span, when narrower) inside them, and eased toward them
/// beyond that, so the map keeps its slope where it starts easing and
/// never gives two values of `z` the same result.
fn squeeze(z: f64, lo: f64, hi: f64, soft: f64) -> f64 {
    let k = soft.min(0.25 * (hi - lo)).max(1e-9);
    if z > hi - k {
        let t = (z - (hi - k)) / k;
        hi - k + k * t / (1.0 + t)
    } else if z < lo + k {
        let t = ((lo + k) - z) / k;
        lo + k - k * t / (1.0 + t)
    } else {
        z
    }
}

/// The face piece's flattening: the half-width and the heights of the box it
/// flattens under, and how far to the right of the axis that box has its
/// middle, which it only has on a lopsided toy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Flatten {
    pub middle: f64,
    pub half: f64,
    pub top: f64,
    pub bottom: f64,
}

impl Flatten {
    /// The share of the flattening `x` from the axis at height `y`: whole in
    /// the box, fading to none [`FLAT_MARGIN`] beyond it.
    fn weight(&self, x: f64, y: f64) -> f64 {
        let dx = ((x - self.middle).abs() - self.half).max(0.0);
        let dy = (self.top - y).max(0.0).max(y - self.bottom);
        let d = (dx * dx + dy * dy).sqrt();
        1.0 - smoothstep(0.0, FLAT_MARGIN, d)
    }
}

/// How finely a piece is meshed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Fineness {
    /// The most canvas units between rings along the outline.
    pub ring_step: f64,
    /// The most canvas units between columns round the widest round.
    pub column_step: f64,
    /// For a grown piece, by how much its rounds may cut off a turn of its
    /// outline ([`grown::rounds`]). An earlier version's are spaced evenly.
    pub slack: Option<f64>,
}

/// A piece as built: its mesh in toy space and what its knitting needs.
#[derive(Clone, Debug)]
pub(super) struct Built {
    pub mesh: Mesh,
    pub section: Section,
    pub profile: Profile,
    /// The half-width of the round each 3D row lies on, from the crown.
    pub row_radii: Vec<f64>,
    /// The middle of each round in toy space, from the crown down.
    pub middles: Vec<[f64; 3]>,
}

impl Built {
    /// How far from the axis the middle of the round at height `y` over the
    /// floor lies. On an even toy every one lies on it.
    pub fn middle_at(&self, y: f64) -> f64 {
        let below = self
            .middles
            .iter()
            .position(|m| m[1] <= y)
            .unwrap_or(self.middles.len() - 1);
        let (a, b) = (self.middles[below.max(1) - 1], self.middles[below.max(1)]);
        let t = if a[1] - b[1] > 1e-9 {
            ((a[1] - y) / (a[1] - b[1])).clamp(0.0, 1.0)
        } else {
            0.0
        };
        a[0] + (b[0] - a[0]) * t
    }
}

/// A piece's bend: where it takes a canvas point of the even piece.
pub(super) type Bend<'a> = &'a dyn Fn([f64; 2]) -> [f64; 2];

/// Builds `piece` in `space`, bent by `bend` when the toy is lopsided.
#[allow(clippy::too_many_arguments)]
pub(super) fn build(
    space: &Space,
    profile: Profile,
    section: Section,
    flatten: Option<Flatten>,
    press: Option<&Press>,
    fineness: Fineness,
    row_height: f64,
    bend: Option<Bend>,
) -> Result<Built, MeshError> {
    let points = &profile.points;
    if points.len() < 3 {
        return Err(MeshError::TooFewPoints { needed: 3 });
    }
    let widest = points.iter().map(|p| p.1).fold(0.0, f64::max);
    let around = ellipse_perimeter(widest, 0.5 * (section.front + section.back) * widest);
    let n = 4 * ((around / (4.0 * fineness.column_step)).round() as usize).clamp(6, 24);
    let table = columns(n);
    let samples = match fineness.slack {
        Some(slack) => {
            let mut samples = grown::rounds(points, fineness.ring_step, slack);
            // The press flattens a body's crown, which its head hides. Small
            // rounds there would come out as slivers.
            while press.is_some() && samples.len() > 8 && samples[1].1 < HIDDEN_ROUND {
                samples.remove(1);
            }
            samples
        }
        None => even_samples(&profile, fineness.ring_step),
    };
    let rings_n = samples.len() - 1;
    // Rows along the front's middle line, from the crown.
    let mut front_along = vec![0.0];
    for w in samples.windows(2) {
        let (dy, dz) = (w[1].0 - w[0].0, section.front * (w[1].1 - w[0].1));
        front_along.push(front_along[front_along.len() - 1] + (dy * dy + dz * dz).sqrt());
    }
    let mut rings = Vec::with_capacity(samples.len());
    let mut middles = Vec::with_capacity(samples.len());
    for (k, &(y, a)) in samples.iter().enumerate() {
        let (centre, across, half) = match bend {
            None => (space.at(space.axis, y, section.zoff), [1.0, 0.0, 0.0], a),
            Some(bend) => {
                let c = Chord::new(bend, space.axis, y, a);
                (
                    space.at(c.middle[0], c.middle[1], section.zoff),
                    [c.across[0], -c.across[1], 0.0],
                    c.half,
                )
            }
        };
        middles.push(centre);
        let row = front_along[k] / row_height;
        let perimeter = ellipse_perimeter(a, 0.5 * (section.front + section.back) * a) / row_height;
        let shape = if k == 0 || k == rings_n || a <= 0.0 {
            Shape::Pole(centre)
        } else {
            let mut ring = loop_of(
                centre,
                across,
                [0.0, 0.0, 1.0],
                [half, section.front * half, section.back * half],
                section.full,
                &table,
            );
            for (p, &[_, c]) in ring.iter_mut().zip(&table) {
                // A lopsided piece's round tilts, so each of its points has a
                // height of its own.
                let y = if bend.is_some() {
                    space.canvas(*p)[1]
                } else {
                    y
                };
                if let Some(f) = flatten {
                    if c > 0.0 {
                        // Faded out toward the rim, so the side keeps its
                        // round and the front never folds over it.
                        let w = f.weight(p[0], y) * smoothstep(0.0, 0.5, c);
                        let foremost = section.zoff + section.front * half;
                        p[2] += w * FLATTENING * (foremost - p[2]);
                    }
                }
                if let Some(press) = press {
                    p[2] = press.apply(*p, y);
                }
            }
            Shape::Loop(ring)
        };
        rings.push(Ring {
            shape,
            row,
            perimeter,
        });
    }
    // A pole between loops (an outline touching its axis) would pinch the
    // surface; the outline is a single bulge, so only the ends are poles.
    if rings[1..rings.len() - 1]
        .iter()
        .any(|r| matches!(r.shape, Shape::Pole(_)))
    {
        return Err(MeshError::Degenerate);
    }
    let rows = (front_along[front_along.len() - 1] / row_height)
        .ceil()
        .max(1.0) as usize;
    let row_radii = (0..rows)
        .map(|r| {
            let s = (r as f64 + 0.5) * row_height;
            let k = front_along
                .iter()
                .rposition(|&a| a <= s)
                .unwrap_or(0)
                .min(samples.len() - 2);
            let span = front_along[k + 1] - front_along[k];
            let t = if span > 0.0 {
                ((s - front_along[k]) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            samples[k].1 + (samples[k + 1].1 - samples[k].1) * t
        })
        .collect();
    let mesh = surface(&rings, true, &|p| space.canvas(p))?;
    Ok(Built {
        mesh,
        section,
        profile,
        row_radii,
        middles,
    })
}

/// The outline of `profile` resampled at even steps of its length, about
/// `step` long: a height and a half-width each.
fn even_samples(profile: &Profile, step: f64) -> Vec<(f64, f64)> {
    let points = &profile.points;
    let length = profile.length();
    let rings_n = ((length / step).round() as usize).clamp(10, 72);
    let mut along = vec![0.0];
    for w in points.windows(2) {
        let (dy, dw) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
        let d = (dy * dy + dw * dw).sqrt();
        along.push(along[along.len() - 1] + d);
    }
    let at = |s: f64| -> (f64, f64) {
        let k = along
            .iter()
            .rposition(|&a| a <= s)
            .unwrap_or(0)
            .min(points.len() - 2);
        let span = along[k + 1] - along[k];
        let t = if span > 0.0 {
            ((s - along[k]) / span).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (
            points[k].0 + (points[k + 1].0 - points[k].0) * t,
            points[k].1 + (points[k + 1].1 - points[k].1) * t,
        )
    };
    (0..=rings_n)
        .map(|k| at(length * k as f64 / rings_n as f64))
        .collect()
}
