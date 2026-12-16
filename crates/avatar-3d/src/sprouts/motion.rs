//! A Sprout's motion: its mood postures, idle, reactions and status loops,
//! and its floor rule.
//!
//! Each mood carries the 2D's posture for it (`sprouts/moods.rs`): the
//! body's shift, lift, tilt and squash on `body`, with `root` and the
//! support spans it carries at rest; the shoots' headings, the blades'
//! length and width, the leaflets' opening, the needles' spread, the
//! croziers' coil, the blooms' opening and closing through their petal
//! hinges, and the coat's bristle. The face set swaps on its own blink as
//! for every type; the front marks' texture belongs to the face set and
//! swaps with it. A mood change blends the postures, so the blooms open and
//! close as the posture blends, independently of the face swap.
//!
//! The reactions and status loops are those every gesturing type shares
//! ([`crate::gesture`]), with the trunk's turns split evenly between
//! `body` and `chest` and scaled, with the head's, by the gain
//! `clamp(1.1 · H / W, 0.3, 1)` of the 2D drawing's height over its width,
//! as Wild++'s are. A gesture made with a hand uses the hand
//! [`super::HANDS`] picks on its side, turned at its root bone by its share
//! of the angle: a welded arm or ear by [`super::WELDED_HAND_SHARE`].
//!
//! The idle breathes and shifts the weight on `body`, glances on `head`
//! and sends a breeze through the stems and leaves (`sprouts/moods.rs`).
//! The floor rule is the planted one ([`crate::motion::planted`]),
//! with a chain for every stem, welded axis and flower stalk and every
//! leaf, crozier and tendril.

use avatar_small_robots::layout::Status;
use avatar_small_robots::MOODS;
use avatar_sprouts::GENOME_LEN;

use super::hands::HandKind;
use crate::gesture::{elevation, Class, Gestures, Limb};
use crate::model::{Bone, Part};
use crate::motion::math::{clamp, V3};
use crate::motion::{
    BoneOffset, Chain, FloorRule, Idle, IdleExtra, MoodPose, Motion, MotionParams, PlantedFloor,
};

/// How far each of the trunk's scale factors may stray from 1 in a pose,
/// as for Wild ([`crate::wild::SQUASH_CAP`]).
pub const SQUASH_CAP: f64 = crate::wild::SQUASH_CAP;

/// A hand, as the gestures move it.
pub(super) struct RigLimb {
    pub kind: HandKind,
    /// −1 on the viewer's left, +1 on the right.
    pub side: f64,
    /// Its bones from the root.
    pub bones: Vec<usize>,
    /// Its anchor at rest, in model space.
    pub tip: V3,
    /// The share of a gesture's angle it turns.
    pub share: f64,
    /// 0 for the viewer's left hand, 1 for the right.
    pub slot: usize,
}

/// What a Sprout's motion is made from.
pub(super) struct Rig<'a> {
    pub genome: &'a [u8; GENOME_LEN],
    pub parts: &'a [Part],
    pub bones: &'a [Bone],
    /// The rest height in model units.
    pub height: f64,
    /// The 2D drawing's height and width in model units.
    pub drawn: [f64; 2],
    pub root: usize,
    pub body: usize,
    pub chest: usize,
    pub head: usize,
    /// The hands.
    pub limbs: Vec<RigLimb>,
    /// The floor chains: each chain's bones from its root, and its tip at
    /// rest in model space.
    pub chains: Vec<(Vec<usize>, V3)>,
    /// Each mood's bone offsets, in `MOODS` order.
    pub moods: Vec<Vec<BoneOffset>>,
    /// The idle's breeze through the stems and leaves.
    pub breeze: Vec<IdleExtra>,
    pub face: bool,
    pub talks: bool,
    /// For version 3, which draws Blocked as worried waiting rather than
    /// anger, the side, ±1 in x, its Blocked face glances to, the sign of its Blocked gaze;
    /// `None` for the earlier versions ([`Gestures::blocked_waits`]).
    pub blocked_waits: Option<f64>,
}

/// The motion of the creature `rig` describes; see the module
/// documentation.
pub(super) fn motion(rig: &Rig) -> Motion {
    let gain = clamp(1.1 * rig.drawn[0] / rig.drawn[1], 0.3, 1.0);
    let params = MotionParams::new(rig.genome);
    let limbs: Vec<Limb> = rig
        .limbs
        .iter()
        .map(|l| Limb {
            class: if l.kind == HandKind::Arm {
                Class::Side
            } else {
                Class::Top
            },
            side: l.side,
            bones: l.bones.clone(),
            raise: l.side,
            hand_share: l.share,
            elevation: elevation(rig.bones[l.bones[0]].joint, l.tip, l.side),
        })
        .collect();
    let mut hands = [None, None];
    for (i, l) in rig.limbs.iter().enumerate() {
        hands[l.slot] = Some(i);
    }
    let gestures = Gestures {
        height: rig.height,
        root: rig.root,
        squash: rig.body,
        trunk: vec![rig.body, rig.chest],
        head: rig.head,
        gain,
        roll: 1.0,
        head_share: 1.0,
        lead: params.lead,
        limbs: &limbs,
        hands,
        blocked_waits: rig.blocked_waits,
    };
    let moods = MOODS
        .iter()
        .zip(&rig.moods)
        .map(|(&mood, offsets)| MoodPose {
            mood,
            offsets: offsets.clone(),
            status: Status::Off,
            leds: [Status::Off; 4],
            lit: false,
            rays: false,
            thrust: 0.0,
            landed: true,
            entry: None,
        })
        .collect();
    let chains = rig
        .chains
        .iter()
        .filter(|(bones, tip)| {
            let j = rig.bones[bones[0]].joint;
            let d = [tip[0] - j[0], tip[1] - j[1], tip[2] - j[2]];
            d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > 1e-12
        })
        .map(|(bones, tip)| Chain::new(rig.parts, rig.bones, bones.clone(), *tip))
        .collect();
    Motion {
        params,
        height: rig.height,
        idle: Idle {
            breathe_bone: rig.body,
            breathe_amp: 0.016,
            breathe_lift: 0.0,
            sway_bone: rig.body,
            sway_degrees: 1.2 * gain,
            glance_bone: rig.head,
            glance_yaw: 8.0 * gain,
            glance_pitch: 4.0 * gain,
            extra: rig.breeze.clone(),
        },
        moods,
        reactions: gestures.reactions(),
        loops: gestures.loops(),
        arms: Vec::new(),
        exhaust: None,
        floor: FloorRule::Planted(PlantedFloor::new(
            rig.parts, rig.bones, rig.body, SQUASH_CAP, chains,
        )),
        face: rig.face,
        talks: rig.talks,
    }
}
