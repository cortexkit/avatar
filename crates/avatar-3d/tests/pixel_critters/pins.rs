//! The pinned rest meshes and models.

use crate::drawn;
use crate::pinned::{self, committed, DRAWN_PINS, MESH_PINS, MODEL_PINS};

/// Every pinned rest mesh and model has the digests, triangle counts and
/// part counts committed in `vectors/pixel-critters-3d/`.
#[test]
fn the_rest_meshes_and_models_match_the_pins() {
    let cases = pinned::cases();
    let models = pinned::models(&cases);
    let built: Vec<(&str, &avatar_3d::model::Model)> = cases
        .iter()
        .zip(&models)
        .map(|((label, _, _), model)| (label.as_str(), model))
        .collect();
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
    let cases = pinned::cases();
    let models = pinned::models(&cases);
    let built: Vec<(&str, &avatar_3d::model::Model)> = cases
        .iter()
        .zip(&models)
        .map(|((label, _, _), model)| (label.as_str(), model))
        .collect();
    assert_eq!(drawn::lines(built.iter().copied()), committed(DRAWN_PINS));
    for (label, model) in built {
        drawn::assert_shadow_is_the_trees(label, model);
    }
}

/// The pinned cases include a frog-eyed and a stalk-eyed critter at
/// version 2 with bit 0 of byte 16,002 set, each with its eyes on eye
/// mounts in the TOG build.
#[test]
fn the_pins_include_the_eye_fixtures_with_the_bit_set() {
    let cases = pinned::cases();
    for (name, _) in pinned::FIXTURES {
        let (label, genome, version) = cases
            .iter()
            .find(|(label, _, _)| label.starts_with(&format!("fixture/{name}/")))
            .unwrap_or_else(|| panic!("the {name} fixture is pinned"));
        assert_eq!(*version, avatar_3d::pixel_critters::Version::V2, "{label}");
        assert_eq!(genome[pinned::SCHEME_BYTE] & 1, 1, "{label}");
        let model = pinned::model(genome, *version);
        assert!(avatar_3d::pixel_critters::extension(&model).tog, "{label}");
    }
}
