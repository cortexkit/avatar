//! The skeleton, the record of which layout part each model part was built
//! from, and the anchors and hands.

use avatar_3d::model::{Anchor, Model};
use avatar_3d::wild_plus::{self, HandKind, Role, HANDS};
use avatar_wild_plus::layout::{Geometry, Side};

use crate::support::{cases, models};

/// The bones are `root`, `body`, `chest` and `head`, then each part's: a
/// chain's `limb.<pair>.<L|R|C>.0` to `.2`, its letter its side as the
/// viewer sees it, the tail's `tail.0` to `tail.2` and the crest's `crest`.
/// There are no lobe arms, and a part no mood turns, or one drawn over the
/// body, has no bones.
#[test]
fn the_bones_are_named_by_the_parts_they_move() {
    for (case, model) in cases().iter().zip(models()) {
        let layout = case.layout();
        let names: Vec<&str> = model.bones.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(
            names[..4],
            ["root", "body", "chest", "head"],
            "{}",
            case.label
        );
        assert!(
            names.iter().all(|n| !n.starts_with("lobe")),
            "{}",
            case.label
        );
        let ext = wild_plus::extension(model);
        let mut owned = 4;
        for chain in &ext.chains {
            let part = &layout.parts()[chain.layout];
            let bones: Vec<&str> = chain.bones.iter().map(|&b| names[b]).collect();
            owned += bones.len();
            let want: Vec<String> = match chain.role {
                Role::Chain => {
                    let letter = match part.side {
                        Side::Centre => "C",
                        _ if chain.left => "L",
                        _ => "R",
                    };
                    (0..3)
                        .map(|k| format!("limb.{}.{letter}.{k}", part.pair))
                        .collect()
                }
                Role::Tail => (0..3).map(|k| format!("tail.{k}")).collect(),
                Role::Crest => vec!["crest".to_owned()],
                _ => Vec::new(),
            };
            assert_eq!(bones, want, "{} part {}", case.label, chain.layout);
            if chain.role == Role::Chain {
                assert!(wild_plus::turns(part), "{}", case.label);
            }
            // A chain's side is its root's, as the viewer sees it.
            if part.side != Side::Centre {
                assert_eq!(chain.left, part.root.0 < layout.axis_x(), "{}", case.label);
            }
        }
        assert_eq!(owned, names.len(), "{}: every bone is a part's", case.label);
    }
}

/// Every model part but the body records the layout part it was built
/// from; the records cover every layout part that has a shape to build
/// (every shape but a glow), and each part's built model parts record it.
#[test]
fn every_layout_part_is_recorded() {
    let mut empty = Vec::new();
    let mut left_out = Vec::new();
    for (case, model) in cases().iter().zip(models()) {
        let layout = case.layout();
        let ext = wild_plus::extension(model);
        assert_eq!(ext.part_of.len(), model.parts.len(), "{}", case.label);
        assert_eq!(ext.part_of[0], None, "{}", case.label);
        assert!(
            ext.part_of[1..].iter().all(Option::is_some),
            "{}",
            case.label
        );
        assert_eq!(ext.chains.len(), layout.parts().len(), "{}", case.label);
        for (i, part) in layout.parts().iter().enumerate() {
            let recorded = ext.part_of.contains(&Some(i));
            let buildable = part
                .shapes
                .iter()
                .any(|s| !matches!(s.geometry, Geometry::Glow { .. }));
            if buildable {
                assert!(recorded, "{} part {i} {} is built", case.label, part.kind);
            } else {
                assert!(!recorded);
                empty.push(format!("{} part {i} {}", case.label, part.kind));
            }
            assert_eq!(ext.chains[i].layout, i);
            for &p in &ext.chains[i].parts {
                assert_eq!(ext.part_of[p], Some(i), "{}", case.label);
            }
            let shapes = part
                .shapes
                .iter()
                .filter(|s| !matches!(s.geometry, Geometry::Glow { .. }))
                .count();
            let built = ext.chains[i].parts.len() - usize::from(part.stalk_eye.is_some());
            if built < shapes {
                left_out.push(format!(
                    "{} part {i} {}: {} of {shapes}",
                    case.label,
                    part.kind,
                    shapes - built
                ));
            }
        }
    }
    println!("layout parts with nothing to build: {empty:#?}");
    println!("shapes left out (below the floor, or over the body where it does not reach): {left_out:#?}");
}

/// The hand on each side the priority picks: a side limb, else an ear,
/// antenna, stalk or sprout on that side, else a part on the axis with
/// bones, else none; its tip carries the side's hand anchor.
fn expected_hand(model: &Model, left: bool) -> Option<usize> {
    let ext = wild_plus::extension(model);
    HANDS.iter().find_map(|kind| {
        ext.chains.iter().find_map(|c| {
            let on_side = *kind == HandKind::Centre || c.left == left;
            (c.hand == Some(*kind) && on_side).then(|| c.bones[2])
        })
    })
}

/// The anchors are `ground`, `headTop` and `face`, then a hand anchor on
/// each side with a hand, on the bone of the hand the priority picks; over
/// the cases, hands of each kind and creatures with no hand on a side are
/// all seen.
#[test]
fn the_hand_anchors_follow_the_priority() {
    let mut kinds = [0; 4];
    for (case, model) in cases().iter().zip(models()) {
        let names: Vec<&str> = model.anchors.iter().map(|a| a.name).collect();
        assert_eq!(names[..3], ["ground", "headTop", "face"], "{}", case.label);
        assert_eq!(model.anchors[0], Anchor::new("ground", None, [0.0; 3]));
        for (left, name) in [(true, "hand.L"), (false, "hand.R")] {
            let want = expected_hand(model, left);
            assert_eq!(
                model.anchor(name).and_then(|a| a.bone),
                want,
                "{} {name}",
                case.label
            );
            let ext = wild_plus::extension(model);
            let kind = want.and_then(|b| ext.chains.iter().find(|c| c.bones.get(2) == Some(&b)));
            let slot = match kind.and_then(|c| c.hand) {
                Some(HandKind::Side) => 0,
                Some(HandKind::Chain) => 1,
                Some(HandKind::Centre) => 2,
                _ => 3,
            };
            kinds[slot] += 1;
        }
    }
    println!(
        "hands: side limb {}, ear or chain {}, centred {}, none {}",
        kinds[0], kinds[1], kinds[2], kinds[3]
    );
    assert!(kinds[0] > 0 && kinds[1] > 0 && kinds[3] > 0, "{kinds:?}");
}

/// A centred part with bones of its own serves either side as the last
/// hand before none: after a side limb or an ear-like part on that side.
/// The shipped 2D type builds no centred part but its crest, which is no
/// hand, so this is checked on the priority itself.
#[test]
fn a_centred_chain_is_the_last_hand_before_none() {
    use avatar_3d::inflated::{choose_hand, HandCandidate, HandSide};
    use avatar_svg::wild::layout::Side as Across;
    let candidate = |kind, side| HandCandidate {
        kind,
        side,
        bone: 0,
        tip: [0.0; 3],
        index: 0,
    };
    let centre = candidate(HandKind::Centre, HandSide::Centre);
    let ear = candidate(HandKind::Chain, HandSide::Left);
    let arm = candidate(HandKind::Side, HandSide::Right);
    let all = [centre, ear, arm];
    assert_eq!(choose_hand(&HANDS, &all, Across::Left), Some(1));
    assert_eq!(choose_hand(&HANDS, &all, Across::Right), Some(2));
    assert_eq!(choose_hand(&HANDS, &[centre], Across::Left), Some(0));
    assert_eq!(choose_hand(&HANDS, &[centre], Across::Right), Some(0));
    assert_eq!(choose_hand(&HANDS, &[ear], Across::Right), None);
    let centred: Vec<&str> = cases()
        .iter()
        .zip(models())
        .filter(|(_, m)| {
            wild_plus::extension(m)
                .chains
                .iter()
                .any(|c| c.hand == Some(HandKind::Centre))
        })
        .map(|(c, _)| c.label.as_str())
        .collect();
    println!("cases with a centred chain hand: {centred:?}");
}
