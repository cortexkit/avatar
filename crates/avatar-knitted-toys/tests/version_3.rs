//! Version 3 against version 2, over the twelve reference genomes and the
//! genome derived from each.
//!
//! The reference genomes are the version 1 rows of `vectors/wild/corpus.tsv`.
//! Each one's derived genome, `<id>-flip`, differs from it only in bit 0 of
//! byte 16,002, so the pairs cover both colour schemes. Every genome is read
//! from its committed `.hex` file in `vectors/wild/`.

use std::fs;
use std::path::{Path, PathBuf};

use avatar_knitted_toys::{render_tree_v2, render_tree_v3};
use avatar_svg::wild::GENOME_LEN;
use avatar_svg::{serialize_tree_json, Mood};

const MOODS: [(Mood, &str); 7] = [
    (Mood::Neutral, "neutral"),
    (Mood::Working, "working"),
    (Mood::Happy, "happy"),
    (Mood::Waiting, "waiting"),
    (Mood::Blocked, "blocked"),
    (Mood::Sad, "sad"),
    (Mood::Sleepy, "sleepy"),
];

fn wild_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/wild")
}

/// The genome committed as `vectors/wild/<id>.hex`.
fn read_genome(id: &str) -> Box<[u8; GENOME_LEN]> {
    let path = wild_directory().join(format!("{id}.hex"));
    let hex = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let hex = hex.trim();
    assert_eq!(hex.len(), 2 * GENOME_LEN, "{id} genome length");
    let mut genome = Box::new([0_u8; GENOME_LEN]);
    for (i, byte) in genome.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)
            .unwrap_or_else(|e| panic!("{id} genome hex: {e}"));
    }
    genome
}

/// Each reference genome followed by its derived genome, by project id.
fn reference_and_derived_genomes() -> Vec<(String, Box<[u8; GENOME_LEN]>)> {
    let path = wild_directory().join("corpus.tsv");
    let corpus =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut genomes = Vec::new();
    for line in corpus.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let [id, _moods, version] = fields[..] else {
            panic!("corpus row is not project_id, moods and version: {line:?}")
        };
        if version != "1" {
            continue;
        }
        genomes.push((id.to_owned(), read_genome(id)));
        let derived_id = format!("{id}-flip");
        let derived = read_genome(&derived_id);
        genomes.push((derived_id, derived));
    }
    assert_eq!(
        genomes.len(),
        24,
        "twelve reference and twelve derived genomes"
    );
    genomes
}

/// Runs `check` on each reference and derived genome, each on a thread of
/// its own, and panics if any check panicked.
fn each_genome(check: impl Fn(&str, &[u8; GENOME_LEN]) + Sync) {
    let genomes = reference_and_derived_genomes();
    let check = &check;
    std::thread::scope(|scope| {
        for (id, genome) in &genomes {
            scope.spawn(move || check(id, genome));
        }
    });
}

/// The detail sizes the trees are compared at: full detail, and the sizes
/// below which a drawing leaves out detail.
const DETAILS: [Option<u32>; 4] = [None, Some(96), Some(48), Some(24)];

/// Version 3 changes only the Blocked mood: in the six others its tree is
/// version 2's byte for byte at every size, and its Blocked tree is another.
#[test]
fn version_3_is_version_2_in_every_mood_but_blocked() {
    each_genome(|id, genome| {
        for detail_px in DETAILS {
            for (mood, name) in MOODS {
                let v2 = serialize_tree_json(&render_tree_v2(genome, mood, detail_px));
                let v3 = serialize_tree_json(&render_tree_v3(genome, mood, detail_px));
                assert_eq!(
                    v3 == v2,
                    mood != Mood::Blocked,
                    "{id} {name} at {detail_px:?} px"
                );
            }
        }
    });
}
