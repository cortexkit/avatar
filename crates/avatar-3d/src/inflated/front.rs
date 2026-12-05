//! The front of one or more meshes seen along z, and the back of one seen
//! along −z: at a plane point, how far toward the viewer (or away from
//! it) the surface reaches there. A type lays parts drawn on or in front
//! of its body on the body's front, and tucks parts drawn behind it under
//! its back.

use crate::mesh::Mesh;

/// The front of one or more meshes seen along z: at a plane point, the
/// largest z where a triangle facing the front covers it. Triangles are
/// kept in square buckets so that a point looks only at those nearby.
pub(crate) struct Front {
    triangles: Vec<[[f64; 3]; 3]>,
    x0: f64,
    y0: f64,
    nx: usize,
    ny: usize,
    buckets: Vec<Vec<u32>>,
}

/// The edge of a [`Front`]'s buckets, in canvas units.
const BUCKET: f64 = 4.0;

impl Front {
    /// The front of nothing over the box `[x0, y0, x1, y1]`, which every
    /// mesh added and every point asked about should lie in; a triangle or
    /// point outside it is held at its edge buckets.
    pub fn new(b: [f64; 4]) -> Self {
        let nx = ((b[2] - b[0]) / BUCKET).ceil().max(1.0) as usize;
        let ny = ((b[3] - b[1]) / BUCKET).ceil().max(1.0) as usize;
        Self {
            triangles: Vec::new(),
            x0: b[0],
            y0: b[1],
            nx,
            ny,
            buckets: vec![Vec::new(); nx * ny],
        }
    }

    fn cell(&self, v: f64, origin: f64, n: usize) -> usize {
        (((v - origin) / BUCKET).floor().max(0.0) as usize).min(n - 1)
    }

    /// Adds the triangles of `mesh` that face the front.
    pub fn add(&mut self, mesh: &Mesh) {
        for t in &mesh.triangles {
            let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            // A triangle facing the front has a positive signed area in
            // (x, y), its normal's z being positive.
            if area <= 0.0 {
                continue;
            }
            let index = self.triangles.len() as u32;
            self.triangles.push([a, b, c]);
            let (lx, hx) = (a[0].min(b[0]).min(c[0]), a[0].max(b[0]).max(c[0]));
            let (ly, hy) = (a[1].min(b[1]).min(c[1]), a[1].max(b[1]).max(c[1]));
            for j in self.cell(ly, self.y0, self.ny)..=self.cell(hy, self.y0, self.ny) {
                for i in self.cell(lx, self.x0, self.nx)..=self.cell(hx, self.x0, self.nx) {
                    self.buckets[j * self.nx + i].push(index);
                }
            }
        }
    }

    /// The front's z at plane point `p`, or `None` where nothing covers it.
    pub fn at(&self, p: [f64; 2]) -> Option<f64> {
        let i = self.cell(p[0], self.x0, self.nx);
        let j = self.cell(p[1], self.y0, self.ny);
        let mut best: Option<f64> = None;
        for &t in &self.buckets[j * self.nx + i] {
            let [a, b, c] = self.triangles[t as usize];
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            let wa = ((b[0] - p[0]) * (c[1] - p[1]) - (b[1] - p[1]) * (c[0] - p[0])) / area;
            let wb = ((c[0] - p[0]) * (a[1] - p[1]) - (c[1] - p[1]) * (a[0] - p[0])) / area;
            let wc = 1.0 - wa - wb;
            if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                continue;
            }
            let z = wa * a[2] + wb * b[2] + wc * c[2];
            if best.is_none_or(|v| z > v) {
                best = Some(z);
            }
        }
        best
    }

    /// The corner of a front-facing triangle nearest plane point `p`, or
    /// `None` for a front of nothing.
    pub fn nearest(&self, p: [f64; 2]) -> Option<[f64; 2]> {
        let d = |q: [f64; 3]| (q[0] - p[0]) * (q[0] - p[0]) + (q[1] - p[1]) * (q[1] - p[1]);
        self.triangles
            .iter()
            .flatten()
            .min_by(|a, b| d(**a).total_cmp(&d(**b)))
            .map(|q| [q[0], q[1]])
    }
}

/// The back of `mesh` seen along −z, as a front of the mesh turned over:
/// at a plane point, `at` gives minus the least z where a triangle facing
/// the back covers it.
pub(crate) fn back_of(mesh: &Mesh, bounds: [f64; 4]) -> Front {
    let mut turned = mesh.clone();
    for p in &mut turned.positions {
        p[2] = -p[2];
    }
    for t in &mut turned.triangles {
        t.swap(1, 2);
    }
    let mut back = Front::new(bounds);
    back.add(&turned);
    back
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A front sees the nearest of two stacked squares, and nothing beside
    /// them.
    #[test]
    fn a_front_sees_the_nearest_triangle() {
        let square = |z: f64| Mesh {
            positions: vec![
                [0.0, 0.0, z],
                [10.0, 0.0, z],
                [10.0, 10.0, z],
                [0.0, 10.0, z],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            projection: vec![[0.0, 0.0]; 4],
            // Facing +z, the viewer.
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            textured_front: vec![true; 2],
            pixel_finish: None,
            knit: None,
        };
        let mut front = Front::new([0.0, 0.0, 20.0, 20.0]);
        front.add(&square(1.0));
        front.add(&square(3.0));
        assert_eq!(front.at([5.0, 5.0]), Some(3.0));
        assert_eq!(front.at([15.0, 15.0]), None);
    }
}
