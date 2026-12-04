//! Version 4 against version 3: the same creature, in the colours bit 0 of
//! byte 16,002 picks, today's when it is 0 and the TOG colours when it is 1.
//! The one other difference is the Waiting face: version 4 waits with the
//! creature's resting mouth instead of a small o, so each Waiting face
//! texture is checked against the 2D face it is drawn from.

use avatar_3d::model::{mesh_bytes, BuildOptions, Model, Texture, TextureContent};
use avatar_3d::wild;
use avatar_svg::wild::{probe_genome, Generation, Layout, GENOME_LEN};
use avatar_svg::Mood;

use crate::models::rig_bytes;
use crate::support::face_raster;

/// The byte whose bit 0 picks the colours version 4 draws in.
const SCHEME_BYTE: usize = 16_002;

/// Probe genome `seed` with bit 0 of byte 16,002 set to `tog`.
fn genome(seed: u64, tog: bool) -> Box<[u8; GENOME_LEN]> {
    let mut genome = Box::new(probe_genome(seed));
    genome[SCHEME_BYTE] = (genome[SCHEME_BYTE] & !1) | u8::from(tog);
    genome
}

/// The creature `genome` builds at `generation`, every texture drawn at 64
/// px.
fn build(genome: &[u8; GENOME_LEN], generation: Generation) -> Model {
    wild::build_with(
        genome,
        generation,
        BuildOptions::default().with_texture_px(64),
    )
    .expect("the probe genomes build")
}

/// What the creature is made of but its colours: its meshes, skeleton and
/// anchors, grounded parts, texture bindings and motion.
fn shape(model: &Model) -> (Vec<u8>, Vec<u8>, String) {
    let bindings: Vec<_> = model.textures.iter().map(|t| (t.binding, t.px)).collect();
    (
        mesh_bytes(model).expect("a built model is finite"),
        rig_bytes(model),
        format!("{:?} {bindings:?} {:?}", model.grounded, model.motion),
    )
}

/// Its colours: its materials and its textures' pixels, without the
/// textures `skip` picks.
fn colours(model: &Model, skip: impl Fn(&Texture) -> bool) -> String {
    let pixels: Vec<_> = model
        .textures
        .iter()
        .filter(|t| !skip(t))
        .map(|t| &t.pixels)
        .collect();
    format!("{:?} {pixels:?}", model.materials)
}

/// Every texture: no texture is skipped.
fn none(_: &Texture) -> bool {
    false
}

/// Whether a texture is the Waiting face, as drawn or blinking.
fn waiting_face(texture: &Texture) -> bool {
    matches!(
        texture.binding.content,
        TextureContent::Face {
            mood: Mood::Waiting,
            ..
        }
    )
}

/// Checks that each Waiting face texture of the version 4 creature `model`
/// that `genome` builds is its 2D Waiting face layer at version 4, rastered
/// over the face canvas at the texture's edge, and returns how many there
/// are.
fn waiting_faces_are_the_2d_faces(model: &Model, genome: &[u8; GENOME_LEN], label: &str) -> usize {
    let layout = Layout::from_genome(genome, Generation::V4).expect("version 4 has a layout");
    let mut count = 0;
    for texture in model.textures.iter().filter(|t| waiting_face(t)) {
        let TextureContent::Face { blinking, .. } = texture.binding.content else {
            unreachable!("a Waiting face is a face");
        };
        let canvas = layout.face_canvas().expect("a face texture has a face");
        let tree = layout
            .face_layer(Mood::Waiting, 0, blinking)
            .expect("opening 0");
        assert_eq!(
            texture.pixels.as_deref(),
            Some(&face_raster(canvas, &tree, texture.px)[..]),
            "{label} Waiting, blinking {blinking}"
        );
        count += 1;
    }
    count
}

#[test]
fn version_4_is_version_3_with_bit_0_clear_and_recoloured_with_it_set() {
    for seed in 0..8 {
        let today = genome(seed, false);
        let (v3, v4) = (build(&today, Generation::V3), build(&today, Generation::V4));
        assert_eq!(shape(&v4), shape(&v3), "probe/{seed} with the bit clear");
        // Every texture but the Waiting face is version 3's, and the
        // Waiting face is the version 4 creature's own 2D face.
        assert_eq!(
            colours(&v4, waiting_face),
            colours(&v3, waiting_face),
            "probe/{seed} with the bit clear"
        );
        let faces = waiting_faces_are_the_2d_faces(&v4, &today, &format!("probe/{seed}"));
        assert_eq!(
            faces,
            v3.textures.iter().filter(|t| waiting_face(t)).count(),
            "probe/{seed}"
        );

        let tog = genome(seed, true);
        let recoloured = build(&tog, Generation::V4);
        assert_eq!(
            shape(&recoloured),
            shape(&v3),
            "probe/{seed} with the bit set"
        );
        assert_ne!(
            format!("{:?}", recoloured.materials),
            format!("{:?}", v3.materials),
            "probe/{seed} with the bit set keeps version 3's colours"
        );
        waiting_faces_are_the_2d_faces(
            &recoloured,
            &tog,
            &format!("probe/{seed} with the bit set"),
        );
        // Version 3 itself never reads the bit.
        let v3_tog = build(&tog, Generation::V3);
        assert_eq!(
            colours(&v3_tog, none),
            colours(&v3, none),
            "probe/{seed} at version 3"
        );
    }
}
