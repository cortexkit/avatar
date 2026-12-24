//! Tests of the 3D Knitted toys, through the public data only.
//!
//! "Cases" are the Knitted toys corpus rows (`vectors/knitted-toys/corpus.tsv`),
//! each at its own version, and the probe genomes
//! `avatar_svg::wild::probe_genome(0..PROBES)`, each at version 1, at
//! version 2 with bit 0 of byte 16,002 clear and set, and at version 4 as it
//! is and as lopsided as a toy can be.

/// The pinned rest models' cases and digests, shared with the
/// `knitted_toys_pins` example that writes the pins.
#[path = "../../examples/shared/drawn.rs"]
mod drawn;
#[path = "../../examples/knitted_toys_pins/pins.rs"]
mod pinned;

/// The motion scripts the pose pins run, shared with the
/// `knitted_toys_pins` example.
#[path = "../../examples/shared/scripts.rs"]
mod scripts;

/// Posing helpers shared with the Sprouts tests.
#[path = "../shared/posing.rs"]
mod posing;

mod budget;
mod contact;
mod depth_bytes;
mod faces;
mod grown;
mod hands;
mod layers;
mod motion;
mod pins;
mod same_individual;
mod silhouette;
mod soundness;
mod support;
mod versions;
