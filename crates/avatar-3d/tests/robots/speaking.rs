//! Speaking: the smoothed level follows the levels given exactly as the
//! envelope's closed forms work out by hand; poses with speech depend only
//! on the events and the time; a settle waits behind talking; and a robot
//! that never talks, or has stopped, is posed exactly as without speech.

use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::motion::{
    loudness, pose_bytes, Actor, ActorState, Pose, Rest, StatusLoop, IDLE_BLEND, SPEECH_FALL,
    SPEECH_FLOOR, SPEECH_HUSH, SPEECH_LOUD_DB, SPEECH_QUIET_DB, SPEECH_RAMP, SPEECH_RISE,
};
use avatar_3d::robot::build_with;
use avatar_small_robots::Mood;

use crate::cases;
use crate::speech;

fn bytes(pose: &Pose) -> Vec<u8> {
    pose_bytes(pose).expect("a pose is finite")
}

/// The first corpus robot, untextured.
fn robot() -> Model {
    let (_, genome) = cases::corpus().remove(0);
    build_with(&genome, BuildOptions::untextured())
}

/// The smoothed level of an envelope value `y`.
fn level_of(y: f64) -> f64 {
    if y <= SPEECH_FLOOR {
        0.0
    } else {
        (y - SPEECH_FLOOR) / (1.0 - SPEECH_FLOOR)
    }
}

#[test]
#[allow(clippy::disallowed_methods)]
fn the_smoothed_level_is_the_envelope_worked_out_by_hand() {
    // The constants the hand-worked values below assume.
    assert_eq!(
        (
            SPEECH_RAMP,
            SPEECH_RISE,
            SPEECH_FALL,
            SPEECH_FLOOR,
            SPEECH_HUSH
        ),
        (0.1, 0.05, 0.1, 0.08, 0.5)
    );
    let robot = robot();
    let mut a = Actor::new(&robot, Mood::Neutral);
    // Full scale is the loudest speech, 1 on the loudness scale.
    a.speak(1.0, 1.0);
    a.speak(1.3, 0.0);
    let level = |t: f64| a.evaluate(t).speech;
    let near = |got: f64, want: f64, label: &str| {
        assert!((got - want).abs() < 1e-12, "{label}: {got} against {want}");
    };

    // From 1.0 the target climbs 10 per second to 1 at 1.1, and the
    // envelope rises after it from 0 with τ = 0.05: its gap to the target
    // grows to 10τ = 0.5 as 0.5 (1 − e^(−s/τ)).
    let rise = |s: f64| 10.0 * s - 0.5 * (1.0 - (-s / 0.05).exp());
    assert_eq!(level(0.99), 0.0);
    near(level(1.05), level_of(rise(0.05)), "half way up the ramp");
    let top = rise(0.1);
    near(level(1.1), level_of(top), "the ramp's end");
    // Then the target holds at 1 and the gap closes as e^(−s/τ).
    let held = |s: f64| 1.0 - (1.0 - top) * (-s / 0.05).exp();
    near(level(1.2), level_of(held(0.1)), "the target held");

    // At 1.3 the target falls 10 per second to 0 by 1.4. The envelope,
    // still rising, meets it after s* = τ ln(1 + gap / 0.5), then falls
    // after it with τ = 0.1: its gap tends to −10 · 0.1 = −1.
    let y0 = held(0.2);
    let meet = 0.05 * (1.0 + (1.0 - y0) / 0.5).ln();
    assert!(meet > 0.0 && meet < 0.01);
    let fall = |s: f64| (1.0 - 10.0 * s) + (1.0 - (-(s - meet) / 0.1).exp());
    near(
        level(1.35),
        level_of(fall(0.05)),
        "falling after the meeting",
    );
    let bottom = fall(0.1);
    near(level(1.4), level_of(bottom), "the fall's ramp end");
    // Then the target is 0 and the envelope decays as e^(−s/0.1),
    // reaching the floor before the hush ends.
    near(
        level(1.6),
        level_of(bottom * (-0.2f64 / 0.1).exp()),
        "decaying",
    );
    let silent = 1.4 + 0.1 * (bottom / SPEECH_FLOOR).ln();
    assert!(silent < 1.3 + SPEECH_HUSH);
    assert!(level(silent - 0.001) > 0.0);
    assert_eq!(level(silent + 0.001), 0.0);
    assert_eq!(level(1.3 + SPEECH_HUSH), 0.0);

    // The loudness scale: −40 dBov is silence, −8 dBov the loudest, and
    // linear in decibels between.
    assert_eq!(
        (SPEECH_QUIET_DB, SPEECH_LOUD_DB),
        (-40.0, -8.0),
        "the constants the values below assume"
    );
    assert_eq!(loudness(0.0), 0.0);
    assert_eq!(loudness(f64::NAN), 0.0);
    assert_eq!(loudness(2.0), 1.0);
    assert_eq!(loudness(10f64.powf(-50.0 / 20.0)), 0.0);
    near(
        loudness(10f64.powf(-24.0 / 20.0)),
        0.5,
        "half way in decibels",
    );
    near(
        loudness(10f64.powf(-16.0 / 20.0)),
        0.75,
        "three quarters of the way",
    );
}

/// The times poses are compared at, around and through the script.
fn sample_times() -> Vec<f64> {
    (0..90).map(|i| 0.37 + 0.0473 * f64::from(i)).collect()
}

#[test]
fn poses_with_speech_depend_only_on_the_events_and_the_time() {
    let robot = robot();
    for mood in speech::MOODS_SPOKEN {
        let a = speech::actor(&robot, mood);
        let forward: Vec<Vec<u8>> = sample_times()
            .iter()
            .map(|t| bytes(&a.evaluate(*t)))
            .collect();
        // Asked in another order, the poses are the same.
        let mut order: Vec<usize> = (0..forward.len()).collect();
        order.reverse();
        order.rotate_left(17);
        for i in order {
            assert_eq!(
                bytes(&a.evaluate(sample_times()[i])),
                forward[i],
                "{mood:?}"
            );
        }
        // The same events given in another order across their kinds give the
        // same poses: the settle and hello first, then the levels.
        let mut b = Actor::new(&robot, mood);
        b.play(speech::HELLO_AT, avatar_3d::motion::Reaction::Hello);
        b.settle(speech::SETTLE_AT, Rest::Awake);
        for (i, level) in speech::LEVELS.iter().enumerate() {
            b.speak(speech::SPEAK_FROM + 0.1 * i as f64, *level);
        }
        b.speak(speech::hushed_at(), 0.0);
        assert_eq!(b.settled_at(), a.settled_at(), "{mood:?}");
        for (t, want) in sample_times().iter().zip(&forward) {
            assert_eq!(&bytes(&b.evaluate(*t)), want, "{mood:?} at {t}");
        }
        // Forgetting what is over by a time changes no pose from then on.
        for cut in [0.9, 1.7, 2.6, 3.4] {
            let mut state: ActorState = a.state().clone();
            state.forget_before(&robot, cut);
            let f = Actor::from_state(&robot, state);
            for (t, want) in sample_times().iter().zip(&forward) {
                if *t >= cut {
                    assert_eq!(&bytes(&f.evaluate(*t)), want, "{mood:?} cut {cut} at {t}");
                }
            }
        }
    }
}

#[test]
fn a_settle_waits_until_the_talking_has_been_quiet() {
    let robot = robot();
    let a = speech::actor(&robot, Mood::Neutral);
    // The same events but the settle.
    let mut talking = Actor::new(&robot, Mood::Neutral);
    for (i, level) in speech::LEVELS.iter().enumerate() {
        talking.speak(speech::SPEAK_FROM + 0.1 * i as f64, *level);
    }
    talking.speak(speech::hushed_at(), 0.0);
    talking.play(speech::HELLO_AT, avatar_3d::motion::Reaction::Hello);
    let start = speech::hushed_at() + SPEECH_HUSH;
    // Until it starts the settle changes nothing; from then the idle layer
    // fades out.
    for t in [speech::SETTLE_AT, 2.0, 2.4, start] {
        assert_eq!(bytes(&a.evaluate(t)), bytes(&talking.evaluate(t)), "at {t}");
    }
    assert_ne!(
        bytes(&a.evaluate(start + 0.2)),
        bytes(&talking.evaluate(start + 0.2))
    );
    let still = a.settled_at().expect("it settles");
    assert!(still >= start + IDLE_BLEND, "{still}");
    let held = bytes(&a.evaluate(still));
    for d in [0.01, 0.3, 2.0, 50.0] {
        assert_eq!(bytes(&a.evaluate(still + d)), held, "{d} s after {still}");
    }
    assert_eq!(a.evaluate(still).speech, 0.0);

    // Talking that has not ended holds the settle back for as long as it
    // goes on, and a pause shorter than the hush does not end it.
    let mut b = Actor::new(&robot, Mood::Neutral);
    b.speak(0.5, 0.2);
    b.settle(0.6, Rest::Asleep);
    assert_eq!(b.settled_at(), Some(f64::INFINITY));
    b.speak(1.0, 0.0);
    b.speak(1.3, 0.15);
    assert_eq!(b.settled_at(), Some(f64::INFINITY));
    b.speak(1.6, 0.0);
    let start = 1.6 + SPEECH_HUSH;
    let mut quiet = Actor::new(&robot, Mood::Neutral);
    quiet.settle(start, Rest::Asleep);
    // Settling from `start` gives the poses a settle given then gives,
    // apart from the talking before it.
    for t in [start, start + 0.4, start + 1.2, start + 3.0] {
        assert_eq!(bytes(&b.evaluate(t)), bytes(&quiet.evaluate(t)), "at {t}");
    }
    assert_eq!(b.settled_at(), quiet.settled_at());

    // An instant settle does not wait, and the talking goes on over it
    // until the speech is quiet.
    let mut c = Actor::new(&robot, Mood::Neutral);
    c.speak(0.5, 0.2);
    c.settle_instantly(0.6, Rest::Awake);
    c.speak(0.9, 0.0);
    assert_eq!(c.settled_at(), Some(0.9 + SPEECH_HUSH + 0.001));
}

#[test]
fn a_robot_that_does_not_talk_is_posed_as_without_speech() {
    let robot = robot();
    for mood in speech::MOODS_SPOKEN {
        let mut plain = Actor::new(&robot, mood);
        plain.set_loop(0.0, Some(StatusLoop::Working));
        plain.play(0.4, avatar_3d::motion::Reaction::Hello);
        plain.settle(2.0, Rest::Asleep);
        plain.wake(6.0);
        // Levels at or below silence, and zeros, move nothing.
        let mut silent = plain.clone();
        for i in 0..40 {
            let level = if i % 3 == 0 { 0.0 } else { 0.001 };
            silent.speak(0.1 * f64::from(i), level);
        }
        assert_eq!(silent.settled_at(), plain.settled_at());
        // A robot that talked and stopped is posed as one that never did,
        // before it talked and once it has been quiet for the hush.
        let mut spoke = Actor::new(&robot, mood);
        spoke.set_loop(0.0, Some(StatusLoop::Working));
        spoke.play(0.4, avatar_3d::motion::Reaction::Hello);
        for (i, level) in speech::LEVELS.iter().enumerate() {
            spoke.speak(0.5 + 0.1 * i as f64, *level);
        }
        spoke.speak(2.5, 0.0);
        let mut never = Actor::new(&robot, mood);
        never.set_loop(0.0, Some(StatusLoop::Working));
        never.play(0.4, avatar_3d::motion::Reaction::Hello);
        for i in 0..400 {
            let t = 0.0173 * f64::from(i);
            let pose = bytes(&plain.evaluate(t));
            assert_eq!(bytes(&silent.evaluate(t)), pose, "{mood:?} silent at {t}");
            assert_eq!(silent.evaluate(t).speech, 0.0);
            let (s, n) = (bytes(&spoke.evaluate(t)), bytes(&never.evaluate(t)));
            if !(0.5..3.0).contains(&t) {
                assert_eq!(s, n, "{mood:?} after talking at {t}");
            }
        }
        // While it talks the head and the lights move.
        assert_ne!(bytes(&spoke.evaluate(1.15)), bytes(&never.evaluate(1.15)));
        assert!(spoke.evaluate(1.15).speech > 0.0);
        assert!(spoke.evaluate(1.15).glow > never.evaluate(1.15).glow);
    }
}
