//! The pinned Pixel critters rest models, as the `pixel_critters_pins`
//! example prints them and the Pixel critters tests check them.
//!
//! The pinned cases are the Pixel critters corpus rows
//! (`vectors/pixel-critters/corpus.tsv`), each once at its own version,
//! then probe genomes 0 to 63 (`avatar_svg::wild::probe_genome`), each at
//! version 1 and at version 2 with bit 0 of byte 16,002 set, so in the TOG
//! colours, then the two eye fixtures ([`fixture`]): a critter whose eyes
//! sit on frog bumps and one whose eyes sit on stalks, both at version 2
//! with the bit set. Version 2 with the bit clear builds version 1's model,
//! which the versions test checks, so it adds no pin. Every case is built
//! without textures.
//!
//! The meshes file has one line per part of each case's model: its label,
//! the SHA-256 of the part's mesh's canonical bytes
//! ([`avatar_3d::mesh::Mesh::canonical_bytes`], the pixel finish's
//! per-vertex data included) and its triangle count. The models file has
//! one line per case: the SHA-256 of its rest geometry
//! ([`avatar_3d::model::mesh_bytes`]: every part's mesh and skin and every
//! texture binding), of its rig ([`rig_bytes`]) and of its materials
//! ([`material_bytes`]), its triangle count and its number of parts.

// The example, the budget workload and the tests each use only part of
// this module.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use avatar_3d::model::{mesh_bytes, BuildOptions, Emission, Model};
use avatar_3d::pixel_critters::{self, Version};
use avatar_pixel_critters::{decode_v2, EyePlan, PartKind, GENOME_LEN};
use avatar_svg::wild::probe_genome;
use sha2::{Digest, Sha256};

/// The meshes pins file, relative to the repository's `vectors/`.
pub const MESH_PINS: &str = "pixel-critters-3d/meshes.tsv";
/// The models pins file, relative to the repository's `vectors/`.
pub const MODEL_PINS: &str = "pixel-critters-3d/models.tsv";
/// The pins file of what the models take from their drawings
/// (`../shared/drawn.rs`), relative to the repository's `vectors/`.
pub const DRAWN_PINS: &str = "pixel-critters-3d/drawn.tsv";
/// The models that file has, as its comment lines name them.
pub const DRAWN: &str = "the Pixel critters models.tsv pins";

/// The meshes pins file's comment lines.
pub const MESH_HEADER: &str = "# Rest meshes of the Pixel critters corpus rows at their own \
versions, of probe genomes 0 to 63 at version 1 and at version 2 with bit 0 of byte 16,002 set, \
and of the frog-eyed and stalk-eyed fixtures at version 2 with the bit set, built without \
textures:\n# for each part of each model, its index and name, the SHA-256 of its mesh's canonical \
bytes (the pixel finish's per-vertex data included) and its triangle count. Written only by \
`cargo run -p cortexkit-avatar-3d --example pixel_critters_pins -- --write`.";

/// The models pins file's comment lines.
pub const MODEL_HEADER: &str = "# Rest models of the Pixel critters corpus rows at their own \
versions, of probe genomes 0 to 63 at version 1 and at version 2 with bit 0 of byte 16,002 set, \
and of the frog-eyed and stalk-eyed fixtures at version 2 with the bit set, built without \
textures:\n# the SHA-256 of each model's mesh bytes, of its skeleton, anchors, grounded parts and \
grid parts, and of its materials with their flat colours, then its triangle count and its number \
of parts. Written only by \
`cargo run -p cortexkit-avatar-3d --example pixel_critters_pins -- --write`.";

/// How many probe genomes, from seed 0, are pinned beside the corpus.
pub const PROBES: u64 = 64;

/// The pose pins file, relative to the repository's `vectors/`.
pub const POSE_PINS: &str = "pixel-critters-3d/poses.tsv";

/// The pose pins file's comment lines.
pub const POSE_HEADER: &str = "# Pose digests of the Pixel critters corpus rows at version 1, \
built without textures, in every mood and motion script, then of the corpus rows at \
versions 3 and 4 in the Blocked mood alone\n# \
(crates/avatar-3d/examples/shared/scripts.rs) at its pinned times. Written only by \
`cargo run -p cortexkit-avatar-3d --example pixel_critters_pins -- --write`.";

/// Whether a pinned case's poses are pinned too: a corpus row at version 1.
pub fn posed(label: &str) -> bool {
    label.starts_with("corpus/") && label.ends_with("/V1")
}

/// Whether a pinned case's Blocked poses are pinned too: a corpus row at
/// version 3, which draws Blocked as worried waiting rather than anger and
/// differs from version 2 in no other mood, or at version 4, which moves its
/// grown parts as version 3 moves its own.
pub fn blocked_posed(label: &str) -> bool {
    label.starts_with("corpus/") && (label.ends_with("/V3") || label.ends_with("/V4"))
}

/// How many probe genomes, from seed 0, an eye fixture is looked for in.
pub const FIXTURE_SEARCH: u64 = 10_000;

/// The byte whose bit 0 picks the colours version 2 draws in.
pub const SCHEME_BYTE: usize = 16_002;

/// One pinned case: its label, genome and version.
pub type Case = (String, Box<[u8; GENOME_LEN]>, Version);

/// The repository's `vectors/` directory.
pub fn vectors() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors")
}

/// The genome stored as `vectors/wild/<id>.hex`.
fn read_genome(id: &str) -> Box<[u8; GENOME_LEN]> {
    let path = vectors().join(format!("wild/{id}.hex"));
    let hex = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let hex = hex.trim();
    assert_eq!(
        hex.len(),
        2 * GENOME_LEN,
        "{} holds one genome",
        path.display()
    );
    let mut genome = Box::new([0_u8; GENOME_LEN]);
    for (i, byte) in genome.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("genome files are hex");
    }
    genome
}

/// `genome` with bit 0 of byte 16,002 set, so version 2 draws it in the
/// TOG colours.
pub fn with_tog(genome: &[u8; GENOME_LEN]) -> Box<[u8; GENOME_LEN]> {
    let mut out = Box::new(*genome);
    out[SCHEME_BYTE] |= 1;
    out
}

/// An eye fixture: the first probe genome, from seed 0, that version 2
/// with bit 0 of byte 16,002 set draws with its eyes laid out as `plan`
/// on eye mounts, with that bit set; and its seed. The plan is the one the
/// neutral sprite draws ([`avatar_pixel_critters::Creature::drawn_face`]),
/// since a face with no room for its eyes is drawn with another.
///
/// # Panics
///
/// Panics when none of the first [`FIXTURE_SEARCH`] probe genomes
/// qualifies.
pub fn fixture(plan: EyePlan) -> (u64, Box<[u8; GENOME_LEN]>) {
    (0..FIXTURE_SEARCH)
        .find_map(|seed| {
            let genome = with_tog(&probe_genome(seed));
            let creature = decode_v2(&genome);
            if creature.genes.face.plan != plan || creature.drawn_face().eye_plan != plan {
                return None;
            }
            let mounted = creature
                .grid()
                .parts()
                .iter()
                .any(|p| p.kind == PartKind::EyeMount);
            mounted.then_some((seed, genome))
        })
        .unwrap_or_else(|| panic!("a probe genome draws its eyes as {plan:?} on mounts"))
}

/// The eye fixtures, labelled: the frog-eyed and the stalk-eyed one.
pub const FIXTURES: [(&str, EyePlan); 2] = [("frog", EyePlan::Frog), ("stalks", EyePlan::Stalks)];

/// Every pinned case, in pin order: the corpus rows, each id and version
/// once in `corpus.tsv` order, labelled `corpus/<id>/<V1|V2|V3|V4>`, then each
/// probe genome labelled `probe/<seed>/V1` and `probe/<seed>/V2/tog`, then
/// the eye fixtures labelled `fixture/<frog|stalks>/<seed>/V2/tog`.
pub fn cases() -> Vec<Case> {
    let list = vectors().join("pixel-critters/corpus.tsv");
    let text = fs::read_to_string(&list).unwrap_or_else(|e| panic!("read {}: {e}", list.display()));
    let mut out: Vec<Case> = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let columns: Vec<&str> = line.split('\t').collect();
        let id = columns[0];
        let version = match columns[2].trim() {
            "1" => Version::V1,
            "2" => Version::V2,
            "3" => Version::V3,
            "4" => Version::V4,
            v => panic!("unknown version {v}"),
        };
        let label = format!("corpus/{id}/{version:?}");
        if out.iter().any(|(seen, _, _)| *seen == label) {
            continue;
        }
        out.push((label, read_genome(id), version));
    }
    for seed in 0..PROBES {
        let genome = probe_genome(seed);
        out.push((format!("probe/{seed}/V1"), Box::new(genome), Version::V1));
        out.push((
            format!("probe/{seed}/V2/tog"),
            with_tog(&genome),
            Version::V2,
        ));
    }
    for (name, plan) in FIXTURES {
        let (seed, genome) = fixture(plan);
        out.push((format!("fixture/{name}/{seed}/V2/tog"), genome, Version::V2));
    }
    out
}

/// A case's untextured rest model.
pub fn model(genome: &[u8; GENOME_LEN], version: Version) -> Model {
    pixel_critters::build_with(genome, version, BuildOptions::untextured())
}

/// Every case's model, built on as many threads as the machine offers, in
/// case order.
pub fn models(cases: &[Case]) -> Vec<Model> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = cases.len().div_ceil(threads).max(1);
    let mut out: Vec<Option<Model>> = (0..cases.len()).map(|_| None).collect();
    std::thread::scope(|scope| {
        for (slots, chunk) in out.chunks_mut(chunk).zip(cases.chunks(chunk)) {
            scope.spawn(move || {
                for (slot, (_, genome, version)) in slots.iter_mut().zip(chunk) {
                    *slot = Some(model(genome, *version));
                }
            });
        }
    });
    out.into_iter()
        .map(|m| m.expect("every case is built"))
        .collect()
}

fn name(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.as_bytes());
    out.push(0);
}

fn index(out: &mut Vec<u8>, i: Option<usize>) {
    let i = i.map_or(u32::MAX, |i| u32::try_from(i).expect("an index fits a u32"));
    out.extend_from_slice(&i.to_le_bytes());
}

fn float(out: &mut Vec<u8>, v: f64) {
    assert!(v.is_finite(), "a built model is finite");
    out.extend_from_slice(&(v + 0.0).to_le_bytes());
}

/// A model's rig as bytes: each bone's name, its parent and its joint;
/// each anchor's name, its bone and its offset; the count and indices of
/// the parts that touch the floor at rest; for each model part the grid
/// part it was built from
/// ([`pixel_critters::PixelCrittersExtension::part_of`]); the face part;
/// then for each grid part its bone, its joint-cap voxel count and whether
/// it is sprite-detached; then the count and indices of the moving parts
/// left without a joint cap, and the two bridge counts. Names are UTF-8
/// followed by a zero byte, indices and counts little-endian u32 with all
/// ones for none, flags one byte, and floats little-endian f64 with −0.0
/// written as +0.0.
pub fn rig_bytes(model: &Model) -> Vec<u8> {
    let mut out = Vec::new();
    for bone in &model.bones {
        name(&mut out, &bone.name);
        index(&mut out, bone.parent);
        bone.joint.iter().for_each(|&v| float(&mut out, v));
    }
    for anchor in &model.anchors {
        name(&mut out, anchor.name);
        index(&mut out, anchor.bone);
        anchor.offset.iter().for_each(|&v| float(&mut out, v));
    }
    index(&mut out, Some(model.grounded.len()));
    for &part in &model.grounded {
        index(&mut out, Some(part));
    }
    let ext = pixel_critters::extension(model);
    for &grid_part in &ext.part_of {
        index(&mut out, grid_part);
    }
    index(&mut out, ext.face);
    for part in &ext.anatomy {
        index(&mut out, Some(part.bone));
        index(&mut out, Some(part.cap));
        out.push(u8::from(part.detached));
    }
    index(&mut out, Some(ext.caps_omitted.len()));
    for &part in &ext.caps_omitted {
        index(&mut out, Some(part));
    }
    for count in ext.bridges {
        index(&mut out, Some(count));
    }
    out
}

/// A model's materials as bytes: for each, its name, its base colour's
/// red, green and blue bytes, its finish's name and its specular,
/// shininess, edge, metal and dark values, then its flat colours: one byte
/// 1 followed by the red, green and blue bytes of each direction's colour
/// in the order of [`avatar_3d::mesh::Direction::ALL`] and of the step
/// lines' colour, or one byte 0 for a material without them. Encoded as in
/// [`rig_bytes`]. A Pixel critter material gives no light.
pub fn material_bytes(model: &Model) -> Vec<u8> {
    let mut out = Vec::new();
    for material in &model.materials {
        name(&mut out, material.name);
        out.extend_from_slice(&[material.base.r, material.base.g, material.base.b]);
        let f = &material.finish;
        name(&mut out, f.name);
        for v in [f.specular, f.shininess, f.edge, f.metal, f.dark] {
            float(&mut out, v);
        }
        assert_eq!(
            material.emission,
            Emission::None,
            "a Pixel critter material gives no light"
        );
        match &material.directions {
            Some(set) => {
                out.push(1);
                for c in set.colours.iter().chain([&set.outline]) {
                    out.extend_from_slice(&[c.r, c.g, c.b]);
                }
            }
            None => out.push(0),
        }
    }
    out
}

/// The SHA-256 of `bytes`, in hex.
pub fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The meshes file's lines without its comments: for each case and each
/// part of its model, `mesh/<case>/<index>/<name>`, the digest of the
/// part's mesh and its triangle count.
pub fn mesh_lines<'a>(built: impl IntoIterator<Item = (&'a str, &'a Model)>) -> Vec<String> {
    let mut lines = Vec::new();
    for (label, model) in built {
        for (i, part) in model.parts.iter().enumerate() {
            let bytes = part.mesh.canonical_bytes().expect("a built mesh is finite");
            lines.push(format!(
                "mesh/{label}/{i}/{}\t{}\t{}",
                part.name,
                hex(&bytes),
                part.mesh.triangles.len()
            ));
        }
    }
    lines
}

/// The models file's lines without its comments: for each case its mesh,
/// rig and material digests, its triangle count and its number of parts.
pub fn model_lines<'a>(built: impl IntoIterator<Item = (&'a str, &'a Model)>) -> Vec<String> {
    built
        .into_iter()
        .map(|(label, model)| {
            let mesh = mesh_bytes(model).expect("a built model is finite");
            format!(
                "model/{label}\t{}\t{}\t{}\t{}\t{}",
                hex(&mesh),
                hex(&rig_bytes(model)),
                hex(&material_bytes(model)),
                model.triangle_count(),
                model.parts.len()
            )
        })
        .collect()
}

/// The committed pins file `file` (relative to `vectors/`), its lines
/// without its comments.
pub fn committed(file: &str) -> Vec<String> {
    let path = vectors().join(file);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}
