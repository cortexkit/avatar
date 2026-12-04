//! Rest: a settled actor reaches a pose no later time changes by the time
//! its events give, without a blink starting on the way; it ends with the
//! eyes open awake and shut asleep; it wakes from that very pose; an
//! instant settle holds at once; and forgetting old events changes none
//! of it.

use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::motion::{
    pose_bytes, Actor, ActorState, Pose, Reaction, Rest, StatusLoop, ASLEEP_FACE, ASLEEP_LAMP,
    RESTS, WAKE_LIFT,
};
use avatar_3d::robot::build_with;
use avatar_small_robots::{mood_name, Mood, MOODS};

use crate::cases;
use crate::rests;
use crate::scripts::next_mood;

/// Every corpus robot, untextured.
fn robots() -> Vec<(String, Model)> {
    cases::corpus()
        .into_iter()
        .map(|(id, genome)| (id, build_with(&genome, BuildOptions::untextured())))
        .collect()
}

fn bytes(pose: &Pose) -> Vec<u8> {
    pose_bytes(pose).expect("a pose is finite")
}

/// What runs when the settle is given at [`SETTLE_AT`].
#[derive(Clone, Copy, Debug)]
enum Before {
    /// Idle only.
    Idle,
    /// The working loop from 0.
    Loop,
    /// Hello at 1.5 s, still playing at the settle.
    Reaction,
    /// The working loop from 0 and hello at 1.5 s.
    Both,
    /// A mood change at 1.9 s, still blending at the settle.
    MoodChange,
}

const BEFORE: [Before; 5] = [
    Before::Idle,
    Before::Loop,
    Before::Reaction,
    Before::Both,
    Before::MoodChange,
];

/// When the settles below are given.
const SETTLE_AT: f64 = 2.0;

/// An actor for `robot` in `mood` with `before`'s events.
fn actor(robot: &Model, mood: Mood, before: Before) -> Actor<'_> {
    let mut a = Actor::new(robot, mood);
    if matches!(before, Before::Loop | Before::Both) {
        a.set_loop(0.0, Some(StatusLoop::Working));
    }
    if matches!(before, Before::Reaction | Before::Both) {
        a.play(1.5, Reaction::Hello);
    }
    if matches!(before, Before::MoodChange) {
        a.set_mood(1.9, next_mood(mood));
    }
    a
}

/// Panics unless every pose of `a` from `still` on is the one at `still`,
/// sampled at uneven steps out to long after.
fn holds_still(label: &str, a: &Actor, still: f64) -> Vec<u8> {
    let want = bytes(&a.evaluate(still));
    for d in [1e-6, 0.004, 0.0173, 0.1, 0.37, 0.99, 2.5, 7.3, 31.0, 1000.0] {
        assert!(
            bytes(&a.evaluate(still + d)) == want,
            "{label}: the pose {d} s after {still} differs"
        );
    }
    want
}

#[test]
fn every_settle_holds_still_from_the_time_its_events_give() {
    for (id, robot) in robots() {
        let hello = robot.motion.reaction(Reaction::Hello).duration;
        for mood in MOODS {
            for before in BEFORE {
                for rest in RESTS {
                    let label = format!("{id} {} {before:?} {}", mood_name(mood), rest.name());
                    let mut a = actor(&robot, mood, before);
                    assert_eq!(a.settled_at(), None, "{label}: awake");
                    a.settle(SETTLE_AT, rest);
                    assert_eq!(a.rest(), Some(rest));
                    let still = a.settled_at().expect("a settled actor holds still");
                    // A reaction playing finishes first.
                    let start = match before {
                        Before::Reaction | Before::Both => SETTLE_AT.max(1.5 + hello),
                        _ => SETTLE_AT,
                    };
                    assert!(still > start, "{label}: still at {still}, start {start}");
                    assert!(
                        still < start + 3.0,
                        "{label}: still at {still}, long after {start}"
                    );
                    let pose = a.evaluate(still);
                    holds_still(&label, &a, still);
                    assert_eq!(pose.face, a.face(still), "{label}");
                    // The rest's own marks.
                    let face = if matches!(before, Before::MoodChange) {
                        next_mood(mood)
                    } else {
                        mood
                    };
                    assert_eq!(a.face_awake(still), face, "{label}: the mood's face");
                    match rest {
                        Rest::Awake => {
                            assert_eq!(pose.face, face, "{label}: the mood's face");
                            assert_eq!(pose.blink, 0.0, "{label}: eyes open");
                            assert_eq!(pose.lamp, 1.0, "{label}");
                        }
                        _ => {
                            assert_eq!(pose.face, ASLEEP_FACE, "{label}: the asleep face");
                            assert_eq!(pose.blink, 1.0, "{label}: eyes shut");
                            assert_eq!(pose.lamp, ASLEEP_LAMP, "{label}");
                        }
                    }
                    assert_eq!(pose.glow, 0.0, "{label}: the loop's lights are off");
                }
            }
        }
    }
}

#[test]
fn the_still_pose_awake_is_the_mood_posture_without_idle() {
    // Settled awake, a robot holds its mood's posture: the pose of an actor
    // in that mood with the idle layer off from the start, eyes open.
    for (id, robot) in robots().into_iter().take(4) {
        for mood in MOODS {
            let mut a = Actor::new(&robot, mood);
            a.settle(1.0, Rest::Awake);
            let still = a.settled_at().expect("settled");
            let calm = Actor::new(&robot, mood).without_idle().evaluate(still);
            assert!(
                bytes(&a.evaluate(still)) == bytes(&calm),
                "{id} {}",
                mood_name(mood)
            );
        }
    }
}

#[test]
fn no_blink_starts_once_settling_has_begun() {
    let (_, robot) = robots().into_iter().next().expect("a corpus robot");
    let period = robot.motion.params.blink_period;
    // Settles across two blink periods, so some catch a blink under way.
    let mut under_way = 0;
    for k in 0..400 {
        let at = 1.0 + 2.0 * period * f64::from(k) / 400.0;
        let mut a = Actor::new(&robot, Mood::Neutral);
        a.settle(at, Rest::Awake);
        let still = a.settled_at().expect("settled");
        if a.evaluate(at).blink > 0.0 {
            under_way += 1;
        }
        // Once the eyes are open after the settle, they stay open.
        let mut opened = false;
        let mut t = at;
        while t <= still + 1.0 {
            let blink = a.evaluate(t).blink;
            if opened {
                assert_eq!(blink, 0.0, "settled at {at}: a blink at {t}");
            }
            opened |= blink == 0.0;
            t += 1.0 / 240.0;
        }
        // Asleep, the eyes shut only by the asleep pose's own ease: until
        // then the blink is the awake settle's.
        let mut b = Actor::new(&robot, Mood::Neutral);
        b.settle(at, Rest::Asleep);
        let mut t = at;
        while t < at + avatar_3d::motion::EYES_SHUT_AFTER {
            assert_eq!(b.evaluate(t).blink, a.evaluate(t).blink, "at {t}");
            t += 1.0 / 240.0;
        }
    }
    assert!(under_way > 0, "some settle caught a blink under way");
}

#[test]
fn waking_starts_from_the_still_pose() {
    for (id, robot) in robots().into_iter().take(6) {
        for mood in MOODS {
            for rest in RESTS {
                // Uneven wake times, as a stage's frames give them, so a
                // change given with the wake is never exactly rounded.
                for (wake_with, after) in [
                    ("state", 1.7),
                    ("state", 0.913_7),
                    ("state", 3.331_9),
                    ("play", 1.7),
                    ("play", 2.071_3),
                    ("nothing", 1.7),
                ] {
                    let label = format!(
                        "{id} {} {} {wake_with} {after}",
                        mood_name(mood),
                        rest.name()
                    );
                    let mut a = actor(&robot, mood, Before::Loop);
                    a.settle(SETTLE_AT, rest);
                    let still = a.settled_at().expect("settled");
                    let held = holds_still(&label, &a, still);
                    let woken = still + after;
                    a.wake(woken);
                    match wake_with {
                        "state" => {
                            a.set_mood(woken, next_mood(mood));
                            a.set_loop(woken, Some(StatusLoop::Working));
                        }
                        "play" => a.play(woken, Reaction::Poke),
                        _ => {}
                    }
                    assert_eq!(a.rest(), None);
                    assert_eq!(a.settled_at(), None);
                    // No jump: the wake starts from the still pose.
                    assert!(
                        bytes(&a.evaluate(woken)) == held,
                        "{label}: the pose at the wake"
                    );
                    // The motion comes back.
                    assert!(
                        bytes(&a.evaluate(woken + 1.0)) != held,
                        "{label}: moving again"
                    );
                    if rest == Rest::Asleep {
                        // The mood's face swaps back while the eyes are
                        // still shut, they open as a swap blink opens them,
                        // and the asleep pose has lifted by the end of the
                        // lift.
                        let back = a.face_moments(woken);
                        if a.face_awake(woken) != ASLEEP_FACE {
                            let back = back[0];
                            assert_eq!(back.1, a.face_awake(woken), "{label}");
                            assert!(back.0 > woken, "{label}: after the wake frame");
                            assert!(a.evaluate(back.0).blink >= 0.5, "{label}: shut");
                        }
                        let opened = a.evaluate(woken + 0.12);
                        let lifted = a.evaluate(woken + WAKE_LIFT + 0.001);
                        assert_eq!(lifted.lamp, 1.0, "{label}");
                        if wake_with == "nothing" {
                            assert!(opened.blink < 0.5, "{label}: {}", opened.blink);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_wake_before_the_settle_starts_cancels_it() {
    let (_, robot) = robots().into_iter().next().expect("a corpus robot");
    let hello = robot.motion.reaction(Reaction::Hello).duration;
    let mut a = actor(&robot, Mood::Happy, Before::Both);
    let mut plain = actor(&robot, Mood::Happy, Before::Both);
    a.settle(SETTLE_AT, Rest::Asleep);
    // The settle waits for hello; a wake before hello ends cancels it.
    let woken = 1.5 + hello - 0.1;
    a.wake(woken);
    plain.play(woken, Reaction::Poke);
    a.play(woken, Reaction::Poke);
    for k in 0..300 {
        let t = 1.0 + f64::from(k) / 60.0;
        assert!(bytes(&a.evaluate(t)) == bytes(&plain.evaluate(t)), "at {t}");
    }
}

#[test]
fn an_instant_settle_holds_its_still_pose_at_once() {
    for (id, robot) in robots() {
        for mood in MOODS {
            for rest in RESTS {
                let label = format!("{id} {} {}", mood_name(mood), rest.name());
                let new = next_mood(mood);
                // A loop and a reaction run, and the mood changes, as a
                // host under reduced motion asks for its new state and
                // settles at once.
                let mut a = actor(&robot, mood, Before::Both);
                a.set_mood(SETTLE_AT, new);
                a.settle_instantly(SETTLE_AT, rest);
                assert_eq!(a.settled_at(), Some(SETTLE_AT), "{label}");
                let face = match rest {
                    Rest::Asleep => ASLEEP_FACE,
                    _ => new,
                };
                assert_eq!(a.face(SETTLE_AT), face, "{label}: the face at once");
                assert_eq!(a.mood_weights(SETTLE_AT), {
                    let mut w = [0.0; 7];
                    w[avatar_3d::motion::mood_index(new)] = 1.0;
                    w
                });
                let held = holds_still(&label, &a, SETTLE_AT);
                // The same still pose a gradual settle of the new mood
                // reaches.
                let mut calm = Actor::new(&robot, new);
                calm.settle(0.0, rest);
                let still = calm.settled_at().expect("settled");
                assert!(
                    bytes(&calm.evaluate(still)) == held,
                    "{label}: the gradual still pose"
                );
                // The face changes at the settle itself, unless it showed
                // the new face already.
                let moments = a.face_moments(SETTLE_AT - 0.5);
                assert!(moments.iter().all(|m| m.0 <= SETTLE_AT), "{label}");
                if a.face(SETTLE_AT - 1e-9) != face {
                    assert_eq!(moments.last(), Some(&(SETTLE_AT, face)), "{label}");
                }
            }
        }
    }
}

/// One call to an actor's state.
#[derive(Clone, Copy, Debug)]
enum Call {
    ToMood(Mood),
    ToLoop(Option<StatusLoop>),
    Play(Reaction),
    Settle(Rest),
    Instant(Rest),
    Wake,
}

fn send(robot: &Model, state: &mut ActorState, at: f64, call: Call) {
    match call {
        Call::ToMood(m) => state.set_mood(at, m),
        Call::ToLoop(l) => state.set_loop(at, l),
        Call::Play(r) => state.play(at, r),
        Call::Settle(r) => state.settle(robot, at, r),
        Call::Instant(r) => state.settle_instantly(at, r),
        Call::Wake => state.wake(at),
    }
}

/// A script of settles, wakes and instant settles among mood changes,
/// loops and reactions, as a stage gives them: a `set_state` or `play`
/// wakes first.
fn rest_script() -> Vec<(f64, Call)> {
    use Call::*;
    let mut out = Vec::new();
    let mut push = |at: f64, calls: &[Call]| out.extend(calls.iter().map(|c| (at, *c)));
    push(0.5, &[ToLoop(Some(StatusLoop::Working))]);
    push(2.0, &[Play(Reaction::Hello)]);
    push(2.4, &[Settle(Rest::Asleep)]);
    push(
        9.0,
        &[Wake, ToMood(Mood::Happy), ToLoop(Some(StatusLoop::Waiting))],
    );
    push(9.3, &[Settle(Rest::Awake)]);
    push(9.31, &[Wake, Play(Reaction::Poke)]);
    push(12.0, &[Settle(Rest::Awake)]);
    push(13.0, &[Settle(Rest::Asleep)]);
    push(20.0, &[Wake, ToMood(Mood::Sad), ToLoop(None)]);
    push(20.02, &[Instant(Rest::Asleep)]);
    push(26.0, &[Wake, Play(Reaction::Ask)]);
    push(
        26.1,
        &[
            Wake,
            ToMood(Mood::Working),
            ToLoop(Some(StatusLoop::Working)),
        ],
    );
    push(27.5, &[Settle(Rest::Awake)]);
    push(31.0, &[Instant(Rest::Awake)]);
    push(40.0, &[Wake, ToLoop(Some(StatusLoop::Sleepy))]);
    push(44.0, &[Settle(Rest::Asleep)]);
    out
}

#[test]
fn forgetting_old_events_keeps_every_rest_pose() {
    let (_, robot) = robots().into_iter().nth(1).expect("a corpus robot");
    let script = rest_script();
    let mut full = ActorState::new(&robot, Mood::Neutral);
    let mut pruned = ActorState::new(&robot, Mood::Neutral);
    let mut sent = 0;
    let mut cutoff = 0.0;
    while cutoff <= 60.0 {
        while sent < script.len() && script[sent].0 <= cutoff + 1.0 {
            let (at, call) = script[sent];
            send(&robot, &mut full, at, call);
            send(&robot, &mut pruned, at, call);
            sent += 1;
        }
        pruned.forget_before(&robot, cutoff);
        for k in 0..90 {
            let t = cutoff + f64::from(k) / 30.0;
            assert!(
                bytes(&pruned.evaluate(&robot, t)) == bytes(&full.evaluate(&robot, t)),
                "cutoff {cutoff}: the pose at {t} differs"
            );
            assert_eq!(pruned.face(&robot, t), full.face(&robot, t));
        }
        assert_eq!(
            pruned.face_moments(&robot, cutoff),
            full.face_moments(&robot, cutoff),
            "cutoff {cutoff}"
        );
        match full.settled_at(&robot) {
            Some(s) if s > cutoff => assert_eq!(pruned.settled_at(&robot), Some(s)),
            Some(_) => assert!(pruned.settled_at(&robot).is_some_and(|p| p <= cutoff)),
            None => assert_eq!(pruned.settled_at(&robot), None),
        }
        cutoff += 0.25;
    }
    assert_eq!(sent, script.len());
    // Long after the last settle only it is held.
    assert_eq!(pruned.rest_changes().count(), 1);
    assert_eq!(pruned.loop_changes(), []);
    assert_eq!(pruned.reactions().count(), 0);
}

#[test]
fn rest_digests_equal_the_pins() {
    let committed = rests::committed_rests();
    let lines = rests::rest_lines();
    assert_eq!(
        lines.len(),
        committed.len(),
        "the rest pins' count differs; rerun the robot_pins example with --write if the change is \
         intended"
    );
    for (got, want) in lines.iter().zip(&committed) {
        assert_eq!(
            got, want,
            "rerun the robot_pins example with --write if the change is intended"
        );
    }
}
