//! Reaction hands and the anchors of an inflated creature.
//!
//! A gesture made with a hand uses, on each side, the first part the
//! type's priority list allows: each type names the kinds of part that may
//! serve as a hand, most wanted first, and lists its parts that may
//! ([`HandCandidate`]). The `hand.L` and `hand.R` anchors follow the same
//! choice, so a label or a held prop sits where the gesture is made.

use avatar_svg::wild::layout::Side;

use crate::mesh::Mesh;
use crate::model::{Anchor, Bone};

/// The extra height of `headTop` above the highest rest point, in model
/// units, as for the small robots.
pub const HEAD_TOP_CLEARANCE: f64 = 0.06;

/// Where a part that may serve as a hand lies across the creature, as the
/// viewer sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandSide {
    /// On the viewer's left, toward smaller canvas x.
    Left,
    /// On the viewer's right, toward larger canvas x.
    Right,
    /// On the mirror axis, such as a centred chain: it may serve either
    /// side.
    Centre,
}

impl From<Side> for HandSide {
    fn from(side: Side) -> Self {
        match side {
            Side::Left => Self::Left,
            Side::Right => Self::Right,
        }
    }
}

/// A part that may serve as a hand, with what its type calls it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandCandidate<K> {
    /// Its kind, as the type's priority list names kinds.
    pub kind: K,
    /// Where it lies across the creature.
    pub side: HandSide,
    /// The bone its hand anchor follows.
    pub bone: usize,
    /// Its tip at rest, in model space: where its hand anchor lies.
    pub tip: [f64; 3],
    /// An index the type gives it, to find its own part again.
    pub index: usize,
}

/// The index in `candidates` of the hand on `side`: of the first kind in
/// `priority` that some candidate on that side has, the first such
/// candidate in the order given. A candidate on the [`HandSide::Centre`]
/// serves either side. `None` when no kind in `priority` has one there, and
/// the creature makes the gesture with its body alone.
pub fn choose_hand<K: PartialEq>(
    priority: &[K],
    candidates: &[HandCandidate<K>],
    side: Side,
) -> Option<usize> {
    let side = HandSide::from(side);
    priority.iter().find_map(|kind| {
        candidates
            .iter()
            .position(|c| c.kind == *kind && (c.side == side || c.side == HandSide::Centre))
    })
}

/// The anchors of an inflated creature, in order: `ground` at the origin;
/// `headTop` on bone `head`, [`HEAD_TOP_CLEARANCE`] above the highest rest
/// point `top` (model y); `face` on bone `head` at the rest point `face`;
/// and `hand.L`, `hand.R` at the tip of each side's hand as
/// [`choose_hand`] picks it from `priority` and `candidates`, on the hand's
/// bone, absent with none. Offsets are from each bone's joint.
pub fn anchors<K: PartialEq>(
    bones: &[Bone],
    head: usize,
    top: f64,
    face: [f64; 3],
    priority: &[K],
    candidates: &[HandCandidate<K>],
) -> Vec<Anchor> {
    anchors_under(bones, head, [0.0, top], face, priority, candidates)
}

/// [`anchors`] of a creature whose head is not over the middle of its feet:
/// `headTop` stands over the point `top` (model x and y), its y the highest
/// rest point.
pub fn anchors_under<K: PartialEq>(
    bones: &[Bone],
    head: usize,
    top: [f64; 2],
    face: [f64; 3],
    priority: &[K],
    candidates: &[HandCandidate<K>],
) -> Vec<Anchor> {
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]].map(|v| v + 0.0);
    let joint = bones[head].joint;
    let mut out = vec![
        Anchor::new("ground", None, [0.0; 3]),
        Anchor::new(
            "headTop",
            Some(head),
            sub([top[0], top[1] + HEAD_TOP_CLEARANCE, 0.0], joint),
        ),
        Anchor::new("face", Some(head), sub(face, joint)),
    ];
    for (side, name) in [(Side::Left, "hand.L"), (Side::Right, "hand.R")] {
        if let Some(i) = choose_hand(priority, candidates, side) {
            let hand = &candidates[i];
            out.push(Anchor::new(
                name,
                Some(hand.bone),
                sub(hand.tip, bones[hand.bone].joint),
            ));
        }
    }
    out
}

/// A faceless creature's face point: of the vertices of `body` with the
/// smallest distance to the mirror axis (model x = 0), the one with the
/// largest rest z, ties going to the lower index.
pub fn faceless_face(body: &Mesh) -> [f64; 3] {
    let mut best = 0;
    for (i, p) in body.positions.iter().enumerate() {
        let q = body.positions[best];
        let (d, e) = (p[0].abs(), q[0].abs());
        if d < e || (d == e && p[2] > q[2]) {
            best = i;
        }
    }
    body.positions[best]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A type's hand kinds for these tests, most wanted first.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Kind {
        Arm,
        Ear,
        Chain,
    }

    const PRIORITY: [Kind; 3] = [Kind::Arm, Kind::Ear, Kind::Chain];

    fn candidate(kind: Kind, side: HandSide, index: usize) -> HandCandidate<Kind> {
        HandCandidate {
            kind,
            side,
            bone: index,
            tip: [0.0; 3],
            index,
        }
    }

    /// The first kind in the priority list that has a part on the side
    /// wins, whatever order the candidates come in; within a kind the first
    /// candidate given wins.
    #[test]
    fn the_priority_picks_the_primary_hand_before_a_fallback() {
        let candidates = [
            candidate(Kind::Ear, HandSide::Left, 0),
            candidate(Kind::Arm, HandSide::Left, 1),
            candidate(Kind::Arm, HandSide::Left, 2),
            candidate(Kind::Ear, HandSide::Right, 3),
        ];
        assert_eq!(choose_hand(&PRIORITY, &candidates, Side::Left), Some(1));
        // No arm on the right: the ear there is the fallback.
        assert_eq!(choose_hand(&PRIORITY, &candidates, Side::Right), Some(3));
    }

    /// A centred part serves either side, but only once no kind before it
    /// in the list has a part on that side.
    #[test]
    fn a_centred_part_serves_either_side() {
        let candidates = [
            candidate(Kind::Chain, HandSide::Centre, 0),
            candidate(Kind::Arm, HandSide::Right, 1),
        ];
        assert_eq!(choose_hand(&PRIORITY, &candidates, Side::Left), Some(0));
        assert_eq!(choose_hand(&PRIORITY, &candidates, Side::Right), Some(1));
    }

    /// With no part of a listed kind, there is no hand: a kind the list
    /// leaves out never serves.
    #[test]
    fn no_listed_kind_means_no_hand() {
        let candidates = [candidate(Kind::Chain, HandSide::Left, 0)];
        let arms_only = [Kind::Arm];
        assert_eq!(choose_hand(&arms_only, &candidates, Side::Left), None);
        assert_eq!(choose_hand(&PRIORITY, &[], Side::Right), None);
    }

    /// The hand anchors follow the chosen hand's bone and tip, and a side
    /// with no hand has no anchor.
    #[test]
    fn the_hand_anchors_follow_the_chosen_hands() {
        let bones = vec![
            Bone::new("head", None, [0.0, 1.0, 0.0]),
            Bone::new("arm", Some(0), [0.5, 0.5, 0.0]),
        ];
        let candidates = [HandCandidate {
            kind: Kind::Arm,
            side: HandSide::Right,
            bone: 1,
            tip: [0.75, 0.25, 0.125],
            index: 0,
        }];
        let anchors = anchors(&bones, 0, 2.0, [0.0, 1.5, 0.5], &PRIORITY, &candidates);
        let names: Vec<&str> = anchors.iter().map(|a| a.name).collect();
        assert_eq!(names, ["ground", "headTop", "face", "hand.R"]);
        let hand = &anchors[3];
        assert_eq!(hand.bone, Some(1));
        assert_eq!(hand.offset, [0.25, -0.25, 0.125]);
        assert_eq!(
            anchors[1].offset,
            [0.0, 2.0 + HEAD_TOP_CLEARANCE - 1.0, 0.0]
        );
        assert_eq!(anchors[2].offset, [0.0, 0.5, 0.5]);
    }
}
