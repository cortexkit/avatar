//! Tests of the 3D Sprouts, through the public data only.
//!
//! "Cases" are the Sprouts corpus rows (`vectors/sprouts/corpus.tsv`),
//! each at its own version, and the probe genomes
//! `avatar_svg::wild::probe_genome(0..PROBES)`, each at version 1 and at
//! version 2 with bit 0 of byte 16,002 clear and set.

/// The pinned rest models' cases and digests, shared with the
/// `sprouts_pins` example that writes the pins.
#[path = "../../examples/shared/drawn.rs"]
mod drawn;
#[path = "../../examples/sprouts_pins/pins.rs"]
mod pinned;

/// The motion scripts the pose pins run, shared with the `sprouts_pins`
/// example.
#[path = "../../examples/shared/scripts.rs"]
mod scripts;

/// Posing helpers shared with the Knitted toys tests.
#[path = "../shared/posing.rs"]
mod posing;

mod budget;
mod contact;
mod depth_bytes;
mod faces;
mod hands;
mod joins;
mod moods;
mod motion;
mod pins;
mod same_individual;
mod silhouette;
mod soundness;
mod support;
mod version_4;
mod versions;
mod worst;
