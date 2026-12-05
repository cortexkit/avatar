//! Tests of the 3D Knitted toys, through the public data only.
//!
//! "Cases" are the Knitted toys corpus rows (`vectors/knitted-toys/corpus.tsv`),
//! each at its own version, and the probe genomes
//! `avatar_svg::wild::probe_genome(0..PROBES)`, each at version 1 and at
//! version 2 with bit 0 of byte 16,002 clear and set.

mod budget;
mod contact;
mod depth_bytes;
mod faces;
mod hands;
mod layers;
mod same_individual;
mod silhouette;
mod soundness;
mod support;
mod versions;
