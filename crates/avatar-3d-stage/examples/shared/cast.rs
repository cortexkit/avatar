//! The casts of 42 the examples measure and film.
//!
//! The mixed cast holds all six creature types the stage draws, seven of
//! each, as the stage's six-type plaza test casts them. For `i` from 0 to
//! 6, of probe genome `i`: a Sprout `s{i}`, a Knitted toy `t{i}`, a Wild++
//! creature `p{i}` and a Pixel critter `c{i}`, the Sprout and the Wild++
//! creature at version 1 for an even `i` and 2 for an odd one and the toy
//! and the critter at the other version; a Wild creature `w{i}` at version
//! 3 for an even `i` and 4 for an odd one; and a small robot `r{i}` of
//! probe genome `100 + i` at version 1 for an even `i` and 2 for an odd
//! one. They are listed in that order: `s0`, `t0`, `p0`, `c0`, `w0`, `r0`,
//! `s1`, and so on, ending `r6`.
//!
//! The knitted cast holds 42 Knitted toys `t0` to `t41` of probe genomes 0
//! to 41, at version 1 for an even genome and 2 for an odd one.

// Each example uses only part of this module.
#![allow(dead_code)]

use avatar_3d_stage::{
    CreatureSpec, KNITTED_TOYS, PIXEL_CRITTERS, SMALL_ROBOTS, SPROUTS, WILD, WILD_PLUS,
};
use avatar_svg::wild::probe_genome;

/// How many creatures of each type the mixed cast holds.
pub const EACH: u64 = 7;

/// How many toys the knitted cast holds.
pub const KNITTED: u64 = 42;

/// The Wild version the examples draw a Wild creature shown alone at.
pub const WILD_VERSION: u32 = 3;

/// One line saying what the mixed cast is, for the examples' reports.
pub const ABOUT: &str = "7 each of Sprouts, Knitted toys, Wild++ creatures and Pixel critters \
     of probe genomes 0 to 6 at versions 1 and 2 in turn, Wild creatures of the same genomes at \
     versions 3 and 4 in turn, and small robots of probe genomes 100 to 106 at versions 1 and 2 \
     in turn, interleaved";

/// One line saying what the knitted cast is, for the examples' reports.
pub const KNITTED_ABOUT: &str =
    "42 Knitted toys of probe genomes 0 to 41 at versions 1 and 2 in turn";

/// The six creature types, in the order the mixed cast lists them, with
/// the name the examples' reports give each.
pub const TYPES: [(&str, &str); 6] = [
    (SPROUTS, "Sprouts"),
    (KNITTED_TOYS, "Knitted toys"),
    (WILD_PLUS, "Wild++"),
    (PIXEL_CRITTERS, "Pixel critters"),
    (WILD, "Wild"),
    (SMALL_ROBOTS, "small robots"),
];

/// The name the examples' reports give the creature type `avatar_type`.
pub fn type_name(avatar_type: &str) -> &'static str {
    TYPES
        .iter()
        .find(|(t, _)| *t == avatar_type)
        .map_or("another type", |(_, name)| name)
}

/// The mixed cast, keyed `s0`, `t0`, `p0`, `c0`, `w0`, `r0`, `s1`, … ,
/// `r6`.
pub fn mixed_cast() -> Vec<CreatureSpec> {
    (0..EACH)
        .flat_map(|i| {
            let genome = probe_genome(i).to_vec();
            let version = 1 + (i % 2) as u32;
            vec![
                CreatureSpec::sprout(format!("s{i}"), genome.clone(), version),
                CreatureSpec::knitted_toy(format!("t{i}"), genome.clone(), 3 - version),
                CreatureSpec::wild_plus(format!("p{i}"), genome.clone(), version),
                CreatureSpec::pixel_critter(format!("c{i}"), genome.clone(), 3 - version),
                CreatureSpec::wild(format!("w{i}"), genome, 2 + version),
                CreatureSpec {
                    avatar_version: version,
                    ..CreatureSpec::small_robot(format!("r{i}"), probe_genome(100 + i).to_vec())
                },
            ]
        })
        .collect()
}

/// The knitted cast, keyed `t0` to `t41`.
pub fn knitted_cast() -> Vec<CreatureSpec> {
    (0..KNITTED)
        .map(|i| {
            let version = 1 + (i % 2) as u32;
            CreatureSpec::knitted_toy(format!("t{i}"), probe_genome(i).to_vec(), version)
        })
        .collect()
}
