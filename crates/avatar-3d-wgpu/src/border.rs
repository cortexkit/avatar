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

/// The most half thickness a vertex carries, in border widths: past it a
/// part is thick enough that the depth of its border hardly matters.
pub const THICKEST: f64 = 6.0;

/// How one vertex of a part makes its border.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Push {
    /// How it moves outward for a border one unit wide: along the average of
    /// the normals of the faces that meet at its place in the part, each
    /// weighted by its angle there so that how a face is cut into triangles
    /// doesn't matter, and far enough that each of those faces moves out by
    /// one unit, though less at a sharp rim ([`FARTHEST`]).
    pub outward: V3,
    /// Half of how thick the part is under the vertex, in model units, at
    /// most [`THICKEST`] border widths.
    ///
    /// Seen from the front the border of a round arm is a strip of the far
    /// side of its enlarged copy, which curves away behind the arm: its
    /// outer edge lies as deep as the arm's middle, and where it meets the
    /// arm it lies much deeper. A leaf that touches the arm would come
    /// between the two and leave a hairline beside the arm. Drawn half a
    /// thickness nearer where the copy faces away, the whole strip lies as
    /// deep as the arm's middle, and shows whole or not at all.
    ///
    /// 0 on an open solid, such as a cup: there the viewer sees the far wall
    /// from inside, and a copy brought nearer would come out in front of it
    /// and fill the cup.
    pub half: f64,
}

/// How each vertex of `mesh` makes the border of a part drawn `border` model
/// units wide.
pub fn pushes(mesh: &Mesh, border: f64) -> Vec<Push> {
    // Vertices at one place, which a crease splits, share an index.
    let mut places: HashMap<[u64; 3], usize> = HashMap::with_capacity(mesh.positions.len());
    let mut at: Vec<V3> = Vec::new();
    let place: Vec<usize> = mesh
        .positions
        .iter()
        .map(|p| {
            *places
                .entry(p.map(|v| (v + 0.0).to_bits()))
                .or_insert_with(|| {
                    at.push(*p);
                    at.len() - 1
                })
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
    let mut sums = vec![[0.0; 3]; at.len()];
    for (t, n) in mesh.triangles.iter().zip(&faces) {
        let Some(n) = n else { continue };
        for k in 0..3 {
            let [here, next, last] = [0, 1, 2].map(|j| mesh.positions[t[(k + j) % 3] as usize]);
            let (u, v) = (sub(next, here), sub(last, here));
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
    let mut gains = vec![1.0_f64; at.len()];
    for (t, n) in mesh.triangles.iter().zip(&faces) {
        let Some(n) = n else { continue };
        for v in t {
            let i = place[*v as usize];
            if let Some(way) = ways[i] {
                gains[i] = gains[i].min(dot(way, *n));
            }
        }
    }
    let mut halves = halves(&at, &ways, THICKEST * border);
    let corners = mesh.triangles.iter().zip(&faces);
    let corners = corners.filter(|(_, n)| n.is_some());
    let corners = corners.map(|(t, _)| t.map(|v| place[v as usize]));
    for (half, open) in halves.iter_mut().zip(open_pieces(at.len(), corners)) {
        if open {
            *half = 0.0;
        }
    }
    place
        .iter()
        .zip(&mesh.normals)
        .map(|(&i, normal)| Push {
            outward: match ways[i] {
                Some(way) => scale(way, distance(gains[i])),
                None => *normal,
            },
            half: halves[i],
        })
        .collect()
}

/// Half of how thick a part is under each of its places `at`, whose ways
/// outward are `ways`: half the way inward to the nearest place on the
/// other side that lies more behind than beside, or `most` when there is
/// none within twice `most`.
fn halves(at: &[V3], ways: &[Option<V3>], most: f64) -> Vec<f64> {
    // The places by the cube they lie in, as wide as the search is far.
    let cube = |p: V3| p.map(|v| (v / (2.0 * most)).floor() as i32);
    let mut cubes: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
    for (i, p) in at.iter().enumerate() {
        cubes.entry(cube(*p)).or_default().push(i);
    }
    let mut out = vec![most; at.len()];
    for (i, way) in ways.iter().enumerate() {
        let Some(way) = way else { continue };
        let (p, c) = (at[i], cube(at[i]));
        let mut nearest = 2.0 * most;
        // What is straight behind lies in the cubes inward of this one.
        let steps = way.map(|w| {
            if w > 0.7 {
                -1..=0
            } else if w < -0.7 {
                0..=1
            } else {
                -1..=1
            }
        });
        for x in steps[0].clone() {
            for y in steps[1].clone() {
                for z in steps[2].clone() {
                    let Some(near) = cubes.get(&[c[0] + x, c[1] + y, c[2] + z]) else {
                        continue;
                    };
                    for &j in near {
                        let v = sub(p, at[j]);
                        let deep = dot(v, *way);
                        if deep <= 1e-6 || deep >= nearest {
                            continue;
                        }
                        // Two corners across a square-cornered plate from
                        // each other still face partly the same way (the dot
                        // product of their ways is a third) and lie partly
                        // beside each other (three times as far apart,
                        // squared, as straight behind). Both limits let such
                        // a pair count, with a little to spare.
                        let across = ways[j].is_some_and(|w| dot(w, *way) < 0.4);
                        if across && dot(v, v) <= 3.3 * deep * deep {
                            nearest = deep;
                        }
                    }
                }
            }
        }
        out[i] = 0.5 * nearest;
    }
    out
}

/// Which of `places` places lie on a connected piece of the surface
/// `triangles` that has a hole: an edge no other triangle runs along the
/// other way.
fn open_pieces(places: usize, triangles: impl Iterator<Item = [usize; 3]>) -> Vec<bool> {
    let mut piece: Vec<usize> = (0..places).collect();
    fn root(piece: &mut [usize], mut i: usize) -> usize {
        while piece[i] != i {
            piece[i] = piece[piece[i]];
            i = piece[i];
        }
        i
    }
    // How many more triangles run along an edge from its lower place to its
    // higher than back.
    let mut edges: HashMap<(usize, usize), i32> = HashMap::new();
    for t in triangles {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *edges.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
            let (a, b) = (root(&mut piece, a), root(&mut piece, b));
            piece[a] = b;
        }
    }
    let mut open = vec![false; places];
    for (&(a, _), &more) in &edges {
        if more != 0 {
            let r = root(&mut piece, a);
            open[r] = true;
        }
    }
    (0..places)
        .map(|i| {
            let r = root(&mut piece, i);
            open[r]
        })
        .collect()
}

/// A [`Push`] as the vertex buffer holds it for a border `border` model
/// units wide: the way outward as three signed 16-bit shares of
/// [`FARTHEST`], then the half thickness as a share of [`THICKEST`] border
/// widths.
pub(crate) fn packed(push: Push, border: f64) -> [i16; 4] {
    let share = |v: f64| (v * f64::from(i16::MAX)).round().clamp(-32_767.0, 32_767.0) as i16;
    let [x, y, z] = push.outward.map(|v| share(v / FARTHEST));
    [x, y, z, share(push.half / (THICKEST * border).max(1e-9))]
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
        for (p, push) in mesh.positions.iter().zip(pushes(&mesh, 1.0)) {
            let d = push.outward;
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
            for (p, push) in mesh.positions.iter().zip(pushes(&mesh, 1.0)) {
                let d = push.outward;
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

    /// A plate carries half its thickness, a block as much as a vertex may.
    #[test]
    fn a_plate_knows_how_thin_it_is() {
        let mut plate = cube();
        for p in &mut plate.positions {
            p[2] *= 0.1;
        }
        // Over an edge the way inward runs aslant, and through the plate it
        // is shorter by the slant.
        for push in pushes(&plate, 0.05) {
            assert!((0.05..=0.1).contains(&push.half), "{push:?}");
        }
        for push in pushes(&cube(), 0.05) {
            assert!((push.half - THICKEST * 0.05).abs() < 1e-9, "{push:?}");
        }
    }

    /// A cube without its top is a cup, whose border stays behind its walls,
    /// while a closed cube in the same part keeps its middle's depth.
    #[test]
    fn an_open_piece_carries_no_thickness() {
        let mut mesh = cube();
        let lid = |t: &[u32; 3]| t.iter().all(|&i| mesh.positions[i as usize][1] > 0.0);
        let cup: Vec<[u32; 3]> = mesh.triangles.iter().copied().filter(|t| !lid(t)).collect();
        assert_eq!(cup.len(), 10);
        let whole = cube();
        let first = mesh.positions.len() as u32;
        mesh.triangles = cup;
        mesh.triangles
            .extend(whole.triangles.iter().map(|t| t.map(|i| i + first)));
        let aside = whole.positions.iter().map(|p| add(*p, [5.0, 0.0, 0.0]));
        mesh.positions.extend(aside);
        mesh.normals.extend(&whole.normals);
        let pushes = pushes(&mesh, 0.05);
        let (cup, cube) = pushes.split_at(first as usize);
        // The lid's own four vertices have no triangle left, but lie at
        // places the walls share.
        assert!(cup.iter().all(|p| p.half == 0.0), "{cup:?}");
        assert!(cube.iter().all(|p| p.half > 0.0), "{cube:?}");
    }

    #[test]
    fn a_packed_push_keeps_its_values_to_a_thousandth() {
        let push = Push {
            outward: [0.3, -1.7, 0.05],
            half: 0.07,
        };
        let back = packed(push, 0.02).map(|v| f64::from(v) / 32_767.0);
        for k in 0..3 {
            assert!((back[k] * FARTHEST - push.outward[k]).abs() < 1e-3);
        }
        assert!((back[3] * THICKEST * 0.02 - push.half).abs() < 1e-3);
    }
}
