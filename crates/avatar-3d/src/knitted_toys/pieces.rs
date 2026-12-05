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

use avatar_knitted_toys::layout::Piece;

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

/// What a stacked toy's head presses its body by.
pub(super) struct Press<'a> {
    pub profile: &'a Profile,
    pub section: Section,
    /// How far, in canvas units, round each body vertex the head's front
    /// and back are read, and how far outside the head's outline the press
    /// holds before the collar rises: the body's mesh spacing.
    pub margin: f64,
    /// The head's front and back as built.
    pub heights: &'a Heights,
}

impl Press<'_> {
    /// The z range the body may reach at toy-space point `p` (canvas height
    /// `y`): behind the head's front and in front of its back, by the gap,
    /// over the head and within [`Self::margin`] of it, opening out beyond.
    /// The head's front and back are its mesh's, the nearest and farthest
    /// within the margin (its rim's where the margin straddles its rim), so
    /// a body triangle, which reaches no further than the margin from its
    /// corners, keeps behind the head; they are read on the right of the
    /// axis alone, so the press is mirror-exact.
    fn range(&self, p: [f64; 3], y: f64) -> (f64, f64) {
        let s = self.section;
        let half = p[0].abs();
        let m = self.margin;
        let steps = [-1.0, -0.5, 0.0, 0.5, 1.0];
        let mut fronts = Vec::new();
        let mut backs = Vec::new();
        let mut missed = false;
        for dy in steps {
            for dx in steps {
                let q = [(half + dx * m).max(0.0), p[1] + dy * m];
                match (self.heights.front(q), self.heights.back(q)) {
                    (Some(f), Some(b)) => {
                        fronts.push(f);
                        backs.push(b);
                    }
                    _ => missed = true,
                }
            }
        }
        let inside = self.profile.signed_distance(half, y) < 0.0;
        let (mut lo, hi) = if fronts.is_empty() && !inside {
            // Beyond the margin the body rises again in a collar.
            let sd = (self.profile.signed_distance(half, y) - m).max(0.0);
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
        if lo > hi - PRESS_THICK {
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

/// The face piece's flattening: the half-width across the axis and the
/// heights of the box it flattens under.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Flatten {
    pub half: f64,
    pub top: f64,
    pub bottom: f64,
}

impl Flatten {
    /// The share of the flattening at `half` across and height `y`: whole
    /// in the box, fading to none [`FLAT_MARGIN`] beyond it.
    fn weight(&self, half: f64, y: f64) -> f64 {
        let dx = (half - self.half).max(0.0);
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
}

/// A piece as built: its mesh in toy space and what its knitting needs.
#[derive(Clone, Debug)]
pub(super) struct Built {
    pub mesh: Mesh,
    pub section: Section,
    pub profile: Profile,
    /// The half-width of the round each 3D row lies on, from the crown.
    pub row_radii: Vec<f64>,
}

/// Builds `piece` in `space`.
pub(super) fn build(
    space: &Space,
    profile: Profile,
    section: Section,
    flatten: Option<Flatten>,
    press: Option<&Press>,
    fineness: Fineness,
    row_height: f64,
) -> Result<Built, MeshError> {
    let points = &profile.points;
    if points.len() < 3 {
        return Err(MeshError::TooFewPoints { needed: 3 });
    }
    let length = profile.length();
    let rings_n = ((length / fineness.ring_step).round() as usize).clamp(10, 72);
    let widest = points.iter().map(|p| p.1).fold(0.0, f64::max);
    let around = ellipse_perimeter(widest, 0.5 * (section.front + section.back) * widest);
    let n = 4 * ((around / (4.0 * fineness.column_step)).round() as usize).clamp(6, 24);
    let table = columns(n);
    // The outline resampled at even steps of its length.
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
    let samples: Vec<(f64, f64)> = (0..=rings_n)
        .map(|k| at(length * k as f64 / rings_n as f64))
        .collect();
    // Rows along the front's middle line, from the crown.
    let mut front_along = vec![0.0];
    for w in samples.windows(2) {
        let (dy, dz) = (w[1].0 - w[0].0, section.front * (w[1].1 - w[0].1));
        front_along.push(front_along[front_along.len() - 1] + (dy * dy + dz * dz).sqrt());
    }
    let mut rings = Vec::with_capacity(samples.len());
    for (k, &(y, a)) in samples.iter().enumerate() {
        let centre = space.at(space.axis, y, section.zoff);
        let row = front_along[k] / row_height;
        let perimeter = ellipse_perimeter(a, 0.5 * (section.front + section.back) * a) / row_height;
        let shape = if k == 0 || k == rings_n || a <= 0.0 {
            Shape::Pole(centre)
        } else {
            let mut ring = loop_of(
                centre,
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [a, section.front * a, section.back * a],
                section.full,
                &table,
            );
            for (p, &[_, c]) in ring.iter_mut().zip(&table) {
                let half = p[0].abs();
                if let Some(f) = flatten {
                    if c > 0.0 {
                        // Faded out toward the rim, so the side keeps its
                        // round and the front never folds over it.
                        let w = f.weight(half, y) * smoothstep(0.0, 0.5, c);
                        let foremost = section.zoff + section.front * a;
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
    })
}
