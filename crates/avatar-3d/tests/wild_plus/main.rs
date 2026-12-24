//! Tests of the 3D Wild++ creatures, through the public data only.
//!
//! "Cases" are the Wild++ corpus rows (`vectors/wild-plus/corpus.tsv`),
//! each at its own version, and the probe genomes
//! `avatar_svg::wild::probe_genome(0..PROBES)`, each at version 1 and at
//! version 2 with bit 0 of byte 16,002 clear and set.

/// The pinned rest models' cases and digests, shared with the
/// `wild_plus_pins` example that writes the pins.
#[path = "../../examples/shared/drawn.rs"]
mod drawn;
#[path = "../../examples/wild_plus_pins/pins.rs"]
mod pinned;

/// The motion scripts the pose pins run, shared with the pins examples.
#[path = "../../examples/shared/scripts.rs"]
mod scripts;

mod contact;
mod depth_bytes;
mod faces;
mod motion;
mod pins;
mod rig;
mod same_individual;
mod soundness;
mod support;
mod version_4;
mod versions;
