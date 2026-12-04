//! `background_colour` against `identity_colour`, the drawings and the
//! background rule in `avatar_svg::wild::palette::background`.
//!
//! The genomes are the 13 wild reference genomes committed in
//! `vectors/wild/`, each drawn with bit 0 of byte 16,002 at 0 and at 1, so
//! that the types that let that bit pick their colours are checked in both
//! schemes.

use std::collections::BTreeSet;
use std::path::Path;

use avatar::{
    background_colour, identity_colour, render_image, render_tree_for_bytes, types, DispatchError,
    ImageOptions, Mood, CLASSIC, WILD,
};
use avatar_svg::wild::palette::background;

const WILD_GENOME_BYTES: usize = 16_384;

/// The wild reference genomes, by project id: the genomes the rows of
/// `vectors/wild/corpus.tsv` at versions 1 to 3 draw.
fn wild_genomes() -> Vec<(String, Vec<u8>)> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/wild");
    let corpus = std::fs::read_to_string(directory.join("corpus.tsv"))
        .expect("read vectors/wild/corpus.tsv");
    let ids: BTreeSet<&str> = corpus
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [id, _moods, version] = fields[..] else {
                panic!("corpus row is not project_id, moods and version: {line:?}")
            };
            let version: u32 = version.parse().expect("a corpus row's version");
            (version <= 3).then_some(id)
        })
        .collect();
    let genomes: Vec<(String, Vec<u8>)> = ids
        .into_iter()
        .map(|id| {
            let hex = std::fs::read_to_string(directory.join(format!("{id}.hex")))
                .unwrap_or_else(|error| panic!("read {id}.hex: {error}"));
            let hex = hex.trim().as_bytes();
            let genome: Vec<u8> = hex
                .chunks(2)
                .map(|pair| {
                    u8::from_str_radix(std::str::from_utf8(pair).expect("ASCII hex"), 16)
                        .unwrap_or_else(|error| panic!("{id}: {error}"))
                })
                .collect();
            assert_eq!(genome.len(), WILD_GENOME_BYTES, "{id}");
            (id.to_owned(), genome)
        })
        .collect();
    assert_eq!(
        genomes.len(),
        13,
        "the wild reference corpus has 13 genomes"
    );
    genomes
}

/// The genome with bit 0 of byte 16,002, the bit that picks the colours of
/// wild version 4 and the six newer types at version 2, set to `bit`.
fn with_scheme_bit(genome: &[u8], bit: u8) -> Vec<u8> {
    let mut genome = genome.to_vec();
    genome[16_002] = (genome[16_002] & !1) | bit;
    genome
}

/// Every type and version the catalogue lists.
fn catalogue_rows() -> Vec<(&'static str, u32)> {
    types()
        .iter()
        .flat_map(|info| info.versions.iter().map(|&version| (info.wire, version)))
        .collect()
}

/// Byte 16,000 and 16,001 pairs that between them pick every choice and
/// every turn of the background rule, with byte values of 128 and above.
const BACKGROUND_BYTES: [(u8, u8); 8] = [
    (0, 0),
    (200, 255),
    (7, 130),
    (130, 2),
    (251, 128),
    (2, 254),
    (128, 200),
    (254, 128),
];

/// The call passes the rule the row's own identity colour, byte 16,000 and
/// byte 16,001, in that order, for every type and version a person can pick
/// and in both schemes.
#[test]
fn background_is_the_rule_applied_to_the_identity_colour_and_bytes_16000_and_16001() {
    let rows = catalogue_rows();
    let mut scheme_changes_background = false;
    for (name, genome) in wild_genomes() {
        for bit in [0, 1] {
            let genome = with_scheme_bit(&genome, bit);
            for (b16000, b16001) in BACKGROUND_BYTES {
                let mut genome = genome.clone();
                genome[16_000] = b16000;
                genome[16_001] = b16001;
                for &(avatar_type, version) in &rows {
                    let label = format!(
                        "{name} as {avatar_type} version {version}, scheme bit {bit}, \
                         bytes {b16000} and {b16001}"
                    );
                    let identity = identity_colour(&genome, avatar_type, version)
                        .unwrap_or_else(|error| panic!("{label}: {error}"));
                    assert_eq!(
                        background_colour(&genome, avatar_type, version),
                        Ok(background(identity, b16000, b16001)),
                        "{label}"
                    );
                }
                // Where the TOG body, which a set bit 0 of byte 16,002
                // picks, differs from today's, the background of a version
                // that picks its scheme follows it.
                if bit == 1 {
                    scheme_changes_background |=
                        background_colour(&genome, WILD, 4) != background_colour(&genome, WILD, 3);
                }
            }
        }
    }
    assert!(
        scheme_changes_background,
        "the TOG scheme changes the background of some reference genome"
    );
}

/// Bytes 16,000 and 16,001 pick the background, and nothing else: every
/// type, at every version, draws the same tree and the same pixels, and
/// gives the same identity colour, whatever they hold, in both schemes.
#[test]
fn background_bytes_leave_every_drawing_and_identity_colour_unchanged() {
    let rows = catalogue_rows();
    let options = ImageOptions::default();
    let mut background_changes = false;
    for (name, genome) in wild_genomes() {
        for bit in [0, 1] {
            let genome = with_scheme_bit(&genome, bit);
            let mut byte_16000 = genome.clone();
            byte_16000[16_000] ^= 0xff;
            let mut byte_16001 = genome.clone();
            byte_16001[16_001] ^= 0xff;
            for &(avatar_type, version) in &rows {
                let label = format!("{name} as {avatar_type} version {version}, scheme bit {bit}");
                let tree = render_tree_for_bytes(&genome, avatar_type, version, Mood::Neutral)
                    .unwrap_or_else(|error| panic!("{label}: {error}"));
                let image =
                    render_image(&genome, avatar_type, version, Mood::Neutral, 48, &options)
                        .unwrap_or_else(|error| panic!("{label}: {error}"));
                let identity = identity_colour(&genome, avatar_type, version);
                let background = background_colour(&genome, avatar_type, version);
                for (changed, byte) in [(&byte_16000, 16_000), (&byte_16001, 16_001)] {
                    let tree_changed =
                        render_tree_for_bytes(changed, avatar_type, version, Mood::Neutral)
                            .unwrap_or_else(|error| panic!("{label}: {error}"));
                    assert!(
                        tree_changed == tree,
                        "{label}: byte {byte} changes the tree"
                    );
                    let image_changed =
                        render_image(changed, avatar_type, version, Mood::Neutral, 48, &options)
                            .unwrap_or_else(|error| panic!("{label}: {error}"));
                    assert!(
                        image_changed == image,
                        "{label}: byte {byte} changes the pixels"
                    );
                    assert_eq!(
                        identity_colour(changed, avatar_type, version),
                        identity,
                        "{label}: byte {byte}"
                    );
                    background_changes |=
                        background_colour(changed, avatar_type, version) != background;
                }
            }
        }
    }
    // The genomes above must reach the background, or the test would show
    // nothing about the bytes it changes.
    assert!(
        background_changes,
        "bytes 16,000 and 16,001 change the background of some reference genome"
    );
}

/// Classic has no background: it is refused as an unsupported type at every
/// version and length, although `identity_colour` accepts it at version 2.
#[test]
fn classic_has_no_background_at_any_version() {
    let unsupported = Err(DispatchError::UnsupportedType {
        requested: CLASSIC.to_owned(),
    });
    for version in [0, 1, 2, 3, 4, u32::MAX] {
        for length in [0, 1, 1_023, 1_024, 1_025, 16_384] {
            let genome = vec![0x5a; length];
            assert_eq!(
                background_colour(&genome, CLASSIC, version),
                unsupported,
                "version {version}, {length} bytes"
            );
        }
    }
    assert!(identity_colour(&[0x5a; 1_024], CLASSIC, 2).is_ok());
}

/// For every type but classic, the call refuses exactly the rows
/// `identity_colour` refuses, with the same error, so type, then version,
/// then length are checked before any genome byte is read. Genomes too
/// short to hold bytes 16,000 and 16,001 are among them.
#[test]
fn rows_are_refused_in_the_order_identity_colour_refuses_them() {
    let types =
        types()
            .iter()
            .map(|info| info.wire)
            .chain(["creature.unknown", "creature.wild ", ""]);
    for avatar_type in types {
        for version in [0, 1, 2, 3, 4, 5, u32::MAX] {
            for length in [
                0, 1, 1_023, 1_024, 1_025, 16_000, 16_001, 16_002, 16_383, 16_384, 16_385,
            ] {
                let genome = vec![0x5a; length];
                let label = format!("{avatar_type:?} version {version}, {length} bytes");
                let background = background_colour(&genome, avatar_type, version);
                match identity_colour(&genome, avatar_type, version) {
                    Ok(_) => assert!(background.is_ok(), "{label}: {background:?}"),
                    Err(error) => assert_eq!(background, Err(error), "{label}"),
                }
            }
        }
    }
    // A short genome of a known type is refused for its version first, then
    // for its length.
    assert_eq!(
        background_colour(&[0x5a; 16_000], WILD, 5),
        Err(DispatchError::UnsupportedVersion {
            avatar_type: WILD.to_owned(),
            requested: 5
        })
    );
    assert_eq!(
        background_colour(&[0x5a; 16_000], WILD, 4),
        Err(DispatchError::GenomeLength {
            expected: WILD_GENOME_BYTES,
            actual: 16_000
        })
    );
}
