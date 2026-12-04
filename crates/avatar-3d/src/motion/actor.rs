//! The actor: one robot's events, and the pose they give at any time.

use std::collections::BTreeSet;

use avatar_small_robots::{Mood, MOODS};

use super::clip::{sample_keys, Clip, Mode, TrackPath};
use super::floor::Floor;
use super::idle::{swap_blink, SWAP_LEAD};
use super::math::{
    add, clamp, compose, lerp, m_mul, q_from_euler, q_mul, q_slerp, smooth, Quat, IDENTITY, M4, V3,
};
use super::rest::{
    self, Change, LoopRest, Rest, Resting, ASLEEP_FACE, ASLEEP_LAMP, ASLEEP_LOLL, ASLEEP_NOD,
    ASLEEP_SLUMP, ASLEEP_THRUST, REST_REACH, SLEEPY_LOW, STILL_MARGIN,
};
use super::rig::{MoodPose, Reaction, StatusLoop};
use super::speech::{Speech, SPEECH_GLOW, SPEECH_NOD, SPEECH_TILT};
use super::Pose;
use crate::model::Model;

/// Seconds a mood change takes to blend the posture.
pub const MOOD_BLEND: f64 = 0.4;
/// Seconds a status loop takes to fade in or out.
pub const LOOP_BLEND: f64 = 0.5;
/// Seconds the idle layer takes to pause or resume.
pub const IDLE_BLEND: f64 = 0.3;
/// Seconds a reaction fades out when another replaces it.
pub const REACT_CUT: f64 = 0.15;
/// Seconds a face swap stays in effect after it: its blink has opened
/// 0.09 s after the swap ([`swap_blink`]), and the blink of a later swap
/// looks 1e-6 s before that swap to see whether the face really changes
/// there. [`ActorState::forget_before`] keeps a swap until this long after
/// it.
pub const SWAP_TAIL: f64 = 0.1;

/// One robot's events, each with its start time in seconds, and the pose
/// they give at any time: a robot reference plus an [`ActorState`].
///
/// A pose depends only on the robot, the events and the time asked for:
/// the actor keeps no history, so times may be evaluated in any order and
/// give the same poses. Events of each kind are given in time order; a
/// later query sees an ended reaction contribute nothing and a status loop
/// still running. Settles and wakes are one kind ([`super::rest`]), and
/// speaking levels another ([`super::speech`]).
#[derive(Clone, Debug)]
pub struct Actor<'a> {
    robot: &'a Model,
    state: ActorState,
}

/// Everything an [`Actor`] holds but the robot: its events and the floor
/// data measured from the robot. It owns all of it, so it can live beside
/// a shared robot; each call that reads the robot takes it as an argument,
/// and that must be the robot the state was made for.
///
/// The calls behave as [`Actor`]'s do. [`ActorState::forget_before`]
/// drops the events whose effects are over, so a state that lives as long
/// as its robot stays small.
#[derive(Clone, Debug)]
pub struct ActorState {
    base: Mood,
    idle_base: bool,
    moods: Vec<(f64, Mood)>,
    loops: Vec<(f64, Option<StatusLoop>)>,
    reactions: Vec<Played>,
    idles: Vec<(f64, bool)>,
    rests: Vec<Change>,
    speech: Speech,
    latest: Latest,
    floor: Floor,
}

/// A reaction played at a time.
#[derive(Clone, Copy, Debug)]
struct Played {
    at: f64,
    reaction: Reaction,
    /// The reaction played next, with its start time, once
    /// [`ActorState::forget_before`] has dropped it from the list: it still
    /// decides when this one fades out and when this one's face span ends.
    /// `None` while that reaction is the next entry of the list, or there
    /// is none.
    next: Option<(f64, Reaction)>,
}

/// The start time of the latest event of each kind the state took. Events
/// of a kind are checked against it, so the time-order check still holds
/// after the events it names are forgotten.
#[derive(Clone, Copy, Debug, Default)]
struct Latest {
    mood: Option<f64>,
    status_loop: Option<f64>,
    reaction: Option<f64>,
    idle: Option<f64>,
    rest: Option<f64>,
    speech: Option<f64>,
}

/// Panics unless `t` comes no earlier than `latest`, the latest event of
/// its kind.
fn in_order(latest: Option<f64>, t: f64) {
    if let Some(at) = latest {
        assert!(t >= at, "events of one kind are given in time order");
    }
}

/// A clip playing at a time: how far in, and its weight.
struct Playing<'c> {
    clip: &'c Clip,
    tt: f64,
    w: f64,
}

/// A span over which a reaction's face replaces the mood's.
struct Span {
    /// When the reaction was played.
    at: f64,
    start: f64,
    end: f64,
    face: Mood,
}

/// One bone's offset from rest while a pose is built.
#[derive(Clone, Copy)]
pub(super) struct Slot {
    pub q: Quat,
    pub t: V3,
    pub s: V3,
}

/// A bone at rest: no turn, no offset, unit scale.
pub(super) const REST: Slot = Slot {
    q: IDENTITY,
    t: [0.0; 3],
    s: [1.0; 3],
};

/// The pose being built: one slot per bone, and the bones' matrices once
/// the layers are applied.
pub(super) struct Build<'r> {
    pub robot: &'r Model,
    pub slots: Vec<Slot>,
    pub world: Vec<M4>,
}

impl Build<'_> {
    fn rot(&mut self, bone: usize, e: V3, w: f64) {
        if w == 0.0 || e == [0.0; 3] {
            return;
        }
        let s = &mut self.slots[bone];
        s.q = q_mul(s.q, q_from_euler([e[0] * w, e[1] * w, e[2] * w]));
    }

    fn set_rot(&mut self, bone: usize, e: V3, w: f64) {
        if w == 0.0 {
            return;
        }
        let s = &mut self.slots[bone];
        s.q = q_slerp(s.q, q_from_euler(e), clamp(w, 0.0, 1.0));
    }

    fn pos(&mut self, bone: usize, v: V3, w: f64) {
        let s = &mut self.slots[bone];
        s.t = [s.t[0] + v[0] * w, s.t[1] + v[1] * w, s.t[2] + v[2] * w];
    }

    fn set_pos(&mut self, bone: usize, v: V3, w: f64) {
        let s = &mut self.slots[bone];
        s.t = [0, 1, 2].map(|k| lerp(s.t[k], v[k], w));
    }

    fn scl(&mut self, bone: usize, v: V3, w: f64) {
        let s = &mut self.slots[bone];
        s.s = [0, 1, 2].map(|k| s.s[k] * (1.0 + v[k] * w));
    }

    fn set_scl(&mut self, bone: usize, v: V3, w: f64) {
        let s = &mut self.slots[bone];
        s.s = [0, 1, 2].map(|k| lerp(s.s[k], 1.0 + v[k], w));
    }

    fn add_static(&mut self, pose: &MoodPose, w: f64) {
        if w <= 0.0 {
            return;
        }
        for o in &pose.offsets {
            self.rot(o.bone, o.rotation, w);
            self.pos(o.bone, o.translation, w);
            self.scl(o.bone, o.scale, w);
        }
    }

    fn add_clip(&mut self, c: &Clip, t: f64, w: f64, mode: Mode) {
        if w <= 0.0 {
            return;
        }
        for tr in c.tracks.iter().filter(|tr| tr.mode == mode) {
            let v = tr.sample(t, c.looping, c.duration);
            match (mode, tr.path) {
                (Mode::Add, TrackPath::Rotation) => self.rot(tr.bone, v, w),
                (Mode::Add, TrackPath::Translation) => self.pos(tr.bone, v, w),
                (Mode::Add, TrackPath::Scale) => self.scl(tr.bone, v, w),
                (Mode::Set, TrackPath::Rotation) => self.set_rot(tr.bone, v, w),
                (Mode::Set, TrackPath::Translation) => self.set_pos(tr.bone, v, w),
                (Mode::Set, TrackPath::Scale) => self.set_scl(tr.bone, v, w),
            }
        }
    }

    /// The idle layer at `t` with weight `w`, its swings calmed to `calm`
    /// (breathing is never calmed); a swing only a hovering robot makes is
    /// further weighted by `hovering`.
    fn idle(&mut self, t: f64, w: f64, calm: f64, hovering: f64) {
        if w <= 0.0 {
            return;
        }
        let m = self.robot.motion.params;
        let idle = &self.robot.motion.idle;
        let (tp, en) = (m.tempo, m.energy);
        let deg = super::math::DEG;
        let breath = m.breath(t);
        let a = idle.breathe_amp * en;
        self.scl(
            idle.breathe_bone,
            [-0.5 * a * breath, a * breath, -0.5 * a * breath],
            w,
        );
        if idle.breathe_lift != 0.0 {
            self.pos(
                idle.breathe_bone,
                [0.0, idle.breathe_lift * en * breath, 0.0],
                w,
            );
        }
        let sway = m.sway(t);
        self.rot(
            idle.sway_bone,
            [0.0, 0.0, idle.sway_degrees * deg * en * sway],
            w * calm,
        );
        let g = m.glance(t);
        self.rot(
            idle.glance_bone,
            [
                -g[1] * idle.glance_pitch * deg,
                g[0] * idle.glance_yaw * deg,
                0.0,
            ],
            w * calm,
        );
        for x in &idle.extra {
            let s = super::math::sin(std::f64::consts::TAU * (t * tp / x.period + x.phase));
            let wx = if x.hover_only {
                w * calm * hovering
            } else {
                w * calm
            };
            match x.path {
                TrackPath::Translation => self.pos(
                    x.bone,
                    [x.amp[0] * s * en, x.amp[1] * s * en, x.amp[2] * s * en],
                    wx,
                ),
                _ => self.rot(
                    x.bone,
                    [
                        x.amp[0] * s * deg * en,
                        x.amp[1] * s * deg * en,
                        x.amp[2] * s * deg * en,
                    ],
                    wx,
                ),
            }
        }
    }

    /// The asleep pose ([`Rest::Asleep`]) by weight `w`, over the layers
    /// below: the head and antennae as at the sleepy loop's lowest point,
    /// the head nodding further and lolling toward the side that leads the
    /// robot's one-sided gestures, the body sinking, the arms going slack
    /// toward their rest, and hover gear, by `hovering`, sinking to the low
    /// point of its bob.
    fn asleep(&mut self, w: f64, hovering: f64) {
        if w <= 0.0 {
            return;
        }
        let robot = self.robot;
        let motion = &robot.motion;
        let idle = &motion.idle;
        let sleepy = motion.status_loop(StatusLoop::Sleepy);
        for tr in &sleepy.tracks {
            if tr.mode != Mode::Add || tr.path != TrackPath::Rotation {
                continue;
            }
            let v = tr.sample(SLEEPY_LOW, sleepy.looping, sleepy.duration);
            self.rot(tr.bone, v, w);
            if tr.bone == idle.glance_bone {
                // A turn about −z tips the head's top toward +x.
                let loll = -motion.params.lead * ASLEEP_LOLL * v[0];
                self.rot(tr.bone, [ASLEEP_NOD * v[0], 0.0, loll], w);
            }
        }
        self.pos(
            idle.breathe_bone,
            [0.0, -ASLEEP_SLUMP * motion.height, 0.0],
            w,
        );
        let en = motion.params.energy;
        for x in &idle.extra {
            if x.hover_only && x.path == TrackPath::Translation {
                self.pos(x.bone, x.amp.map(|a| -a * en), w * hovering);
            }
        }
        for arm in &motion.arms {
            self.set_rot(arm.upper, [0.0; 3], w);
            self.set_pos(arm.upper, [0.0; 3], w);
            self.set_rot(arm.fore, [0.0; 3], w);
        }
    }

    /// The talking head at the smoothed speaking level `level`: the
    /// glancing bone nods forward [`SPEECH_NOD`] degrees and tilts toward
    /// the side that leads the robot's one-sided gestures
    /// [`SPEECH_TILT`] degrees at a level of 1, both scaled by the robot's
    /// energy. A level of 0 moves nothing.
    fn speak(&mut self, level: f64) {
        if level <= 0.0 {
            return;
        }
        let motion = &self.robot.motion;
        let deg = super::math::DEG * motion.params.energy;
        // A turn about +x tips the head's top forward; one about −z tips
        // it toward +x.
        let turn = [
            SPEECH_NOD * deg,
            0.0,
            -motion.params.lead * SPEECH_TILT * deg,
        ];
        self.rot(motion.idle.glance_bone, turn, level);
    }

    /// Each bone's local matrix: its rest offset from its parent plus its
    /// slot's translation, then the slot's rotation and scale.
    fn local(&self, j: usize) -> M4 {
        let bones = &self.robot.bones;
        let parent = bones[j].parent.map_or([0.0; 3], |p| bones[p].joint);
        let rest = [0, 1, 2].map(|k| bones[j].joint[k] - parent[k]);
        let s = &self.slots[j];
        compose(add(rest, s.t), s.q, s.s)
    }

    /// Recomputes the model-space matrix of `from` and every bone below it.
    pub fn update_from(&mut self, from: usize) {
        let n = self.robot.bones.len();
        let mut dirty = vec![false; n];
        dirty[from] = true;
        for j in from..n {
            let parent = self.robot.bones[j].parent;
            if !(dirty[j] || parent.is_some_and(|p| dirty[p])) {
                continue;
            }
            dirty[j] = true;
            let local = self.local(j);
            self.world[j] = match parent {
                Some(p) => m_mul(&self.world[p], &local),
                None => local,
            };
        }
    }
}

impl<'a> Actor<'a> {
    /// An actor for `robot`, in `mood` from the start, with the idle layer
    /// on.
    pub fn new(robot: &'a Model, mood: Mood) -> Self {
        Self {
            robot,
            state: ActorState::new(robot, mood),
        }
    }

    /// An actor for `robot` holding `state`, which must have been made for
    /// `robot`.
    pub fn from_state(robot: &'a Model, state: ActorState) -> Self {
        Self { robot, state }
    }

    /// The same actor with the idle layer off from the start.
    pub fn without_idle(mut self) -> Self {
        self.state = self.state.without_idle();
        self
    }

    /// The robot the actor poses.
    pub fn robot(&self) -> &'a Model {
        self.robot
    }

    /// The actor's events and floor data.
    pub fn state(&self) -> &ActorState {
        &self.state
    }

    /// The actor's events and floor data, without the robot.
    pub fn into_state(self) -> ActorState {
        self.state
    }

    /// Changes the mood at `t`, as [`ActorState::set_mood`] does.
    pub fn set_mood(&mut self, t: f64, mood: Mood) {
        self.state.set_mood(t, mood);
    }

    /// Starts or stops a status loop at `t`, as [`ActorState::set_loop`]
    /// does.
    pub fn set_loop(&mut self, t: f64, status: Option<StatusLoop>) {
        self.state.set_loop(t, status);
    }

    /// Plays a reaction from `t`, as [`ActorState::play`] does.
    pub fn play(&mut self, t: f64, reaction: Reaction) {
        self.state.play(t, reaction);
    }

    /// Pauses or resumes the idle layer at `t`, as [`ActorState::set_idle`]
    /// does.
    pub fn set_idle(&mut self, t: f64, on: bool) {
        self.state.set_idle(t, on);
    }

    /// Settles into `rest` from `t`, as [`ActorState::settle`] does.
    pub fn settle(&mut self, t: f64, rest: Rest) {
        self.state.settle(self.robot, t, rest);
    }

    /// Settles into `rest` at once at `t`, as
    /// [`ActorState::settle_instantly`] does.
    pub fn settle_instantly(&mut self, t: f64, rest: Rest) {
        self.state.settle_instantly(t, rest);
    }

    /// Wakes at `t`, as [`ActorState::wake`] does.
    pub fn wake(&mut self, t: f64) {
        self.state.wake(t);
    }

    /// Takes the voice's level at `t`, as [`ActorState::speak`] does.
    pub fn speak(&mut self, t: f64, level: f64) {
        self.state.speak(t, level);
    }

    /// The rest asked for, unless the actor is awake ([`ActorState::rest`]).
    pub fn rest(&self) -> Option<Rest> {
        self.state.rest()
    }

    /// The time from which the pose no longer changes
    /// ([`ActorState::settled_at`]).
    pub fn settled_at(&self) -> Option<f64> {
        self.state.settled_at(self.robot)
    }

    /// The mood weights at `t` ([`ActorState::mood_weights`]).
    pub fn mood_weights(&self, t: f64) -> [f64; 7] {
        self.state.mood_weights(t)
    }

    /// The face set shown at `t`.
    pub fn face(&self, t: f64) -> Mood {
        self.state.face(self.robot, t)
    }

    /// The face set shown at `t` without an asleep rest
    /// ([`ActorState::face_awake`]).
    pub fn face_awake(&self, t: f64) -> Mood {
        self.state.face_awake(self.robot, t)
    }

    /// Every time after `from` at which [`Actor::face`] changes, with the
    /// new face set ([`ActorState::face_moments`]).
    pub fn face_moments(&self, from: f64) -> Vec<(f64, Mood)> {
        self.state.face_moments(self.robot, from)
    }

    /// Forgets the events whose effects are over by `t`
    /// ([`ActorState::forget_before`]).
    pub fn forget_before(&mut self, t: f64) {
        self.state.forget_before(self.robot, t);
    }

    /// The pose at `t` seconds ([`ActorState::evaluate`]).
    pub fn evaluate(&self, t: f64) -> Pose {
        self.state.evaluate(self.robot, t)
    }
}

impl ActorState {
    /// The state of an actor for `robot`, in `mood` from the start, with
    /// the idle layer on.
    pub fn new(robot: &Model, mood: Mood) -> Self {
        Self {
            base: mood,
            idle_base: true,
            moods: Vec::new(),
            loops: Vec::new(),
            reactions: Vec::new(),
            idles: Vec::new(),
            rests: Vec::new(),
            speech: Speech::default(),
            latest: Latest::default(),
            floor: Floor::new(robot),
        }
    }

    /// The same state with the idle layer off from the start.
    pub fn without_idle(mut self) -> Self {
        self.idle_base = false;
        self
    }

    /// The mood the moods blend from: the one the actor started in, or the
    /// latest one [`ActorState::forget_before`] found settled.
    pub fn base(&self) -> Mood {
        self.base
    }

    /// The mood changes held, in time order.
    pub fn mood_changes(&self) -> &[(f64, Mood)] {
        &self.moods
    }

    /// The status loop starts and stops held, in time order.
    pub fn loop_changes(&self) -> &[(f64, Option<StatusLoop>)] {
        &self.loops
    }

    /// The reactions held, in time order.
    pub fn reactions(&self) -> impl Iterator<Item = (f64, Reaction)> + '_ {
        self.reactions.iter().map(|p| (p.at, p.reaction))
    }

    /// The idle layer's pauses and resumes held, in time order.
    pub fn idle_changes(&self) -> &[(f64, bool)] {
        &self.idles
    }

    /// The settles and wakes held, in time order: each one's time, the
    /// rest settled into (`None` for a wake), and whether the settle is
    /// instant.
    pub fn rest_changes(&self) -> impl Iterator<Item = (f64, Option<Rest>, bool)> + '_ {
        self.rests.iter().map(|c| (c.at, c.rest, c.instant))
    }

    /// The rest the latest settle asked for, or `None` when the actor is
    /// awake: it never settled, or woke since.
    pub fn rest(&self) -> Option<Rest> {
        self.rests.last().and_then(|c| c.rest)
    }

    /// Changes the mood at `t`; the posture blends over [`MOOD_BLEND`]
    /// and the face swaps on a blink [`SWAP_LEAD`] later. A change to the
    /// mood already requested is ignored.
    pub fn set_mood(&mut self, t: f64, mood: Mood) {
        in_order(self.latest.mood, t);
        let last = self.moods.last().map_or(self.base, |e| e.1);
        if last != mood {
            self.moods.push((t, mood));
            self.latest.mood = Some(t);
        }
    }

    /// Starts a status loop at `t`, or stops the current one with `None`;
    /// each fades over [`LOOP_BLEND`]. A loop that a rest has stopped by `t`
    /// is not current, so asking for it again starts it afresh.
    pub fn set_loop(&mut self, t: f64, status: Option<StatusLoop>) {
        in_order(self.latest.status_loop, t);
        let current = match self.loops.last() {
            Some(&(at, Some(l))) if self.loop_runs(at, t) => Some(l),
            _ => None,
        };
        if current != status {
            self.loops.push((t, status));
            self.latest.status_loop = Some(t);
        }
    }

    /// Whether a status loop started at `at` still runs at `t` as far as
    /// the rests go: no instant settle by `t` came after it, and no rest
    /// stopped it by `t`.
    fn loop_runs(&self, at: f64, t: f64) -> bool {
        if self.rests.is_empty() {
            return true;
        }
        let eff = rest::effective(&self.rests);
        if rest::cut(&eff, t).is_some_and(|r| at <= r) {
            return false;
        }
        match rest::loop_rest(at, &rest::resting(&eff)) {
            LoopRest::Runs => true,
            LoopRest::StopsAt(stop) => t < stop,
            LoopRest::Never => false,
        }
    }

    /// Plays a reaction from `t`. One already playing fades out over
    /// [`REACT_CUT`].
    pub fn play(&mut self, t: f64, reaction: Reaction) {
        in_order(self.latest.reaction, t);
        self.reactions.push(Played {
            at: t,
            reaction,
            next: None,
        });
        self.latest.reaction = Some(t);
    }

    /// Pauses or resumes the idle layer at `t`, blending over [`IDLE_BLEND`].
    pub fn set_idle(&mut self, t: f64, on: bool) {
        in_order(self.latest.idle, t);
        self.idles.push((t, on));
        self.latest.idle = Some(t);
    }

    /// Settles into `rest` from `t`, or from the end of the reactions
    /// playing at `t` when that is later (the reactions held at `t`; one
    /// given afterwards does not delay it), and once the robot has been
    /// quiet for [`super::SPEECH_HUSH`] when it talks then: a settle given
    /// while the latest level is above silence waits for the 0 that ends
    /// the talking. From then the status loop and the idle layer fade out
    /// and no idle blink starts; [`super::rest`] tells the rest. A wake
    /// given before the settle starts cancels it.
    pub fn settle(&mut self, robot: &Model, t: f64, rest: Rest) {
        in_order(self.latest.rest, t);
        let eff = rest::effective(&self.rests);
        let cut = rest::cut(&eff, t);
        let mut ready = t;
        for (i, p) in self.reactions.iter().enumerate() {
            if p.at > t || cut.is_some_and(|r| p.at <= r) {
                continue;
            }
            let mut end = p.at + robot.motion.reaction(p.reaction).duration;
            if let Some((next, _)) = self.next_reaction(i) {
                end = end.min(next + REACT_CUT);
            }
            ready = ready.max(end);
        }
        self.push_rest(Change {
            at: t,
            start: self.speech.quiet_from(ready),
            ready,
            rest: Some(rest),
            instant: false,
        });
    }

    /// Settles into `rest` at once at `t`: from `t` the pose is the rest's
    /// still pose in the latest mood, with every reaction, status loop,
    /// mood blend, face swap and blink given before over and nothing
    /// fading. It does not wait for talking to end: the talking head and
    /// lights go on over the rest until the speech is quiet.
    pub fn settle_instantly(&mut self, t: f64, rest: Rest) {
        in_order(self.latest.rest, t);
        self.push_rest(Change {
            at: t,
            start: t,
            ready: t,
            rest: Some(rest),
            instant: true,
        });
    }

    /// Wakes at `t` from a rest, or cancels a settle that has not started
    /// yet. From the pose reached, the idle layer fades in from nothing and
    /// the asleep pose lifts ([`super::rest`]). A wake while awake changes
    /// nothing.
    pub fn wake(&mut self, t: f64) {
        in_order(self.latest.rest, t);
        if self.rest().is_some() {
            self.push_rest(Change {
                at: t,
                start: t,
                ready: t,
                rest: None,
                instant: false,
            });
        }
    }

    /// Takes the level of the voice the robot speaks with at `t`: its
    /// linear amplitude, 1 at full scale, about every 0.1 s while it
    /// speaks and 0 when the speech stops ([`super::speech`]). Levels are
    /// given in time order. The talking head and lights follow from the
    /// levels alone; a settle that has not started yet waits until the
    /// robot has been quiet for [`super::SPEECH_HUSH`]. Speaking does not
    /// wake a resting robot by itself: a host wakes it first.
    pub fn speak(&mut self, t: f64, level: f64) {
        in_order(self.latest.speech, t);
        self.speech.speak(t, level);
        self.latest.speech = Some(t);
        // A settle not started by `t` starts once the talking that holds
        // its time has ended, which this level may have changed. Talking
        // after it has started does not move it.
        if let Some(c) = self.rests.last() {
            if c.rest.is_some() && !c.instant && c.start >= t {
                let start = self.speech.quiet_from(c.ready);
                self.rests.last_mut().expect("checked above").start = start;
            }
        }
    }

    fn push_rest(&mut self, change: Change) {
        self.latest.rest = Some(change.at);
        self.rests.push(change);
    }

    /// The mood of the latest change given by `t`, or the base mood.
    fn mood_at(&self, t: f64) -> Mood {
        self.moods
            .iter()
            .rev()
            .find(|e| e.0 <= t)
            .map_or(self.base, |e| e.1)
    }

    /// The mood weights at `t`, in `MOODS` order: start from the base mood,
    /// and for each change `W ← (1 − a) W + a e(mood)` with
    /// `a = smooth((t − t_k) / MOOD_BLEND)`. After an instant settle the
    /// weights start from the mood given by its time, and only the changes
    /// after it blend.
    pub fn mood_weights(&self, t: f64) -> [f64; 7] {
        let cut = rest::cut(&rest::effective(&self.rests), t);
        self.weights(t, cut)
    }

    /// The mood weights at `t` with `cut`, the instant settle in effect.
    fn weights(&self, t: f64, cut: Option<f64>) -> [f64; 7] {
        let mut w = [0.0; 7];
        let from = cut.map_or(self.base, |r| self.mood_at(r));
        w[mood_index(from)] = 1.0;
        for &(at, mood) in &self.moods {
            if cut.is_some_and(|r| at <= r) {
                continue;
            }
            if t < at {
                break;
            }
            let a = smooth((t - at) / MOOD_BLEND);
            for v in &mut w {
                *v *= 1.0 - a;
            }
            w[mood_index(mood)] += a;
        }
        w
    }

    fn idle_weight(&self, t: f64) -> f64 {
        let mut w = if self.idle_base { 1.0 } else { 0.0 };
        for &(at, on) in &self.idles {
            if t < at {
                break;
            }
            let a = smooth((t - at) / IDLE_BLEND);
            w = lerp(w, if on { 1.0 } else { 0.0 }, a);
        }
        w
    }

    /// The reaction played after reaction `i`, with its start time.
    fn next_reaction(&self, i: usize) -> Option<(f64, Reaction)> {
        self.reactions[i]
            .next
            .or_else(|| self.reactions.get(i + 1).map(|n| (n.at, n.reaction)))
    }

    /// The reactions posing at `t`, but those an instant settle at `cut`
    /// ended.
    fn playing_reactions<'r>(
        &self,
        robot: &'r Model,
        t: f64,
        cut: Option<f64>,
    ) -> Vec<Playing<'r>> {
        let motion = &robot.motion;
        let mut out = Vec::new();
        for (i, p) in self.reactions.iter().enumerate() {
            if cut.is_some_and(|r| p.at <= r) {
                continue;
            }
            let clip = motion.reaction(p.reaction);
            let tt = t - p.at;
            if tt < 0.0 || tt > clip.duration {
                continue;
            }
            let mut w = 1.0;
            if let Some((next, _)) = self.next_reaction(i) {
                if t >= next {
                    w = 1.0 - smooth((t - next) / REACT_CUT);
                }
            }
            if w > 0.0 {
                out.push(Playing { clip, tt, w });
            }
        }
        out
    }

    /// The status loops playing at `t`, each fading out from the earlier of
    /// the next loop change and the start of a rest that stops it; a loop
    /// an instant settle at `cut` ended, or started while the robot rests
    /// (`stretches`), plays nothing.
    fn playing_loops<'r>(
        &self,
        robot: &'r Model,
        t: f64,
        stretches: &[Resting],
        cut: Option<f64>,
    ) -> Vec<Playing<'r>> {
        let motion = &robot.motion;
        let mut out = Vec::new();
        for (i, &(at, l)) in self.loops.iter().enumerate() {
            let Some(l) = l else { continue };
            if t < at || cut.is_some_and(|r| at <= r) {
                continue;
            }
            let mut end = self.loops.get(i + 1).map(|e| e.0);
            match rest::loop_rest(at, stretches) {
                LoopRest::Runs => {}
                LoopRest::StopsAt(stop) => end = Some(end.map_or(stop, |e| e.min(stop))),
                LoopRest::Never => continue,
            }
            let clip = motion.status_loop(l);
            let mut w = smooth((t - at) / LOOP_BLEND);
            if let Some(next) = end {
                if t >= next {
                    w *= 1.0 - smooth((t - next) / LOOP_BLEND);
                }
            }
            if w > 0.0 {
                out.push(Playing {
                    clip,
                    tt: t - at,
                    w,
                });
            }
        }
        out
    }

    /// The span over which reaction `i`'s face replaces the mood's, if it
    /// has a face and the span is not empty. The face swaps in at the
    /// envelope's rising midpoint (at least [`SWAP_LEAD`] after the start)
    /// and out at its falling midpoint; when the next reaction starts
    /// first, the span ends when that one swaps its own face in, or
    /// [`SWAP_LEAD`] after it starts if it has none.
    fn span(&self, robot: &Model, i: usize) -> Option<Span> {
        let motion = &robot.motion;
        let swap_in = |c: &Clip, at: f64| at + SWAP_LEAD.max(c.envelope[0] / 2.0);
        let p = self.reactions[i];
        let c = motion.reaction(p.reaction);
        let face = c.face?;
        let start = swap_in(c, p.at);
        let mut end = p.at + c.duration - c.envelope[1] / 2.0;
        if let Some((next, nr)) = self.next_reaction(i) {
            let nc = motion.reaction(nr);
            end = end.min(if nc.face.is_some() {
                swap_in(nc, next)
            } else {
                next + SWAP_LEAD
            });
        }
        (end > start).then_some(Span {
            at: p.at,
            start,
            end,
            face,
        })
    }

    /// The spans over which reactions' faces replace the mood's, in
    /// reaction order.
    fn face_spans(&self, robot: &Model) -> Vec<Span> {
        (0..self.reactions.len())
            .filter_map(|i| self.span(robot, i))
            .collect()
    }

    /// The face shown at `t`: the latest reaction span holding `t`, else
    /// the mood of the latest mood swap at or before `t`. From an instant
    /// settle in `eff` on, the spans and swaps of what was given by its time
    /// are over: the mood then given shows from that time.
    fn face_shown(&self, t: f64, spans: &[Span], eff: &[Change]) -> Mood {
        let asleep = rest::asleep_faces(eff);
        if asleep.iter().any(|&(from, until)| from <= t && t < until) {
            return ASLEEP_FACE;
        }
        self.awake_face_shown(t, spans, eff)
    }

    /// The face [`ActorState::face_shown`] gives at `t` before an asleep
    /// rest puts [`ASLEEP_FACE`] over it: the mood's, or a reaction's.
    fn awake_face_shown(&self, t: f64, spans: &[Span], eff: &[Change]) -> Mood {
        let cut = rest::cut(eff, t);
        let live = |at: f64| !cut.is_some_and(|r| at <= r);
        if let Some(s) = spans
            .iter()
            .rev()
            .find(|s| t >= s.start && t < s.end && live(s.at))
        {
            return s.face;
        }
        let mut m = cut.map_or(self.base, |r| self.mood_at(r));
        for &(at, mood) in &self.moods {
            if live(at) && t >= at + SWAP_LEAD {
                m = mood;
            }
        }
        m
    }

    /// The strongest swap blink at `t` among the swap moments at which the
    /// shown face really changes; those of what an instant settle in `eff`
    /// ended by `t` blink no more.
    fn swap_blink_at(&self, t: f64, spans: &[Span], eff: &[Change]) -> f64 {
        let cut = rest::cut(eff, t);
        let live = |at: f64| !cut.is_some_and(|r| at <= r);
        // A moment is its cause's time plus SWAP_LEAD, rounded, so at the
        // cause's own time the blink may come out a hair above 0. A robot
        // that has rested must draw its still pose exactly on the frame
        // that wakes it, with whatever that frame also changes, so when the
        // robot has any rest changes (`eff` is not empty) the blink starts a
        // nanosecond later. A robot that never rested keeps every pose it
        // always had.
        let rise = if eff.is_empty() { 0.0 } else { 1e-9 };
        let mut moments: Vec<f64> = self
            .moods
            .iter()
            .filter(|e| live(e.0))
            .map(|e| e.0 + SWAP_LEAD)
            .collect();
        for s in spans.iter().filter(|s| live(s.at)) {
            moments.push(s.start);
            moments.push(s.end);
        }
        let mut b: f64 = 0.0;
        for c in moments {
            let x = t - c;
            if x <= -SWAP_LEAD + rise || x >= 0.09 {
                continue;
            }
            if self.face_shown(c - 1e-6, spans, eff) != self.face_shown(c, spans, eff) {
                b = b.max(swap_blink(x));
            }
        }
        b
    }

    /// The face set shown at `t`.
    pub fn face(&self, robot: &Model, t: f64) -> Mood {
        let eff = rest::effective(&self.rests);
        self.face_shown(t, &self.face_spans(robot), &eff)
    }

    /// The face set [`ActorState::face`] would show at `t` without an
    /// asleep rest: the one a robot asleep at `t` wakes into, which a
    /// renderer keeps ready while it sleeps.
    pub fn face_awake(&self, robot: &Model, t: f64) -> Mood {
        let eff = rest::effective(&self.rests);
        self.awake_face_shown(t, &self.face_spans(robot), &eff)
    }

    /// Every time after `from` at which [`ActorState::face`] changes, with
    /// the face set shown from then on, in time order.
    ///
    /// A mood's swap and a reaction's face swapping in and out are listed
    /// wherever the face shown really changes: a reaction without a face,
    /// or whose face is the one already shown, lists nothing, and a swap
    /// hidden under a reaction's face or cut short by the next reaction
    /// lists only the changes that remain. An instant settle, and an asleep
    /// rest's [`ASLEEP_FACE`] swapping in and out, are listed where they
    /// change the face. The times are exact, not rounded to any sampling
    /// grid: the face is the listed one from each time until the next, and
    /// before the first it is the face at `from`.
    pub fn face_moments(&self, robot: &Model, from: f64) -> Vec<(f64, Mood)> {
        let spans = self.face_spans(robot);
        let eff = rest::effective(&self.rests);
        let awake = self.awake_face_moments(&spans, &eff, from);
        let asleep = rest::asleep_faces(&eff);
        if asleep.is_empty() {
            return awake;
        }
        // The face is the asleep face inside its stretches and the awake
        // face elsewhere, so it can change only where either does.
        let at_from = self.awake_face_shown(from, &spans, &eff);
        let awake_at = |t: f64| {
            awake
                .iter()
                .rev()
                .find(|m| m.0 <= t)
                .map_or(at_from, |m| m.1)
        };
        let shown = |t: f64| {
            if asleep.iter().any(|&(a, u)| a <= t && t < u) {
                ASLEEP_FACE
            } else {
                awake_at(t)
            }
        };
        let mut times: Vec<f64> = awake.iter().map(|m| m.0).collect();
        for &(a, u) in &asleep {
            times.extend([a, u].into_iter().filter(|&x| x > from && x.is_finite()));
        }
        times.sort_by(f64::total_cmp);
        times.dedup();
        let mut face = shown(from);
        let mut out = Vec::new();
        for t in times {
            let now = shown(t);
            if now != face {
                out.push((t, now));
                face = now;
            }
        }
        out
    }

    /// [`ActorState::face_moments`] of the awake face, before an asleep
    /// rest puts [`ASLEEP_FACE`] over it.
    fn awake_face_moments(&self, spans: &[Span], eff: &[Change], from: f64) -> Vec<(f64, Mood)> {
        /// What happens at a time the face may change.
        enum Edge {
            Start(usize),
            End(usize),
            Swap(usize),
            /// An instant settle: what was given by then is over.
            Cut(f64),
        }
        // The instant settle in effect at the time reached.
        let mut cut = rest::cut(eff, from);
        let live = |cut: Option<f64>, at: f64| !cut.is_some_and(|r| at <= r);
        let mut edges = Vec::new();
        // The spans holding the time reached, by index: the latest one
        // shows its face.
        let mut open = BTreeSet::new();
        for (i, s) in spans.iter().enumerate() {
            if s.start > from {
                edges.push((s.start, Edge::Start(i)));
            } else if s.end > from && live(cut, s.at) {
                open.insert(i);
            }
            if s.end > from {
                edges.push((s.end, Edge::End(i)));
            }
        }
        // The latest mood change whose face has swapped in by the time
        // reached, or that an instant settle made the mood.
        let mut swapped = None;
        for (k, &(at, _)) in self.moods.iter().enumerate() {
            let c = at + SWAP_LEAD;
            if !live(cut, at) {
                swapped = Some(k);
            } else if c > from {
                edges.push((c, Edge::Swap(k)));
            } else if from >= c {
                swapped = Some(k);
            }
        }
        for c in eff {
            if c.instant && c.rest.is_some() && c.start > from {
                edges.push((c.start, Edge::Cut(c.start)));
            }
        }
        edges.sort_by(|a, b| a.0.total_cmp(&b.0));
        let shown = |open: &BTreeSet<usize>, swapped: Option<usize>| match open.last() {
            Some(&i) => spans[i].face,
            None => swapped.map_or(self.base, |k| self.moods[k].1),
        };
        let mut face = shown(&open, swapped);
        let mut out = Vec::new();
        for (k, (at, edge)) in edges.iter().enumerate() {
            match *edge {
                Edge::Start(i) => {
                    if live(cut, spans[i].at) {
                        open.insert(i);
                    }
                }
                Edge::End(i) => {
                    open.remove(&i);
                }
                Edge::Swap(m) => {
                    if live(cut, self.moods[m].0) {
                        swapped = swapped.max(Some(m));
                    }
                }
                Edge::Cut(r) => {
                    cut = Some(r);
                    open.retain(|&i| spans[i].at > r);
                    if let Some(m) = self.moods.iter().rposition(|e| e.0 <= r) {
                        swapped = swapped.max(Some(m));
                    }
                }
            }
            // Read the face once every edge at this time is applied.
            if edges.get(k + 1).is_some_and(|n| n.0 == *at) {
                continue;
            }
            let now = shown(&open, swapped);
            if now != face {
                out.push((*at, now));
                face = now;
            }
        }
        out
    }

    /// Forgets the events whose effects are over by `t`, so a state that
    /// lives long holds only what still matters at `t` and later:
    ///
    /// - the latest mood change whose posture blend is done and whose face
    ///   swapped in at least [`SWAP_TAIL`] before `t`, or that an instant
    ///   settle by `t` made the mood, becomes the base mood, and it and
    ///   every change before it are dropped, unless the entry clip
    ///   ([`MoodPose::entry`]) of one of them still plays at `t`: then only
    ///   the changes before that one go, up to the latest of them that
    ///   could be the base;
    /// - a status loop is dropped once it has faded out under the change
    ///   after it or under a rest, or an instant settle by `t` ended it, or
    ///   it started while the robot rests, and a stop once the loop it
    ///   stopped is dropped;
    /// - every idle change before the latest one whose blend is done is
    ///   dropped; that one stays as the idle setting;
    /// - a reaction is dropped once its clip has ended, or faded out under
    ///   the next reaction, and its face span, if it has one, ended at least
    ///   [`SWAP_TAIL`] before `t`, or once an instant settle by `t` ended
    ///   it. The reaction after a kept one is remembered by it even when
    ///   dropped, as it decides when the kept one fades out and ends its
    ///   face;
    /// - every settle and wake before the latest one that took effect a
    ///   few seconds before `t` (long enough for any ease it starts, a loop's
    ///   fade and a blink to be over) is dropped; that one stays as the
    ///   rest setting;
    /// - every speaking level before the latest one given by `t` is dropped,
    ///   its effect kept as the state the later levels go on from, and so
    ///   is every stretch of talking that ended before `t` but the latest.
    ///
    /// Every event still in effect at `t` (a playing status loop, an
    /// unfinished blend, swap or reaction, the idle and rest settings) is
    /// kept with its original time, so loops keep their phase. Afterwards
    /// [`ActorState::evaluate`], [`ActorState::face`] and
    /// [`ActorState::face_moments`] at any time at or after `t` give what
    /// they gave before, and so do they once later events are added; times
    /// before `t` are no longer posed as they were. A NaN `t` forgets
    /// nothing.
    pub fn forget_before(&mut self, robot: &Model, t: f64) {
        let eff = rest::effective(&self.rests);
        let stretches = rest::resting(&eff);
        // Whatever was given by an instant settle that started by `t` is
        // over from then on.
        let cut = rest::cut(&eff, t);
        let ended = |at: f64| cut.is_some_and(|r| at <= r);

        // Once a change's blend weight has reached 1, the weights are
        // exactly its mood whatever came before, so that mood can be the
        // base the later changes blend from; an instant settle brings the
        // same about at its own time.
        let settled = |at: f64| (t - at) / MOOD_BLEND >= 1.0 && t - (at + SWAP_LEAD) >= SWAP_TAIL;
        // A change whose entry clip still plays at `t` stays, and so does
        // every change after it, so the clip plays on to its end.
        let playing = |&(at, mood): &(f64, Mood)| {
            !ended(at)
                && robot
                    .motion
                    .mood(mood)
                    .entry
                    .as_ref()
                    .is_some_and(|c| t - at < c.duration)
        };
        let last = self
            .moods
            .iter()
            .rposition(|&(at, _)| settled(at) || ended(at));
        let last = match last.and_then(|k| self.moods[..=k].iter().position(playing)) {
            Some(first) => self.moods[..first]
                .iter()
                .rposition(|&(at, _)| settled(at) || ended(at)),
            None => last,
        };
        if let Some(k) = last {
            self.base = self.moods[k].1;
            self.moods.drain(..=k);
        }

        // A change whose blend is done sets the idle weight to exactly its
        // own, whatever came before, so the earlier changes can go.
        if let Some(k) = self
            .idles
            .iter()
            .rposition(|&(at, _)| (t - at) / IDLE_BLEND >= 1.0)
        {
            self.idles.drain(..k);
        }

        // A loop's fade-out is decided by the change after it, so loops go
        // from the front only; the current loop has no change after it and
        // stays, unless a rest has stopped it.
        let gone = self
            .loops
            .iter()
            .enumerate()
            .take_while(|&(i, &(at, l))| match l {
                None => true,
                Some(_) => {
                    self.loops
                        .get(i + 1)
                        .is_some_and(|&(next, _)| (t - next) / LOOP_BLEND >= 1.0)
                        || ended(at)
                        || match rest::loop_rest(at, &stretches) {
                            LoopRest::Runs => false,
                            LoopRest::StopsAt(stop) => rest::faded(t, stop),
                            LoopRest::Never => true,
                        }
                }
            })
            .count();
        self.loops.drain(..gone);

        let mut kept: Vec<Played> = Vec::with_capacity(self.reactions.len());
        // Whether the entry just looked at was kept.
        let mut after_kept = false;
        for (i, &p) in self.reactions.iter().enumerate() {
            let clip = robot.motion.reaction(p.reaction);
            let posing = !(t - p.at > clip.duration
                || self
                    .next_reaction(i)
                    .is_some_and(|(next, _)| (t - next) / REACT_CUT >= 1.0));
            let facing = self.span(robot, i).is_some_and(|s| t - s.end < SWAP_TAIL);
            if (posing || facing) && !ended(p.at) {
                kept.push(p);
                after_kept = true;
                continue;
            }
            if after_kept {
                let before = kept.last_mut().expect("an entry was kept");
                before.next.get_or_insert((p.at, p.reaction));
            }
            after_kept = false;
        }
        self.reactions = kept;

        // A settle or wake whose eases are done sets every rest level to
        // exactly its own, whatever came before; by then the loops it
        // stopped and the blinks it held back are over too, so the earlier
        // changes can go.
        if let Some(done) = eff.iter().rev().find(|c| t - c.start >= REST_REACH) {
            let k = self
                .rests
                .iter()
                .position(|c| c == done)
                .expect("an effective change is held");
            self.rests.drain(..k);
        }

        // The levels given before `t` but the latest are folded into the
        // speech's state, which the later ones go on from.
        self.speech.forget_before(t);
    }

    /// The pose at `t` seconds.
    ///
    /// Layers, from the bottom: each mood's posture by its weight; the
    /// entry clips of the mood changes ([`MoodPose::entry`]); the
    /// status loop's additive tracks; idle (calmed to 30% under a reaction,
    /// except for breathing, and faded out by a rest); the asleep pose by
    /// how far it is eased in; the talking head ([`super::speech`]); the
    /// reactions' additive tracks; then their
    /// set tracks by their envelopes. Rotations compose as quaternions in
    /// that order, translations add and scales multiply. Then the floor
    /// rule ([`super::FloorRule`]). The small robots': a hand that would
    /// come within 2.5 robot units of the floor turns the arm forward
    /// about the shoulder; the hover exhaust shrinks toward its nozzle
    /// with thrust and above the floor; and if any vertex would still go
    /// below the floor, the root rises by the depth. A planted creature's
    /// is set out in [`super::planted`].
    pub fn evaluate(&self, robot: &Model, t: f64) -> Pose {
        let motion = &robot.motion;
        let n = robot.bones.len();
        let mut b = Build {
            robot,
            slots: vec![REST; n],
            world: vec![[0.0; 16]; n],
        };
        let eff = rest::effective(&self.rests);
        let stretches = rest::resting(&eff);
        let cut = rest::cut(&eff, t);
        let levels = rest::levels(&eff, t, f64::INFINITY);
        let w = self.weights(t, cut);
        for (i, mood) in motion.moods.iter().enumerate() {
            if w[i] > 1e-4 {
                b.add_static(mood, w[i]);
            }
        }
        // Each change into a mood with an entry clip plays it once, to its
        // end, whatever changes follow; a rest quiets it as it quiets the
        // idle, and an instant settle ends it.
        let entry_weight = if eff.is_empty() {
            1.0
        } else {
            1.0 - levels.quiet
        };
        for &(at, mood) in &self.moods {
            if t < at {
                break;
            }
            if cut.is_some_and(|r| at <= r) {
                continue;
            }
            if let Some(entry) = &motion.mood(mood).entry {
                if t - at < entry.duration {
                    b.add_clip(entry, t - at, entry_weight, Mode::Add);
                }
            }
        }
        let loops = self.playing_loops(robot, t, &stretches, cut);
        for l in &loops {
            b.add_clip(l.clip, l.tt, l.w, Mode::Add);
        }
        let reacts = self.playing_reactions(robot, t, cut);
        let rw = reacts
            .iter()
            .map(|r| r.w * r.clip.envelope_at(r.tt))
            .fold(0.0, f64::max);
        let iw = self.idle_weight(t);
        let hovering: f64 = motion
            .moods
            .iter()
            .enumerate()
            .filter(|(_, m)| !m.landed)
            .map(|(i, _)| w[i])
            .sum();
        let idle = if eff.is_empty() {
            iw
        } else {
            iw * (1.0 - levels.quiet)
        };
        b.idle(t, idle, 1.0 - 0.7 * rw, hovering);
        b.asleep(levels.sleep, hovering);
        let talk = self.speech.level(t);
        b.speak(talk);
        for r in &reacts {
            b.add_clip(r.clip, r.tt, r.w, Mode::Add);
        }
        for r in &reacts {
            b.add_clip(r.clip, r.tt, r.w * r.clip.envelope_at(r.tt), Mode::Set);
        }
        b.update_from(0);
        let mut thrust: f64 = motion
            .moods
            .iter()
            .enumerate()
            .map(|(i, m)| w[i] * m.thrust)
            .sum();
        if levels.sleep > 0.0 {
            thrust *= 1.0 - (1.0 - ASLEEP_THRUST) * levels.sleep;
        }
        self.floor.constrain(&mut b, thrust);

        let spans = self.face_spans(robot);
        let face = self.face_shown(t, &spans, &eff);
        let mut blink = self.swap_blink_at(t, &spans, &eff);
        if eff.is_empty() {
            if iw > 0.0 {
                blink = blink.max(motion.params.blink(t) * iw);
            }
        } else {
            let idle_blink = motion.params.blink_weighed(t, |start| {
                rest::blink_weight(&eff, &stretches, t, start, iw)
            });
            blink = blink.max(idle_blink).max(levels.shut);
        }
        let mut glow: f64 = 0.0;
        for r in &reacts {
            if !r.clip.blink.is_empty() {
                blink = blink.max(sample_keys(&r.clip.blink, r.tt) * r.w);
            }
            if !r.clip.glow.is_empty() {
                glow = glow.max(sample_keys(&r.clip.glow, r.tt) * r.w);
            }
        }
        for l in &loops {
            let tt = l.tt % l.clip.duration;
            if !l.clip.blink.is_empty() {
                blink = blink.max(sample_keys(&l.clip.blink, tt) * l.w);
            }
            if !l.clip.glow.is_empty() {
                glow = glow.max(sample_keys(&l.clip.glow, tt) * l.w);
            }
        }
        if talk > 0.0 {
            glow = glow.max(SPEECH_GLOW * talk);
        }
        if !motion.face {
            // Without a face nothing shows the eyes shut, and a face-set
            // change cuts at its swap moment.
            blink = 0.0;
        }
        let lights = motion.mood(face);
        Pose {
            bones: b.world,
            face,
            blink,
            glow,
            status: lights.status,
            leds: lights.leds,
            lit: lights.lit,
            rays: lights.rays,
            thrust,
            lamp: if levels.sleep >= 1.0 {
                ASLEEP_LAMP
            } else {
                lerp(1.0, ASLEEP_LAMP, levels.sleep)
            },
            speech: if motion.talks { talk } else { 0.0 },
        }
    }

    /// Whether the latest settle in effect by `t` reached its rest at
    /// once, so a face change to a drawable set may show without a blink.
    pub fn instant_at(&self, t: f64) -> bool {
        rest::instant_at(&rest::effective(&self.rests), t)
    }

    /// Whether the actor rests at `t`: its latest settle has started by
    /// `t`, and no wake has followed. A settle still waiting, for the
    /// reactions playing when it was given or for talking to end, does not
    /// count.
    pub fn rests_at(&self, t: f64) -> bool {
        rest::effective(&self.rests)
            .last()
            .is_some_and(|c| c.rest.is_some() && c.start <= t)
    }

    /// The time from which the pose no longer changes, while the actor
    /// rests: every pose at or after it is the same. `None` while the actor
    /// is awake (it never settled, or woke since).
    ///
    /// It is a function of the events alone: the latest of the settle's
    /// start and the end of everything still moving after it (each rest
    /// change's eases, mood blends, entry clips and face swaps, reactions and their
    /// faces, the status loops' fades, an idle blink under way when the
    /// rest began, and the talking until the speech is quiet), plus a millisecond so rounding never leaves an ease a
    /// hair short of its end. After an instant settle, with nothing given
    /// since, it is the settle's own time.
    pub fn settled_at(&self, robot: &Model) -> Option<f64> {
        self.rest()?;
        let motion = &robot.motion;
        let eff = rest::effective(&self.rests);
        let stretches = rest::resting(&eff);
        let cut = rest::cut(&eff, f64::INFINITY);
        let live = |at: f64| !cut.is_some_and(|r| at <= r);
        // The rest in effect began here; the latest settle starts no
        // earlier. A settle waiting for talking to end has not begun.
        let begun = stretches.last()?.start;
        if !begun.is_finite() {
            return Some(f64::INFINITY);
        }
        let mut moving = rest::levels_done(&eff, cut.unwrap_or(f64::NEG_INFINITY));
        for &(at, mood) in &self.moods {
            if live(at) {
                moving = moving.max(at + MOOD_BLEND).max(at + SWAP_LEAD + SWAP_TAIL);
                if let Some(entry) = &motion.mood(mood).entry {
                    moving = moving.max(at + entry.duration);
                }
            }
        }
        for (i, p) in self.reactions.iter().enumerate() {
            if !live(p.at) {
                continue;
            }
            let mut end = p.at + motion.reaction(p.reaction).duration;
            if let Some((next, _)) = self.next_reaction(i) {
                end = end.min(next + REACT_CUT);
            }
            moving = moving.max(end);
            if let Some(s) = self.span(robot, i) {
                moving = moving.max(s.end + SWAP_TAIL);
            }
        }
        for (i, &(at, l)) in self.loops.iter().enumerate() {
            if l.is_none() || !live(at) {
                continue;
            }
            let next = self.loops.get(i + 1).map(|e| e.0);
            let stop = match rest::loop_rest(at, &stretches) {
                LoopRest::Never => continue,
                LoopRest::StopsAt(stop) => next.map_or(stop, |n| n.min(stop)),
                LoopRest::Runs => next?,
            };
            moving = moving.max(stop + LOOP_BLEND);
        }
        let open = motion.params.blinks_open_at(begun);
        for end in rest::blink_tails(&open, &stretches, cut) {
            moving = moving.max(end);
        }
        moving = moving.max(self.speech.still_from());
        let still = cut.map_or(begun, |r| r.max(begun));
        Some(if moving > still {
            moving + STILL_MARGIN
        } else {
            still
        })
    }
}

/// A mood's place in `MOODS`.
pub fn mood_index(m: Mood) -> usize {
    MOODS
        .iter()
        .position(|x| *x == m)
        .expect("every mood is listed")
}
