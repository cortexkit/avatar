//! Nothing floats: in every mood's rest posture, apart from
//! sprite-detached parts, a critter's voxels are one piece, every solid
//! piece of four voxels or more has a face of contact with the rest, and
//! the critter stands on the floor.

use std::collections::{HashMap, HashSet};

use avatar_3d::model::Model;
use avatar_3d::motion::math::{m_apply, M4};
use avatar_3d::motion::{Actor, Pose};
use avatar_3d::pixel_critters::{extension, Shape, VOXEL};
use avatar_pixel_critters::PartKind;
use avatar_small_robots::MOODS;

use crate::support::{cases, models, shapes, step};

/// Each bone's skin matrix in `pose`: its pose matrix times its inverse
/// rest matrix, a translation to its joint.
fn skins(model: &Model, pose: &Pose) -> Vec<M4> {
    pose.bones
        .iter()
        .zip(&model.bones)
        .map(|(m, b)| {
            let mut s = *m;
            let j = b.joint;
            for r in 0..3 {
                s[12 + r] -= m[r] * j[0] + m[4 + r] * j[1] + m[8 + r] * j[2];
            }
            s
        })
        .collect()
}

/// The voxels of `shape` with their grid parts where `pose` carries them:
/// each voxel's centre moved by the skin matrix of the bone its part
/// rides, back in voxel units. A rest posture keeps every voxel on the
/// grid, which this checks.
fn posed_voxels(label: &str, shape: &Shape, model: &Model, pose: &Pose) -> Vec<([i32; 3], usize)> {
    let ext = extension(model);
    let skins = skins(model, pose);
    shape
        .voxels
        .iter()
        .map(|&(v, p)| {
            let centre = [
                VOXEL * (f64::from(v[0]) + 0.5 - ext.axis),
                VOXEL * (f64::from(ext.bottom) - f64::from(v[1]) - 0.5),
                VOXEL * (f64::from(v[2]) + 0.5),
            ];
            let q = m_apply(&skins[ext.anatomy[p].bone], centre);
            let back = [
                q[0] / VOXEL + ext.axis - 0.5,
                f64::from(ext.bottom) - q[1] / VOXEL - 0.5,
                q[2] / VOXEL - 0.5,
            ];
            let on_grid = back.map(|a| {
                assert!(
                    (a - a.round()).abs() < 1e-9,
                    "{label}: a rest posture moves voxel {v:?} off the grid to {back:?}"
                );
                a.round() as i32
            });
            (on_grid, p)
        })
        .collect()
}

/// The pieces of the voxels `keep` admits, joined by the steps `steps`.
fn pieces(
    voxels: &[([i32; 3], usize)],
    keep: &dyn Fn(usize) -> bool,
    steps: &[[i32; 3]],
) -> Vec<Vec<([i32; 3], usize)>> {
    let at: HashMap<[i32; 3], usize> = voxels.iter().copied().collect();
    let mut seen: HashSet<[i32; 3]> = HashSet::new();
    let mut out = Vec::new();
    for &(v, p) in voxels {
        if !keep(p) || !seen.insert(v) {
            continue;
        }
        let mut piece = vec![(v, p)];
        let mut k = 0;
        while k < piece.len() {
            let (h, _) = piece[k];
            for d in steps {
                let q = step(h, *d);
                if let Some(&o) = at.get(&q).filter(|&&o| keep(o)) {
                    if seen.insert(q) {
                        piece.push((q, o));
                    }
                }
            }
            k += 1;
        }
        out.push(piece);
    }
    out
}

/// The 26 steps to a voxel sharing a face, an edge or a corner.
fn all_steps() -> Vec<[i32; 3]> {
    let mut out = Vec::new();
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                if (dx, dy, dz) != (0, 0, 0) {
                    out.push([dx, dy, dz]);
                }
            }
        }
    }
    out
}

/// How many pairs of voxels, one of `piece` and one that is not, share an
/// edge.
fn edges(voxels: &[([i32; 3], usize)], piece: &[([i32; 3], usize)]) -> usize {
    let own: HashSet<[i32; 3]> = piece.iter().map(|(v, _)| *v).collect();
    let all: HashSet<[i32; 3]> = voxels.iter().map(|(v, _)| *v).collect();
    let steps: Vec<[i32; 3]> = all_steps()
        .into_iter()
        .filter(|d| d.iter().filter(|a| **a != 0).count() == 2)
        .collect();
    own.iter()
        .flat_map(|v| steps.iter().map(|d| step(*v, *d)))
        .filter(|q| all.contains(q) && !own.contains(q))
        .count()
}

/// A part is a line when the sprite draws it as one (an antler or an
/// antenna) or its mask has no two-by-two block.
fn line(shape: &Shape, p: usize) -> bool {
    let part = &shape.grid.parts()[p];
    let mask = &part.mask;
    matches!(part.kind, PartKind::Antler | PartKind::Antenna)
        || !(0..23).any(|y| (0..23).any(|x| [0, 1, 24, 25].iter().all(|o| mask[y * 24 + x + o])))
}

/// Over every case, at rest (in every mood whose posture moves no bone,
/// the neutral mood among them, with the idle off; mood extras such as
/// tears or Zz are face texture or not drawn in 3D, so they are no
/// voxels), with sprite-detached parts left out: the voxels are one piece
/// joined by faces, edges and corners; every piece joined by faces alone,
/// other than the one holding the lobe the critter stands on (the grid
/// part with no host), is under four voxels or part of a line, or on a grown
/// critter a limb that goes on diagonally, as the sprite draws it, along
/// edges of two voxels or more; detached parts are reported; the lowest
/// voxel's bottom is at y = 0. In every mood's posture the lowest posed
/// vertex is at y = 0.
#[test]
fn a_critter_is_one_piece_apart_from_detached_parts() {
    let faces = [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ];
    let mut detached = 0;
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        let ext = extension(model);
        let keep = |p: usize| !shape.detached[p];
        let reported: Vec<usize> = (0..shape.detached.len())
            .filter(|&p| shape.detached[p])
            .collect();
        assert_eq!(ext.detached, reported, "{}", case.label);
        detached += reported.len();
        let stand = shape
            .grid
            .parts()
            .iter()
            .position(|p| p.host.is_none())
            .expect("a lobe");
        assert!(!shape.detached[stand]);
        for mood in MOODS {
            let label = format!("{} {mood:?}", case.label);
            let pose = Actor::new(model, mood).without_idle().evaluate(0.0);
            let skins = skins(model, &pose);
            let lowest = model
                .parts
                .iter()
                .flat_map(|p| {
                    let skins = &skins;
                    (0..p.mesh.positions.len())
                        .map(move |v| p.skin.pose(v, p.mesh.positions[v], skins)[1])
                })
                .fold(f64::INFINITY, f64::min);
            assert!(
                lowest.abs() < 1e-12,
                "{label}: the lowest vertex at {lowest}"
            );
            // A mood that carries its parts, scales its trunk or turns its
            // head moves voxels off the grid; the motion tests check that
            // its moving parts keep contact with their hosts.
            if !model.motion.mood(mood).offsets.is_empty() {
                continue;
            }
            let voxels = posed_voxels(&label, shape, model, &pose);
            let all = pieces(&voxels, &keep, &all_steps());
            assert_eq!(all.len(), 1, "{label}: {} pieces", all.len());
            for piece in pieces(&voxels, &keep, &faces) {
                if piece.iter().any(|(_, p)| *p == stand) {
                    continue;
                }
                let loose = piece.len() >= 4
                    && !piece.iter().any(|(_, p)| line(shape, *p))
                    && !(case.version.grown() && edges(&voxels, &piece) >= 2);
                assert!(
                    !loose,
                    "{label}: a piece of {} voxels hangs by an edge",
                    piece.len()
                );
            }
            let lowest_row = voxels.iter().map(|(v, _)| v[1]).max().expect("voxels");
            assert_eq!(
                lowest_row + 1,
                ext.bottom,
                "{label}: the lowest voxel's bottom"
            );
        }
    }
    println!("sprite-detached parts over the cases: {detached}");
}
