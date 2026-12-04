//! The motion a Wild++ model carries for now: a stand-in, valid for the
//! stage and the actor, that keeps the creature in its rest posture in
//! every mood and plays the reactions and status loops with no bone
//! tracks. The creature still breathes, sways and glances, blinks, talks
//! with its face and keeps its base on the floor by the planted rule
//! ([`crate::motion::planted`]), with a chain for each part that has bones.
//!
//! Wild++'s own motion (postures from the 2D mood's droop, squash, lift
//! and tilt, and reactions made with the creature's hands) is authored
//! separately and replaces this module; it reads the same bones, chains
//! and hands ([`super::WildPlusExtension::chains`]), so replacing it
//! changes no mesh, bone or anchor.

use avatar_small_robots::layout::Status;
use avatar_small_robots::MOODS;
use avatar_svg::wild::GENOME_LEN;

use crate::model::{Bone, Part};
use crate::motion::math::{clamp, V3};
use crate::motion::{
    Chain, Clip, FloorRule, Idle, MoodPose, Motion, MotionParams, PlantedFloor, REACTIONS,
    STATUS_LOOPS,
};

/// How far each of the trunk's scale factors may stray from 1 in a pose,
/// as for Wild ([`crate::wild::SQUASH_CAP`]).
pub const SQUASH_CAP: f64 = crate::wild::SQUASH_CAP;

/// What the stand-in motion is made from.
pub(super) struct Rig<'a> {
    pub genome: &'a [u8; GENOME_LEN],
    pub parts: &'a [Part],
    pub bones: &'a [Bone],
    /// The rest height in model units.
    pub height: f64,
    /// The 2D drawing's height above the ground cut and its width, body
    /// and parts, in model units: the build the idle's weight shift and
    /// glances are scaled by. They come from the 2D drawing, not the 3D
    /// meshes, so the depth bytes, which reshape the creature only in
    /// depth, change no idle value.
    pub drawn: [f64; 2],
    /// The `body` and `head` bones.
    pub body: usize,
    pub head: usize,
    /// Each part's bones from its root, with its tip at rest in model
    /// space.
    pub chains: Vec<(Vec<usize>, V3)>,
    pub face: bool,
    pub talks: bool,
}

/// A clip with no tracks: the creature holds its pose through it.
fn still(name: &'static str, duration: f64, looping: bool) -> Clip {
    Clip {
        name,
        duration,
        looping,
        envelope: [0.2, 0.2],
        tracks: Vec::new(),
        blink: Vec::new(),
        glow: Vec::new(),
        wide: Vec::new(),
        face: None,
        peak: None,
        channel: None,
    }
}

/// The stand-in motion; see the module documentation.
pub(super) fn motion(rig: &Rig) -> Motion {
    // Leans and glances shear the skin between the planted base and the
    // head. The gain `g` scales that shear by the 2D drawing's width over
    // its height (1.1 times, held between 0.3 and 1), the same rule Wild's
    // motion uses, so a tall, narrow creature sways less.
    let g = clamp(1.1 * rig.drawn[0] / rig.drawn[1], 0.3, 1.0);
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
        })
        .collect();
    let reactions = REACTIONS
        .iter()
        .map(|r| still(r.name(), 1.6, false))
        .collect();
    let loops = STATUS_LOOPS
        .iter()
        .zip([1.2, 4.0, 2.8, 4.6])
        .zip([
            "loop.working",
            "loop.waiting",
            "loop.blocked",
            "loop.sleepy",
        ])
        .map(|((_, period), name)| still(name, period, true))
        .collect();
    let chains = rig
        .chains
        .iter()
        .map(|(bones, tip)| Chain::new(rig.parts, rig.bones, bones.clone(), *tip))
        .collect();
    Motion {
        params: MotionParams::new(rig.genome),
        height: rig.height,
        idle: Idle {
            breathe_bone: rig.body,
            breathe_amp: 0.016,
            breathe_lift: 0.0,
            sway_bone: rig.body,
            sway_degrees: 1.2 * g,
            glance_bone: rig.head,
            glance_yaw: 8.0 * g,
            glance_pitch: 4.0 * g,
            extra: Vec::new(),
        },
        moods,
        reactions,
        loops,
        arms: Vec::new(),
        exhaust: None,
        floor: FloorRule::Planted(PlantedFloor::new(
            rig.parts, rig.bones, rig.body, SQUASH_CAP, chains,
        )),
        face: rig.face,
        talks: rig.talks,
    }
}
