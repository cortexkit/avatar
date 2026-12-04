//! The builder: the limbs' kinds, the bones, the skin weights, the anchors
//! and the finished model.
//!
//! Heights are measured as a fraction u of the creature's rest height H above the cut.
//! The skin hands over from `root` (on the floor) to the trunk over the
//! planted band, the bottom [`PLANT`] of H (at least [`PLANT_MIN`] canvas
//! units, at most [`PLANT_MAX`] of H), so the base stays flat while the
//! body above it moves; above it `body`, `chest` and `head` share the
//! height, the head's share rising to a little above the face's centre. A
//! welded limb's bones take over its skin from half its root width inside
//! the trunk to 1.2 root widths outside it; where two welded limbs compete,
//! and in weld fillets away from every limb, the skin follows the body. A
//! limb's own skin passes from its `.0` bone to `.1` by 42% of its length
//! and to `.2` from 42% to 85%. A lobe arm takes the skin within its
//! angular reach beyond half its saddle radius.

use avatar_svg::wild::layout::{Limb, Side};
use avatar_svg::wild::{math, Layout, GENOME_LEN};

use super::body::{front_z, Shape, Tube};
use super::depth::Depth;
use super::edges::Edges;
use super::motion::{motion, Rig, RigLimb, RigLobe, TrunkBones};
use super::scale::smoothstep;
use super::{materials, textures, Lobe, WildError, WildExtension, WildLimb, AXIS};
use crate::mesh::Mesh;
use crate::model::{Anchor, Bone, BuildOptions, Model, Part, Skin, FACE};

/// The extra height of `headTop` above the highest rest point, in model
/// units, as for the small robots.
pub const HEAD_TOP_CLEARANCE: f64 = 0.06;

/// The planted band's share of the rest height.
const PLANT: f64 = 0.16;

/// The planted band's least height, in canvas units.
const PLANT_MIN: f64 = 12.0;

/// The planted band's largest share of the rest height.
const PLANT_MAX: f64 = 0.3;

/// Where a limb's three bones lie along its spine, as fractions of its
/// length.
const BONE_AT: [f64; 3] = [0.0, 0.42, 0.78];

/// How close two welded limbs' surfaces come, in canvas units, beyond 30%
/// of the first's length, for the two to count as touching.
const TOUCH: f64 = 3.0;

/// A lobe's least prominence over the trunk's mean radius.
const LOBE_MIN: f64 = 0.12;

/// Rays the trunk's radius is measured along to find lobes.
const RAYS: usize = 180;

/// What a limb is for in reactions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LimbKind {
    /// It points up: an ear, antenna or sprout.
    Ear,
    /// An arm, wing or fin.
    Side,
    /// It reaches the floor, or is rooted just above the planted band,
    /// which holds it. Reactions never turn legs.
    Leg,
}

/// One limb with what the rig works out about it.
struct Info<'a> {
    /// Its index in the layout's limbs.
    index: usize,
    limb: &'a Limb,
    /// The arclength at each spine point.
    along: Vec<f64>,
    kind: LimbKind,
    frozen: bool,
    bones: Option<[usize; 3]>,
    part: Option<usize>,
}

impl Info<'_> {
    fn length(&self) -> f64 {
        self.along[self.along.len() - 1]
    }

    /// The spine point a fraction `f` of the way along.
    fn point_at(&self, f: f64) -> [f64; 2] {
        let s = f * self.length();
        let spine = &self.limb.spine;
        for k in 0..spine.len() - 1 {
            if s <= self.along[k + 1] || k + 2 == spine.len() {
                let span = self.along[k + 1] - self.along[k];
                let u = if span > 0.0 {
                    ((s - self.along[k]) / span).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (a, b) = (spine[k], spine[k + 1]);
                return [a.0 + u * (b.0 - a.0), a.1 + u * (b.1 - a.1)];
            }
        }
        [spine[0].0, spine[0].1]
    }

    /// The distance from `p` to the spine and the fraction of the length
    /// at the nearest spine point.
    fn nearest(&self, p: [f64; 2]) -> (f64, f64) {
        nearest_on(&self.limb.spine, &self.along, p)
    }

    /// The half-width a fraction `f` of the way along.
    fn half_width_at(&self, f: f64) -> f64 {
        let s = f * self.length();
        let w = &self.limb.half_widths;
        for k in 0..w.len() - 1 {
            if s <= self.along[k + 1] || k + 2 == w.len() {
                let span = self.along[k + 1] - self.along[k];
                let u = if span > 0.0 {
                    ((s - self.along[k]) / span).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                return w[k] + u * (w[k + 1] - w[k]);
            }
        }
        w[0]
    }
}

/// The distance from `p` to the polyline `spine` and the fraction of its
/// length at the nearest point, given the arclength at each point.
fn nearest_on(spine: &[(f64, f64)], along: &[f64], p: [f64; 2]) -> (f64, f64) {
    let length = along[along.len() - 1];
    let mut best = (f64::INFINITY, 0.0);
    for k in 0..spine.len() - 1 {
        let (a, b) = ([spine[k].0, spine[k].1], [spine[k + 1].0, spine[k + 1].1]);
        let ab = [b[0] - a[0], b[1] - a[1]];
        let ap = [p[0] - a[0], p[1] - a[1]];
        let l = ab[0] * ab[0] + ab[1] * ab[1];
        let u = if l > 0.0 {
            ((ap[0] * ab[0] + ap[1] * ab[1]) / l).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = [ap[0] - u * ab[0], ap[1] - u * ab[1]];
        let d = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if d < best.0 {
            let s = along[k] + u * (along[k + 1] - along[k]);
            best = (d, if length > 0.0 { s / length } else { 0.0 });
        }
    }
    best
}

fn arclengths(spine: &[(f64, f64)]) -> Vec<f64> {
    let mut along = vec![0.0];
    for k in 1..spine.len() {
        let d = [spine[k].0 - spine[k - 1].0, spine[k].1 - spine[k - 1].1];
        along.push(along[k - 1] + (d[0] * d[0] + d[1] * d[1]).sqrt());
    }
    along
}

/// A lobe arm before its bone is added.
struct LobeArm {
    side: Side,
    /// Its direction from the trunk's box centre, in radians, anticlockwise
    /// as seen with y up.
    angle: f64,
    /// Its angular half-width, in radians.
    half_width: f64,
    /// The trunk's radius at the saddle beside it.
    base: f64,
    /// How far the lobe stands out past the saddle.
    prominence: f64,
    /// Its tip on the outline.
    tip: [f64; 2],
    /// Its bone's joint.
    joint: [f64; 2],
    bone: usize,
}

/// The heights the rig is laid out by, in canvas units.
struct Heights {
    cut: f64,
    height: f64,
    plant: f64,
    /// Where the chest's share ends and the head's begins and ends.
    chest: f64,
    head_from: f64,
    head_to: f64,
}

impl Heights {
    /// The fraction of the height a canvas y lies above the cut.
    fn u(&self, y: f64) -> f64 {
        (self.cut - y) / self.height
    }

    /// The body, chest and head shares at canvas y.
    fn chain(&self, y: f64) -> [f64; 3] {
        let u = self.u(y);
        let body = 1.0 - smoothstep(0.0, self.chest + 0.12, u);
        let head = smoothstep(self.head_from, self.head_to, u);
        [body, (1.0 - body - head).max(0.0), head]
    }
}

/// The finished trunk bones' indices.
#[derive(Clone, Copy)]
struct Trunk {
    root: usize,
    body: usize,
    chest: usize,
    head: usize,
}

impl Trunk {
    /// The trunk bone whose share is largest at canvas y.
    fn parent_at(&self, h: &Heights, y: f64) -> usize {
        let [b, c, hd] = h.chain(y);
        if hd >= b.max(c) {
            self.head
        } else if c >= b {
            self.chest
        } else {
            self.body
        }
    }

    fn chain(&self, h: &Heights, y: f64) -> Vec<(usize, f64)> {
        let [b, c, hd] = h.chain(y);
        vec![(self.body, b), (self.chest, c), (self.head, hd)]
    }
}

/// Builds the model; see [`super::build_layout`].
pub(super) fn build(
    layout: &Layout,
    genome: &[u8; GENOME_LEN],
    options: BuildOptions,
) -> Result<Model, WildError> {
    let depth = Depth::new(genome);
    let shape = super::body::shape(layout, &depth)?;
    let cut = shape.cut;
    let lean = depth.lean;
    let mut top = f64::INFINITY;
    for p in shape.body.mesh.positions.iter().chain(
        shape
            .tubes
            .iter()
            .flat_map(|t| t.solid.mesh.positions.iter()),
    ) {
        top = top.min(p[1]);
    }
    let height = cut - top;
    let face_y = layout
        .face_box()
        .map_or(0.5 * (cut + top), |b| 0.5 * (b.top + b.bottom));
    let mut h = Heights {
        cut,
        height,
        plant: (PLANT_MIN / height).clamp(PLANT, PLANT_MAX),
        chest: 0.0,
        head_from: 0.0,
        head_to: 0.0,
    };
    h.head_to = (h.u(face_y) + 0.05).clamp(0.32, 0.85);
    h.head_from = (h.head_to - 0.35).max(0.1);
    h.chest = (h.head_from * 0.6).max(0.1);

    // The model point of canvas point p at canvas depth z, leaned.
    let point = |p: [f64; 2], z: f64| super::to_model(p, z + lean * (cut - p[1]), cut);
    let mut bones: Vec<Bone> = Vec::new();
    let add = |bones: &mut Vec<Bone>, name: String, parent: Option<usize>, joint: [f64; 3]| {
        bones.push(Bone::new(name, parent, joint));
        bones.len() - 1
    };
    let root = add(&mut bones, "root".into(), None, [0.0; 3]);
    let body = add(&mut bones, "body".into(), Some(root), [0.0; 3]);
    let chest_y = cut - h.chest * height;
    let chest = add(
        &mut bones,
        "chest".into(),
        Some(body),
        point([AXIS, chest_y], 0.0),
    );
    let head_y = cut - h.head_from * height;
    let head = add(
        &mut bones,
        "head".into(),
        Some(chest),
        point([AXIS, head_y], 0.0),
    );
    let trunk = Trunk {
        root,
        body,
        chest,
        head,
    };

    // Limbs: kinds, frozen clusters, bones.
    let mut infos: Vec<Info> = layout
        .limbs()
        .iter()
        .enumerate()
        .filter(|(_, l)| l.drawn)
        .map(|(index, limb)| Info {
            index,
            limb,
            along: arclengths(&limb.spine),
            kind: LimbKind::Side,
            frozen: false,
            bones: None,
            part: None,
        })
        .collect();
    for info in &mut infos {
        info.kind = kind(info, &h);
    }
    freeze(&mut infos);
    for info in &mut infos {
        if info.frozen {
            continue;
        }
        let tube = shape.tubes.iter().find(|t| t.limb == info.index);
        let z_at = |p: [f64; 2]| tube.map_or(0.0, |t| t.z_at(p));
        let side = side_name(info.limb.side);
        let r = info.point_at(0.0);
        let parent = trunk.parent_at(&h, r[1]);
        let mut previous = parent;
        let mut made = [0; 3];
        for (k, f) in BONE_AT.iter().enumerate() {
            let p = info.point_at(*f);
            let name = format!("limb.{}.{side}.{k}", info.limb.pair);
            previous = add(&mut bones, name, Some(previous), point(p, z_at(p)));
            made[k] = previous;
        }
        info.bones = Some(made);
    }

    // Lobe arms on sides with no side limb.
    let mut lobes = lobe_arms(layout, &infos, &h);
    for lobe in &mut lobes {
        let parent = if h.chain(lobe.joint[1])[2] >= 0.35 {
            head
        } else {
            trunk.parent_at(&h, lobe.joint[1])
        };
        let name = format!("lobe.{}", side_name(lobe.side));
        lobe.bone = add(&mut bones, name, Some(parent), point(lobe.joint, 0.0));
    }

    // Parts: the body, then each layered limb's tube.
    let (materials, of_limb) = materials::materials(layout, depth.gloss);
    let weights = Weights::new(layout, &infos, &lobes, &h, trunk);
    let mut parts = Vec::new();
    let mut body_mesh = leaned(&shape.body.mesh, lean, cut);
    tag_face(&mut body_mesh, layout);
    let influences: Vec<Vec<(usize, f64)>> = shape
        .body
        .mesh
        .positions
        .iter()
        .map(|p| weights.body([p[0], p[1]]))
        .collect();
    let skin = Skin::blended(&body_mesh.positions, &influences);
    let mut body_part = Part::new("body", 0, body_mesh, skin);
    if layout.placement().is_some() {
        body_part = body_part.with_face_slot(FACE);
    }
    parts.push(body_part);
    let mut tube_parts = Vec::new();
    for tube in &shape.tubes {
        let Some(info) = infos.iter().find(|i| i.index == tube.limb) else {
            continue;
        };
        let mut mesh = leaned(&tube.solid.mesh, lean, cut);
        mesh.textured_front.fill(false);
        let influences: Vec<Vec<(usize, f64)>> = tube
            .solid
            .mesh
            .positions
            .iter()
            .map(|p| weights.tube(info, tube, [p[0], p[1]]))
            .collect();
        let skin = Skin::blended(&mesh.positions, &influences);
        let name = format!("limb.{}.{}", info.limb.pair, side_name(info.limb.side));
        parts.push(Part::new(name, of_limb[info.index], mesh, skin));
        tube_parts.push((info.index, parts.len() - 1));
    }
    drop(weights);
    for (index, part) in tube_parts {
        if let Some(info) = infos.iter_mut().find(|i| i.index == index) {
            info.part = Some(part);
        }
    }

    let top_model = parts
        .iter()
        .flat_map(|p| p.mesh.positions.iter())
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    let anchors = anchors(
        layout,
        &shape,
        &bones,
        trunk,
        &infos,
        &lobes,
        top_model,
        &point,
        &parts[0].mesh,
    );
    let textures = textures::build(layout, 0, options);
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in parts.iter().flat_map(|p| p.mesh.positions.iter()) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let tube_z = |info: &Info, p: [f64; 2]| {
        shape
            .tubes
            .iter()
            .find(|t| t.limb == info.index)
            .map_or(0.0, |t| t.z_at(p))
    };
    let rig = Rig {
        genome,
        parts: &parts,
        bones: &bones,
        height: top_model,
        radius: 0.5 * (hi[0] - lo[0]).max(hi[2] - lo[2]),
        plant: h.plant,
        trunk: TrunkBones {
            root,
            body,
            chest,
            head,
        },
        limbs: infos
            .iter()
            .filter_map(|i| {
                let tip = i.point_at(1.0);
                Some(RigLimb {
                    side: i.limb.side,
                    kind: i.kind,
                    welded: i.limb.welded,
                    bones: i.bones?,
                    tip: point(tip, tube_z(i, tip)),
                })
            })
            .collect(),
        lobes: lobes
            .iter()
            .map(|l| RigLobe {
                side: l.side,
                bone: l.bone,
                tip: point(l.tip, 0.0),
            })
            .collect(),
        face: layout.placement().is_some(),
        talks: layout.placement().is_some() && layout.talking_steps() > 0,
    };
    let motion = motion(&rig);
    let grounded = vec![0];
    let mut model = Model::new(parts, materials, bones, anchors, grounded, textures, motion);
    model.wild = Some(WildExtension {
        generation: layout.generation(),
        topology: layout.topology(),
        eyes: layout.eyes(),
        mouth: layout.mouth(),
        face: layout.placement().is_some(),
        talks: layout.talking_steps() > 0,
        depth,
        cut,
        limbs: infos
            .iter()
            .map(|i| WildLimb {
                pair: i.limb.pair,
                side: i.limb.side,
                welded: i.limb.welded,
                frozen: i.frozen,
                kind: i.kind,
                bones: i.bones,
                part: i.part,
            })
            .collect(),
        lobes: lobes
            .iter()
            .map(|l| Lobe {
                side: l.side,
                bone: l.bone,
            })
            .collect(),
    });
    Ok(model)
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Left => "L",
        Side::Right => "R",
    }
}

/// A limb's kind, from where its root and tip lie.
fn kind(info: &Info, h: &Heights) -> LimbKind {
    let spine = &info.limb.spine;
    let (root, tip) = (spine[0], spine[spine.len() - 1]);
    let up = root.1 - tip.1;
    let tip_u = h.u(tip.1);
    let length = info.length();
    let kind = if tip_u < 0.14 && up < 0.0 {
        LimbKind::Leg
    } else if up > 0.45 * length {
        LimbKind::Ear
    } else if up < -0.6 * length && tip_u < 0.22 {
        LimbKind::Leg
    } else {
        LimbKind::Side
    };
    // A limb rooted in or just above the planted band is held by it.
    if kind == LimbKind::Side && h.u(root.1) < h.plant + 0.12 {
        LimbKind::Leg
    } else {
        kind
    }
}

/// Freezes every welded limb that touches another away from the body: their
/// surfaces come within [`TOUCH`] beyond 30% of one's length.
fn freeze(infos: &mut [Info]) {
    let n = infos.len();
    let mut leader: Vec<usize> = (0..n).collect();
    fn find(leader: &mut [usize], mut i: usize) -> usize {
        while leader[i] != i {
            i = leader[i];
        }
        i
    }
    for i in 0..n {
        for j in 0..i {
            if !infos[i].limb.welded || !infos[j].limb.welded {
                continue;
            }
            let (a, b) = (&infos[i], &infos[j]);
            let touch = (0..=12).any(|k| {
                let f = 0.3 + 0.7 * f64::from(k) / 12.0;
                let p = a.point_at(f);
                let (d, g) = b.nearest(p);
                d - a.half_width_at(f) - b.half_width_at(g) < TOUCH
            });
            if touch {
                let (ri, rj) = (find(&mut leader, i), find(&mut leader, j));
                if ri != rj {
                    leader[ri] = rj;
                }
            }
        }
    }
    let roots: Vec<usize> = (0..n).map(|i| find(&mut leader, i)).collect();
    for i in 0..n {
        let clustered = roots
            .iter()
            .enumerate()
            .any(|(j, r)| j != i && *r == roots[i]);
        infos[i].frozen = clustered;
    }
}

/// The lobe arms: on each side with no side limb that is not frozen, the
/// most prominent bump of the trunk's outline clear of the planted band,
/// if it stands out at least [`LOBE_MIN`] of the trunk's mean radius.
fn lobe_arms(layout: &Layout, infos: &[Info], h: &Heights) -> Vec<LobeArm> {
    let trunk = layout.trunk();
    let (mut x0, mut y0, mut x1, mut y1) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for &(x, y) in trunk {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    let centre = [0.5 * (x0 + x1), 0.5 * (y0 + y1)];
    let tau = 2.0 * std::f64::consts::PI;
    let rays: Vec<f64> = (0..RAYS)
        .map(|k| {
            let angle = k as f64 / RAYS as f64 * tau;
            let (dx, dy) = (math::cos(angle), -math::sin(angle));
            let mut far: f64 = 0.0;
            for i in 0..trunk.len() {
                let (a, b) = (trunk[i], trunk[(i + 1) % trunk.len()]);
                let (ex, ey) = (b.0 - a.0, b.1 - a.1);
                let den = dx * ey - dy * ex;
                if den.abs() < 1e-12 {
                    continue;
                }
                let (ax, ay) = (a.0 - centre[0], a.1 - centre[1]);
                let t = (ax * ey - ay * ex) / den;
                let s = (ax * dy - ay * dx) / den;
                if t > 0.0 && (0.0..=1.0).contains(&s) {
                    far = far.max(t);
                }
            }
            far
        })
        .collect();
    let mean = rays.iter().sum::<f64>() / RAYS as f64;
    let at = |k: isize| rays[k.rem_euclid(RAYS as isize) as usize];
    let mut out = Vec::new();
    for side in [Side::Left, Side::Right] {
        if infos
            .iter()
            .any(|i| !i.frozen && i.kind == LimbKind::Side && i.limb.side == side)
        {
            continue;
        }
        let mut best: Option<(isize, f64, f64, f64)> = None;
        for d in -25..=25_isize {
            let k = if side == Side::Right {
                d
            } else {
                RAYS as isize / 2 - d
            };
            let r = at(k);
            if !(r >= at(k - 1) && r >= at(k + 1) && r >= at(k - 2) && r >= at(k + 2)) {
                continue;
            }
            // The lowest radius within 50 degrees one way, and whether the
            // radius rises again past it.
            let dip = |step: isize| {
                let (mut m, mut mi) = (r, 0);
                for e in 1..=25 {
                    let q = at(k + step * e);
                    if q > r {
                        break;
                    }
                    if q < m {
                        (m, mi) = (q, e);
                    }
                }
                let rise = mi > 0 && (mi + 1..=25).any(|e| at(k + step * e) > m + 0.3 * (r - m));
                (m, rise)
            };
            let (left, right) = (dip(-1), dip(1));
            if !left.1 && !right.1 {
                continue;
            }
            let base = left.0.max(right.0);
            let prominence = r - base;
            let angle = k as f64 / RAYS as f64 * tau;
            let py = centre[1] - math::sin(angle) * base * 0.9;
            if h.u(py) < h.plant + 0.08 {
                continue;
            }
            if best.is_none_or(|b| prominence > b.2) {
                best = Some((k, r, prominence, base));
            }
        }
        let Some((k, r, prominence, base)) = best else {
            continue;
        };
        if prominence < LOBE_MIN * mean {
            continue;
        }
        let reach = |step: isize| {
            let mut e = 1;
            while e < 40 && at(k + step * e) > r - prominence / 2.0 {
                e += 1;
            }
            e
        };
        let half = ((reach(-1) + reach(1)) as f64 / 2.0).max(7.0);
        let angle = k as f64 / RAYS as f64 * tau;
        let (ux, uy) = (math::cos(angle), -math::sin(angle));
        out.push(LobeArm {
            side,
            angle,
            half_width: half / RAYS as f64 * tau,
            base,
            prominence,
            tip: [centre[0] + ux * r, centre[1] + uy * r],
            joint: [centre[0] + ux * base * 0.9, centre[1] + uy * base * 0.9],
            bone: 0,
        });
    }
    out
}

/// What the skin weights are worked out from.
struct Weights<'a> {
    heights: &'a Heights,
    trunk: Trunk,
    /// The welded limbs that are drawn, frozen ones included.
    welded: Vec<&'a Info<'a>>,
    /// The trunk's outline, for how far outside it a point lies.
    trunk_edges: Option<Edges>,
    lobes: Vec<(f64, f64, f64, f64, usize)>,
    centre: [f64; 2],
}

impl<'a> Weights<'a> {
    fn new(
        layout: &Layout,
        infos: &'a [Info<'a>],
        lobes: &[LobeArm],
        heights: &'a Heights,
        trunk: Trunk,
    ) -> Self {
        let welded: Vec<&Info> = infos.iter().filter(|i| i.limb.welded).collect();
        let widest = welded
            .iter()
            .map(|i| 2.0 * i.limb.half_widths[0])
            .fold(0.0, f64::max);
        let trunk_edges =
            (!welded.is_empty()).then(|| Edges::new([layout.trunk()], 1.5 * widest + 1.0));
        let (mut x0, mut y0, mut x1, mut y1) = (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        );
        for &(x, y) in layout.trunk() {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        Self {
            heights,
            trunk,
            welded,
            trunk_edges,
            lobes: lobes
                .iter()
                .map(|l| (l.angle, l.half_width, l.base, l.prominence, l.bone))
                .collect(),
            centre: [0.5 * (x0 + x1), 0.5 * (y0 + y1)],
        }
    }

    /// A limb's own weights a fraction `f` of the way along it, or the
    /// trunk's for a frozen limb at canvas height `y`.
    fn limb(&self, info: &Info, f: f64, y: f64) -> Vec<(usize, f64)> {
        let Some([b0, b1, b2]) = info.bones else {
            return self.trunk.chain(self.heights, y);
        };
        let w0 = 1.0 - smoothstep(0.0, 0.42, f);
        let w2 = smoothstep(0.42, 0.85, f);
        vec![(b0, w0), (b1, (1.0 - w0 - w2).max(0.0)), (b2, w2)]
    }

    /// Hands the lower skin over to `root` by the planted band.
    fn planted(&self, out: Vec<(usize, f64)>, y: f64) -> Vec<(usize, f64)> {
        let root = 1.0 - smoothstep(0.0, self.heights.plant, self.heights.u(y));
        let mut out: Vec<(usize, f64)> = out
            .into_iter()
            .map(|(b, w)| (b, w * (1.0 - root)))
            .collect();
        out.push((self.trunk.root, root));
        out
    }

    /// The bones pulling on a body vertex at canvas point `p`.
    fn body(&self, p: [f64; 2]) -> Vec<(usize, f64)> {
        let h = self.heights;
        let mut out = self.trunk.chain(h, p[1]);
        if let Some(edges) = &self.trunk_edges {
            let mut near: Vec<(f64, f64, &Info)> = self
                .welded
                .iter()
                .map(|i| {
                    let (d, f) = i.nearest(p);
                    (d, f, *i)
                })
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.index.cmp(&b.2.index)));
            let (d1, f1, first) = near[0];
            let w0 = 2.0 * first.limb.half_widths[0];
            let outside = -edges.signed(p);
            let mut take = smoothstep(-0.5 * w0, 1.2 * w0, outside);
            if let Some(&(d2, _, _)) = near.get(1) {
                take *= smoothstep(1.0, 8.0, d2 - d1);
            }
            take *= 1.0 - smoothstep(0.5 * w0, 1.5 * w0 + 6.0, d1);
            if take > 0.0 {
                let own = self.limb(first, f1, p[1]);
                out = out
                    .into_iter()
                    .map(|(b, w)| (b, w * (1.0 - take)))
                    .chain(own.into_iter().map(|(b, w)| (b, w * take)))
                    .collect();
            }
        }
        let (dx, dy) = (p[0] - self.centre[0], p[1] - self.centre[1]);
        let rho = (dx * dx + dy * dy).sqrt();
        let pi = std::f64::consts::PI;
        for &(angle, half, base, prominence, bone) in &self.lobes {
            let mut turn = math::atan2(-dy, dx) - angle;
            while turn > pi {
                turn -= 2.0 * pi;
            }
            while turn < -pi {
                turn += 2.0 * pi;
            }
            let share = (1.0 - smoothstep(0.5 * half, 2.6 * half, turn.abs()))
                * smoothstep(0.5 * base, base + 0.7 * prominence, rho)
                * smoothstep(h.plant, h.plant + 0.15, h.u(p[1]));
            if share > 0.0 {
                out = out
                    .into_iter()
                    .map(|(b, w)| (b, w * (1.0 - share)))
                    .collect();
                out.push((bone, share));
            }
        }
        self.planted(out, p[1])
    }

    /// The bones pulling on a vertex of a layered limb's tube at canvas
    /// point `p`.
    fn tube(&self, info: &Info, tube: &Tube, p: [f64; 2]) -> Vec<(usize, f64)> {
        let spine: Vec<(f64, f64)> = tube.spine.iter().map(|q| (q[0], q[1])).collect();
        let along = arclengths(&spine);
        let (_, f) = nearest_on(&spine, &along, p);
        // The tube may be shorter than the limb; measure along the limb.
        let f = f * along[along.len() - 1] / info.length();
        self.planted(self.limb(info, f, p[1]), p[1])
    }
}

/// `mesh`, in canvas units, leaned by `lean` and moved to model space for a
/// creature cut at `cut`: positions as [`super::to_model`] gives them after
/// the lean, normals turned to match, and each triangle's winding reversed
/// for the flip of y. Projection coordinates stay in canvas units.
fn leaned(mesh: &Mesh, lean: f64, cut: f64) -> Mesh {
    let mut out = mesh.clone();
    for p in &mut out.positions {
        *p = super::to_model([p[0], p[1]], p[2] + lean * (cut - p[1]), cut);
    }
    for n in &mut out.normals {
        let m = [n[0], n[1] + lean * n[2], n[2]];
        let l = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
        *n = [m[0] / l, -m[1] / l, m[2] / l].map(|v| v + 0.0);
    }
    for t in &mut out.triangles {
        t.swap(1, 2);
    }
    out
}

/// Tags textured front only the triangles that face the front and whose
/// projection overlaps the face canvas; none without a face.
fn tag_face(mesh: &mut Mesh, layout: &Layout) {
    let Some(canvas) = layout.face_canvas() else {
        mesh.textured_front.fill(false);
        return;
    };
    let b = canvas.bounds();
    let square = [b.left, b.top, b.right, b.bottom];
    for (t, corners) in mesh.triangles.iter().enumerate() {
        let facing = crate::model::facing(mesh, t) == crate::model::Facing::Front;
        let projected = corners.map(|i| mesh.projection[i as usize]);
        mesh.textured_front[t] = facing && overlaps(projected, square);
    }
}

/// Whether a triangle meets the box `[left, top, right, bottom]`, edges
/// included.
pub(super) fn overlaps(t: [[f64; 2]; 3], b: [f64; 4]) -> bool {
    let (lo_x, hi_x) = (
        t[0][0].min(t[1][0]).min(t[2][0]),
        t[0][0].max(t[1][0]).max(t[2][0]),
    );
    let (lo_y, hi_y) = (
        t[0][1].min(t[1][1]).min(t[2][1]),
        t[0][1].max(t[1][1]).max(t[2][1]),
    );
    if hi_x < b[0] || lo_x > b[2] || hi_y < b[1] || lo_y > b[3] {
        return false;
    }
    let corners = [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]];
    let area =
        (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0]);
    for k in 0..3 {
        let (a, c) = (t[k], t[(k + 1) % 3]);
        // Every corner strictly outside this edge separates them.
        let outside = corners.iter().all(|q| {
            let side = (c[0] - a[0]) * (q[1] - a[1]) - (c[1] - a[1]) * (q[0] - a[0]);
            side * area < 0.0
        });
        if outside {
            return false;
        }
    }
    true
}

/// The anchors: `ground` at the contact point; `headTop` above the highest
/// rest point plus [`HEAD_TOP_CLEARANCE`]; `face` at the face box's centre
/// on the body's front, or for a faceless creature at the body vertex
/// nearest the axis with the largest rest z; and `hand.L`, `hand.R` at the
/// tip of each side's reaction hand: a side limb, else a lobe arm, else an
/// ear, absent with none.
#[allow(clippy::too_many_arguments)]
fn anchors(
    layout: &Layout,
    shape: &Shape,
    bones: &[Bone],
    trunk: Trunk,
    infos: &[Info],
    lobes: &[LobeArm],
    top: f64,
    point: &dyn Fn([f64; 2], f64) -> [f64; 3],
    body: &Mesh,
) -> Vec<Anchor> {
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]].map(|v| v + 0.0);
    let head = bones[trunk.head].joint;
    let mut out = vec![
        Anchor::new("ground", None, [0.0; 3]),
        Anchor::new(
            "headTop",
            Some(trunk.head),
            sub([0.0, top + HEAD_TOP_CLEARANCE, 0.0], head),
        ),
    ];
    let face = layout
        .face_box()
        .and_then(|b| {
            let p = [AXIS, 0.5 * (b.top + b.bottom)];
            front_z(&shape.body.mesh, p).map(|z| point(p, z))
        })
        .unwrap_or_else(|| faceless_face(body));
    out.push(Anchor::new("face", Some(trunk.head), sub(face, head)));
    for (side, name) in [(Side::Left, "hand.L"), (Side::Right, "hand.R")] {
        let limb_hand = |kind: LimbKind| {
            infos
                .iter()
                .find(|i| i.kind == kind && i.limb.side == side && i.bones.is_some())
        };
        let tube_z = |info: &Info, p: [f64; 2]| {
            shape
                .tubes
                .iter()
                .find(|t| t.limb == info.index)
                .map_or(0.0, |t| t.z_at(p))
        };
        let hand = if let Some(info) = limb_hand(LimbKind::Side) {
            let tip = info.point_at(1.0);
            Some((info.bones.map(|b| b[2]), point(tip, tube_z(info, tip))))
        } else if let Some(lobe) = lobes.iter().find(|l| l.side == side) {
            Some((Some(lobe.bone), point(lobe.tip, 0.0)))
        } else {
            limb_hand(LimbKind::Ear).map(|info| {
                let tip = info.point_at(1.0);
                (info.bones.map(|b| b[2]), point(tip, tube_z(info, tip)))
            })
        };
        if let Some((Some(bone), tip)) = hand {
            out.push(Anchor::new(name, Some(bone), sub(tip, bones[bone].joint)));
        }
    }
    out
}

/// A faceless creature's face point: of the body's vertices with the
/// smallest distance to the axis, the one with the largest rest z, ties
/// going to the lower index.
fn faceless_face(body: &Mesh) -> [f64; 3] {
    let mut best = 0;
    for (i, p) in body.positions.iter().enumerate() {
        let q = body.positions[best];
        let (d, e) = (p[0].abs(), q[0].abs());
        if d < e || (d == e && p[2] > q[2]) {
            best = i;
        }
    }
    body.positions[best]
}
