//! The motion a Pixel critter model carries for now: a stand-in, valid for
//! the stage and the actor, that keeps the critter in its rest posture in
//! every mood and plays the reactions and status loops with no bone
//! tracks. The critter still breathes, sways and glances, blinks, talks
//! with its face and keeps its base on the floor by the planted rule
//! ([`crate::motion::planted`]), with a chain for each moving part.
//!
//! Pixel critters' own motion (each mood's pose: how its arms, wings, tail
//! and ears are held, its stretch, tilt, glance and hop; and reactions made
//! with the critter's hands) is authored separately and replaces this
//! module; it reads the same bones and hands
//! ([`super::PixelCrittersExtension::anatomy`]), so replacing it changes
//! no mesh, bone or anchor.

use avatar_pixel_critters::GENOME_LEN;
use avatar_small_robots::layout::Status;
use avatar_small_robots::MOODS;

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
    /// The sprite's height and width in model units, which the idle's
    /// sway and glances are scaled by. They come from the sprite, not the
    /// voxels, so the depth bytes change no idle value.
    pub drawn: [f64; 2],
    /// The `body` bone, and the bone glances turn: `head`, or `body` on a
    /// critter of one lobe.
    pub body: usize,
    pub glance: usize,
    /// Each moving part's bone with its tip at rest in model space.
    pub chains: Vec<(usize, V3)>,
    pub face: bool,
}

/// A clip with no tracks: the critter holds its pose through it.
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
    // As for Wild: a tall, narrow critter sways and glances less.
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
        .filter(|(bone, tip)| rig.bones[*bone].joint != *tip)
        .map(|(bone, tip)| Chain::new(rig.parts, rig.bones, vec![*bone], *tip))
        .collect();
    Motion {
        params: MotionParams::new(rig.genome),
        height: rig.height,
        idle: Idle {
            breathe_bone: rig.body,
            breathe_amp: 0.012,
            breathe_lift: 0.0,
            sway_bone: rig.body,
            sway_degrees: 1.0 * g,
            glance_bone: rig.glance,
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
        talks: rig.face,
    }
}
