//! Version 2 against version 1: the same creature, in the colours bit 0
//! of byte 16,002 picks. With the bit clear the model is version 1's, but
//! for the Waiting face, which version 2 draws with the creature's resting
//! mouth; with it set (the curated-palette colour scheme, `Scheme::Tog`),
//! only the colours differ, and the structure too where those colours
//! change the face's backing and so the face canvas.

use avatar_3d::model::{mesh_bytes, BuildOptions, Model, TextureContent};
use avatar_3d::wild_plus;
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_svg::wild::{probe_genome, GENOME_LEN};
use avatar_svg::Mood;
use avatar_wild_plus::{Layout, Version};

use crate::support::{corpus, with_scheme};

/// The probe genomes the versions are compared on, beside the corpus.
const SEEDS: u64 = 12;

fn build(genome: &[u8; GENOME_LEN], version: Version) -> Model {
    wild_plus::build_with(genome, version, BuildOptions::default().with_texture_px(64))
        .expect("every genome builds")
}

/// What the creature is made of but its colours: its meshes (positions,
/// normals, projection and textured-front flags), skeleton, anchors,
/// grounded parts, texture bindings (origins, extents, surfaces) and
/// motion, and which material each part takes.
fn structure(model: &Model) -> (Vec<u8>, String) {
    let bindings: Vec<_> = model.textures.iter().map(|t| (t.binding, t.px)).collect();
    let parts: Vec<_> = model
        .parts
        .iter()
        .map(|p| (&p.name, p.material, p.face_slot, &p.skin))
        .collect();
    (
        mesh_bytes(model).expect("a built model is finite"),
        format!(
            "{:?} {:?} {:?} {bindings:?} {parts:?} {:?} {}",
            model.bones,
            model.anchors,
            model.grounded,
            model.motion,
            model.materials.len()
        ),
    )
}

/// The genomes compared: the corpus's version-1 rows and the first probe
/// genomes, each with bit 0 of byte 16,002 clear.
fn genomes() -> Vec<(String, Box<[u8; GENOME_LEN]>)> {
    let mut out: Vec<(String, Box<[u8; GENOME_LEN]>)> = corpus()
        .into_iter()
        .filter(|(_, v, _)| *v == Version::V1)
        .map(|(id, _, g)| (id, with_scheme(&g, false)))
        .collect();
    out.extend((0..SEEDS).map(|s| (format!("probe {s}"), with_scheme(&probe_genome(s), false))));
    out
}

/// With the bit clear, version 2 builds version 1's model: the same
/// meshes, skeleton, anchors, bindings, materials and every texture's
/// pixels, but the Waiting faces, which are version 2's own 2D Waiting
/// face.
#[test]
fn version_2_with_the_bit_clear_is_version_1() {
    for (label, genome) in genomes() {
        let (v1, v2) = (build(&genome, Version::V1), build(&genome, Version::V2));
        assert_eq!(structure(&v1), structure(&v2), "{label}");
        assert_eq!(v1.materials, v2.materials, "{label}");
        let layout = Layout::from_genome(&genome, Version::V2);
        for (a, b) in v1.textures.iter().zip(&v2.textures) {
            let waiting = a.binding.content.mood() == Some(Mood::Waiting);
            match b.binding.content {
                TextureContent::Face { mood, blinking } if waiting => {
                    let canvas = layout.face_canvas().expect("a face");
                    let tree = canvas.place(&layout.face_layer(mood, 0, blinking).expect("drawn"));
                    let drawn = rasterize_tree(&tree, 64, &ImageOptions::default())
                        .expect("rasterizes")
                        .pixels;
                    assert_eq!(b.pixels.as_ref(), Some(&drawn), "{label}");
                }
                _ if waiting => {}
                _ => assert_eq!(a.pixels, b.pixels, "{label} {:?}", a.binding.content),
            }
        }
    }
}

/// With the bit set, version 2 differs from version 1 in its colours, and
/// in its structure only where the curated-palette colours change the
/// face's backing: then the face canvas, and with it the band of the
/// body's front that is flattened so the face lies on it, the textured-front triangles and the face bindings,
/// differ, and the parts still follow the same
/// anatomy. Each genome whose structure differs is listed with its face
/// canvases.
#[test]
fn version_2_with_the_bit_set_differs_only_in_colour_and_face_backing() {
    let mut differing = Vec::new();
    for (label, genome) in genomes() {
        let tog = with_scheme(&genome, true);
        let (v1, v2) = (build(&genome, Version::V1), build(&tog, Version::V2));
        let canvases = (
            Layout::from_genome(&genome, Version::V1).face_canvas(),
            Layout::from_genome(&tog, Version::V2).face_canvas(),
        );
        let (e1, e2) = (wild_plus::extension(&v1), wild_plus::extension(&v2));
        assert!(e2.tog && !e1.tog);
        assert_eq!(e1.part_of, e2.part_of, "{label}");
        assert_eq!(v1.parts.len(), v2.parts.len(), "{label}");
        assert_eq!(v1.materials.len(), v2.materials.len(), "{label}");
        if canvases.0 == canvases.1 {
            assert_eq!(structure(&v1), structure(&v2), "{label}");
        } else {
            differing.push(format!(
                "{label}: face canvas {:?} becomes {:?}",
                canvases.0, canvases.1
            ));
        }
        // The finish takes its gloss range from the palette recipe version 1
        // reads from byte 160, at both versions, so the colours leave it.
        assert_eq!(v1.materials[0].finish, v2.materials[0].finish, "{label}");
        let colours = |m: &Model| m.materials.iter().map(|m| m.base).collect::<Vec<_>>();
        assert_ne!(colours(&v1), colours(&v2), "{label}");
    }
    println!("genomes whose face backing changes the structure: {differing:#?}");
}
