//! `identity_colour` against the colours the generators actually draw.
//!
//! The genomes are the committed reference corpus: the 13 wild reference
//! genomes in `vectors/wild/` and the classic genomes in `vectors/dna/`. Each
//! expected colour is read from the tree the generator draws for that genome,
//! so these tests fail if the call and the drawing ever disagree.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use avatar::{
    identity_colour, render_tree_for_bytes, DispatchError, Effect, Mood, Paint, Primitive,
    RenderTree, Rgb, Shape, CLASSIC, DRAWN_HEADS, KNITTED_TOYS, PIXEL_CRITTERS, SMALL_ROBOTS,
    SPROUTS, WILD, WILD_PLUS,
};
use avatar_svg::wild::tog::TogColour;

const WILD_GENOME_BYTES: usize = 16_384;
const CLASSIC_GENOME_BYTES: usize = 1_024;

/// Every type and version that reads the 16,384-byte genome wild reads and
/// draws it in today's colours, whatever byte 16,002 holds. Wild version 4,
/// and the six newer types at version 2, let bit 0 of that byte pick their
/// colours, so they have tests of their own.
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

fn vectors() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors")
}

/// The genome committed as `directory/name`, a hex file, checked to be
/// `length` bytes long.
fn read_genome(directory: &Path, name: &str, length: usize) -> Vec<u8> {
    let hex = std::fs::read_to_string(directory.join(name))
        .unwrap_or_else(|error| panic!("read {name}: {error}"));
    let hex = hex.trim().as_bytes();
    let genome: Vec<u8> = hex
        .chunks(2)
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("ASCII hex"), 16)
                .unwrap_or_else(|error| panic!("{name}: {error}"))
        })
        .collect();
    assert_eq!(genome.len(), length, "{name}");
    genome
}

/// The genomes committed as `.hex` files in one corpus directory, by file
/// name, each checked to be `length` bytes long.
fn corpus_genomes(directory: &str, length: usize) -> Vec<(String, Vec<u8>)> {
    let directory = vectors().join(directory);
    let names: BTreeSet<String> = std::fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("read {}: {error}", directory.display()))
        .map(|entry| entry.expect("a directory entry").file_name())
        .filter_map(|name| name.into_string().ok())
        .filter(|name| name.ends_with(".hex"))
        .collect();
    names
        .into_iter()
        .map(|name| {
            let genome = read_genome(&directory, &name, length);
            (name, genome)
        })
        .collect()
}

/// The wild reference genomes, by file name: the genomes the rows of
/// `vectors/wild/corpus.tsv` at versions 1 to 3 draw. The version 4 rows add
/// a derived genome for each version 1 genome, which these tests leave out.
fn wild_genomes() -> Vec<(String, Vec<u8>)> {
    let directory = vectors().join("wild");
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
            let name = format!("{id}.hex");
            let genome = read_genome(&directory, &name, WILD_GENOME_BYTES);
            (name, genome)
        })
        .collect();
    assert_eq!(
        genomes.len(),
        13,
        "the wild reference corpus has 13 genomes"
    );
    genomes
}

fn classic_genomes() -> Vec<(String, Vec<u8>)> {
    let genomes = corpus_genomes("dna", CLASSIC_GENOME_BYTES);
    assert!(!genomes.is_empty(), "the classic corpus has genomes");
    genomes
}

fn solid(primitive: &Primitive, label: &str) -> Rgb {
    match primitive.paint {
        Paint::Solid { color } => color,
        ref other => panic!("{label}: the body is filled with {other:?}, not a solid colour"),
    }
}

/// The fill of the body in a wild tree, found by how the generator builds
/// the tree rather than by a label. Every feature drawn inside the body (the
/// belly, blush, eyes, brows, mouth and hide cells) is masked by the body
/// silhouette, a mask of that one shape. The body itself is the one
/// unmasked primitive drawn with that shape.
fn wild_body_fill(tree: &RenderTree, label: &str) -> Rgb {
    let mut silhouettes: Vec<&Shape> = Vec::new();
    for effect in tree
        .primitives
        .iter()
        .flat_map(|primitive| &primitive.effects)
    {
        if let Effect::Masked { mask } = effect {
            if let [silhouette] = mask.as_slice() {
                if !silhouettes.contains(&&silhouette.shape) {
                    silhouettes.push(&silhouette.shape);
                }
            }
        }
    }
    let [silhouette] = silhouettes[..] else {
        panic!(
            "{label}: the features inside the body share one silhouette mask, found {}",
            silhouettes.len()
        );
    };
    let bodies: Vec<&Primitive> = tree
        .primitives
        .iter()
        .filter(|primitive| primitive.effects.is_empty() && primitive.shape == *silhouette)
        .collect();
    assert_eq!(
        bodies.len(),
        1,
        "{label}: one primitive draws the body silhouette"
    );
    solid(bodies[0], label)
}

/// The base colour of the body in a classic tree, found by how the
/// generator builds the tree: the body is drawn first, as a run of layers
/// that share its silhouette. The first layer is the outlined base, a solid
/// fill; the shading layers above it start from the same colour.
fn classic_body_fill(tree: &RenderTree, label: &str) -> Rgb {
    let base = &tree.primitives[0];
    let layers: Vec<&Primitive> = tree
        .primitives
        .iter()
        .take_while(|primitive| primitive.shape == base.shape)
        .collect();
    assert!(
        layers.len() >= 3,
        "{label}: the body is drawn as a base and shading layers"
    );
    assert!(base.stroke.is_some(), "{label}: the base layer is outlined");
    let colour = solid(base, label);
    // The shading gradient runs from the base colour to a darker shade.
    let gradient_starts = layers.iter().any(|layer| match &layer.paint {
        Paint::RadialGradient { stops } => stops.first().map(|stop| stop.color) == Some(colour),
        _ => false,
    });
    assert!(
        gradient_starts,
        "{label}: a shading gradient starts from the base colour"
    );
    colour
}

#[test]
fn wild_reference_genomes_give_the_colour_wild_version_2_fills_the_body_with() {
    let mut colours = BTreeSet::new();
    for (name, genome) in wild_genomes() {
        let tree = render_tree_for_bytes(&genome, WILD, 2, Mood::Neutral)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let expected = wild_body_fill(&tree, &name);
        assert_eq!(identity_colour(&genome, WILD, 2), Ok(expected), "{name}");
        colours.insert((expected.r, expected.g, expected.b));
    }
    // A call that ignored the genome could match one body, never all of
    // them, as long as the reference bodies differ in colour.
    assert!(
        colours.len() > 1,
        "the reference genomes draw bodies of more than one colour"
    );
}

#[test]
fn every_type_on_the_wild_genome_gives_the_same_colour() {
    for (name, genome) in wild_genomes() {
        let colours: Vec<Result<Rgb, DispatchError>> = WILD_GENOME_ROWS
            .iter()
            .map(|&(avatar_type, version)| identity_colour(&genome, avatar_type, version))
            .collect();
        let expected = identity_colour(&genome, WILD, 2).expect("wild version 2 is known");
        for (&(avatar_type, version), colour) in WILD_GENOME_ROWS.iter().zip(&colours) {
            assert_eq!(
                colour,
                &Ok(expected),
                "{name} as {avatar_type} version {version}"
            );
        }
        // Versions 1 and 3 of wild fill the body exactly as version 2 does.
        for version in [1, 3] {
            let tree = render_tree_for_bytes(&genome, WILD, version, Mood::Neutral)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(
                wild_body_fill(&tree, &name),
                expected,
                "{name} version {version}"
            );
        }
    }
}

/// The genome with bit 0 of byte 16,002, the bit that picks the colours
/// wild version 4 draws in, set to `bit`.
fn with_scheme_bit(genome: &[u8], bit: u8) -> Vec<u8> {
    let mut genome = genome.to_vec();
    genome[16_002] = (genome[16_002] & !1) | bit;
    genome
}

#[test]
fn wild_version_4_gives_the_colour_it_fills_the_body_with() {
    for (name, genome) in wild_genomes() {
        for bit in [0, 1] {
            let genome = with_scheme_bit(&genome, bit);
            let label = format!("{name} with bit 0 of byte 16,002 at {bit}");
            let tree = render_tree_for_bytes(&genome, WILD, 4, Mood::Neutral)
                .unwrap_or_else(|error| panic!("{label}: {error}"));
            assert_eq!(
                identity_colour(&genome, WILD, 4),
                Ok(wild_body_fill(&tree, &label)),
                "{label}"
            );
        }
    }
}

#[test]
fn wild_version_4_gives_todays_colour_for_bit_0_and_the_tog_body_for_bit_1() {
    let mut tog_differs = false;
    for (name, genome) in wild_genomes() {
        let today = with_scheme_bit(&genome, 0);
        let tog = with_scheme_bit(&genome, 1);
        let version_3 = identity_colour(&today, WILD, 3).expect("wild version 3 is known");
        // Version 3 reads none of byte 16,002, so the bit leaves its colour
        // alone.
        assert_eq!(identity_colour(&tog, WILD, 3), Ok(version_3), "{name}");
        assert_eq!(identity_colour(&today, WILD, 4), Ok(version_3), "{name}");
        // Colour 1 of the palette table entry the hue bytes pick.
        let tog_body = TogColour::from_hue_bytes(genome[161], genome[162]).body;
        assert_eq!(identity_colour(&tog, WILD, 4), Ok(tog_body), "{name}");
        tog_differs |= tog_body != version_3;
    }
    assert!(
        tog_differs,
        "the TOG colour differs from today's for some reference genome"
    );
}

#[test]
fn wild_version_4_reads_no_other_bit_of_bytes_16000_to_16002() {
    for (name, genome) in wild_genomes() {
        for bit in [0, 1] {
            let genome = with_scheme_bit(&genome, bit);
            let mut changed = genome.clone();
            changed[16_000] ^= 0xff;
            changed[16_001] ^= 0xff;
            changed[16_002] ^= 0xfe;
            assert_eq!(
                identity_colour(&changed, WILD, 4),
                identity_colour(&genome, WILD, 4),
                "{name} with bit 0 of byte 16,002 at {bit}"
            );
        }
    }
}

/// Wild-plus version 2 shares wild version 4's identity colour: wild's body
/// colour in the colours bit 0 of byte 16,002 picks, whatever the other
/// bits of bytes 16,000 to 16,002 hold.
#[test]
fn wild_plus_version_2_gives_wild_version_4s_colour() {
    let mut tog_differs = false;
    for (name, genome) in wild_genomes() {
        for bit in [0, 1] {
            let genome = with_scheme_bit(&genome, bit);
            let label = format!("{name} with bit 0 of byte 16,002 at {bit}");
            let colour = identity_colour(&genome, WILD, 4).expect("wild version 4 is known");
            assert_eq!(
                identity_colour(&genome, WILD_PLUS, 2),
                Ok(colour),
                "{label}"
            );
            let mut changed = genome.clone();
            changed[16_000] ^= 0xff;
            changed[16_001] ^= 0xff;
            changed[16_002] ^= 0xfe;
            assert_eq!(
                identity_colour(&changed, WILD_PLUS, 2),
                Ok(colour),
                "{label}"
            );
            let version_1 = identity_colour(&genome, WILD_PLUS, 1).expect("version 1 is known");
            if bit == 0 {
                assert_eq!(colour, version_1, "{label}");
            } else {
                tog_differs |= colour != version_1;
            }
        }
    }
    assert!(
        tog_differs,
        "the TOG colour differs from today's for some reference genome"
    );
}

/// Sprouts version 2 shares wild version 4's identity colour: wild's body
/// colour in the colours bit 0 of byte 16,002 picks, whatever the other
/// bits of bytes 16,000 to 16,002 hold.
#[test]
fn sprouts_version_2_gives_wild_version_4s_colour() {
    let mut tog_differs = false;
    for (name, genome) in wild_genomes() {
        for bit in [0, 1] {
            let genome = with_scheme_bit(&genome, bit);
            let label = format!("{name} with bit 0 of byte 16,002 at {bit}");
            let colour = identity_colour(&genome, WILD, 4).expect("wild version 4 is known");
            assert_eq!(identity_colour(&genome, SPROUTS, 2), Ok(colour), "{label}");
            let mut changed = genome.clone();
            changed[16_000] ^= 0xff;
            changed[16_001] ^= 0xff;
            changed[16_002] ^= 0xfe;
            assert_eq!(identity_colour(&changed, SPROUTS, 2), Ok(colour), "{label}");
            let version_1 = identity_colour(&genome, SPROUTS, 1).expect("version 1 is known");
            if bit == 0 {
                assert_eq!(colour, version_1, "{label}");
            } else {
                tog_differs |= colour != version_1;
            }
        }
    }
    assert!(
        tog_differs,
        "the TOG colour differs from today's for some reference genome"
    );
}

/// Pixel critters version 2 shares wild version 4's identity colour: wild's
/// body colour in the colours bit 0 of byte 16,002 picks, whatever the other
/// bits of bytes 16,000 to 16,002 hold.
#[test]
fn pixel_critters_version_2_gives_wild_version_4s_colour() {
    let mut tog_differs = false;
    for (name, genome) in wild_genomes() {
        for bit in [0, 1] {
            let genome = with_scheme_bit(&genome, bit);
            let label = format!("{name} with bit 0 of byte 16,002 at {bit}");
            let colour = identity_colour(&genome, WILD, 4).expect("wild version 4 is known");
            assert_eq!(
                identity_colour(&genome, PIXEL_CRITTERS, 2),
                Ok(colour),
                "{label}"
            );
            let mut changed = genome.clone();
            changed[16_000] ^= 0xff;
            changed[16_001] ^= 0xff;
            changed[16_002] ^= 0xfe;
            assert_eq!(
                identity_colour(&changed, PIXEL_CRITTERS, 2),
                Ok(colour),
                "{label}"
            );
            let version_1 =
                identity_colour(&genome, PIXEL_CRITTERS, 1).expect("version 1 is known");
            if bit == 0 {
                assert_eq!(colour, version_1, "{label}");
            } else {
                tog_differs |= colour != version_1;
            }
        }
    }
    assert!(
        tog_differs,
        "the TOG colour differs from today's for some reference genome"
    );
}

/// Knitted toys version 2 shares wild version 4's identity colour: wild's
/// body colour in the colours bit 0 of byte 16,002 picks, whatever the other
/// bits of bytes 16,000 to 16,002 hold.
#[test]
fn knitted_toys_version_2_gives_wild_version_4s_colour() {
    let mut tog_differs = false;
    for (name, genome) in wild_genomes() {
        for bit in [0, 1] {
            let genome = with_scheme_bit(&genome, bit);
            let label = format!("{name} with bit 0 of byte 16,002 at {bit}");
            let colour = identity_colour(&genome, WILD, 4).expect("wild version 4 is known");
            assert_eq!(
                identity_colour(&genome, KNITTED_TOYS, 2),
                Ok(colour),
                "{label}"
            );
            let mut changed = genome.clone();
            changed[16_000] ^= 0xff;
            changed[16_001] ^= 0xff;
            changed[16_002] ^= 0xfe;
            assert_eq!(
                identity_colour(&changed, KNITTED_TOYS, 2),
                Ok(colour),
                "{label}"
            );
            let version_1 = identity_colour(&genome, KNITTED_TOYS, 1).expect("version 1 is known");
            if bit == 0 {
                assert_eq!(colour, version_1, "{label}");
            } else {
                tog_differs |= colour != version_1;
            }
        }
    }
    assert!(
        tog_differs,
        "the TOG colour differs from today's for some reference genome"
    );
}

/// Small robots version 2 shares wild version 4's identity colour: wild's
/// body colour in the colours bit 0 of byte 16,002 picks, whatever the other
/// bits of bytes 16,000 to 16,002 hold.
#[test]
fn small_robots_version_2_gives_wild_version_4s_colour() {
    let mut tog_differs = false;
    for (name, genome) in wild_genomes() {
        for bit in [0, 1] {
            let genome = with_scheme_bit(&genome, bit);
            let label = format!("{name} with bit 0 of byte 16,002 at {bit}");
            let colour = identity_colour(&genome, WILD, 4).expect("wild version 4 is known");
            assert_eq!(
                identity_colour(&genome, SMALL_ROBOTS, 2),
                Ok(colour),
                "{label}"
            );
            let mut changed = genome.clone();
            changed[16_000] ^= 0xff;
            changed[16_001] ^= 0xff;
            changed[16_002] ^= 0xfe;
            assert_eq!(
                identity_colour(&changed, SMALL_ROBOTS, 2),
                Ok(colour),
                "{label}"
            );
            let version_1 = identity_colour(&genome, SMALL_ROBOTS, 1).expect("version 1 is known");
            if bit == 0 {
                assert_eq!(colour, version_1, "{label}");
            } else {
                tog_differs |= colour != version_1;
            }
        }
    }
    assert!(
        tog_differs,
        "the TOG colour differs from today's for some reference genome"
    );
}

/// Drawn heads version 2 shares wild version 4's identity colour: wild's
/// body colour in the colours bit 0 of byte 16,002 picks, whatever the other
/// bits of bytes 16,000 to 16,002 hold.
#[test]
fn drawn_heads_version_2_gives_wild_version_4s_colour() {
    let mut tog_differs = false;
    for (name, genome) in wild_genomes() {
        for bit in [0, 1] {
            let genome = with_scheme_bit(&genome, bit);
            let label = format!("{name} with bit 0 of byte 16,002 at {bit}");
            let colour = identity_colour(&genome, WILD, 4).expect("wild version 4 is known");
            assert_eq!(
                identity_colour(&genome, DRAWN_HEADS, 2),
                Ok(colour),
                "{label}"
            );
            let mut changed = genome.clone();
            changed[16_000] ^= 0xff;
            changed[16_001] ^= 0xff;
            changed[16_002] ^= 0xfe;
            assert_eq!(
                identity_colour(&changed, DRAWN_HEADS, 2),
                Ok(colour),
                "{label}"
            );
            let version_1 = identity_colour(&genome, DRAWN_HEADS, 1).expect("version 1 is known");
            if bit == 0 {
                assert_eq!(colour, version_1, "{label}");
            } else {
                tog_differs |= colour != version_1;
            }
        }
    }
    assert!(
        tog_differs,
        "the TOG colour differs from today's for some reference genome"
    );
}

#[test]
fn classic_corpus_genomes_give_the_classic_body_colour() {
    let mut colours = BTreeSet::new();
    for (name, genome) in classic_genomes() {
        let tree = render_tree_for_bytes(&genome, CLASSIC, 2, Mood::Neutral)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let expected = classic_body_fill(&tree, &name);
        assert_eq!(identity_colour(&genome, CLASSIC, 2), Ok(expected), "{name}");
        colours.insert((expected.r, expected.g, expected.b));
    }
    assert!(
        colours.len() > 1,
        "the classic corpus draws bodies of more than one colour"
    );
}

#[test]
fn rows_are_refused_in_dispatch_order_with_the_tree_call_errors() {
    let wild = vec![0x5a; WILD_GENOME_BYTES];
    let classic = vec![0x5a; CLASSIC_GENOME_BYTES];

    // An unknown type is reported as such whatever its version and length.
    for genome in [&wild[..], &classic[..], &[][..]] {
        assert_eq!(
            identity_colour(genome, "creature.unknown", 0),
            Err(DispatchError::UnsupportedType {
                requested: "creature.unknown".to_owned()
            })
        );
    }
    // A known type at a version this build did not ship is reported as such
    // whatever the genome's length.
    for genome in [&wild[..], &classic[..], &[][..]] {
        assert_eq!(
            identity_colour(genome, WILD, 5),
            Err(DispatchError::UnsupportedVersion {
                avatar_type: WILD.to_owned(),
                requested: 5
            })
        );
        assert_eq!(
            identity_colour(genome, CLASSIC, 1),
            Err(DispatchError::UnsupportedVersion {
                avatar_type: CLASSIC.to_owned(),
                requested: 1
            })
        );
    }
    // Only a known type and version reaches the length check.
    assert_eq!(
        identity_colour(&classic, KNITTED_TOYS, 1),
        Err(DispatchError::GenomeLength {
            expected: WILD_GENOME_BYTES,
            actual: CLASSIC_GENOME_BYTES
        })
    );
    assert_eq!(
        identity_colour(&wild, CLASSIC, 2),
        Err(DispatchError::GenomeLength {
            expected: CLASSIC_GENOME_BYTES,
            actual: WILD_GENOME_BYTES
        })
    );

    // Across every combination, the call refuses exactly the rows the tree
    // call refuses, with the same error.
    let types = WILD_GENOME_ROWS
        .iter()
        .map(|&(avatar_type, _)| avatar_type)
        .chain([CLASSIC, "creature.unknown", "creature.wild "]);
    for avatar_type in types {
        for version in [0, 1, 2, 3, 4, 5, u32::MAX] {
            for length in [0, 1, 1_023, 1_024, 1_025, 16_383, 16_384, 16_385] {
                let genome = vec![0x5a; length];
                let label = format!("{avatar_type:?} version {version}, {length} bytes");
                let colour = identity_colour(&genome, avatar_type, version);
                match render_tree_for_bytes(&genome, avatar_type, version, Mood::Neutral) {
                    Ok(_) => assert!(colour.is_ok(), "{label}: {colour:?}"),
                    Err(error) => assert_eq!(colour, Err(error), "{label}"),
                }
            }
        }
    }
}
