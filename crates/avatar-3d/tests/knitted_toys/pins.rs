//! The pinned rest meshes and models.

use avatar_3d::model::{Columns, Decrease, Model, Yarn};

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
/// part counts committed in `vectors/knitted-toys-3d/`.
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

/// The material digest holds each knitted material's yarn: changing one
/// tone of its own yarn, one row's decrease or the column rule changes it,
/// and a pinned toy has knitted materials for it to hold.
#[test]
fn the_material_digest_holds_the_yarn() {
    let (_, model) = built()[0];
    let before = pinned::material_bytes(model);
    let knitted = model
        .materials
        .iter()
        .position(|m| m.yarn.is_some())
        .expect("a pinned toy has a knitted material");
    let digest_with = |change: &dyn Fn(&mut Yarn)| {
        let mut changed = model.clone();
        change(
            changed.materials[knitted]
                .yarn
                .as_mut()
                .expect("the material is knitted"),
        );
        pinned::material_bytes(&changed)
    };
    let tone = digest_with(&|y| y.yarns[0].gap.r ^= 1);
    let row = digest_with(&|y| {
        y.rows[0].decrease = match y.rows[0].decrease {
            Decrease::Halved => Decrease::None,
            _ => Decrease::Halved,
        }
    });
    let columns = digest_with(&|y| {
        y.columns = match y.columns {
            Columns::Wedges => Columns::Rounds {
                front: 1,
                drift: 0.0,
            },
            Columns::Rounds { .. } => Columns::Wedges,
        }
    });
    for (what, after) in [
        ("a tone", tone),
        ("a row", row),
        ("the column rule", columns),
    ] {
        assert_ne!(after, before, "changing {what} changes the material digest");
    }
}
