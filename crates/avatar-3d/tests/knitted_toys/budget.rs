//! The triangle and bone budgets: every case is within the triangle cap
//! and the bone cap, and so is the constructed worst-case genome, the toy
//! with the most bones a search of the probe genomes found.

use avatar_3d::knitted_toys::{self, MAX_BONES, TRIANGLE_CAP};
use avatar_3d::mesh::check;
use avatar_3d::model::BuildOptions;
use avatar_knitted_toys::layout::{ArmKind, EarKind, Layout, LegKind, PartKind, Version};
use avatar_svg::wild::probe_genome;

use crate::support::{cases, models};

/// The probe genome with the most bones among seeds 0 to 79,999: four arms
/// (both pairs), two tentacle ears a side, six leg tentacles and two eye
/// stalks, 50 bones. The genes that choose a toy's arms, ears, legs, tail,
/// eyes and crown are each picked once, and a toy grows either ears or a
/// crown, so no genome asks for more than four arms' three bones each, four
/// ears' three, six leg tentacles' three, a tail's three, two stalks' two
/// and a crown's two base bones: 55 bones with the trunk's four.
pub const WORST_SEED: u64 = 16_173;

/// The most bones any genome can ask for; see [`WORST_SEED`].
const MOST_POSSIBLE: usize = 4 + 4 * 3 + 4 * 3 + 6 * 3 + 3 + 2 * 2 + 2;

#[test]
fn every_case_keeps_within_the_triangle_and_bone_caps() {
    let mut most = (0, 0);
    let mut densities = [0; 5];
    for (case, model) in cases().iter().zip(models()) {
        let triangles = model.triangle_count();
        assert!(
            triangles <= TRIANGLE_CAP,
            "{}: {triangles} triangles",
            case.label
        );
        assert!(
            model.bones.len() <= MAX_BONES,
            "{}: {} bones",
            case.label,
            model.bones.len()
        );
        most = (most.0.max(triangles), most.1.max(model.bones.len()));
        densities[usize::from(knitted_toys::extension(model).density)] += 1;
    }
    println!(
        "most triangles {}, most bones {}; cases by density level: {densities:?}",
        most.0, most.1
    );
}

#[test]
fn the_worst_case_genome_fits_and_holds_together() {
    let genome = probe_genome(WORST_SEED);
    let layout = Layout::from_genome(&genome, Version::V1);
    let count = |want: fn(PartKind) -> bool| layout.parts().iter().filter(|p| want(p.kind)).count();
    assert_eq!(
        count(|k| matches!(k, PartKind::Arm(ArmKind::Four { .. }))),
        4
    );
    assert_eq!(count(|k| k == PartKind::Ear(EarKind::Tentacles)), 4);
    assert_eq!(count(|k| k == PartKind::Leg(LegKind::Tentacle)), 6);
    assert_eq!(count(|k| k == PartKind::EyeStalk), 2);
    let model =
        knitted_toys::build_with(&genome, Version::V1, BuildOptions::untextured()).expect("builds");
    println!(
        "worst case: {} bones, {} triangles, density {}",
        model.bones.len(),
        model.triangle_count(),
        knitted_toys::extension(&model).density
    );
    assert_eq!(model.bones.len(), 50);
    const { assert!(MOST_POSSIBLE <= MAX_BONES) };
    assert!(model.triangle_count() <= TRIANGLE_CAP);
    for part in &model.parts {
        check::watertight(&part.mesh).unwrap_or_else(|e| panic!("{}: {e}", part.name));
        check::outward(&part.mesh).unwrap_or_else(|e| panic!("{}: {e}", part.name));
    }
}
