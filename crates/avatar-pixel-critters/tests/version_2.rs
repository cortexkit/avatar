//! Version 2 against version 1, over the twelve reference genomes and the
//! genome derived from each.
//!
//! The reference genomes are the version 1 rows of `vectors/wild/corpus.tsv`.
//! Each one's derived genome, `<id>-flip`, differs from it only in bit 0 of
//! byte 16,002, the bit that picks the colours version 2 draws in. Every
//! genome is read from its committed `.hex` file in `vectors/wild/`.

use std::fs;
use std::path::{Path, PathBuf};

use avatar_pixel_critters::{decode, render_tree, render_tree_v2, GENOME_LEN};
use avatar_svg::{serialize_tree_json, Mood};

/// The byte whose bit 0 picks the colours version 2 draws in.
const SCHEME_BIT_BYTE: usize = 16_002;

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
        let reference = read_genome(id);
        let derived_id = format!("{id}-flip");
        let derived = read_genome(&derived_id);
        let differing: Vec<usize> = (0..GENOME_LEN)
            .filter(|&i| reference[i] != derived[i])
            .collect();
        assert_eq!(differing, [SCHEME_BIT_BYTE], "{derived_id}");
        assert_eq!(
            reference[SCHEME_BIT_BYTE] ^ derived[SCHEME_BIT_BYTE],
            1,
            "{derived_id}"
        );
        genomes.push((id.to_owned(), reference));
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

/// A genome whose bit 0 of byte 16,002 is 0 draws the version 1 tree at
/// version 2, in every mood. One whose bit is 1 draws another tree, so
/// version 2 reaches its colour choice.
#[test]
fn version_2_is_version_1_when_bit_0_of_byte_16002_is_0() {
    each_genome(|id, genome| {
        let today = genome[SCHEME_BIT_BYTE] & 1 == 0;
        for (mood, name) in MOODS {
            let v1 = serialize_tree_json(&render_tree(genome, mood));
            let v2 = serialize_tree_json(&render_tree_v2(genome, mood));
            assert_eq!(
                v1 == v2,
                today,
                "{id} {name}: byte 16,002 is {}",
                genome[SCHEME_BIT_BYTE]
            );
        }
    });
}

/// Only bit 0 of byte 16,002 changes what version 2 draws among bytes
/// 16,000 to 16,002, and none of the three changes version 1.
#[test]
fn version_2_reads_only_bit_0_of_bytes_16000_to_16002() {
    each_genome(|id, genome| {
        let mut changed = Box::new(*genome);
        changed[16_000] ^= 0xff;
        changed[16_001] ^= 0xff;
        changed[SCHEME_BIT_BYTE] ^= 0xfe;
        let mut flipped = changed.clone();
        flipped[SCHEME_BIT_BYTE] ^= 1;
        for (mood, name) in MOODS {
            assert_eq!(
                serialize_tree_json(&render_tree_v2(&changed, mood)),
                serialize_tree_json(&render_tree_v2(genome, mood)),
                "{id} {name}: version 2"
            );
            let v1 = serialize_tree_json(&render_tree(genome, mood));
            for other in [&changed, &flipped] {
                assert_eq!(
                    serialize_tree_json(&render_tree(other, mood)),
                    v1,
                    "{id} {name}: version 1"
                );
            }
        }
    });
}

/// The unversioned `decode` describes the version 1 creature, so a genome
/// and its derived genome decode alike: the same genes, the same palette
/// (recipe, hue, body colour and every colour-table entry) and the same
/// drawn face. `Creature` has no equality of its own, and it also keeps a
/// copy of the genome it was read from, which differs by construction, so
/// the comparison is over everything `decode` reads from the genome.
#[test]
fn decode_is_the_same_for_a_genome_and_its_derived_genome() {
    let genomes = reference_and_derived_genomes();
    for pair in genomes.chunks(2) {
        let [(id, reference), (_, derived)] = pair else {
            panic!("genomes come in pairs")
        };
        let (reference, derived) = (decode(reference), decode(derived));
        assert_eq!(
            format!("{:?}", derived.genes),
            format!("{:?}", reference.genes),
            "{id} genes"
        );
        assert_eq!(
            format!("{:?}", derived.palette),
            format!("{:?}", reference.palette),
            "{id} palette"
        );
        assert_eq!(derived.drawn_face(), reference.drawn_face(), "{id} face");
    }
}
