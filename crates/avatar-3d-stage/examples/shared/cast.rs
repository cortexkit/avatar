//! The mixed cast of 42 the examples measure and film: Wild creatures
//! (`creature.wild` version 3) of probe genomes 0 to 20 and small robots of
//! probe genomes 100 to 120, alternating, as the stage's mixed plaza tests
//! cast them.

// Each example uses only part of this module.
#![allow(dead_code)]

use avatar_3d_stage::CreatureSpec;
use avatar_svg::wild::probe_genome;

/// How many Wild creatures the mixed cast holds, and how many small robots.
pub const MIXED_EACH: u64 = 21;

/// The Wild version the mixed cast's Wild creatures are drawn at.
pub const WILD_VERSION: u32 = 3;

/// The mixed cast, keyed `w0`, `r0`, `w1`, `r1`, … : Wild creature `wi`
/// is probe genome `i`, and small robot `ri` probe genome `100 + i`.
pub fn mixed_cast() -> Vec<CreatureSpec> {
    (0..MIXED_EACH)
        .flat_map(|i| {
            [
                CreatureSpec::wild(format!("w{i}"), probe_genome(i).to_vec(), WILD_VERSION),
                CreatureSpec::small_robot(format!("r{i}"), probe_genome(100 + i).to_vec()),
            ]
        })
        .collect()
}
