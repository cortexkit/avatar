//! The pinned rest meshes and models.

use avatar_3d::model::Model;

use crate::pinned::{self, committed, MESH_PINS, MODEL_PINS};
use crate::support::case;

/// Every pinned case's label with its model, taken from the cases the
/// other tests build.
fn built() -> Vec<(&'static str, &'static Model)> {
    pinned::cases()
        .into_iter()
        .map(|(label, genome, version)| {
            let (case, model) = case(&label);
            assert!(
                case.genome == genome && case.version == version,
                "{label} is the same genome and version in the pins and the tests"
            );
            (case.label.as_str(), model)
        })
        .collect()
}

/// Every pinned rest mesh and model has the digests, triangle counts and
/// part counts committed in `vectors/wild-plus-3d/`.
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
