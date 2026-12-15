//! Version 5 of the wild generator draws version 4's creature in every mood
//! but Blocked, which it draws as worried waiting instead of anger. These
//! tests check that version 5's tree is version 4's byte for byte in the six
//! other moods, that its Blocked tree differs, and that the difference is
//! confined to the face's mood layers: the lids, the brows and where the
//! pupils look.

use super::*;
use crate::Mood;

/// The twelve reference genomes of the wild corpus: the version 1 rows of
/// `vectors/wild/corpus.tsv`, five of which pick the TOG colours.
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

/// The serialized tree, so that trees compare byte for byte.
fn tree(bytes: &[u8; GENOME_LEN], mood: Mood, generation: Generation) -> String {
    crate::serialize_tree_json(&render_tree(bytes, mood, generation))
}

/// Whether a primitive is one of the face layers version 5's Blocked mood
/// redraws: a mood lid, a brow, or a pupil or its highlight.
fn is_blocked_layer(primitive: &Primitive) -> bool {
    primitive.label.starts_with("wild-mood-lid-")
        || primitive.label == "wild-mood-brow"
        || primitive.label == "wild-eye-pupil"
        || primitive.label == "wild-eye-highlight"
}

#[test]
fn version_5_draws_version_4_in_every_mood_but_blocked() {
    for (index, genome) in genomes().iter().enumerate() {
        for mood in mood::ALL {
            if mood == Mood::Blocked {
                continue;
            }
            assert_eq!(
                tree(genome, mood, Generation::V5),
                tree(genome, mood, Generation::V4),
                "genome {index}, {mood:?}"
            );
        }
    }
}

#[test]
fn version_5_redraws_only_the_blocked_lids_brows_and_pupils() {
    for (index, genome) in genomes().iter().enumerate() {
        let v4 = render_tree(genome, Mood::Blocked, Generation::V4);
        let v5 = render_tree(genome, Mood::Blocked, Generation::V5);
        assert_ne!(
            crate::serialize_tree_json(&v5),
            crate::serialize_tree_json(&v4),
            "genome {index}"
        );
        let rest = |tree: &RenderTree| {
            tree.primitives
                .iter()
                .filter(|primitive| !is_blocked_layer(primitive))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(rest(&v5), rest(&v4), "genome {index}");
        let labels = |tree: &RenderTree| {
            tree.primitives
                .iter()
                .map(|primitive| primitive.label.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(&v5), labels(&v4), "genome {index}");
    }
}

/// Version 5's Blocked brows are worried: each brow's inner end, nearer the
/// face's axis, sits higher on the canvas than its outer end, where version
/// 4's knit brows put it lower.
#[test]
fn version_5_blocked_brows_raise_their_inner_ends() {
    fn ends(primitive: &Primitive) -> ((i64, i64), (i64, i64)) {
        let crate::Shape::Path { segments, .. } = &primitive.shape else {
            panic!("a brow is a path");
        };
        let point = |segment: &crate::Segment| match *segment {
            crate::Segment::MoveTo { x, y } | crate::Segment::LineTo { x, y } => (x, y),
            _ => panic!("a brow is one straight line"),
        };
        (point(&segments[0]), point(&segments[1]))
    }
    let mut brows_seen = 0;
    for (index, genome) in genomes().iter().enumerate() {
        for (generation, inner_higher) in [(Generation::V4, false), (Generation::V5, true)] {
            let drawn = render_tree(genome, Mood::Blocked, generation);
            for brow in drawn
                .primitives
                .iter()
                .filter(|primitive| primitive.label == "wild-mood-brow")
            {
                let ((_, inner_y), (_, outer_y)) = ends(brow);
                assert_eq!(
                    inner_y < outer_y,
                    inner_higher,
                    "genome {index}, {generation:?}"
                );
                brows_seen += 1;
            }
        }
    }
    assert!(brows_seen > 0, "no genome drew a Blocked brow");
}
