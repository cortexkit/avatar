//! The mixed cast of 42 the examples measure and film: all four creature
//! types the stage draws, as the stage's four-type plaza test casts them.
//! For `i` from 0 to 10, a Wild++ creature `p{i}` and a Pixel critter
//! `c{i}`, both of probe genome `i`, the Wild++ creature at version 1 for an
//! even `i` and 2 for an odd one and the Pixel critter at the other
//! version; and for `i` from 0 to 9, a Wild creature `w{i}` (`creature.wild`
//! version 3) of probe genome `i` and a small robot `r{i}` of probe genome
//! `100 + i`. They are listed in that order: `p0`, `c0`, `w0`, `r0`, `p1`,
//! and so on, ending `p10`, `c10`.

// Each example uses only part of this module.
#![allow(dead_code)]

use avatar_3d_stage::{CreatureSpec, PIXEL_CRITTERS, SMALL_ROBOTS, WILD, WILD_PLUS};
use avatar_svg::wild::probe_genome;

/// How many Wild++ creatures the mixed cast holds, and how many Pixel
/// critters.
pub const NEWER_EACH: u64 = 11;

/// How many Wild creatures the mixed cast holds, and how many small robots.
pub const OLDER_EACH: u64 = 10;

/// The Wild version the mixed cast's Wild creatures are drawn at.
pub const WILD_VERSION: u32 = 3;

/// One line saying what the mixed cast is, for the examples' reports.
pub const ABOUT: &str = "11 Wild++ creatures and 11 Pixel critters of probe genomes 0 to 10 \
     at versions 1 and 2 in turn, 10 Wild creatures (creature.wild 3) of probe genomes 0 to 9 \
     and 10 small robots of probe genomes 100 to 109, interleaved";

/// The four creature types, in the order the mixed cast lists them, with
/// the name the examples' reports give each.
pub const TYPES: [(&str, &str); 4] = [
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

/// The mixed cast, keyed `p0`, `c0`, `w0`, `r0`, `p1`, … , `p10`, `c10`.
pub fn mixed_cast() -> Vec<CreatureSpec> {
    (0..NEWER_EACH)
        .flat_map(|i| {
            let genome = probe_genome(i).to_vec();
            let version = 1 + (i % 2) as u32;
            let mut rows = vec![
                CreatureSpec::wild_plus(format!("p{i}"), genome.clone(), version),
                CreatureSpec::pixel_critter(format!("c{i}"), genome.clone(), 3 - version),
            ];
            if i < OLDER_EACH {
                rows.push(CreatureSpec::wild(format!("w{i}"), genome, WILD_VERSION));
                rows.push(CreatureSpec::small_robot(
                    format!("r{i}"),
                    probe_genome(100 + i).to_vec(),
                ));
            }
            rows
        })
        .collect()
}
