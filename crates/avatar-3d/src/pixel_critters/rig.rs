//! A Pixel critter's shape as a [`Model`]: parts, materials, bones,
//! anchors, textures and the stand-in motion.

use avatar_pixel_critters::{PartKind, Side, Slot, Temper, GENOME_LEN};
use avatar_small_robots::MOODS;
use avatar_svg::wild::layout::Side as SvgSide;

use crate::inflated::{self, faceless_face, HandCandidate, HandSide};
use crate::model::{
    Bone, BuildOptions, DirectionColours, Emission, Finish, Material, Model, Part, Skin, FACE,
};

use super::faces::{self, base, Frame, Surface};
use super::motion::{motion, Rig, RigPart};
use super::textures;
use super::voxels::{step, AREA, NB6};
use super::{moves, PixelCrittersExtension, PixelPart, Shape, Version, VOXEL};

/// What part of a Pixel critter may serve as a hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HandKind {
    /// An arm.
    Arm,
    /// A wing.
    Wing,
    /// An ear, a horn, an antler or an antenna.
    Top,
}

/// The hand a gesture uses on each side: an arm on that side, else a wing,
/// else an ear, horn, antler or antenna; with none, the body alone. A part
/// with no mirror partner serves either side.
pub const HANDS: [HandKind; 3] = [HandKind::Arm, HandKind::Wing, HandKind::Top];

/// The hand kind of a part of `kind`, if it may serve as one.
fn hand_of(kind: PartKind) -> Option<HandKind> {
    match kind {
        PartKind::Arm => Some(HandKind::Arm),
        PartKind::Wing => Some(HandKind::Wing),
        PartKind::Ear | PartKind::Horn | PartKind::Antler | PartKind::Antenna => {
            Some(HandKind::Top)
        }
        _ => None,
    }
}

/// The generator's name for a part without its side.
fn kind_name(name: &str) -> &str {
    name.strip_suffix("-r")
        .or_else(|| name.strip_suffix("-l"))
        .unwrap_or(name)
}

/// Builds the model of `shape`; see [`super::build_with`].
pub(super) fn build(
    shape: &Shape,
    temper: &Temper,
    genome: &[u8; GENOME_LEN],
    version: Version,
    tog: bool,
    options: BuildOptions,
) -> Model {
    let grid = &shape.grid;
    let parts = grid.parts();
    let (axis, bottom) = (shape.axis, shape.bottom);
    // A point of the voxel space (y down) in model space.
    let to_model = |p: [f64; 3]| {
        [
            VOXEL * (p[0] - axis) + 0.0,
            VOXEL * (f64::from(bottom) - p[1]) + 0.0,
            VOXEL * p[2] + 0.0,
        ]
    };
    let stand = parts
        .iter()
        .position(|p| p.host.is_none())
        .expect("a critter stands on one lobe");
    let head_lobe = parts.iter().position(|p| p.kind == PartKind::Head);

    // Bones: root, body and head, then each moving part's at its hinge.
    let mut bones = vec![
        Bone::new("root", None, [0.0; 3]),
        Bone::new("body", Some(0), [0.0; 3]),
    ];
    let (body, head) = (1, 2);
    let head_joint = match head_lobe {
        Some(h) => {
            let lowest = (0..AREA)
                .filter(|&c| parts[h].mask[c])
                .map(|c| c as i32 / 24)
                .max()
                .unwrap_or(0);
            // The head of a lopsided critter does not sit over the middle of
            // the lobe it stands on, so it turns about the middle of its own
            // lowest row.
            let middle = if version.grown() {
                let row = (0..AREA)
                    .filter(|&c| parts[h].mask[c] && c as i32 / 24 == lowest)
                    .map(|c| c as i32 % 24);
                let (lo, hi) = row.fold((i32::MAX, i32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
                f64::from(lo + hi + 1) / 2.0
            } else {
                axis
            };
            to_model([middle, f64::from(lowest), shape.head_z + 0.5])
        }
        None => [0.0; 3],
    };
    bones.push(Bone::new("head", Some(body), head_joint));
    let mut bone_of: Vec<Option<usize>> = vec![None; parts.len()];
    bone_of[stand] = Some(body);
    if let Some(h) = head_lobe {
        bone_of[h] = Some(head);
    }
    // The bone each part rides, resolved through what it grows from.
    fn resolve(
        i: usize,
        bone_of: &mut [Option<usize>],
        shape: &Shape,
        head_bone: usize,
        body: usize,
        one_lobe: bool,
    ) -> usize {
        if let Some(b) = bone_of[i] {
            return b;
        }
        let parts = shape.grid.parts();
        let b = if parts[i].kind == PartKind::EyeMount {
            if one_lobe {
                body
            } else {
                head_bone
            }
        } else {
            match shape.hosts[i] {
                Some(h) if h != i => resolve(h, bone_of, shape, head_bone, body, one_lobe),
                _ => body,
            }
        };
        bone_of[i] = Some(b);
        b
    }
    let one_lobe = head_lobe.is_none();
    let mut counts: Vec<(String, Side, usize)> = Vec::new();
    let mut tips: Vec<[f64; 3]> = vec![[0.0; 3]; parts.len()];
    for (i, part) in parts.iter().enumerate() {
        if !shape.moving[i] {
            continue;
        }
        let host = shape.hosts[i].unwrap_or(stand);
        let parent = resolve(host, &mut bone_of, shape, head, body, one_lobe);
        let kind = kind_name(&part.name).to_owned();
        let n = match counts
            .iter_mut()
            .find(|(k, s, _)| *k == kind && *s == part.side)
        {
            Some((_, _, n)) => {
                *n += 1;
                *n
            }
            None => {
                counts.push((kind.clone(), part.side, 0));
                0
            }
        };
        let name = match part.side {
            Side::Left => format!("{kind}.{n}.L"),
            Side::Right => format!("{kind}.{n}.R"),
            Side::Single => format!("{kind}.{n}"),
        };
        let (hinge, tip) = shape.hinges[i].expect("a moving part has a hinge");
        bones.push(Bone::new(name, Some(parent), to_model(hinge)));
        bone_of[i] = Some(bones.len() - 1);
        tips[i] = to_model(tip);
    }
    for i in 0..parts.len() {
        resolve(i, &mut bone_of, shape, head, body, one_lobe);
        if !shape.moving[i] {
            if let Some((v, _)) = shape.voxels.iter().find(|(_, p)| *p == i) {
                tips[i] = to_model(v.map(|a| f64::from(a) + 0.5));
            }
        }
    }

    // Parts, one per pair of slots of each anatomical part, then the face.
    let frame = Frame {
        voxel: VOXEL,
        axis,
        bottom,
    };
    let surface = Surface {
        grid,
        occ: &shape.occ,
        caps: &shape.cap_occ,
        face_of: &shape.face_of,
        fronts: faces::fronts(&shape.occ),
    };
    let merged = faces::merge(&surface, &shape.faces, &frame);
    let palette = grid.palette();
    let outline = palette.slot_colour(Slot::OutlineDark);
    let finish = Finish::new("paint", 0.0).expect("paint is a finish");
    let mut keys: Vec<(Slot, Slot)> = Vec::new();
    let mut materials: Vec<Material> = Vec::new();
    let mut model_parts = Vec::with_capacity(merged.len());
    let mut part_of = Vec::with_capacity(merged.len());
    let mut made: Vec<Vec<usize>> = vec![Vec::new(); parts.len()];
    let mut face_part = None;
    for m in merged {
        let key = (m.front, base(m.surface));
        let material = match keys.iter().position(|k| *k == key) {
            Some(k) => k,
            None => {
                let front = palette.slot_colour(m.front);
                let surface = palette.slot_colour(base(m.surface));
                let name = if m.part.is_some() { "pixel" } else { "face" };
                keys.push(key);
                materials.push(
                    Material::new(name, front, finish, Emission::None)
                        .with_directions(DirectionColours::stepped(front, surface, outline)),
                );
                keys.len() - 1
            }
        };
        let index = model_parts.len();
        let part = match m.part {
            Some(a) => {
                let k = made[a].len();
                made[a].push(index);
                let bone = bone_of[a].expect("every part rides a bone");
                Part::new(
                    format!("{}#{k}", parts[a].name),
                    material,
                    m.mesh,
                    Skin::Rigid { bone },
                )
            }
            None => {
                face_part = Some(index);
                let bone = if one_lobe { body } else { head };
                Part::new("face", material, m.mesh, Skin::Rigid { bone }).with_face_slot(FACE)
            }
        };
        model_parts.push(part);
        part_of.push(m.part);
    }

    // Anchors.
    let top = model_parts
        .iter()
        .flat_map(|p| p.mesh.positions.iter())
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    let face_host = grid.face_host();
    let face_cells: Vec<usize> = (0..AREA)
        .filter(|&c| shape.face_of[c] == Some(face_host))
        .collect();
    let face = if face_cells.is_empty() {
        faceless_face(&model_parts[0].mesh)
    } else {
        let n = face_cells.len() as f64;
        let x = face_cells
            .iter()
            .map(|&c| f64::from(c as i32 % 24) + 0.5)
            .sum::<f64>()
            / n;
        let y = face_cells
            .iter()
            .map(|&c| f64::from(c as i32 / 24) + 0.5)
            .sum::<f64>()
            / n;
        let z = face_cells
            .iter()
            .filter_map(|&c| shape.front(c as i32 % 24, c as i32 / 24))
            .max()
            .unwrap_or(0);
        to_model([x, y, f64::from(z + 1)])
    };
    let candidates: Vec<HandCandidate<HandKind>> = parts
        .iter()
        .enumerate()
        .filter(|(i, _)| shape.moving[*i] && !shape.detached[*i])
        .filter_map(|(i, p)| {
            Some(HandCandidate {
                kind: hand_of(p.kind)?,
                side: match p.side {
                    Side::Left => HandSide::Left,
                    Side::Right => HandSide::Right,
                    Side::Single => HandSide::Centre,
                },
                bone: bone_of[i].expect("a moving part has a bone"),
                tip: tips[i],
                index: i,
            })
        })
        .collect();
    let anchors = inflated::anchors(&bones, head, top, face, &HANDS, &candidates);

    let textures = textures::build(grid, face_part, options);
    let drawn = {
        let filled: Vec<usize> = (0..AREA)
            .filter(|&c| grid.cells()[c].colour.is_some())
            .collect();
        let span = |f: &dyn Fn(usize) -> i32| {
            let lo = filled.iter().map(|&c| f(c)).min().unwrap_or(0);
            let hi = filled.iter().map(|&c| f(c)).max().unwrap_or(0);
            VOXEL * f64::from(hi - lo + 1)
        };
        [span(&|c| c as i32 / 24), span(&|c| c as i32 % 24)]
    };
    let glance = if one_lobe { body } else { head };
    // The lobe the critter stands on: the rows from the floor to its top,
    // and its widest row.
    let cells_of = |p: usize| (0..AREA).filter(move |&c| parts[p].mask[c]);
    let stand_top = cells_of(stand).map(|c| c as i32 / 24).min().unwrap_or(0);
    let widest = (0..24)
        .filter_map(|row| {
            let xs = cells_of(stand)
                .filter(|&c| c as i32 / 24 == row)
                .map(|c| c as i32 % 24);
            let (lo, hi) = xs.fold((i32::MAX, i32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
            // `then`, not `then_some`: an empty row leaves lo above hi, and
            // the width must not be computed for it.
            (lo <= hi).then(|| hi - lo + 1)
        })
        .max()
        .unwrap_or(1);
    let top_lobe = head_lobe.unwrap_or(stand);
    let top_row = cells_of(top_lobe).map(|c| c as i32 / 24).min().unwrap_or(0);
    let head_reach = VOXEL * f64::from(bottom - top_row) - bones[glance].joint[1];
    let look_depth = ((face[2] - bones[glance].joint[2]) / VOXEL).max(2.0);
    // Each part's voxels.
    let mut voxels_of: Vec<Vec<[i32; 3]>> = vec![Vec::new(); parts.len()];
    for &(v, p) in &shape.voxels {
        voxels_of[p].push(v);
    }
    let centre = |v: [i32; 3]| to_model(v.map(|a| f64::from(a) + 0.5));
    let moving: Vec<usize> = (0..parts.len()).filter(|&i| shape.moving[i]).collect();
    let rig_parts = moving
        .iter()
        .map(|&i| {
            let host = shape.hosts[i].unwrap_or(stand);
            let bone = bone_of[i].expect("a moving part has a bone");
            let own = &voxels_of[i];
            let mut pairs = Vec::new();
            for &v in own {
                for d in NB6 {
                    let w = step(v, d);
                    if shape.at(w) == Some(host) {
                        pairs.push([centre(v), centre(w)]);
                    }
                }
            }
            // Flush: the part's front lies in the plane of a front face its
            // host shows in the rows round it.
            let front = own.iter().map(|v| v[2] + 1).max().unwrap_or(i32::MIN);
            let (y0, y1) = own.iter().fold((i32::MAX, i32::MIN), |(lo, hi), v| {
                (lo.min(v[1]), hi.max(v[1]))
            });
            let flush = voxels_of[host].iter().any(|w| {
                w[1] >= y0 - 2
                    && w[1] <= y1 + 2
                    && w[2] + 1 == front
                    && shape.at(step(*w, [0, 0, 1])).is_none()
            });
            RigPart {
                kind: parts[i].kind,
                side: match parts[i].side {
                    Side::Left => -1.0,
                    Side::Right => 1.0,
                    Side::Single => 0.0,
                },
                bone,
                host_bone: bones[bone]
                    .parent
                    .expect("a moving part's bone has a parent"),
                hinge: bones[bone].joint,
                tip: tips[i],
                hand: hand_of(parts[i].kind).filter(|_| !shape.detached[i]),
                detached: shape.detached[i],
                capped: !shape.detached[i] && !shape.caps_omitted.contains(&i),
                pairs,
                flush,
            }
        })
        .collect();
    let hands = [SvgSide::Left, SvgSide::Right].map(|side| {
        let chosen = inflated::choose_hand(&HANDS, &candidates, side)?;
        moving.iter().position(|&i| i == candidates[chosen].index)
    });
    let motion = motion(&Rig {
        genome,
        parts: &model_parts,
        bones: &bones,
        height: top,
        drawn,
        body,
        head,
        glance,
        one_lobe,
        trunk: [f64::from(bottom - stand_top), f64::from(widest)],
        head_reach,
        look_depth,
        side: f64::from(temper.side.signum()),
        hop_rows: if temper.hop { 2.0 } else { 1.0 },
        torso: parts.iter().any(|p| p.kind == PartKind::Torso),
        crossed: temper.crossed,
        poses: MOODS.map(|m| grid.pose(m)),
        moving: rig_parts,
        hands,
        face: face_part.is_some(),
        blocked_waits: version
            .blocked_waits()
            .then(|| f64::from(temper.side.signum())),
    });
    let grounded = model_parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.mesh.positions.iter().any(|q| q[1] == 0.0))
        .map(|(i, _)| i)
        .collect();
    let anatomy = parts
        .iter()
        .enumerate()
        .map(|(i, p)| PixelPart {
            name: p.name.clone(),
            kind: p.kind,
            side: p.side,
            bone: bone_of[i].expect("every part rides a bone"),
            moving: moves(p.kind),
            detached: shape.detached[i],
            cap: shape.caps.iter().filter(|(_, q)| *q == i).count(),
            hand: hand_of(p.kind).filter(|_| shape.moving[i] && !shape.detached[i]),
            parts: made[i].clone(),
            tip: tips[i],
        })
        .collect();
    let mut model = Model::new(
        model_parts,
        materials,
        bones,
        anchors,
        grounded,
        textures,
        motion,
    );
    model.pixel_critters = Some(PixelCrittersExtension {
        version,
        tog,
        one_lobe,
        depth: shape.depth.clone(),
        axis,
        bottom,
        anatomy,
        part_of,
        face: face_part,
        detached: (0..parts.len()).filter(|&i| shape.detached[i]).collect(),
        caps_omitted: shape.caps_omitted.clone(),
        bridges: shape.bridges,
    });
    model
}
