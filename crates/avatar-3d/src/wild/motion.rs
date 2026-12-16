//! A Wild creature's motion: its mood postures, idle, reactions and status
//! loops, and its floor rule.
//!
//! # Moods
//!
//! Each mood has a posture from [`POSTURES`] (pitch toward the viewer,
//! roll, vertical scale), carried by the trunk about the middle of its
//! base: the pitch and the roll split evenly between `body` (whose joint is
//! on the floor) and `chest`, so no one band of skin takes all the bend,
//! and the scale on `body`, keeping its volume. The roll is halved, since a
//! sideways roll lifts the far edges of a wide base. Over it the head
//! turns by [`MOOD_HEAD`], ears droop or prick by [`MOOD_EARS`] and side
//! limbs hang or lift by [`MOOD_SIDES`]. Version 5 draws Blocked as
//! worried waiting rather than anger, and takes a posture of its own for
//! it ([`BLOCKED_WAITS_POSTURE`]): a slight sag, the head turned a little
//! aside, the limbs close to rest.
//!
//! # Gain and caps
//!
//! Leans and head turns shear the skin between the planted base and the
//! head in proportion to the body's width over its height, so every trunk
//! and head turn, in postures, clips and the idle, is scaled by the gain
//! `clamp(1.1 · H / 2R, 0.3, 1)`, H the rest height and R half the larger
//! of the rest width and depth. The planted band is the bottom of the
//! body, from the floor up to a share `plant` of the height, whose skin
//! hands over from `root` to the trunk (see the `rig` module), so the base
//! stays on the floor. A reaction's or loop's trunk roll lifts a wide
//! base's far edge by about R times its angle just above that band, so it
//! is further scaled by `clamp(0.5 · plant · H / R / 10°, 0.3, 1)`: the
//! rolls are written for 10° and the lift stays under half the band.
//! Squash is capped in the pose by the floor rule: each of the trunk's
//! scale factors stays within [`SQUASH_CAP`] of 1.
//!
//! # Limbs and the hand
//!
//! A limb turns about z on its root bone, upward for a positive angle on
//! either side. A welded limb turns [`WELDED_AMP`] as far as a layered one,
//! [`WELDED_ROOT_SHARE`] of it at its root bone and the rest one bone out,
//! so the weld where it meets the body barely bends; its wave goes on its
//! last bone, since its middle bone is held by the lift. Reactions never
//! turn legs. A gesture made with a hand uses, on its side, a side limb,
//! else a lobe arm (turning [`LOBE_SHARE`] of the angle), else an ear or
//! sprout (pricked [`EAR_HAND_SHARE`] of the angle), the priority
//! [`HANDS`] passes to the choice every inflated type shares
//! ([`crate::inflated::choose_hand`]); a creature with none
//! on that side makes the gesture with its body alone. These are the limbs
//! the `hand.L` and `hand.R` anchors follow. One-sided gestures are made on
//! the camera's side, +x.

use avatar_svg::wild::layout::Side;
use avatar_svg::wild::GENOME_LEN;
use avatar_svg::Mood;

use super::rig::LimbKind;
use crate::inflated::{HandCandidate, HandSide};
use crate::model::{Bone, Part};
use crate::motion::math::{clamp, DEG, V3};
use crate::motion::{
    BoneOffset, Chain, FloorRule, Idle, IdleExtra, MoodPose, Motion, MotionParams, PlantedFloor,
    TrackPath,
};
use avatar_small_robots::layout::Status;
use avatar_small_robots::MOODS;

mod clips;

/// Each mood's posture: pitch toward the viewer and roll (a turn about +z,
/// which tips the top toward −x) in degrees, and the trunk's vertical
/// scale. Authored for Wild, as the 2D mood carries no posture: happy
/// stands tall and leans back a little, working leans into its work,
/// waiting tilts toward the viewer's camera, blocked and sad slump,
/// sleepy slumps and lolls.
pub const POSTURES: [(Mood, f64, f64, f64); 7] = [
    (Mood::Neutral, 0.0, 0.0, 1.0),
    (Mood::Working, 5.0, 0.0, 0.98),
    (Mood::Happy, -3.0, 0.0, 1.04),
    (Mood::Waiting, 2.0, -4.0, 1.0),
    (Mood::Blocked, 4.0, 0.0, 0.95),
    (Mood::Sad, 8.0, 0.0, 0.92),
    (Mood::Sleepy, 6.0, 6.0, 0.94),
];

/// Version 5's Blocked posture, in [`POSTURES`]' terms. Version 5 draws
/// Blocked as worried waiting rather than anger, so the creature only sags
/// a little, where earlier versions slump forward.
pub const BLOCKED_WAITS_POSTURE: (f64, f64, f64) = (2.0, 0.0, 0.97);

/// Version 5's Blocked head turn, in [`MOOD_HEAD`]'s terms: a small nod,
/// and a turn toward the viewer's right, where its 2D face glances.
pub const BLOCKED_WAITS_HEAD: V3 = [2.0, 5.0, 0.0];

/// Version 5's Blocked ear and side-limb turns, in [`MOOD_EARS`]' and
/// [`MOOD_SIDES`]' terms: the ears droop a little less, and the side
/// limbs hang a little, close to rest.
pub const BLOCKED_WAITS_LIMBS: (f64, f64) = (-4.0, -3.0);

/// Each mood's head turn in degrees about x, y and z.
pub const MOOD_HEAD: [(Mood, V3); 6] = [
    (Mood::Working, [5.0, 0.0, 0.0]),
    (Mood::Happy, [-4.0, 0.0, 0.0]),
    (Mood::Waiting, [-3.0, 6.0, -4.0]),
    (Mood::Blocked, [3.0, 0.0, 0.0]),
    (Mood::Sad, [7.0, 0.0, 0.0]),
    (Mood::Sleepy, [6.0, 0.0, 5.0]),
];

/// Each mood's ear turn in degrees: pricked when waiting, drooping when
/// blocked, sad or sleepy.
pub const MOOD_EARS: [(Mood, f64); 4] = [
    (Mood::Waiting, 5.0),
    (Mood::Blocked, -6.0),
    (Mood::Sad, -18.0),
    (Mood::Sleepy, -14.0),
];

/// Each mood's side-limb turn in degrees: lifted when happy or working,
/// hanging when blocked, sad or sleepy.
pub const MOOD_SIDES: [(Mood, f64); 5] = [
    (Mood::Happy, 12.0),
    (Mood::Working, 4.0),
    (Mood::Blocked, -6.0),
    (Mood::Sad, -10.0),
    (Mood::Sleepy, -6.0),
];

/// How far a welded limb turns, as a share of a layered limb's turn.
pub const WELDED_AMP: f64 = 0.45;

/// The share of a welded limb's root turn its root bone takes; the bone
/// one out takes the rest.
pub const WELDED_ROOT_SHARE: f64 = 0.15;

/// The share of a side limb's angle a lobe arm turns.
pub const LOBE_SHARE: f64 = 0.3;

/// The share of a side limb's lift an ear or sprout used as a hand takes.
pub const EAR_HAND_SHARE: f64 = 0.4;

/// How far each of the trunk's scale factors may stray from 1 in a pose.
pub const SQUASH_CAP: f64 = 0.15;

/// What a Wild creature may make a gesture with as a hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandKind {
    /// A side limb: an arm, wing or fin ([`LimbKind::Side`]).
    Side,
    /// A lobe arm: a bump of the body's outline on a side with no side
    /// limb.
    Lobe,
    /// An ear, antenna or sprout ([`LimbKind::Ear`]).
    Ear,
}

/// A Wild creature's hand priority on each side, most wanted first: a side
/// limb, else a lobe arm, else an ear or sprout. Legs never serve.
pub const HANDS: [HandKind; 3] = [HandKind::Side, HandKind::Lobe, HandKind::Ear];

/// Every limb and lobe arm that may serve as a hand: the side limbs and
/// ears of `limbs` in their order, each anchored at its tip on its last
/// bone, then the lobe arms of `lobes`, each on its one bone. Each
/// candidate's index is its place in `limbs` or `lobes`.
pub(super) fn hand_candidates(
    limbs: &[RigLimb],
    lobes: &[RigLobe],
) -> Vec<HandCandidate<HandKind>> {
    let limbs = limbs.iter().enumerate().filter_map(|(index, l)| {
        let kind = match l.kind {
            LimbKind::Side => HandKind::Side,
            LimbKind::Ear => HandKind::Ear,
            LimbKind::Leg => return None,
        };
        Some(HandCandidate {
            kind,
            side: HandSide::from(l.side),
            bone: l.bones[2],
            tip: l.tip,
            index,
        })
    });
    let lobes = lobes.iter().enumerate().map(|(index, l)| HandCandidate {
        kind: HandKind::Lobe,
        side: HandSide::from(l.side),
        bone: l.bone,
        tip: l.tip,
        index,
    });
    limbs.chain(lobes).collect()
}

/// The trunk bones.
#[derive(Clone, Copy)]
pub(super) struct TrunkBones {
    pub root: usize,
    pub body: usize,
    pub chest: usize,
    pub head: usize,
}

/// A limb with bones, as the motion uses it.
pub(super) struct RigLimb {
    pub side: Side,
    pub kind: LimbKind,
    pub welded: bool,
    pub bones: [usize; 3],
    /// Its tip at rest, in model space.
    pub tip: V3,
}

/// A lobe arm, as the motion uses it.
pub(super) struct RigLobe {
    pub side: Side,
    pub bone: usize,
    /// Its tip at rest, in model space.
    pub tip: V3,
}

/// What a Wild creature's motion is made from.
pub(super) struct Rig<'a> {
    pub genome: &'a [u8; GENOME_LEN],
    pub parts: &'a [Part],
    pub bones: &'a [Bone],
    /// The rest height in model units.
    pub height: f64,
    /// Half the larger of the rest width and depth, in model units.
    pub radius: f64,
    /// The planted band's share of the height.
    pub plant: f64,
    pub trunk: TrunkBones,
    /// The limbs with bones, in layout order.
    pub limbs: Vec<RigLimb>,
    pub lobes: Vec<RigLobe>,
    pub face: bool,
    pub talks: bool,
    /// Whether Blocked is worried waiting rather than anger, as version 5
    /// draws it: its posture is then [`BLOCKED_WAITS_POSTURE`],
    /// [`BLOCKED_WAITS_HEAD`] and [`BLOCKED_WAITS_LIMBS`], its blocked
    /// reaction a sigh and its blocked loop a held sag with a slow glance
    /// (`clips.rs`).
    pub blocked_waits: bool,
}

impl Rig<'_> {
    /// The trunk and head gain; see the module documentation.
    fn gain(&self) -> f64 {
        clamp(1.1 * self.height / (2.0 * self.radius), 0.3, 1.0)
    }

    /// The scale of a reaction's or loop's trunk roll; see the module
    /// documentation.
    fn roll_cap(&self) -> f64 {
        clamp(
            0.5 * self.plant * self.height / self.radius / (10.0 * DEG),
            0.3,
            1.0,
        )
    }
}

/// +1 for a limb on the viewer's right (+x), −1 on the left.
pub(super) fn sign(side: Side) -> f64 {
    match side {
        Side::Left => -1.0,
        Side::Right => 1.0,
    }
}

/// The motion of the creature `rig` describes; see the module
/// documentation.
pub(super) fn motion(rig: &Rig) -> Motion {
    let g = rig.gain();
    let params = MotionParams::new(rig.genome);
    let author = clips::Author::new(rig, g, rig.roll_cap(), params.lead);
    let moods = MOODS.iter().map(|&m| mood_pose(rig, &author, m)).collect();
    let chains = rig
        .limbs
        .iter()
        .map(|l| Chain::new(rig.parts, rig.bones, l.bones.to_vec(), l.tip))
        .chain(
            rig.lobes
                .iter()
                .map(|l| Chain::new(rig.parts, rig.bones, vec![l.bone], l.tip)),
        )
        .collect();
    Motion {
        params,
        height: rig.height,
        idle: idle(rig, g),
        moods,
        reactions: author.reactions(),
        loops: author.loops(),
        arms: Vec::new(),
        exhaust: None,
        floor: FloorRule::Planted(PlantedFloor::new(
            rig.parts,
            rig.bones,
            rig.trunk.body,
            SQUASH_CAP,
            chains,
        )),
        face: rig.face,
        talks: rig.talks,
    }
}

/// The idle: breathing and the weight shift on `body`, glances on `head`,
/// and ears and side limbs swaying on their root bones.
fn idle(rig: &Rig, g: f64) -> Idle {
    let mut extra = Vec::new();
    for (kind, amp, period, step, right) in [
        (LimbKind::Ear, 2.5, 3.1, 0.17, 0.5),
        (LimbKind::Side, 3.0, 4.3, 0.11, 0.25),
    ] {
        for (i, l) in rig.limbs.iter().filter(|l| l.kind == kind).enumerate() {
            let a = amp * sign(l.side) * if l.welded { WELDED_AMP } else { 1.0 };
            extra.push(IdleExtra {
                bone: l.bones[0],
                path: TrackPath::Rotation,
                amp: [0.0, 0.0, a],
                period,
                phase: step * i as f64 + if l.side == Side::Right { right } else { 0.0 },
                hover_only: false,
            });
        }
    }
    Idle {
        breathe_bone: rig.trunk.body,
        breathe_amp: 0.016,
        breathe_lift: 0.0,
        sway_bone: rig.trunk.body,
        sway_degrees: 1.2 * g,
        glance_bone: rig.trunk.head,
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

/// One mood's posture; see the module documentation.
fn mood_pose(rig: &Rig, author: &clips::Author, mood: Mood) -> MoodPose {
    let g = rig.gain();
    let t = rig.trunk;
    let waits = rig.blocked_waits && mood == Mood::Blocked;
    let (pitch, roll, sy) = if waits {
        BLOCKED_WAITS_POSTURE
    } else {
        let &(_, pitch, roll, sy) = POSTURES
            .iter()
            .find(|p| p.0 == mood)
            .expect("every mood has a posture");
        (pitch, roll, sy)
    };
    let mut offsets = Vec::new();
    if pitch != 0.0 || roll != 0.0 {
        let half = [pitch * g / 2.0, 0.0, roll * 0.5 * g / 2.0];
        offsets.push(turn(t.body, half));
        offsets.push(turn(t.chest, half));
    }
    if sy != 1.0 {
        let across = 1.0 / sy.sqrt() - 1.0;
        offsets.push(BoneOffset {
            bone: t.body,
            rotation: [0.0; 3],
            translation: [0.0; 3],
            scale: [across, sy - 1.0, across],
        });
    }
    let head = if waits {
        Some(BLOCKED_WAITS_HEAD)
    } else {
        MOOD_HEAD.iter().find(|h| h.0 == mood).map(|h| h.1)
    };
    if let Some(h) = head {
        offsets.push(turn(t.head, [h[0] * g, h[1] * g, h[2] * 0.5 * g]));
    }
    let limb_angle = |table: &[(Mood, f64)]| table.iter().find(|e| e.0 == mood).map(|e| e.1);
    for (kind, table, waiting) in [
        (LimbKind::Ear, &MOOD_EARS[..], BLOCKED_WAITS_LIMBS.0),
        (LimbKind::Side, &MOOD_SIDES[..], BLOCKED_WAITS_LIMBS.1),
    ] {
        let angle = if waits {
            Some(waiting)
        } else {
            limb_angle(table)
        };
        let Some(a) = angle else { continue };
        for l in rig.limbs.iter().filter(|l| l.kind == kind) {
            for (bone, v) in author.root_turn(l, [0.0, 0.0, a * sign(l.side)]) {
                offsets.push(turn(bone, v));
            }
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
