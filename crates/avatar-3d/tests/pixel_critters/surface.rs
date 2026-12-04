//! Each anatomical part is a closed, outward surface before merging, and
//! merging covers that surface exactly.

use std::collections::HashMap;

use avatar_3d::mesh::Direction;
use avatar_3d::pixel_critters::{extension, outward, Shape};

use crate::support::{cases, models, quads, shapes, step};

/// Whether voxel `v` belongs to part `a`'s solid: its voxels and its cap.
fn holds(shape: &Shape, a: usize, v: [i32; 3]) -> bool {
    shape.at(v) == Some(a) || shape.cap_at(v) == Some(a)
}

/// The corners of the unit face of voxel `v` facing `d`, counter-clockwise
/// seen from outside, in a right-handed frame (x, −y, z).
fn corners(v: [i32; 3], d: Direction) -> [[i32; 3]; 4] {
    let (x, y, z) = (v[0], -v[1] - 1, v[2]);
    let (ex, ey, ez) = ([1, 0, 0], [0, 1, 0], [0, 0, 1]);
    let (a, e1, e2) = match d {
        Direction::Front => ([x, y, z + 1], ex, ey),
        Direction::Back => ([x, y, z], ey, ex),
        Direction::Right => ([x + 1, y, z], ey, ez),
        Direction::Left => ([x, y, z], ez, ey),
        Direction::Top => ([x, y + 1, z], ez, ex),
        Direction::Underside => ([x, y, z], ex, ez),
    };
    let add = |p: [i32; 3], q: [i32; 3]| [p[0] + q[0], p[1] + q[1], p[2] + q[2]];
    [a, add(a, e1), add(add(a, e1), e2), add(a, e2)]
}

/// Before merging, each anatomical part's unit faces (its own and the face
/// quads credited to it) are exactly the faces of its solid that meet no
/// voxel of the solid, facing out of it, and every directed edge among
/// them is matched by its reverse: a closed, outward surface.
#[test]
fn each_part_s_unit_faces_form_a_closed_outward_surface() {
    for (case, shape) in cases().iter().zip(shapes()) {
        let mut want: Vec<(usize, [i32; 3], Direction)> = Vec::new();
        for &(v, a) in shape.voxels.iter().chain(&shape.caps) {
            for d in Direction::ALL {
                if !holds(shape, a, step(v, outward(d))) {
                    want.push((a, v, d));
                }
            }
        }
        let mut got: Vec<(usize, [i32; 3], Direction)> = shape
            .faces
            .iter()
            .map(|f| (f.part, f.voxel, f.direction))
            .collect();
        let key = |f: &(usize, [i32; 3], Direction)| (f.0, f.1, f.2.index());
        want.sort_by_key(key);
        got.sort_by_key(key);
        assert_eq!(got, want, "{}: the unit faces", case.label);
        for f in &shape.faces {
            if f.face {
                assert_eq!(f.direction, Direction::Front, "{}", case.label);
                assert!(!f.cap, "{}", case.label);
            }
        }
        let mut edges: HashMap<(usize, [i32; 3], [i32; 3]), i32> = HashMap::new();
        for &(a, v, d) in &got {
            let c = corners(v, d);
            for k in 0..4 {
                *edges.entry((a, c[k], c[(k + 1) % 4])).or_default() += 1;
            }
        }
        for (&(a, p, q), &n) in &edges {
            let back = edges.get(&(a, q, p)).copied().unwrap_or(0);
            assert_eq!(n, back, "{}: part {a} edge {p:?} to {q:?}", case.label);
        }
    }
}

/// Each merged quad's edge is a step along its whole length or nowhere,
/// as each unit face along it says, and no edge inside a quad is a step: a
/// face the critter shows meets another shown face in its plane facing its
/// way at no step, whatever part that belongs to, and a face hidden at
/// rest is judged within its own part's solid.
#[test]
fn each_quad_edge_is_a_step_along_its_whole_length_or_nowhere() {
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        let ext = extension(model);
        for quad in quads(model) {
            let corner = model.parts[quad.part]
                .mesh
                .pixel_finish
                .as_ref()
                .expect("the pixel finish")[quad.first];
            let first = quad.voxels[0];
            let a =
                ext.part_of[quad.part].unwrap_or_else(|| shape.at(first).expect("a face voxel"));
            let out = outward(quad.direction);
            let (u, v) = match quad.direction {
                Direction::Front | Direction::Back => ([1, 0, 0], [0, -1, 0]),
                Direction::Top | Direction::Underside => ([1, 0, 0], [0, 0, 1]),
                Direction::Right | Direction::Left => ([0, 0, 1], [0, -1, 0]),
            };
            let neg = |s: [i32; 3]| s.map(|x| -x);
            for &w in &quad.voxels {
                let cap = shape.at(w) != Some(a);
                let shown = !cap && shape.at(step(w, out)).is_none();
                for (k, t) in [neg(u), u, neg(v), v].into_iter().enumerate() {
                    let n = step(w, t);
                    let flush = if shown {
                        shape.at(n).is_some() && shape.at(step(n, out)).is_none()
                    } else {
                        holds(shape, a, n) && !holds(shape, a, step(n, out))
                    };
                    if quad.voxels.contains(&n) {
                        assert!(flush, "{}: a step inside a quad at {w:?}", case.label);
                    } else {
                        assert_eq!(!flush, corner.steps[k], "{}: edge {k} at {w:?}", case.label);
                    }
                }
            }
        }
    }
}

/// After merging, every unit face a part shows other than a cap's is
/// covered by exactly one quad of the same direction, of that part or of
/// the face, and no quad covers a face hidden inside the part. Every
/// triangle winds round its quad's outward normal.
#[test]
fn merged_quads_cover_each_part_s_surface_exactly_once() {
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        let ext = extension(model);
        let mut cover: HashMap<([i32; 3], usize), usize> = HashMap::new();
        for quad in quads(model) {
            let first = quad.voxels[0];
            let owner = ext.part_of[quad.part];
            let cap =
                owner.is_some_and(|a| shape.cap_at(first) == Some(a) && shape.at(first) != Some(a));
            for &v in &quad.voxels {
                match owner {
                    Some(a) => assert!(
                        holds(shape, a, v),
                        "{}: quad of part {a} at {v:?}",
                        case.label
                    ),
                    None => assert!(
                        shape.face_of[(v[1] * 24 + v[0]) as usize].is_some(),
                        "{}",
                        case.label
                    ),
                }
                if cap {
                    assert!(
                        shape.at(v) != owner,
                        "{}: a cap quad covers only cap faces",
                        case.label
                    );
                    continue;
                }
                *cover.entry((v, quad.direction.index())).or_default() += 1;
            }
            let mesh = &model.parts[quad.part].mesh;
            let n = quad.direction.normal();
            for t in &mesh.triangles {
                if (t[0] as usize) < quad.first || t[0] as usize >= quad.first + 4 {
                    continue;
                }
                let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
                let (u, w) = (
                    [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
                    [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
                );
                let cross = [
                    u[1] * w[2] - u[2] * w[1],
                    u[2] * w[0] - u[0] * w[2],
                    u[0] * w[1] - u[1] * w[0],
                ];
                assert!(
                    cross[0] * n[0] + cross[1] * n[1] + cross[2] * n[2] > 0.0,
                    "{}: winding",
                    case.label
                );
            }
        }
        for &(v, a) in &shape.voxels {
            for d in Direction::ALL {
                let n = cover.get(&(v, d.index())).copied().unwrap_or(0);
                let shown = !holds(shape, a, step(v, outward(d)));
                assert_eq!(
                    n,
                    usize::from(shown),
                    "{}: part {a} voxel {v:?} {d:?}",
                    case.label
                );
            }
        }
    }
}
