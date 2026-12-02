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
    ColourScheme, DispatchError, ImageOptions, Mood, Rgb, CLASSIC,
};

/// A small size keeps the test quick; every primitive still reaches pixels.
const SIZE_PX: u32 = 64;

/// The wild reference genomes, by file name.
fn reference_genomes() -> Vec<(String, Vec<u8>)> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/wild");
    let names: BTreeSet<String> = std::fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("read {}: {error}", directory.display()))
        .map(|entry| entry.expect("a directory entry").file_name())
        .filter_map(|name| name.into_string().ok())
        .filter(|name| name.ends_with(".hex"))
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
    assert!(genomes.len() >= 12, "expected the wild reference genomes");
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
                assert!(
                    tog.pixels != shipped.pixels,
                    "{name} {} v{version}: Tog draws today's colours",
                    info.wire
                );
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
                tog_colours.insert((tog.r, tog.g, tog.b));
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
