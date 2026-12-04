//! The box that holds a small robot's reach box without posing it
//! ([`avatar_3d::model::Model::bound`]), which the stage's plaza sizes
//! layers by.

use avatar_3d::model::BuildOptions;
use avatar_3d::robot::build_with;
use avatar_svg::wild::probe_genome;

use crate::cases;

/// How many probe genomes, from seed 0, are checked beside the corpus.
const PROBES: u64 = 64;

/// For every corpus robot and the robots of probe genomes 0 to 63, the
/// bound is worked out without posing (the reach box is still unknown
/// after it, so it did not fall back to it) and holds the reach box on
/// every side.
#[test]
fn the_bound_holds_the_reach_box_of_every_corpus_and_probe_robot() {
    let robots = cases::corpus()
        .into_iter()
        .chain((0..PROBES).map(|s| (format!("probe/{s}"), Box::new(probe_genome(s)))));
    for (label, genome) in robots {
        let robot = build_with(&genome, BuildOptions::untextured());
        let bound = robot.bound();
        assert!(
            !robot.framed(),
            "{label}: the bound fell back to the reach box"
        );
        let reach = robot.reach();
        for k in 0..3 {
            assert!(
                bound.lo[k] <= reach.lo[k] && reach.hi[k] <= bound.hi[k],
                "{label}: on axis {k} the bound {bound:?} does not hold the reach box {reach:?}"
            );
        }
    }
}
