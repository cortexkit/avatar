//! The hand chain: each corpus genome's hands on the viewer's left and
//! right are as the committed table (`hands.tsv`) lists them, and so is a
//! probe genome whose welded arm lies along its body and is skipped.

use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::sprouts::{self, HandKind};
use avatar_sprouts::layout::Version;
use avatar_svg::wild::probe_genome;

use crate::support::corpus_cases;

/// A probe genome with a welded arm frozen to its body, which the chain
/// skips.
pub const FROZEN_SEED: u64 = 44;

/// The committed table.
const TABLE: &str = include_str!("hands.tsv");

fn name(kind: Option<HandKind>) -> &'static str {
    match kind {
        Some(HandKind::Arm) => "arm",
        Some(HandKind::Ear) => "ear",
        Some(HandKind::Leaf) => "leaf",
        Some(HandKind::Stem) => "stem",
        Some(_) => "other",
        None => "none",
    }
}

/// A model's row of the table: its hands' kinds, left then right, and the
/// welded shoots the chain skipped.
fn row(label: &str, model: &Model) -> String {
    let ext = sprouts::extension(model);
    let frozen = if ext.frozen.is_empty() {
        "-".to_owned()
    } else {
        ext.frozen
            .iter()
            .map(|s| format!("shoot {s}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    format!(
        "{label}\t{}\t{}\t{frozen}",
        name(ext.hands[0].map(|h| h.kind)),
        name(ext.hands[1].map(|h| h.kind))
    )
}

#[test]
fn the_hand_chain_is_the_committed_table() {
    let mut rows: Vec<String> = corpus_cases()
        .map(|(case, model)| row(&case.label, model))
        .collect();
    let genome = probe_genome(FROZEN_SEED);
    let frozen =
        sprouts::build_with(&genome, Version::V1, BuildOptions::untextured()).expect("builds");
    assert!(
        !sprouts::extension(&frozen).frozen.is_empty(),
        "the frozen-arm genome has a frozen welded arm"
    );
    rows.push(row(&format!("probe/{FROZEN_SEED}/V1"), &frozen));
    let committed: Vec<&str> = TABLE
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .collect();
    let computed: Vec<&str> = rows.iter().map(String::as_str).collect();
    assert_eq!(
        computed,
        committed,
        "the hand chain differs from hands.tsv; the computed table:\n{}",
        rows.join("\n")
    );
}

/// A frozen arm is never a hand (a leaf on it may be), and each hand's
/// anchor follows its bone.
#[test]
fn a_frozen_arm_is_never_a_hand() {
    let genome = probe_genome(FROZEN_SEED);
    let model =
        sprouts::build_with(&genome, Version::V1, BuildOptions::untextured()).expect("builds");
    let ext = sprouts::extension(&model);
    for hand in ext.hands.iter().flatten() {
        if matches!(hand.kind, HandKind::Arm | HandKind::Ear) {
            assert!(!ext.frozen.contains(&hand.shoot), "{hand:?}");
        }
    }
    for (slot, name) in ["hand.L", "hand.R"].iter().enumerate() {
        match (&ext.hands[slot], model.anchor(name)) {
            (Some(h), Some(a)) => assert_eq!(a.bone, Some(h.bone)),
            (None, None) => {}
            other => panic!("{name}: {other:?}"),
        }
    }
}
