//! `identity_colour_dark` and `background_colour_dark` against the light
//! calls and the rules in `avatar_svg::wild::palette::dark_identity` and
//! `avatar_svg::wild::palette::dark_background`.
//!
//! The genomes are the 13 wild reference genomes committed in
//! `vectors/wild/`, each with bit 0 of byte 16,002 at 0 and at 1, so that
//! the types that let that bit pick their colours are checked in both
//! schemes, and a few classic genomes.

use std::collections::BTreeSet;
use std::path::Path;

use avatar::{
    background_colour, background_colour_dark, identity_colour, identity_colour_dark, types,
    DispatchError, CLASSIC, WILD,
};
use avatar_svg::wild::palette::{dark_background, dark_identity};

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
            let genome: Vec<u8> = hex
                .trim()
                .as_bytes()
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
fn set_scheme_bit(genome: &[u8], bit: u8) -> Vec<u8> {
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

/// Byte 16,000 and 16,001 pairs that pick the own, opposite and a matching
/// background, with byte values of 128 and above.
const BACKGROUND_BYTES: [(u8, u8); 4] = [(0, 0), (200, 130), (130, 2), (254, 200)];

/// Each dark call passes its rule the row's own light identity colour, and
/// the dark background the row's bytes 16,000 and 16,001, for every type
/// and version a person can pick, in both schemes.
#[test]
fn the_dark_colours_are_the_rules_applied_to_the_light_identity_colour() {
    let rows = catalogue_rows();
    let mut lifted = 0;
    let mut deep = 0;
    for (name, genome) in wild_genomes() {
        for bit in [0, 1] {
            let genome = set_scheme_bit(&genome, bit);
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
                        identity_colour_dark(&genome, avatar_type, version),
                        Ok(dark_identity(identity)),
                        "{label}"
                    );
                    let dark = background_colour_dark(&genome, avatar_type, version)
                        .unwrap_or_else(|error| panic!("{label}: {error}"));
                    assert_eq!(dark, dark_background(identity, b16000, b16001), "{label}");
                    // A dark creature's card ignores the two bytes, so it is
                    // the same as with both bytes 0.
                    if dark == dark_background(identity, 0, 0)
                        && dark == dark_background(identity, 0, 1)
                    {
                        lifted += 1;
                    } else {
                        deep += 1;
                    }
                }
            }
        }
    }
    // The genomes must reach both kinds of dark background.
    assert!(lifted > 0, "no reference genome is a dark creature");
    assert!(deep > 0, "every reference genome is a dark creature");
}

/// Classic has a dark identity colour: its light one under the same rule.
#[test]
fn classic_has_a_dark_identity_colour() {
    let mut colours = BTreeSet::new();
    for seed in [0_u8, 0x5a, 0xa5, 0xff] {
        let genome: Vec<u8> = (0..1_024_u32)
            .map(|index| (index * 31 % 251) as u8 ^ seed)
            .collect();
        let identity = identity_colour(&genome, CLASSIC, 2).expect("classic version 2 is known");
        let dark = identity_colour_dark(&genome, CLASSIC, 2);
        assert_eq!(dark, Ok(dark_identity(identity)), "seed {seed}");
        colours.extend(dark.ok().map(|colour| (colour.r, colour.g, colour.b)));
    }
    assert!(colours.len() > 1);
}

/// Classic has no background, light or dark: the dark call refuses it as
/// an unsupported type at every version and length, as the light call does.
#[test]
fn classic_has_no_dark_background_at_any_version() {
    let unsupported = Err(DispatchError::UnsupportedType {
        requested: CLASSIC.to_owned(),
    });
    for version in [0, 1, 2, 3, 4, u32::MAX] {
        for length in [0, 1, 1_023, 1_024, 1_025, 16_384] {
            let genome = vec![0x5a; length];
            assert_eq!(
                background_colour_dark(&genome, CLASSIC, version),
                unsupported,
                "version {version}, {length} bytes"
            );
        }
    }
}

/// Each dark call refuses exactly the rows its light call refuses, with the
/// same error, classic and unknown types included.
#[test]
fn the_dark_calls_refuse_the_rows_the_light_calls_refuse() {
    let types = types().iter().map(|info| info.wire).chain([
        CLASSIC,
        "creature.unknown",
        "creature.wild ",
        "",
    ]);
    let mut refused = 0;
    for avatar_type in types {
        for version in [0, 1, 2, 3, 4, 5, u32::MAX] {
            for length in [
                0, 1, 1_023, 1_024, 1_025, 16_000, 16_001, 16_002, 16_383, 16_384, 16_385,
            ] {
                let genome = vec![0x5a; length];
                let label = format!("{avatar_type:?} version {version}, {length} bytes");
                let identity = identity_colour(&genome, avatar_type, version);
                let dark_identity = identity_colour_dark(&genome, avatar_type, version);
                assert_eq!(dark_identity.is_ok(), identity.is_ok(), "{label}");
                if let (Err(light), Err(dark)) = (&identity, &dark_identity) {
                    assert_eq!(dark, light, "{label}");
                    refused += 1;
                }
                let background = background_colour(&genome, avatar_type, version);
                let dark_background = background_colour_dark(&genome, avatar_type, version);
                assert_eq!(dark_background.is_ok(), background.is_ok(), "{label}");
                if let (Err(light), Err(dark)) = (&background, &dark_background) {
                    assert_eq!(dark, light, "{label}");
                }
            }
        }
    }
    assert!(refused > 0);
    // A short genome of a known type is refused for its version first, then
    // for its length.
    assert_eq!(
        background_colour_dark(&[0x5a; 16_000], WILD, 5),
        Err(DispatchError::UnsupportedVersion {
            avatar_type: WILD.to_owned(),
            requested: 5
        })
    );
    assert_eq!(
        identity_colour_dark(&[0x5a; 16_000], WILD, 4),
        Err(DispatchError::GenomeLength {
            expected: WILD_GENOME_BYTES,
            actual: 16_000
        })
    );
}
