//! The Wild creatures' motion scripts, shared by the `wild_pins` example
//! and the Wild tests, and the pose pins they give.
//!
//! Every corpus genome (see `meshes.rs`), built at version 3 without
//! textures, runs every script in every mood. Built at version 5 it runs
//! every script in the Blocked mood, the one mood whose posture version 5
//! changes, and so it does at version 6, which moves its grown parts as
//! version 5 moves its own. The scripts are: idle only, to 3 s; each reaction started at 0, to its end; each status loop
//! started at 0, for two periods; a mood change at 1 s to the next mood in
//! `MOODS` order (sleepy wraps to neutral), to 3 s; one composed case (the
//! working loop from 0, hello at 0.5 s and the same mood change at 1 s), to
//! the latest of 3 s, hello's end and two working periods; a settle awake
//! and a settle asleep at 1 s over the working loop, each to 5 s; and a
//! speech, a level every 0.1 s from 0.5 s to 2 s and then silence, over
//! the same mood change, to 3.5 s. A script's end bounds its sampling only.

// The example and the tests each use only part of this module.
#![allow(dead_code)]

use std::fs;

use avatar_3d::model::Model;
use avatar_3d::motion::{
    pose_bytes, Actor, Reaction, Rest, StatusLoop, REACTIONS, RESTS, STATUS_LOOPS,
};
use avatar_small_robots::{mood_name, Mood, MOODS};
use avatar_svg::wild::Generation;
use sha2::{Digest, Sha256};

use crate::meshes::{corpus, vectors};
use crate::models::{model, model_at};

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
/// The pose pins file, relative to the repository's `vectors/`.
pub const POSE_PINS: &str = "wild-3d/poses.tsv";
/// The pose pins file's comment lines.
pub const POSE_HEADER: &str =
    "# Pose digests of the Wild corpus genomes' motion scripts, built at version 3 \
without textures, then at version 5 and at version 6 in the Blocked mood alone. Written only by\n# \
`cargo run -p cortexkit-avatar-3d --example wild_pins -- --write`.";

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

    /// Every 1/60 s from 0 to the script's end, and the end itself.
    pub fn frames(self, model: &Model) -> Vec<f64> {
        let end = self.end(model);
        let mut out: Vec<f64> = (0..)
            .map(|k| f64::from(k) / 60.0)
            .take_while(|t| *t <= end)
            .collect();
        if out.last() != Some(&end) {
            out.push(end);
        }
        out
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

/// The pose pins file's lines: one labelled SHA-256 for every corpus
/// genome, mood, script and pinned time at version 3, then for every
/// corpus genome, script and pinned time in the Blocked mood at version 5,
/// labelled `pose/corpus/<id>/V5/blocked/...`, and the same at version 6.
pub fn pose_lines() -> Vec<String> {
    let corpus = corpus();
    let mut lines = Vec::new();
    for (id, genome) in &corpus {
        let model = model(genome);
        for mood in MOODS {
            for script in scripts() {
                let actor = script.actor(&model, mood);
                for (label, t) in script.pinned(&model) {
                    lines.push(format!(
                        "pose/corpus/{id}/{}/{}/{label}\t{}",
                        mood_name(mood),
                        script.name(),
                        pose_digest(&actor, t)
                    ));
                }
            }
        }
    }
    for (generation, version) in [(Generation::V5, "V5"), (Generation::V6, "V6")] {
        for (id, genome) in &corpus {
            let model = model_at(genome, generation);
            for script in scripts() {
                let actor = script.actor(&model, Mood::Blocked);
                for (label, t) in script.pinned(&model) {
                    lines.push(format!(
                        "pose/corpus/{id}/{version}/{}/{}/{label}\t{}",
                        mood_name(Mood::Blocked),
                        script.name(),
                        pose_digest(&actor, t)
                    ));
                }
            }
        }
    }
    lines
}

/// The committed pose pins' lines, without comments.
pub fn committed_poses() -> Vec<String> {
    let path = vectors().join(POSE_PINS);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(str::to_owned)
        .collect()
}
