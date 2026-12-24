//! The pinned Wild models: the corpus genomes and probe genomes 0 to 63
//! built without textures at version 3 and at version 6, whose parts grow
//! from the genome, as the `wild_pins` example prints them and the Wild
//! tests check them. For each: the SHA-256 of its rest
//! geometry ([`avatar_3d::model::mesh_bytes`]), the SHA-256 of its skeleton
//! and anchors ([`rig_bytes`]), and its triangle count.

// The example and the tests each use only part of this module.
#![allow(dead_code)]

use std::fs;

use avatar_3d::model::{mesh_bytes, BuildOptions, Model};
use avatar_3d::wild;
use avatar_svg::wild::{probe_genome, Generation, GENOME_LEN};
use sha2::{Digest, Sha256};

use crate::meshes::{corpus, vectors, PROBES};

/// The pins file, relative to the repository's `vectors/`.
pub const MODEL_PINS: &str = "wild-3d/models.tsv";

/// The pins file of what the models take from their drawings
/// (`../shared/drawn.rs`), relative to the repository's `vectors/`.
pub const DRAWN_PINS: &str = "wild-3d/drawn.tsv";
/// The models that file has, as its comment lines name them.
pub const DRAWN: &str =
    "the Wild corpus genomes at versions 3 to 6 and probe genomes 0 to 63 at version 3";

/// The pins file's comment lines.
pub const MODEL_HEADER: &str =
    "# Rest models of the Wild corpus genomes and probe genomes 0 to 63, \
built at version 3 without textures, then the same at version 6:\n# SHA-256 of each model's mesh bytes and of its skeleton and \
anchors, and its triangle count. Written only by \
`cargo run -p cortexkit-avatar-3d --example wild_pins -- --write`.";

/// Every pinned genome, labelled: the corpus, then the probe genomes.
pub fn genomes() -> Vec<(String, Box<[u8; GENOME_LEN]>)> {
    corpus()
        .into_iter()
        .map(|(id, genome)| (format!("corpus/{id}"), genome))
        .chain((0..PROBES).map(|s| (format!("probe/{s}"), Box::new(probe_genome(s)))))
        .collect()
}

/// A genome's untextured model at version 3.
pub fn model(genome: &[u8; GENOME_LEN]) -> Model {
    model_at(genome, Generation::V3)
}

/// A genome's untextured model at `generation`.
pub fn model_at(genome: &[u8; GENOME_LEN], generation: Generation) -> Model {
    wild::build_with(genome, generation, BuildOptions::untextured())
        .expect("every pinned genome builds")
}

/// Every model [`DRAWN_PINS`] has, labelled with its version.
pub fn drawn_models() -> Vec<(String, Model)> {
    let mut out: Vec<(String, Model)> = genomes()
        .into_iter()
        .map(|(label, genome)| (format!("{label}/V3"), model(&genome)))
        .collect();
    for generation in [Generation::V4, Generation::V5, Generation::V6] {
        for (id, genome) in corpus() {
            let label = format!("corpus/{id}/{generation:?}");
            out.push((label, model_at(&genome, generation)));
        }
    }
    out
}

/// A model's skeleton and anchors as bytes: each bone's name, its parent
/// (u32, all ones for none) and its joint, then each anchor's name, its
/// bone (likewise) and its offset. Names are UTF-8 followed by a zero byte,
/// integers little-endian u32 and floats little-endian f64 with −0.0
/// written as +0.0.
pub fn rig_bytes(model: &Model) -> Vec<u8> {
    let mut out = Vec::new();
    let name = |out: &mut Vec<u8>, s: &str| {
        out.extend_from_slice(s.as_bytes());
        out.push(0);
    };
    let index = |out: &mut Vec<u8>, i: Option<usize>| {
        out.extend_from_slice(&i.map_or(u32::MAX, |i| i as u32).to_le_bytes());
    };
    let point = |out: &mut Vec<u8>, p: [f64; 3]| {
        for v in p {
            out.extend_from_slice(&(v + 0.0).to_le_bytes());
        }
    };
    for bone in &model.bones {
        name(&mut out, &bone.name);
        index(&mut out, bone.parent);
        point(&mut out, bone.joint);
    }
    for anchor in &model.anchors {
        name(&mut out, anchor.name);
        index(&mut out, anchor.bone);
        point(&mut out, anchor.offset);
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The pins file's lines without its comments: for each genome its mesh
/// digest, rig digest and triangle count, at version 3 and then, labelled
/// `model/<genome>/V6`, at version 6.
pub fn model_lines() -> Vec<String> {
    let genomes = genomes();
    let mut lines = Vec::new();
    for (generation, suffix) in [(Generation::V3, ""), (Generation::V6, "/V6")] {
        for (label, genome) in &genomes {
            let model = model_at(genome, generation);
            let mesh = mesh_bytes(&model).expect("a built model is finite");
            lines.push(format!(
                "model/{label}{suffix}\t{}\t{}\t{}",
                hex(&mesh),
                hex(&rig_bytes(&model)),
                model.triangle_count()
            ));
        }
    }
    lines
}

/// The committed pins file's lines without its comments.
pub fn committed_models() -> Vec<String> {
    committed_file(MODEL_PINS)
}

/// The lines without comments of the pins file `file`, relative to the
/// repository's `vectors/`.
pub fn committed_file(file: &str) -> Vec<String> {
    let path = vectors().join(file);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}
