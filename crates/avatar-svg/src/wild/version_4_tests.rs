//! Version 4 of the wild generator draws version 3's creature in the colour
//! scheme its genome picks with bit 0 of byte 16,002, and waits with the
//! creature's own resting mouth instead of a small o. These tests check that
//! no other bit of bytes 16,000 to 16,002 changes a version 4 tree, that
//! versions 1 to 3 read none of those bytes, that a genome picking today's
//! colours draws the version 3 tree with that Waiting mouth, and that a
//! genome picking TOG draws the version 3 creature in the TOG colours with
//! that Waiting mouth.

use super::*;
use crate::Mood;

/// The twelve reference genomes of the wild corpus: the version 1 rows of
/// `vectors/wild/corpus.tsv`. Five of them have bit 0 of byte 16,002 set.
const CORPUS: [&str; 12] = [
    include_str!("../../../../vectors/wild/wild-port-0005.hex"),
    include_str!("../../../../vectors/wild/wild-port-0031.hex"),
    include_str!("../../../../vectors/wild/wild-port-0009.hex"),
    include_str!("../../../../vectors/wild/wild-port-0022.hex"),
    include_str!("../../../../vectors/wild/wild-port-0077.hex"),
    include_str!("../../../../vectors/wild/wild-port-0043.hex"),
    include_str!("../../../../vectors/wild/wild-port-0016.hex"),
    include_str!("../../../../vectors/wild/wild-port-0021.hex"),
    include_str!("../../../../vectors/wild/wild-port-0000.hex"),
    include_str!("../../../../vectors/wild/wild-port-0001.hex"),
    include_str!("../../../../vectors/wild/wild-port-0002.hex"),
    include_str!("../../../../vectors/wild/wild-port-0007.hex"),
];

/// How many probe genomes each test draws beside the corpus genomes.
const PROBES: u64 = 24;

fn hex_genome(hex: &str) -> [u8; GENOME_LEN] {
    let hex = hex.trim().as_bytes();
    assert_eq!(hex.len(), GENOME_LEN * 2);
    std::array::from_fn(|i| {
        u8::from_str_radix(std::str::from_utf8(&hex[i * 2..i * 2 + 2]).unwrap(), 16).unwrap()
    })
}

/// The corpus genomes, then the probe genomes.
fn genomes() -> Vec<[u8; GENOME_LEN]> {
    CORPUS
        .iter()
        .map(|hex| hex_genome(hex))
        .chain((0..PROBES).map(probe_genome))
        .collect()
}

/// `bytes` with bit 0 of byte 16,002 set to `bit`, and every other bit kept.
fn with_bit_0(bytes: &[u8; GENOME_LEN], bit: u8) -> [u8; GENOME_LEN] {
    let mut bytes = *bytes;
    bytes[16_002] = (bytes[16_002] & !1) | bit;
    bytes
}

/// The serialized tree, so that trees compare byte for byte.
fn json(tree: &RenderTree) -> String {
    crate::serialize_tree_json(tree)
}

fn tree(bytes: &[u8; GENOME_LEN], mood: Mood, generation: Generation) -> String {
    json(&render_tree(bytes, mood, generation))
}

/// Whether a primitive is part of the mouth: wild labels every mouth
/// primitive `wild-mouth-...`.
fn is_mouth(primitive: &Primitive) -> bool {
    primitive.label.starts_with("wild-mouth")
}

/// The tree version 4 draws of a creature whose version 3 trees `v3` gives:
/// the version 3 tree in every mood but Waiting. Its Waiting is version 3's
/// with the mouth the neutral tree draws in place of the small o.
fn as_version_4(mood: Mood, v3: impl Fn(Mood) -> RenderTree) -> RenderTree {
    let tree = v3(mood);
    if mood != Mood::Waiting {
        return tree;
    }
    let mut resting = Some(
        v3(Mood::Neutral)
            .primitives
            .into_iter()
            .filter(is_mouth)
            .collect::<Vec<_>>(),
    );
    let mut primitives = Vec::new();
    for primitive in tree.primitives {
        if !is_mouth(&primitive) {
            primitives.push(primitive);
        } else if let Some(mouth) = resting.take() {
            primitives.extend(mouth);
        }
    }
    RenderTree { primitives, ..tree }
}

/// Two copies of `bytes` with bytes 16,000 to 16,002 changed: one with
/// every bit of the three bytes flipped, and one with each byte raised by
/// one, wrapping. With `keep_bit_0`, bit 0 of byte 16,002 is left as it was
/// in both: that byte has only its other seven bits flipped, and is raised
/// by two.
fn changed_scheme_bytes(bytes: &[u8; GENOME_LEN], keep_bit_0: bool) -> [[u8; GENOME_LEN]; 2] {
    let (flip, step) = if keep_bit_0 { (0xfe, 2) } else { (0xff, 1) };
    let mut flipped = *bytes;
    flipped[16_000] ^= 0xff;
    flipped[16_001] ^= 0xff;
    flipped[16_002] ^= flip;
    let mut raised = *bytes;
    raised[16_000] = raised[16_000].wrapping_add(1);
    raised[16_001] = raised[16_001].wrapping_add(1);
    raised[16_002] = raised[16_002].wrapping_add(step);
    [flipped, raised]
}

#[test]
fn corpus_genomes_pick_both_schemes() {
    let picks: Vec<Scheme> = CORPUS
        .iter()
        .map(|hex| Scheme::of_genome(&hex_genome(hex)))
        .collect();
    let tog = picks.iter().filter(|&&pick| pick == Scheme::Tog).count();
    assert_eq!((tog, picks.len() - tog), (5, 7), "{picks:?}");
}

#[test]
fn version_4_reads_only_bit_0_of_bytes_16000_to_16002() {
    for (index, genome) in genomes().iter().enumerate() {
        for bit in [0, 1] {
            let base = with_bit_0(genome, bit);
            let changed = changed_scheme_bytes(&base, true);
            for copy in &changed {
                assert_ne!(copy[16_000..16_003], base[16_000..16_003]);
                assert_eq!(Scheme::of_genome(copy), Scheme::of_genome(&base));
            }
            for mood in mood::ALL {
                let expected = tree(&base, mood, Generation::V4);
                for copy in &changed {
                    assert_eq!(
                        tree(copy, mood, Generation::V4),
                        expected,
                        "genome {index}, bit 0 = {bit}, {mood:?}, bytes {:?}",
                        &copy[16_000..16_003]
                    );
                }
            }
        }
    }
}

#[test]
fn versions_1_to_3_read_none_of_bytes_16000_to_16002() {
    for (index, genome) in genomes().iter().enumerate() {
        let changed = changed_scheme_bytes(genome, false);
        // Both changes flip the bit that picks version 4's scheme.
        for copy in &changed {
            assert_ne!(Scheme::of_genome(copy), Scheme::of_genome(genome));
        }
        for generation in [Generation::V1, Generation::V2, Generation::V3] {
            for mood in mood::ALL {
                let expected = tree(genome, mood, generation);
                for copy in &changed {
                    assert_eq!(
                        tree(copy, mood, generation),
                        expected,
                        "genome {index}, {generation:?}, {mood:?}, bytes {:?}",
                        &copy[16_000..16_003]
                    );
                }
            }
        }
    }
}

#[test]
fn version_4_in_todays_colours_draws_version_3_waiting_with_the_resting_mouth() {
    for (index, genome) in genomes().iter().enumerate() {
        let today = with_bit_0(genome, 0);
        for mood in mood::ALL {
            let v4 = render_tree(&today, mood, Generation::V4);
            assert_eq!(v4.background, None, "genome {index}, {mood:?}");
            let expected = as_version_4(mood, |mood| render_tree(&today, mood, Generation::V3));
            assert_eq!(json(&v4), json(&expected), "genome {index}, {mood:?}");
        }
    }
}

/// Version 4's Waiting mouth is the creature's resting mouth, which for
/// most creatures is not version 3's small o: the tests above would pass
/// with no change at all if no reference genome drew a different mouth.
#[test]
fn version_4_changes_the_waiting_mouth_of_most_genomes() {
    let changed = genomes()
        .iter()
        .filter(|genome| {
            let today = with_bit_0(genome, 0);
            tree(&today, Mood::Waiting, Generation::V4)
                != tree(&today, Mood::Waiting, Generation::V3)
        })
        .count();
    assert!(changed * 2 > genomes().len(), "{changed} changed");
}

#[test]
fn version_4_in_tog_draws_the_version_3_creature_in_tog() {
    for (index, genome) in genomes().iter().enumerate() {
        let bytes = with_bit_0(genome, 1);
        let colours = tog::TogColour::from_hue_bytes(bytes[161], bytes[162]);
        for mood in mood::ALL {
            let case = format!("genome {index}, {mood:?}");
            let v4 = render_tree(&bytes, mood, Generation::V4);
            assert_eq!(v4.background, None, "{case}");
            // Version 3's drawing of the creature decoded in the TOG scheme,
            // with version 4's Waiting mouth.
            let creature = decode_genome_in(&bytes, Scheme::Tog);
            let expected = as_version_4(mood, |mood| RenderTree {
                canvas: 240,
                background: None,
                pixel_grid: None,
                primitives: draw_full(&creature, mood, 120.0, 120.0, Generation::V3),
            });
            assert_eq!(json(&v4), json(&expected), "{case}");
            let body = v4
                .primitives
                .iter()
                .find(|primitive| primitive.label == "wild-body")
                .expect("every wild tree draws a body");
            assert_eq!(
                body.paint,
                Paint::Solid {
                    color: colours.body
                },
                "{case}"
            );
            assert_ne!(json(&v4), tree(&bytes, mood, Generation::V3), "{case}");
        }
    }
}

#[test]
fn decoding_in_a_scheme_changes_only_the_colours() {
    for (index, genome) in genomes().iter().enumerate() {
        let reference = decode_genome(genome);
        let today = decode_genome_in(genome, Scheme::Today);
        assert!(today.tog.is_none(), "genome {index}");
        assert_eq!(
            (today.recipe, today.hue),
            (reference.recipe, reference.hue),
            "genome {index}"
        );
        let tog = decode_genome_in(genome, Scheme::Tog);
        let colours = tog::TogColour::from_hue_bytes(genome[161], genome[162]);
        assert_eq!(tog.tog, Some(colours), "genome {index}");
        assert_eq!(
            (tog.recipe, tog.hue),
            (usize::from(colours.recipe), colours.hue),
            "genome {index}"
        );
    }
}
