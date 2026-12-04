//! Small robots version 2 against the colour-scheme preview it was made
//! from.
//!
//! Built only with the `experimental-colour-schemes` feature, and deleted
//! with it. Version 2 draws exactly what version 1 draws, in the colour
//! scheme bit 0 of byte 16,002 picks. A genome whose bit is 0 must draw the
//! version 1 tree, image and identity colour. A genome whose bit is 1 must
//! draw what the preview draws for version 1 in the TOG scheme. The golden
//! version 2 trees are minted only from code that passes these tests.
//!
//! The genomes are the twelve reference genomes, the version 1 rows of
//! `vectors/wild/corpus.tsv`, and the genome derived from each,
//! `<id>-flip`, which differs only in that bit. Each is read from its
//! committed `.hex` file in `vectors/wild/`.

#![cfg(feature = "experimental-colour-schemes")]

use std::path::{Path, PathBuf};
use std::thread;

use avatar::{
    identity_colour, identity_colour_with_scheme, render_image, render_image_with_scheme,
    render_tree_for_bytes_at, serialize_tree_json, Alpha, ColourScheme, GroundShadow, Image,
    ImageOptions, Mood, Rgb, SMALL_ROBOTS, WILD,
};
use avatar_svg::colour_scheme::with_scheme;
use avatar_svg::wild::mood;

/// The byte whose bit 0 picks the colour scheme version 2 draws in.
const SCHEME_BIT_BYTE: usize = 16_002;

/// The widths every tree is drawn for; 0 asks for full detail. Small robots
/// change what they draw at 48 px (steam, puffs and the rays round a
/// flashing light from it), 56 px (shading from it) and 96 px (rivets, seams
/// and the other fine detail from it), so each of those thresholds adds the
/// width just below it and the threshold itself.
const DETAIL_PX: [u32; 13] = [0, 16, 32, 47, 48, 55, 56, 64, 95, 96, 128, 256, 1_080];

/// The sizes every image is drawn at, with the default options.
const IMAGE_PX: [u32; 3] = [16, 256, 1_080];

/// The genome, with its derived genome, drawn under every combination of
/// image options, and the size it is drawn at.
const OPTIONS_GENOME: &str = "wild-port-0005";
const OPTIONS_PX: u32 = 256;

const SUFFIX: &str = "-flip";

fn wild_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/wild")
}

/// The project ids of the version 1 rows of `vectors/wild/corpus.tsv`.
fn reference_ids() -> Vec<String> {
    let corpus = std::fs::read_to_string(wild_directory().join("corpus.tsv"))
        .expect("read vectors/wild/corpus.tsv");
    let ids: Vec<String> = corpus
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [id, _moods, version] = fields[..] else {
                panic!("corpus row is not project_id, moods and version: {line:?}")
            };
            (version == "1").then(|| id.to_owned())
        })
        .collect();
    assert_eq!(ids.len(), 12, "the twelve reference genomes");
    ids
}

/// The genome committed as `vectors/wild/<id>.hex`.
fn read_genome(id: &str) -> Vec<u8> {
    let path = wild_directory().join(format!("{id}.hex"));
    let hex = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let genome: Vec<u8> = hex
        .trim()
        .as_bytes()
        .chunks(2)
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("ASCII hex"), 16)
                .unwrap_or_else(|error| panic!("{id}: {error}"))
        })
        .collect();
    assert_eq!(genome.len(), 16_384, "{id}");
    genome
}

/// Each reference genome followed by its derived genome, by project id.
fn reference_and_derived_genomes() -> Vec<(String, Vec<u8>)> {
    let mut genomes = Vec::new();
    for id in reference_ids() {
        let reference = read_genome(&id);
        let derived_id = format!("{id}{SUFFIX}");
        let derived = read_genome(&derived_id);
        let differing: Vec<usize> = (0..reference.len())
            .filter(|&index| reference[index] != derived[index])
            .collect();
        assert_eq!(differing, [SCHEME_BIT_BYTE], "{derived_id}");
        assert_eq!(
            reference[SCHEME_BIT_BYTE] ^ derived[SCHEME_BIT_BYTE],
            1,
            "{derived_id}"
        );
        genomes.push((id, reference));
        genomes.push((derived_id, derived));
    }
    let set = genomes
        .iter()
        .filter(|(_, genome)| genome[SCHEME_BIT_BYTE] & 1 == 1)
        .count();
    assert_eq!(set, 12, "each pair has one genome of each scheme");
    genomes
}

/// The scheme a genome's bit 0 of byte 16,002 picks.
fn picked(genome: &[u8]) -> ColourScheme {
    if genome[SCHEME_BIT_BYTE] & 1 == 1 {
        ColourScheme::Tog
    } else {
        ColourScheme::Today
    }
}

/// Runs `check` once per genome, on a thread of its own, and panics if any
/// check panicked.
fn each_genome(check: impl Fn(&str, &[u8]) + Sync) {
    let genomes = reference_and_derived_genomes();
    let check = &check;
    thread::scope(|scope| {
        for (id, genome) in &genomes {
            scope.spawn(move || check(id, genome));
        }
    });
}

/// The version 2 tree, serialized so that trees compare byte for byte.
fn version_2_tree(genome: &[u8], mood: Mood, detail_px: u32) -> String {
    let tree = render_tree_for_bytes_at(genome, SMALL_ROBOTS, 2, mood, detail_px)
        .expect("small robots version 2 draws a corpus genome");
    serialize_tree_json(&tree)
}

/// The version 1 tree in `scheme`: drawn as shipped for today's colours,
/// and inside the preview's TOG scheme for the TOG colours.
fn version_1_tree(genome: &[u8], mood: Mood, detail_px: u32, scheme: ColourScheme) -> String {
    let draw = || {
        render_tree_for_bytes_at(genome, SMALL_ROBOTS, 1, mood, detail_px)
            .expect("small robots version 1 draws a corpus genome")
    };
    let tree = match scheme {
        ColourScheme::Today => draw(),
        ColourScheme::Tog => with_scheme(ColourScheme::Tog, draw),
    };
    serialize_tree_json(&tree)
}

/// The version 1 image in `scheme`: [`render_image`] for today's colours,
/// and the preview's [`render_image_with_scheme`] for the TOG colours.
fn version_1_image(
    genome: &[u8],
    mood: Mood,
    size_px: u32,
    options: &ImageOptions,
    scheme: ColourScheme,
) -> Image {
    match scheme {
        ColourScheme::Today => render_image(genome, SMALL_ROBOTS, 1, mood, size_px, options),
        ColourScheme::Tog => render_image_with_scheme(
            genome,
            SMALL_ROBOTS,
            1,
            mood,
            size_px,
            options,
            ColourScheme::Tog,
        ),
    }
    .expect("small robots version 1 draws a corpus genome")
}

/// The version 1 identity colour in `scheme`.
fn version_1_identity(genome: &[u8], scheme: ColourScheme) -> Rgb {
    match scheme {
        ColourScheme::Today => identity_colour(genome, SMALL_ROBOTS, 1),
        ColourScheme::Tog => {
            identity_colour_with_scheme(genome, SMALL_ROBOTS, 1, ColourScheme::Tog)
        }
    }
    .expect("small robots version 1 has a colour for a corpus genome")
}

fn every_option_combination() -> Vec<ImageOptions> {
    let mut combinations = Vec::new();
    for ground_shadow in [GroundShadow::Keep, GroundShadow::Drop] {
        for alpha in [Alpha::Premultiplied, Alpha::Straight] {
            combinations.push(ImageOptions {
                ground_shadow,
                alpha,
            });
        }
    }
    combinations
}

/// In every mood, at every width, version 2's tree is version 1's tree in
/// the scheme the genome picks. For a genome that picks TOG, the tree also
/// differs from version 1's tree in today's colours, so the check cannot
/// pass by drawing both schemes the same.
#[test]
fn version_2_trees_are_version_1_trees_in_the_picked_scheme() {
    each_genome(|id, genome| {
        let scheme = picked(genome);
        for mood in mood::ALL {
            for detail_px in DETAIL_PX {
                let label = format!("{id} ({scheme:?}) {} at {detail_px} px", mood::name(mood));
                let tree = version_2_tree(genome, mood, detail_px);
                assert!(
                    tree == version_1_tree(genome, mood, detail_px, scheme),
                    "{label}: version 2 is not version 1 in the picked scheme"
                );
            }
            if scheme == ColourScheme::Tog {
                assert!(
                    version_2_tree(genome, mood, 0)
                        != version_1_tree(genome, mood, 0, ColourScheme::Today),
                    "{id} {}: the TOG scheme draws today's colours",
                    mood::name(mood)
                );
            }
        }
    });
}

/// Version 2's images are version 1's in the scheme the genome picks: in
/// every mood at each size with the default options, and for one genome
/// and its derived genome under every combination of options.
#[test]
fn version_2_images_are_version_1_images_in_the_picked_scheme() {
    let is_options_genome = |id: &str| id.strip_suffix(SUFFIX).unwrap_or(id) == OPTIONS_GENOME;
    let options_genomes = reference_and_derived_genomes()
        .iter()
        .filter(|(id, _)| is_options_genome(id))
        .count();
    assert_eq!(
        options_genomes, 2,
        "{OPTIONS_GENOME} and its derived genome are drawn under every option"
    );
    let default = ImageOptions::default();
    each_genome(|id, genome| {
        let scheme = picked(genome);
        let draw = |mood, size_px, options: &ImageOptions| {
            let label = format!(
                "{id} ({scheme:?}) {} at {size_px} px, {options:?}",
                mood::name(mood)
            );
            let image = render_image(genome, SMALL_ROBOTS, 2, mood, size_px, options)
                .expect("small robots version 2 draws a corpus genome");
            assert!(
                image == version_1_image(genome, mood, size_px, options, scheme),
                "{label}: version 2 is not version 1 in the picked scheme"
            );
        };
        for mood in mood::ALL {
            for size_px in IMAGE_PX {
                draw(mood, size_px, &default);
            }
        }
        if is_options_genome(id) {
            for options in every_option_combination() {
                draw(Mood::Neutral, OPTIONS_PX, &options);
            }
        }
    });
}

/// Version 2's identity colour is version 1's in the scheme the genome
/// picks, and it is wild version 4's.
#[test]
fn version_2_identity_colour_is_version_1_in_the_picked_scheme() {
    let mut tog_differs = false;
    for (id, genome) in reference_and_derived_genomes() {
        let scheme = picked(&genome);
        let colour =
            identity_colour(&genome, SMALL_ROBOTS, 2).expect("small robots version 2 is known");
        assert_eq!(
            colour,
            version_1_identity(&genome, scheme),
            "{id} ({scheme:?})"
        );
        assert_eq!(identity_colour(&genome, WILD, 4), Ok(colour), "{id}");
        if scheme == ColourScheme::Tog {
            tog_differs |= colour != version_1_identity(&genome, ColourScheme::Today);
        }
    }
    assert!(tog_differs, "no genome's TOG colour differs from today's");
}

/// The preview's per-thread scheme never reaches version 2: inside either
/// scheme, a genome that picks today's colours still draws them, a genome
/// that picks TOG still draws TOG, and the identity colour is the one
/// returned outside it, whichever scheme the preview's identity call is
/// asked for.
#[test]
fn version_2_ignores_the_preview_scheme_around_it() {
    each_genome(|id, genome| {
        let scheme = picked(genome);
        let colour =
            identity_colour(genome, SMALL_ROBOTS, 2).expect("small robots version 2 is known");
        for setting in [ColourScheme::Today, ColourScheme::Tog] {
            for mood in mood::ALL {
                let label = format!("{id} ({scheme:?}) {} inside {setting:?}", mood::name(mood));
                let expected = version_1_tree(genome, mood, 0, scheme);
                let inside = with_scheme(setting, || version_2_tree(genome, mood, 0));
                assert!(inside == expected, "{label}: the setting reached the tree");
            }
            assert_eq!(
                with_scheme(setting, || identity_colour(genome, SMALL_ROBOTS, 2)),
                Ok(colour),
                "{id} ({scheme:?}) inside {setting:?}"
            );
            for asked in [ColourScheme::Today, ColourScheme::Tog] {
                assert_eq!(
                    identity_colour_with_scheme(genome, SMALL_ROBOTS, 2, asked),
                    Ok(colour),
                    "{id} ({scheme:?}) asked for {asked:?}"
                );
                assert_eq!(
                    with_scheme(setting, || {
                        identity_colour_with_scheme(genome, SMALL_ROBOTS, 2, asked)
                    }),
                    Ok(colour),
                    "{id} ({scheme:?}) asked for {asked:?} inside {setting:?}"
                );
            }
        }
    });
}
