//! Each anatomical part is a closed, outward surface before merging, and
//! merging covers that surface exactly and leaves it closed.

use std::collections::{HashMap, HashSet};

use avatar_3d::mesh::Direction;
use avatar_3d::model::Skin;
use avatar_3d::pixel_critters::{extension, outward, Shape, VOXEL};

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

/// Merging goes as far as greedy meshing does: no two quads it may merge,
/// both of one model part and one anatomical part, facing one way in one
/// plane, and both of the part's cap or neither, lie side by side along a
/// whole edge of each, where one quad would cover both.
#[test]
fn no_two_quads_side_by_side_make_one_larger_quad() {
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        let ext = extension(model);
        let mut edges = HashSet::new();
        for quad in quads(model) {
            let voxel = quad.voxels[0];
            let owner = ext.part_of[quad.part].or(shape.at(voxel));
            let cap = shape.at(voxel) != owner;
            for k in 0..4 {
                let mut ends = [quad.corners[k], quad.corners[(k + 1) % 4]];
                ends.sort_unstable();
                assert!(
                    edges.insert((quad.part, owner, quad.direction, cap, ends)),
                    "{}: two quads of part {} facing {:?} share the edge {ends:?}",
                    case.label,
                    quad.part,
                    quad.direction
                );
            }
        }
    }
}

/// After merging, every unit face a part shows other than a cap's is
/// covered by exactly one quad of the same direction, of that part or of
/// the face, and no quad covers a face hidden inside the part. Every
/// triangle encloses an area and winds round its quad's outward normal, and
/// a quad's triangles are together as large as it is.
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
            let mut area = 0.0;
            for t in &mesh.triangles[quad.triangles] {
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
                let twice = cross[0] * n[0] + cross[1] * n[1] + cross[2] * n[2];
                assert!(twice > 0.0, "{}: winding", case.label);
                area += twice / 2.0;
            }
            let want = quad.voxels.len() as f64 * VOXEL * VOXEL;
            assert!(
                (area - want).abs() < 1e-9 * want,
                "{}: a quad's triangles cover {area}, not {want}",
                case.label
            );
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

/// No quad has a corner on another's edge between two of that quad's
/// vertices, where rounding in a posed and projected frame would open a
/// crack the page shows through.
///
/// Within each anatomical part's solid, over all its model parts and its
/// share of the face, the triangles meet edge to edge: along every edge as
/// many run one way as the other between the very same two positions, bit for
/// bit, on one bone. A solid may touch itself along an edge, where two of
/// its voxels meet by that edge alone, so an edge may have more than two
/// triangles.
///
/// Between parts, which may touch along an edge alone too, every vertex of
/// one that lies on the border of another's quad is a vertex of that quad,
/// at the very same position.
#[test]
fn the_merged_surface_has_no_crack() {
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        let ext = extension(model);
        let quads = quads(model);
        let mut bones: HashMap<usize, usize> = HashMap::new();
        let mut edges: HashMap<(usize, [[u64; 3]; 2]), i32> = HashMap::new();
        let mut points: HashMap<[i32; 3], [u64; 3]> = HashMap::new();
        for quad in &quads {
            let owner = ext.part_of[quad.part]
                .or(shape.at(quad.voxels[0]))
                .expect("a face voxel belongs to its host");
            let part = &model.parts[quad.part];
            let Skin::Rigid { bone } = part.skin else {
                panic!("{}: {} is rigid", case.label, part.name);
            };
            let of_the_solid = *bones.entry(owner).or_insert(bone);
            assert_eq!(bone, of_the_solid, "{}: {}", case.label, part.name);
            let bits = |v: usize| part.mesh.positions[v].map(f64::to_bits);
            for (&point, v) in quad.border.iter().zip(quad.vertices.clone()) {
                let first = *points.entry(point).or_insert(bits(v));
                assert_eq!(bits(v), first, "{}: one place for {point:?}", case.label);
            }
            for triangle in &part.mesh.triangles[quad.triangles.clone()] {
                let at = triangle.map(|v| bits(v as usize));
                for (from, to) in [(0, 1), (1, 2), (2, 0)] {
                    let (from, to) = (at[from], at[to]);
                    // One entry per edge: up for a triangle that runs from
                    // its lower end, down for one that runs back.
                    let run = if from < to { 1 } else { -1 };
                    let ends = [from.min(to), from.max(to)];
                    *edges.entry((owner, ends)).or_default() += run;
                }
            }
        }
        let open: Vec<_> = edges.iter().filter(|(_, n)| **n != 0).collect();
        assert!(
            open.is_empty(),
            "{}: {} edges of its solids have triangles on one side only, one of them part {}'s {:?}",
            case.label,
            open.len(),
            open[0].0 .0,
            open[0].0 .1.map(|p| p.map(f64::from_bits))
        );
        for quad in &quads {
            for k in 0..4 {
                let (from, to) = (quad.corners[k], quad.corners[(k + 1) % 4]);
                let along = [0, 1, 2].map(|i| (to[i] - from[i]).signum());
                let mut point = step(from, along);
                while point != to {
                    assert!(
                        !points.contains_key(&point) || quad.border.contains(&point),
                        "{}: a vertex at {point:?} lies on an edge of a quad of {} from {from:?} to {to:?}, which has none there",
                        case.label,
                        model.parts[quad.part].name
                    );
                    point = step(point, along);
                }
            }
        }
    }
}
