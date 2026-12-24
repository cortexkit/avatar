//! Where the border round a creature runs: the way each vertex of a part
//! moves outward to make the enlarged copy whose far side shows round the
//! part as its border.
//!
//! The copy must stay closed where faces meet at a crease, so every vertex
//! at one place moves the same way, whatever its own normal; and the border
//! must be as wide beside a box's edge as beside a round one, so the vertex
//! moves far enough that each face meeting there moves out by the whole
//! width.

use std::collections::HashMap;

use avatar_3d::mesh::Mesh;
use avatar_3d::motion::math::{add, cross, dot, length, scale, sub, V3};
use avatar_svg::wild::math::atan2;

/// The furthest a vertex moves, in border widths: about the square root of
/// 3, as a cube's corner does.
pub const FARTHEST: f64 = 1.75;

/// How far a vertex moves along its way outward, in border widths, when
/// one unit along it moves the slowest of the faces there out by `gain`.
///
/// Up to a cube's corner, where the gain is `1 / √3`, it moves far enough
/// for every face to move out by the whole width. At a sharper edge, such
/// as a leaf's rim, where front and back almost meet, that would take many
/// widths, and the border, which shows as wide as the rim moves, would be a
/// band round the leaf. There the faces are let fall short, and the thinner
/// the rim the nearer it moves to one width.
fn distance(gain: f64) -> f64 {
    let root = 3.0_f64.sqrt();
    if gain * root >= 1.0 {
        1.0 / gain
    } else {
        1.0 + (root - 1.0) * (gain * root).max(0.0)
    }
}

/// For each vertex of `mesh`, how it moves outward for a border one unit
/// wide: along the average of the normals of the faces that meet at its
/// place in the mesh, each weighted by its angle there so that how a face
/// is cut into triangles doesn't matter, and far enough that each of those
/// faces moves out by one unit, though less at a sharp rim
/// ([`FARTHEST`]).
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
    // How far one unit's move takes the slowest face there outward.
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
            Some(way) => scale(way, distance(gains[i])),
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

    /// A wedge's thin rim moves out by little more than one width however
    /// sharp it is, so that a leaf's border is as wide as a body's.
    #[test]
    fn a_thin_rim_moves_little_more_than_one_width() {
        for thin in [0.3, 0.1, 0.01] {
            let mut mesh = cube();
            for p in &mut mesh.positions {
                // The cube's top edge pair closes to a rim along x.
                if p[1] > 0.0 {
                    p[2] = 0.0;
                } else {
                    p[2] *= 2.0 * thin;
                }
            }
            for (p, d) in mesh.positions.iter().zip(pushes(&mesh)) {
                let far = length(d);
                assert!(far <= FARTHEST, "{p:?} moves by {far}");
                if p[1] > 0.0 {
                    assert!(d[1] > 0.0, "the rim moves up: {d:?}");
                }
            }
        }
        assert!(distance(0.1) < 1.15 && distance(0.0) == 1.0);
        assert!((distance(0.577) - distance(0.578)).abs() < 0.01, "no step");
    }

    #[test]
    fn the_packed_push_keeps_its_length_to_a_thousandth() {
        let push = [0.3, -1.7, 0.05];
        let back = packed(push).map(|v| f64::from(v) / 32_767.0 * FARTHEST);
        for k in 0..3 {
            assert!((back[k] - push[k]).abs() < 1e-3);
        }
    }
}
