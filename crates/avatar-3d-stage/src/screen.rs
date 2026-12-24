//! What a drawn frame shows on screen, in view points (device pixels over
//! the frame's scale, origin top-left, y down): each drawn creature's
//! anchors, and the outlines a tap is tested against.

use std::sync::{Arc, OnceLock};

use avatar_3d::model::{Model, Part, Skin};
use avatar_3d::motion::math::{m_apply, M4};
use avatar_3d::motion::Pose;
use avatar_3d_wgpu::frame;
use avatar_3d_wgpu::view::{Projector, View};

mod groups;
#[cfg(test)]
mod taps;

use groups::Group;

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
#[derive(Debug)]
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

/// A creature's parts as a tap sees them, worked out once per build: each
/// part of a robot, and each rigid part of a Wild creature, as its rest
/// box ([`PartBox`]); each skinned part of a Wild creature as groups of its
/// triangles ([`Group`]), so that a limb turning moves only the boxes of
/// the triangles that follow it.
#[derive(Debug)]
pub(crate) struct HitShape {
    parts: Vec<PartBox>,
    groups: Vec<Group>,
    /// The border's width in model units, and the creature's middle at
    /// rest, at whose distance the border is that wide.
    border: Option<(f64, [f64; 3])>,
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
        let [lo, hi] = frame::rest_bounds(model);
        let middle = [0, 1, 2].map(|k| 0.5 * (lo[k] + hi[k]));
        Arc::new(Self {
            parts,
            groups,
            border: model.border.map(|width| (width, middle)),
        })
    }
}

/// One drawn creature, as the frame's screen data needs it.
pub(crate) struct Drawn<'a> {
    pub key: &'a str,
    pub robot: &'a Model,
    pub shape: &'a Arc<HitShape>,
    pub pose: &'a Pose,
    pub offset: [f64; 3],
}

/// The convex hull of a box on screen, and the nearest depth of its
/// corners.
type Hull = (Vec<[f64; 2]>, f64);

/// An outline on screen: a part's, or a Wild creature's triangle group's.
#[derive(Debug)]
struct Outline {
    /// Index into [`Screen::keys`].
    key: usize,
    /// The convex hull, counter-clockwise with y up (clockwise on screen).
    hull: Vec<[f64; 2]>,
    /// The nearest depth of the points it was made from.
    near: f64,
    /// For the outline of a group's coarse box ([`Group::coarse`]), the
    /// posed Wild creature (an index into [`Screen::posed`]) and the group:
    /// a tap inside it is tested against the group's exact box instead.
    group: Option<(usize, usize)>,
}

/// A drawn Wild creature's groups, as the frame posed them.
#[derive(Debug)]
struct Posed {
    shape: Arc<HitShape>,
    /// Each bone's skin matrix in the frame's pose.
    skins: Vec<M4>,
    offset: [f64; 3],
    /// The outline of each group's exact box ([`Group::exact`]), worked out
    /// by the first tap that needs it; `None` for a box with no area or
    /// reaching behind the camera.
    exact: Vec<OnceLock<Option<Hull>>>,
}

/// When the exact boxes of Wild creatures' groups are worked out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refine {
    /// By the first tap inside a group's coarse outline.
    OnTap,
    /// With the frame, for every group: what a tap answers either way.
    #[cfg(test)]
    Now,
}

/// What a frame published for reads: each drawn creature's anchors and
/// the outlines a tap is tested against, in view points.
#[derive(Debug, Default)]
pub(crate) struct Screen {
    /// The drawn keys, in draw order.
    pub keys: Vec<String>,
    /// How wide the border round each of them is, in view points: a tap
    /// that far outside an outline still finds the creature.
    borders: Vec<f64>,
    pub anchors: Vec<ScreenAnchor>,
    outlines: Vec<Outline>,
    /// The Wild creatures drawn, as posed.
    posed: Vec<Posed>,
    /// The frame's camera, worked out once for every point, and its size
    /// in view points.
    projector: Option<Projector>,
    size: [f64; 2],
}

/// The outline on a frame of `size` view points, through `projector`, of
/// the box with `corners` moved by `offset`; `None` when a corner lies
/// behind the camera or the outline has no area. `points` is a buffer kept
/// from box to box.
fn hull_of(
    projector: &Projector,
    size: [f64; 2],
    offset: [f64; 3],
    corners: &[[f64; 3]],
    points: &mut Vec<[f64; 2]>,
) -> Option<Hull> {
    points.clear();
    let mut near = f64::INFINITY;
    for p in corners {
        let (q, depth) = in_points(projector, size, [0, 1, 2].map(|k| p[k] + offset[k]))?;
        points.push(q);
        near = near.min(depth);
    }
    let hull = convex_hull(points);
    (hull.len() >= 3).then_some((hull, near))
}

impl Screen {
    /// The screen data of the creatures `drawn` through `projection`.
    pub fn of(projection: &Projection, drawn: &[Drawn<'_>]) -> Self {
        Self::with(projection, drawn, Refine::OnTap)
    }

    fn with(projection: &Projection, drawn: &[Drawn<'_>], refine: Refine) -> Self {
        let size = projection.size();
        let [w, h] = size;
        let projector = projection.view.projector();
        let mut screen = Self {
            projector: Some(projector),
            size,
            ..Self::default()
        };
        // Each part's points in model space and on screen, in buffers kept
        // from part to part.
        let mut corners = Vec::new();
        let mut points = Vec::new();
        for (index, d) in drawn.iter().enumerate() {
            screen.keys.push(d.key.to_owned());
            let placed = |p: [f64; 3]| [0, 1, 2].map(|k| p[k] + d.offset[k]);
            screen
                .borders
                .push(d.shape.border.map_or(0.0, |(width, middle)| {
                    let (view, height) = (&projection.view, projection.height_px);
                    let ahead = frame::border_reach(width, placed(middle), view, height);
                    ahead * h / (2.0 * projector.tan_half_fov())
                }));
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
            for part in &d.shape.parts {
                // The corners as they stand, or moved by each bone the part
                // follows in turn. A part reaching behind the camera has no
                // outline; the stage's cameras keep every creature in front.
                let moves = part.bones.len().max(1);
                corners.clear();
                corners.extend((0..moves * part.corners.len()).map(|i| {
                    let corner = part.corners[i % part.corners.len()];
                    match part.bones.get(i / part.corners.len()) {
                        Some(b) => m_apply(&skins[*b], corner),
                        None => corner,
                    }
                }));
                if let Some((hull, near)) =
                    hull_of(&projector, size, d.offset, &corners, &mut points)
                {
                    screen.outlines.push(Outline {
                        key: index,
                        hull,
                        near,
                        group: None,
                    });
                }
            }
            if d.shape.groups.is_empty() {
                continue;
            }
            let posed = screen.posed.len();
            for (g, group) in d.shape.groups.iter().enumerate() {
                // The coarse box's outline, which a tap refines; the exact
                // box's at once when the coarse box reaches behind the
                // camera, as the exact box may not.
                let coarse = match refine {
                    Refine::OnTap => hull_of(
                        &projector,
                        size,
                        d.offset,
                        &group.coarse(&skins).corners(),
                        &mut points,
                    ),
                    #[cfg(test)]
                    Refine::Now => None,
                };
                let outline = match coarse {
                    Some(hull) => Some((hull, Some((posed, g)))),
                    None => hull_of(
                        &projector,
                        size,
                        d.offset,
                        &group.exact(&skins).corners(),
                        &mut points,
                    )
                    .map(|hull| (hull, None)),
                };
                if let Some(((hull, near), group)) = outline {
                    screen.outlines.push(Outline {
                        key: index,
                        hull,
                        near,
                        group,
                    });
                }
            }
            screen.posed.push(Posed {
                shape: Arc::clone(d.shape),
                skins,
                offset: d.offset,
                exact: d.shape.groups.iter().map(|_| OnceLock::new()).collect(),
            });
        }
        screen
    }

    /// The outline of the exact box of group `group` of posed Wild creature
    /// `posed`, worked out on first use.
    fn exact(&self, posed: usize, group: usize) -> Option<&Hull> {
        let posed = &self.posed[posed];
        posed.exact[group]
            .get_or_init(|| {
                let corners = posed.shape.groups[group].exact(&posed.skins).corners();
                let projector = self.projector.as_ref()?;
                hull_of(
                    projector,
                    self.size,
                    posed.offset,
                    &corners,
                    &mut Vec::new(),
                )
            })
            .as_ref()
    }

    /// The key of the front-most creature with an outline holding the point
    /// `(x, y)`, in view points; `None` on a miss. A point inside a Wild
    /// group's coarse outline is tested against the outline of its exact
    /// box, and its depth is that outline's.
    pub fn tap(&self, x: f64, y: f64) -> Option<&str> {
        let p = [x, y];
        let mut front: Option<(f64, usize)> = None;
        for o in &self.outlines {
            let border = self.borders[o.key];
            if !contains(&o.hull, p, border) {
                continue;
            }
            let near = match o.group {
                None => o.near,
                Some((posed, group)) => match self.exact(posed, group) {
                    Some((hull, near)) if contains(hull, p, border) => *near,
                    _ => continue,
                },
            };
            // The first of equally near outlines wins.
            if front.is_none_or(|(n, _)| near < n) {
                front = Some((near, o.key));
            }
        }
        front.map(|(_, key)| self.keys[key].as_str())
    }

    /// The keys with at least one outline, in draw order.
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

/// Whether `p` lies inside the convex polygon `hull`, wound as
/// [`convex_hull`] winds it, or at most `past` outside each of its edges.
fn contains(hull: &[[f64; 2]], p: [f64; 2], past: f64) -> bool {
    (0..hull.len()).all(|i| {
        let (a, b) = (hull[i], hull[(i + 1) % hull.len()]);
        let d = [b[0] - a[0], b[1] - a[1]];
        cross(a, b, p) >= -past * (d[0] * d[0] + d[1] * d[1]).sqrt()
    })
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
        assert!(contains(&hull, [1.0, 1.0], 0.0));
        assert!(contains(&hull, [2.0, 1.0], 0.0));
        assert!(contains(&hull, [0.0, 0.0], 0.0));
        assert!(!contains(&hull, [2.1, 1.0], 0.0));
        assert!(!contains(&hull, [1.0, -0.1], 0.0));
        // With a border round it, that far outside too.
        assert!(contains(&hull, [2.1, 1.0], 0.2));
        assert!(!contains(&hull, [2.3, 1.0], 0.2));
        assert!(!contains(&hull, [1.0, -0.3], 0.2));
    }
}
