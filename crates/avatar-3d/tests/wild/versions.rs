//! Version 4 against version 3: the same creature, in the colours bit 0 of
//! byte 16,002 picks, today's when it is 0 and the TOG colours when it is 1.

use avatar_3d::model::{mesh_bytes, BuildOptions, Model};
use avatar_3d::wild;
use avatar_svg::wild::{probe_genome, Generation, GENOME_LEN};

use crate::models::rig_bytes;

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

/// Its colours: its materials and its textures' pixels.
fn colours(model: &Model) -> String {
    let pixels: Vec<_> = model.textures.iter().map(|t| &t.pixels).collect();
    format!("{:?} {pixels:?}", model.materials)
}

#[test]
fn version_4_is_version_3_with_bit_0_clear_and_recoloured_with_it_set() {
    for seed in 0..8 {
        let today = genome(seed, false);
        let (v3, v4) = (build(&today, Generation::V3), build(&today, Generation::V4));
        assert_eq!(shape(&v4), shape(&v3), "probe/{seed} with the bit clear");
        assert_eq!(
            colours(&v4),
            colours(&v3),
            "probe/{seed} with the bit clear"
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
        // Version 3 itself never reads the bit.
        let v3_tog = build(&tog, Generation::V3);
        assert_eq!(colours(&v3_tog), colours(&v3), "probe/{seed} at version 3");
    }
}
