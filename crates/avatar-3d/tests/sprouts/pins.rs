//! The pinned rest meshes and models.

use avatar_3d::model::Model;

use crate::drawn;
use crate::pinned::{self, committed, DRAWN_PINS, MESH_PINS, MODEL_PINS};
use crate::support::{cases, models};

/// Every pinned case's label with its model, taken from the cases the
/// other tests build.
fn built() -> Vec<(&'static str, &'static Model)> {
    pinned::cases()
        .into_iter()
        .map(|(label, genome, version)| {
            let (case, model) = cases()
                .iter()
                .zip(models())
                .find(|(case, _)| case.label == label)
                .unwrap_or_else(|| panic!("{label} is one of the tests' cases"));
            assert!(
                case.genome == genome && case.version == version,
                "{label} is the same genome and version in the pins and the tests"
            );
            (case.label.as_str(), model)
        })
        .collect()
}

/// Every pinned rest mesh and model has the digests, triangle counts and
/// part counts committed in `vectors/sprouts-3d/`.
#[test]
fn the_rest_meshes_and_models_match_the_pins() {
    let built = built();
    assert_eq!(
        pinned::mesh_lines(built.iter().copied()),
        committed(MESH_PINS)
    );
    assert_eq!(
        pinned::model_lines(built.iter().copied()),
        committed(MODEL_PINS)
    );
}

/// Every pinned model has the border, the inks and the ground shadow
/// committed beside them, and the shadow its 2D tree draws.
#[test]
fn the_borders_and_shadows_match_the_pins_and_the_drawings() {
    let built = built();
    assert_eq!(drawn::lines(built.iter().copied()), committed(DRAWN_PINS));
    for (label, model) in built {
        drawn::assert_shadow_is_the_trees(label, model);
    }
}
