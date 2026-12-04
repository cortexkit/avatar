//! Versions: version 2 with the scheme bit clear builds version 1's model;
//! with it set, each row builds from its own scheme's sprite, and matches
//! version 1 only where the two sprites share their structure.

use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::pixel_critters::{self, extension, Shape, Version};
use avatar_pixel_critters::{decode, EyePlan, Grid, PartKind, GENOME_LEN};
use avatar_svg::wild::probe_genome;

use crate::colours::check_front_view;
use crate::support::{corpus, with_scheme, PROBES};

/// Everything a model is drawn from, as text: parts, materials, bones,
/// anchors, grounded parts and textures with their pixels.
fn drawn(model: &Model) -> Vec<String> {
    vec![
        format!("{:?}", model.parts),
        format!("{:?}", model.materials),
        format!("{:?}", model.bones),
        format!("{:?}", model.anchors),
        format!("{:?}", model.grounded),
        format!("{:?}", model.textures),
    ]
}

/// The genomes the version tests run over: the corpus genomes and probes.
fn genomes() -> Vec<(String, Box<[u8; GENOME_LEN]>)> {
    let mut out: Vec<(String, Box<[u8; GENOME_LEN]>)> = corpus()
        .into_iter()
        .filter(|(_, v, _)| *v == Version::V1)
        .map(|(id, _, g)| (id, g))
        .collect();
    out.extend((0..PROBES).map(|s| (format!("probe/{s}"), Box::new(probe_genome(s)))));
    out
}

/// With bit 0 of byte 16,002 clear, version 2 builds exactly version 1's
/// model: meshes, skeleton, anchors, materials, bindings and every mood's
/// face pixels, Waiting included, since the Pixel critters' Waiting face is
/// the same at both versions.
#[test]
fn version_2_with_the_bit_clear_builds_version_1() {
    for (label, genome) in genomes() {
        let clear = with_scheme(&genome, false);
        let options = BuildOptions::default().with_texture_px(64);
        let one = pixel_critters::build_with(&clear, Version::V1, options);
        let two = pixel_critters::build_with(&clear, Version::V2, options);
        assert_eq!(drawn(&one), drawn(&two), "{label}");
        assert!(!extension(&two).tog);
    }
}

/// The structure of a grid: each part's name, kind, side, host, mask and
/// surface slots, and each cell's owner, role and front slot, and the face
/// footprint. Two grids with the same structure differ only in colour.
fn structure(grid: &Grid) -> String {
    let parts: Vec<String> = grid
        .parts()
        .iter()
        .map(|p| {
            format!(
                "{} {:?} {:?} {:?} {:?} {:?}",
                p.name, p.kind, p.side, p.host, p.mask, p.surface
            )
        })
        .collect();
    let cells: Vec<String> = grid
        .cells()
        .iter()
        .map(|c| format!("{:?} {:?} {:?}", c.owner, c.role, c.front))
        .collect();
    format!("{parts:?} {cells:?} {:?}", grid.footprint())
}

/// What differs between two grids' structures, in words.
fn differences(a: &Grid, b: &Grid) -> Vec<&'static str> {
    let mut out = Vec::new();
    let filled = |g: &Grid| {
        g.cells()
            .iter()
            .map(|c| c.colour.is_some())
            .collect::<Vec<_>>()
    };
    if filled(a) != filled(b) {
        out.push("occupancy");
    }
    let mounts = |g: &Grid| {
        g.parts()
            .iter()
            .filter(|p| p.kind == PartKind::EyeMount)
            .map(|p| p.mask.clone())
            .collect::<Vec<_>>()
    };
    if mounts(a) != mounts(b) {
        out.push("eye mounts");
    }
    if a.footprint() != b.footprint() {
        out.push("face footprint");
    }
    let kinds = |g: &Grid| {
        g.parts()
            .iter()
            .map(|p| (p.kind, p.side))
            .collect::<Vec<_>>()
    };
    if kinds(a) != kinds(b) {
        out.push("part kinds");
    }
    if out.is_empty() {
        out.push("masks, owners or slots");
    }
    out
}

/// Where the shape lies, without colours: its voxels, caps, faces' places
/// and the bones.
fn form(shape: &Shape, model: &Model) -> String {
    let faces: Vec<_> = shape
        .faces
        .iter()
        .map(|f| (f.part, f.voxel, f.direction, f.cap, f.face))
        .collect();
    format!(
        "{:?} {:?} {faces:?} {:?}",
        shape.voxels, shape.caps, model.bones
    )
}

/// With the bit set, version 2 builds from its own scheme's sprite: its
/// parts are its own grid's, kind by kind. Where the two schemes' sprites
/// share their structure the 3D form (voxels, caps, faces and bones) is
/// version 1's; each genome whose sprites' structure differs is listed
/// with what differs.
#[test]
fn version_2_with_the_bit_set_follows_its_own_sprite() {
    let mut listed = Vec::new();
    for (label, genome) in genomes() {
        let tog = with_scheme(&genome, true);
        let options = BuildOptions::untextured();
        let one = pixel_critters::build_with(&tog, Version::V1, options);
        let two = pixel_critters::build_with(&tog, Version::V2, options);
        let (s1, s2) = (
            pixel_critters::shape(&tog, Version::V1),
            pixel_critters::shape(&tog, Version::V2),
        );
        let ext = extension(&two);
        assert!(ext.tog);
        let kinds: Vec<_> = ext.anatomy.iter().map(|p| (p.kind, p.side)).collect();
        let own: Vec<_> = s2.grid.parts().iter().map(|p| (p.kind, p.side)).collect();
        assert_eq!(kinds, own, "{label}");
        if structure(&s1.grid) == structure(&s2.grid) {
            assert_eq!(form(&s1, &one), form(&s2, &two), "{label}");
        } else {
            listed.push(format!("{label}: {:?}", differences(&s1.grid, &s2.grid)));
        }
    }
    println!("genomes whose 2D structure differs between the schemes:");
    for line in &listed {
        println!("  {line}");
    }
}

/// The first probe genome whose eyes are laid out as `plan`, with the
/// scheme bit set.
fn eye_plan_fixture(plan: EyePlan) -> Box<[u8; GENOME_LEN]> {
    (0..10_000)
        .map(probe_genome)
        .find(|g| decode(g).genes.face.plan == plan)
        .map(|g| with_scheme(&g, true))
        .unwrap_or_else(|| panic!("a probe genome lays its eyes out as {plan:?}"))
}

/// A Frog and a Stalks critter with the scheme bit set build at version 2
/// with their eye cells in the face, on their eye mounts, and their front
/// view is their own sprite.
#[test]
fn frog_and_stalks_critters_with_the_bit_set_wear_their_eyes_on_mounts() {
    for plan in [EyePlan::Frog, EyePlan::Stalks] {
        let genome = eye_plan_fixture(plan);
        let shape = pixel_critters::shape(&genome, Version::V2);
        let model = pixel_critters::build(&genome, Version::V2);
        let parts = shape.grid.parts();
        let on_mounts = (0..576)
            .filter(|&c| shape.face_of[c].is_some_and(|h| parts[h].kind == PartKind::EyeMount))
            .count();
        println!("{plan:?}: {on_mounts} face cells on eye mounts");
        assert!(on_mounts > 0, "{plan:?}");
        assert!(extension(&model).face.is_some());
        check_front_view(&format!("{plan:?} fixture"), &shape, &model);
    }
}
