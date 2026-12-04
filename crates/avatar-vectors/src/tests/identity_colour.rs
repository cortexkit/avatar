//! Golden identity colours in `vectors/identity-colour`.
//!
//! `pairs.json` lists, for every corpus genome and every type and version
//! that reads it, the colour `avatar::identity_colour` returns. Apps check
//! their binding of the call against it. The mint writes the README beside
//! it too, so nothing in the directory is edited by hand, and the tests here
//! check both files byte for byte.

use avatar::{
    identity_colour, CLASSIC, DRAWN_HEADS, KNITTED_TOYS, PIXEL_CRITTERS, SMALL_ROBOTS, SPROUTS,
    WILD, WILD_PLUS,
};
use serde::Serialize;

use super::wild::{frozen_vectors, read_genome, WildVector};
use super::*;

const DIRECTORY: &str = "identity-colour";
const PAIRS_FILE: &str = "pairs.json";
const README_FILE: &str = "README.md";
const MINT_COMMAND: &str = "UPDATE_IDENTITY_COLOUR_GOLDEN=1 cargo test -p avatar-vectors tests::identity_colour::mint_identity_colours -- --exact --nocapture --ignored";

/// Every type and version that reads the 16,384-byte genome wild reads.
const WILD_GENOME_ROWS: [(&str, u32); 9] = [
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
/// Version 2 is the only classic version.
const CLASSIC_VERSION: u32 = 2;

const README: &str = "# Identity colours

`pairs.json` lists the colour that identifies the avatar of each corpus
genome, as `avatar::identity_colour` returns it. The C boundary's
`avatar_identity_colour` and AvatarKit's `identityColourViaCore` return the
same colour, and an app checks its binding against every pair.

Each pair names a genome (`genome`, and `genome_hex`, its file relative to
`vectors/`), a `type` and `version` that read it, and the expected colour as
8-bit sRGB channels, `rgb: {r, g, b}`.

- The 13 wild reference genomes in `vectors/wild/` are listed once for every
  type and version that reads a 16,384-byte genome: `creature.wild` at 1, 2
  and 3, and the six newer types at 1. The nine pairs of a genome carry the
  same colour, the colour wild fills the body with, because the identity
  colour does not depend on which of these types draws the avatar.
- The classic corpus genomes in `vectors/dna/` are listed at
  `creature.classic` 2, with the base colour of the classic body.

The mint writes this README and `pairs.json`:

    UPDATE_IDENTITY_COLOUR_GOLDEN=1 cargo test -p avatar-vectors tests::identity_colour::mint_identity_colours -- --exact --nocapture --ignored

The other tests in `crates/avatar-vectors` check both files byte for byte, so
neither is edited by hand.
";

/// One line of `pairs.json`.
#[derive(Serialize)]
struct Pair {
    genome: String,
    genome_hex: String,
    #[serde(rename = "type")]
    avatar_type: &'static str,
    version: u32,
    rgb: Channels,
}

#[derive(Serialize)]
struct Channels {
    r: u8,
    g: u8,
    b: u8,
}

impl Pair {
    fn new(
        genome: &str,
        genome_hex: String,
        bytes: &[u8],
        avatar_type: &'static str,
        version: u32,
    ) -> Self {
        let colour = identity_colour(bytes, avatar_type, version)
            .unwrap_or_else(|error| panic!("{genome} as {avatar_type} version {version}: {error}"));
        Self {
            genome: genome.to_owned(),
            genome_hex,
            avatar_type,
            version,
            rgb: Channels {
                r: colour.r,
                g: colour.g,
                b: colour.b,
            },
        }
    }
}

/// The wild reference genomes, each once, in the order `corpus.tsv` first
/// names them. The corpus lists a genome once for each wild version its
/// trees are pinned at, but its identity colour is one fact about the genome.
/// Only rows at versions 1 to 3 are read: the version 4 rows add each
/// reference genome's derived genome, which this folder's 13 genomes leave
/// out.
fn wild_genomes() -> Vec<String> {
    let mut seen = BTreeSet::new();
    frozen_vectors()
        .into_iter()
        .filter(WildVector::before_version_4)
        .map(|vector| vector.project_id)
        .filter(|project_id| seen.insert(project_id.clone()))
        .collect()
}

/// Every pair: each wild reference genome once, in the order `corpus.tsv`
/// first names it, under every row of [`WILD_GENOME_ROWS`]; then the classic
/// genomes in manifest order.
fn pairs() -> Vec<Pair> {
    let mut pairs = Vec::new();
    for project_id in wild_genomes() {
        let bytes = read_genome(&project_id);
        for (avatar_type, version) in WILD_GENOME_ROWS {
            pairs.push(Pair::new(
                &project_id,
                format!("wild/{project_id}.hex"),
                &bytes,
                avatar_type,
                version,
            ));
        }
    }
    for vector in vector_specs() {
        pairs.push(Pair::new(
            vector.name,
            format!("dna/{}.hex", vector.name),
            vector.genome.as_bytes(),
            CLASSIC,
            CLASSIC_VERSION,
        ));
    }
    pairs
}

/// `pairs.json`: one pair to a line, so a changed colour is a one-line diff.
fn pairs_bytes() -> Vec<u8> {
    let lines: Vec<String> = pairs()
        .iter()
        .map(|pair| {
            format!(
                "    {}",
                serde_json::to_string(pair).expect("serialize a pair")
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
        "vectors/{DIRECTORY}/{name} differs from what the mint writes, first at byte {offset}. Apps tint an existing avatar with its identity colour, so changing one changes how that avatar looks: see docs/design/012-version-and-type-procedure.md. If the change is intended, re-mint with {MINT_COMMAND}."
    );
}

#[test]
#[ignore = "set UPDATE_IDENTITY_COLOUR_GOLDEN to mint the identity colours"]
fn mint_identity_colours() {
    assert!(
        std::env::var_os("UPDATE_IDENTITY_COLOUR_GOLDEN").is_some(),
        "set UPDATE_IDENTITY_COLOUR_GOLDEN=1 to rewrite vectors/{DIRECTORY}"
    );
    let root = directory();
    // Start empty, so a file the mint no longer writes does not linger.
    if root.exists() {
        fs::remove_dir_all(&root).expect("clear the identity colour goldens");
    }
    fs::create_dir_all(&root).expect("create the identity colour directory");
    write_corpus_file(&root.join(PAIRS_FILE), &pairs_bytes());
    write_corpus_file(&root.join(README_FILE), README.as_bytes());
}

#[test]
fn identity_colour_goldens_are_current() {
    assert_file_names(
        DIRECTORY,
        &BTreeSet::from([PAIRS_FILE.to_owned(), README_FILE.to_owned()]),
    );
    assert_minted(README_FILE, README.as_bytes());
    assert_minted(PAIRS_FILE, &pairs_bytes());
}

#[test]
fn identity_colour_pairs_cover_the_corpus_and_share_a_colour_per_wild_genome() {
    let pairs = pairs();
    let wild_genomes = wild_genomes().len();
    let classic_genomes = vector_specs().len();
    assert_eq!(wild_genomes, 13);
    assert_eq!(
        pairs.len(),
        wild_genomes * WILD_GENOME_ROWS.len() + classic_genomes
    );
    let mut colours = BTreeSet::new();
    for genome in pairs[..wild_genomes * WILD_GENOME_ROWS.len()].chunks(WILD_GENOME_ROWS.len()) {
        let first = &genome[0].rgb;
        for pair in genome {
            assert_eq!(pair.genome, genome[0].genome);
            assert_eq!(
                (pair.rgb.r, pair.rgb.g, pair.rgb.b),
                (first.r, first.g, first.b),
                "{} as {} version {}",
                pair.genome,
                pair.avatar_type,
                pair.version
            );
        }
        colours.insert((first.r, first.g, first.b));
    }
    // Pairs that all held one colour could not tell a binding that ignored
    // the genome from one that read it.
    assert!(colours.len() > 1);
    for pair in &pairs {
        assert!(
            corpus_root().join(&pair.genome_hex).is_file(),
            "vectors/{} is not committed",
            pair.genome_hex
        );
    }
}
