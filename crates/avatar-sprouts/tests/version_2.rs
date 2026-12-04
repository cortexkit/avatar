//! Version 2 against version 1, over the twelve reference genomes and the
//! genome derived from each.
//!
//! The reference genomes are the version 1 rows of `vectors/wild/corpus.tsv`.
//! Each one's derived genome, `<id>-flip`, differs from it only in bit 0 of
//! byte 16,002, the bit that picks the colours version 2 draws in. Every
//! genome is read from its committed `.hex` file in `vectors/wild/`.

use std::fs;
use std::path::{Path, PathBuf};

use avatar_sprouts::{decode, render_tree, render_tree_v2, GENOME_LEN};
use avatar_svg::{serialize_tree_json, Mood, Primitive, RenderTree};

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
/// version 2, in every mood but Waiting, whose mouth version 2 changed
/// ([`version_2_waits_with_the_resting_mouth`]). One whose bit is 1 draws
/// another tree, so version 2 reaches its colour choice.
#[test]
fn version_2_is_version_1_when_bit_0_of_byte_16002_is_0() {
    each_genome(|id, genome| {
        let today = genome[SCHEME_BIT_BYTE] & 1 == 0;
        for (mood, name) in MOODS {
            if mood == Mood::Waiting && today {
                continue;
            }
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

/// Whether a primitive is part of the mouth: its line, its inside, its
/// teeth, a snaggle tooth or its tongue.
fn is_mouth(primitive: &Primitive) -> bool {
    ["sp-mouth", "sp-teeth", "sp-tooth", "sp-tongue"]
        .iter()
        .any(|prefix| primitive.label.starts_with(prefix))
}

/// The mouth's primitives in `tree`, without the transform the mood's
/// posture gives each of them.
fn mouth_of(tree: &RenderTree) -> Vec<Primitive> {
    tree.primitives
        .iter()
        .filter(|primitive| is_mouth(primitive))
        .map(|primitive| Primitive {
            transform: None,
            ..primitive.clone()
        })
        .collect()
}

/// Version 2's Waiting draws the mouth the sprout draws in the neutral
/// mood, where version 1's opens it in a small o. Everything else is
/// version 1's Waiting, so in today's colours only the mouth differs.
#[test]
fn version_2_waits_with_the_resting_mouth() {
    each_genome(|id, genome| {
        let waiting = render_tree_v2(genome, Mood::Waiting);
        let neutral = render_tree_v2(genome, Mood::Neutral);
        assert!(!mouth_of(&neutral).is_empty(), "{id}: no mouth");
        assert_eq!(mouth_of(&waiting), mouth_of(&neutral), "{id}");
        if genome[SCHEME_BIT_BYTE] & 1 == 0 {
            let rest = |tree: RenderTree| -> Vec<Primitive> {
                tree.primitives
                    .into_iter()
                    .filter(|primitive| !is_mouth(primitive))
                    .collect()
            };
            assert_eq!(
                rest(waiting),
                rest(render_tree(genome, Mood::Waiting)),
                "{id}"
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
/// and its derived genome decode alike, body colour and recipe included.
#[test]
fn decode_is_the_same_for_a_genome_and_its_derived_genome() {
    let genomes = reference_and_derived_genomes();
    for pair in genomes.chunks(2) {
        let [(id, reference), (_, derived)] = pair else {
            panic!("genomes come in pairs")
        };
        assert_eq!(decode(derived), decode(reference), "{id}");
    }
}
