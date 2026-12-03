//! Speech: a robot talking, moved by the loudness of the voice it speaks
//! with.
//!
//! A host gives the voice's level about every 0.1 s while the robot
//! speaks, and 0 when the speech stops ([`super::ActorState::speak`]). A
//! level is the voice's linear amplitude, 1 at full scale (0 dBov, decibels relative to full scale): the
//! scale WebRTC's `audioLevel` uses, or the root mean square of samples in
//! −1 to 1. Each level is an event like the others, with the time it is
//! given, so the smoothed level at any time follows from the events
//! alone:
//!
//! - each level is read on a loudness scale: linear in decibels, from 0 at
//!   [`SPEECH_QUIET_DB`] to 1 at [`SPEECH_LOUD_DB`], held to 0 to 1;
//! - the target moves in a straight line from where it is to each new
//!   loudness over [`SPEECH_RAMP`], the host's interval, so levels given
//!   every 0.1 s move the robot on every frame, as interpolating between
//!   the samples does, one interval behind them;
//! - an envelope follows the target, rising with the time constant
//!   [`SPEECH_RISE`] and falling with [`SPEECH_FALL`]. Between the times at
//!   which the target's slope changes it is a closed-form exponential, and
//!   where it meets the target the rise and the fall swap at the exact time
//!   they meet;
//! - the smoothed level is the envelope less [`SPEECH_FLOOR`], rescaled to
//!   0 to 1. The floor is high enough that the level is exactly 0 once the
//!   level given has been 0 for [`SPEECH_HUSH`], so a robot that has
//!   stopped talking holds still, and a robot that never talks is posed
//!   exactly as before speech existed.
//!
//! The smoothed level nods and tilts the head a little, more on louder
//! syllables, over the idle layer and any status loop and under the
//! reactions, and raises the glow of the status lights; the renderer opens
//! the mouth by it ([`super::Pose::speech`]). A settle waits until the
//! speech has been quiet for [`SPEECH_HUSH`].

use super::math::{exp, ln};

/// Seconds the target takes to move to a level given: the interval at
/// which a host gives levels.
pub const SPEECH_RAMP: f64 = 0.1;

/// The envelope's time constant while it rises toward the target, in
/// seconds.
pub const SPEECH_RISE: f64 = 0.05;

/// The envelope's time constant while it falls toward the target, in
/// seconds.
pub const SPEECH_FALL: f64 = 0.1;

/// Seconds after the level 0 is given from which the smoothed level is
/// exactly 0, unless the robot speaks again: a settle waits for them.
pub const SPEECH_HUSH: f64 = 0.5;

/// The part of the envelope that moves nothing. Once the target is 0 the
/// envelope falls below it within [`SPEECH_HUSH`] however loud it was:
/// it falls from at most 1 by `exp(−(SPEECH_HUSH − SPEECH_RAMP) /
/// SPEECH_FALL)`, about 0.02.
pub const SPEECH_FLOOR: f64 = 0.08;

/// The level, in decibels below full scale, read as silence: quieter
/// levels move nothing.
pub const SPEECH_QUIET_DB: f64 = -40.0;

/// The level, in decibels below full scale, read as the loudest speech:
/// the mouth opens fully.
pub const SPEECH_LOUD_DB: f64 = -8.0;

/// Degrees the head nods forward at a smoothed level of 1, scaled by the
/// robot's energy.
pub const SPEECH_NOD: f64 = 2.5;

/// Degrees the head tilts toward the side that leads the robot's
/// one-sided gestures at a smoothed level of 1, scaled by its energy.
pub const SPEECH_TILT: f64 = 1.5;

/// The glow of the status lights at a smoothed level of 1.
pub const SPEECH_GLOW: f64 = 0.8;

/// A level given at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Given {
    at: f64,
    /// The loudness, 0 to 1.
    loudness: f64,
}

/// The target and the envelope just before a level is given.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Before {
    target: f64,
    envelope: f64,
}

/// A stretch of time over which a robot talks: from the first level above
/// silence to [`SPEECH_HUSH`] after the 0 that ends it; `None` until that 0
/// is given.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Talk {
    from: f64,
    hushed: Option<f64>,
}

impl Talk {
    /// When the stretch ends: [`SPEECH_HUSH`] after its first 0, or never.
    fn until(&self) -> f64 {
        self.hushed.map_or(f64::INFINITY, |z| z + SPEECH_HUSH)
    }
}

/// The levels an actor was given, and what follows from them.
#[derive(Clone, Debug, Default)]
pub(super) struct Speech {
    /// The target and the envelope just before the first level held: both
    /// 0 for an actor that has forgotten none.
    before: Before,
    given: Vec<Given>,
    /// The stretches the robot talked through, in time order, the latest
    /// last.
    talks: Vec<Talk>,
}

/// A level's loudness: linear in decibels from 0 at [`SPEECH_QUIET_DB`] to
/// 1 at [`SPEECH_LOUD_DB`], held to 0 to 1; 0 for 0 or less, and for NaN.
pub fn loudness(level: f64) -> f64 {
    if level.is_nan() || level <= 0.0 {
        return 0.0;
    }
    let db = 20.0 * ln(level) / std::f64::consts::LN_10;
    ((db - SPEECH_QUIET_DB) / (SPEECH_LOUD_DB - SPEECH_QUIET_DB)).clamp(0.0, 1.0)
}

/// The envelope `dur` seconds on from `envelope`, while the target moves
/// from `target` by `slope` per second: rising toward the target with
/// [`SPEECH_RISE`] while below it, falling with [`SPEECH_FALL`] while
/// above it. Where the two meet the envelope takes the target's way.
fn follow(envelope: f64, target: f64, slope: f64, dur: f64) -> f64 {
    if dur <= 0.0 {
        return envelope;
    }
    let tau = |gap: f64| {
        if gap > 0.0 || (gap == 0.0 && slope > 0.0) {
            SPEECH_RISE
        } else {
            SPEECH_FALL
        }
    };
    // The gap d = target − envelope obeys d′ = slope − d / τ, so
    // d(s) = slope·τ + (d₀ − slope·τ)·e^(−s/τ).
    let gap = target - envelope;
    let t0 = tau(gap);
    let drift = slope * t0;
    let mut meet = f64::INFINITY;
    if gap != 0.0 && drift != 0.0 && (gap > 0.0) != (drift > 0.0) {
        // The gap closes at e^(−s/τ) = drift / (drift − gap).
        meet = t0 * ln(1.0 - gap / drift);
    }
    if meet >= dur {
        let d = drift + (gap - drift) * exp(-dur / t0);
        return target + slope * dur - d;
    }
    // From where they meet the envelope follows the target's own way.
    let t1 = if slope > 0.0 {
        SPEECH_RISE
    } else {
        SPEECH_FALL
    };
    let rest = dur - meet;
    let d = slope * t1 * (1.0 - exp(-rest / t1));
    target + slope * dur - d
}

/// The target `s` seconds after a level is given, and how fast it moves
/// then, from `from` toward `to`.
fn ramp(from: f64, to: f64, s: f64) -> (f64, f64) {
    if s < SPEECH_RAMP {
        let slope = (to - from) / SPEECH_RAMP;
        (from + slope * s, slope)
    } else {
        (to, 0.0)
    }
}

/// The target and the envelope `s` seconds after `given`, from `before`.
fn after(before: Before, given: Given, s: f64) -> Before {
    let (from, to) = (before.target, given.loudness);
    let first = s.min(SPEECH_RAMP);
    let slope = (to - from) / SPEECH_RAMP;
    let mut envelope = follow(before.envelope, from, slope, first);
    if s > SPEECH_RAMP {
        envelope = follow(envelope, to, 0.0, s - SPEECH_RAMP);
    }
    Before {
        target: ramp(from, to, s).0,
        envelope,
    }
}

impl Speech {
    /// Takes the level `level` given at `t`, no earlier than the last. A
    /// level as loud as the one before moves nothing: the target is already
    /// on its way there, and keeps its pace.
    pub fn speak(&mut self, t: f64, level: f64) {
        let loudness = loudness(level);
        if self.given.last().map_or(0.0, |g| g.loudness) != loudness {
            self.given.push(Given { at: t, loudness });
        }
        let talking = loudness > 0.0;
        match self.talks.last_mut() {
            Some(talk) if talk.until() > t || (talking && talk.until() == t) => {
                // Talking again before the stretch has ended keeps it open.
                if talking {
                    talk.hushed = None;
                } else if talk.hushed.is_none() {
                    talk.hushed = Some(t);
                }
            }
            _ if talking => self.talks.push(Talk {
                from: t,
                hushed: None,
            }),
            _ => {}
        }
    }

    /// The target and the envelope at `t`.
    fn state(&self, t: f64) -> Before {
        let mut before = self.before;
        let Some(first) = self.given.first() else {
            return before;
        };
        if t < first.at {
            return before;
        }
        for (i, g) in self.given.iter().enumerate() {
            let end = self.given.get(i + 1).map(|n| n.at);
            match end {
                Some(next) if next <= t => before = after(before, *g, next - g.at),
                _ => return after(before, *g, t - g.at),
            }
        }
        before
    }

    /// The smoothed level at `t`, 0 to 1: exactly 0 while the envelope is
    /// at or below [`SPEECH_FLOOR`].
    pub fn level(&self, t: f64) -> f64 {
        let envelope = self.state(t).envelope;
        if envelope <= SPEECH_FLOOR {
            0.0
        } else {
            ((envelope - SPEECH_FLOOR) / (1.0 - SPEECH_FLOOR)).min(1.0)
        }
    }

    /// The earliest time from `t` on that no stretch of talking holds:
    /// `t` itself, the end of the stretch holding it, or infinity while
    /// that stretch has not been given its 0.
    pub fn quiet_from(&self, t: f64) -> f64 {
        let mut quiet = t;
        for talk in &self.talks {
            if talk.from <= quiet && quiet < talk.until() {
                quiet = talk.until();
            }
        }
        quiet
    }

    /// The time from which the smoothed level is 0 for good, as far as
    /// the levels given so far go: minus infinity for an actor that never
    /// talked, infinity while the latest stretch of talking has not been
    /// given its 0.
    pub fn still_from(&self) -> f64 {
        self.talks.last().map_or(f64::NEG_INFINITY, Talk::until)
    }

    /// Forgets the levels given before `t` but the latest of them, keeping
    /// the target and the envelope just before that one, so the smoothed
    /// level at `t` and later is what it was; and the stretches of talking
    /// that ended before `t`.
    pub fn forget_before(&mut self, t: f64) {
        if let Some(k) = self.given.iter().rposition(|g| g.at <= t) {
            if k > 0 {
                // The state just before level k is the one level k − 1
                // reaches at k's time, worked out step by step as `state`
                // works it out, so later levels give the same bits.
                let mut before = self.before;
                for pair in self.given[..=k].windows(2) {
                    before = after(before, pair[0], pair[1].at - pair[0].at);
                }
                self.before = before;
                self.given.drain(..k);
            }
        }
        let ended = self
            .talks
            .iter()
            .take_while(|talk| talk.until() < t)
            .count();
        // The latest stretch stays, so the time the speech went still is
        // kept.
        self.talks
            .drain(..ended.min(self.talks.len().saturating_sub(1)));
    }
}
