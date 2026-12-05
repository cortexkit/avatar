//! Version 2: with bit 0 of byte 16,002 clear it builds exactly what
//! version 1 builds; with the bit set the same meshes and skeleton in
//! other colours, but where the 2D's structure itself differs between the
//! colour schemes.

use avatar_3d::knitted_toys::{self, GENOME_LEN};
use avatar_3d::model::{BuildOptions, Model};
use avatar_knitted_toys::layout::{FaceOwner, Layout, Version};
use avatar_svg::wild::probe_genome;

use crate::support::{corpus, with_scheme};

/// The texture edge the textured builds here draw at: small, since only
/// equality matters.
const PX: u32 = 64;

/// The genomes compared: the corpus genomes and these probe genomes.
const SEEDS: std::ops::Range<u64> = 0..24;

fn genomes() -> Vec<(String, Box<[u8; GENOME_LEN]>)> {
    let mut out: Vec<(String, Box<[u8; GENOME_LEN]>)> = corpus()
        .into_iter()
        .filter(|(id, v, _)| *v == Version::V1 && !id.ends_with("-flip"))
        .map(|(id, _, g)| (id, g))
        .collect();
    for seed in SEEDS {
        out.push((format!("probe/{seed}"), Box::new(probe_genome(seed))));
    }
    out
}

/// Whether two models have the same geometry and skeleton: every part's
/// name, mesh, skin and face slot, every bone and anchor.
fn same_shape(a: &Model, b: &Model) -> Result<(), String> {
    if a.parts.len() != b.parts.len() {
        return Err(format!("{} parts, {}", a.parts.len(), b.parts.len()));
    }
    for (p, q) in a.parts.iter().zip(&b.parts) {
        if p.name != q.name || p.mesh != q.mesh || p.skin != q.skin || p.face_slot != q.face_slot {
            return Err(format!("part {} differs", p.name));
        }
    }
    if a.bones != b.bones {
        return Err("the bones differ".into());
    }
    if a.anchors != b.anchors {
        return Err("the anchors differ".into());
    }
    Ok(())
}

/// With the bit clear, version 2's model is version 1's, textures included.
#[test]
fn version_2_with_the_bit_clear_is_version_1() {
    let options = BuildOptions::default().with_texture_px(PX);
    let mut failures = Vec::new();
    for (label, genome) in genomes() {
        let genome = with_scheme(&genome, false);
        let v1 = knitted_toys::build_with(&genome, Version::V1, options).expect("builds");
        let v2 = knitted_toys::build_with(&genome, Version::V2, options).expect("builds");
        if let Err(e) = same_shape(&v1, &v2) {
            failures.push(format!("{label}: {e}"));
        }
        if v1.materials != v2.materials {
            failures.push(format!("{label}: the materials differ"));
        }
        assert_eq!(v1.textures.len(), v2.textures.len(), "{label}");
        for (k, (t1, t2)) in v1.textures.iter().zip(&v2.textures).enumerate() {
            if t1.binding != t2.binding || t1.pixels != t2.pixels {
                failures.push(format!("{label}: texture {k} differs"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The ink boxes the 3D toy's geometry is chosen from: each face owner's.
fn ink_boxes(layout: &Layout) -> Vec<String> {
    layout
        .face_owners()
        .iter()
        .map(|&o: &FaceOwner| format!("{o:?} {:?}", layout.ink_box(o, knitted_toys::CANVAS_DETAIL)))
        .collect()
}

/// With the bit set, version 2 builds the same meshes and skeleton as with
/// it clear, in other colours, but where the 2D's structure differs between
/// the colour schemes: where the TOG colours change the face's ink boxes
/// (a line drawn in another thread), the face canvas, the flattening under
/// the face and the parts kept clear of its ink follow them. The genomes
/// where that happens, and what differs, are printed.
#[test]
fn version_2_with_the_bit_set_keeps_the_shape() {
    let mut failures = Vec::new();
    let mut recoloured = 0;
    let mut differing = Vec::new();
    for (label, genome) in genomes() {
        let (a, b) = (with_scheme(&genome, false), with_scheme(&genome, true));
        let clear =
            knitted_toys::build_with(&a, Version::V2, BuildOptions::untextured()).expect("builds");
        let set =
            knitted_toys::build_with(&b, Version::V2, BuildOptions::untextured()).expect("builds");
        let (la, lb) = (
            Layout::from_genome(&a, Version::V2),
            Layout::from_genome(&b, Version::V2),
        );
        let shape_of = |l: &Layout| {
            let pieces: Vec<_> = l.pieces().iter().map(|p| p.outline.clone()).collect();
            let parts: Vec<_> = l
                .parts()
                .iter()
                .map(|p| (p.name.clone(), p.form.clone(), p.outline.clone()))
                .collect();
            (ink_boxes(l), l.ground_y(), pieces, parts)
        };
        let structure = shape_of(&la) == shape_of(&lb);
        match same_shape(&clear, &set) {
            Ok(()) => {}
            Err(e) if !structure => differing.push(format!("{label}: {e}")),
            Err(e) => failures.push(format!("{label}: {e}, with the same 2D structure")),
        }
        if clear.materials != set.materials {
            recoloured += 1;
        }
    }
    println!("built differently where the 2D structure differs: {differing:#?}");
    assert!(recoloured > 0, "the bit set recolours some toy");
    assert!(failures.is_empty(), "{failures:#?}");
}
