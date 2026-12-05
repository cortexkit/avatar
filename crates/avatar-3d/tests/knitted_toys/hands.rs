//! The hand chain: each corpus genome's hands on the viewer's left and
//! right are as the committed table (`hands.tsv`) lists them, each with the
//! layout part that serves; the upper pair of four arms serves, never the
//! lower; and each hand's anchor follows its bone.

use avatar_3d::knitted_toys::{self, HandKind};
use avatar_3d::model::Model;
use avatar_knitted_toys::layout::{ArmKind, Layout, PartKind};

use crate::support::{cases, corpus_cases, models};

/// The committed table.
const TABLE: &str = include_str!("hands.tsv");

fn name(kind: Option<HandKind>) -> &'static str {
    match kind {
        Some(HandKind::Arm) => "arm",
        Some(HandKind::Ear) => "ear",
        Some(HandKind::Antenna) => "antenna",
        Some(HandKind::Sprout) => "sprout",
        Some(_) => "other",
        None => "none",
    }
}

/// A model's row of the table: its hands' kinds and parts, left then
/// right.
fn row(label: &str, layout: &Layout, model: &Model) -> String {
    let ext = knitted_toys::extension(model);
    let part = |slot: usize| {
        ext.hands[slot].map_or("-".to_owned(), |h| layout.parts()[h.part].name.clone())
    };
    format!(
        "{label}\t{}\t{}\t{}\t{}",
        name(ext.hands[0].map(|h| h.kind)),
        part(0),
        name(ext.hands[1].map(|h| h.kind)),
        part(1)
    )
}

#[test]
fn the_hand_chain_is_the_committed_table() {
    let rows: Vec<String> = corpus_cases()
        .map(|(case, model)| row(&case.label, &case.layout(), model))
        .collect();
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

/// Over every case: an arm serves first, then an ear, an antenna, a
/// sprout; the lower pair of four arms never serves; a side's hand lies on
/// that side or on the axis; and each hand's anchor follows its bone.
#[test]
fn the_chain_keeps_its_order_and_sides() {
    let mut no_hand = 0;
    for (case, model) in cases().iter().zip(models()) {
        let layout = case.layout();
        let ext = knitted_toys::extension(model);
        for (slot, anchor) in ["hand.L", "hand.R"].iter().enumerate() {
            match (&ext.hands[slot], model.anchor(anchor)) {
                (Some(h), Some(a)) => {
                    assert_eq!(a.bone, Some(h.bone), "{}", case.label);
                    let p = &layout.parts()[h.part];
                    assert_ne!(p.kind, PartKind::Arm(ArmKind::Four { lower: true }));
                    let wrong = if slot == 0 {
                        avatar_knitted_toys::layout::Side::Right
                    } else {
                        avatar_knitted_toys::layout::Side::Left
                    };
                    assert_ne!(p.side, wrong, "{} {}", case.label, p.name);
                    let has = |want: fn(PartKind) -> bool| {
                        layout
                            .parts()
                            .iter()
                            .any(|q| want(q.kind) && q.side != wrong)
                    };
                    match h.kind {
                        HandKind::Ear => assert!(
                            !has(
                                |k| matches!(k, PartKind::Arm(a) if a != ArmKind::Four { lower: true })
                            ),
                            "{}: an ear serves beside an arm",
                            case.label
                        ),
                        HandKind::Antenna | HandKind::Sprout => assert!(
                            !has(|k| matches!(k, PartKind::Arm(_) | PartKind::Ear(_))),
                            "{}: a crown part serves beside an arm or ear",
                            case.label
                        ),
                        _ => {}
                    }
                }
                (None, None) => no_hand += 1,
                other => panic!("{} {anchor}: {other:?}", case.label),
            }
        }
    }
    println!("sides gesturing with the body alone: {no_hand}");
}
