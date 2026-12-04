//! The edges of closed rings, bucketed so that the distance to them and
//! the winding round a point cost only the edges nearby.

/// How wide each bucket is, in canvas units.
const STEP: f64 = 8.0;

/// The edges of one or more closed rings in the plane.
pub(crate) struct Edges {
    edges: Vec<([f64; 2], [f64; 2])>,
    /// The distance beyond which [`Self::distance`] stops looking.
    reach: f64,
    x0: f64,
    y0: f64,
    nx: usize,
    ny: usize,
    /// For each square bucket, the edges within `reach` of some point of it.
    near: Vec<Vec<u32>>,
    /// For each horizontal band, the edges whose height range meets it.
    rows: Vec<Vec<u32>>,
}

impl Edges {
    /// The edges of `rings`, each ring closed back to its first point,
    /// ready for distances up to `reach`.
    pub fn new<'a>(rings: impl IntoIterator<Item = &'a [(f64, f64)]>, reach: f64) -> Self {
        let mut edges = Vec::new();
        for ring in rings {
            for i in 0..ring.len() {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                if a != b {
                    edges.push(([a.0, a.1], [b.0, b.1]));
                }
            }
        }
        let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
        let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for (a, b) in &edges {
            x0 = x0.min(a[0]).min(b[0]);
            y0 = y0.min(a[1]).min(b[1]);
            x1 = x1.max(a[0]).max(b[0]);
            y1 = y1.max(a[1]).max(b[1]);
        }
        let (x0, y0) = (x0 - reach, y0 - reach);
        let nx = ((x1 + reach - x0) / STEP).floor() as usize + 1;
        let ny = ((y1 + reach - y0) / STEP).floor() as usize + 1;
        let mut near = vec![Vec::new(); nx * ny];
        let mut rows = vec![Vec::new(); ny];
        let cell =
            |v: f64, origin: f64, n: usize| (((v - origin) / STEP).floor() as usize).min(n - 1);
        for (e, (a, b)) in edges.iter().enumerate() {
            let (lo_x, hi_x) = (a[0].min(b[0]), a[0].max(b[0]));
            let (lo_y, hi_y) = (a[1].min(b[1]), a[1].max(b[1]));
            for j in cell(lo_y - reach, y0, ny)..=cell(hi_y + reach, y0, ny) {
                for i in cell(lo_x - reach, x0, nx)..=cell(hi_x + reach, x0, nx) {
                    near[j * nx + i].push(e as u32);
                }
            }
            for row in &mut rows[cell(lo_y, y0, ny)..=cell(hi_y, y0, ny)] {
                row.push(e as u32);
            }
        }
        Self {
            edges,
            reach,
            x0,
            y0,
            nx,
            ny,
            near,
            rows,
        }
    }

    /// The bucket index along one axis, or `None` outside the buckets.
    fn index(v: f64, origin: f64, n: usize) -> Option<usize> {
        let k = ((v - origin) / STEP).floor();
        (k >= 0.0 && k < n as f64).then_some(k as usize)
    }

    /// The distance from `p` to the nearest edge, or the reach when every
    /// edge is farther.
    pub fn distance(&self, p: [f64; 2]) -> f64 {
        let (Some(i), Some(j)) = (
            Self::index(p[0], self.x0, self.nx),
            Self::index(p[1], self.y0, self.ny),
        ) else {
            return self.reach;
        };
        self.near[j * self.nx + i]
            .iter()
            .map(|e| {
                let (a, b) = self.edges[*e as usize];
                segment_distance(p, a, b)
            })
            .fold(self.reach, f64::min)
    }

    /// How many times the rings wind round `p`, counted as
    /// [`crate::mesh::Region::winding`] counts them.
    pub fn winding(&self, p: [f64; 2]) -> i32 {
        let Some(j) = Self::index(p[1], self.y0, self.ny) else {
            return 0;
        };
        let mut winding = 0;
        for e in &self.rows[j] {
            let (a, b) = self.edges[*e as usize];
            let orient = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
            if a[1] <= p[1] && p[1] < b[1] && orient > 0.0 {
                winding += 1;
            } else if b[1] <= p[1] && p[1] < a[1] && orient < 0.0 {
                winding -= 1;
            }
        }
        winding
    }

    /// Whether `p` is filled under the non-zero rule.
    pub fn contains(&self, p: [f64; 2]) -> bool {
        self.winding(p) != 0
    }

    /// The distance from `p` to the nearest edge, up to the reach, positive
    /// inside and negative outside.
    pub fn signed(&self, p: [f64; 2]) -> f64 {
        let d = self.distance(p);
        if self.contains(p) {
            d
        } else {
            -d
        }
    }
}

/// The distance from `p` to the segment from `a` to `b`.
pub(crate) fn segment_distance(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [p[0] - a[0], p[1] - a[1]];
    let l = ab[0] * ab[0] + ab[1] * ab[1];
    let along = if l > 0.0 {
        ((ap[0] * ab[0] + ap[1] * ab[1]) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let d = [ap[0] - along * ab[0], ap[1] - along * ab[1]];
    (d[0] * d[0] + d[1] * d[1]).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Region;

    /// The bucketed queries agree with the region's own on a ring that
    /// crosses itself.
    #[test]
    fn the_buckets_answer_as_the_whole_ring_does() {
        let ring = [
            (40.0, 40.0),
            (200.0, 60.0),
            (60.0, 200.0),
            (120.0, 20.0),
            (180.0, 190.0),
        ];
        let edges = Edges::new([&ring[..]], 30.0);
        let region = Region::new(&[ring.iter().map(|&(x, y)| [x, y]).collect()]).expect("a region");
        for j in 0..60 {
            for i in 0..60 {
                let p = [f64::from(i) * 4.1, f64::from(j) * 3.9];
                assert_eq!(edges.winding(p), region.winding(p), "{p:?}");
                let d = region.distance_to_outline(p);
                assert_eq!(edges.distance(p), d.min(30.0), "{p:?}");
            }
        }
    }
}
