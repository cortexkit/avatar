//! The speaking script every corpus genome runs in three moods, and the
//! times its poses are pinned at, shared by the `robot_pins` example and
//! the robot tests.
//!
//! The robot talks from [`SPEAK_FROM`]: a voice's linear amplitudes,
//! [`LEVELS`], every 0.1 s, then 0. Hello plays at [`HELLO_AT`], over the
//! talking, and a settle into the awake rest given at [`SETTLE_AT`], while
//! the robot still talks, waits until it has been quiet for
//! [`SPEECH_HUSH`]. Pinned on the first rise, on loud and quiet
//! syllables, under hello, as the speech falls silent, when the settle
//! starts, when the pose holds still and a second after that; and the bits
//! of the time it holds still from.

// The example and the tests each use only part of this module.
#![allow(dead_code)]

use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::motion::{Actor, Reaction, Rest, SPEECH_HUSH};
use avatar_3d::robot::build_with;
use avatar_small_robots::{mood_name, Mood};

use crate::cases;
use crate::scripts::pose_digest;

/// When the first level is given.
pub const SPEAK_FROM: f64 = 0.5;
/// When hello plays.
pub const HELLO_AT: f64 = 1.0;
/// When the settle is given.
pub const SETTLE_AT: f64 = 1.5;
/// The levels given every 0.1 s from [`SPEAK_FROM`]: syllables rising and
/// falling between about −36 and −12 dBov, with a breath in the middle.
pub const LEVELS: [f64; 20] = [
    0.02, 0.09, 0.21, 0.12, 0.05, 0.16, 0.25, 0.1, 0.03, 0.016, 0.06, 0.19, 0.08, 0.22, 0.14, 0.04,
    0.11, 0.2, 0.07, 0.03,
];
/// The moods the script runs in.
pub const MOODS_SPOKEN: [Mood; 3] = [Mood::Neutral, Mood::Happy, Mood::Working];
/// The speech pins file, relative to the repository's `vectors/`.
pub const SPEECH_PINS: &str = "robots-3d/speech.tsv";
/// The header comment of the speech pins file.
pub const SPEECH_HEADER: &str =
    "# Pose digests and settle times of the 3D small robots' speaking script.\n\
# Written only by `cargo run -p cortexkit-avatar-3d --example robot_pins -- --write`.";

/// When the 0 that ends the speech is given.
pub fn hushed_at() -> f64 {
    SPEAK_FROM + 0.1 * LEVELS.len() as f64
}

/// An actor for `robot` starting in `mood` with the script's events.
pub fn actor(robot: &Model, mood: Mood) -> Actor<'_> {
    let mut actor = Actor::new(robot, mood);
    for (i, level) in LEVELS.iter().enumerate() {
        actor.speak(SPEAK_FROM + 0.1 * i as f64, *level);
    }
    actor.speak(hushed_at(), 0.0);
    actor.play(HELLO_AT, Reaction::Hello);
    actor.settle(SETTLE_AT, Rest::Awake);
    actor
}

/// The times the script's poses are pinned at, labelled.
pub fn pinned(actor: &Actor) -> Vec<(&'static str, f64)> {
    let still = actor.settled_at().expect("a settled actor holds still");
    vec![
        ("rising", SPEAK_FROM + 0.15),
        ("loud", SPEAK_FROM + 0.65),
        ("hello", HELLO_AT + 0.3),
        ("quiet", SPEAK_FROM + 0.95),
        ("talking", SPEAK_FROM + 1.75),
        ("hushing", hushed_at() + 0.2),
        ("start", hushed_at() + SPEECH_HUSH),
        ("still", still),
        ("held", still + 1.0),
    ]
}

/// The speech pins file's lines: one labelled SHA-256 for every corpus
/// genome, spoken mood and pinned time, and the bits of the time each
/// holds still from.
pub fn speech_lines() -> Vec<String> {
    let mut lines = Vec::new();
    for (id, genome) in cases::corpus() {
        let robot = build_with(&genome, BuildOptions::untextured());
        for mood in MOODS_SPOKEN {
            let actor = actor(&robot, mood);
            let label = format!("speech/{id}/{}", mood_name(mood));
            for (pin, t) in pinned(&actor) {
                lines.push(format!("{label}/{pin}\t{}", pose_digest(&actor, t)));
            }
            let still = actor.settled_at().expect("a settled actor holds still");
            lines.push(format!("{label}/settled\t{:016x}", still.to_bits()));
        }
    }
    lines
}

/// The committed speech pins' lines, without comments.
pub fn committed_speech() -> Vec<String> {
    let path = cases::vectors().join(SPEECH_PINS);
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(str::to_owned)
        .collect()
}
