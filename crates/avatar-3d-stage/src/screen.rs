//! What a drawn frame shows on screen, in view points (device pixels over
//! the frame's scale, origin top-left, y down): each drawn creature's
//! anchors, and the outlines a tap is tested against.

use std::sync::Arc;

use avatar_3d::motion::math::m_apply;
use avatar_3d::motion::Pose;
use avatar_3d::robot::{Robot, Skin};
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

/// A robot's parts as a tap sees them, worked out once per build.
pub(crate) struct HitShape {
    parts: Vec<PartBox>,
}

impl HitShape {
    pub fn of(robot: &Robot) -> Arc<Self> {
        let parts = robot
            .parts
            .iter()
            .filter(|part| !part.mesh.positions.is_empty())
            .map(|part| {
                let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
                for p in &part.mesh.positions {
                    for k in 0..3 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
                let corners = std::array::from_fn(|i| {
                    [0, 1, 2].map(|k| if i >> k & 1 == 0 { lo[k] } else { hi[k] })
                });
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
                PartBox { corners, bones }
            })
            .collect();
        Arc::new(Self { parts })
    }
}

/// One drawn robot, as the frame's screen data needs it.
pub(crate) struct Drawn<'a> {
    pub key: &'a str,
    pub robot: &'a Robot,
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
        // Each part's points on screen, in a buffer kept from part to part.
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
            'parts: for part in &d.shape.parts {
                points.clear();
                let mut near = f64::INFINITY;
                // The corners as they stand, or moved by each bone the part
                // follows in turn.
                let moves = part.bones.len().max(1);
                for i in 0..moves * part.corners.len() {
                    let corner = part.corners[i % part.corners.len()];
                    let p = match part.bones.get(i / part.corners.len()) {
                        Some(b) => m_apply(&skins[*b], corner),
                        None => corner,
                    };
                    // A part reaching behind the camera has no outline; the
                    // stage's cameras keep every robot in front.
                    let Some((q, depth)) = in_points(&projector, size, placed(p)) else {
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
