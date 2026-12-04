//! Filled regions of the plane: closed rings filled under the non-zero
//! winding rule, as a 2D drawing fills a path that may cross itself.

use super::{dot2, orient, sub2, MeshError};

/// A filled region of the plane: one or more closed rings, filled wherever
/// their winding number is not zero.
///
/// Unlike an [`Outline`](super::Outline), rings may cross or touch
/// themselves and each other and may wind either way. Where the rings wind
/// round a point twice, as inside a loop an outline makes in the direction
/// it already turns, the point is filled. Where they wind round it to zero,
/// as inside a ring that cuts a hole out of another by winding the other
/// way, it is not, and the region has a hole there.
///
/// The accepted domain: at least one ring, each of at least three finite
/// points. A ring's last point joins its first. A point equal to the one
/// before it adds an edge of no length, which changes nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    rings: Vec<Vec<[f64; 2]>>,
}

impl Region {
    /// Checks the rings; see the type's documentation.
    pub fn new(rings: &[Vec<[f64; 2]>]) -> Result<Self, MeshError> {
        if rings.is_empty() {
            return Err(MeshError::TooFewPoints { needed: 3 });
        }
        for ring in rings {
            if ring.iter().flatten().any(|v| !v.is_finite()) {
                return Err(MeshError::NonFinite);
            }
            if ring.len() < 3 {
                return Err(MeshError::TooFewPoints { needed: 3 });
            }
        }
        Ok(Self {
            rings: rings.to_vec(),
        })
    }

    /// The rings as given.
    pub fn rings(&self) -> &[Vec<[f64; 2]>] {
        &self.rings
    }

    /// How many times the rings wind round `p`, counter-clockwise (x right,
    /// y up) counting positive. A point on an edge may count either way.
    pub fn winding(&self, p: [f64; 2]) -> i32 {
        let mut winding = 0;
        for (a, b) in self.edges() {
            if a[1] <= p[1] && p[1] < b[1] && orient(a, b, p) > 0.0 {
                winding += 1;
            } else if b[1] <= p[1] && p[1] < a[1] && orient(a, b, p) < 0.0 {
                winding -= 1;
            }
        }
        winding
    }

    /// Whether `p` is filled: its winding number is not zero.
    pub fn contains(&self, p: [f64; 2]) -> bool {
        self.winding(p) != 0
    }

    /// The distance from `p` to the nearest edge of any ring.
    pub fn distance_to_outline(&self, p: [f64; 2]) -> f64 {
        self.edges()
            .map(|(a, b)| segment_distance(p, a, b))
            .fold(f64::INFINITY, f64::min)
    }

    /// Every edge of every ring with a length, each ring closed back to its
    /// first point.
    pub(super) fn edges(&self) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
        self.rings.iter().flat_map(|ring| {
            (0..ring.len())
                .map(move |i| (ring[i], ring[(i + 1) % ring.len()]))
                .filter(|(a, b)| a != b)
        })
    }

    /// The smallest box holding every ring point: least x, least y,
    /// greatest x, greatest y.
    pub(super) fn bounds(&self) -> [f64; 4] {
        let mut b = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for p in self.rings.iter().flatten() {
            b = [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ];
        }
        b
    }

    /// The filled stretches of the line at height `y`, as (start, end) x
    /// pairs from left to right.
    pub(super) fn spans_across(&self, y: f64) -> Vec<[f64; 2]> {
        let crossings = self.edges().filter_map(|(a, b)| {
            let up = a[1] <= y && y < b[1];
            let down = b[1] <= y && y < a[1];
            (up || down).then(|| {
                let x = a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                (x, if up { 1 } else { -1 })
            })
        });
        spans(crossings.collect())
    }

    /// The filled stretches of the vertical line at `x`, as (start, end) y
    /// pairs from the least y.
    pub(super) fn spans_down(&self, x: f64) -> Vec<[f64; 2]> {
        let crossings = self.edges().filter_map(|(a, b)| {
            let right = a[0] <= x && x < b[0];
            let left = b[0] <= x && x < a[0];
            (right || left).then(|| {
                let y = a[1] + (x - a[0]) * (b[1] - a[1]) / (b[0] - a[0]);
                (y, if right { 1 } else { -1 })
            })
        });
        spans(crossings.collect())
    }
}

/// The stretches of a line where the winding number is not zero, from the
/// points where edges cross the line and the winding each crossing adds.
/// Crossings at the same place are taken together, so a ring that doubles
/// back along itself leaves no gap of no length.
fn spans(mut crossings: Vec<(f64, i32)>) -> Vec<[f64; 2]> {
    crossings.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut out = Vec::new();
    let mut winding = 0;
    let mut start = 0.0;
    let mut i = 0;
    while i < crossings.len() {
        let at = crossings[i].0;
        let mut change = 0;
        while i < crossings.len() && crossings[i].0 == at {
            change += crossings[i].1;
            i += 1;
        }
        let before = winding;
        winding += change;
        if before == 0 && winding != 0 {
            start = at;
        } else if before != 0 && winding == 0 {
            out.push([start, at]);
        }
    }
    out
}

/// The distance from `p` to the segment from `a` to `b`.
pub(super) fn segment_distance(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = sub2(b, a);
    let ap = sub2(p, a);
    let along = (dot2(ap, ab) / dot2(ab, ab)).clamp(0.0, 1.0);
    let d = [ap[0] - along * ab[0], ap[1] - along * ab[1]];
    dot2(d, d).sqrt()
}
