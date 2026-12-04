//! Tests of the 3D Wild creatures, through the public data only.
//!
//! "Cases" are the Wild corpus genomes and probe genomes 0 to 63, all
//! built at version 3. Where a threshold is not met by every case, the test
//! names the cases that miss it, each with the value it measured as its
//! floor: no listed case may fall below its floor, and no other case may
//! miss the threshold. The lists await the head's visual review of these
//! creatures.

#[path = "../../examples/wild_pins/meshes.rs"]
mod meshes;
#[path = "../../examples/wild_pins/models.rs"]
mod models;

/// The mesh module under the path the shared files name it by.
mod mesh {
    pub use avatar_3d::mesh::*;
}

mod depth_bytes;
mod faceless;
mod faces;
mod pins;
mod same_individual;
mod soundness;
mod support;
mod welded;
