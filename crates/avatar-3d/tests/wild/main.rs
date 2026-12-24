//! Tests of the 3D Wild creatures, through the public data only.
//!
//! "Cases" are the Wild corpus genomes (`vectors/wild/corpus.tsv`) and
//! the probe genomes `avatar_svg::wild::probe_genome(0..64)`, all
//! built at version 3. Where a threshold is not met by every case, the test
//! names the cases that miss it, each with the value it measured as its
//! floor: no listed case may fall below its floor, and no other case may
//! miss the threshold. The lists await a visual check of these
//! creatures on the Wild review sheets (`review_sheets --wild` in
//! `avatar-3d-wgpu`).

#[path = "../../examples/shared/drawn.rs"]
mod drawn;
#[path = "../../examples/wild_pins/meshes.rs"]
mod meshes;
#[path = "../../examples/wild_pins/models.rs"]
mod models;
#[path = "../../examples/wild_pins/poses.rs"]
mod poses;

/// The mesh module under the path the shared files name it by.
mod mesh {
    pub use avatar_3d::mesh::*;
}

mod bound;
mod depth_bytes;
mod faceless;
mod faces;
mod floor;
mod motion;
mod pins;
mod same_individual;
mod soundness;
mod support;
mod version_6;
mod versions;
mod welded;
