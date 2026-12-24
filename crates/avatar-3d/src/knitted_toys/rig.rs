//! The builder: the pieces and parts meshed within [`TRIANGLE_CAP`], the
//! bones, the skin weights, the faces, the anchors and the finished model.

use avatar_knitted_toys::layout::{
    ArmKind, CrownKind, EarKind, FaceOwner, Host, Layout, LegKind, PartKind, PatchKind, Plan, Side,
    SnoutKind, TailKind, Version,
};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::MOODS;
use avatar_svg::wild::layout::Side as WildSide;
use avatar_svg::wild::Scheme;
use avatar_svg::Mood;

use super::depth::Depth;
use super::grown;
use super::moods::{self, MoodPart};
use super::motion::{motion, Rig, RigLimb};
use super::parts::{self, Heights, Ink, KnitRows, PieceSeen};
use super::pieces::{self, Cover, Fineness, Flatten, Press, Profile, Section};
use super::rings::{dot, sub};
use super::textures::{self, Canvases, CANVAS_DETAIL};
use super::{
    KnittedToysError, KnittedToysExtension, Source, Space, ToyEye, ToyHand, ToyPart, GENOME_LEN,
    SCALE,
};
use crate::inflated::{self, overlaps, smoothstep, HandCandidate, HandSide};
use crate::mesh::Mesh;
use crate::model::{Bone, BuildOptions, Model, Part, Skin, FACE, ROW_SCALE};

/// The most bones a toy has: the renderer's joint palette is a storage
/// buffer, so this is a budget. Every toy is within it by construction: the
/// most any genome asks for (four arms, six leg tentacles, two tentacle
/// ears a side, a tail, two eye stalks and a crown's base bones) is far
/// below it.
pub const MAX_BONES: usize = 256;

/// The most triangles a toy is built with: past it, its pieces and parts
/// are meshed again more coarsely.
pub const TRIANGLE_CAP: usize = 12_000;

/// How far above the floor, in canvas units, a vertex of the trunk, a leg
/// or a leg tentacle still follows `root` wholly; the share fades to none
/// over as far again.
pub const PLANT_FLOOR: f64 = 3.0;

/// How high over the floor a grown body follows `root` wholly at least, over
/// its half-width. Grown hips may be wide right above the floor, and when the
/// toy leans or bows in a mood their far side dips by up to about a twelfth
/// of that.
const GROWN_PLANT: f64 = 0.07;

/// A closed outline on the canvas.
type Outline<'a> = &'a [(f64, f64)];

/// What a toy may make a gesture with as a hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HandKind {
    /// An arm: the upper pair of four, a wing, a tentacle arm.
    Arm,
    /// An ear, the first of its side's.
    Ear,
    /// An antenna.
    Antenna,
    /// A sprout's stalk, on the axis.
    Sprout,
}

/// A toy's hand priority on each side, most wanted first.
pub const HANDS: [HandKind; 4] = [
    HandKind::Arm,
    HandKind::Ear,
    HandKind::Antenna,
    HandKind::Sprout,
];

/// How finely a toy of versions 1 to 3 is meshed, from the finest: a piece's
/// ring and column steps, a tube's column step, its spine's stride, and a
/// sewn-on layer's step between rounds and columns.
const DENSITIES: [(f64, f64, f64, usize, f64); 5] = [
    (4.0, 7.0, 4.5, 1, 2.5),
    (5.0, 8.5, 6.0, 1, 3.0),
    (6.0, 10.0, 7.5, 2, 3.5),
    (7.5, 12.0, 9.5, 2, 4.0),
    (9.0, 14.0, 12.0, 3, 4.5),
];

/// How a part's vertices follow the bones.
enum Weights {
    /// The trunk by height: of a one-piece toy, or of a stacked toy's body.
    Trunk,
    /// One bone.
    Rigid(usize),
    /// A chain along a spine (toy space) at fractions `at` of its length;
    /// with `contact`, what lies on the floor follows `root`.
    Chain {
        bones: Vec<usize>,
        at: Vec<f64>,
        spine: Vec<[f64; 3]>,
        contact: bool,
    },
}

/// The heights, in toy space, the trunk is laid out by.
struct Trunk {
    root: usize,
    body: usize,
    chest: usize,
    head: usize,
    stacked: bool,
    band: f64,
    chest_y: f64,
    head_y: f64,
    head_full: f64,
    /// The height up to which the toy follows `root` wholly: [`PLANT_FLOOR`],
    /// or more under wide grown hips ([`GROWN_PLANT`]).
    plant: f64,
}

impl Trunk {
    fn planted(&self, y: f64) -> f64 {
        1.0 - smoothstep(self.plant, 2.0 * self.plant, y)
    }

    fn shares(&self, y: f64) -> [f64; 3] {
        let body = 1.0 - smoothstep(self.band, self.chest_y, y);
        let head = if self.stacked {
            0.0
        } else {
            smoothstep(self.head_y, self.head_full, y)
        };
        [body, (1.0 - body - head).max(0.0), head]
    }

    fn skin(&self, y: f64) -> Vec<(usize, f64)> {
        let [b, c, h] = self.shares(y);
        let r = self.planted(y);
        vec![
            (self.body, b * (1.0 - r)),
            (self.chest, c * (1.0 - r)),
            (self.head, h * (1.0 - r)),
            (self.root, r),
        ]
    }

    /// The trunk bone a part sewn on at height `y` hangs on.
    fn bone_at(&self, y: f64) -> usize {
        let [b, c, h] = self.shares(y);
        if h >= b.max(c) {
            self.head
        } else if c >= b {
            self.chest
        } else {
            self.body
        }
    }
}

/// The share of a polyline's length at its point nearest `p`.
fn nearest_fraction(spine: &[[f64; 3]], p: [f64; 3]) -> f64 {
    let mut along = vec![0.0];
    for w in spine.windows(2) {
        let d = sub(w[1], w[0]);
        along.push(along[along.len() - 1] + dot(d, d).sqrt());
    }
    let length = along[along.len() - 1];
    if spine.len() < 2 || length <= 0.0 {
        return 0.0;
    }
    let mut best = (f64::INFINITY, 0.0);
    for k in 0..spine.len() - 1 {
        let (a, b) = (spine[k], spine[k + 1]);
        let ab = sub(b, a);
        let ap = sub(p, a);
        let l = dot(ab, ab);
        let u = if l > 0.0 {
            (dot(ap, ab) / l).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = [ap[0] - u * ab[0], ap[1] - u * ab[1], ap[2] - u * ab[2]];
        let dd = dot(d, d);
        if dd < best.0 {
            best = (dd, (along[k] + u * (along[k + 1] - along[k])) / length);
        }
    }
    best.1
}

/// The point at share `f` of a polyline's length.
fn point_at(spine: &[[f64; 3]], f: f64) -> [f64; 3] {
    let mut along = vec![0.0];
    for w in spine.windows(2) {
        let d = sub(w[1], w[0]);
        along.push(along[along.len() - 1] + dot(d, d).sqrt());
    }
    let s = f * along[along.len() - 1];
    for k in 0..spine.len().saturating_sub(1) {
        if s <= along[k + 1] || k + 2 == spine.len() {
            let span = along[k + 1] - along[k];
            let t = if span > 0.0 {
                ((s - along[k]) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (a, b) = (spine[k], spine[k + 1]);
            return [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ];
        }
    }
    spine[0]
}

/// How many bones a part has along its spine, and where: three for an arm,
/// an ear, a tail, a leg tentacle and an arm tentacle; two for a leg and an
/// eye stalk; one at the base of gills, a frill, a pompom tail, an
/// antenna, an antler, a tuft and a sprout; none for what follows its host
/// or the head.
fn bone_shares(kind: PartKind) -> &'static [f64] {
    const THREE: &[f64] = &[0.0, 0.42, 0.78];
    const TWO: &[f64] = &[0.0, 0.5];
    const ONE: &[f64] = &[0.0];
    match kind {
        PartKind::Arm(_) | PartKind::Leg(LegKind::Tentacle) => THREE,
        PartKind::Ear(EarKind::Gills | EarKind::Frill) => ONE,
        PartKind::Ear(_) => THREE,
        PartKind::Tail(TailKind::Pompom) => ONE,
        PartKind::Tail(_) => THREE,
        PartKind::Leg(LegKind::Leg) | PartKind::EyeStalk => TWO,
        PartKind::Crown(
            CrownKind::Antenna | CrownKind::Antler | CrownKind::Tuft | CrownKind::SproutStalk,
        ) => ONE,
        _ => &[],
    }
}

/// Where the face's ink lies: every mood's face at its resting mouth, as
/// drawn and blinking, and the neutral face talking, at [`CANVAS_DETAIL`],
/// without the mounted eyes, which lie on their own balls and bumps, on a
/// grid of whole canvas units grown by one.
fn ink_mask(layout: &Layout) -> Ink {
    let edge = avatar_knitted_toys::CANVAS as usize;
    let mut cells = vec![false; edge * edge];
    let mut trees = Vec::new();
    let mut faces = Vec::new();
    for mood in MOODS {
        for blinking in [false, true] {
            faces.push((mood, 0, blinking));
        }
    }
    for opening in 1..=layout.talking_steps() {
        faces.push((Mood::Neutral, opening, false));
    }
    for (mood, opening, blinking) in faces {
        let Some(mut tree) = layout.face_layer(mood, CANVAS_DETAIL, opening, blinking) else {
            continue;
        };
        let mounted: usize = [Side::Right, Side::Left]
            .into_iter()
            .filter_map(|side| {
                layout.owner_layer(FaceOwner::Eye(side), mood, CANVAS_DETAIL, opening, blinking)
            })
            .map(|t| t.primitives.len())
            .sum();
        tree.primitives.drain(..mounted);
        trees.push(tree);
    }
    for tree in &trees {
        let image = rasterize_tree(tree, edge as u32, &ImageOptions::default())
            .expect("a face layer rasterizes");
        for (i, px) in image.pixels.chunks(4).enumerate() {
            if px[3] > 0 {
                cells[i] = true;
            }
        }
    }
    let mut grown = cells.clone();
    for y in 0..edge {
        for x in 0..edge {
            if !cells[y * edge + x] {
                continue;
            }
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                if nx >= 0 && ny >= 0 && (nx as usize) < edge && (ny as usize) < edge {
                    grown[ny as usize * edge + nx as usize] = true;
                }
            }
        }
    }
    Ink { cells: grown, edge }
}

/// Whether canvas point `p` lies inside the closed outline `poly`.
fn inside(poly: &[(f64, f64)], p: [f64; 2]) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a.1 > p[1]) != (b.1 > p[1]) && p[0] < (b.0 - a.0) * (p[1] - a.1) / (b.1 - a.1) + a.0 {
            c = !c;
        }
    }
    c
}

/// Tags textured front the triangles of `mesh` that face the front, meet
/// the square `canvas` and do not lie wholly inside `except`.
fn tag(mesh: &mut Mesh, canvas: [f64; 4], except: Option<&[(f64, f64)]>) {
    for (t, corners) in mesh.triangles.iter().enumerate() {
        let front = crate::model::facing(mesh, t) == crate::model::Facing::Front;
        let projected = corners.map(|i| mesh.projection[i as usize]);
        let covered = except.is_some_and(|poly| projected.iter().all(|p| inside(poly, *p)));
        mesh.textured_front[t] = front && overlaps(projected, canvas) && !covered;
    }
}

/// Builds the model; see [`super::build_layout`].
pub(super) fn build(
    layout: &Layout,
    genome: &[u8; GENOME_LEN],
    options: BuildOptions,
    detail: u32,
) -> Result<Model, KnittedToysError> {
    let depth = Depth::new(genome);
    let lp = layout.pieces();
    let lparts = layout.parts();
    let space = Space {
        axis: lp[0].axis_x,
        ground: layout.ground_y(),
    };
    let canvases = Canvases::of(layout);
    let ink = ink_mask(layout);
    let face_piece = layout.face_piece();
    let stacked = layout.plan() == Plan::Stacked;
    let row_height = ROW_SCALE * layout.gauge().row_height;
    let drift = layout.gauge().drift;
    let on_feet = lparts
        .iter()
        .any(|p| p.kind == PartKind::Leg(LegKind::Foot));
    let drop = if on_feet {
        (space.ground - lp[0].bottom).max(0.0)
    } else {
        0.0
    };
    let section = |k: usize| {
        let (front, full) = depth.of_piece(layout, k);
        let zoff = if stacked && k == face_piece {
            depth.head_forward * depth.depth * lp[k].half_width
        } else {
            0.0
        };
        Section {
            zoff,
            front,
            back: front * depth.back,
            full,
        }
    };
    let bend = layout.bend();
    let flatten = canvases.head_ink.map(|b| {
        // A lopsided toy's face lies in the middle of its bent piece.
        let (middle, half) = match bend {
            None => (0.0, (space.axis - b.left).max(b.right - space.axis)),
            Some(_) => (
                0.5 * (b.left + b.right) - space.axis,
                0.5 * (b.right - b.left),
            ),
        };
        Flatten {
            middle,
            half,
            top: b.top,
            bottom: b.bottom,
        }
    });
    let bent = |piece: usize| {
        move |[x, y]: [f64; 2]| {
            let (x, y) = bend.map_or((x, y), |bend| bend.at(piece, (x, y)));
            [x, y]
        }
    };
    let (body_bend, face_bend) = (bent(0), bent(face_piece));
    let body_bend = bend.map(|_| &body_bend as pieces::Bend);
    let face_bend = bend.map(|_| &face_bend as pieces::Bend);
    let face_outline = layout.drawn_outline(face_piece);
    let bounds = [
        -20.0 - space.axis,
        space.ground - 220.0,
        220.0 - space.axis,
        space.ground + 20.0,
    ];
    // Which parts another is sewn on, which need their front and back.
    let mut hosts = vec![false; lparts.len()];
    for p in lparts {
        if let Host::Part(k) = p.host {
            hosts[k] = true;
        }
    }
    // What a grown toy has drawn over a patch lies over it, and its ears lie
    // over its arms where the two meet.
    let is_grown = layout.version() == Version::V4;
    let frames = lparts.iter().any(|p| matches!(p.kind, PartKind::Ear(_)));
    for (seen, p) in hosts.iter_mut().zip(lparts) {
        *seen |= is_grown
            && match p.kind {
                PartKind::Patch(_) => matches!(p.host, Host::Piece(_)),
                PartKind::Arm(_) => frames,
                _ => false,
            };
    }
    // Hosts before what is sewn on them.
    let depth_of = |mut i: usize| {
        let mut d = 0;
        while let Host::Part(k) = lparts[i].host {
            i = k;
            d += 1;
            if d > lparts.len() {
                break;
            }
        }
        d
    };
    let mut order: Vec<usize> = (0..lparts.len()).collect();
    order.sort_by_key(|&i| {
        // A grown toy's parts also after what the 2D draws under them.
        let nth = if is_grown { lparts[i].draw_order } else { i };
        (depth_of(i), nth)
    });

    let mut level = 0;
    let mut fine = grown::Mesh::FINE;
    let (built_pieces, built_parts) = loop {
        let slack = is_grown.then_some(fine.slack);
        let (ring_step, column_step, tube_step, stride, layer_step) = if is_grown {
            (fine.ring_step, fine.column_step, 0.0, 1, fine.layer_step)
        } else {
            DENSITIES[level]
        };
        let fineness = Fineness {
            ring_step,
            column_step,
            slack,
        };
        let mut built_pieces: Vec<Option<pieces::Built>> = vec![None; lp.len()];
        if stacked {
            let head = pieces::build(
                &space,
                Profile::new(&lp[face_piece], 0.0),
                section(face_piece),
                flatten,
                None,
                fineness,
                row_height,
                face_bend,
            )?;
            let head_heights = Heights::of_piece(&head.mesh, bounds, head.section.zoff);
            let press = Press {
                cover: match bend {
                    None => Cover::Even(&head.profile),
                    Some(_) => Cover::Drawn(&face_outline),
                },
                section: head.section,
                margin: ring_step.max(column_step),
                heights: &head_heights,
                axis: space.axis,
                back_free: is_grown,
            };
            let body = pieces::build(
                &space,
                Profile::new(&lp[0], drop),
                section(0),
                None,
                Some(&press),
                fineness,
                row_height,
                body_bend,
            )?;
            built_pieces[0] = Some(body);
            built_pieces[face_piece] = Some(head);
        } else {
            built_pieces[0] = Some(pieces::build(
                &space,
                Profile::new(&lp[0], drop),
                section(0),
                flatten,
                None,
                fineness,
                row_height,
                body_bend,
            )?);
        }
        let built_pieces: Vec<pieces::Built> = built_pieces
            .into_iter()
            .map(|b| b.expect("every piece is built"))
            .collect();
        let cx = parts::Ctx {
            space,
            depth: &depth,
            parts: lparts,
            pieces: built_pieces
                .iter()
                .zip(lp)
                .map(|(b, p)| PieceSeen {
                    heights: Heights::of_piece(&b.mesh, bounds, b.section.zoff),
                    section: b.section,
                    widest: p.half_width,
                    draw_order: p.draw_order,
                })
                .collect(),
            face_piece,
            ink: &ink,
            eye_ink: [Side::Left, Side::Right]
                .into_iter()
                .filter_map(|side| {
                    layout
                        .ink_box(FaceOwner::Eye(side), CANVAS_DETAIL)
                        .map(|b| (side, b))
                })
                .collect(),
            row_height,
            column_step: tube_step,
            stride,
            layer_step,
            slack,
        };
        let mut built: Vec<Option<parts::Built>> = (0..lparts.len()).map(|_| None).collect();
        for &i in &order {
            let mut b = parts::build(&cx, i, &built)?;
            if hosts[i] {
                b.heights = Some(Heights::of(&b.mesh, bounds));
            }
            built[i] = Some(b);
        }
        let built: Vec<parts::Built> = built
            .into_iter()
            .map(|b| b.expect("every part is built"))
            .collect();
        let triangles: usize = built_pieces
            .iter()
            .map(|b| b.mesh.triangles.len())
            .chain(built.iter().map(|b| b.mesh.triangles.len()))
            .sum();
        if triangles <= TRIANGLE_CAP || level + 1 == DENSITIES.len() {
            break (built_pieces, built);
        }
        level += 1;
        fine = fine.coarser(triangles, TRIANGLE_CAP);
    };

    // The trunk.
    let toy_y = |y: f64| space.ground - y;
    let band = 2.0 * PLANT_FLOOR;
    let face_low = canvases.face_ink.map_or(
        toy_y(0.5 * (lp[face_piece].top + lp[face_piece].bottom)),
        |b| toy_y(b.bottom),
    );
    let body_height = (toy_y(lp[0].top) - toy_y(lp[0].bottom)).max(1.0);
    let head_y = if stacked {
        let neck = layout
            .joint_named("head")
            .map_or(lp[face_piece].bottom, |j| layout.joints()[j].pivot.1);
        toy_y(neck)
    } else {
        band + 0.6 * (face_low - band).max(0.2 * body_height)
    };
    let chest_y = 0.5 * (band + head_y);
    let head_full = (face_low - 0.04 * body_height).max(head_y + 1.0);
    let scaled = |p: [f64; 3]| p.map(|v| SCALE * v + 0.0);
    let mut bones: Vec<Bone> = Vec::new();
    let mut add = |name: String, parent: Option<usize>, joint: [f64; 3]| {
        bones.push(Bone::new(name, parent, joint));
        bones.len() - 1
    };
    let root = add("root".into(), None, [0.0; 3]);
    let body_bone = add("body".into(), Some(root), [0.0; 3]);
    // The trunk's joints lie in the middle of the body's rounds, which on a
    // lopsided toy leave the axis.
    let middle = |y: f64| built_pieces[0].middle_at(y);
    let chest = add(
        "chest".into(),
        Some(body_bone),
        scaled([middle(chest_y), chest_y, 0.0]),
    );
    let head = add(
        "head".into(),
        Some(chest),
        scaled([middle(head_y), head_y, 0.0]),
    );
    let trunk = Trunk {
        root,
        body: body_bone,
        chest,
        head,
        stacked,
        band,
        chest_y,
        head_y,
        head_full,
        plant: if is_grown {
            PLANT_FLOOR.max(GROWN_PLANT * lp[0].half_width)
        } else {
            PLANT_FLOOR
        },
    };

    // Each part's bones, hosts first.
    let mut own: Vec<Vec<usize>> = vec![Vec::new(); lparts.len()];
    for &i in &order {
        let p = &lparts[i];
        let shares = bone_shares(p.kind);
        if shares.is_empty() {
            continue;
        }
        let spine = &built_parts[i].spine;
        let root_y = spine[0][1];
        let mut parent = match p.host {
            Host::Piece(k) if stacked && k == face_piece => head,
            Host::Piece(_) => trunk.bone_at(root_y),
            Host::Part(k) => own[k].last().copied().unwrap_or(head),
        };
        for (k, &f) in shares.iter().enumerate() {
            let b = add(
                format!("{}.{k}", p.name),
                Some(parent),
                scaled(point_at(spine, f)),
            );
            own[i].push(b);
            parent = b;
        }
    }
    let _ = add;

    // What each part's vertices follow.
    let weights_of = |i: usize| -> Weights {
        let p = &lparts[i];
        let host_follow = |k: usize| -> Weights {
            if !own[k].is_empty() {
                Weights::Chain {
                    bones: own[k].clone(),
                    at: bone_shares(lparts[k].kind).to_vec(),
                    spine: built_parts[k].spine.clone(),
                    contact: false,
                }
            } else {
                Weights::Rigid(head)
            }
        };
        if !own[i].is_empty() {
            return Weights::Chain {
                bones: own[i].clone(),
                at: bone_shares(p.kind).to_vec(),
                spine: built_parts[i].spine.clone(),
                contact: matches!(p.kind, PartKind::Leg(_)),
            };
        }
        match p.kind {
            PartKind::Leg(LegKind::Foot) | PartKind::FootPad | PartKind::ToeBean => {
                Weights::Rigid(root)
            }
            PartKind::Crown(
                CrownKind::AntlerTine | CrownKind::AntennaBall | CrownKind::SproutLeaf,
            )
            | PartKind::EyeBall => match p.host {
                Host::Part(k) => Weights::Rigid(own[k].last().copied().unwrap_or(head)),
                Host::Piece(_) => Weights::Rigid(head),
            },
            PartKind::InnerEar | PartKind::Patch(_) => match p.host {
                Host::Part(k) => host_follow(k),
                Host::Piece(k) if stacked && k == face_piece => Weights::Rigid(head),
                Host::Piece(_) => Weights::Trunk,
            },
            _ => match p.host {
                Host::Piece(k) if !stacked || k == face_piece => Weights::Rigid(head),
                Host::Piece(_) => Weights::Trunk,
                Host::Part(k) => host_follow(k),
            },
        }
    };
    let influences = |w: &Weights, p: [f64; 3]| -> Vec<(usize, f64)> {
        match w {
            Weights::Trunk => trunk.skin(p[1]),
            Weights::Rigid(b) => vec![(*b, 1.0)],
            Weights::Chain {
                bones,
                at,
                spine,
                contact,
            } => {
                let f = nearest_fraction(spine, p);
                let last = at.len() - 1;
                let mut own: Vec<(usize, f64)> = if f >= at[last] {
                    vec![(bones[last], 1.0)]
                } else {
                    let k = at.iter().rposition(|a| *a <= f).unwrap_or(0);
                    let u = smoothstep(at[k], at[k + 1], f);
                    vec![(bones[k], 1.0 - u), (bones[k + 1], u)]
                };
                if *contact {
                    let r = trunk.planted(p[1]);
                    own = own
                        .into_iter()
                        .map(|(b, w)| (b, w * (1.0 - r)))
                        .chain([(root, r)])
                        .collect();
                }
                own
            }
        }
    };
    let skin_of = |mesh: &Mesh, model: &Mesh, w: &Weights| -> Skin {
        let pulls: Vec<Vec<(usize, f64)>> = mesh
            .positions
            .iter()
            .map(|p| {
                influences(w, *p)
                    .into_iter()
                    .filter(|(_, w)| *w > 0.0)
                    .collect::<Vec<_>>()
            })
            .collect();
        let one = pulls[0].first().map(|p| p.0);
        if pulls.iter().all(|p| p.len() == 1 && Some(p[0].0) == one) {
            Skin::Rigid {
                bone: one.expect("a vertex has a bone"),
            }
        } else {
            Skin::blended(&model.positions, &pulls)
        }
    };
    let to_model_mesh = |m: &Mesh| {
        let mut out = m.clone();
        for p in &mut out.positions {
            *p = scaled(*p);
        }
        out
    };

    // The model's parts: the pieces, then the sewn-on parts.
    let mut materials = super::materials::Materials::default();
    let mut model_parts: Vec<Part> = Vec::new();
    let mut sources = Vec::new();
    let mut piece_parts = Vec::new();
    for (k, (b, piece)) in built_pieces.iter().zip(lp).enumerate() {
        let mesh = to_model_mesh(&b.mesh);
        let w = if stacked && k == face_piece {
            Weights::Rigid(head)
        } else {
            Weights::Trunk
        };
        let skin = skin_of(&b.mesh, &mesh, &w);
        let rows = KnitRows {
            radii: b.row_radii.clone(),
        };
        let material = materials.add(
            &avatar_knitted_toys::layout::Material::Knit(piece.knit.yarn),
            Some((&piece.knit, &rows)),
            drift,
        );
        let name = if k == 0 { "body" } else { "head" };
        piece_parts.push(model_parts.len());
        model_parts.push(Part::new(name, material, mesh, skin));
        sources.push(Source::Piece(k));
    }
    let mut part_index = vec![0; lparts.len()];
    for (i, (b, p)) in built_parts.iter().zip(lparts).enumerate() {
        let mesh = to_model_mesh(&b.mesh);
        let skin = skin_of(&b.mesh, &mesh, &weights_of(i));
        let knit = match (&p.knit, &b.rows, mesh.knit.is_some()) {
            (Some(k), Some(rows), true) => Some((k, rows)),
            _ => None,
        };
        let material = materials.add(&p.material, knit, drift);
        part_index[i] = model_parts.len();
        model_parts.push(Part::new(p.name.clone(), material, mesh, skin));
        sources.push(Source::Part(i));
    }

    // Faces: the face piece and the snout show the face, each mounted eye
    // its own.
    let face_part = piece_parts[face_piece];
    let snout = lparts
        .iter()
        .position(|p| matches!(p.kind, PartKind::Snout(_)));
    let face_square = {
        let b = canvases.face.bounds();
        [b.left, b.top, b.right, b.bottom]
    };
    let footprint = snout.map(|k| lparts[k].outline.as_slice());
    tag(&mut model_parts[face_part].mesh, face_square, footprint);
    model_parts[face_part].face_slot = FACE;
    if let Some(k) = snout {
        let part = &mut model_parts[part_index[k]];
        tag(&mut part.mesh, face_square, None);
        part.face_slot = FACE;
    }
    // The 2D draws the face over everything, so where its ink falls past
    // the face piece and the snout (a mouth opened for talking spilling
    // onto a patch sewn on the face piece, or below a stacked head onto
    // the body) the surface it falls on shows the face too: a stacked
    // toy's body and the patches sewn on a piece, on their front-facing
    // triangles over the face canvas (a stacked toy's body only outside the
    // head's outline, which covers it).
    let mut face_surfaces = vec![face_part];
    face_surfaces.extend(snout.map(|k| part_index[k]));
    let head_outline = face_outline.as_slice();
    let mut also: Vec<(usize, Option<Outline>)> = piece_parts
        .iter()
        .copied()
        .filter(|&p| p != face_part)
        .map(|p| (p, Some(head_outline)))
        .collect();
    also.extend(
        lparts
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                matches!(
                    p.kind,
                    PartKind::Patch(PatchKind::Belly | PatchKind::Spot | PatchKind::Heart)
                ) && matches!(p.host, Host::Piece(_))
            })
            .map(|(i, _)| (part_index[i], None)),
    );
    if is_grown {
        // An arm or a fin over the face piece that reaches into the ink.
        let reaches_ink = |i: usize| {
            let over = lparts[i].draw_order > lp[face_piece].draw_order;
            let mesh = &built_parts[i].mesh;
            let on_ink = |t: usize| {
                let [a, b, c] = mesh.triangles[t].map(|v| space.canvas(mesh.positions[v as usize]));
                let middle = [0, 1].map(|k| (a[k] + b[k] + c[k]) / 3.0);
                crate::model::facing(mesh, t) == crate::model::Facing::Front
                    && [a, b, c, middle].iter().any(|p| ink.at(p[0], p[1]))
            };
            over && matches!(
                lparts[i].kind,
                PartKind::Arm(_) | PartKind::Ear(_) | PartKind::InnerEar | PartKind::Crown(_)
            ) && (0..mesh.triangles.len()).any(on_ink)
        };
        also.extend(
            (0..lparts.len())
                .filter(|&i| reaches_ink(i))
                .map(|i| (part_index[i], None)),
        );
    }
    for (k, except) in also {
        let part = &mut model_parts[k];
        tag(&mut part.mesh, face_square, except);
        if part.mesh.textured_front.iter().any(|t| *t) {
            part.face_slot = FACE;
            face_surfaces.push(k);
        }
    }
    let mut eyes = Vec::new();
    for (slot, (owner, canvas)) in canvases.eyes.iter().enumerate() {
        let FaceOwner::Eye(side) = owner else {
            continue;
        };
        let carrier = lparts.iter().position(|p| {
            matches!(p.kind, PartKind::EyeBall | PartKind::EyeBump) && p.side == *side
        });
        let Some(k) = carrier else { continue };
        let b = canvas.bounds();
        let part = &mut model_parts[part_index[k]];
        tag(&mut part.mesh, [b.left, b.top, b.right, b.bottom], None);
        part.face_slot = 2 + slot as u32;
        eyes.push(ToyEye {
            owner: *owner,
            part: part_index[k],
            slot: 2 + slot as u32,
        });
    }
    let eye_parts: Vec<usize> = eyes.iter().map(|e| e.part).collect();
    let textures = textures::build(layout, &canvases, face_part, &eye_parts, detail, options);

    // Hands and floor chains.
    let tip_of = |i: usize| scaled(*built_parts[i].spine.last().expect("a spine"));
    let mut candidates: Vec<HandCandidate<HandKind>> = Vec::new();
    let mut chains: Vec<(Vec<usize>, [f64; 3])> = Vec::new();
    for (i, p) in lparts.iter().enumerate() {
        if own[i].is_empty() {
            continue;
        }
        let kind = match p.kind {
            PartKind::Arm(ArmKind::Four { lower: true }) => None,
            PartKind::Arm(_) => Some(HandKind::Arm),
            PartKind::Ear(_) => Some(HandKind::Ear),
            PartKind::Crown(CrownKind::Antenna) => Some(HandKind::Antenna),
            PartKind::Crown(CrownKind::SproutStalk) => Some(HandKind::Sprout),
            _ => None,
        };
        if let Some(kind) = kind {
            candidates.push(HandCandidate {
                kind,
                side: match p.side {
                    Side::Left => HandSide::Left,
                    Side::Right => HandSide::Right,
                    Side::Centre => HandSide::Centre,
                },
                bone: *own[i].last().expect("a chain"),
                tip: tip_of(i),
                index: i,
            });
        }
        let floor_chain = matches!(
            p.kind,
            PartKind::Arm(_)
                | PartKind::Ear(_)
                | PartKind::Tail(_)
                | PartKind::EyeStalk
                | PartKind::Crown(CrownKind::Antenna)
        );
        if floor_chain {
            chains.push((own[i].clone(), tip_of(i)));
        }
    }
    let mut hands: [Option<ToyHand>; 2] = [None, None];
    let mut limbs = Vec::new();
    for (slot, side) in [WildSide::Left, WildSide::Right].into_iter().enumerate() {
        let Some(c) = inflated::choose_hand(&HANDS, &candidates, side) else {
            continue;
        };
        let c = candidates[c];
        hands[slot] = Some(ToyHand {
            kind: c.kind,
            part: c.index,
            bone: c.bone,
            at: c.tip,
        });
        let sign = match lparts[c.index].side {
            Side::Left => -1.0,
            Side::Right => 1.0,
            Side::Centre => 0.0,
        };
        limbs.push(RigLimb {
            kind: c.kind,
            side: if sign == 0.0 {
                if slot == 0 {
                    -1.0
                } else {
                    1.0
                }
            } else {
                sign
            },
            raise: sign,
            bones: own[c.index].clone(),
            tip: c.tip,
            slot,
        });
    }
    let top_model = model_parts
        .iter()
        .flat_map(|p| p.mesh.positions.iter())
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    let face_point = {
        let b = canvases.head_ink.unwrap_or(canvases.face.bounds());
        let y = 0.5 * (b.top + b.bottom);
        let x = flatten.map_or(0.0, |f| f.middle);
        let at = space.at(space.axis + x, y, 0.0);
        let heights = Heights::of(&built_pieces[face_piece].mesh, bounds);
        let z = heights
            .front([at[0], at[1]])
            .unwrap_or(built_pieces[face_piece].section.zoff);
        scaled([at[0], at[1], z])
    };
    // Over the middle of the head, which leans or swells on a lopsided toy.
    let head_x = match bend {
        None => 0.0,
        Some(_) => {
            let (lo, hi) = face_outline
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                    (lo.min(p.0), hi.max(p.0))
                });
            SCALE * (0.5 * (lo + hi) - space.axis)
        }
    };
    let anchors = inflated::anchors_under(
        &bones,
        head,
        [head_x, top_model],
        face_point,
        &HANDS,
        &candidates,
    );

    let pose_box = layout.fit().pose_box;
    let drawn = [
        SCALE * (pose_box.bottom - pose_box.top).max(1.0),
        SCALE * (pose_box.right - pose_box.left).max(1.0),
    ];
    let mood_parts: Vec<MoodPart> = lparts
        .iter()
        .enumerate()
        .filter(|(i, _)| !own[*i].is_empty())
        .map(|(i, p)| {
            let spine = &built_parts[i].spine;
            MoodPart {
                kind: p.kind,
                joint: layout.joints()[p.joint].name,
                bones: own[i].clone(),
                from: scaled(spine[0]),
                to: tip_of(i),
                side: match p.side {
                    Side::Left => -1.0,
                    Side::Right => 1.0,
                    Side::Centre => 0.0,
                },
            }
        })
        .collect();
    let postures = moods::postures(&moods::Input {
        layout,
        parts: &mood_parts,
        body: body_bone,
        head,
    });
    let follow = moods::follow_through(&mood_parts);
    let motion = motion(&Rig {
        genome,
        parts: &model_parts,
        bones: &bones,
        height: top_model,
        drawn,
        root,
        body: body_bone,
        chest,
        head,
        limbs,
        chains,
        postures,
        follow,
        talks: layout.talks(),
        blocked_waits: matches!(layout.version(), Version::V3 | Version::V4)
            .then(|| avatar_knitted_toys::decode(genome).mood_side),
    });
    let grounded: Vec<usize> = model_parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.mesh.positions.iter().any(|q| q[1] <= 1e-9))
        .map(|(i, _)| i)
        .collect();
    let contacts: Vec<usize> = model_parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.skin == Skin::Rigid { bone: root })
        .map(|(i, _)| i)
        .collect();
    let ext_parts: Vec<ToyPart> = lparts
        .iter()
        .enumerate()
        .map(|(i, p)| ToyPart {
            kind: p.kind,
            side: p.side,
            placement: p.placement,
            part: part_index[i],
            host: match p.host {
                Host::Piece(k) => piece_parts[k],
                Host::Part(k) => part_index[k],
            },
            bones: own[i].clone(),
            spine: built_parts[i].spine.iter().map(|q| scaled(*q)).collect(),
        })
        .collect();
    let snout_part = snout
        .filter(|&k| {
            matches!(
                lparts[k].kind,
                PartKind::Snout(
                    SnoutKind::Muzzle | SnoutKind::Pig | SnoutKind::Bill | SnoutKind::Beak
                )
            )
        })
        .map(|k| part_index[k]);
    let mut model = Model::new(
        model_parts,
        materials.list,
        bones,
        anchors,
        grounded,
        textures,
        motion,
    );
    model.knitted_toys = Some(KnittedToysExtension {
        version: layout.version(),
        tog: layout.scheme() == Scheme::Tog,
        plan: layout.plan(),
        plan_name: layout.plan_name(),
        eye_mount: layout.eye_mount(),
        talks: layout.talks(),
        depth,
        ground: space.ground,
        axis: space.axis,
        detail_px: detail,
        canvases,
        sources,
        pieces: piece_parts,
        face: face_part,
        snout: snout_part,
        face_surfaces,
        parts: ext_parts,
        eyes,
        hands,
        contacts,
        density: level as u8,
    });
    Ok(model)
}
