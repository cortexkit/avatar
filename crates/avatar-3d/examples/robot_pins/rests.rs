//! The rest scripts every corpus genome runs in every mood, and the times
//! their poses are pinned at, shared by the `robot_pins` example and the
//! robot tests.
//!
//! - `settle-awake` and `settle-asleep`: the working loop from 0 and hello
//!   at 0.5 s, then a settle at 1 s, which starts when hello ends. Pinned
//!   when the settle is given, when it starts, a quarter second into it, when
//!   the pose holds still, and 2.5 s after that; and the bits of the time
//!   it holds still from.
//! - `wake`: an asleep settle at 0, then at 3 s a wake with a mood change
//!   to the next mood in `MOODS` order and the working loop, as a stage's
//!   `set_state` gives them. Pinned asleep at 2.5 s, at the wake, and
//!   0.05, 0.25 and 0.6 s after it.
//! - `instant`: the working loop from 0 and hello at 0.5 s, then at 1 s a
//!   mood change to the next mood and an instant asleep settle, as a host
//!   under reduced motion gives them. Pinned at 1 s and 2 s, and the bits
//!   of the time it holds still from.

// The example and the tests each use only part of this module.
#![allow(dead_code)]

use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::motion::{Actor, Reaction, Rest, StatusLoop};
use avatar_3d::robot::build_with;
use avatar_small_robots::{mood_name, Mood, MOODS};

use crate::cases;
use crate::scripts::{next_mood, pose_digest};

/// When the settle scripts settle, and the instant script settles.
pub const SETTLE_AT: f64 = 1.0;
/// When the settle scripts play hello, before the settle.
pub const HELLO_AT: f64 = 0.5;
/// When the wake script wakes.
pub const WAKE_AT: f64 = 3.0;
/// The rest pins file, relative to the repository's `vectors/`.
pub const REST_PINS: &str = "robots-3d/rests.tsv";
/// The header comment of the rest pins file.
pub const REST_HEADER: &str =
    "# Pose digests and settle times of the 3D small robots' rest scripts.\n\
# Written only by `cargo run -p cortexkit-avatar-3d --example robot_pins -- --write`.";

/// One rest script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestScript {
    Settle(Rest),
    Wake,
    Instant,
}

/// Every rest script, in pin order.
pub fn rest_scripts() -> [RestScript; 4] {
    [
        RestScript::Settle(Rest::Awake),
        RestScript::Settle(Rest::Asleep),
        RestScript::Wake,
        RestScript::Instant,
    ]
}

impl RestScript {
    /// The script's name in pin labels.
    pub fn name(self) -> String {
        match self {
            RestScript::Settle(rest) => format!("settle-{}", rest.name()),
            RestScript::Wake => "wake".into(),
            RestScript::Instant => "instant".into(),
        }
    }

    /// An actor for `robot` starting in `mood` with the script's events.
    pub fn actor(self, robot: &Model, mood: Mood) -> Actor<'_> {
        let mut actor = Actor::new(robot, mood);
        match self {
            RestScript::Settle(rest) => {
                actor.set_loop(0.0, Some(StatusLoop::Working));
                actor.play(HELLO_AT, Reaction::Hello);
                actor.settle(SETTLE_AT, rest);
            }
            RestScript::Wake => {
                actor.settle(0.0, Rest::Asleep);
                actor.wake(WAKE_AT);
                actor.set_mood(WAKE_AT, next_mood(mood));
                actor.set_loop(WAKE_AT, Some(StatusLoop::Working));
            }
            RestScript::Instant => {
                actor.set_loop(0.0, Some(StatusLoop::Working));
                actor.play(HELLO_AT, Reaction::Hello);
                actor.set_mood(SETTLE_AT, next_mood(mood));
                actor.settle_instantly(SETTLE_AT, Rest::Asleep);
            }
        }
        actor
    }

    /// When a settle script's settle starts: once hello has ended.
    pub fn settle_start(robot: &Model) -> f64 {
        SETTLE_AT.max(HELLO_AT + robot.motion.reaction(Reaction::Hello).duration)
    }

    /// The times its poses are pinned at, labelled.
    pub fn pinned(self, actor: &Actor) -> Vec<(&'static str, f64)> {
        match self {
            RestScript::Settle(_) => {
                let start = Self::settle_start(actor.robot());
                let still = actor.settled_at().expect("a settled actor holds still");
                vec![
                    ("given", SETTLE_AT),
                    ("start", start),
                    ("easing", start + 0.25),
                    ("still", still),
                    ("held", still + 2.5),
                ]
            }
            RestScript::Wake => vec![
                ("asleep", WAKE_AT - 0.5),
                ("woken", WAKE_AT),
                ("opening", WAKE_AT + 0.05),
                ("lifting", WAKE_AT + 0.25),
                ("lifted", WAKE_AT + 0.6),
            ],
            RestScript::Instant => vec![("given", SETTLE_AT), ("held", SETTLE_AT + 1.0)],
        }
    }
}

/// The rest pins file's lines: one labelled SHA-256 for every corpus
/// genome, mood, rest script and pinned time, and the bits of each
/// settled script's time it holds still from.
pub fn rest_lines() -> Vec<String> {
    let mut lines = Vec::new();
    for (id, genome) in cases::corpus() {
        let robot = build_with(&genome, BuildOptions::untextured());
        for mood in MOODS {
            for script in rest_scripts() {
                let actor = script.actor(&robot, mood);
                let label = format!("rest/{id}/{}/{}", mood_name(mood), script.name());
                for (pin, t) in script.pinned(&actor) {
                    lines.push(format!("{label}/{pin}\t{}", pose_digest(&actor, t)));
                }
                if let Some(still) = actor.settled_at() {
                    lines.push(format!("{label}/settled\t{:016x}", still.to_bits()));
                }
            }
        }
    }
    lines
}

/// The committed rest pins' lines, without comments.
pub fn committed_rests() -> Vec<String> {
    let path = cases::vectors().join(REST_PINS);
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(str::to_owned)
        .collect()
}
