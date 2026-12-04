//! Nothing floats: apart from sprite-detached parts, a critter's voxels
//! are one piece, every solid piece of four voxels or more has a face of
//! contact with the rest, and the critter stands on the floor.

use std::collections::HashSet;

use avatar_3d::pixel_critters::{extension, Shape};
use avatar_pixel_critters::PartKind;

use crate::support::{cases, models, shapes, step};

/// The pieces of the voxels `keep` admits, joined by the steps `steps`.
fn pieces(
    shape: &Shape,
    keep: &dyn Fn(usize) -> bool,
    steps: &[[i32; 3]],
) -> Vec<Vec<([i32; 3], usize)>> {
    let mut seen: HashSet<[i32; 3]> = HashSet::new();
    let mut out = Vec::new();
    for &(v, p) in &shape.voxels {
        if !keep(p) || !seen.insert(v) {
            continue;
        }
        let mut piece = vec![(v, p)];
        let mut k = 0;
        while k < piece.len() {
            let (h, _) = piece[k];
            for d in steps {
                let q = step(h, *d);
                if let Some(o) = shape.at(q).filter(|&o| keep(o)) {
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

/// A part is a line when the sprite draws it as one (an antler or an
/// antenna) or its mask has no two-by-two block.
fn line(shape: &Shape, p: usize) -> bool {
    let part = &shape.grid.parts()[p];
    let mask = &part.mask;
    matches!(part.kind, PartKind::Antler | PartKind::Antenna)
        || !(0..23).any(|y| (0..23).any(|x| [0, 1, 24, 25].iter().all(|o| mask[y * 24 + x + o])))
}

/// Over every case, with sprite-detached parts left out: the voxels are one
/// piece joined by faces, edges and corners; every piece joined by faces
/// alone, other than the one holding the lobe the critter stands on (the
/// grid part with no host), is under four voxels or part of a line;
/// detached parts are reported; the lowest voxel's bottom is at y = 0.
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
        let all = pieces(shape, &keep, &all_steps());
        assert_eq!(all.len(), 1, "{}: {} pieces", case.label, all.len());
        for piece in pieces(shape, &keep, &faces) {
            if piece.iter().any(|(_, p)| *p == stand) {
                continue;
            }
            let loose = piece.len() >= 4 && !piece.iter().any(|(_, p)| line(shape, *p));
            assert!(
                !loose,
                "{}: a piece of {} voxels hangs by an edge",
                case.label,
                piece.len()
            );
        }
        let lowest = model
            .parts
            .iter()
            .flat_map(|p| p.mesh.positions.iter())
            .map(|p| p[1])
            .fold(f64::INFINITY, f64::min);
        assert_eq!(lowest, 0.0, "{}", case.label);
    }
    println!("sprite-detached parts over the cases: {detached}");
}
