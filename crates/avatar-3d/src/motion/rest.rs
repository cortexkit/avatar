//! Rest: a robot settling into a pose that no later time changes, awake
//! or asleep, and waking from it.
//!
//! A settle and a wake are events like the others, each with the time it
//! is given, so the pose at rest, and the time from which it holds, follow
//! from the events alone. A settle starts once the reactions playing when
//! it is given have ended, or at once when none plays; from its start:
//!
//! - the idle layer fades out over [`IDLE_BLEND`], breathing included, and
//!   no idle blink starts while the robot rests; one under way completes,
//!   so the eyes end open;
//! - a status loop running fades out over [`LOOP_BLEND`] and stays off
//!   after a wake, and a loop started while the robot rests never plays;
//! - [`Rest::Asleep`] eases into the asleep pose over [`ASLEEP_EASE`],
//!   its face swapping to [`ASLEEP_FACE`] once the eyes have shut, and
//!   [`Rest::Awake`] lifts out of it over [`WAKE_LIFT`], the eyes opening
//!   as a swap blink opens them.
//!
//! A wake undoes the rest from the pose it reached: the idle layer fades
//! back in from nothing over [`IDLE_BLEND`], the mood's face swaps back
//! while the eyes are still shut, and the asleep pose lifts over
//! [`WAKE_LIFT`], the eyes opening at once. An instant settle reaches its
//! rest at its own time: whatever was given before it (mood blends and
//! face swaps, reactions, status loops, a blink under way) counts as over
//! there, and nothing fades.

use avatar_small_robots::Mood;

use super::actor::{IDLE_BLEND, LOOP_BLEND};
use super::idle::BLINK_LENGTH;
use super::math::{lerp, smooth};

/// How a settled robot rests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Rest {
    /// Still in the mood's posture, with the eyes open.
    Awake,
    /// Asleep: the neutral face ([`ASLEEP_FACE`]) with every eye shut (the
    /// blinking textures), whatever the mood, so no mood shows in its
    /// sleep; the head dropped and lolling toward the side that leads the
    /// robot's one-sided gestures ([`super::MotionParams::lead`]), the body
    /// sunk a little, the arms slack, the antennae drooped as at the lowest
    /// point of the sleepy status loop, hover gear sunk to the low point of
    /// its bob with its jet turned down, and the status lights dimmed to
    /// [`ASLEEP_LAMP`]. The posture stays the mood's underneath, and the
    /// mood's face comes back on waking.
    Asleep,
}

/// The face set an asleep robot shows, whatever its mood. It swaps in once
/// the eyes have shut ([`EYES_SHUT_AFTER`] and their closing), and the
/// mood's own face swaps back at the wake, while they are still shut.
pub const ASLEEP_FACE: Mood = Mood::Neutral;

/// The rests, in the order every list of them uses.
pub const RESTS: [Rest; 2] = [Rest::Awake, Rest::Asleep];

impl Rest {
    /// The rest's name: `awake` or `asleep`.
    pub fn name(self) -> &'static str {
        match self {
            Rest::Awake => "awake",
            Rest::Asleep => "asleep",
        }
    }
}

/// Seconds a robot takes to ease into the asleep pose.
pub const ASLEEP_EASE: f64 = 1.6;

/// Seconds a woken robot, or one settling awake from the asleep pose,
/// takes to lift out of it.
pub const WAKE_LIFT: f64 = 0.5;

/// The scale of the status lights' emission in the asleep pose
/// ([`super::Pose::lamp`]).
pub const ASLEEP_LAMP: f64 = 0.45;

/// Seconds into an asleep settle at which the eyes start to close.
pub const EYES_SHUT_AFTER: f64 = 0.6;

/// Seconds the eyes take to close once they start.
const EYES_CLOSING: f64 = 0.12;

/// Seconds into an asleep settle at which [`ASLEEP_FACE`] swaps in: once
/// the eyes are fully shut, so the swap never shows.
const ASLEEP_FACE_AT: f64 = EYES_SHUT_AFTER + EYES_CLOSING;

/// Seconds the eyes stay shut on waking before they open, and the seconds
/// they take to open, as a swap blink opens them. They are held a little
/// longer than a swap blink holds them, so a frame drawn at a low rate
/// still finds them shut when the mood's face swaps back.
const EYES_HELD: f64 = 0.04;
const EYES_OPENING: f64 = 0.08;

/// Seconds after a wake, or an awake settle, at which the mood's face
/// swaps back in for [`ASLEEP_FACE`], while the eyes are still held shut.
/// Later than the wake itself, so the frame that takes the wake still
/// draws the still pose.
const FACE_BACK_AT: f64 = 0.03;

/// Seconds into the sleepy status loop at its lowest point, where its nod
/// and its antennae droop most deeply. The asleep pose holds its head and
/// antennae there.
pub(super) const SLEEPY_LOW: f64 = 3.2;

/// How much further the asleep head nods, as a share of the sleepy loop's
/// nod at its lowest point. Kept small: a deep forward nod reads as sad,
/// where a head lolling to one side reads as asleep.
pub(super) const ASLEEP_NOD: f64 = 0.2;

/// How far the asleep head lolls toward the side that leads the robot's
/// one-sided gestures, as a share of the sleepy loop's nod at its lowest
/// point.
pub(super) const ASLEEP_LOLL: f64 = 0.9;

/// How far the asleep body sinks, as a share of the robot's height.
pub(super) const ASLEEP_SLUMP: f64 = 0.012;

/// The share of the hover jet's thrust kept in the asleep pose.
pub(super) const ASLEEP_THRUST: f64 = 0.7;

/// Seconds after a rest change starts by which it has done everything it
/// does: its longest ease, a loop's fade and a blink's length, with room
/// to spare. A change this old that a later one follows is no longer
/// needed once that one is this old too.
pub(super) const REST_REACH: f64 = 3.0;

/// Seconds past the last moment anything moves that
/// [`super::ActorState::settled_at`] adds, so floating-point rounding
/// never leaves an ease a hair short of its end.
pub(super) const STILL_MARGIN: f64 = 0.001;

/// One settle or wake as the actor holds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Change {
    /// When it was given.
    pub at: f64,
    /// When it takes effect: `at` for a wake or an instant settle, else the
    /// later of `ready` and the end of the talking that holds `ready`
    /// ([`super::speech`]), which is infinite while that talking goes on.
    pub start: f64,
    /// When a settle would take effect but for talking: the later of `at`
    /// and the end of the reactions playing then; `start` otherwise.
    pub ready: f64,
    /// The rest settled into; `None` for a wake.
    pub rest: Option<Rest>,
    /// Whether the settle reaches its rest at once.
    pub instant: bool,
}

/// The changes that take effect, in order. A settle is cancelled when the
/// next change is given at or before its start, so it never begins; a wake
/// is cancelled when the next change is a settle that starts at the same
/// time, as the robot never stirs between them. The starts of the changes
/// kept never decrease.
pub(super) fn effective(changes: &[Change]) -> Vec<Change> {
    changes
        .iter()
        .enumerate()
        .filter(|&(i, c)| match changes.get(i + 1) {
            None => true,
            Some(n) => match c.rest {
                Some(_) => n.at > c.start,
                None => !(n.rest.is_some() && n.start <= c.at),
            },
        })
        .map(|(_, c)| *c)
        .collect()
}

/// A stretch of time a robot rests through: from the start of a settle
/// to the next wake, or for ever.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Resting {
    pub start: f64,
    pub end: f64,
}

impl Resting {
    fn holds(&self, t: f64) -> bool {
        self.start <= t && t < self.end
    }
}

/// The stretches the effective changes `eff` rest through, in time order.
pub(super) fn resting(eff: &[Change]) -> Vec<Resting> {
    let mut out: Vec<Resting> = Vec::new();
    let mut open = false;
    for c in eff {
        match c.rest {
            Some(_) if !open => {
                out.push(Resting {
                    start: c.start,
                    end: f64::INFINITY,
                });
                open = true;
            }
            Some(_) => {}
            None if open => {
                out.last_mut().expect("a stretch is open").end = c.at;
                open = false;
            }
            None => {}
        }
    }
    out
}

/// How a status loop started at `at` meets the robot's rests.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum LoopRest {
    /// No rest begins while it runs.
    Runs,
    /// The rest beginning at this time stops it.
    StopsAt(f64),
    /// It starts while the robot rests, and never plays.
    Never,
}

/// How a status loop started at `at` meets the rests `stretches`.
pub(super) fn loop_rest(at: f64, stretches: &[Resting]) -> LoopRest {
    match stretches.iter().find(|s| s.end > at) {
        None => LoopRest::Runs,
        Some(s) if s.start <= at => LoopRest::Never,
        Some(s) => LoopRest::StopsAt(s.start),
    }
}

/// The latest instant settle of `eff` that starts by `t`: everything given
/// at or before it is over from then on.
pub(super) fn cut(eff: &[Change], t: f64) -> Option<f64> {
    eff.iter()
        .filter(|c| c.instant && c.rest.is_some() && c.start <= t)
        .map(|c| c.start)
        .fold(None, |a: Option<f64>, s| Some(a.map_or(s, |a| a.max(s))))
}

/// Whether the latest change of `eff` started by `t` is an instant settle,
/// so the robot holds its rest without any ease.
pub(super) fn instant_at(eff: &[Change], t: f64) -> bool {
    eff.iter()
        .rfind(|c| c.start <= t)
        .is_some_and(|c| c.instant && c.rest.is_some())
}

/// The stretches of time, `(from, until)`, over which the changes of `eff`
/// show [`ASLEEP_FACE`]: from an asleep settle's face swap (at once when
/// instant) to [`FACE_BACK_AT`] after the next awake settle or wake. A
/// robot woken before its eyes shut never shows it.
pub(super) fn asleep_faces(eff: &[Change]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut on: Option<f64> = None;
    for c in eff {
        match c.rest {
            Some(Rest::Asleep) => {
                if on.is_none() {
                    on = Some(if c.instant {
                        c.start
                    } else {
                        c.start + ASLEEP_FACE_AT
                    });
                }
            }
            _ => {
                if let Some(from) = on.take() {
                    if c.start > from {
                        let back = if c.instant { 0.0 } else { FACE_BACK_AT };
                        out.push((from, c.start + back));
                    }
                }
            }
        }
    }
    if let Some(from) = on {
        out.push((from, f64::INFINITY));
    }
    out
}

/// The rest's levels at a time, each 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Levels {
    /// How far the idle layer is faded out.
    pub quiet: f64,
    /// How far the asleep pose is eased in.
    pub sleep: f64,
    /// How shut the asleep eyes are.
    pub shut: f64,
}

/// `v` moved toward `target` by `a`: exactly `target` once `a` reaches 1,
/// so a finished ease leaves no rounding behind to move later.
fn toward(v: f64, target: f64, a: f64) -> f64 {
    if a >= 1.0 {
        target
    } else {
        lerp(v, target, a)
    }
}

/// The rest's levels at `t` from the changes of `eff` that start by both
/// `t` and `limit`, each moving every level from where the changes before
/// it left it. An ease moves nothing at its start, so a level never jumps
/// but at an instant settle.
pub(super) fn levels(eff: &[Change], t: f64, limit: f64) -> Levels {
    let mut l = Levels::default();
    for c in eff {
        if c.start > t || c.start > limit {
            continue;
        }
        let x = t - c.start;
        let ease = |shift: f64, length: f64| {
            if c.instant {
                1.0
            } else {
                smooth((x - shift) / length)
            }
        };
        match c.rest {
            Some(Rest::Asleep) => {
                l.quiet = toward(l.quiet, 1.0, ease(0.0, IDLE_BLEND));
                l.sleep = toward(l.sleep, 1.0, ease(0.0, ASLEEP_EASE));
                l.shut = toward(l.shut, 1.0, ease(EYES_SHUT_AFTER, EYES_CLOSING));
            }
            rest => {
                let quiet = if rest.is_some() { 1.0 } else { 0.0 };
                l.quiet = toward(l.quiet, quiet, ease(0.0, IDLE_BLEND));
                l.sleep = toward(l.sleep, 0.0, ease(0.0, WAKE_LIFT));
                l.shut = toward(l.shut, 0.0, ease(EYES_HELD, EYES_OPENING));
            }
        }
    }
    l
}

/// The weight at `t` of an idle blink starting at `start`, with the idle
/// layer's own weight `idle`: none when it starts while the robot rests or
/// before an instant settle started by `t`; otherwise `idle` less the
/// quiet the rest changes started by `start` give at `t`. A blink under
/// way when a settle begins so completes, and one after a wake fades in
/// with the idle layer.
pub(super) fn blink_weight(
    eff: &[Change],
    stretches: &[Resting],
    t: f64,
    start: f64,
    idle: f64,
) -> f64 {
    if cut(eff, t).is_some_and(|r| start < r) || stretches.iter().any(|s| s.holds(start)) {
        return 0.0;
    }
    idle * (1.0 - levels(eff, t, start).quiet)
}

/// The time by which the changes of `eff` starting at or after `from`
/// have finished moving the levels; an instant settle moves nothing after
/// its start. Changes before `from` count only for whether the robot may
/// be asleep, so whether a wake or an awake settle has eyes to open.
pub(super) fn levels_done(eff: &[Change], from: f64) -> f64 {
    let mut done = f64::NEG_INFINITY;
    let mut asleep = false;
    for c in eff {
        let length = match c.rest {
            Some(Rest::Asleep) => ASLEEP_EASE
                .max(IDLE_BLEND)
                .max(EYES_SHUT_AFTER + EYES_CLOSING),
            _ if asleep => IDLE_BLEND.max(WAKE_LIFT).max(EYES_HELD + EYES_OPENING),
            _ => IDLE_BLEND,
        };
        asleep |= c.rest == Some(Rest::Asleep);
        if c.start >= from {
            done = done.max(c.start + if c.instant { 0.0 } else { length });
        }
    }
    done
}

/// The blinks of `blinks_open` (their start times) that may show past
/// `from`: those that start outside every rest and after every instant
/// settle `cut` names, each with the time it ends.
pub(super) fn blink_tails<'a>(
    blinks_open: &'a [f64],
    stretches: &'a [Resting],
    cut: Option<f64>,
) -> impl Iterator<Item = f64> + 'a {
    blinks_open
        .iter()
        .filter(move |&&b| !cut.is_some_and(|r| b < r) && !stretches.iter().any(|s| s.holds(b)))
        .map(|b| b + BLINK_LENGTH)
}

/// Whether a loop's fade out under a rest beginning at `stop` is over by
/// `t`.
pub(super) fn faded(t: f64, stop: f64) -> bool {
    (t - stop) / LOOP_BLEND >= 1.0
}
