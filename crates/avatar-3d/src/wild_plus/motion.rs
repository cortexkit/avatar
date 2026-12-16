//! A Wild++ creature's motion: its mood postures, idle, reactions and
//! status loops, and its floor rule.
//!
//! # Moods
//!
//! Each mood carries the posture the 2D drawing gives it
//! ([`avatar_wild_plus::layout::Posture`]), scaled by the creature's temper
//! ([`avatar_wild_plus::layout::Temper`]), about the ground point under the
//! shifted axis, where `body`'s joint lies:
//!
//! - every part with bones turns at its root bone by the part's own mood
//!   turn ([`avatar_wild_plus::layout::AnatomyPart::turn`], degrees
//!   clockwise on the page, so a turn about −z), which already holds the
//!   mood's droop;
//! - the trunk scales on `body` by `sx = 1 + (squash₀ − 1)·temper.squash`
//!   across and in depth and `sy = (1 + (squash₁ − 1)·temper.squash)·(1 +
//!   lift·temper.squash / H)` up, H the rest height of the 2D drawing in
//!   canvas units, so the lift the drawing raises the body by stretches it
//!   instead and the base stays on the floor; the floor rule caps each
//!   factor as Wild's squash is ([`SQUASH_CAP`]);
//! - the trunk rolls on `body` by `tilt·temper.tilt·temper.side` degrees
//!   clockwise on the page.
//!
//! `root` moves only for hops.
//!
//! # Gestures
//!
//! The reactions and status loops are those every gesturing type shares
//! ([`crate::gesture`]), with the trunk's turns split evenly between
//! `body` and `chest` and scaled, with the head's, by the gain
//! `clamp(1.1 · H / W, 0.3, 1)` of the 2D drawing's height over its width,
//! as Wild's are; a reaction's trunk roll is further scaled by Wild's roll
//! cap, which keeps the lift of a wide base's far edge under half the
//! planted band: the bottom of the body, whose skin hands over from `root`
//! to the trunk so the base stays on the floor. A gesture made with a hand uses, on its
//! side, the part [`super::HANDS`] picks: a side limb turns by the whole
//! angle, an ear, antenna, eye stalk or sprout, or a part on the axis, by
//! [`CHAIN_HAND_SHARE`] of it.
//!
//! # Idle and floor
//!
//! The body breathes and shifts its weight, the head glances, the ears and
//! side limbs sway on their root bones and the tail sways about y on its
//! middle bone. The
//! floor rule is the planted one ([`crate::motion::planted`]), with a chain
//! for every part with bones.

use avatar_small_robots::layout::Status;
use avatar_small_robots::MOODS;
use avatar_svg::wild::GENOME_LEN;
use avatar_svg::Mood;

use super::rig::{HandKind, Role};
use crate::gesture::{elevation, Class, Gestures, Limb};
use crate::model::{Bone, Part};
use crate::motion::math::{clamp, DEG, V3};
use crate::motion::{
    BoneOffset, Chain, FloorRule, Idle, IdleExtra, MoodPose, Motion, MotionParams, PlantedFloor,
    TrackPath,
};

/// How far each of the trunk's scale factors may stray from 1 in a pose,
/// as for Wild ([`crate::wild::SQUASH_CAP`]).
pub const SQUASH_CAP: f64 = crate::wild::SQUASH_CAP;

/// The share of a side limb's angle an ear, antenna, eye stalk, sprout or
/// part on the axis turns when it serves as a hand, as Wild's ears do
/// ([`crate::wild::EAR_HAND_SHARE`]).
pub const CHAIN_HAND_SHARE: f64 = crate::wild::EAR_HAND_SHARE;

/// One mood's trunk posture, as [`Rig::postures`] holds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Posture {
    /// The scale across and in depth.
    pub sx: f64,
    /// The scale up.
    pub sy: f64,
    /// The roll in degrees clockwise on the page.
    pub roll: f64,
}

/// A part with bones, as the motion moves it.
pub(super) struct RigChain {
    pub role: Role,
    pub hand: Option<HandKind>,
    /// −1 on the viewer's left, +1 on the right, 0 on the axis.
    pub side: f64,
    /// Its bones from the root.
    pub bones: Vec<usize>,
    /// Its tip at rest, in model space.
    pub tip: V3,
    /// Its mood turns in `MOODS` order, degrees clockwise on the page.
    pub turns: [f64; 7],
}

/// What a Wild++ creature's motion is made from.
pub(super) struct Rig<'a> {
    pub genome: &'a [u8; GENOME_LEN],
    pub parts: &'a [Part],
    pub bones: &'a [Bone],
    /// The rest height in model units.
    pub height: f64,
    /// The 2D drawing's height above the ground cut and its width, body
    /// and parts, in model units: the build the gain and the idle's weight
    /// shift and glances are scaled by. They come from the 2D drawing, not
    /// the 3D meshes, so the depth bytes, which reshape the creature only
    /// in depth, change no idle value.
    pub drawn: [f64; 2],
    /// The planted band's share of the rest height: the bottom of the
    /// body, whose skin hands over from `root` to the trunk.
    pub plant: f64,
    pub root: usize,
    pub body: usize,
    pub chest: usize,
    pub head: usize,
    /// Every part with bones, in layout order.
    pub chains: Vec<RigChain>,
    /// The index in `chains` of the hand on the viewer's left, then right.
    pub hands: [Option<usize>; 2],
    /// Each mood's trunk posture, in `MOODS` order.
    pub postures: [Posture; 7],
    pub face: bool,
    pub talks: bool,
    /// For version 3, which draws Blocked as worried waiting rather than
    /// anger, the side, ±1 in x, its Blocked face glances to: the 2D temper's side;
    /// `None` for the earlier versions ([`Gestures::blocked_waits`]).
    pub blocked_waits: Option<f64>,
}

/// The posture of a mood from the 2D posture values: squash across and
/// up, lift in canvas units and tilt in degrees clockwise on the page; the
/// temper's squash, tilt and side; and the 2D drawing's rest height in
/// canvas units. See the module documentation.
pub(super) fn posture(
    squash: (f64, f64),
    lift: f64,
    tilt: f64,
    temper: [f64; 3],
    height: f64,
) -> Posture {
    let [t_squash, t_tilt, t_side] = temper;
    Posture {
        sx: 1.0 + (squash.0 - 1.0) * t_squash,
        sy: (1.0 + (squash.1 - 1.0) * t_squash) * (1.0 + lift * t_squash / height),
        roll: tilt * t_tilt * t_side,
    }
}

impl Rig<'_> {
    /// The trunk and head gain; see the module documentation.
    fn gain(&self) -> f64 {
        clamp(1.1 * self.drawn[0] / self.drawn[1], 0.3, 1.0)
    }

    /// Wild's roll cap: a reaction's trunk roll lifts a wide base's far
    /// edge by about half its width times the angle just above the planted
    /// band, so the rolls, written for 10°, are scaled to keep that lift
    /// under half the band.
    fn roll_cap(&self) -> f64 {
        let radius = 0.5 * self.drawn[1];
        clamp(
            0.5 * self.plant * self.drawn[0] / radius / (10.0 * DEG),
            0.3,
            1.0,
        )
    }

    /// Every part with bones as the gestures move it.
    fn limbs(&self) -> Vec<Limb> {
        self.chains
            .iter()
            .map(|c| {
                let class = match (c.role, c.hand) {
                    (Role::Tail, _) => Class::Tail,
                    (_, Some(HandKind::Side)) => Class::Side,
                    (_, Some(_)) => Class::Top,
                    _ => Class::Still,
                };
                let root = self.bones[c.bones[0]].joint;
                Limb {
                    class,
                    side: c.side,
                    bones: c.bones.clone(),
                    raise: c.side,
                    elevation: elevation(root, c.tip, c.side),
                    hand_share: if c.hand == Some(HandKind::Side) {
                        1.0
                    } else {
                        CHAIN_HAND_SHARE
                    },
                }
            })
            .collect()
    }
}

/// The motion of the creature `rig` describes; see the module
/// documentation.
pub(super) fn motion(rig: &Rig) -> Motion {
    let g = rig.gain();
    let params = MotionParams::new(rig.genome);
    let limbs = rig.limbs();
    let gestures = Gestures {
        height: rig.height,
        root: rig.root,
        squash: rig.body,
        trunk: vec![rig.body, rig.chest],
        head: rig.head,
        gain: g,
        roll: rig.roll_cap(),
        head_share: 1.0,
        lead: params.lead,
        limbs: &limbs,
        hands: rig.hands,
        blocked_waits: rig.blocked_waits,
    };
    let moods = MOODS
        .iter()
        .enumerate()
        .map(|(i, &mood)| mood_pose(rig, i, mood))
        .collect();
    let chains = rig
        .chains
        .iter()
        .map(|c| Chain::new(rig.parts, rig.bones, c.bones.clone(), c.tip))
        .collect();
    Motion {
        params,
        height: rig.height,
        idle: idle(rig, g),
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

/// The idle: breathing and the weight shift on `body`, glances on `head`,
/// the ears and side limbs swaying about z on their root bones and the
/// tail about y on its middle bone.
fn idle(rig: &Rig, g: f64) -> Idle {
    let mut extra = Vec::new();
    let sways = [
        (Some(HandKind::Chain), 2.5, 3.1, 0.17, 0.5),
        (Some(HandKind::Side), 3.0, 4.3, 0.11, 0.25),
    ];
    for (hand, amp, period, step, right) in sways {
        let swaying = rig
            .chains
            .iter()
            .filter(|c| c.hand == hand && c.side != 0.0);
        for (i, c) in swaying.enumerate() {
            extra.push(IdleExtra {
                bone: c.bones[0],
                path: TrackPath::Rotation,
                amp: [0.0, 0.0, amp * c.side],
                period,
                phase: step * i as f64 + if c.side > 0.0 { right } else { 0.0 },
                hover_only: false,
            });
        }
    }
    for c in rig.chains.iter().filter(|c| c.role == Role::Tail) {
        extra.push(IdleExtra {
            bone: c.bones[c.bones.len() / 2],
            path: TrackPath::Rotation,
            amp: [0.0, 4.0, 0.0],
            period: 2.9,
            phase: 0.0,
            hover_only: false,
        });
    }
    Idle {
        breathe_bone: rig.body,
        breathe_amp: 0.016,
        breathe_lift: 0.0,
        sway_bone: rig.body,
        sway_degrees: 1.2 * g,
        glance_bone: rig.head,
        glance_yaw: 8.0 * g,
        glance_pitch: 4.0 * g,
        extra,
    }
}

/// A rotation offset of `bone` by Euler angles in degrees.
fn turn(bone: usize, degrees: V3) -> BoneOffset {
    BoneOffset {
        bone,
        rotation: degrees.map(|d| d * DEG),
        translation: [0.0; 3],
        scale: [0.0; 3],
    }
}

/// The posture of `mood`, the `index`th of `MOODS`; see the module
/// documentation.
fn mood_pose(rig: &Rig, index: usize, mood: Mood) -> MoodPose {
    let p = rig.postures[index];
    let mut offsets = Vec::new();
    if p.roll != 0.0 || p.sx != 1.0 || p.sy != 1.0 {
        offsets.push(BoneOffset {
            bone: rig.body,
            rotation: [0.0, 0.0, -p.roll * DEG],
            translation: [0.0; 3],
            scale: [p.sx - 1.0, p.sy - 1.0, p.sx - 1.0],
        });
    }
    for c in &rig.chains {
        let a = c.turns[index];
        if a != 0.0 {
            offsets.push(turn(c.bones[0], [0.0, 0.0, -a]));
        }
    }
    MoodPose {
        mood,
        offsets,
        status: Status::Off,
        leds: [Status::Off; 4],
        lit: false,
        rays: false,
        thrust: 0.0,
        landed: true,
        entry: None,
    }
}
