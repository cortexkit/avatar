//! Version 2 against version 1: the same robot, in the colours bit 0 of
//! byte 16,002 picks, today's when it is 0 and the TOG colours when it is 1.

use avatar_3d::model::{mesh_bytes, BuildOptions, Model};
use avatar_3d::robot::{build_at, Version};
use avatar_small_robots::GENOME_LEN;
use avatar_svg::wild::probe_genome;

/// The byte whose bit 0 picks the colours version 2 draws in.
const SCHEME_BYTE: usize = 16_002;

/// Probe genome `seed` with bit 0 of byte 16,002 set to `tog`.
fn genome(seed: u64, tog: bool) -> Box<[u8; GENOME_LEN]> {
    let mut genome = Box::new(probe_genome(seed));
    genome[SCHEME_BYTE] = (genome[SCHEME_BYTE] & !1) | u8::from(tog);
    genome
}

/// The robot `genome` builds at `version`, every texture drawn at 64 px.
fn build(genome: &[u8; GENOME_LEN], version: Version) -> Model {
    build_at(genome, version, BuildOptions::default().with_texture_px(64))
}

/// What the robot is made of but its colours: its meshes, skeleton,
/// anchors, grounded parts, texture bindings and motion.
fn shape(model: &Model) -> (Vec<u8>, String) {
    let bindings: Vec<_> = model.textures.iter().map(|t| (t.binding, t.px)).collect();
    (
        mesh_bytes(model).expect("a built model is finite"),
        format!(
            "{:?} {:?} {:?} {bindings:?} {:?}",
            model.bones, model.anchors, model.grounded, model.motion
        ),
    )
}

/// Its colours: its materials, its status colours and its textures'
/// pixels.
fn colours(model: &Model) -> String {
    let pixels: Vec<_> = model.textures.iter().map(|t| &t.pixels).collect();
    let status = &avatar_3d::robot::extension(model).status;
    format!("{:?} {status:?} {pixels:?}", model.materials)
}

#[test]
fn version_2_is_version_1_with_bit_0_clear_and_recoloured_with_it_set() {
    for seed in 0..8 {
        let today = genome(seed, false);
        let (v1, v2) = (build(&today, Version::V1), build(&today, Version::V2));
        assert_eq!(shape(&v2), shape(&v1), "probe/{seed} with the bit clear");
        assert_eq!(
            colours(&v2),
            colours(&v1),
            "probe/{seed} with the bit clear"
        );

        let tog = genome(seed, true);
        let recoloured = build(&tog, Version::V2);
        assert_eq!(
            shape(&recoloured),
            shape(&v1),
            "probe/{seed} with the bit set"
        );
        assert_ne!(
            format!("{:?}", recoloured.materials),
            format!("{:?}", v1.materials),
            "probe/{seed} with the bit set keeps version 1's colours"
        );
        // Version 1 itself never reads the bit.
        let v1_tog = build(&tog, Version::V1);
        assert_eq!(colours(&v1_tog), colours(&v1), "probe/{seed} at version 1");
    }
}
