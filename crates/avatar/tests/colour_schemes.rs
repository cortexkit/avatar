//! The colour-scheme preview against the shipped drawing.
//!
//! Built only with the `experimental-colour-schemes` feature. The genomes
//! are the 13 wild reference genomes in `vectors/wild/` (the twelve pinned at
//! version 1 and the one pinned at version 3), drawn by every type a person
//! can pick at every version it draws.

#![cfg(feature = "experimental-colour-schemes")]

use std::collections::BTreeSet;
use std::path::Path;

use avatar::{
    identity_colour, identity_colour_with_scheme, render_image, render_image_with_scheme, types,
    ColourScheme, DispatchError, ImageOptions, Mood, Rgb, CLASSIC, KNITTED_TOYS, PIXEL_CRITTERS,
    SMALL_ROBOTS, SPROUTS, WILD, WILD_PLUS,
};
use avatar_svg::colour_scheme::with_scheme;

/// A small size keeps the test quick; every primitive still reaches pixels.
const SIZE_PX: u32 = 64;

/// Whether a row takes its colour scheme from its own genome, from bit 0 of
/// byte 16,002, and so ignores the preview's scheme: wild version 4, and
/// wild-plus, sprouts, pixel critters, knitted toys and small robots at
/// version 2. Every other row draws in the preview's scheme.
fn picks_its_own_scheme(avatar_type: &str, version: u32) -> bool {
    (avatar_type == WILD && version == 4)
        || ([
            WILD_PLUS,
            SPROUTS,
            PIXEL_CRITTERS,
            KNITTED_TOYS,
            SMALL_ROBOTS,
        ]
        .contains(&avatar_type)
            && version == 2)
}

/// The wild reference genomes, by file name: the genomes the rows of
/// `vectors/wild/corpus.tsv` at versions 1 to 3 draw. The version 4 rows add
/// a derived genome for each version 1 genome, which these tests leave out.
fn reference_genomes() -> Vec<(String, Vec<u8>)> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/wild");
    let corpus = std::fs::read_to_string(directory.join("corpus.tsv"))
        .expect("read vectors/wild/corpus.tsv");
    let names: BTreeSet<String> = corpus
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [id, _moods, version] = fields[..] else {
                panic!("corpus row is not project_id, moods and version: {line:?}")
            };
            let version: u32 = version.parse().expect("a corpus row's version");
            (version <= 3).then(|| format!("{id}.hex"))
        })
        .collect();
    let genomes: Vec<(String, Vec<u8>)> = names
        .into_iter()
        .map(|name| {
            let hex = std::fs::read_to_string(directory.join(&name))
                .unwrap_or_else(|error| panic!("read {name}: {error}"));
            let genome: Vec<u8> = hex
                .trim()
                .as_bytes()
                .chunks(2)
                .map(|pair| {
                    u8::from_str_radix(std::str::from_utf8(pair).expect("ASCII hex"), 16)
                        .unwrap_or_else(|error| panic!("{name}: {error}"))
                })
                .collect();
            assert_eq!(genome.len(), 16_384, "{name}");
            (name, genome)
        })
        .collect();
    assert_eq!(genomes.len(), 13, "expected the wild reference genomes");
    genomes
}

#[test]
fn today_draws_exactly_what_render_image_draws_and_tog_draws_something_else() {
    let options = ImageOptions::default();
    for (name, genome) in reference_genomes() {
        for info in types() {
            for &version in info.versions {
                let shipped = render_image(
                    &genome,
                    info.wire,
                    version,
                    Mood::Neutral,
                    SIZE_PX,
                    &options,
                )
                .expect("a reference genome renders");
                let today = render_image_with_scheme(
                    &genome,
                    info.wire,
                    version,
                    Mood::Neutral,
                    SIZE_PX,
                    &options,
                    ColourScheme::Today,
                )
                .expect("a reference genome renders");
                assert!(
                    today == shipped,
                    "{name} {} v{version}: Today differs from render_image",
                    info.wire
                );
                let tog = render_image_with_scheme(
                    &genome,
                    info.wire,
                    version,
                    Mood::Neutral,
                    SIZE_PX,
                    &options,
                    ColourScheme::Tog,
                )
                .expect("a reference genome renders");
                if picks_its_own_scheme(info.wire, version) {
                    assert!(
                        tog == shipped,
                        "{name} {} v{version}: the preview's scheme reached the row",
                        info.wire
                    );
                } else {
                    assert!(
                        tog.pixels != shipped.pixels,
                        "{name} {} v{version}: Tog draws today's colours",
                        info.wire
                    );
                }
                // The preview leaves nothing behind on the thread.
                let after = render_image(
                    &genome,
                    info.wire,
                    version,
                    Mood::Neutral,
                    SIZE_PX,
                    &options,
                )
                .expect("a reference genome renders");
                assert!(after == shipped, "{name} {}: the scheme leaked", info.wire);
            }
        }
    }
}

#[test]
fn identity_colour_follows_the_scheme() {
    for (name, genome) in reference_genomes() {
        let mut tog_colours = BTreeSet::new();
        for info in types() {
            for &version in info.versions {
                assert_eq!(
                    identity_colour_with_scheme(&genome, info.wire, version, ColourScheme::Today),
                    identity_colour(&genome, info.wire, version),
                    "{name} {} v{version}",
                    info.wire
                );
                let tog =
                    identity_colour_with_scheme(&genome, info.wire, version, ColourScheme::Tog)
                        .expect("a reference genome has a colour");
                if picks_its_own_scheme(info.wire, version) {
                    assert_eq!(
                        Ok(tog),
                        identity_colour(&genome, info.wire, version),
                        "{name} {} v{version}",
                        info.wire
                    );
                } else {
                    tog_colours.insert((tog.r, tog.g, tog.b));
                }
            }
        }
        // Like today's colour, the TOG colour belongs to the genome, not the
        // type, and it is the table's colour rather than today's.
        assert_eq!(tog_colours.len(), 1, "{name}");
        let today = identity_colour(&genome, "creature.wild", 2).expect("wild renders");
        let (r, g, b) = tog_colours.into_iter().next().expect("one colour");
        assert_ne!(Rgb { r, g, b }, today, "{name}");
    }
}

#[test]
fn classic_and_refusals_are_unchanged() {
    let classic = vec![0_u8; 1_024];
    let options = ImageOptions::default();
    assert_eq!(
        render_image_with_scheme(
            &classic,
            CLASSIC,
            2,
            Mood::Neutral,
            SIZE_PX,
            &options,
            ColourScheme::Tog
        ),
        render_image(&classic, CLASSIC, 2, Mood::Neutral, SIZE_PX, &options)
    );
    assert_eq!(
        identity_colour_with_scheme(&classic, CLASSIC, 2, ColourScheme::Tog),
        identity_colour(&classic, CLASSIC, 2)
    );
    assert_eq!(
        identity_colour_with_scheme(&classic, "creature.wild", 2, ColourScheme::Tog),
        Err(DispatchError::GenomeLength {
            expected: 16_384,
            actual: 1_024
        })
    );
}

/// The genome with bit 0 of byte 16,002, the bit that picks the colours
/// wild version 4 draws in, set to `bit`.
fn with_scheme_bit(genome: &[u8], bit: u8) -> Vec<u8> {
    let mut genome = genome.to_vec();
    genome[16_002] = (genome[16_002] & !1) | bit;
    genome
}

/// Wild version 4's identity colour is version 3's in the preview scheme its
/// genome picks, and the preview's own setting, the per-thread one or the
/// one passed to `identity_colour_with_scheme`, never changes it.
#[test]
fn wild_version_4_identity_colour_is_version_3_in_the_scheme_its_genome_picks() {
    let schemes = [ColourScheme::Today, ColourScheme::Tog];
    for (name, genome) in reference_genomes() {
        for (bit, picked) in [(0, ColourScheme::Today), (1, ColourScheme::Tog)] {
            let genome = with_scheme_bit(&genome, bit);
            let label = format!("{name} with bit 0 of byte 16,002 at {bit}");
            let colour = identity_colour(&genome, WILD, 4).expect("wild version 4 is known");
            assert_eq!(
                identity_colour_with_scheme(&genome, WILD, 3, picked),
                Ok(colour),
                "{label}"
            );
            for setting in schemes {
                assert_eq!(
                    with_scheme(setting, || identity_colour(&genome, WILD, 4)),
                    Ok(colour),
                    "{label}, inside {setting:?}"
                );
                for asked in schemes {
                    assert_eq!(
                        identity_colour_with_scheme(&genome, WILD, 4, asked),
                        Ok(colour),
                        "{label}, asked for {asked:?}"
                    );
                    assert_eq!(
                        with_scheme(setting, || {
                            identity_colour_with_scheme(&genome, WILD, 4, asked)
                        }),
                        Ok(colour),
                        "{label}, asked for {asked:?} inside {setting:?}"
                    );
                }
            }
        }
    }
}
