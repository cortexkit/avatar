//! The box that holds a Wild creature's reach box without posing it
//! ([`avatar_3d::model::Model::bound`]), which the stage's plaza sizes
//! layers by.

use avatar_3d::model::BuildOptions;

use crate::support::{cases, model};

/// For every case, the bound is worked out without posing (the reach box
/// is still unknown after it, so it did not fall back to it) and holds the
/// reach box on every side.
#[test]
fn the_bound_holds_the_reach_box_of_every_case() {
    for (label, genome) in cases() {
        let model = model(&genome, BuildOptions::untextured());
        let bound = model.bound();
        assert!(
            !model.framed(),
            "{label}: the bound fell back to the reach box"
        );
        let reach = model.reach();
        for k in 0..3 {
            assert!(
                bound.lo[k] <= reach.lo[k] && reach.hi[k] <= bound.hi[k],
                "{label}: on axis {k} the bound {bound:?} does not hold the reach box {reach:?}"
            );
        }
    }
}
