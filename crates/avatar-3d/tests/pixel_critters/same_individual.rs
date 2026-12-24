//! The same individual: a 3D critter has its 2D sprite's parts, kind by
//! kind and side by side, in the sprite's own order, and each part the
//! sprite shows is a part of the 3D critter. Its colours are the sprite's
//! (`colours`), and its body colour is reported against
//! `avatar::identity_colour` (`report`).

use std::collections::BTreeMap;

use avatar_3d::pixel_critters::{self, extension, Version};
use avatar_pixel_critters::{
    render_tree, render_tree_v2, render_tree_v3, render_tree_v4, CellRole, PartKind, Side,
};
use avatar_svg::Mood;

use crate::support::{cases, models, shapes};

/// Each part kind and side with how many parts have it.
fn counts(parts: impl Iterator<Item = (PartKind, Side)>) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for (kind, side) in parts {
        *out.entry(format!("{kind:?} {side:?}")).or_default() += 1;
    }
    out
}

/// Over every case, the model's grid parts are its own sprite's parts:
/// the same names, kinds and sides in the same order, so the same kinds in
/// the same counts. Every grid part with voxels is built as at least one
/// model part, and every model part but the face is built from one grid
/// part, which lists it.
#[test]
fn the_critter_has_its_sprite_s_parts() {
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        let ext = extension(model);
        let grid = pixel_critters::creature(&case.genome, case.version).grid();
        let sprite: Vec<_> = grid
            .parts()
            .iter()
            .map(|p| (p.name.clone(), p.kind, p.side))
            .collect();
        let built: Vec<_> = ext
            .anatomy
            .iter()
            .map(|p| (p.name.clone(), p.kind, p.side))
            .collect();
        assert_eq!(built, sprite, "{}", case.label);
        assert_eq!(
            counts(ext.anatomy.iter().map(|p| (p.kind, p.side))),
            counts(grid.parts().iter().map(|p| (p.kind, p.side))),
            "{}",
            case.label
        );
        for (i, part) in ext.anatomy.iter().enumerate() {
            let has_voxels = shape.voxels.iter().any(|(_, p)| *p == i);
            assert_eq!(
                !part.parts.is_empty(),
                has_voxels,
                "{}: grid part {} ({})",
                case.label,
                i,
                part.name
            );
            for &m in &part.parts {
                assert_eq!(ext.part_of[m], Some(i), "{}", case.label);
            }
        }
        for (m, of) in ext.part_of.iter().enumerate() {
            match of {
                Some(i) => assert!(ext.anatomy[*i].parts.contains(&m), "{}", case.label),
                None => assert_eq!(ext.face, Some(m), "{}", case.label),
            }
        }
    }
}

/// The part names the neutral 2D tree labels its cells with (`px-<name>`,
/// one name per drawn layer) at the row's own version.
fn tree_names(case: &crate::support::Case) -> Vec<String> {
    let tree = match case.version {
        Version::V1 => render_tree(&case.genome, Mood::Neutral),
        Version::V2 => render_tree_v2(&case.genome, Mood::Neutral),
        Version::V3 => render_tree_v3(&case.genome, Mood::Neutral),
        Version::V4 => render_tree_v4(&case.genome, Mood::Neutral),
    };
    let mut names: Vec<String> = tree
        .primitives
        .iter()
        .filter_map(|p| p.label.strip_prefix("px-").map(str::to_owned))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Checked against the shipped 2D drawing itself, not the grid view: every
/// grid part the neutral sprite shows a body cell of (the cell's owner) is
/// a layer the neutral 2D tree draws, under the same name, and the 3D
/// critter builds it. Outline and seam cells are left out, since the tree
/// draws them as layers of their own (`edge` and `seam`), as are face
/// cells, which the face layers cover.
#[test]
fn every_part_the_sprite_shows_is_built() {
    for (case, model) in cases().iter().zip(models()) {
        let ext = extension(model);
        let names = tree_names(case);
        let grid = pixel_critters::creature(&case.genome, case.version).grid();
        let mut shown: Vec<usize> = grid
            .cells()
            .iter()
            .filter(|c| c.role == Some(CellRole::Body))
            .filter_map(|c| c.owner)
            .collect();
        shown.sort_unstable();
        shown.dedup();
        for i in shown {
            let part = &ext.anatomy[i];
            assert!(
                names.contains(&part.name),
                "{}: the 2D tree draws no layer {} ({:?}); it draws {names:?}",
                case.label,
                part.name,
                part.kind
            );
            assert!(!part.parts.is_empty(), "{}: {}", case.label, part.name);
        }
    }
}
