//! The builder: the bones the creature asks for, reduced to fit
//! [`MAX_BONES`], the skin weights, the anchors and the finished model.
//!
//! The trunk is laid out by the body's own height H, from its top to its
//! bottom, as Wild++'s is by the creature's: `body`, `chest` and `head`
//! share it, the head's share rising to a little above the face's centre.
//! Whatever lies within [`PLANT_FLOOR`] of the floor follows `root`, so a
//! body that sits on the floor keeps its base there.

use avatar_sprouts::layout::{Layout, Side, Version};
use avatar_sprouts::GENOME_LEN;
use avatar_svg::wild::Scheme;
use avatar_svg::Mood;

use super::berry::{self, is_berry, Drupelets};
use super::body;
use super::coat;
use super::depth::Depth;
use super::grown::{Lopside, LEAST_TRIANGLES};
use super::hands::{self, HandKind, Pick};
use super::materials::{Look, Materials};
use super::moods;
use super::motion::{motion, Rig, RigLimb};
use super::plan::{Class, Parent, Plan, Weights};
use super::shoots::{self, arclengths, Ctx};
use super::solids::{joined, Density};
use super::textures::{self, face_canvas};
use super::{
    to_model, Source, SproutAxis, SproutCoatSite, SproutHand, SproutOrgan, SproutRoot, SproutShoot,
    SproutsError, SproutsExtension, SCALE,
};
use crate::inflated::{
    self, faceless_face, front_z, mend, smoothstep, Bend, HandCandidate, HandSide,
};
use crate::mesh::{Mesh, Solid};
use crate::model::{Bone, BuildOptions, GroundShadow, Model, Part, Skin, BORDER_SHARE, FACE};

/// The most bones a Sprout has: the renderer's joint palette is a storage
/// buffer, so this is a budget every genome is built within.
pub const MAX_BONES: usize = 256;

/// The most triangles a Sprout is built with: past it, its shoots, curls,
/// roots and coat are meshed again more coarsely ([`Density`]).
pub const TRIANGLE_CAP: usize = 12_000;

/// How far above the floor, in canvas units, a vertex still follows
/// `root` wholly; the share fades to none over as far again.
pub const PLANT_FLOOR: f64 = 3.0;

/// A reduction made to bring a creature within [`MAX_BONES`], in the order
/// they are tried, each with how many bones it saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reduction {
    /// Every leaflet's, needle's and rachis bone merged into its leaf's
    /// base bone.
    MergedLeaflets(usize),
    /// Each petal hinge after the first of a head shares the hinge of the
    /// petal before it, two petals to a hinge.
    SharedPetalHinges(usize),
    /// Coat sites made rigid to `body` and left unbristled, from the back
    /// of the ring (the viewer's left, away from the stage camera) forward.
    RigidCoat(usize),
    /// Crozier chains shortened to two bones.
    ShortCroziers(usize),
    /// Simple blades' fold bones merged into their leaves' base bones.
    MergedFolds(usize),
    /// Stem chains past their first bone merged into it.
    ShortStems(usize),
    /// Every organ bone left merged into the bone its organ hangs on, or
    /// made rigid to `body` for an organ at a shoot's foot.
    MergedOrgans(usize),
}

/// What became of a requested bone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fate {
    Keep,
    /// Merged into another request.
    Into(usize),
    /// Made rigid to `body`.
    Body,
}

/// The fates of `reqs` within `room` bones, and the reductions made.
fn reduce(plan: &Plan, room: usize) -> (Vec<Fate>, Vec<Reduction>) {
    let reqs = &plan.reqs;
    let mut fate = vec![Fate::Keep; reqs.len()];
    let mut made = Vec::new();
    let count = |fate: &[Fate]| fate.iter().filter(|f| **f == Fate::Keep).count();
    let over = |fate: &[Fate]| count(fate) > room;
    if !over(&fate) {
        return (fate, made);
    }
    let mut n = 0;
    for (i, r) in reqs.iter().enumerate() {
        if let Class::Leaflet { leaf } | Class::Rachis { leaf, .. } = r.class {
            fate[i] = Fate::Into(leaf);
            n += 1;
        }
    }
    made.push(Reduction::MergedLeaflets(n));
    if !over(&fate) {
        return (fate, made);
    }
    let mut n = 0;
    for (i, r) in reqs.iter().enumerate() {
        if let Class::Petal { head, k } = r.class {
            if k % 2 == 1 {
                let before = reqs[..i]
                    .iter()
                    .rposition(|q| q.class == Class::Petal { head, k: k - 1 });
                if let Some(b) = before {
                    fate[i] = Fate::Into(b);
                    n += 1;
                }
            }
        }
    }
    made.push(Reduction::SharedPetalHinges(n));
    if !over(&fate) {
        return (fate, made);
    }
    let mut sites: Vec<(usize, [f64; 3])> = reqs
        .iter()
        .enumerate()
        .filter(|(_, r)| matches!(r.class, Class::Coat { .. }))
        .map(|(i, r)| (i, r.joint))
        .collect();
    sites.sort_by(|a, b| {
        a.1[0]
            .total_cmp(&b.1[0])
            .then(a.1[1].total_cmp(&b.1[1]))
            .then(a.0.cmp(&b.0))
    });
    let mut n = 0;
    for (i, _) in sites {
        if !over(&fate) {
            break;
        }
        fate[i] = Fate::Body;
        n += 1;
    }
    made.push(Reduction::RigidCoat(n));
    if !over(&fate) {
        return (fate, made);
    }
    let mut n = 0;
    for (i, r) in reqs.iter().enumerate() {
        if let Class::Crozier { first, k } = r.class {
            if k >= 2 {
                let second = reqs
                    .iter()
                    .position(|q| q.class == Class::Crozier { first, k: 1 })
                    .unwrap_or(first);
                fate[i] = Fate::Into(second);
                n += 1;
            }
        }
    }
    made.push(Reduction::ShortCroziers(n));
    if !over(&fate) {
        return (fate, made);
    }
    let mut n = 0;
    for (i, r) in reqs.iter().enumerate() {
        if matches!(r.class, Class::Fold { .. }) {
            if let Parent::Req(p) = r.parent {
                fate[i] = Fate::Into(p);
                n += 1;
            }
        }
    }
    made.push(Reduction::MergedFolds(n));
    if !over(&fate) {
        return (fate, made);
    }
    let mut n = 0;
    for (i, r) in reqs.iter().enumerate() {
        if r.class == Class::Stem {
            if let Parent::Req(p) = r.parent {
                if reqs[p].class == Class::Stem
                    && reqs[p].name.rsplit_once('.').map(|x| x.0)
                        == r.name.rsplit_once('.').map(|x| x.0)
                {
                    fate[i] = Fate::Into(p);
                    n += 1;
                }
            }
        }
    }
    made.push(Reduction::ShortStems(n));
    if !over(&fate) {
        return (fate, made);
    }
    let mut n = 0;
    for (i, r) in reqs.iter().enumerate() {
        if r.class == Class::Stem || matches!(r.class, Class::Coat { .. }) || fate[i] != Fate::Keep
        {
            continue;
        }
        fate[i] = match r.parent {
            Parent::Req(p) => Fate::Into(p),
            _ => Fate::Body,
        };
        n += 1;
    }
    made.push(Reduction::MergedOrgans(n));
    (fate, made)
}

/// The heights the trunk is laid out by, in canvas units.
struct Heights {
    ground: f64,
    bottom: f64,
    height: f64,
    chest: f64,
    head_from: f64,
    head_to: f64,
}

impl Heights {
    /// The share of the body's height a canvas y lies above its bottom.
    fn u(&self, y: f64) -> f64 {
        (self.bottom - y) / self.height
    }

    /// The body, chest and head shares at canvas y.
    fn chain(&self, y: f64) -> [f64; 3] {
        let u = self.u(y);
        let body = 1.0 - smoothstep(0.0, self.chest + 0.12, u);
        let head = smoothstep(self.head_from, self.head_to, u);
        [body, (1.0 - body - head).max(0.0), head]
    }

    /// The share of `root` at canvas y: whole within [`PLANT_FLOOR`] of the
    /// floor, fading to none over as far again.
    fn planted(&self, y: f64) -> f64 {
        1.0 - smoothstep(PLANT_FLOOR, 2.0 * PLANT_FLOOR, self.ground - y)
    }
}

/// The trunk bones' indices.
#[derive(Clone, Copy)]
struct Trunk {
    root: usize,
    body: usize,
    chest: usize,
    head: usize,
}

impl Trunk {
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

    fn skin(&self, h: &Heights, y: f64) -> Vec<(usize, f64)> {
        let [b, c, hd] = h.chain(y);
        let share = h.planted(y);
        vec![
            (self.body, b * (1.0 - share)),
            (self.chest, c * (1.0 - share)),
            (self.head, hd * (1.0 - share)),
            (self.root, share),
        ]
    }
}

/// The share of a polyline's length at its point nearest `p`.
pub(super) fn nearest_fraction(spine: &[[f64; 2]], along: &[f64], p: [f64; 2]) -> f64 {
    let length = along[along.len() - 1];
    let mut best = (f64::INFINITY, 0.0);
    for k in 0..spine.len().saturating_sub(1) {
        let (a, b) = (spine[k], spine[k + 1]);
        let ab = [b[0] - a[0], b[1] - a[1]];
        let ap = [p[0] - a[0], p[1] - a[1]];
        let l = ab[0] * ab[0] + ab[1] * ab[1];
        let u = if l > 0.0 {
            ((ap[0] * ab[0] + ap[1] * ab[1]) / l).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = [ap[0] - u * ab[0], ap[1] - u * ab[1]];
        let d = d[0] * d[0] + d[1] * d[1];
        if d < best.0 {
            let s = along[k] + u * (along[k + 1] - along[k]);
            best = (d, if length > 0.0 { s / length } else { 0.0 });
        }
    }
    best.1
}

/// Which span of a blade carries the place at share `f` of its midrib, cut
/// at `splits`, and how much the next span does. The blade is handed from one
/// span's pair of bones to the next, evenly, between the spans' middles, so
/// that it bends along its length.
pub(super) fn span_at(splits: &[f64], f: f64) -> (usize, f64) {
    let middles: Vec<f64> = splits.windows(2).map(|w| 0.5 * (w[0] + w[1])).collect();
    let k = middles.iter().rposition(|m| *m <= f).unwrap_or(0);
    let u = if k + 1 < middles.len() && f > middles[k] {
        (f - middles[k]) / (middles[k + 1] - middles[k])
    } else {
        0.0
    };
    (k, u)
}

/// The signed distance of `p` from the polyline `midrib` in the plane,
/// positive on the side its direction turns clockwise on the page toward.
fn side_distance(midrib: &[[f64; 2]], p: [f64; 2]) -> f64 {
    let mut best = (f64::INFINITY, 0.0);
    for w in midrib.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ab = [b[0] - a[0], b[1] - a[1]];
        let l = ab[0] * ab[0] + ab[1] * ab[1];
        let t = if l > 0.0 {
            (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / l).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = [p[0] - a[0] - t * ab[0], p[1] - a[1] - t * ab[1]];
        let dd = d[0] * d[0] + d[1] * d[1];
        if dd < best.0 {
            let cross = ab[0] * (p[1] - a[1]) - ab[1] * (p[0] - a[0]);
            best = (dd, if cross >= 0.0 { dd.sqrt() } else { -dd.sqrt() });
        }
    }
    best.1
}

/// Builds the model; see [`super::build_layout`].
pub(super) fn build(
    layout: &Layout,
    genome: &[u8; GENOME_LEN],
    options: BuildOptions,
    most_bones: usize,
) -> Result<Model, SproutsError> {
    let depth = Depth::new(genome);
    let ground = layout.ground_y();
    let axis = layout.axis_x();
    let canvas = face_canvas(layout);
    let rest_shoots = layout.shoots(Mood::Neutral);
    let rest_roots = layout.roots(Mood::Neutral);
    let rest_coat = layout.coat(Mood::Neutral);
    // Where the drawing has a point of the even body, and the point of the
    // even body the drawing has somewhere: the same, unless the creature is
    // lopsided. The trunk is laid out by the even body's heights.
    let lopside = Lopside::of(layout);
    let drawn = |p: [f64; 2]| lopside.as_ref().map_or(p, |l| l.at(p));
    let even = |p: [f64; 2]| lopside.as_ref().map_or(p, |l| l.even(p));
    let grown = layout.version() == Version::V4;
    let hand_plan = hands::plan(layout, lopside.as_ref(), &rest_shoots);
    // The shoots, curls, roots and coat, meshed again more coarsely while
    // the creature is over the triangle cap. A grown creature's body is made
    // last, to fit in what they leave, except a berry's, as its drupelets need
    // it.
    let body_in = |room| body::body(layout, &depth, ground, canvas.map(|c| c.bounds()), room);
    let berry = is_berry(layout);
    let first = if berry {
        Some(body_in(berry::TRIANGLES)?)
    } else {
        (!grown).then(|| body_in(TRIANGLE_CAP)).transpose()?
    };
    // The body where the drawing has it.
    let bent = |body: &Mesh| {
        let mut out = match &lopside {
            Some(_) => Bend::new(&drawn, 1.0).mesh(body),
            None => body.clone(),
        };
        if grown {
            mend(&mut out);
            // A lump the bend moves down still stands on the floor.
            for p in &mut out.positions {
                p[1] = p[1].min(ground);
            }
        }
        out
    };
    // A berry's drupelets lie on its finished body.
    let drupelets = match &first {
        Some(body) if berry => Some(Drupelets::new(layout, &bent(&body.solid.mesh))),
        _ => None,
    };
    let knobs_in = |room: usize| {
        let solids = drupelets.as_ref().map(|d| d.solids(room, ground));
        solids.unwrap_or_default()
    };
    let count = |knobs: &[Solid]| -> usize { knobs.iter().map(|k| k.mesh.triangles.len()).sum() };
    let mut knobs = knobs_in(Drupelets::TRIANGLES);
    let body_triangles = first.as_ref().map_or(LEAST_TRIANGLES, |b| {
        b.solid.mesh.triangles.len() + count(&knobs)
    });
    let mut density = Density::finest(grown);
    let (plan, shoot_reqs, coat_reqs, room) = loop {
        let mut plan = Plan::default();
        let cx = Ctx {
            layout,
            depth: &depth,
            ground,
            hands: &hand_plan,
            lopside: lopside.as_ref(),
            density,
        };
        let shoot_reqs = shoots::shoots(&cx, &mut plan, &rest_shoots);
        shoots::curls(&cx, &mut plan);
        shoots::roots(&cx, &mut plan, &rest_roots);
        let coat_reqs = rest_coat
            .as_ref()
            .map(|c| coat::coat(&cx, &mut plan, c))
            .unwrap_or_default();
        let triangles = body_triangles
            + plan
                .pieces
                .iter()
                .map(|p| p.solid.mesh.triangles.len())
                .sum::<usize>();
        match density.coarser() {
            Some(coarser) if triangles > TRIANGLE_CAP => density = coarser,
            _ => {
                let room = TRIANGLE_CAP.saturating_sub(triangles - body_triangles);
                if let Some(b) = first.as_ref().filter(|_| triangles > TRIANGLE_CAP) {
                    knobs = knobs_in(room.saturating_sub(b.solid.mesh.triangles.len()));
                }
                break (plan, shoot_reqs, coat_reqs, room.max(LEAST_TRIANGLES));
            }
        }
    };
    let body = match first {
        Some(body) => body,
        None => body_in(room)?,
    };
    let mut drawn_body = bent(&body.solid.mesh);
    let mut body_heights: Vec<f64> = body.solid.mesh.positions.iter().map(|p| p[1]).collect();
    let trunk_only = drawn_body.clone();
    if !knobs.is_empty() {
        let all: Vec<Mesh> = std::iter::once(drawn_body)
            .chain(knobs.into_iter().map(|k| k.mesh))
            .collect();
        drawn_body = all_of(all);
        let more = &drawn_body.positions[body_heights.len()..];
        body_heights.extend(more.iter().map(|p| even([p[0], p[1]])[1]));
    }

    // The trunk's heights, from the extent of the outline the body was
    // inflated from, so neither the depth bytes nor the colours move a
    // bone.
    let [top, bottom] = body.extent;
    let height = (bottom - top).max(1.0);
    let face_y = layout
        .face_box()
        .map_or(0.5 * (top + bottom), |b| 0.5 * (b.top + b.bottom));
    let mut h = Heights {
        ground,
        bottom,
        height,
        chest: 0.0,
        head_from: 0.0,
        head_to: 0.0,
    };
    h.head_to = (h.u(face_y) + 0.05).clamp(0.32, 0.85);
    h.head_from = (h.head_to - 0.35).max(0.1);
    h.chest = (h.head_from * 0.6).max(0.1);

    let point = |p: [f64; 3]| to_model([p[0], p[1]], p[2], axis, ground);
    // A joint of the trunk, on the axis of the even body.
    let on_axis = |y: f64| {
        let [x, y] = drawn([axis, y]);
        point([x, y, 0.0])
    };
    let mut bones: Vec<Bone> = Vec::new();
    let mut add = |name: String, parent: Option<usize>, joint: [f64; 3]| {
        bones.push(Bone::new(name, parent, joint));
        bones.len() - 1
    };
    let root = add("root".into(), None, [0.0; 3]);
    let body_bone = add("body".into(), Some(root), [0.0; 3]);
    let chest = add(
        "chest".into(),
        Some(body_bone),
        on_axis(bottom - h.chest * height),
    );
    let head = add(
        "head".into(),
        Some(chest),
        on_axis(bottom - h.head_from * height),
    );
    let trunk = Trunk {
        root,
        body: body_bone,
        chest,
        head,
    };

    // The requested bones, reduced to fit.
    let bones_wanted = 4 + plan.reqs.len();
    let (fate, reductions) = reduce(&plan, most_bones.max(4) - 4);
    let mut bone_of = vec![0_usize; plan.reqs.len()];
    let parent_bone = |p: Parent, bone_of: &[usize]| match p {
        Parent::Trunk(y) => trunk.parent_at(&h, y),
        Parent::Chest => chest,
        Parent::Req(r) => bone_of[r],
    };
    for (i, r) in plan.reqs.iter().enumerate() {
        bone_of[i] = match fate[i] {
            Fate::Keep => {
                let parent = parent_bone(r.parent, &bone_of);
                add(r.name.clone(), Some(parent), point(r.joint))
            }
            Fate::Into(t) => bone_of[t],
            Fate::Body => body_bone,
        };
    }
    let _ = add;

    let follow = |p: Parent| -> Vec<(usize, f64)> {
        match p {
            Parent::Trunk(at) => trunk.skin(&h, at),
            Parent::Chest => vec![(chest, 1.0)],
            Parent::Req(r) => vec![(bone_of[r], 1.0)],
        }
    };
    let influences = |w: &Weights, p: [f64; 3]| -> Vec<(usize, f64)> {
        match w {
            Weights::Body => vec![(body_bone, 1.0)],
            Weights::Root => vec![(root, 1.0)],
            Weights::Rigid(r) => vec![(bone_of[*r], 1.0)],
            Weights::Follow(parent) => follow(*parent),
            Weights::Chain {
                bones: chain,
                at,
                spine,
                from,
                blend,
            } => {
                let along = arclengths(spine);
                let length = along[along.len() - 1];
                let f = if spine.len() >= 2 {
                    nearest_fraction(spine, &along, [p[0], p[1]])
                } else {
                    0.0
                };
                let mut own = Vec::new();
                let last = at.len() - 1;
                if f >= at[last] {
                    own.push((bone_of[chain[last]], 1.0));
                } else {
                    let k = at.iter().rposition(|a| *a <= f).unwrap_or(0);
                    let u = smoothstep(at[k], at[k + 1], f);
                    own.push((bone_of[chain[k]], 1.0 - u));
                    own.push((bone_of[chain[k + 1]], u));
                }
                let s = f * length;
                let k = if *blend > 0.0 {
                    smoothstep(0.0, *blend, s)
                } else {
                    1.0
                };
                if k >= 1.0 {
                    return own;
                }
                let base = match from {
                    Parent::Trunk(_) => trunk.skin(&h, even([p[0], p[1]])[1]),
                    other => follow(*other),
                };
                own.into_iter()
                    .map(|(b, w)| (b, w * k))
                    .chain(base.into_iter().map(|(b, w)| (b, w * (1.0 - k))))
                    .collect()
            }
            Weights::Leg { hip, ankle } => {
                let d = [ankle[0] - hip[0], ankle[1] - hip[1]];
                let l = d[0] * d[0] + d[1] * d[1];
                let t = if l > 0.0 {
                    (((p[0] - hip[0]) * d[0] + (p[1] - hip[1]) * d[1]) / l).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let r = smoothstep(0.2, 1.0, t).max(h.planted(p[1]));
                vec![(body_bone, 1.0 - r), (root, r)]
            }
            Weights::Fold {
                folds,
                splits,
                midrib,
                half_width,
            } => {
                let s = side_distance(midrib, [p[0], p[1]]);
                let band = 0.1 * half_width.max(0.1);
                let r = smoothstep(-band, band, s);
                let f = if midrib.len() >= 2 {
                    nearest_fraction(midrib, &arclengths(midrib), [p[0], p[1]])
                } else {
                    0.0
                };
                let (k, u) = span_at(splits, f);
                let pair = |k: usize, share: f64| {
                    [
                        (bone_of[folds[k][0]], (1.0 - r) * share),
                        (bone_of[folds[k][1]], r * share),
                    ]
                };
                let mut out = pair(k, 1.0 - u).to_vec();
                if u > 0.0 {
                    out.extend(pair(k + 1, u));
                }
                out
            }
        }
    };

    // The canvas mesh moved to model space: positions as to_model gives
    // them, normals turned to match, and each triangle's winding reversed
    // for the flip of y.
    let to_model_mesh = |m: &Mesh| {
        let mut out = m.clone();
        for p in &mut out.positions {
            *p = to_model([p[0], p[1]], p[2], axis, ground);
        }
        for n in &mut out.normals {
            *n = [n[0], -n[1], n[2]].map(|v| v + 0.0);
        }
        for t in &mut out.triangles {
            t.swap(1, 2);
        }
        out
    };

    let mut materials = Materials::new(layout.colours(), depth.gloss);
    let mut parts = Vec::new();
    let mut sources = Vec::new();
    let mut body_mesh = to_model_mesh(&drawn_body);
    inflated::tag_textured_front(&mut body_mesh, canvas.map(|c| c.bounds()));
    let pulls: Vec<Vec<(usize, f64)>> = body_heights.iter().map(|y| trunk.skin(&h, *y)).collect();
    let skin = Skin::blended(&body_mesh.positions, &pulls);
    let mut body_part = Part::new("body", 0, body_mesh, skin);
    if canvas.is_some() {
        body_part = body_part.with_face_slot(FACE);
    }
    parts.push(body_part);
    sources.push(Source::Body);
    // The pieces of one source in one colour and look make one part.
    let mut groups: Vec<(Source, avatar_svg::Rgb, Look, Vec<usize>)> = Vec::new();
    for (i, piece) in plan.pieces.iter().enumerate() {
        match groups
            .iter_mut()
            .find(|g| g.0 == piece.source && g.1 == piece.colour && g.2 == piece.look)
        {
            Some(g) => g.3.push(i),
            None => groups.push((piece.source, piece.colour, piece.look, vec![i])),
        }
    }
    for (g, (source, colour, look, members)) in groups.iter().enumerate() {
        let first = &plan.pieces[members[0]].name;
        let stem = first.split('#').next().unwrap_or(first).to_owned();
        let before = groups[..g].iter().filter(|x| x.0 == *source).count();
        let name = if before == 0 {
            stem
        } else {
            format!("{stem}#{before}")
        };
        let solids: Vec<Solid> = members
            .iter()
            .map(|&i| plan.pieces[i].solid.clone())
            .collect();
        let canvas = joined(&solids).expect("a group has a piece").mesh;
        let pulls: Vec<Vec<(usize, f64)>> = members
            .iter()
            .flat_map(|&i| {
                let piece = &plan.pieces[i];
                piece
                    .solid
                    .mesh
                    .positions
                    .iter()
                    .map(|p| influences(&piece.weights, *p))
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut mesh = to_model_mesh(&canvas);
        if grown {
            mend(&mut mesh);
        }
        mesh.textured_front.fill(false);
        let one = pulls[0].first().map(|p| p.0);
        let rigid = pulls
            .iter()
            .all(|p| p.len() == 1 && Some(p[0].0) == one && p[0].1 > 0.0);
        let skin = match (rigid, one) {
            (true, Some(bone)) => Skin::Rigid { bone },
            _ => Skin::blended(&mesh.positions, &pulls),
        };
        let material = materials.add(*colour, *look);
        parts.push(Part::new(name, material, mesh, skin));
        sources.push(*source);
    }
    let part_of = |s: Source| sources.iter().position(|x| *x == s);

    // The extension's view of the shoots, roots and coat.
    let resolve = |reqs: &[usize]| -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        for r in reqs {
            if fate[*r] == Fate::Keep && !out.contains(&bone_of[*r]) {
                out.push(bone_of[*r]);
            }
        }
        out
    };
    let shoots_ext: Vec<SproutShoot> = rest_shoots
        .iter()
        .enumerate()
        .map(|(si, s)| SproutShoot {
            place: s.place,
            side: s.side,
            welded: s.welded,
            axes: s
                .axes
                .iter()
                .enumerate()
                .map(|(ai, a)| SproutAxis {
                    welded: a.welded,
                    bones: resolve(&shoot_reqs[si].axes[ai]),
                    part: part_of(Source::Axis {
                        shoot: si,
                        axis: ai,
                    }),
                })
                .collect(),
            organs: s
                .organs
                .iter()
                .enumerate()
                .map(|(oi, o)| SproutOrgan {
                    kind: o.kind,
                    axis: o.axis,
                    side: side_of(even([o.base.0, o.base.1])[0], axis),
                    parts: sources
                        .iter()
                        .enumerate()
                        .filter(|(_, x)| {
                            **x == Source::Organ {
                                shoot: si,
                                organ: oi,
                            }
                        })
                        .map(|(i, _)| i)
                        .collect(),
                    bones: resolve(&shoot_reqs[si].organs[oi]),
                    host: o
                        .axis
                        .and_then(|a| part_of(Source::Axis { shoot: si, axis: a }))
                        .unwrap_or(0),
                })
                .collect(),
        })
        .collect();
    let roots_ext: Vec<SproutRoot> = rest_roots
        .iter()
        .enumerate()
        .map(|(ri, r)| SproutRoot {
            side: r.side,
            back: r.back,
            leg: part_of(Source::Root {
                root: ri,
                support: false,
            }),
            support: part_of(Source::Root {
                root: ri,
                support: true,
            })
            .into_iter()
            .collect(),
        })
        .collect();
    let coat_ext: Vec<SproutCoatSite> = coat_reqs
        .iter()
        .enumerate()
        .map(|(i, (req, tips))| SproutCoatSite {
            bone: (fate[*req] == Fate::Keep).then(|| bone_of[*req]),
            parts: part_of(Source::Coat { site: i }).into_iter().collect(),
            tips: tips.iter().map(|t| point(*t)).collect(),
        })
        .collect();
    let curls_ext: Vec<Option<usize>> = (0..layout.body().curls.len())
        .map(|i| part_of(Source::Curl(i)))
        .collect();

    // The hands.
    let mut hand_ext: [Option<SproutHand>; 2] = [None, None];
    let mut candidates: Vec<HandCandidate<HandKind>> = Vec::new();
    let mut limbs: Vec<RigLimb> = Vec::new();
    for (slot, pick) in hand_plan.sides.iter().enumerate() {
        let Some((kind, pick)) = pick else {
            continue;
        };
        let hand = hand_of(
            *kind,
            *pick,
            &rest_shoots,
            &shoot_reqs,
            &fate,
            &bone_of,
            &point,
        );
        let Some((hand, chain)) = hand else {
            continue;
        };
        candidates.push(HandCandidate {
            kind: *kind,
            side: if slot == 0 {
                HandSide::Left
            } else {
                HandSide::Right
            },
            bone: hand.bone,
            tip: hand.at,
            index: slot,
        });
        let welded = matches!(pick, Pick::Shoot { shoot } if rest_shoots[*shoot].welded);
        limbs.push(RigLimb {
            kind: *kind,
            side: if slot == 0 { -1.0 } else { 1.0 },
            bones: chain,
            tip: hand.at,
            share: match kind {
                HandKind::Arm | HandKind::Ear if welded => hands::WELDED_HAND_SHARE,
                HandKind::Arm | HandKind::Ear | HandKind::Leaf => 1.0,
                HandKind::Stem => hands::STEM_HAND_SHARE,
            },
            slot,
        });
        hand_ext[slot] = Some(hand);
    }
    let top_model = parts
        .iter()
        .flat_map(|p| p.mesh.positions.iter())
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    let face = layout
        .face_box()
        .and_then(|b| {
            let p = [layout.face_x(), 0.5 * (b.top + b.bottom)];
            front_z(&trunk_only, p).map(|z| point([p[0], p[1], z]))
        })
        .unwrap_or_else(|| faceless_face(&parts[0].mesh));
    // The label stands over the crown, which a lopsided body has to one side.
    let crown = on_axis(top)[0];
    let anchors = inflated::anchors_under(
        &bones,
        head,
        [crown, top_model],
        face,
        &super::HANDS,
        &candidates,
    );
    let textures = textures::build(layout, 0, options);

    // The floor chains: every stem, welded axis and flower stalk, and every
    // leaf, crozier and tendril chain, each with its tip. A stem's chain is
    // checked by everything that hangs on it too (its flowers' petals, its
    // fruit, its leaves and its branches), so a drooping flower or fruit
    // the floor would cut lifts its stem.
    let hangs_on = |bone: usize, chain: &[usize]| {
        let mut b = bones[bone].parent;
        while let Some(p) = b {
            if chain.contains(&p) {
                return true;
            }
            b = bones[p].parent;
        }
        false
    };
    let mut chains: Vec<(Vec<usize>, [f64; 3])> = Vec::new();
    for (si, reqs) in shoot_reqs.iter().enumerate() {
        for (ai, axis_reqs) in reqs.axes.iter().enumerate() {
            let mut b = resolve(axis_reqs);
            if !b.is_empty() {
                let own = b.clone();
                b.extend(
                    (own[0] + 1..bones.len()).filter(|&x| !own.contains(&x) && hangs_on(x, &own)),
                );
                chains.push((b, point(reqs.axis_tips[ai])));
            }
        }
        for (oi, organ_reqs) in reqs.organs.iter().enumerate() {
            let kind = rest_shoots[si].organs[oi].kind;
            if !matches!(
                kind,
                avatar_sprouts::layout::OrganKind::Leaf
                    | avatar_sprouts::layout::OrganKind::Tendril
            ) {
                continue;
            }
            let b = resolve(organ_reqs);
            if !b.is_empty() {
                chains.push((b, point(reqs.organ_tips[oi])));
            }
        }
    }
    let extent = drawn_build(layout, ground);
    let coat_list: Vec<usize> = coat_reqs.iter().map(|(r, _)| *r).collect();
    let mood_input = moods::Input {
        layout,
        reqs: &plan.reqs,
        fate: &fate,
        bone_of: &bone_of,
        shoot_reqs: &shoot_reqs,
        rest_shoots: &rest_shoots,
        coat_reqs: &coat_list,
        rest_coat: rest_coat.as_ref(),
        body: body_bone,
        axis,
        ground,
        leaf_cup: depth.leaf_cup,
        petal_cup: depth.petal_cup,
        sheet: depth.sheet,
        hands: shoot_reqs
            .iter()
            .enumerate()
            .flat_map(|(si, r)| {
                r.organs
                    .iter()
                    .enumerate()
                    .filter(|(_, list)| list.iter().any(|&q| plan.reqs[q].class == Class::LeafHand))
                    .map(move |(oi, _)| (si, oi))
            })
            .collect(),
    };
    let mood_offsets = moods::offsets(&mood_input);
    let breeze = moods::breeze(&mood_input);
    let motion = motion(&Rig {
        genome,
        parts: &parts,
        bones: &bones,
        height: top_model,
        drawn: extent,
        root,
        body: body_bone,
        chest,
        head,
        limbs,
        chains,
        moods: mood_offsets,
        breeze,
        face: canvas.is_some(),
        talks: canvas.is_some() && layout.talks(),
        blocked_waits: matches!(layout.version(), Version::V3 | Version::V4).then(|| {
            if layout.pose(Mood::Blocked).gaze.0 < 0.0 {
                -1.0
            } else {
                1.0
            }
        }),
    });
    let grounded = parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.mesh.positions.iter().any(|q| q[1] == 0.0))
        .map(|(i, _)| i)
        .collect();
    let mut model = Model::new(
        parts,
        materials.list,
        bones,
        anchors,
        grounded,
        textures,
        motion,
    );
    model.border = Some(BORDER_SHARE * SCALE * layout.outline_width());
    model.ground_shadow = Some(GroundShadow::new(
        layout.ground_shadow(),
        SCALE,
        [axis, ground],
    ));
    model.sprouts = Some(SproutsExtension {
        version: layout.version(),
        tog: layout.scheme() == Scheme::Tog,
        kind: layout.body().kind,
        face: canvas.is_some(),
        talks: canvas.is_some() && layout.talks(),
        depth,
        ground,
        axis,
        sources,
        curls: curls_ext,
        shoots: shoots_ext,
        roots: roots_ext,
        coat: coat_ext,
        hands: hand_ext,
        joined: body.joined,
        density: density.level(),
        frozen: hand_plan.frozen.clone(),
        bones_wanted,
        reductions,
    });
    Ok(model)
}

/// The meshes `meshes` as one, each keeping its own vertices.
fn all_of(meshes: Vec<Mesh>) -> Mesh {
    let solids: Vec<Solid> = meshes
        .into_iter()
        .map(|mesh| Solid {
            rough: vec![false; mesh.positions.len()],
            mesh,
        })
        .collect();
    joined(&solids).expect("a mesh to join").mesh
}

fn side_of(x: f64, axis: f64) -> Side {
    if x < axis {
        Side::Left
    } else if x > axis {
        Side::Right
    } else {
        Side::Centre
    }
}

/// The hand `pick` makes and the bones a gesture turns, root first.
#[allow(clippy::too_many_arguments)]
fn hand_of(
    kind: HandKind,
    pick: Pick,
    shoots: &[avatar_sprouts::layout::Shoot],
    reqs: &[shoots::ShootReqs],
    fate: &[Fate],
    bone_of: &[usize],
    point: &dyn Fn([f64; 3]) -> [f64; 3],
) -> Option<(SproutHand, Vec<usize>)> {
    let resolve = |list: &[usize]| -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        for r in list {
            if fate[*r] == Fate::Keep && !out.contains(&bone_of[*r]) {
                out.push(bone_of[*r]);
            }
        }
        out
    };
    match pick {
        Pick::Shoot { shoot } => {
            let s = &shoots[shoot];
            let own = s.axes.iter().position(|a| a.parent.is_none())?;
            let chain = resolve(&reqs[shoot].axes[own]);
            let bone = *chain.last()?;
            let tip = reqs[shoot].axis_tips[own];
            let (organ, at) = match s.held.first() {
                Some(&o) => {
                    let base = s.organs[o].base;
                    let far = reqs[shoot].organ_tips[o];
                    (
                        Some(o),
                        [0.5 * (base.0 + far[0]), 0.5 * (base.1 + far[1]), far[2]],
                    )
                }
                None => (None, tip),
            };
            Some((
                SproutHand {
                    kind,
                    shoot,
                    organ,
                    bone,
                    at: point(at),
                },
                chain,
            ))
        }
        Pick::Leaf { shoot, organ } => {
            let chain = resolve(&reqs[shoot].organs[organ]);
            let leaf = *chain.first()?;
            // The hand bone is the second the leaf asked for, when kept.
            let hand_bone = reqs[shoot].organs[organ]
                .get(1)
                .filter(|r| fate[**r] == Fate::Keep)
                .map(|r| bone_of[*r]);
            let middle = hands::leaf_middle(&shoots[shoot], organ);
            let z = reqs[shoot].organ_tips[organ][2];
            let bones = match hand_bone {
                Some(b) => vec![leaf, b],
                None => vec![leaf],
            };
            Some((
                SproutHand {
                    kind,
                    shoot,
                    organ: Some(organ),
                    bone: hand_bone.unwrap_or(leaf),
                    at: point([middle[0], middle[1], z]),
                },
                bones,
            ))
        }
        Pick::Stem { shoot, axis } => {
            let chain = resolve(&reqs[shoot].axes[axis]);
            let bone = *chain.last()?;
            Some((
                SproutHand {
                    kind,
                    shoot,
                    organ: None,
                    bone,
                    at: point(reqs[shoot].axis_tips[axis]),
                },
                chain,
            ))
        }
    }
}

/// The 2D drawing's height above the floor and its width, in model units:
/// the body outline's and every shoot's and root's extent at rest. The 2D
/// drawing reads no depth byte, so neither does this.
fn drawn_build(layout: &Layout, ground: f64) -> [f64; 2] {
    let mut points: Vec<(f64, f64)> = layout.drawn_body().outline.polygon(body::OUTLINE_POINTS);
    for s in layout.shoots(Mood::Neutral) {
        for a in &s.axes {
            points.extend(a.tube.points.iter().copied());
        }
        for o in &s.organs {
            points.push(o.base);
        }
    }
    let (mut x0, mut x1, mut top) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY);
    for p in &points {
        (x0, x1, top) = (x0.min(p.0), x1.max(p.0), top.min(p.1));
    }
    [
        super::SCALE * (ground - top).max(1.0),
        super::SCALE * (x1 - x0).max(1.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plan of one stem holding a leaf of five leaflets, a head of six
    /// petals and four coat sites.
    fn plan() -> Plan {
        let mut plan = Plan::default();
        let stem = plan.req("stem".into(), Parent::Trunk(0.0), [0.0; 3], Class::Stem);
        let leaf = plan.req("leaf".into(), Parent::Req(stem), [0.0; 3], Class::Leaf);
        for _ in 0..5 {
            plan.req(
                "leaflet".into(),
                Parent::Req(leaf),
                [0.0; 3],
                Class::Leaflet { leaf },
            );
        }
        for k in 0..6 {
            plan.req(
                "petal".into(),
                Parent::Req(stem),
                [0.0; 3],
                Class::Petal { head: 0, k },
            );
        }
        for (site, x) in [10.0, -10.0, 5.0, -5.0].into_iter().enumerate() {
            plan.req(
                "coat".into(),
                Parent::Trunk(0.0),
                [x, 0.0, 0.0],
                Class::Coat { site },
            );
        }
        plan
    }

    /// Within room, nothing is reduced.
    #[test]
    fn a_plan_within_room_is_kept() {
        let plan = plan();
        let (fate, made) = reduce(&plan, plan.reqs.len());
        assert!(fate.iter().all(|f| *f == Fate::Keep));
        assert!(made.is_empty());
    }

    /// The leaflets are merged first, then neighbouring petals share a
    /// hinge, then coat sites are made rigid from the viewer's left.
    #[test]
    fn the_reductions_come_in_their_order() {
        let plan = plan();
        let total = plan.reqs.len();
        let (fate, made) = reduce(&plan, total - 5);
        assert_eq!(made, [Reduction::MergedLeaflets(5)]);
        assert!(fate[2..7].iter().all(|f| *f == Fate::Into(1)));
        let (fate, made) = reduce(&plan, total - 10);
        assert_eq!(
            made,
            [
                Reduction::MergedLeaflets(5),
                Reduction::SharedPetalHinges(3),
                Reduction::RigidCoat(2),
            ]
        );
        // The petal after each kept hinge shares it.
        assert_eq!(fate[8], Fate::Into(7));
        // The two coat sites on the viewer's left, at x = -10 and -5, go
        // first.
        assert_eq!(
            fate[13..17],
            [Fate::Keep, Fate::Body, Fate::Keep, Fate::Body]
        );
        assert_eq!(
            fate.iter().filter(|f| **f == Fate::Keep).count(),
            total - 10
        );
    }
}
