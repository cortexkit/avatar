//! Version 2 against version 1: the same robot, in the colours bit 0 of
//! byte 16,002 picks, today's when it is 0 and the TOG colours when it is 1.
//! The one other difference is the Waiting face: version 2 waits with the
//! robot's resting mouth where version 1 may open it in a small o, so each
//! Waiting face texture is checked against the 2D face it is drawn from.

use avatar_3d::model::{mesh_bytes, BuildOptions, Model, Texture, TextureContent};
use avatar_3d::robot::{build_at, Version};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::{decode_v2, Mood, GENOME_LEN};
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
/// pixels, without the textures `skip` picks.
fn colours(model: &Model, skip: impl Fn(&Texture) -> bool) -> String {
    let pixels: Vec<_> = model
        .textures
        .iter()
        .filter(|t| !skip(t))
        .map(|t| &t.pixels)
        .collect();
    let status = &avatar_3d::robot::extension(model).status;
    format!("{:?} {status:?} {pixels:?}", model.materials)
}

/// Every texture: no texture is skipped.
fn none(_: &Texture) -> bool {
    false
}

/// Whether a texture is the head's Waiting face, as drawn or blinking.
fn waiting_face(texture: &Texture) -> bool {
    matches!(
        texture.binding.content,
        TextureContent::Face {
            mood: Mood::Waiting,
            ..
        }
    )
}

/// Checks that each Waiting face texture of the version 2 robot `model`
/// that `genome` builds is the robot's 2D Waiting face layer rastered at the
/// texture's edge, and returns how many there are.
fn waiting_faces_are_the_2d_faces(model: &Model, genome: &[u8; GENOME_LEN], label: &str) -> usize {
    let robot = decode_v2(genome);
    let mut count = 0;
    for texture in model.textures.iter().filter(|t| waiting_face(t)) {
        let TextureContent::Face { blinking, .. } = texture.binding.content else {
            unreachable!("a Waiting face is a face");
        };
        let layer = robot
            .face_layer(Mood::Waiting, blinking)
            .expect("a face texture has a 2D face layer");
        let want = rasterize_tree(&layer.tree, texture.px, &ImageOptions::default())
            .expect("a face layer rasterizes")
            .pixels;
        assert_eq!(
            texture.pixels.as_deref(),
            Some(&want[..]),
            "{label} Waiting, blinking {blinking}"
        );
        count += 1;
    }
    count
}

#[test]
fn version_2_is_version_1_with_bit_0_clear_and_recoloured_with_it_set() {
    for seed in 0..8 {
        let today = genome(seed, false);
        let (v1, v2) = (build(&today, Version::V1), build(&today, Version::V2));
        assert_eq!(shape(&v2), shape(&v1), "probe/{seed} with the bit clear");
        // Every texture but the Waiting face is version 1's, and the
        // Waiting face is the version 2 robot's own 2D face.
        assert_eq!(
            colours(&v2, waiting_face),
            colours(&v1, waiting_face),
            "probe/{seed} with the bit clear"
        );
        let faces = waiting_faces_are_the_2d_faces(&v2, &today, &format!("probe/{seed}"));
        assert_eq!(
            faces,
            v1.textures.iter().filter(|t| waiting_face(t)).count(),
            "probe/{seed}"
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
        waiting_faces_are_the_2d_faces(
            &recoloured,
            &tog,
            &format!("probe/{seed} with the bit set"),
        );
        // Version 1 itself never reads the bit.
        let v1_tog = build(&tog, Version::V1);
        assert_eq!(
            colours(&v1_tog, none),
            colours(&v1, none),
            "probe/{seed} at version 1"
        );
    }
}
