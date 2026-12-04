//! A creature with no face has no face slot or face textures, and its face
//! anchor still lies on its surface.

use avatar_3d::model::{BuildOptions, Model, TextureContent, NO_FACE};
use avatar_3d::wild;
use avatar_svg::wild::{decode_genome, probe_genome, Generation, Layout, GENOME_LEN};

use crate::meshes::corpus;

/// The probe genome version 3 finds no room for a face on: the first such
/// seed, beyond the probe genomes 0 to 1999, which all have one.
pub const FACELESS_SEED: u64 = 20373;

/// A probe genome whose mirror axis misses the body's fill half way up, so
/// a faceless face anchor taken on the axis would float.
const NOTCHED_SEED: u64 = 44;

/// The face anchor's point at rest.
fn face_point(model: &Model) -> [f64; 3] {
    let anchor = model
        .anchor("face")
        .expect("every Wild model has a face anchor");
    let joint = model.bones[anchor.bone.expect("the face follows the head")].joint;
    [0, 1, 2].map(|k| joint[k] + anchor.offset[k])
}

fn check(label: &str, layout: &Layout, genome: &[u8; GENOME_LEN]) {
    assert!(layout.placement().is_none(), "{label} has no face");
    let model = wild::build_layout(layout, genome, BuildOptions::default()).expect("it builds");
    let ext = wild::extension(&model);
    assert!(!ext.face && !ext.talks, "{label}");
    assert!(
        model.parts.iter().all(|p| p.face_slot == NO_FACE),
        "{label}"
    );
    assert!(
        model
            .parts
            .iter()
            .all(|p| p.mesh.textured_front.iter().all(|t| !t)),
        "{label}"
    );
    assert!(
        model
            .textures
            .iter()
            .all(|t| !matches!(t.binding.content, TextureContent::Face { .. })),
        "{label}"
    );
    // Nothing waits on a face set: every texture it has is drawn.
    assert!(model.textures.iter().all(|t| t.pixels.is_some()), "{label}");
    // The face anchor is the body vertex nearest the axis with the largest
    // rest z, ties to the lower index.
    let body = &model.parts[0].mesh;
    let nearest = body
        .positions
        .iter()
        .map(|p| p[0].abs())
        .fold(f64::INFINITY, f64::min);
    let mut best: Option<usize> = None;
    for (i, p) in body.positions.iter().enumerate() {
        if p[0].abs() == nearest && best.is_none_or(|b| p[2] > body.positions[b][2]) {
            best = Some(i);
        }
    }
    let want = body.positions[best.expect("a body has vertices")];
    let got = face_point(&model);
    assert!(
        (0..3).all(|k| (got[k] - want[k]).abs() < 1e-12),
        "{label}: the face anchor is at {got:?}, not on the vertex at {want:?}"
    );
}

#[test]
fn a_faceless_creature_has_no_face_and_its_anchor_lies_on_it() {
    let genome = probe_genome(FACELESS_SEED);
    let layout = Layout::from_genome(&genome, Generation::V3).expect("v3");
    check("probe/20373", &layout, &genome);
    for mood in crate::support::moods() {
        let set = wild::face_set(&genome, Generation::V3, mood, 256).expect("v3");
        let talking = wild::talking_faces(&genome, Generation::V3, mood, 256).expect("v3");
        assert!(set.is_empty() && talking.is_empty(), "{mood:?}");
    }

    let (id, genome) = corpus().into_iter().next().expect("a corpus genome");
    let layout = Layout::new_without_face(&decode_genome(&genome), Generation::V3).expect("v3");
    check(&format!("corpus/{id} without a face"), &layout, &genome);

    // On a body whose axis misses the fill half way up, the anchor still
    // lies on a vertex of the body.
    let genome = probe_genome(NOTCHED_SEED);
    let layout = Layout::new_without_face(&decode_genome(&genome), Generation::V3).expect("v3");
    let region =
        avatar_3d::mesh::Region::new(&[layout.outline().iter().map(|&(x, y)| [x, y]).collect()])
            .expect("a ring");
    let top = layout
        .outline()
        .iter()
        .map(|p| p.1)
        .fold(f64::INFINITY, f64::min);
    let mid = 0.5 * (top + wild::ground_cut(&layout));
    assert!(
        !region.contains([wild::AXIS, mid]),
        "the fixture's axis misses its fill"
    );
    check(
        &format!("probe/{NOTCHED_SEED} without a face"),
        &layout,
        &genome,
    );
}
