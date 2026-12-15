//! The motion scripts the 3D Wild++, Pixel critters, Sprouts and Knitted
//! toys pose pins run, shared by their pins examples and tests, as Wild's
//! are (`examples/wild_pins/poses.rs`).
//!
//! Each script runs in every mood. The scripts are: idle only, to 3 s;
//! each reaction started at 0, to its end; each status loop started at 0,
//! for two periods; a mood change at 1 s to the next mood in `MOODS` order
//! (sleepy wraps to neutral), to 3 s; one composed case (the working loop
//! from 0, hello at 0.5 s and the same mood change at 1 s), to the latest of
//! 3 s, hello's end and two working periods; a settle awake and a settle
//! asleep at 1 s over the working loop, each to 5 s; and a speech, a level
//! every 0.1 s from 0.5 s to 2 s and then silence, over the same mood
//! change, to 3.5 s. A script's end bounds its sampling only.

// The examples and the tests each use only part of this module.
#![allow(dead_code)]

use std::fs;
use std::path::Path;

use avatar_3d::model::Model;
use avatar_3d::motion::{
    pose_bytes, Actor, Reaction, Rest, StatusLoop, REACTIONS, RESTS, STATUS_LOOPS,
};
use avatar_small_robots::{mood_name, Mood, MOODS};
use sha2::{Digest, Sha256};

/// When the mood-change, composed, settle and speech scripts change the
/// mood or settle.
pub const MOOD_CHANGE_AT: f64 = 1.0;
/// When the composed script starts its reaction.
pub const COMPOSED_REACTION_AT: f64 = 0.5;
/// The end of the idle and mood-change scripts, and the least end of the
/// composed one.
pub const IDLE_END: f64 = 3.0;
/// The end of the settle scripts.
pub const SETTLE_END: f64 = 5.0;
/// The end of the speech script.
pub const SPEECH_END: f64 = 3.5;
/// When the speech script's first level is given.
pub const SPEAK_FROM: f64 = 0.5;
/// The speech script's levels, one every 0.1 s from [`SPEAK_FROM`], then 0.
pub const LEVELS: [f64; 15] = [
    0.2, 0.6, 0.9, 0.4, 0.8, 1.0, 0.3, 0.7, 0.5, 0.9, 0.6, 0.2, 0.8, 0.4, 0.7,
];
/// Times pinned in every script, even past its end.
pub const PINNED: [(&str, f64); 3] = [("t0", 0.0), ("t1.25", 1.25), ("t2.5", 2.5)];

/// One motion script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    Idle,
    React(Reaction),
    Loop(StatusLoop),
    MoodChange,
    Composed,
    Settle(Rest),
    Speech,
}

/// Every script, in pin order.
pub fn scripts() -> Vec<Script> {
    let mut out = vec![Script::Idle];
    out.extend(REACTIONS.map(Script::React));
    out.extend(STATUS_LOOPS.map(Script::Loop));
    out.push(Script::MoodChange);
    out.push(Script::Composed);
    out.extend(RESTS.map(Script::Settle));
    out.push(Script::Speech);
    out
}

/// The mood after `m` in `MOODS` order; sleepy wraps to neutral.
pub fn next_mood(m: Mood) -> Mood {
    let i = MOODS.iter().position(|x| *x == m).expect("a listed mood");
    MOODS[(i + 1) % MOODS.len()]
}

impl Script {
    /// The script's name in pin labels.
    pub fn name(self) -> String {
        match self {
            Script::Idle => "idle".into(),
            Script::React(r) => r.name().into(),
            Script::Loop(l) => format!("loop.{}", l.name()),
            Script::MoodChange => "mood-change".into(),
            Script::Composed => "composed".into(),
            Script::Settle(r) => format!("settle.{}", r.name()),
            Script::Speech => "speech".into(),
        }
    }

    /// The reaction the script plays, with its start time.
    pub fn reaction(self) -> Option<(f64, Reaction)> {
        match self {
            Script::React(r) => Some((0.0, r)),
            Script::Composed => Some((COMPOSED_REACTION_AT, REACTIONS[0])),
            _ => None,
        }
    }

    /// The status loop the script runs from 0.
    pub fn status_loop(self) -> Option<StatusLoop> {
        match self {
            Script::Loop(l) => Some(l),
            Script::Composed | Script::Settle(_) => Some(STATUS_LOOPS[0]),
            _ => None,
        }
    }

    /// Whether the script changes the mood at [`MOOD_CHANGE_AT`].
    pub fn changes_mood(self) -> bool {
        matches!(self, Script::MoodChange | Script::Composed | Script::Speech)
    }

    /// The times and levels of the voice the script speaks with.
    pub fn levels(self) -> Vec<(f64, f64)> {
        if self != Script::Speech {
            return Vec::new();
        }
        let mut out: Vec<(f64, f64)> = LEVELS
            .iter()
            .enumerate()
            .map(|(i, &l)| (SPEAK_FROM + 0.1 * i as f64, l))
            .collect();
        out.push((SPEAK_FROM + 0.1 * LEVELS.len() as f64, 0.0));
        out
    }

    /// An actor for `model` starting in `mood` with the script's events.
    pub fn actor(self, model: &Model, mood: Mood) -> Actor<'_> {
        let mut actor = Actor::new(model, mood);
        if let Some(l) = self.status_loop() {
            actor.set_loop(0.0, Some(l));
        }
        if let Some((at, r)) = self.reaction() {
            actor.play(at, r);
        }
        if self.changes_mood() {
            actor.set_mood(MOOD_CHANGE_AT, next_mood(mood));
        }
        if let Script::Settle(rest) = self {
            actor.settle(MOOD_CHANGE_AT, rest);
        }
        for (t, level) in self.levels() {
            actor.speak(t, level);
        }
        actor
    }

    /// The end of the script's sampling.
    pub fn end(self, model: &Model) -> f64 {
        let m = &model.motion;
        match self {
            Script::Idle | Script::MoodChange => IDLE_END,
            Script::React(r) => m.reaction(r).duration,
            Script::Loop(l) => 2.0 * m.status_loop(l).duration,
            Script::Composed => {
                let (at, r) = self.reaction().expect("the composed script reacts");
                let period = m
                    .status_loop(self.status_loop().expect("the composed script loops"))
                    .duration;
                IDLE_END.max(at + m.reaction(r).duration).max(2.0 * period)
            }
            Script::Settle(_) => SETTLE_END,
            Script::Speech => SPEECH_END,
        }
    }

    /// The times its poses are pinned at, labelled: [`PINNED`], and the
    /// reaction's peak and end when it has one.
    pub fn pinned(self, model: &Model) -> Vec<(&'static str, f64)> {
        let mut out = PINNED.to_vec();
        if let Some((at, r)) = self.reaction() {
            let clip = model.motion.reaction(r);
            out.push(("peak", at + clip.peak.expect("every reaction has a peak")));
            out.push(("end", at + clip.duration));
        }
        out
    }

    /// Every `1 / rate` s from 0 to the script's end, and the end itself.
    pub fn frames_at(self, model: &Model, rate: f64) -> Vec<f64> {
        let end = self.end(model);
        let mut out: Vec<f64> = (0..)
            .map(|k| f64::from(k) / rate)
            .take_while(|t| *t <= end)
            .collect();
        if out.last() != Some(&end) {
            out.push(end);
        }
        out
    }

    /// Every 1/60 s from 0 to the script's end, and the end itself.
    pub fn frames(self, model: &Model) -> Vec<f64> {
        self.frames_at(model, 60.0)
    }
}

/// A pose's SHA-256 in hex.
pub fn pose_digest(actor: &Actor, t: f64) -> String {
    let bytes = pose_bytes(&actor.evaluate(t)).expect("a pose is finite");
    Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The pose pins' lines for the labelled models: one labelled SHA-256 for
/// every model, mood, script and pinned time.
pub fn pose_lines<'a>(models: impl IntoIterator<Item = (&'a str, &'a Model)>) -> Vec<String> {
    mood_pose_lines(models, &MOODS)
}

/// The pose pins' lines for the labelled models: every mood of each model
/// whose label `all` picks, then the Blocked mood alone of each model whose
/// label `blocked` picks, for a version that differs from the one before in
/// its Blocked mood alone.
pub fn pose_pins(
    built: &[(&str, &Model)],
    all: fn(&str) -> bool,
    blocked: fn(&str) -> bool,
) -> Vec<String> {
    let mut lines = pose_lines(built.iter().copied().filter(|(l, _)| all(l)));
    lines.extend(mood_pose_lines(
        built.iter().copied().filter(|(l, _)| blocked(l)),
        &[Mood::Blocked],
    ));
    lines
}

/// The pose pins' lines for the labelled models in `moods` only: one
/// labelled SHA-256 for every model, mood of `moods`, script and pinned
/// time, as [`pose_lines`] writes them.
pub fn mood_pose_lines<'a>(
    models: impl IntoIterator<Item = (&'a str, &'a Model)>,
    moods: &[Mood],
) -> Vec<String> {
    let mut lines = Vec::new();
    for (label, model) in models {
        for &mood in moods {
            for script in scripts() {
                let actor = script.actor(model, mood);
                for (time, t) in script.pinned(model) {
                    lines.push(format!(
                        "pose/{label}/{}/{}/{time}\t{}",
                        mood_name(mood),
                        script.name(),
                        pose_digest(&actor, t)
                    ));
                }
            }
        }
    }
    lines
}

/// The pins file at `path`'s lines, without comments.
pub fn committed_lines(path: &Path) -> Vec<String> {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(str::to_owned)
        .collect()
}
