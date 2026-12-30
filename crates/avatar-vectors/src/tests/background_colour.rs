//! Golden background colours in `vectors/background-colour`.
//!
//! `pairs.json` lists, for each wild reference genome and its derived genome
//! and every type and version that reads them, the colour
//! `avatar::background_colour` returns beside the colour
//! `avatar::identity_colour` returns. Further rows write chosen values into
//! bytes 16,000 and 16,001, the bytes that pick the background, so that
//! every background the rule can pick is listed. Apps check their bindings
//! of both calls against every row. The mint writes the README beside it
//! too, so nothing in the directory is edited by hand, and the tests here
//! check both files byte for byte.

use avatar::{
    background_colour, identity_colour, types, Rgb, ABSTRACT, CLASSIC, DRAWN_HEADS, FOLDED_PAPER,
    KNITTED_TOYS, PIXEL_CRITTERS, SMALL_ROBOTS, SPROUTS, WILD, WILD_PLUS,
};
use serde::Serialize;

use super::wild::{frozen_vectors, picks_tog, read_genome, FLIP_SUFFIX};
use super::*;

const DIRECTORY: &str = "background-colour";
const PAIRS_FILE: &str = "pairs.json";
const README_FILE: &str = "README.md";
const MINT_COMMAND: &str = "UPDATE_BACKGROUND_COLOUR_GOLDEN=1 cargo test -p avatar-vectors tests::background_colour::mint_background_colours -- --exact --nocapture --ignored";

/// The length of the genome every type `avatar::types` lists reads.
pub(super) const GENOME_LEN: usize = 16_384;
/// The genome byte whose value modulo 5 picks the turn of a matching
/// background.
const TURN_BYTE: usize = 16_000;
/// The genome byte whose value modulo 3 picks the background: the identity
/// colour's own hue, the opposite hue, or a matching hue.
const CHOICE_BYTE: usize = 16_001;

/// The values the constructed rows write into bytes 16,000 and 16,001, in
/// that order. Between them they pick each of the three backgrounds and, for
/// the matching background, each of its five turns, and most of the values
/// are 128 or above, so that a binding that read the bytes as signed would
/// pick a different background.
pub(super) const CONSTRUCTED_BYTES: [(u8, u8); 7] = [
    // 255 modulo 3 is 0: the identity colour's own hue.
    (200, 255),
    // 130 modulo 3 is 1: the opposite hue.
    (7, 130),
    // Byte 16,001 modulo 3 is 2, a matching hue, in each of these rows, and
    // byte 16,000 modulo 5 picks the turns 0 to 4 in order.
    (130, 2),
    (251, 128),
    (2, 254),
    (128, 200),
    (254, 131),
];

/// The two groups of types and versions that share an identity colour, and
/// so a background, for every genome. The first draws today's colours. The
/// second draws the colours bit 0 of byte 16,002 picks: today's when it is
/// 0, so the same colour as the first group, and the TOG colours, built from
/// the classic creature's curated palette table, when it is 1. Wild 5 and
/// the newer types at 3 change only how the Blocked mood is drawn, and wild
/// 6 and the newer types at 4 only the creature's shapes, so they belong to
/// the second group.
const TODAY_GENERATION: [(&str, u32); 9] = [
    (WILD, 1),
    (WILD, 2),
    (WILD, 3),
    (WILD_PLUS, 1),
    (SPROUTS, 1),
    (PIXEL_CRITTERS, 1),
    (KNITTED_TOYS, 1),
    (SMALL_ROBOTS, 1),
    (DRAWN_HEADS, 1),
];
const SCHEME_GENERATION: [(&str, u32); 23] = [
    (WILD, 4),
    (WILD, 5),
    (WILD, 6),
    (WILD_PLUS, 2),
    (WILD_PLUS, 3),
    (WILD_PLUS, 4),
    (SPROUTS, 2),
    (SPROUTS, 3),
    (SPROUTS, 4),
    (PIXEL_CRITTERS, 2),
    (PIXEL_CRITTERS, 3),
    (PIXEL_CRITTERS, 4),
    (KNITTED_TOYS, 2),
    (KNITTED_TOYS, 3),
    (KNITTED_TOYS, 4),
    (SMALL_ROBOTS, 2),
    (SMALL_ROBOTS, 3),
    (SMALL_ROBOTS, 4),
    (DRAWN_HEADS, 2),
    (DRAWN_HEADS, 3),
    (DRAWN_HEADS, 4),
    (FOLDED_PAPER, 1),
    (ABSTRACT, 1),
];

const README: &str = "# Background colours

`pairs.json` lists the colour an app draws behind each corpus avatar, as
`avatar::background_colour` returns it, beside the avatar's identity colour,
as `avatar::identity_colour` returns it. The background is a light tint whose
hue follows the identity colour, turned as genome bytes 16,000 and 16,001
pick; `avatar_svg::wild::palette::background` documents the rule. The C
boundary's `avatar_background_colour` and `avatar_identity_colour`, and
AvatarKit's `backgroundColourViaCore` and `identityColourViaCore`, return
the same colours, and an app checks its bindings against every row.

Each row has these keys:

- `genome`: the corpus id of the genome.
- `genome_hex`: the genome's file, relative to `vectors/`.
- `overrides`: bytes to write into the genome before either call, as a list
  of `{\"offset\": <byte index>, \"value\": <byte>}`, or `[]` when the row
  reads the genome as committed.
- `type` and `version`: the type and version the calls read the genome as.
- `identity_rgb`: the identity colour, as 8-bit sRGB channels `[r, g, b]`.
- `background_rgb`: the background colour, as `[r, g, b]`.

The rows are, in this order:

- The 12 wild reference genomes in `vectors/wild/`, each followed by its
  derived genome `<id>-flip`. A derived genome differs from its reference
  genome only in bit 0 of byte 16,002, the bit that picks the colours of
  `creature.wild` at 4 to 6, the six newer types at 2 to 4,
  `creature.folded-paper` and `creature.abstract`. Each genome is listed,
  with no overrides, once for every type and version `avatar::types` lists:
  `creature.wild` at 1 to 6, the six newer types at 1 to 4, and
  `creature.folded-paper` and `creature.abstract` at 1.
- The first reference genome and its derived genome again, at every type and
  version, each with seven pairs of values written into bytes 16,000 and
  16,001. Between them the pairs pick each background: the identity colour's
  own hue (byte 16,001 modulo 3 is 0), the opposite hue (1), and a matching
  hue (2) at each of the five turns byte 16,000 modulo 5 picks. Most of the
  values are 128 or above.

The identity colour, and so the background, of a genome with the same bytes
16,000 and 16,001 is the same for every type and version within one of two
groups: `creature.wild` at 1 to 3 with the six newer types at 1, and
`creature.wild` at 4 to 6 with the six newer types at 2 to 4 and
`creature.folded-paper` and `creature.abstract` at 1. The two groups share the
colour when bit 0 of byte 16,002 is 0, and may differ when it is 1.

Classic has no background, so no row names `creature.classic`:
`avatar::background_colour` refuses it as an unsupported type.

The mint writes this README and `pairs.json`:

    UPDATE_BACKGROUND_COLOUR_GOLDEN=1 cargo test -p avatar-vectors tests::background_colour::mint_background_colours -- --exact --nocapture --ignored

The other tests in `crates/avatar-vectors` check both files byte for byte, so
neither is edited by hand.
";

/// One line of `pairs.json`.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Row {
    genome: String,
    genome_hex: String,
    overrides: Vec<Override>,
    #[serde(rename = "type")]
    avatar_type: String,
    version: u32,
    identity_rgb: [u8; 3],
    background_rgb: [u8; 3],
}

/// A byte written into a row's genome before either call reads it.
#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Override {
    pub(super) offset: usize,
    pub(super) value: u8,
}

/// `pairs.json` as a reader parses it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairsFile {
    pairs: Vec<Row>,
}

impl Row {
    fn new(
        genome: &str,
        bytes: &[u8],
        overrides: Vec<Override>,
        avatar_type: &str,
        version: u32,
    ) -> Self {
        let bytes = with_overrides(bytes, &overrides);
        let label = format!("{genome} as {avatar_type} version {version}");
        let identity = identity_colour(&bytes, avatar_type, version)
            .unwrap_or_else(|error| panic!("{label}: {error}"));
        let background = background_colour(&bytes, avatar_type, version)
            .unwrap_or_else(|error| panic!("{label}: {error}"));
        Self {
            genome: genome.to_owned(),
            genome_hex: format!("wild/{genome}.hex"),
            overrides,
            avatar_type: avatar_type.to_owned(),
            version,
            identity_rgb: channels(identity),
            background_rgb: channels(background),
        }
    }

    fn label(&self) -> String {
        let overrides: Vec<String> = self
            .overrides
            .iter()
            .map(|byte| format!("byte {} = {}", byte.offset, byte.value))
            .collect();
        format!(
            "{} as {} version {} with [{}]",
            self.genome,
            self.avatar_type,
            self.version,
            overrides.join(", ")
        )
    }
}

pub(super) fn channels(colour: Rgb) -> [u8; 3] {
    [colour.r, colour.g, colour.b]
}

/// A copy of `genome` with each override written into it.
pub(super) fn with_overrides(genome: &[u8], overrides: &[Override]) -> Vec<u8> {
    let mut genome = genome.to_vec();
    for byte in overrides {
        genome[byte.offset] = byte.value;
    }
    genome
}

/// The wild reference genomes, the version 1 rows of `corpus.tsv` in their
/// order, each followed by its derived genome.
pub(super) fn genomes() -> Vec<String> {
    frozen_vectors()
        .into_iter()
        .filter(|row| row.version == 1)
        .flat_map(|row| {
            let derived = format!("{}{FLIP_SUFFIX}", row.project_id);
            [row.project_id, derived]
        })
        .collect()
}

/// Every type and version `avatar::types` lists, in its order. Each reads a
/// 16,384-byte genome.
pub(super) fn catalogue_rows() -> Vec<(&'static str, u32)> {
    types()
        .iter()
        .flat_map(|info| info.versions.iter().map(|&version| (info.wire, version)))
        .collect()
}

/// The overrides of a constructed row.
pub(super) fn constructed_overrides(turn: u8, choice: u8) -> Vec<Override> {
    vec![
        Override {
            offset: TURN_BYTE,
            value: turn,
        },
        Override {
            offset: CHOICE_BYTE,
            value: choice,
        },
    ]
}

/// Every row: each genome of [`genomes`] with no overrides at every
/// catalogue type and version; then the first reference genome and its
/// derived genome with each pair of [`CONSTRUCTED_BYTES`], at every
/// catalogue type and version.
fn pairs() -> Vec<Row> {
    let rows = catalogue_rows();
    let genomes = genomes();
    let mut pairs = Vec::new();
    for genome in &genomes {
        let bytes = read_genome(genome);
        for &(avatar_type, version) in &rows {
            pairs.push(Row::new(genome, &bytes, Vec::new(), avatar_type, version));
        }
    }
    for genome in &genomes[..2] {
        let bytes = read_genome(genome);
        for (turn, choice) in CONSTRUCTED_BYTES {
            for &(avatar_type, version) in &rows {
                pairs.push(Row::new(
                    genome,
                    &bytes,
                    constructed_overrides(turn, choice),
                    avatar_type,
                    version,
                ));
            }
        }
    }
    pairs
}

/// `pairs.json`: one row to a line, so a changed colour is a one-line diff.
fn pairs_bytes() -> Vec<u8> {
    let lines: Vec<String> = pairs()
        .iter()
        .map(|row| {
            format!(
                "    {}",
                serde_json::to_string(row).expect("serialize a row")
            )
        })
        .collect();
    format!("{{\n  \"pairs\": [\n{}\n  ]\n}}\n", lines.join(",\n")).into_bytes()
}

fn directory() -> PathBuf {
    corpus_root().join(DIRECTORY)
}

/// Checks a committed file against what the mint writes.
fn assert_minted(name: &str, expected: &[u8]) {
    let path = directory().join(name);
    let actual = fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    if actual == expected {
        return;
    }
    let offset = expected
        .iter()
        .zip(&actual)
        .position(|(expected, actual)| expected != actual)
        .unwrap_or(expected.len().min(actual.len()));
    panic!(
        "vectors/{DIRECTORY}/{name} differs from what the mint writes, first at byte {offset}. Apps draw an existing avatar on its background colour, so changing one changes how that avatar looks: see docs/design/012-version-and-type-procedure.md. If the change is intended, re-mint with {MINT_COMMAND}."
    );
}

/// The genome a committed file holds, read as a binding reads it: from the
/// row's `genome_hex` path.
pub(super) fn read_genome_hex(relative_path: &str) -> Vec<u8> {
    let path = corpus_root().join(relative_path);
    let hex = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let (pairs, rest) = hex.trim().as_bytes().as_chunks::<2>();
    assert!(
        rest.is_empty(),
        "{relative_path} has an odd number of digits"
    );
    pairs
        .iter()
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("ASCII hex"), 16)
                .unwrap_or_else(|error| panic!("{relative_path}: {error}"))
        })
        .collect()
}

/// The background the rule picks from bytes 16,000 and 16,001: 0 for the
/// identity colour's own hue, 1 for the opposite hue, and 2 for a matching
/// hue together with the index of its turn.
fn background_choice(turn: u8, choice: u8) -> (u8, Option<u8>) {
    match choice % 3 {
        2 => (2, Some(turn % 5)),
        other => (other, None),
    }
}

#[test]
#[ignore = "set UPDATE_BACKGROUND_COLOUR_GOLDEN to mint the background colours"]
fn mint_background_colours() {
    assert!(
        std::env::var_os("UPDATE_BACKGROUND_COLOUR_GOLDEN").is_some(),
        "set UPDATE_BACKGROUND_COLOUR_GOLDEN=1 to rewrite vectors/{DIRECTORY}"
    );
    let root = directory();
    // Start empty, so a file the mint no longer writes does not linger.
    if root.exists() {
        fs::remove_dir_all(&root).expect("clear the background colour goldens");
    }
    fs::create_dir_all(&root).expect("create the background colour directory");
    write_corpus_file(&root.join(PAIRS_FILE), &pairs_bytes());
    write_corpus_file(&root.join(README_FILE), README.as_bytes());
}

#[test]
fn background_colour_goldens_are_current() {
    assert_file_names(
        DIRECTORY,
        &BTreeSet::from([PAIRS_FILE.to_owned(), README_FILE.to_owned()]),
    );
    assert_minted(README_FILE, README.as_bytes());
    assert_minted(PAIRS_FILE, &pairs_bytes());
}

/// Reads the committed `pairs.json` as an app's binding check does: each
/// row's genome from its `genome_hex` file, with the row's overrides written
/// in, through both calls.
#[test]
fn every_committed_row_matches_both_calls_with_its_overrides_applied() {
    let path = directory().join(PAIRS_FILE);
    let file: PairsFile = serde_json::from_slice(
        &fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display())),
    )
    .unwrap_or_else(|error| panic!("parse {}: {error}", path.display()));
    assert!(!file.pairs.is_empty());
    let mut overridden = 0;
    for row in &file.pairs {
        let label = row.label();
        let committed = read_genome_hex(&row.genome_hex);
        assert_eq!(committed.len(), GENOME_LEN, "{label}");
        let genome = with_overrides(&committed, &row.overrides);
        if genome != committed {
            overridden += 1;
        }
        let identity = identity_colour(&genome, &row.avatar_type, row.version)
            .unwrap_or_else(|error| panic!("{label}: {error}"));
        let background = background_colour(&genome, &row.avatar_type, row.version)
            .unwrap_or_else(|error| panic!("{label}: {error}"));
        assert_eq!(channels(identity), row.identity_rgb, "{label}: identity");
        assert_eq!(
            channels(background),
            row.background_rgb,
            "{label}: background"
        );
    }
    // Overrides that never changed a byte could not tell a binding that
    // applied them from one that skipped them.
    assert!(overridden > 0);
}

#[test]
fn background_colour_rows_cover_every_type_and_version_and_every_background() {
    let catalogue = catalogue_rows();
    let genomes = genomes();
    let pairs = pairs();

    assert_eq!(genomes.len(), 24);
    for pair in genomes.chunks(2) {
        assert_eq!(pair[1], format!("{}{FLIP_SUFFIX}", pair[0]));
    }
    // Every listed type reads the wild genome, and classic, the one type
    // with another genome, has no background.
    assert_eq!(catalogue.len(), 32);
    assert!(catalogue
        .iter()
        .all(|&(avatar_type, _)| avatar_type != CLASSIC));
    assert!(pairs.iter().all(|row| row.avatar_type != CLASSIC));

    let (plain, constructed) = pairs.split_at(genomes.len() * catalogue.len());
    let expected_plain: Vec<(String, String, u32)> = genomes
        .iter()
        .flat_map(|genome| {
            catalogue
                .iter()
                .map(|&(avatar_type, version)| (genome.clone(), avatar_type.to_owned(), version))
        })
        .collect();
    let actual_plain: Vec<(String, String, u32)> = plain
        .iter()
        .map(|row| {
            assert!(row.overrides.is_empty(), "{}", row.label());
            (row.genome.clone(), row.avatar_type.clone(), row.version)
        })
        .collect();
    assert_eq!(actual_plain, expected_plain);

    assert_eq!(
        constructed.len(),
        2 * CONSTRUCTED_BYTES.len() * catalogue.len()
    );
    let mut choices = BTreeSet::new();
    let mut turns = BTreeSet::new();
    let mut high = BTreeSet::new();
    for row in constructed {
        let [turn, choice] = row.overrides[..] else {
            panic!("{} does not override two bytes", row.label())
        };
        assert_eq!(
            (turn.offset, choice.offset),
            (TURN_BYTE, CHOICE_BYTE),
            "{}",
            row.label()
        );
        let (picked, picked_turn) = background_choice(turn.value, choice.value);
        choices.insert(picked);
        turns.extend(picked_turn);
        for byte in [turn, choice] {
            if byte.value >= 128 {
                high.insert(byte.offset);
            }
        }
    }
    assert_eq!(choices, BTreeSet::from([0, 1, 2]), "every background");
    assert_eq!(
        turns,
        BTreeSet::from([0, 1, 2, 3, 4]),
        "every matching turn"
    );
    assert_eq!(
        high,
        BTreeSet::from([TURN_BYTE, CHOICE_BYTE]),
        "values of 128 and above in both bytes"
    );

    // Rows that all held one background could not tell a binding that
    // ignored the genome from one that read it.
    let backgrounds: BTreeSet<[u8; 3]> = pairs.iter().map(|row| row.background_rgb).collect();
    assert!(backgrounds.len() > 1);
    for row in &pairs {
        assert!(
            corpus_root().join(&row.genome_hex).is_file(),
            "vectors/{} is not committed",
            row.genome_hex
        );
    }
}

/// For every reference and derived genome, wild at 1 to 3 and the six newer
/// types at 1 share one identity colour, and so one background; wild 4 to 6,
/// the six newer types at 2 to 4, folded paper and abstract share another. The
/// two are the same colour when bit 0 of byte 16,002 is 0, and differ for at
/// least one genome where it is 1.
#[test]
fn identity_colour_is_shared_within_each_scheme_generation() {
    let generations: BTreeSet<(&str, u32)> = TODAY_GENERATION
        .into_iter()
        .chain(SCHEME_GENERATION)
        .collect();
    assert_eq!(
        generations,
        catalogue_rows().into_iter().collect::<BTreeSet<_>>(),
        "every type and version belongs to one generation"
    );

    // The one identity colour and background a genome has under every row
    // of a generation.
    let shared = |genome: &str, bytes: &[u8], rows: &[(&str, u32)]| -> ([u8; 3], [u8; 3]) {
        let colours: BTreeSet<([u8; 3], [u8; 3])> = rows
            .iter()
            .map(|&(avatar_type, version)| {
                let label = format!("{genome} as {avatar_type} version {version}");
                let identity = identity_colour(bytes, avatar_type, version)
                    .unwrap_or_else(|error| panic!("{label}: {error}"));
                let background = background_colour(bytes, avatar_type, version)
                    .unwrap_or_else(|error| panic!("{label}: {error}"));
                (channels(identity), channels(background))
            })
            .collect();
        assert_eq!(colours.len(), 1, "{genome}: {colours:?}");
        *colours.first().expect("one colour")
    };

    let mut tog_differs = 0;
    for genome in genomes() {
        let bytes = read_genome(&genome);
        let today = shared(&genome, &bytes, &TODAY_GENERATION);
        let scheme = shared(&genome, &bytes, &SCHEME_GENERATION);
        if picks_tog(&bytes) {
            if today.0 != scheme.0 {
                tog_differs += 1;
            }
        } else {
            assert_eq!(today, scheme, "{genome} picks today's colours");
        }
    }
    assert!(
        tog_differs > 0,
        "no genome that picks the TOG colours changes its identity colour"
    );
}
