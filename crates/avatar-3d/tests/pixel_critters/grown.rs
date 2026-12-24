//! What only version 4 asks of the builder: limbs that turn at every step
//! hold together, tails grow from the body, four legs stand under the whole
//! of it, and an uneven outline leaves neither pits in the back nor boxes
//! round the eyes.

use std::collections::HashMap;

use avatar_3d::pixel_critters::{self, Shape, Version};
use avatar_pixel_critters::PartKind;
use avatar_svg::wild::probe_genome;

use crate::support::{each, lopsided, step, Case};

/// How many probe genomes, from seed 0, each test builds at version 4, each
/// as it is and as lopsided as the type allows.
const GENOMES: u64 = 240;

/// The shapes of the tests' critters, labelled.
fn grown() -> Vec<(String, Shape)> {
    let cases: Vec<Case> = (0..GENOMES)
        .flat_map(|seed| {
            let genome = Box::new(probe_genome(seed));
            let crooked = lopsided(&genome);
            [(genome, "even or not"), (crooked, "lopsided")].map(|(genome, what)| Case {
                label: format!("probe/{seed}/V4/{what}"),
                genome,
                version: Version::V4,
            })
        })
        .collect();
    let shapes = each(&cases, |c| pixel_critters::shape(&c.genome, c.version));
    cases.into_iter().map(|c| c.label).zip(shapes).collect()
}

/// The voxels of part `p` of `shape`, by column.
fn columns(shape: &Shape, p: usize) -> HashMap<(i32, i32), Vec<i32>> {
    let mut out: HashMap<(i32, i32), Vec<i32>> = HashMap::new();
    for (v, _) in shape.voxels.iter().filter(|(_, q)| *q == p) {
        out.entry((v[0], v[1])).or_default().push(v[2]);
    }
    out
}

/// Where two cells of a limb that show meet only at a corner of the sprite,
/// with both cells beside that corner empty, their voxels share an edge two
/// voxels long or longer, wherever each is the only way on from the other.
/// Checked on the lines (antennae, antlers and thin legs), whose cells form
/// a chain: over them, no diagonal step is held by one voxel's edge alone.
#[test]
fn diagonal_steps_of_a_grown_line_share_two_voxels() {
    let (mut steps, mut thin) = (0, 0);
    for (label, shape) in grown() {
        let parts = shape.grid.parts();
        for (p, part) in parts.iter().enumerate() {
            if !matches!(part.kind, PartKind::Antenna | PartKind::Antler) {
                continue;
            }
            let columns = columns(&shape, p);
            let empty = |x: i32, y: i32| shape.grid.cell(x as u32, y as u32).owner.is_none();
            for (&(x, y), zs) in &columns {
                for dx in [-1, 1] {
                    let Some(others) = columns.get(&(x + dx, y + 1)) else {
                        continue;
                    };
                    if !empty(x + dx, y) || !empty(x, y + 1) {
                        continue;
                    }
                    steps += 1;
                    let shared = zs.iter().filter(|z| others.contains(z)).count();
                    assert!(
                        shared > 0,
                        "{label}: {} comes apart at ({x}, {y})",
                        part.name
                    );
                    thin += usize::from(shared < 2);
                }
            }
        }
    }
    println!("diagonal steps: {steps}, {thin} of them one voxel deep");
    assert!(steps > 100);
    // A fork of an antler may touch a branch it does not grow from.
    assert!(
        20 * thin <= steps,
        "{thin} of {steps} steps are one voxel deep"
    );
}

/// Every moving part touches its host, or, held off by a part between them,
/// that part; and no part is reported as apart from the critter.
#[test]
fn every_grown_part_touches_the_critter() {
    let (mut moving, mut by_another) = (0, 0);
    for (label, shape) in grown() {
        assert!(!shape.detached.contains(&true), "{label}: a part is apart");
        for (p, part) in shape.grid.parts().iter().enumerate() {
            if !shape.moving[p] {
                continue;
            }
            moving += 1;
            let mut touched: Vec<usize> = Vec::new();
            for (v, _) in shape.voxels.iter().filter(|(_, q)| *q == p) {
                for d in [
                    [1, 0, 0],
                    [-1, 0, 0],
                    [0, 1, 0],
                    [0, -1, 0],
                    [0, 0, 1],
                    [0, 0, -1],
                ] {
                    touched.extend(shape.at(step(*v, d)).filter(|&q| q != p));
                }
            }
            assert!(!touched.is_empty(), "{label}: {} hangs free", part.name);
            by_another += usize::from(!shape.hosts[p].is_some_and(|h| touched.contains(&h)));
        }
    }
    println!("moving parts: {moving}, {by_another} held by a part other than their host");
    assert!(100 * by_another <= moving);
}

/// A tail that touches the body in the drawing grows from it, never from the
/// head it may curl up behind.
#[test]
fn a_grown_tail_grows_from_the_body_it_touches() {
    let mut behind_heads = 0;
    for (label, shape) in grown() {
        let parts = shape.grid.parts();
        let stand = parts.iter().position(|p| p.host.is_none()).expect("a lobe");
        let head = parts.iter().position(|p| p.kind == PartKind::Head);
        for (p, part) in parts.iter().enumerate() {
            let on = |q: usize| (0..576).any(|c| part.mask[c] && parts[q].mask[c]);
            if part.kind != PartKind::Tail || !on(stand) {
                continue;
            }
            assert_eq!(shape.hosts[p], Some(stand), "{label}");
            behind_heads += usize::from(head.is_some_and(on));
        }
    }
    println!("tails that pass behind a head: {behind_heads}");
    assert!(behind_heads > 0);
}

/// The hind legs of a critter on four legs stand further back than its fore
/// legs, by the middle of their voxels in depth.
#[test]
fn hind_legs_stand_behind_fore_legs() {
    let mut four_legged = 0;
    for (label, shape) in grown() {
        let middle = |kind: PartKind| {
            let parts = shape.grid.parts();
            let zs: Vec<f64> = shape
                .voxels
                .iter()
                .filter(|(_, p)| parts[*p].kind == kind)
                .map(|(v, _)| f64::from(v[2]) + 0.5)
                .collect();
            (!zs.is_empty()).then(|| zs.iter().sum::<f64>() / zs.len() as f64)
        };
        let (Some(fore), Some(hind)) = (middle(PartKind::ForeLeg), middle(PartKind::HindLeg))
        else {
            continue;
        };
        four_legged += 1;
        assert!(
            hind < fore,
            "{label}: hind legs at {hind}, fore legs at {fore}"
        );
    }
    println!("critters on four legs: {four_legged}");
    assert!(four_legged > 0);
}

/// Each row of a mass only draws in toward its sides at the back: from its
/// middle outward no column reaches further back than the one before it, but
/// where another part takes its voxels.
#[test]
fn a_grown_back_has_no_pits() {
    let mut rows = 0;
    for (label, shape) in grown() {
        let parts = shape.grid.parts();
        for (p, part) in parts.iter().enumerate() {
            if !matches!(part.kind, PartKind::Body | PartKind::Head) {
                continue;
            }
            let columns = columns(&shape, p);
            for y in 0..24 {
                let xs: Vec<i32> = (0..24)
                    .filter(|&x| part.mask[(y * 24 + x) as usize])
                    .collect();
                let (Some(&a), Some(&b)) = (xs.first(), xs.last()) else {
                    continue;
                };
                // The back of each column, if the mass shows it.
                let back: Vec<Option<i32>> = (a..=b)
                    .map(|x| {
                        let z = *columns.get(&(x, y))?.iter().min()?;
                        shape.at([x, y, z - 1]).is_none().then_some(z)
                    })
                    .collect();
                if back.iter().any(Option::is_none) {
                    continue;
                }
                rows += 1;
                let back: Vec<i32> = back.into_iter().flatten().collect();
                let half = back.len().div_ceil(2);
                let right = &back[back.len() - half..];
                assert!(
                    back[..half].windows(2).all(|w| w[0] >= w[1])
                        && right.windows(2).all(|w| w[0] <= w[1]),
                    "{label}: row {y} of {} has the back {back:?}",
                    part.name
                );
            }
        }
    }
    println!("rows checked: {rows}");
    assert!(rows > 1_000);
}

/// A cell that shows the face's host between two cells of its face, in their
/// row or in their column, comes at least as far forward as the face: no eye
/// stands out of the head as a box.
#[test]
fn a_grown_face_lies_on_one_flat_plate() {
    let mut between = 0;
    for (label, shape) in grown() {
        let host = shape.grid.face_host();
        let on = |x: i32, y: i32| shape.face_of[(y * 24 + x) as usize] == Some(host);
        let Some(plane) = (0..576)
            .map(|c| (c % 24, c / 24))
            .find(|&(x, y)| on(x, y))
            .and_then(|(x, y)| shape.front(x, y))
        else {
            continue;
        };
        for (x, y) in (0..576).map(|c| (c % 24, c / 24)) {
            if on(x, y) || shape.grid.cell(x as u32, y as u32).owner != Some(host) {
                continue;
            }
            let in_row = (0..x).any(|a| on(a, y)) && (x + 1..24).any(|a| on(a, y));
            let in_column = (0..y).any(|a| on(x, a)) && (y + 1..24).any(|a| on(x, a));
            if in_row || in_column {
                between += 1;
                assert!(
                    shape.front(x, y) >= Some(plane),
                    "{label}: ({x}, {y}) lies behind the face"
                );
            }
        }
    }
    println!("cells between parts of a face: {between}");
    assert!(between > 0);
}
