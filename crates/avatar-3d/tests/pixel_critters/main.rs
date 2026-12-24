//! Pixel critters in 3D: the builder against the grid it is built from,
//! over the corpus rows (`vectors/pixel-critters/corpus.tsv`) and probe
//! genomes at version 1, at version 2 in both colour schemes and at version
//! 4, whose parts are grown cell by cell, some as lopsided as it draws them.

/// The pinned rest models' cases and digests, shared with the
/// `pixel_critters_pins` example that writes the pins.
#[path = "../../examples/shared/drawn.rs"]
mod drawn;
#[path = "../../examples/pixel_critters_pins/pins.rs"]
mod pinned;

/// The motion scripts the pose pins run, shared with the pins examples.
#[path = "../../examples/shared/scripts.rs"]
mod scripts;

mod caps;
mod colours;
mod contact;
mod depth_bytes;
mod grown;
mod motion;
mod pins;
mod report;
mod rig;
mod same_individual;
mod support;
mod surface;
mod versions;
