//! The motion a Wild model carries until Wild motion is authored: the
//! trunk's idle, and moods, reactions and status loops that move nothing,
//! so an actor poses the creature at rest.

use avatar_small_robots::layout::Status;
use avatar_small_robots::MOODS;
use avatar_svg::wild::GENOME_LEN;

use crate::motion::{Clip, Idle, MoodPose, Motion, MotionParams, REACTIONS, STATUS_LOOPS};

/// Each reaction's length in seconds, in [`REACTIONS`] order: hello, ask,
/// done, blocked and poke, as the conventions time them.
const REACTION_SECONDS: [f64; 5] = [1.55, 1.65, 1.3, 1.6, 1.0];

/// Each status loop's period in seconds, in [`STATUS_LOOPS`] order.
const LOOP_SECONDS: [f64; 4] = [1.2, 4.0, 2.8, 4.6];

/// The bones the idle moves.
pub(super) struct TrunkBones {
    pub body: usize,
    pub head: usize,
}

/// The motion of a Wild creature `height` model units tall with these
/// trunk bones; see the module documentation.
pub(super) fn motion(genome: &[u8; GENOME_LEN], height: f64, bones: TrunkBones) -> Motion {
    let still = |name: &'static str, duration: f64, looping: bool| Clip {
        name,
        duration,
        looping,
        envelope: [0.15, 0.25],
        tracks: Vec::new(),
        blink: Vec::new(),
        glow: Vec::new(),
        wide: Vec::new(),
        face: None,
        peak: None,
        channel: None,
    };
    let reactions = REACTIONS
        .iter()
        .zip(REACTION_SECONDS)
        .map(|(r, seconds)| still(r.name(), seconds, false))
        .collect();
    let loop_names = [
        "loop.working",
        "loop.waiting",
        "loop.blocked",
        "loop.sleepy",
    ];
    let loops = STATUS_LOOPS
        .iter()
        .zip(LOOP_SECONDS)
        .map(|(l, seconds)| still(loop_names[l.index()], seconds, true))
        .collect();
    Motion {
        params: MotionParams::new(genome),
        height,
        idle: Idle {
            breathe_bone: bones.body,
            breathe_amp: 0.016,
            breathe_lift: 0.0,
            sway_bone: bones.body,
            sway_degrees: 1.2,
            glance_bone: bones.head,
            glance_yaw: 8.0,
            glance_pitch: 4.0,
            extra: Vec::new(),
        },
        moods: MOODS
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
            .collect(),
        reactions,
        loops,
        arms: Vec::new(),
        exhaust: None,
    }
}
