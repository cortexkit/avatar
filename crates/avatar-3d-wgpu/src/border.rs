//! Where the border round a creature runs: the way each vertex of a part
//! moves outward to make the enlarged copy whose far side shows round the
//! part as its border.
//!
//! The copy must stay closed where faces meet at a crease, so every vertex
//! at one place moves the same way, whatever its own normal; and the border
//! must be as wide beside a sharp edge as beside a round one, so the vertex
//! moves far enough that each face meeting there moves out by the whole
//! width.

use std::collections::HashMap;

use avatar_3d::mesh::Mesh;
use avatar_3d::motion::math::{add, cross, dot, length, scale, sub, V3};
use avatar_svg::wild::math::atan2;

/// The furthest a vertex moves, in border widths: at a point so sharp that
/// its faces would need it to move further, the border is cut short.
pub const FARTHEST: f64 = 3.0;

/// For each vertex of `mesh`, how it moves outward for a border one unit
/// wide: along the average of the normals of the faces that meet at its
/// place in the mesh, each weighted by its angle there so that how a face
/// is cut into triangles doesn't matter, and far enough that each of those
/// faces moves out by one unit, though at most [`FARTHEST`] units.
pub fn pushes(mesh: &Mesh) -> Vec<V3> {
    // Vertices at one place, which a crease splits, share an index.
    let mut places: HashMap<[u64; 3], usize> = HashMap::with_capacity(mesh.positions.len());
    let place: Vec<usize> = mesh
        .positions
        .iter()
        .map(|p| {
            let next = places.len();
            *places.entry(p.map(|v| (v + 0.0).to_bits())).or_insert(next)
        })
        .collect();
    let faces: Vec<Option<V3>> = mesh
        .triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
            let n = cross(sub(b, a), sub(c, a));
            let l = length(n);
            (l > 0.0).then(|| scale(n, 1.0 / l))
        })
        .collect();
    let mut sums = vec![[0.0; 3]; places.len()];
    for (t, n) in mesh.triangles.iter().zip(&faces) {
        let Some(n) = n else { continue };
        for k in 0..3 {
            let [at, next, last] = [0, 1, 2].map(|j| mesh.positions[t[(k + j) % 3] as usize]);
            let (u, v) = (sub(next, at), sub(last, at));
            let angle = atan2(length(cross(u, v)), dot(u, v));
            let sum = &mut sums[place[t[k] as usize]];
            *sum = add(*sum, scale(*n, angle));
        }
    }
    let ways: Vec<Option<V3>> = sums
        .iter()
        .map(|s| {
            let l = length(*s);
            // The faces of a sheet folded flat cancel out.
            (l > 1e-9).then(|| scale(*s, 1.0 / l))
        })
        .collect();
    // How much of the least a face there gains from one unit's move.
    let mut gains = vec![1.0_f64; places.len()];
    for (t, n) in mesh.triangles.iter().zip(&faces) {
        let Some(n) = n else { continue };
        for v in t {
            let i = place[*v as usize];
            if let Some(way) = ways[i] {
                gains[i] = gains[i].min(dot(way, *n));
            }
        }
    }
    place
        .iter()
        .zip(&mesh.normals)
        .map(|(&i, normal)| match ways[i] {
            Some(way) => scale(way, 1.0 / gains[i].max(1.0 / FARTHEST)),
            None => *normal,
        })
        .collect()
}

/// [`pushes`]' vector as the vertex buffer holds it: three signed 16-bit
/// shares of [`FARTHEST`], and a zero.
pub(crate) fn packed(push: V3) -> [i16; 4] {
    let [x, y, z] = push.map(|v| {
        (v / FARTHEST * f64::from(i16::MAX))
            .round()
            .clamp(-32_767.0, 32_767.0) as i16
    });
    [x, y, z, 0]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cube of edge 2 about the origin, its faces split at every edge and
    /// each cut into two triangles, wound outward.
    fn cube() -> Mesh {
        let (mut positions, mut normals, mut triangles) = (Vec::new(), Vec::new(), Vec::new());
        for axis in 0..3 {
            for side in [-1.0, 1.0] {
                let mut n = [0.0; 3];
                n[axis] = side;
                let mut u = [0.0; 3];
                u[(axis + 1) % 3] = 1.0;
                let v = cross(n, u);
                let first = positions.len() as u32;
                for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    positions.push(add(n, add(scale(u, a), scale(v, b))));
                    normals.push(n);
                }
                triangles.push([first, first + 1, first + 2]);
                triangles.push([first, first + 2, first + 3]);
            }
        }
        Mesh {
            projection: positions.iter().map(|p| [p[0], -p[1]]).collect(),
            textured_front: vec![false; triangles.len()],
            positions,
            normals,
            triangles,
            pixel_finish: None,
            knit: None,
        }
    }

    /// Every corner of a cube moves out along its diagonal until each of the
    /// three faces there has moved by one unit, whichever face's vertex it
    /// is and however the faces are cut into triangles.
    #[test]
    fn a_cube_grows_by_one_unit_on_every_side() {
        let mesh = cube();
        for (p, d) in mesh.positions.iter().zip(pushes(&mesh)) {
            for k in 0..3 {
                assert!((d[k] - p[k]).abs() < 1e-6, "{p:?} moves by {d:?}");
            }
        }
    }

    /// A needle's tip moves no further than the cap.
    #[test]
    fn a_sharp_tip_moves_at_most_three_widths() {
        let mut mesh = cube();
        for p in &mut mesh.positions {
            // The top closes to a point far above the base.
            if p[1] > 0.0 {
                *p = [0.0, 40.0, 0.0];
            }
        }
        for (p, d) in mesh.positions.iter().zip(pushes(&mesh)) {
            let far = length(d);
            assert!(far <= FARTHEST + 1e-9, "{p:?} moves by {far}");
            if p[1] > 1.0 {
                assert!(d[1] > 0.0, "the tip moves up: {d:?}");
            }
        }
    }

    #[test]
    fn the_packed_push_keeps_its_length_to_a_thousandth() {
        let push = [0.3, -2.9, 0.05];
        let back = packed(push).map(|v| f64::from(v) / 32_767.0 * FARTHEST);
        for k in 0..3 {
            assert!((back[k] - push[k]).abs() < 1e-3);
        }
    }
}
