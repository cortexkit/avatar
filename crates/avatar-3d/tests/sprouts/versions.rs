//! Version 2: with bit 0 of byte 16,002 clear it builds what version 1
//! builds, but for its Waiting face; with the bit set the same meshes and
//! skeleton in other colours, but where the 2D's structure itself differs
//! between the colour schemes.

use avatar_3d::model::{BuildOptions, Model, TextureContent};
use avatar_3d::sprouts;
use avatar_sprouts::layout::{Layout, Version};
use avatar_svg::wild::probe_genome;
use avatar_svg::Mood;

use crate::support::{corpus, with_scheme};

/// The texture edge the textured builds here draw at: small, since only
/// equality matters.
const PX: u32 = 64;

/// The genomes compared: the corpus genomes and these probe genomes.
const SEEDS: std::ops::Range<u64> = 0..24;

fn genomes() -> Vec<(String, Box<[u8; avatar_sprouts::GENOME_LEN]>)> {
    let mut out: Vec<(String, Box<[u8; avatar_sprouts::GENOME_LEN]>)> = corpus()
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
/// name, mesh and skin, every bone and anchor.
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

/// With the bit clear, version 2's model is version 1's, textures included,
/// but for the Waiting face pair.
#[test]
fn version_2_with_the_bit_clear_is_version_1_but_for_waiting() {
    let options = BuildOptions::default().with_texture_px(PX);
    let mut failures = Vec::new();
    for (label, genome) in genomes() {
        let genome = with_scheme(&genome, false);
        let v1 = sprouts::build_with(&genome, Version::V1, options).expect("builds");
        let v2 = sprouts::build_with(&genome, Version::V2, options).expect("builds");
        if let Err(e) = same_shape(&v1, &v2) {
            failures.push(format!("{label}: {e}"));
        }
        if v1.materials != v2.materials {
            failures.push(format!("{label}: the materials differ"));
        }
        assert_eq!(v1.textures.len(), v2.textures.len(), "{label}");
        for (k, (t1, t2)) in v1.textures.iter().zip(&v2.textures).enumerate() {
            if t1.binding != t2.binding {
                failures.push(format!("{label}: binding {k} differs"));
            }
            let waiting = matches!(
                t1.binding.content,
                TextureContent::Face {
                    mood: Mood::Waiting,
                    ..
                }
            );
            if !waiting && t1.pixels != t2.pixels {
                failures.push(format!("{label}: texture {k} differs"));
            }
        }
        // The Waiting face is the 2D's own Waiting face at each version.
        for (version, model) in [(Version::V1, &v1), (Version::V2, &v2)] {
            let set = sprouts::face_set(&genome, version, Mood::Waiting, PX);
            for (index, pixels) in set {
                if model.textures[index].pixels.as_ref() != Some(&pixels) {
                    failures.push(format!("{label} {version:?}: waiting texture {index}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// With the bit set, version 2 builds the same meshes and skeleton as with
/// it clear, in other colours, but where the 2D's structure differs: the
/// bit-set colour scheme (the TOG colours, `avatar_svg::wild::Scheme`)
/// draws some faces wider or narrower (their face box differs),
/// and then the band under the face the body is flattened in, so the
/// body's mesh, and the face anchor on it, differ too. Every other part
/// and every bone is the same.
#[test]
fn version_2_with_the_bit_set_keeps_the_shape() {
    let mut failures = Vec::new();
    let mut recoloured = 0;
    let mut wider = Vec::new();
    for (label, genome) in genomes() {
        let clear = sprouts::build_with(
            &with_scheme(&genome, false),
            Version::V2,
            BuildOptions::untextured(),
        )
        .expect("builds");
        let set = sprouts::build_with(
            &with_scheme(&genome, true),
            Version::V2,
            BuildOptions::untextured(),
        )
        .expect("builds");
        let (a, b) = (
            Layout::from_genome(&with_scheme(&genome, false), Version::V2),
            Layout::from_genome(&with_scheme(&genome, true), Version::V2),
        );
        if a.face_box() == b.face_box() {
            if let Err(e) = same_shape(&clear, &set) {
                failures.push(format!("{label}: {e}"));
            }
        } else {
            wider.push(label.clone());
            let names = |m: &Model| m.parts.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
            if names(&clear) != names(&set) || clear.bones != set.bones {
                failures.push(format!("{label}: the parts or bones differ"));
            }
            for (p, q) in clear.parts.iter().zip(&set.parts).skip(1) {
                if p.mesh != q.mesh || p.skin != q.skin {
                    failures.push(format!("{label}: part {} differs", p.name));
                }
            }
        }
        if clear.materials != set.materials {
            recoloured += 1;
        }
    }
    println!("face box differs between the schemes: {wider:?}");
    assert!(recoloured > 0, "the bit set recolours some creature");
    assert!(failures.is_empty(), "{failures:#?}");
}
