//! A knitted toy's mood postures, its happy hop and the follow-through its
//! idle gives its soft parts.
//!
//! # Moods
//!
//! Each mood takes the 2D's pose values for it
//! ([`avatar_knitted_toys::layout::Joint::pose`]), with the small turns out
//! of the drawing's plane the 3D adds ([`POSE3D`]):
//!
//! - each arm, ear, eye stalk and tail turns at its root bone by its
//!   joint's turn (degrees clockwise on the page, so about −z); an arm (not
//!   a wing) reaches forward and an ear leans back by the mood's [`POSE3D`]
//!   angles, about the line in the drawing's plane across the part, so its
//!   tip comes toward the viewer or goes back (Blocked takes
//!   [`BLOCKED_WAITS_POSE3D`] in place of its row from version 3 on);
//! - a stacked head turns about its neck by the head joint's turn, drops by
//!   its shift and nods forward by the mood's [`POSE3D`] nod;
//! - the whole toy leans by the root joint's turn and is scaled by its
//!   scale on `body`, about the middle of its base where `body`'s joint
//!   lies; a one-piece toy also pitches by [`ONE_PIECE_NOD`] of the mood's
//!   nod. `root`, which carries the feet, the leg contact spans and a
//!   one-piece toy's base, never moves in a mood.
//!
//! The root joint's lift, the happy toy's hop, is not held: entering a mood
//! that lifts the toy plays a hop ([`HOP`]) as high as the 2D lifts it, and
//! the toy lands back on the floor.
//!
//! # Follow-through
//!
//! The idle sways each ear, arm, tail, antenna and sprout on its root bone,
//! and each further bone of a soft part (an ear, an arm or a knitted tail)
//! sways after the one before it, [`FOLLOW_LAG`] of a cycle later and
//! [`FOLLOW_SHARE`] as far, so the part bends as it swings.

use avatar_knitted_toys::layout::{ArmKind, CrownKind, Layout, PartKind, Plan, Version};
use avatar_small_robots::MOODS;
use avatar_svg::Mood;

use super::SCALE;
use crate::motion::math::{q_from_axis_angle, q_from_euler, q_mul, q_to_euler, DEG, V3};
use crate::motion::{BoneOffset, IdleExtra, TrackPath};

/// The turns out of the drawing's plane the 3D adds to each mood, in
/// degrees, in `MOODS` order: a stacked head's nod forward, an ear's lean
/// back and an arm's reach forward.
pub const POSE3D: [[f64; 3]; 7] = [
    [0.0, 0.0, 0.0],
    [5.0, -4.0, 16.0],
    [-6.0, -10.0, 4.0],
    [-3.0, 4.0, 0.0],
    [2.0, 22.0, 6.0],
    [9.0, 14.0, -2.0],
    [10.0, 10.0, -2.0],
];

/// The Blocked turns of versions 3 and 4, in [`POSE3D`]'s terms. They draw
/// Blocked as worried waiting rather than anger, so a stacked head bows a
/// little more, the ears lean back only a little where earlier versions
/// pin them back, and the arms stay in the drawing's plane rather than
/// reaching forward.
pub const BLOCKED_WAITS_POSE3D: [f64; 3] = [4.0, 6.0, 0.0];

/// The turns out of the drawing's plane the 3D adds to `mood` at
/// `version`, as [`POSE3D`] gives them: its row, but
/// [`BLOCKED_WAITS_POSE3D`] for version 3's and 4's Blocked.
pub fn pose3d(mood: Mood, version: Version) -> [f64; 3] {
    if mood == Mood::Blocked && matches!(version, Version::V3 | Version::V4) {
        return BLOCKED_WAITS_POSE3D;
    }
    let index = MOODS
        .iter()
        .position(|&m| m == mood)
        .expect("every mood is listed");
    POSE3D[index]
}

/// The share of a mood's nod a one-piece toy pitches by.
pub const ONE_PIECE_NOD: f64 = 0.45;

/// The hop a mood that lifts the toy plays on entering it: seconds, and the
/// root's rise as a share of the 2D's lift, with a crouch before it.
pub const HOP: [(f64, f64); 5] = [
    (0.0, 0.0),
    (0.08, 0.0),
    (0.22, 1.0),
    (0.38, 0.0),
    (0.5, 0.0),
];

/// How much of a cycle each further bone of a soft part sways after the
/// bone before it.
pub const FOLLOW_LAG: f64 = 0.08;

/// How far each further bone of a soft part sways, as a share of the bone
/// before it.
pub const FOLLOW_SHARE: f64 = 0.6;

/// A sewn-on part with bones, as the moods turn it.
pub(super) struct MoodPart {
    pub kind: PartKind,
    /// Its joint's name in the 2D's rig.
    pub joint: &'static str,
    /// Its bones from its root.
    pub bones: Vec<usize>,
    /// Its spine's first and last point at rest, in model space.
    pub from: V3,
    pub to: V3,
    /// −1 on the viewer's left, +1 on the right, 0 on the axis.
    pub side: f64,
}

/// What the mood postures are worked out from.
pub(super) struct Input<'a> {
    pub layout: &'a Layout,
    pub parts: &'a [MoodPart],
    pub body: usize,
    pub head: usize,
}

/// One mood's posture: its bone offsets, and how high, in model units, the
/// hop entering it rises (0 for none).
pub(super) struct Posture {
    pub offsets: Vec<BoneOffset>,
    pub hop: f64,
}

/// The unit line in the drawing's plane across a part from `from` to `to`
/// about which a positive turn brings its tip toward the viewer.
fn across(from: V3, to: V3) -> Option<V3> {
    let d = [to[0] - from[0], to[1] - from[1]];
    let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
    (l > 0.0).then(|| [d[1] / l, -d[0] / l, 0.0])
}

/// A turn by Euler angles in radians.
fn turn(bone: usize, rotation: V3) -> BoneOffset {
    BoneOffset {
        bone,
        rotation: rotation.map(|v| v + 0.0),
        translation: [0.0; 3],
        scale: [0.0; 3],
    }
}

/// The postures of every mood, in `MOODS` order; see the module
/// documentation.
pub(super) fn postures(input: &Input) -> Vec<Posture> {
    let layout = input.layout;
    let stacked = layout.plan() == Plan::Stacked;
    let pose = |name: &str, mood: Mood| {
        layout
            .joint_named(name)
            .map(|j| layout.joints()[j].pose(mood))
    };
    MOODS
        .iter()
        .map(|&mood| {
            let [nod, ear, arm] = pose3d(mood, layout.version());
            let mut offsets = Vec::new();
            for part in input.parts.iter().filter(|p| !p.bones.is_empty()) {
                let turned = matches!(
                    part.joint,
                    "armR"
                        | "armL"
                        | "arm2R"
                        | "arm2L"
                        | "earR"
                        | "earL"
                        | "stalkR"
                        | "stalkL"
                        | "tail"
                );
                if !turned {
                    continue;
                }
                let a = pose(part.joint, mood).map_or(0.0, |p| p.turn);
                let tilt = match part.kind {
                    PartKind::Arm(ArmKind::Wing) => 0.0,
                    PartKind::Arm(_) => arm,
                    PartKind::Ear(_) => -ear,
                    _ => 0.0,
                };
                if a == 0.0 && tilt == 0.0 {
                    continue;
                }
                let q_turn = q_from_euler([0.0, 0.0, -a * DEG]);
                let q = match across(part.from, part.to) {
                    Some(axis) if tilt != 0.0 => q_mul(q_turn, q_from_axis_angle(axis, tilt * DEG)),
                    _ => q_turn,
                };
                offsets.push(turn(part.bones[0], q_to_euler(q)));
            }
            if stacked {
                let head = pose("head", mood);
                let (a, shift) = head.map_or((0.0, (0.0, 0.0)), |p| (p.turn, p.shift));
                if a != 0.0 || nod != 0.0 || shift != (0.0, 0.0) {
                    offsets.push(BoneOffset {
                        bone: input.head,
                        // A turn about +x tips the head's top forward.
                        rotation: [nod * DEG, 0.0, -a * DEG],
                        translation: [SCALE * shift.0 + 0.0, -SCALE * shift.1 + 0.0, 0.0],
                        scale: [0.0; 3],
                    });
                }
            }
            let root = pose("root", mood);
            let (lean, (sx, sy), lift) =
                root.map_or((0.0, (1.0, 1.0), 0.0), |p| (p.turn, p.scale, -p.shift.1));
            let pitch = if stacked { 0.0 } else { ONE_PIECE_NOD * nod };
            if lean != 0.0 || pitch != 0.0 || sx != 1.0 || sy != 1.0 {
                offsets.push(BoneOffset {
                    bone: input.body,
                    rotation: [pitch * DEG, 0.0, -lean * DEG],
                    translation: [0.0; 3],
                    scale: [sx - 1.0, sy - 1.0, sx - 1.0],
                });
            }
            Posture {
                offsets,
                hop: (SCALE * lift).max(0.0),
            }
        })
        .collect()
}

/// The idle's sway and follow-through on the soft parts; see the module
/// documentation.
pub(super) fn follow_through(parts: &[MoodPart]) -> Vec<IdleExtra> {
    let mut out = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let Some(&root) = part.bones.first() else {
            continue;
        };
        let raise = if part.side == 0.0 { 1.0 } else { part.side };
        let (amp, period, soft) = match part.kind {
            PartKind::Ear(_) => ([0.0, 0.0, 2.5 * raise], 3.1, true),
            PartKind::Arm(_) => ([0.0, 0.0, 1.5 * raise], 4.3, true),
            PartKind::Tail(_) => ([0.0, 3.0, 0.0], 2.4, part.bones.len() > 1),
            PartKind::Crown(CrownKind::Antenna) => ([0.0, 0.0, 3.0 * raise], 2.7, false),
            PartKind::Crown(CrownKind::SproutStalk) => ([0.0, 0.0, 2.0 * raise], 2.7, false),
            _ => continue,
        };
        let phase = 0.17 * i as f64 + if part.side > 0.0 { 0.5 } else { 0.0 };
        out.push(IdleExtra {
            bone: root,
            path: TrackPath::Rotation,
            amp,
            period,
            phase,
            hover_only: false,
        });
        if !soft {
            continue;
        }
        let mut share = 1.0;
        for (k, &bone) in part.bones.iter().enumerate().skip(1) {
            share *= FOLLOW_SHARE;
            out.push(IdleExtra {
                bone,
                path: TrackPath::Rotation,
                amp: amp.map(|a| a * share),
                period,
                phase: phase - FOLLOW_LAG * k as f64,
                hover_only: false,
            });
        }
    }
    out
}
