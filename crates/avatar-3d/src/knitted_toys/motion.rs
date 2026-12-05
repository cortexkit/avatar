//! A knitted toy's motion: its mood postures, idle, reactions and status
//! loops, and its floor rule.
//!
//! Every mood keeps the rest posture: the 2D's mood poses (the arms', ears',
//! stalks' and tail's turns, a stacked head's turn and drop, a one-piece
//! toy's lean, squash and hop) are not mapped onto the bones yet, so the
//! face set alone changes with the mood.
//!
//! The reactions and status loops are those every gesturing type shares
//! ([`crate::gesture`]), with the trunk's turns split evenly between `body`
//! and `chest` and scaled, with the head's, by the gain `clamp(1.1 · H / W,
//! 0.3, 1)` of the 2D toy's height over its width, as Wild++'s are. A
//! gesture made with a hand uses the hand [`super::HANDS`] picks on its
//! side, turned at its root bone: an arm by the whole angle, an ear, an
//! antenna or a sprout by the share Wild's ears take
//! ([`crate::wild::EAR_HAND_SHARE`]).
//!
//! The idle breathes and shifts the weight on `body` and glances on `head`.
//! The floor rule is the planted one ([`crate::motion::planted`]), with a
//! chain for every arm, wing, ear, tail, arm tentacle, eye stalk and
//! antenna: the toy's parts that do not stand on the floor.

use avatar_small_robots::layout::Status;
use avatar_small_robots::MOODS;

use super::rig::HandKind;
use super::GENOME_LEN;
use crate::gesture::{elevation, Class, Gestures, Limb};
use crate::model::{Bone, Part};
use crate::motion::math::{clamp, V3};
use crate::motion::{Chain, FloorRule, Idle, MoodPose, Motion, MotionParams, PlantedFloor};

/// How far each of the trunk's scale factors may stray from 1 in a pose,
/// as for Wild ([`crate::wild::SQUASH_CAP`]).
pub const SQUASH_CAP: f64 = crate::wild::SQUASH_CAP;

/// A hand, as the gestures move it.
pub(super) struct RigLimb {
    pub kind: HandKind,
    /// −1 on the viewer's left, +1 on the right.
    pub side: f64,
    /// The sign of a turn about +z that raises it: its side, or 0 on the
    /// axis.
    pub raise: f64,
    /// Its bones from the root.
    pub bones: Vec<usize>,
    /// Its anchor at rest, in model space.
    pub tip: V3,
    /// 0 for the viewer's left hand, 1 for the right.
    pub slot: usize,
}

/// What a toy's motion is made from.
pub(super) struct Rig<'a> {
    pub genome: &'a [u8; GENOME_LEN],
    pub parts: &'a [Part],
    pub bones: &'a [Bone],
    /// The rest height in model units.
    pub height: f64,
    /// The 2D toy's height and width in model units.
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
    pub talks: bool,
}

/// The motion of the toy `rig` describes; see the module documentation.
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
            raise: l.raise,
            hand_share: if l.kind == HandKind::Arm {
                1.0
            } else {
                crate::wild::EAR_HAND_SHARE
            },
            elevation: if l.raise == 0.0 {
                0.0
            } else {
                elevation(rig.bones[l.bones[0]].joint, l.tip, l.raise)
            },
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
    };
    let moods = MOODS
        .iter()
        .map(|&mood| MoodPose {
            mood,
            offsets: Vec::new(),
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
            extra: Vec::new(),
        },
        moods,
        reactions: gestures.reactions(),
        loops: gestures.loops(),
        arms: Vec::new(),
        exhaust: None,
        floor: FloorRule::Planted(PlantedFloor::new(
            rig.parts, rig.bones, rig.body, SQUASH_CAP, chains,
        )),
        face: true,
        talks: rig.talks,
    }
}
