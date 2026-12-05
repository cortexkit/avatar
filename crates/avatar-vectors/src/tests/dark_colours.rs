//! Golden dark colours in `vectors/dark-colours`.
//!
//! `pairs.json` lists, for the rows `vectors/background-colour` lists, the
//! light identity and background colours beside the colours
//! `avatar::identity_colour_dark` and `avatar::background_colour_dark`
//! return, then each classic corpus genome's light and dark identity
//! colours. Apps check their bindings of the four calls against every row.
//! The mint writes the README beside it too, so nothing in the directory is
//! edited by hand, and the tests here check both files byte for byte.

use avatar::{
    background_colour, background_colour_dark, identity_colour, identity_colour_dark,
    DispatchError, Rgb, CLASSIC,
};
use serde::Serialize;

use super::background_colour::{
    catalogue_rows, channels, constructed_overrides, genomes, read_genome_hex, with_overrides,
    Override, CONSTRUCTED_BYTES, GENOME_LEN,
};
use super::wild::read_genome;
use super::*;

const DIRECTORY: &str = "dark-colours";
const PAIRS_FILE: &str = "pairs.json";
const README_FILE: &str = "README.md";
const MINT_COMMAND: &str = "UPDATE_DARK_COLOURS_GOLDEN=1 cargo test -p avatar-vectors tests::dark_colours::mint_dark_colours -- --exact --nocapture --ignored";
/// Version 2 is the only classic version.
const CLASSIC_VERSION: u32 = 2;

const README: &str = "# Dark colours

`pairs.json` lists the identity and background colours an app uses on a dark
page, as `avatar::identity_colour_dark` and `avatar::background_colour_dark`
return them, beside the light colours, as `avatar::identity_colour` and
`avatar::background_colour` return them. The C boundary's
`avatar_identity_colour_dark` and `avatar_background_colour_dark`, and
AvatarKit's `identityColourViaCore` and `backgroundColourViaCore` with
`appearance: .dark`, return the same colours, and an app checks its bindings
against every row.

The dark colours are made from the light ones in OKLCH (OKLab lightness,
chroma and hue). The dark identity colour keeps the identity colour's hue,
holds its lightness to 0.72 to 0.82 and its chroma to at most 0.13. The dark
background is the light background's hue at lightness 0.27 and chroma 0.045,
except for a dark creature, whose identity colour's lightness is below 0.56:
its dark background is its own hue at its lightness plus 0.28, up to 0.66,
and its chroma up to 0.06. `avatar_svg::wild::palette::dark_identity` and
`avatar_svg::wild::palette::dark_background` document the rules.

Each row has these keys:

- `genome`: the corpus id of the genome.
- `genome_hex`: the genome's file, relative to `vectors/`.
- `overrides`: bytes to write into the genome before any call, as a list of
  `{\"offset\": <byte index>, \"value\": <byte>}`, or `[]` when the row reads
  the genome as committed.
- `type` and `version`: the type and version the calls read the genome as.
- `identity_rgb` and `identity_dark_rgb`: the identity colour and its dark
  version, as 8-bit sRGB channels `[r, g, b]`.
- `background_rgb` and `background_dark_rgb`: the background colour and its
  dark version, as `[r, g, b]`. Classic rows have neither key.

The rows are, in this order:

- The rows of `vectors/background-colour/pairs.json`, in its order and with
  the same keys and values, each with its two dark colours added: the 12
  wild reference genomes in `vectors/wild/`, each followed by its derived
  genome `<id>-flip`, at every type and version `avatar::types` lists, then
  the first reference genome and its derived genome again with seven pairs
  of values written into bytes 16,000 and 16,001, which pick the background.
- The classic corpus genomes in `vectors/dna/`, at `creature.classic` 2,
  with their identity colours only: classic has no background, light or
  dark, and `avatar::background_colour_dark` refuses it as an unsupported
  type.

The mint writes this README and `pairs.json`:

    UPDATE_DARK_COLOURS_GOLDEN=1 cargo test -p avatar-vectors tests::dark_colours::mint_dark_colours -- --exact --nocapture --ignored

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
    identity_dark_rgb: [u8; 3],
    /// `None` for classic, which has no background.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    background_rgb: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    background_dark_rgb: Option<[u8; 3]>,
}

/// `pairs.json` as a reader parses it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairsFile {
    pairs: Vec<Row>,
}

impl Row {
    /// The row for `genome`, whose file is `genome_hex` and whose bytes are
    /// `bytes`, with `overrides` written in, read as `avatar_type` at
    /// `version`. Classic rows have no backgrounds.
    fn new(
        genome: &str,
        genome_hex: String,
        bytes: &[u8],
        overrides: Vec<Override>,
        avatar_type: &str,
        version: u32,
    ) -> Self {
        let bytes = with_overrides(bytes, &overrides);
        let label = format!("{genome} as {avatar_type} version {version}");
        let call = |colour: fn(&[u8], &str, u32) -> Result<Rgb, DispatchError>| {
            colour(&bytes, avatar_type, version)
                .map(channels)
                .unwrap_or_else(|error| panic!("{label}: {error}"))
        };
        let has_background = avatar_type != CLASSIC;
        Self {
            genome: genome.to_owned(),
            genome_hex,
            overrides,
            avatar_type: avatar_type.to_owned(),
            version,
            identity_rgb: call(identity_colour),
            identity_dark_rgb: call(identity_colour_dark),
            background_rgb: has_background.then(|| call(background_colour)),
            background_dark_rgb: has_background.then(|| call(background_colour_dark)),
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

/// Every row: the rows of `vectors/background-colour` in their order (each
/// genome of [`genomes`] with no overrides at every catalogue type and
/// version, then the first reference genome and its derived genome with
/// each pair of [`CONSTRUCTED_BYTES`] at every catalogue type and version),
/// then the classic genomes in manifest order.
fn pairs() -> Vec<Row> {
    let rows = catalogue_rows();
    let genomes = genomes();
    let wild_row = |genome: &str,
                    bytes: &[u8],
                    overrides: Vec<Override>,
                    (avatar_type, version): (&str, u32)| {
        let genome_hex = format!("wild/{genome}.hex");
        Row::new(genome, genome_hex, bytes, overrides, avatar_type, version)
    };
    let mut pairs = Vec::new();
    for genome in &genomes {
        let bytes = read_genome(genome);
        for &row in &rows {
            pairs.push(wild_row(genome, &bytes, Vec::new(), row));
        }
    }
    for genome in &genomes[..2] {
        let bytes = read_genome(genome);
        for (turn, choice) in CONSTRUCTED_BYTES {
            for &row in &rows {
                pairs.push(wild_row(
                    genome,
                    &bytes,
                    constructed_overrides(turn, choice),
                    row,
                ));
            }
        }
    }
    for vector in vector_specs() {
        pairs.push(Row::new(
            vector.name,
            format!("dna/{}.hex", vector.name),
            vector.genome.as_bytes(),
            Vec::new(),
            CLASSIC,
            CLASSIC_VERSION,
        ));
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
        "vectors/{DIRECTORY}/{name} differs from what the mint writes, first at byte {offset}. Apps draw an existing avatar on a dark page in these colours, so changing one changes how that avatar looks: see docs/design/012-version-and-type-procedure.md. If the change is intended, re-mint with {MINT_COMMAND}."
    );
}

/// The committed `pairs.json`, as a reader parses it.
fn committed_rows() -> Vec<Row> {
    let path = directory().join(PAIRS_FILE);
    let file: PairsFile = serde_json::from_slice(
        &fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display())),
    )
    .unwrap_or_else(|error| panic!("parse {}: {error}", path.display()));
    file.pairs
}

#[test]
#[ignore = "set UPDATE_DARK_COLOURS_GOLDEN to mint the dark colours"]
fn mint_dark_colours() {
    assert!(
        std::env::var_os("UPDATE_DARK_COLOURS_GOLDEN").is_some(),
        "set UPDATE_DARK_COLOURS_GOLDEN=1 to rewrite vectors/{DIRECTORY}"
    );
    let root = directory();
    // Start empty, so a file the mint no longer writes does not linger.
    if root.exists() {
        fs::remove_dir_all(&root).expect("clear the dark colour goldens");
    }
    fs::create_dir_all(&root).expect("create the dark colour directory");
    write_corpus_file(&root.join(PAIRS_FILE), &pairs_bytes());
    write_corpus_file(&root.join(README_FILE), README.as_bytes());
}

#[test]
fn dark_colour_goldens_are_current() {
    assert_file_names(
        DIRECTORY,
        &BTreeSet::from([PAIRS_FILE.to_owned(), README_FILE.to_owned()]),
    );
    assert_minted(README_FILE, README.as_bytes());
    assert_minted(PAIRS_FILE, &pairs_bytes());
}

/// Reads the committed `pairs.json` as an app's binding check does: each
/// row's genome from its `genome_hex` file, with the row's overrides written
/// in, through all four calls. Classic rows are refused a dark background.
#[test]
fn every_committed_row_matches_the_four_calls_with_its_overrides_applied() {
    let rows = committed_rows();
    assert!(!rows.is_empty());
    let mut overridden = 0;
    for row in &rows {
        let label = row.label();
        let committed = read_genome_hex(&row.genome_hex);
        let genome = with_overrides(&committed, &row.overrides);
        overridden += usize::from(genome != committed);
        let (avatar_type, version) = (row.avatar_type.as_str(), row.version);
        let call = |colour: fn(&[u8], &str, u32) -> Result<Rgb, DispatchError>| {
            colour(&genome, avatar_type, version).map(channels)
        };
        assert_eq!(call(identity_colour), Ok(row.identity_rgb), "{label}");
        assert_eq!(
            call(identity_colour_dark),
            Ok(row.identity_dark_rgb),
            "{label}"
        );
        if avatar_type == CLASSIC {
            assert!(row.background_rgb.is_none() && row.background_dark_rgb.is_none());
            assert_eq!(
                call(background_colour_dark),
                Err(DispatchError::UnsupportedType {
                    requested: CLASSIC.to_owned()
                }),
                "{label}"
            );
        } else {
            assert_eq!(committed.len(), GENOME_LEN, "{label}");
            assert_eq!(call(background_colour).ok(), row.background_rgb, "{label}");
            assert_eq!(
                call(background_colour_dark).ok(),
                row.background_dark_rgb,
                "{label}"
            );
            assert!(row.background_rgb.is_some() && row.background_dark_rgb.is_some());
        }
    }
    // Overrides that never changed a byte could not tell a binding that
    // applied them from one that skipped them.
    assert!(overridden > 0);
}

/// The wild rows are `vectors/background-colour/pairs.json`'s, in its order
/// and with its values, each with its two dark colours added. The classic
/// rows follow, one for each classic corpus genome. Both kinds of dark
/// background are reached.
#[test]
fn dark_colour_rows_extend_the_background_colour_rows_and_list_classic() {
    let rows = pairs();
    let classic = vector_specs().len();
    let wild = rows.len() - classic;
    assert_eq!(wild, 24 * 16 + 2 * CONSTRUCTED_BYTES.len() * 16);

    let path = corpus_root().join("background-colour").join(PAIRS_FILE);
    let light: serde_json::Value = serde_json::from_slice(
        &fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display())),
    )
    .unwrap_or_else(|error| panic!("parse {}: {error}", path.display()));
    let light = light["pairs"].as_array().expect("the background pairs");
    assert_eq!(light.len(), wild);
    for (row, light) in rows.iter().zip(light) {
        let mut row_value = serde_json::to_value(row).expect("serialize a row");
        let dark_keys = row_value.as_object_mut().expect("a row is an object");
        assert!(dark_keys.remove("identity_dark_rgb").is_some());
        assert!(dark_keys.remove("background_dark_rgb").is_some());
        assert_eq!(&row_value, light, "{}", row.label());
    }

    for row in &rows[wild..] {
        assert_eq!(
            (row.avatar_type.as_str(), row.version),
            (CLASSIC, CLASSIC_VERSION),
            "{}",
            row.label()
        );
        assert!(row.overrides.is_empty() && row.background_rgb.is_none());
    }

    // A dark creature's dark background is its own hue whatever byte
    // 16,001 picks, and every other creature's follows the byte. Rows that
    // never reached one branch could not show that a binding took it.
    let (mut lifted, mut deep) = (0, 0);
    for row in rows[..wild].iter().filter(|row| row.overrides.is_empty()) {
        let mut genome = read_genome_hex(&row.genome_hex);
        let mut dark_background = |choice: u8| {
            genome[16_001] = choice;
            background_colour_dark(&genome, &row.avatar_type, row.version)
                .unwrap_or_else(|error| panic!("{}: {error}", row.label()))
        };
        if dark_background(0) == dark_background(1) {
            lifted += 1;
        } else {
            deep += 1;
        }
    }
    assert!(lifted > 0, "no reference genome is a dark creature");
    assert!(deep > 0, "every reference genome is a dark creature");
    let identities: BTreeSet<[u8; 3]> = rows.iter().map(|row| row.identity_dark_rgb).collect();
    assert!(identities.len() > 1);
}
