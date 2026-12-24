//! The builder: the parts' roles, the bones, the skin weights, the anchors
//! and the finished model.
//!
//! Heights are measured as a fraction u of the creature's rest height H
//! above the cut, as Wild's are. The skin hands over from `root` (on the
//! floor) to the trunk over the planted band, the bottom [`PLANT`] of H (at
//! least [`PLANT_MIN`] canvas units, at most [`PLANT_MAX`] of H); above it
//! `body`, `chest` and `head` share the height, the head's share rising to
//! a little above the face's centre. A part with bones takes its skin from
//! its `.0` bone to `.1` by 42% of its spine and to `.2` from 42% to 85%;
//! the crest follows its one bone; every other part, the masses welded
//! into the body included, follows the body's skin where it lies.
//!
//! A lopsided creature is rigged as the even creature it was bent from: its
//! heights, hands and skin weights come from there. Then its meshes and its
//! joints, tips and anchors are moved to where the drawing has them
//! ([`Bent`]).

use avatar_small_robots::MOODS;
use avatar_svg::wild::layout::Side as SvgSide;
use avatar_svg::wild::{Scheme, GENOME_LEN};
use avatar_wild_plus::layout::{AnatomyPart, DrawOrder, Geometry, PartShape, Side};
use avatar_wild_plus::{Layout, Version};

use super::bent::Bent;
use super::body;
use super::depth::Depth;
use super::grown;
use super::materials::{finish, Materials};
use super::motion::{motion, posture, Rig, RigChain};
use super::shapes::{self, shape_points, Built, Context};
use super::{
    ground, textures, to_model, turns, Shape, WildPlusError, WildPlusExtension, WildPlusPart, SCALE,
};
use crate::inflated::front::{back_of, Front};
use crate::inflated::islands;
use crate::inflated::{
    self, anchors_under, faceless_face, front_z, mend, smoothstep, tag_textured_front,
    HandCandidate, HandSide,
};
use crate::mesh::{Mesh, MeshError};
use crate::model::{Bone, BuildOptions, GroundShadow, Model, Part, Skin, BORDER_SHARE, FACE};

/// The line the 2D draws round `shape`: its own outline's colour, or the
/// creature's `outline` for a filled shape without one. A line, which the 2D
/// draws by its stroke alone, and a glow have none.
fn line_round(shape: &PartShape, outline: avatar_svg::Rgb) -> Option<avatar_svg::Rgb> {
    match shape.geometry {
        Geometry::Line(_) | Geometry::Glow { .. } => None,
        _ => Some(shape.outline.map_or(outline, |o| o.colour)),
    }
}

/// The planted band's share of the rest height.
const PLANT: f64 = 0.16;

/// The planted band's least height, in canvas units.
const PLANT_MIN: f64 = 12.0;

/// The planted band's largest share of the rest height.
const PLANT_MAX: f64 = 0.3;

/// Where a part's three bones lie along its spine, as fractions of its
/// length.
const BONE_AT: [f64; 3] = [0.0, 0.42, 0.78];

/// How an anatomy part moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Role {
    /// A part a mood turns, beside the axis or on it: three bones,
    /// `limb.<pair>.<L|R|C>.0` to `.2`.
    Chain,
    /// The tail: three bones, `tail.0` to `tail.2`.
    Tail,
    /// The crest: one bone, `crest`.
    Crest,
    /// A part no mood turns, or one drawn over the body: no bones; it
    /// follows the body's skin.
    Still,
}

/// What a Wild++ creature may make a gesture with as a hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum HandKind {
    /// A side limb: a fin, wing, flipper, claw, nub or tentacle that does
    /// not reach the floor.
    Side,
    /// An ear, antenna, eye stalk, pom or leaf on that side.
    Chain,
    /// A part on the axis that has bones of its own, other than the tail
    /// and the crest; it may serve either side.
    Centre,
}

/// A Wild++ creature's hand priority on each side, most wanted first: a
/// side limb, else an ear, antenna, stalk or sprout on that side, else a
/// part on the axis; with none, the body plays the gesture alone.
pub const HANDS: [HandKind; 3] = [HandKind::Side, HandKind::Chain, HandKind::Centre];

/// The limb kinds that serve as side limbs.
const SIDE_LIMBS: [&str; 6] = ["fin", "feather wing", "flipper", "claw", "nub", "tentacle"];

/// The limb kinds that serve as a hand when there is no side limb: the
/// ears, antennae, eye stalks and sprouts.
const CHAIN_HANDS: [&str; 7] = [
    "pointed ear",
    "round ear",
    "long ear",
    "antenna",
    "pom",
    "eye stalk",
    "leaf",
];

/// The heights the rig is laid out by, in canvas units.
struct Heights {
    cut: f64,
    height: f64,
    plant: f64,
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

/// The trunk bones' indices.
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

    /// The body's skin at canvas y: the trunk's shares, handed over to
    /// `root` by the planted band.
    fn skin(&self, h: &Heights, y: f64) -> Vec<(usize, f64)> {
        let [b, c, hd] = h.chain(y);
        planted(
            vec![(self.body, b), (self.chest, c), (self.head, hd)],
            self.root,
            h,
            y,
        )
    }
}

/// Hands the lower skin over to `root` by the planted band.
fn planted(out: Vec<(usize, f64)>, root: usize, h: &Heights, y: f64) -> Vec<(usize, f64)> {
    let share = 1.0 - smoothstep(0.0, h.plant, h.u(y));
    let mut out: Vec<(usize, f64)> = out
        .into_iter()
        .map(|(b, w)| (b, w * (1.0 - share)))
        .collect();
    out.push((root, share));
    out
}

/// The arclength at each point of a polyline.
fn arclengths(spine: &[[f64; 2]]) -> Vec<f64> {
    let mut along = vec![0.0];
    for k in 1..spine.len() {
        let d = [spine[k][0] - spine[k - 1][0], spine[k][1] - spine[k - 1][1]];
        along.push(along[k - 1] + (d[0] * d[0] + d[1] * d[1]).sqrt());
    }
    along
}

/// The point of `points` a fraction `f` of the way along the polyline
/// `spine` (whose arclengths are `along`), `points` holding one value per
/// spine point.
fn at_fraction<const N: usize>(along: &[f64], points: &[[f64; N]], f: f64) -> [f64; N] {
    let length = along[along.len() - 1];
    let s = f * length;
    for k in 0..points.len() - 1 {
        if s <= along[k + 1] || k + 2 == points.len() {
            let span = along[k + 1] - along[k];
            let u = if span > 0.0 {
                ((s - along[k]) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (a, b) = (points[k], points[k + 1]);
            return std::array::from_fn(|i| a[i] + u * (b[i] - a[i]));
        }
    }
    points[0]
}

/// The fraction of the length of `spine` at its point nearest `p`.
fn nearest_fraction(spine: &[[f64; 2]], along: &[f64], p: [f64; 2]) -> f64 {
    let length = along[along.len() - 1];
    let mut best = (f64::INFINITY, 0.0);
    for k in 0..spine.len() - 1 {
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

/// How `part` moves; see [`Role`].
fn role_of(part: &AnatomyPart) -> Role {
    if part.name == "crest" {
        Role::Crest
    } else if part.name == "tail" {
        Role::Tail
    } else if turns(part) && part.order != DrawOrder::Over {
        Role::Chain
    } else {
        Role::Still
    }
}

/// The canvas-unit solids; see [`super::shape`].
pub(super) fn shape(layout: &Layout, depth: &Depth) -> Result<Shape, MeshError> {
    let outline = body::outline_polygon(layout);
    let cut = ground::ground_cut(layout, &outline);
    let plan = (layout.version() == Version::V4).then(|| grown::Plan::of(layout, depth));
    let skin = body::skin_polygon(layout);
    let mut body = body::body(layout, skin, depth, cut, plan.as_ref())?;
    // Islands the grid leaves beyond a stretch of the outline thinner than
    // its cells, such as a tentacle's tapering tip, that do not touch the
    // body are left out.
    let body_islands = islands::islands(&body.solid.mesh);
    let apart: Vec<&Vec<usize>> = body_islands
        .iter()
        .skip(1)
        .filter(|island| {
            let mesh = &body.solid.mesh;
            !islands::touches(mesh, island, mesh, &body_islands[0])
        })
        .collect();
    islands::leave_out(&mut body.solid, &apart);
    let mut top = body
        .solid
        .mesh
        .positions
        .iter()
        .map(|p| p[1])
        .fold(f64::INFINITY, f64::min);
    let mut points = Vec::new();
    for part in layout.parts() {
        for shape in &part.shapes {
            shape_points(shape, &mut points);
        }
    }
    top = points.iter().map(|p| p[1]).fold(top, f64::min);
    let height = cut - top;
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in &body.solid.mesh.positions {
        b = [
            b[0].min(p[0]),
            b[1].min(p[1]),
            b[2].max(p[0]),
            b[3].max(p[1]),
        ];
    }
    let bounds = [b[0] - 1.0, b[1] - 1.0, b[2] + 1.0, b[3] + 1.0];
    let mut front = Front::new(bounds);
    front.add(&body.solid.mesh);
    let back = back_of(&body.solid.mesh, bounds);
    let detail = plan.map_or(grown::Detail::FULL, |plan| plan.detail);
    let mut parts = shapes::build(&Context {
        layout,
        depth,
        body: &front,
        back: &back,
        cut,
        height,
        detail,
    })?;
    if let Some(plan) = plan {
        // A grown part is not made on a grid, so it leaves no islands.
        grown::grow_coat(&mut body.solid, layout, &back, cut, &plan)?;
    } else {
        let body_main = islands::islands(&body.solid.mesh)
            .into_iter()
            .next()
            .unwrap_or_default();
        leave_out_part_islands(&mut parts, &body.solid.mesh, &body_main);
    }
    // Leaving islands out can take away the points that reached the cut,
    // such as the beads past tentacle tips the 2D creature stands on; the
    // creature then stands on the lowest point left.
    let lowest = std::iter::once(&body.solid.mesh)
        .chain(parts.iter().flat_map(|b| {
            b.pieces
                .iter()
                .map(|p| &p.solid.mesh)
                .chain(b.eye.iter().map(|e| &e.solid.mesh))
        }))
        .flat_map(|m| m.positions.iter())
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    let (cut, height) = if lowest < cut {
        (lowest, lowest - top)
    } else {
        (cut, height)
    };
    Ok(Shape {
        cut,
        height,
        body,
        parts,
    })
}

/// Leaves out ([`islands::leave_out`]) every island of each part's shape
/// that touches neither the body's largest island (`body`, triangles
/// `body_tris`) nor the largest island of any shape of the same part: the
/// bits a grid leaves beyond a stretch of a shape thinner than its cells,
/// such as a tapering tail's tip.
fn leave_out_part_islands(parts: &mut [Built], body: &Mesh, body_tris: &[usize]) {
    for built in parts {
        let found: Vec<Vec<Vec<usize>>> = built
            .pieces
            .iter()
            .map(|p| islands::islands(&p.solid.mesh))
            .collect();
        let mut apart: Vec<Vec<&Vec<usize>>> = vec![Vec::new(); found.len()];
        for (k, piece) in built.pieces.iter().enumerate() {
            let mesh = &piece.solid.mesh;
            for island in found[k].iter().skip(1) {
                let joined = islands::touches(mesh, island, body, body_tris)
                    || built.pieces.iter().zip(&found).any(|(other, sets)| {
                        sets.first().is_some_and(|main| {
                            islands::touches(mesh, island, &other.solid.mesh, main)
                        })
                    });
                if !joined {
                    apart[k].push(island);
                }
            }
        }
        for (piece, apart) in built.pieces.iter_mut().zip(&apart) {
            islands::leave_out(&mut piece.solid, apart);
        }
    }
}

/// The 2D drawing's height above the ground cut `cut` and its width, in
/// model units: the welded outline's and every part shape's extent. The 2D
/// drawing reads no depth byte, so neither does this.
fn drawn_build(layout: &Layout, cut: f64) -> [f64; 2] {
    let bent = Bent::new(layout);
    let flat = |[x, y, _]: [f64; 3]| [x, y];
    let mut points: Vec<[f64; 2]> = body::outline_polygon(layout)
        .into_iter()
        .map(|(x, y)| flat(bent.skin([x, y, 0.0])))
        .collect();
    for (i, part) in layout.parts().iter().enumerate() {
        let mut own = Vec::new();
        for shape in &part.shapes {
            shape_points(shape, &mut own);
        }
        points.extend(own.iter().map(|p| flat(bent.part(i, [p[0], p[1], 0.0]))));
    }
    let (mut x0, mut x1, mut top) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY);
    for p in &points {
        (x0, x1, top) = (x0.min(p[0]), x1.max(p[0]), top.min(p[1]));
    }
    [super::SCALE * (cut - top), super::SCALE * (x1 - x0)]
}

/// `mesh`, in canvas units, leaned by `lean` and moved to model space for a
/// creature mirrored about `axis` and cut at `cut`: positions as
/// [`to_model`] gives them after the lean, normals turned to match, and
/// each triangle's winding reversed for the flip of y. Projection
/// coordinates stay in canvas units.
fn leaned(mesh: &Mesh, lean: f64, axis: f64, cut: f64) -> Mesh {
    let mut out = mesh.clone();
    for p in &mut out.positions {
        *p = to_model([p[0], p[1]], p[2] + lean * (cut - p[1]), axis, cut);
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

/// The face normal of triangle `t` of `mesh`, its length twice the
/// triangle's area.
fn face_normal(mesh: &Mesh, t: [u32; 3]) -> [f64; 3] {
    let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
    let (u, v) = (
        [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
        [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
    );
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

/// Gives each vertex of `mesh` whose normal faces away from one of its
/// triangles the first of these that faces every one of them: the
/// area-weighted mean of its triangles' normals, then a direction found by
/// adding, a fixed number of times at most, the unit normal of the
/// triangle it faces least to the plain mean of their unit normals; with
/// none, the last direction tried.
fn mend_normals(mesh: &mut Mesh) {
    let n = mesh.positions.len();
    let mut faces: Vec<Vec<[f64; 3]>> = vec![Vec::new(); n];
    for t in &mesh.triangles {
        let f = face_normal(mesh, *t);
        for i in t {
            faces[*i as usize].push(f);
        }
    }
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let unit = |a: [f64; 3]| {
        let l = dot(a, a).sqrt();
        (l > 0.0).then(|| a.map(|v| v / l + 0.0))
    };
    for (normal, faces) in mesh.normals.iter_mut().zip(&faces) {
        let agrees = |c: [f64; 3]| faces.iter().all(|f| dot(c, *f) > 0.0);
        if agrees(*normal) {
            continue;
        }
        let area = faces
            .iter()
            .fold([0.0; 3], |s, f| [s[0] + f[0], s[1] + f[1], s[2] + f[2]]);
        if let Some(c) = unit(area).filter(|c| agrees(*c)) {
            *normal = c;
            continue;
        }
        let units: Vec<[f64; 3]> = faces.iter().filter_map(|f| unit(*f)).collect();
        let mut d = units
            .iter()
            .fold([0.0; 3], |s, f| [s[0] + f[0], s[1] + f[1], s[2] + f[2]]);
        for _ in 0..MEND_STEPS {
            let Some(worst) = units
                .iter()
                .min_by(|a, b| dot(d, **a).total_cmp(&dot(d, **b)))
            else {
                break;
            };
            if dot(d, *worst) > 0.0 {
                break;
            }
            d = [d[0] + worst[0], d[1] + worst[1], d[2] + worst[2]];
        }
        if let Some(c) = unit(d) {
            *normal = c;
        }
    }
}

/// The most corrections [`mend_normals`] makes to one vertex's normal.
const MEND_STEPS: usize = 256;

/// What the rig works out about one built part.
struct Info {
    role: Role,
    hand: Option<HandKind>,
    bones: Vec<usize>,
    /// The spine's arclengths, for its skin.
    along: Vec<f64>,
    tip: [f64; 3],
    parts: Vec<usize>,
}

/// Builds the model; see [`super::build_layout`].
pub(super) fn build(
    layout: &Layout,
    genome: &[u8; GENOME_LEN],
    options: BuildOptions,
) -> Result<Model, WildPlusError> {
    let depth = Depth::new(genome);
    let shape = shape(layout, &depth)?;
    let (cut, axis, lean) = (shape.cut, layout.axis_x(), depth.lean);
    let mut top = f64::INFINITY;
    let solids = shape.parts.iter().flat_map(|b| {
        b.pieces
            .iter()
            .map(|p| &p.solid.mesh)
            .chain(b.eye.iter().map(|e| &e.solid.mesh))
    });
    for m in std::iter::once(&shape.body.solid.mesh).chain(solids) {
        for p in &m.positions {
            top = top.min(p[1]);
        }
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

    let bent = Bent::new(layout).standing(cut, &shape.parts);
    // The model point of the drawn canvas point p at canvas depth z, leaned,
    // that of a point of the even creature's body, and that of one of its
    // anatomy part `i`.
    let drawn_at = |p: [f64; 3]| to_model([p[0], p[1]], p[2] + lean * (cut - p[1]), axis, cut);
    let point = |p: [f64; 3]| drawn_at(bent.skin(p));
    let part_point = |i: usize, p: [f64; 3]| drawn_at(bent.part(i, p));
    // The finished mesh of a solid that lies where the drawing has it. The
    // lean is a shear, which turns the faces of a thin sheet's rim by
    // different amounts than their vertices' normals: a vertex left facing
    // away from one of its triangles takes the mean of its triangles'
    // normals. A shape grown from the genome can have folds to mend as well.
    let finished = |mesh: &Mesh| {
        let mut mesh = leaned(mesh, lean, axis, cut);
        if layout.version() == Version::V4 {
            mend(&mut mesh);
        } else {
            mend_normals(&mut mesh);
        }
        mesh
    };
    let mut bones: Vec<Bone> = Vec::new();
    let add = |bones: &mut Vec<Bone>, name: String, parent: Option<usize>, joint: [f64; 3]| {
        bones.push(Bone::new(name, parent, joint));
        bones.len() - 1
    };
    let root = add(&mut bones, "root".into(), None, [0.0; 3]);
    let body = add(&mut bones, "body".into(), Some(root), [0.0; 3]);
    let chest = add(
        &mut bones,
        "chest".into(),
        Some(body),
        point([axis, cut - h.chest * height, 0.0]),
    );
    let head = add(
        &mut bones,
        "head".into(),
        Some(chest),
        point([axis, cut - h.head_from * height, 0.0]),
    );
    let trunk = Trunk {
        root,
        body,
        chest,
        head,
    };

    // Each part's role, hand and bones.
    let mut infos: Vec<Info> = Vec::with_capacity(shape.parts.len());
    for b in &shape.parts {
        let part = &layout.parts()[b.layout];
        let built = !b.pieces.is_empty() || b.eye.is_some();
        let role = if built { role_of(part) } else { Role::Still };
        let along = arclengths(&b.spine);
        let tip = part_point(b.layout, b.spine3[b.spine3.len() - 1]);
        let letter = if part.side == Side::Centre {
            "C"
        } else if b.left {
            "L"
        } else {
            "R"
        };
        let parent = trunk.parent_at(&h, b.spine[0][1]);
        let mut made = Vec::new();
        match role {
            Role::Chain | Role::Tail => {
                let mut previous = parent;
                for (k, f) in BONE_AT.iter().enumerate() {
                    let name = match role {
                        Role::Tail => format!("tail.{k}"),
                        _ => format!("limb.{}.{letter}.{k}", part.pair),
                    };
                    let joint = part_point(b.layout, at_fraction(&along, &b.spine3, *f));
                    previous = add(&mut bones, name, Some(previous), joint);
                    made.push(previous);
                }
            }
            Role::Crest => {
                made.push(add(
                    &mut bones,
                    "crest".into(),
                    Some(parent),
                    part_point(b.layout, b.spine3[0]),
                ));
            }
            Role::Still => {}
        }
        // A side limb or an ear-like part that reaches the floor is a leg,
        // and never a hand.
        let tip2 = b.spine[b.spine.len() - 1];
        let leg = h.u(tip2[1]) < 0.14 && tip2[1] > b.spine[0][1];
        let hand = match role {
            Role::Chain if part.side == Side::Centre => Some(HandKind::Centre),
            Role::Chain if leg => None,
            Role::Chain if SIDE_LIMBS.contains(&part.kind) => Some(HandKind::Side),
            Role::Chain if CHAIN_HANDS.contains(&part.kind) => Some(HandKind::Chain),
            _ => None,
        };
        infos.push(Info {
            role,
            hand,
            bones: made,
            along,
            tip,
            parts: Vec::new(),
        });
    }

    // The skin of a vertex of a part at canvas point p.
    let skin_at = |b: &Built, info: &Info, p: [f64; 2]| -> Vec<(usize, f64)> {
        match info.role {
            Role::Chain | Role::Tail => {
                let f = nearest_fraction(&b.spine, &info.along, p);
                let w0 = 1.0 - smoothstep(0.0, 0.42, f);
                let w2 = smoothstep(0.42, 0.85, f);
                let own = vec![
                    (info.bones[0], w0),
                    (info.bones[1], (1.0 - w0 - w2).max(0.0)),
                    (info.bones[2], w2),
                ];
                planted(own, root, &h, p[1])
            }
            Role::Crest => vec![(info.bones[0], 1.0)],
            Role::Still => trunk.skin(&h, p[1]),
        }
    };
    let skinned = |canvas: &Mesh, model: &Mesh, of: &dyn Fn([f64; 2]) -> Vec<(usize, f64)>| {
        let influences: Vec<Vec<(usize, f64)>> =
            canvas.positions.iter().map(|p| of([p[0], p[1]])).collect();
        Skin::blended(&model.positions, &influences)
    };

    // Parts: the body, then each anatomy part's shapes, one part per
    // colour, then the eye it carries.
    let outline = layout.colours().outline;
    let mut materials = Materials::new(layout.colours().body, finish(genome, depth.gloss), outline);
    let mut parts = Vec::new();
    let mut part_of = Vec::new();
    let bent_body = bent.body(&shape.body.solid.mesh);
    let mut body_mesh = finished(&bent_body);
    tag_textured_front(&mut body_mesh, layout.face_canvas().map(|c| c.bounds()));
    let skin = skinned(&shape.body.solid.mesh, &body_mesh, &|p| {
        trunk.skin(&h, p[1])
    });
    let mut body_part = Part::new("body", 0, body_mesh, skin);
    if layout.face_canvas().is_some() {
        body_part = body_part.with_face_slot(FACE);
    }
    parts.push(body_part);
    part_of.push(None);
    let eyes = textures::stalk_eyes(layout);
    let mut stalk_parts = vec![0; eyes.len()];
    for (b, info) in shape.parts.iter().zip(&mut infos) {
        let part = &layout.parts()[b.layout];
        let base = match info.role {
            Role::Tail => "tail".to_owned(),
            Role::Crest => "crest".to_owned(),
            _ => {
                let letter = if part.side == Side::Centre {
                    "C"
                } else if b.left {
                    "L"
                } else {
                    "R"
                };
                let what = if info.role == Role::Chain {
                    "limb"
                } else {
                    "part"
                };
                format!("{what}.{}.{letter}", part.pair)
            }
        };
        // One part per shape, so the parts and their materials follow the
        // anatomy whatever colours the creature is drawn in.
        for (k, piece) in b.pieces.iter().enumerate() {
            let canvas = &piece.solid.mesh;
            let mut mesh = finished(&bent.piece(b.layout, piece.shape, canvas));
            mesh.textured_front.fill(false);
            let skin = skinned(canvas, &mesh, &|p| skin_at(b, info, p));
            let name = if k == 0 {
                base.clone()
            } else {
                format!("{base}#{k}")
            };
            let ink = line_round(&part.shapes[piece.shape], outline);
            let material = materials.add(piece.colour, ink);
            parts.push(Part::new(name, material, mesh, skin));
            part_of.push(Some(b.layout));
            info.parts.push(parts.len() - 1);
        }
        if let Some(eye) = &b.eye {
            let mut mesh = finished(&bent.eye(eye));
            let (order, canvas) = eyes
                .iter()
                .enumerate()
                .find(|(_, (i, _))| *i == eye.stalk_eye)
                .map(|(order, (_, c))| (order, *c))
                .expect("every stalk eye has a canvas");
            tag_textured_front(&mut mesh, Some(canvas.bounds()));
            let skin = match info.role {
                Role::Chain | Role::Tail => Skin::Rigid {
                    bone: info.bones[2],
                },
                _ => skinned(&eye.solid.mesh, &mesh, &|p| trunk.skin(&h, p[1])),
            };
            let slot = if eye.centre[0] < axis { 2 } else { 3 };
            let colour = part.fill.unwrap_or(layout.colours().body);
            parts.push(
                Part::new(
                    format!("{base}.eye"),
                    materials.add(colour, Some(outline)),
                    mesh,
                    skin,
                )
                .with_face_slot(slot),
            );
            part_of.push(Some(b.layout));
            info.parts.push(parts.len() - 1);
            stalk_parts[order] = parts.len() - 1;
        }
    }

    let top_model = parts
        .iter()
        .flat_map(|p| p.mesh.positions.iter())
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    // The face anchor lies at the face box's centre on the body's front,
    // or for a faceless creature at the body vertex nearest the axis with
    // the largest rest z.
    let face = layout
        .face_box()
        .and_then(|b| {
            let p = [layout.face_x(), 0.5 * (b.top + b.bottom)];
            front_z(&bent_body, p).map(|z| drawn_at([p[0], p[1], z]))
        })
        .unwrap_or_else(|| faceless_face(&parts[0].mesh));
    let candidates: Vec<HandCandidate<HandKind>> = infos
        .iter()
        .zip(&shape.parts)
        .enumerate()
        .filter_map(|(index, (info, b))| {
            let kind = info.hand?;
            let side = match kind {
                HandKind::Centre => HandSide::Centre,
                _ if b.left => HandSide::Left,
                _ => HandSide::Right,
            };
            Some(HandCandidate {
                kind,
                side,
                bone: info.bones[2],
                tip: info.tip,
                index,
            })
        })
        .collect();
    // The label stands over the crown, which a lean carries to one side.
    let crown = [point([axis, top, 0.0])[0], top_model];
    let anchors = anchors_under(&bones, head, crown, face, &super::HANDS, &candidates);
    let textures = textures::build(layout, 0, &stalk_parts, options);
    let face_drawn = layout.face_canvas().is_some();
    // The parts with bones, which the motion moves, and where each part of
    // the layout falls among them.
    let moving: Vec<usize> = (0..infos.len())
        .filter(|&i| !infos[i].bones.is_empty())
        .collect();
    let hands = [SvgSide::Left, SvgSide::Right].map(|side| {
        let chosen = inflated::choose_hand(&super::HANDS, &candidates, side)?;
        moving.iter().position(|&i| i == candidates[chosen].index)
    });
    let drawn = drawn_build(layout, cut);
    let temper = layout.temper();
    let postures = MOODS.map(|mood| {
        let p = layout.posture(mood);
        posture(
            p.squash,
            p.lift,
            p.tilt,
            [temper.squash, temper.tilt, temper.side],
            drawn[0] / super::SCALE,
        )
    });
    let motion = motion(&Rig {
        genome,
        parts: &parts,
        bones: &bones,
        height: top_model,
        drawn,
        plant: h.plant,
        root,
        body,
        chest,
        head,
        chains: moving
            .iter()
            .map(|&i| {
                let (info, b) = (&infos[i], &shape.parts[i]);
                let part = &layout.parts()[b.layout];
                RigChain {
                    role: info.role,
                    hand: info.hand,
                    side: if part.side == Side::Centre {
                        0.0
                    } else if b.left {
                        -1.0
                    } else {
                        1.0
                    },
                    bones: info.bones.clone(),
                    tip: info.tip,
                    turns: MOODS.map(|m| part.turn(m)),
                }
            })
            .collect(),
        hands,
        postures,
        face: face_drawn,
        talks: face_drawn && layout.talking_steps() > 0,
        // The 2D's Blocked gaze from version 3 on is its temper's side
        // times 0.45.
        blocked_waits: matches!(layout.version(), Version::V3 | Version::V4)
            .then(|| layout.temper().side),
    });
    let grounded = parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.mesh.positions.iter().any(|q| q[1] == 0.0))
        .map(|(i, _)| i)
        .collect();
    let chains = infos
        .into_iter()
        .zip(&shape.parts)
        .map(|(i, b)| WildPlusPart {
            layout: b.layout,
            role: i.role,
            left: b.left,
            hand: i.hand,
            bones: i.bones,
            parts: i.parts,
            tip: i.tip,
        })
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
        [axis, layout.ground_y()],
    ));
    model.wild_plus = Some(WildPlusExtension {
        version: layout.version(),
        tog: layout.scheme() == Scheme::Tog,
        plan: layout.plan(),
        face: face_drawn,
        talks: face_drawn && layout.talking_steps() > 0,
        depth,
        cut,
        axis,
        part_of,
        chains,
    });
    Ok(model)
}
