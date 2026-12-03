//! Speaking through the stage: the drawn mood's talking faces are built
//! once the robot talks and the mouth opens only once they are resident;
//! a level above silence wakes a settled robot; a settle waits until the
//! speech has been quiet; and a robot that never speaks asks for nothing.

use avatar_3d::motion::{Rest, SPEECH_HUSH};
use avatar_3d::robot::{talk_slot, texture_slots};
use avatar_3d_stage::{BuildMode, Event, Target};
use avatar_small_robots::Mood;

use crate::support::{harness, robot, spec, Harness, TextureWork};

/// Frames at 60 Hz between two levels, as a host gives them every 0.1 s.
const EVERY: usize = 6;

/// Speaks `levels` for key `a`, one every [`EVERY`] frames, calling `each`
/// after every frame.
fn speak(h: &mut Harness, levels: &[f32], mut each: impl FnMut(&Harness)) {
    for level in levels {
        h.stage.set_speaking("a", *level);
        for _ in 0..EVERY {
            h.frame().expect("the frame draws");
            each(h);
        }
    }
}

/// The `Settled` events so far, by time.
fn settled(h: &Harness) -> Vec<f64> {
    h.events
        .iter()
        .filter_map(|e| match e {
            Event::Settled { time, .. } => Some(*time),
            _ => None,
        })
        .collect()
}

#[test]
fn talking_faces_are_built_when_the_robot_talks_and_open_the_mouth_once_resident() {
    let mut h = harness(Target::Image, BuildMode::Workers);
    h.stage.set_creatures(&[spec("a", 1)]);
    h.until_drawn(&["a"]);
    let built = robot(&crate::support::genome(1));
    assert!(texture_slots(&built) > built.textures.len(), "a head face");
    h.builder.hold_textures();
    // Until the talking faces land the mouth stays the face set's own,
    // while the head and the lights move.
    let mut moved = false;
    speak(&mut h, &[0.2, 0.25, 0.12, 0.25, 0.2], |h| {
        let item = h.item("a");
        assert_eq!(item.pose.speech, 0.0);
        assert_eq!(item.talking, None);
        moved |= item.pose.glow > 0.0;
    });
    assert!(moved, "the lights pulse before the mouth can open");
    let edge = h.item("a").edge;
    let asked: Vec<_> = h
        .builder
        .texture_calls()
        .into_iter()
        .filter(|c| c.work == TextureWork::Talk(Mood::Neutral))
        .collect();
    assert_eq!(asked.len(), 1, "asked for once");
    assert_eq!(asked[0].px, edge, "at the edge the layers have");

    h.land_textures();
    let mut opened = Vec::new();
    speak(&mut h, &[0.25, 0.25, 0.05, 0.25, 0.25, 0.0], |h| {
        let item = h.item("a");
        assert!(item.missing.is_empty(), "{:?}", item.missing);
        if let Some(slot) = item.talking {
            opened.push(slot);
            assert!(item.pose.speech >= 0.25, "{}", item.pose.speech);
        }
    });
    // Both openings show, as drawn and blinking or not.
    let open = |o, b| talk_slot(&built, o, b).expect("a talking slot");
    assert!(opened.contains(&open(2, false)), "{opened:?}");
    assert!(opened
        .iter()
        .all(|s| [open(1, false), open(1, true), open(2, false), open(2, true)].contains(s)));
    // Quiet again, the mouth is the face set's own.
    for _ in 0..60 {
        h.frame().unwrap();
    }
    assert_eq!(h.item("a").talking, None);
    assert_eq!(h.item("a").pose.speech, 0.0);
}

#[test]
fn speaking_wakes_a_settled_robot_and_a_settle_waits_until_it_is_quiet() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.set_creatures(&[spec("a", 1)]);
    h.until_drawn(&["a"]);
    h.stage.settle("a", Rest::Awake);
    h.until("settled", |h| settled(h).len() == 1);
    let still = h.item("a");

    // A level above silence wakes it: the next frames move again.
    let mut woke = false;
    speak(&mut h, &[0.2, 0.25], |h| {
        woke |= h.item("a").pose != still.pose
    });
    assert!(woke, "speaking wakes the robot");

    // A settle given while it talks waits until the speech has been quiet.
    h.stage.settle("a", Rest::Awake);
    speak(&mut h, &[0.25, 0.1, 0.2], |_| {});
    h.stage.set_speaking("a", 0.0);
    h.frame().unwrap();
    let hushed = h.t;
    h.until("settled again", |h| settled(h).len() == 2);
    let at = settled(&h)[1];
    assert!(
        at >= hushed + SPEECH_HUSH,
        "settled at {at}, hushed at {hushed}"
    );
    assert_eq!(h.item("a").pose.speech, 0.0);
}

#[test]
fn a_robot_that_never_speaks_asks_for_no_talking_faces() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.set_creatures(&[spec("a", 1)]);
    h.until_drawn(&["a"]);
    // Levels for a key not in the cast, and levels at silence, change
    // nothing and report nothing.
    h.stage.set_speaking("nobody", 0.3);
    speak(&mut h, &[0.0, 0.001, f32::NAN, -1.0], |h| {
        assert_eq!(h.item("a").pose.speech, 0.0);
        assert_eq!(h.item("a").talking, None);
    });
    assert!(
        h.events
            .iter()
            .all(|e| !matches!(e, Event::CommandDropped { .. })),
        "{:?}",
        h.events
    );
    assert!(h
        .builder
        .texture_calls()
        .iter()
        .all(|c| !matches!(c.work, TextureWork::Talk(_))));
}
