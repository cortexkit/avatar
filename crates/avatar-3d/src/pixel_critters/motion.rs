//! A Pixel critter's motion: each mood's pose, idle, reactions and status
//! loops, and its floor rule.
//!
//! # Moods
//!
//! Each mood takes the sprite's effective pose for it
//! ([`avatar_pixel_critters::Grid::pose`]: the mood's pose with the
//! components the 2D fit puts back at rest):
//!
//! - arm, wing, tail and ear carriages turn those parts' bones as the 2D
//!   carriage holds them ([`ARM_CARRIAGES`], [`EAR_CARRIAGES`],
//!   [`WING_CARRIAGES`], [`TAIL_CARRIAGES`]), a raise or drop never taking
//!   the tip past [`ELEVATION_RANGE`], the sprite's own settling
//!   included: arms held in front where there is no torso are half raised,
//!   arms crossed where there is no torso or the critter does not cross
//!   them are held out, and one raised arm or one cocked ear goes on the
//!   critter's own side;
//! - stretch and widen scale the trunk, on `body`, about the ground point
//!   by the rows and columns they add over the trunk's rest height and
//!   width: `sy = 1 + stretch / H` and `sx = 1 + 2 · widen / W`, H the
//!   rows from the floor to the top of the lobe the critter stands on and
//!   W that lobe's widest row (widen adds a column each side), with depth
//!   scaled as width, each factor capped as the floor rule caps it
//!   ([`SQUASH_CAP`]); a head on that lobe takes the inverse scale, so it
//!   rides up unstretched as the sprite's does;
//! - tilt rolls `head` (on a critter of one lobe, `body`) so the head's top
//!   moves `tilt · temper.side` cells sideways;
//! - look turns `head` (on one lobe, `body`) toward where the face glances,
//!   each cell across or down turning it by `atan(cells / D)`, D the
//!   depth in cells from its joint to the face's front;
//! - hop is not held: entering a mood whose pose hops plays a hop of the
//!   rows the sprite lifts it ([`HOP`]), and the critter lands back on the
//!   floor.
//!
//! # Gestures
//!
//! The reactions and status loops are those every gesturing type shares
//! ([`crate::gesture`]), the trunk's turns on `body` and the head's on the
//! glancing bone (halved on a critter of one lobe, whose head gestures turn
//! its whole body), both scaled by Wild's gain and the trunk's roll further
//! by [`TRUNK_ROLL`]. A gesture made with a hand uses, on its side, the part
//! [`super::HANDS`] picks: an arm turns by [`ARM_HAND_SHARE`] of the angle,
//! as it hangs down at rest where Wild's side limbs stand out, a wing by
//! the whole angle and an ear, horn, antler or antenna by
//! [`TOP_HAND_SHARE`] of it. Sprite-detached parts never move.
//!
//! # Contact and floor
//!
//! Every moving part that is not sprite-detached keeps contact with its
//! host: some pair of its voxel and a host voxel that share a face at rest
//! keeps its posed centres within [`REACH`] voxels, its turn scaled down
//! until one does ([`crate::motion::Contact`]). A part flush with its host's
//! front comes [`FLUSH_FORWARD`] voxels forward as it turns, so it draws
//! over its host rather than through it, and a part with no joint cap turns
//! at most [`CAPLESS_TURN`] degrees, so the wedge it opens stays a sliver.
//! The floor rule is the planted one with the critter carried rigidly
//! ([`crate::motion::PlantedFloor::rise`]): the root sets the critter down
//! on what it stands on, so it rocks on its base, stands on what is left
//! when a pose lifts a part it stood on, and leaves the floor only in a
//! hop; an arm, wing, tail or part on top that a pose swings below the
//! floor turns back up rather than lifting it; the legs, feet and
//! tentacles it stands on follow its trunk.

use avatar_pixel_critters::{Car, PartKind, Pose, GENOME_LEN};
use avatar_small_robots::layout::Status;
use avatar_small_robots::MOODS;
use avatar_svg::wild::math::atan2;
use avatar_svg::Mood;

use super::rig::HandKind;
use super::VOXEL;
use crate::gesture::{elevation, Class, Gestures, Limb, ELEVATION_RANGE};
use crate::model::{Bone, Part};
use crate::motion::math::{DEG, V3};
use crate::motion::{
    BoneOffset, Chain, Clip, Contact, FloorRule, Idle, IdleExtra, Mode, MoodPose, Motion,
    MotionParams, PlantedFloor, Track, TrackPath,
};

/// How far each of the trunk's scale factors may stray from 1 in a pose,
/// as for Wild ([`crate::wild::SQUASH_CAP`]).
pub const SQUASH_CAP: f64 = crate::wild::SQUASH_CAP;

/// How far apart, in voxels, the posed centres of a contact pair may lie.
pub const REACH: f64 = 1.25;

/// How far, in voxels, a part flush with its host's front comes forward
/// as it turns.
pub const FLUSH_FORWARD: f64 = 0.5;

/// The largest turn, in degrees, of a moving part with no joint cap.
pub const CAPLESS_TURN: f64 = 30.0;

/// The share of a gesture's trunk roll a critter takes: carried rigidly, it
/// rocks onto the edge of its base as its trunk rolls, which a whole roll
/// would tip too far.
pub const TRUNK_ROLL: f64 = 0.5;

/// The share of a gesture's angle an arm turns when it serves as a hand.
pub const ARM_HAND_SHARE: f64 = 1.6;

/// The share of a gesture's angle an ear, horn, antler or antenna turns
/// when it serves as a hand, as Wild's ears do
/// ([`crate::wild::EAR_HAND_SHARE`]).
pub const TOP_HAND_SHARE: f64 = crate::wild::EAR_HAND_SHARE;

/// The hop a mood whose pose hops plays on entering it: seconds, and the
/// root's rise as a share of the rows the sprite lifts the critter, with
/// a crouch before and a squash on landing.
pub const HOP: [(f64, f64); 5] = [
    (0.0, 0.0),
    (0.08, 0.0),
    (0.22, 1.0),
    (0.38, 0.0),
    (0.5, 0.0),
];

/// The turn each carriage gives a part, in degrees: raising it about z,
/// then about +x (which carries the far end of a part hanging down back,
/// and of a part standing up forward), then about y (positive swings it
/// toward its raised side). A carriage a kind's table leaves out is its
/// rest.
type Carriages = [(Car, [f64; 3])];

/// An arm's carriages, from the 2D trails: raised out and up, half raised,
/// held straight out, held in front of the body (swung forward and in),
/// crossed (further forward and in), and hanging limp, a little closer to
/// the body than at rest.
pub const ARM_CARRIAGES: [(Car, [f64; 3]); 6] = [
    (Car::Up, [110.0, 0.0, 0.0]),
    (Car::Half, [70.0, 0.0, 0.0]),
    (Car::Out, [60.0, 0.0, 0.0]),
    (Car::Front, [-20.0, -35.0, 0.0]),
    (Car::Crossed, [-35.0, -45.0, 0.0]),
    (Car::Limp, [-6.0, 0.0, 0.0]),
];

/// An ear's carriages: pricked up, hanging down and out, and laid back.
pub const EAR_CARRIAGES: [(Car, [f64; 3]); 3] = [
    (Car::Up, [8.0, 0.0, 0.0]),
    (Car::Droop, [-30.0, 0.0, 0.0]),
    (Car::Back, [0.0, -35.0, 0.0]),
];

/// A wing's carriages: raised, spread wide and folded against the body.
pub const WING_CARRIAGES: [(Car, [f64; 3]); 3] = [
    (Car::Up, [25.0, 0.0, 0.0]),
    (Car::Spread, [15.0, 0.0, 0.0]),
    (Car::Fold, [-20.0, 0.0, 0.0]),
];

/// A tail's carriages: held high, flicked to one side, bristling a little
/// up, and hanging down.
pub const TAIL_CARRIAGES: [(Car, [f64; 3]); 4] = [
    (Car::Up, [35.0, 0.0, 0.0]),
    (Car::Flick, [10.0, 0.0, 20.0]),
    (Car::Bristle, [8.0, 0.0, 0.0]),
    (Car::Down, [-30.0, 0.0, 0.0]),
];

/// A moving part, as the motion moves it.
pub(super) struct RigPart {
    pub kind: PartKind,
    /// −1 on the viewer's left, +1 on the right, 0 for a part with no
    /// mirror partner.
    pub side: f64,
    /// Its own bone, and the bone its host rides.
    pub bone: usize,
    pub host_bone: usize,
    /// Its hinge and tip at rest, in model space.
    pub hinge: V3,
    pub tip: V3,
    pub hand: Option<HandKind>,
    pub detached: bool,
    /// Whether it carries a joint cap.
    pub capped: bool,
    /// Its contact pairs ([`Contact::pairs`]).
    pub pairs: Vec<[V3; 2]>,
    /// Whether its front is level with its host's front near it.
    pub flush: bool,
}

impl RigPart {
    /// Whether the critter stands on it: a leg, a foot or a tentacle under
    /// the body.
    fn stands(&self) -> bool {
        matches!(
            self.kind,
            PartKind::Foot
                | PartKind::Leg
                | PartKind::ForeLeg
                | PartKind::HindLeg
                | PartKind::Tentacle
        )
    }

    /// The sign of a turn about +z that raises it: out and up on its own
    /// side for an arm or a wing; toward straight up, by which way it
    /// points at rest, for anything else.
    fn raise(&self) -> f64 {
        let across = self.tip[0] - self.hinge[0];
        let pointing = if across > 0.0 {
            1.0
        } else if across < 0.0 {
            -1.0
        } else {
            0.0
        };
        let by_side = matches!(self.kind, PartKind::Arm | PartKind::Wing) && self.side != 0.0;
        if by_side {
            self.side
        } else if pointing != 0.0 {
            pointing
        } else if self.side != 0.0 {
            self.side
        } else {
            1.0
        }
    }
}

/// What a Pixel critter's motion is made from.
pub(super) struct Rig<'a> {
    pub genome: &'a [u8; GENOME_LEN],
    pub parts: &'a [Part],
    pub bones: &'a [Bone],
    /// The rest height in model units.
    pub height: f64,
    /// The sprite's height and width in model units, which the idle's
    /// sway and glances are scaled by. They come from the sprite, not the
    /// voxels, so the depth bytes change no idle value.
    pub drawn: [f64; 2],
    /// The `body` bone; the `head` bone, which on a critter of one lobe
    /// binds nothing; and the bone glances, tilts and head gestures turn:
    /// `head`, or `body` on one lobe.
    pub body: usize,
    pub head: usize,
    pub glance: usize,
    pub one_lobe: bool,
    /// The rows from the floor to the top of the lobe the critter stands
    /// on, and that lobe's widest row, in cells.
    pub trunk: [f64; 2],
    /// The height in model units of the head's top (on one lobe, the
    /// body's) above the glancing bone's joint.
    pub head_reach: f64,
    /// The depth in cells from the glancing bone's joint to the face's
    /// front.
    pub look_depth: f64,
    /// The critter's own side (`Temper::side`), ±1.
    pub side: f64,
    /// The rows a hop lifts it: one, or two for the hopping kind.
    pub hop_rows: f64,
    /// Whether it has a torso, which arms may be held in front of or
    /// crossed over, and whether it crosses its arms.
    pub torso: bool,
    pub crossed: bool,
    /// Each mood's effective pose, in `MOODS` order.
    pub poses: [Pose; 7],
    /// Every moving part, in grid order.
    pub moving: Vec<RigPart>,
    /// The index in `moving` of the hand on the viewer's left, then right.
    pub hands: [Option<usize>; 2],
    pub face: bool,
    /// For versions 3 and 4, which draw Blocked as worried waiting rather
    /// than anger, the side, ±1 in x, its Blocked face glances to: its
    /// temper's side; `None` for the earlier versions
    /// ([`Gestures::blocked_waits`]).
    pub blocked_waits: Option<f64>,
}

/// The turn a carriage gives a part, from its kind's table.
fn carriage(table: &Carriages, car: Car) -> [f64; 3] {
    table
        .iter()
        .find(|(c, _)| *c == car)
        .map_or([0.0; 3], |(_, v)| *v)
}

/// The arcsine of `s`, through the portable arctangent.
fn asin(s: f64) -> f64 {
    let s = s.clamp(-1.0, 1.0);
    atan2(s, (1.0 - s * s).sqrt())
}

impl Rig<'_> {
    /// The trunk and head gain, as Wild's: `clamp(1.1 · H / W, 0.3, 1)` of
    /// the sprite's height over its width, so a wide critter turns less.
    fn gain(&self) -> f64 {
        (1.1 * self.drawn[0] / self.drawn[1]).clamp(0.3, 1.0)
    }

    /// The turn, in degrees as [`Carriages`] gives it, of `part` in
    /// `pose`.
    fn carriage_of(&self, part: &RigPart, pose: &Pose) -> [f64; 3] {
        // A part with no mirror partner holds itself as the right one.
        let right = part.side >= 0.0;
        let own_side = |raised: Car, other: Car| {
            if (self.side > 0.0) == right {
                raised
            } else {
                other
            }
        };
        match part.kind {
            PartKind::Arm => {
                let car = match pose.arms {
                    Car::Front if !self.torso => Car::Half,
                    Car::Crossed if !self.torso || !self.crossed => Car::Out,
                    Car::One => own_side(Car::Half, Car::Rest),
                    car => car,
                };
                carriage(&ARM_CARRIAGES, car)
            }
            PartKind::Ear => {
                let car = match pose.ears {
                    Car::Cocked => own_side(Car::Up, Car::Droop),
                    car => car,
                };
                carriage(&EAR_CARRIAGES, car)
            }
            PartKind::Wing => carriage(&WING_CARRIAGES, pose.wings),
            PartKind::Tail => carriage(&TAIL_CARRIAGES, pose.tail),
            _ => [0.0; 3],
        }
    }

    /// Every moving part as the gestures move it.
    fn limbs(&self) -> Vec<Limb> {
        self.moving
            .iter()
            .map(|p| {
                let class = match p.kind {
                    _ if p.detached => Class::Still,
                    PartKind::Arm | PartKind::Wing => Class::Side,
                    PartKind::Ear | PartKind::Horn | PartKind::Antler | PartKind::Antenna => {
                        Class::Top
                    }
                    PartKind::Tail => Class::Tail,
                    _ => Class::Still,
                };
                Limb {
                    class,
                    side: p.side,
                    bones: vec![p.bone],
                    raise: p.raise(),
                    elevation: elevation(p.hinge, p.tip, p.raise()),
                    hand_share: match p.hand {
                        Some(HandKind::Arm) => ARM_HAND_SHARE,
                        Some(HandKind::Wing) => 1.0,
                        _ => TOP_HAND_SHARE,
                    },
                }
            })
            .collect()
    }
}

/// The motion of the critter `rig` describes; see the module
/// documentation.
pub(super) fn motion(rig: &Rig) -> Motion {
    let params = MotionParams::new(rig.genome);
    let limbs = rig.limbs();
    let gestures = Gestures {
        height: rig.height,
        root: 0,
        squash: rig.body,
        trunk: vec![rig.body],
        head: rig.glance,
        gain: rig.gain(),
        roll: TRUNK_ROLL,
        head_share: if rig.one_lobe { 0.5 } else { 1.0 },
        lead: params.lead,
        limbs: &limbs,
        hands: rig.hands,
        blocked_waits: rig.blocked_waits,
    };
    let moods = MOODS
        .iter()
        .zip(&rig.poses)
        .map(|(&mood, pose)| mood_pose(rig, mood, pose))
        .collect();
    // Legs, feet and the tentacles under a body follow the trunk to the
    // floor and rise with it; only a part a turn may swing toward the floor
    // is turned back up.
    let chains = rig
        .moving
        .iter()
        .filter(|p| !p.stands() && rig.bones[p.bone].joint != p.tip)
        .map(|p| Chain::new(rig.parts, rig.bones, vec![p.bone], p.tip))
        .collect();
    let contacts = rig
        .moving
        .iter()
        .filter(|p| !p.detached && !p.pairs.is_empty())
        .map(|p| Contact {
            bone: p.bone,
            host: p.host_bone,
            pairs: p.pairs.clone(),
            reach: REACH * VOXEL,
            forward: if p.flush { FLUSH_FORWARD * VOXEL } else { 0.0 },
            most: if p.capped { 180.0 } else { CAPLESS_TURN },
        })
        .collect();
    Motion {
        params,
        height: rig.height,
        idle: idle(rig),
        moods,
        reactions: gestures.reactions(),
        loops: gestures.loops(),
        arms: Vec::new(),
        exhaust: None,
        floor: FloorRule::Planted(
            PlantedFloor::new(rig.parts, rig.bones, rig.body, SQUASH_CAP, chains)
                .rigid(rig.parts, rig.bones, contacts),
        ),
        face: rig.face,
        talks: rig.face,
    }
}

/// The idle: breathing and the weight shift on `body`, glances on the
/// glancing bone, and ears, antennae and wings swaying about z, the tail
/// about y and the arms about x on their bones.
fn idle(rig: &Rig) -> Idle {
    let g = rig.gain();
    let mut extra = Vec::new();
    for (i, p) in rig.moving.iter().enumerate() {
        if p.detached {
            continue;
        }
        let r = p.raise();
        let (amp, period) = match p.kind {
            PartKind::Ear => ([0.0, 0.0, 3.0 * r], 3.1),
            PartKind::Antenna => ([0.0, 0.0, 5.0 * r], 2.7),
            PartKind::Wing => ([0.0, 0.0, 3.0 * r], 3.7),
            PartKind::Tail => ([0.0, 6.0, 0.0], 2.3),
            PartKind::Arm => ([2.0, 0.0, 0.0], 4.1),
            _ => continue,
        };
        extra.push(IdleExtra {
            bone: p.bone,
            path: TrackPath::Rotation,
            amp,
            period,
            phase: 0.17 * i as f64 + if p.side > 0.0 { 0.5 } else { 0.0 },
            hover_only: false,
        });
    }
    let (yaw, pitch) = if rig.one_lobe { (5.0, 2.0) } else { (9.0, 4.0) };
    Idle {
        breathe_bone: rig.body,
        breathe_amp: 0.012,
        breathe_lift: 0.0,
        sway_bone: rig.body,
        sway_degrees: 1.0 * g,
        glance_bone: rig.glance,
        glance_yaw: yaw * g,
        glance_pitch: pitch * g,
        extra,
    }
}

/// The hop entering a mood whose pose lifts the critter by `rows` plays.
fn hop(rig: &Rig, rows: f64) -> Clip {
    let rise: Vec<(f64, V3)> = HOP
        .iter()
        .map(|&(t, k)| (t, [0.0, k * rows * VOXEL, 0.0]))
        .collect();
    let squash: Vec<(f64, V3)> = [
        (0.0, 0.0),
        (0.06, -0.06),
        (0.2, 0.05),
        (0.42, -0.04),
        (0.5, 0.0),
    ]
    .iter()
    .map(|&(t, y)| (t, [-0.5 * y, y, -0.5 * y]))
    .collect();
    Clip {
        name: "hop",
        duration: 0.5,
        looping: false,
        envelope: [0.01, 0.01],
        tracks: vec![
            Track::new(0, TrackPath::Translation, Mode::Add, &rise),
            Track::new(rig.body, TrackPath::Scale, Mode::Add, &squash),
        ],
        blink: Vec::new(),
        glow: Vec::new(),
        wide: Vec::new(),
        face: None,
        peak: Some(0.22),
        channel: None,
    }
}

/// The posture of `mood`, whose effective pose is `pose`; see the module
/// documentation.
fn mood_pose(rig: &Rig, mood: Mood, pose: &Pose) -> MoodPose {
    let mut offsets = Vec::new();
    // Capped here as the floor rule caps the trunk's scale, so the head's
    // inverse scale undoes exactly what the trunk takes.
    let cap = |s: f64| s.clamp(1.0 - SQUASH_CAP, 1.0 + SQUASH_CAP);
    let sy = cap(1.0 + f64::from(pose.stretch) / rig.trunk[0]);
    let sx = cap(1.0 + 2.0 * f64::from(pose.widen) / rig.trunk[1]);
    if sx != 1.0 || sy != 1.0 {
        offsets.push(BoneOffset {
            bone: rig.body,
            rotation: [0.0; 3],
            translation: [0.0; 3],
            scale: [sx - 1.0, sy - 1.0, sx - 1.0],
        });
        if !rig.one_lobe {
            offsets.push(BoneOffset {
                bone: rig.head,
                rotation: [0.0; 3],
                translation: [0.0; 3],
                scale: [1.0 / sx - 1.0, 1.0 / sy - 1.0, 1.0 / sx - 1.0],
            });
        }
    }
    // The head's tilt and glance, in radians.
    let mut turn = [0.0; 3];
    if pose.tilt != 0 && rig.head_reach > 0.0 {
        let across = f64::from(pose.tilt) * rig.side * VOXEL;
        // A turn about +z moves a point above the joint toward −x.
        turn[2] = -asin(across / rig.head_reach);
    }
    if let Some((across, down)) = pose.look {
        let d = rig.look_depth;
        // A turn about +x tips the top forward, so the face looks down; a
        // turn about +y brings the front toward +x.
        turn[0] = atan2(f64::from(down), d);
        turn[1] = atan2(f64::from(across) * rig.side, d);
    }
    if turn != [0.0; 3] {
        offsets.push(BoneOffset {
            bone: rig.glance,
            rotation: turn,
            translation: [0.0; 3],
            scale: [0.0; 3],
        });
    }
    for p in rig.moving.iter().filter(|p| !p.detached) {
        let [up, back, swing] = rig.carriage_of(p, pose);
        if [up, back, swing] == [0.0; 3] {
            continue;
        }
        let r = p.raise();
        // As a gesture's raise, a carriage keeps the tip within the
        // elevation range.
        let e = elevation(p.hinge, p.tip, r);
        let [low, high] = ELEVATION_RANGE;
        let up = up.clamp((low - e).min(0.0), (high - e).max(0.0));
        offsets.push(BoneOffset {
            bone: p.bone,
            rotation: [back * DEG, swing * r * DEG, up * r * DEG],
            translation: [0.0; 3],
            scale: [0.0; 3],
        });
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
        entry: (pose.hop != 0).then(|| hop(rig, f64::from(pose.hop) * rig.hop_rows)),
    }
}
