//! What a drawn frame shows on screen, in view points (device pixels over
//! the frame's scale, origin top-left, y down): each drawn creature's
//! anchors, and the outlines a tap is tested against.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use avatar_3d::mesh::Mesh;
use avatar_3d::model::{Model, Part, Skin};
use avatar_3d::motion::math::{m_apply, M4};
use avatar_3d::motion::Pose;
use avatar_3d_wgpu::frame;
use avatar_3d_wgpu::view::{Projector, View};

/// The anchors [`crate::Stage::anchors`] lists for each drawn creature, in
/// this order.
pub const ANCHOR_NAMES: [&str; 3] = ["headTop", "face", "ground"];

/// A named point of a drawn creature, on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenAnchor {
    /// The creature's key.
    pub key: String,
    /// One of [`ANCHOR_NAMES`].
    pub name: &'static str,
    /// View points from the frame's left edge. 0 when the point is behind
    /// the camera.
    pub x: f64,
    /// View points down from the frame's top edge. 0 when the point is
    /// behind the camera.
    pub y: f64,
    /// Whether the point is in front of the camera and inside the frame.
    /// No robot is tested for hiding it.
    pub visible: bool,
}

/// A frame's camera and size: how a point in model space lands on screen.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Projection {
    pub view: View,
    pub width_px: u32,
    pub height_px: u32,
    pub scale: f64,
}

impl Projection {
    /// The frame's size in view points.
    fn size(&self) -> [f64; 2] {
        [
            f64::from(self.width_px) / self.scale,
            f64::from(self.height_px) / self.scale,
        ]
    }
}

/// Where `p` lands in view points through `projector` on a frame of `size`
/// view points, and its depth in front of the camera; `None` when it is not
/// in front.
fn in_points(projector: &Projector, size: [f64; 2], p: [f64; 3]) -> Option<([f64; 2], f64)> {
    let [x, y, depth] = projector.project(p)?;
    let [w, h] = size;
    Some(([(x + 1.0) * 0.5 * w, (1.0 - y) * 0.5 * h], depth))
}

/// One part as a tap sees it: the corners of its rest bounding box, and
/// the bones that move it.
struct PartBox {
    corners: [[f64; 3]; 8],
    /// Every bone the part follows; empty for a part that follows none.
    bones: Vec<usize>,
}

impl PartBox {
    fn of(part: &Part) -> Self {
        let mut rest = Bounds::EMPTY;
        for p in &part.mesh.positions {
            rest.hold(*p);
        }
        let mut bones = match &part.skin {
            Skin::Rigid { bone } => vec![*bone],
            Skin::Skinned { joints, weights } => joints
                .iter()
                .zip(weights)
                .flat_map(|(j, w)| {
                    j.iter()
                        .zip(w)
                        .filter(|(_, w)| **w != 0.0)
                        .map(|(j, _)| *j as usize)
                })
                .collect(),
            _ => Vec::new(),
        };
        bones.sort_unstable();
        bones.dedup();
        Self {
            corners: rest.corners(),
            bones,
        }
    }
}

/// An axis-aligned box in model space.
#[derive(Clone, Copy, Debug)]
struct Bounds {
    lo: [f64; 3],
    hi: [f64; 3],
}

impl Bounds {
    /// No points yet.
    const EMPTY: Self = Self {
        lo: [f64::INFINITY; 3],
        hi: [f64::NEG_INFINITY; 3],
    };

    fn hold(&mut self, p: [f64; 3]) {
        for k in 0..3 {
            self.lo[k] = self.lo[k].min(p[k]);
            self.hi[k] = self.hi[k].max(p[k]);
        }
    }

    fn corners(&self) -> [[f64; 3]; 8] {
        std::array::from_fn(|i| {
            [0, 1, 2].map(|k| {
                if i >> k & 1 == 0 {
                    self.lo[k]
                } else {
                    self.hi[k]
                }
            })
        })
    }
}

/// The cells along each axis a block's vertices sharing their joints are
/// split into, so that a pose carries one by one only the cells that might
/// reach past the box found so far.
const BLOCK_CELLS: usize = 4;

/// A skinned vertex's four weights and its rest position.
type Weighted = ([f64; 4], [f64; 3]);

/// Some vertices of a [`Group`] that share their joint indices and lie in
/// one cell of the box round all the group's vertices with those joints.
struct Block {
    joints: [u32; 4],
    /// The bones the vertices give a weight to, without repeats.
    bones: Vec<usize>,
    /// The centre and half extent of the box round the rest positions.
    centre: [f64; 3],
    half: [f64; 3],
    /// Whether every weight is at least 0 and each vertex's weights add up
    /// to 1, so that each posed vertex lies among the points its bones
    /// carry it to, inside the rest box carried by each bone.
    convex: bool,
    vertices: Vec<Weighted>,
    /// The vertices with the least and the greatest rest x, y and z.
    extremes: [usize; 6],
}

impl Block {
    fn new(joints: [u32; 4], vertices: Vec<Weighted>) -> Self {
        let mut rest = Bounds::EMPTY;
        let mut extremes = [0; 6];
        for (i, (_, v)) in vertices.iter().enumerate() {
            for k in 0..3 {
                if v[k] < vertices[extremes[2 * k]].1[k] {
                    extremes[2 * k] = i;
                }
                if v[k] > vertices[extremes[2 * k + 1]].1[k] {
                    extremes[2 * k + 1] = i;
                }
            }
            rest.hold(*v);
        }
        let mut bones: Vec<usize> = (0..4)
            .filter(|&slot| vertices.iter().any(|(w, _)| w[slot] != 0.0))
            .map(|slot| joints[slot] as usize)
            .collect();
        bones.sort_unstable();
        bones.dedup();
        let convex = vertices.iter().all(|(w, _)| {
            w.iter().all(|x| *x >= 0.0) && (w[0] + w[1] + w[2] + w[3] - 1.0).abs() < 1e-12
        });
        Self {
            joints,
            bones,
            centre: [0, 1, 2].map(|k| 0.5 * (rest.lo[k] + rest.hi[k])),
            half: [0, 1, 2].map(|k| 0.5 * (rest.hi[k] - rest.lo[k])),
            convex,
            vertices,
            extremes,
        }
    }

    /// Where vertex `(w, v)` lies in a pose with skin matrices `skins`, as
    /// [`Skin::pose`] places it.
    fn pose(&self, (w, v): &Weighted, skins: &[M4]) -> [f64; 3] {
        let mut p = [0.0; 3];
        for (j, w) in self.joints.iter().zip(w) {
            if *w != 0.0 {
                let q = m_apply(&skins[*j as usize], *v);
                for k in 0..3 {
                    p[k] += w * q[k];
                }
            }
        }
        p
    }

    /// Whether every vertex lies strictly inside `bounds` in the pose: the
    /// block is convex and its rest box, carried by each of its bones,
    /// lies inside. The carried box is widened by far more than the
    /// rounding of posing, so a block found inside holds no vertex that
    /// could grow `bounds`.
    fn inside(&self, skins: &[M4], bounds: &Bounds) -> bool {
        self.convex
            && self.bones.iter().all(|b| {
                let m = &skins[*b];
                let c = m_apply(m, self.centre);
                (0..3).all(|k| {
                    let extent = m[k].abs() * self.half[0]
                        + m[4 + k].abs() * self.half[1]
                        + m[8 + k].abs() * self.half[2];
                    let slack = 1e-9 * (1.0 + c[k].abs() + extent);
                    c[k] - extent - slack > bounds.lo[k] && c[k] + extent + slack < bounds.hi[k]
                })
            })
    }
}

/// The triangles of a Wild creature's skinned part whose summed vertex
/// weights give one bone the most, as a tap sees them: their vertices,
/// without repeats, in blocks. A tap tests the box round these vertices
/// posed with their full blend, so every triangle of the group, however
/// its vertices blend, lies inside it.
struct Group {
    blocks: Vec<Block>,
}

impl Group {
    /// The groups of a skinned part, by dominant bone in bone order: each
    /// triangle goes to the bone its three vertices' weights add up to the
    /// most for, a tie going to the lower bone index.
    fn of(mesh: &Mesh, joints: &[[u32; 4]], weights: &[[f64; 4]]) -> Vec<Self> {
        let mut by_bone: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        let mut sums: Vec<(u32, f64)> = Vec::with_capacity(12);
        for tri in &mesh.triangles {
            sums.clear();
            for &v in tri {
                for (j, w) in joints[v as usize].iter().zip(&weights[v as usize]) {
                    if *w == 0.0 {
                        continue;
                    }
                    match sums.iter_mut().find(|(b, _)| b == j) {
                        Some((_, sum)) => *sum += w,
                        None => sums.push((*j, *w)),
                    }
                }
            }
            let Some(&(dominant, _)) = sums
                .iter()
                .min_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)))
            else {
                continue;
            };
            by_bone.entry(dominant).or_default().extend(tri);
        }
        by_bone
            .into_values()
            .map(|mut indices| {
                indices.sort_unstable();
                indices.dedup();
                Self::new(indices.iter().map(|&i| {
                    let i = i as usize;
                    (joints[i], weights[i], mesh.positions[i])
                }))
            })
            .collect()
    }

    /// A group of these vertices, each with its joints, weights and rest
    /// position. Copies of one vertex along a seam, with the same joints,
    /// weights and position, are kept once.
    fn new(vertices: impl Iterator<Item = ([u32; 4], [f64; 4], [f64; 3])>) -> Self {
        let mut seen = HashSet::new();
        let mut by_joints: Vec<([u32; 4], Vec<Weighted>)> = Vec::new();
        for (js, ws, v) in vertices {
            if !seen.insert((js, ws.map(f64::to_bits), v.map(f64::to_bits))) {
                continue;
            }
            match by_joints.iter_mut().find(|(j, _)| *j == js) {
                Some((_, list)) => list.push((ws, v)),
                None => by_joints.push((js, vec![(ws, v)])),
            }
        }
        let mut blocks = Vec::new();
        for (joints, vertices) in by_joints {
            let mut rest = Bounds::EMPTY;
            for (_, v) in &vertices {
                rest.hold(*v);
            }
            let cell = |v: &[f64; 3]| {
                [0, 1, 2].map(|k| {
                    let span = rest.hi[k] - rest.lo[k];
                    if span > 0.0 {
                        (((v[k] - rest.lo[k]) / span * BLOCK_CELLS as f64) as usize)
                            .min(BLOCK_CELLS - 1)
                    } else {
                        0
                    }
                })
            };
            let mut cells: Vec<([usize; 3], Vec<Weighted>)> = Vec::new();
            for (w, v) in vertices {
                let key = cell(&v);
                match cells.iter_mut().find(|(c, _)| *c == key) {
                    Some((_, list)) => list.push((w, v)),
                    None => cells.push((key, vec![(w, v)])),
                }
            }
            blocks.extend(cells.into_iter().map(|(_, vs)| Block::new(joints, vs)));
        }
        Self { blocks }
    }

    /// The box round every vertex of the group in a pose with skin
    /// matrices `skins`. The vertices that bound each block at rest are
    /// posed first; then each block is posed vertex by vertex unless it
    /// lies inside the box found so far, which gives the same box as
    /// posing every vertex.
    fn posed(&self, skins: &[M4]) -> Bounds {
        let mut bounds = Bounds::EMPTY;
        for block in &self.blocks {
            for &e in &block.extremes {
                bounds.hold(block.pose(&block.vertices[e], skins));
            }
        }
        for block in &self.blocks {
            if block.inside(skins, &bounds) {
                continue;
            }
            for vertex in &block.vertices {
                bounds.hold(block.pose(vertex, skins));
            }
        }
        bounds
    }
}

/// A creature's parts as a tap sees them, worked out once per build: each
/// part of a robot, and each rigid part of a Wild creature, as its rest
/// box ([`PartBox`]); each skinned part of a Wild creature as the groups of
/// its triangles by dominant bone ([`Group`]), so that a limb turning moves
/// only the boxes of the triangles that follow it.
pub(crate) struct HitShape {
    parts: Vec<PartBox>,
    groups: Vec<Group>,
}

impl HitShape {
    pub fn of(model: &Model) -> Arc<Self> {
        let mut parts = Vec::new();
        let mut groups = Vec::new();
        for part in &model.parts {
            if part.mesh.positions.is_empty() {
                continue;
            }
            match &part.skin {
                Skin::Skinned { joints, weights } if model.wild.is_some() => {
                    groups.extend(Group::of(&part.mesh, joints, weights));
                }
                _ => parts.push(PartBox::of(part)),
            }
        }
        Arc::new(Self { parts, groups })
    }
}

/// One drawn robot, as the frame's screen data needs it.
pub(crate) struct Drawn<'a> {
    pub key: &'a str,
    pub robot: &'a Model,
    pub shape: &'a HitShape,
    pub pose: &'a Pose,
    pub offset: [f64; 3],
}

/// A part's outline on screen.
#[derive(Debug)]
struct Outline {
    /// Index into [`Screen::keys`].
    key: usize,
    /// The convex hull, counter-clockwise with y up (clockwise on screen).
    hull: Vec<[f64; 2]>,
    /// The nearest depth of the points it was made from.
    near: f64,
}

/// What a frame published for reads: each drawn creature's anchors and
/// the part outlines a tap is tested against, in view points.
#[derive(Debug, Default)]
pub(crate) struct Screen {
    /// The drawn keys, in draw order.
    pub keys: Vec<String>,
    pub anchors: Vec<ScreenAnchor>,
    outlines: Vec<Outline>,
}

impl Screen {
    /// The screen data of the robots `drawn` through `projection`.
    pub fn of(projection: &Projection, drawn: &[Drawn<'_>]) -> Self {
        let size = projection.size();
        let [w, h] = size;
        // The camera is worked out once for every point of the frame.
        let projector = projection.view.projector();
        let mut screen = Self::default();
        // Each part's points in model space and on screen, in buffers kept
        // from part to part.
        let mut corners = Vec::new();
        let mut points = Vec::new();
        for (index, d) in drawn.iter().enumerate() {
            screen.keys.push(d.key.to_owned());
            let placed = |p: [f64; 3]| [0, 1, 2].map(|k| p[k] + d.offset[k]);
            for name in ANCHOR_NAMES {
                let Some(at) = frame::anchor(d.robot, d.pose, name) else {
                    continue;
                };
                let (x, y, visible) = match in_points(&projector, size, placed(at)) {
                    Some(([x, y], _)) => (x, y, (0.0..=w).contains(&x) && (0.0..=h).contains(&y)),
                    None => (0.0, 0.0, false),
                };
                screen.anchors.push(ScreenAnchor {
                    key: d.key.to_owned(),
                    name,
                    x,
                    y,
                    visible,
                });
            }
            let skins = frame::skin_matrices(d.robot, d.pose);
            let (parts, groups) = (&d.shape.parts, &d.shape.groups);
            'parts: for i in 0..parts.len() + groups.len() {
                corners.clear();
                match parts.get(i) {
                    // The corners as they stand, or moved by each bone the
                    // part follows in turn.
                    Some(part) => {
                        let moves = part.bones.len().max(1);
                        corners.extend((0..moves * part.corners.len()).map(|i| {
                            let corner = part.corners[i % part.corners.len()];
                            match part.bones.get(i / part.corners.len()) {
                                Some(b) => m_apply(&skins[*b], corner),
                                None => corner,
                            }
                        }));
                    }
                    // The corners of the box round the group's vertices as
                    // posed.
                    None => corners.extend(groups[i - parts.len()].posed(&skins).corners()),
                }
                points.clear();
                let mut near = f64::INFINITY;
                for p in &corners {
                    // A part reaching behind the camera has no outline; the
                    // stage's cameras keep every creature in front.
                    let Some((q, depth)) = in_points(&projector, size, placed(*p)) else {
                        continue 'parts;
                    };
                    points.push(q);
                    near = near.min(depth);
                }
                let hull = convex_hull(&mut points);
                if hull.len() >= 3 {
                    screen.outlines.push(Outline {
                        key: index,
                        hull,
                        near,
                    });
                }
            }
        }
        screen
    }

    /// The key of the front-most robot with a part outline holding the
    /// point `(x, y)`, in view points; `None` on a miss.
    pub fn tap(&self, x: f64, y: f64) -> Option<&str> {
        self.outlines
            .iter()
            .filter(|o| contains(&o.hull, [x, y]))
            .min_by(|a, b| a.near.total_cmp(&b.near))
            .map(|o| self.keys[o.key].as_str())
    }

    /// The keys with at least one part outline, in draw order.
    pub fn hit_keys(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for o in &self.outlines {
            let key = &self.keys[o.key];
            if out.last() != Some(key) {
                out.push(key.clone());
            }
        }
        out
    }
}

fn cross(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// The convex hull of `points` by the monotone chain, counter-clockwise in
/// the plane's own orientation, without repeated or collinear points.
/// Sorts `points` and drops their repeats on the way.
fn convex_hull(points: &mut Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points.clone();
    }
    let mut hull: Vec<[f64; 2]> = Vec::with_capacity(2 * points.len());
    for pass in 0..2 {
        let start = hull.len();
        let ordered: Box<dyn Iterator<Item = &[f64; 2]>> = if pass == 0 {
            Box::new(points.iter())
        } else {
            Box::new(points.iter().rev())
        };
        for p in ordered {
            while hull.len() >= start + 2
                && cross(hull[hull.len() - 2], hull[hull.len() - 1], *p) <= 0.0
            {
                hull.pop();
            }
            hull.push(*p);
        }
        // Each chain's last point starts the other.
        hull.pop();
    }
    hull
}

/// Whether `p` lies inside or on the convex polygon `hull`, wound as
/// [`convex_hull`] winds it.
fn contains(hull: &[[f64; 2]], p: [f64; 2]) -> bool {
    (0..hull.len()).all(|i| cross(hull[i], hull[(i + 1) % hull.len()], p) >= 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hull_holds_its_inside_and_its_edges_and_not_its_outside() {
        let hull = convex_hull(&mut vec![
            [0.0, 0.0],
            [2.0, 0.0],
            [1.0, 1.0],
            [2.0, 2.0],
            [0.0, 2.0],
            [1.0, 0.0],
        ]);
        assert_eq!(hull, [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]);
        assert!(contains(&hull, [1.0, 1.0]));
        assert!(contains(&hull, [2.0, 1.0]));
        assert!(contains(&hull, [0.0, 0.0]));
        assert!(!contains(&hull, [2.1, 1.0]));
        assert!(!contains(&hull, [1.0, -0.1]));
    }
}
