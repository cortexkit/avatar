//! Rest through the stage: a settle is reported once when its robot holds
//! still, every later frame draws the same, no time passes while every
//! creature in view rests, an instant settle holds on the very next frame,
//! and a command wakes the robot from its still pose.

use avatar_3d::motion::{Reaction, Rest, StatusLoop, ASLEEP_FACE};
use avatar_3d_stage::fake::FakeItem;
use avatar_3d_stage::{BuildMode, CommandKind, Event, Target};
use avatar_small_robots::Mood;

use crate::support::{harness, spec, Harness};

/// A stage drawing `a` of seed 1 in the plaza, built and shown, working.
fn working() -> Harness {
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.set_creatures(&[spec("a", 1)]);
    h.until_drawn(&["a"]);
    h.stage
        .set_state("a", Mood::Working, Some(StatusLoop::Working));
    for _ in 0..30 {
        h.frame().unwrap();
    }
    h
}

/// The `Settled` events so far: each key, rest and time.
fn settled(h: &Harness) -> Vec<(String, Rest, f64)> {
    h.events
        .iter()
        .filter_map(|e| match e {
            Event::Settled { key, rest, time } => Some((key.clone(), *rest, *time)),
            _ => None,
        })
        .collect()
}

/// Whether two drawn items look the same: pose, face drawn, place, edge
/// and textures. Prints the fields that differ.
fn same(a: &FakeItem, b: &FakeItem) -> bool {
    let mut differ = Vec::new();
    if a.pose.bones != b.pose.bones {
        differ.push("bones".to_owned());
    }
    for (name, x, y) in [
        ("blink", a.pose.blink, b.pose.blink),
        ("glow", a.pose.glow, b.pose.glow),
        ("thrust", a.pose.thrust, b.pose.thrust),
        ("lamp", a.pose.lamp, b.pose.lamp),
    ] {
        if x != y {
            differ.push(format!("{name} {x} {y}"));
        }
    }
    if a.pose != b.pose {
        differ.push(format!("pose face {:?} {:?}", a.pose.face, b.pose.face));
    }
    if a.posed_face != b.posed_face {
        differ.push(format!("posed {:?} {:?}", a.posed_face, b.posed_face));
    }
    if a.offset != b.offset {
        differ.push(format!("offset {:?} {:?}", a.offset, b.offset));
    }
    if a.edge != b.edge {
        differ.push(format!("edge {} {}", a.edge, b.edge));
    }
    if a.faces != b.faces || a.generation != b.generation {
        differ.push(format!("faces {:?} {:?}", a.faces, b.faces));
    }
    if !differ.is_empty() {
        println!("{}: {differ:?}", a.key);
    }
    differ.is_empty()
}

/// Whether two drawn items show the same pose and face, whatever edge
/// their layers have: a robot drawn at more than twice the pixels it needs
/// may move to smaller layers later, which draws it no differently.
fn same_pose(a: &FakeItem, b: &FakeItem) -> bool {
    a.pose == b.pose && a.posed_face == b.posed_face
}

/// Renders until the stage reports a `Settled` beyond the `before` already
/// seen; the item drawn by the frame that reported it.
fn until_settled(h: &mut Harness, before: usize) -> FakeItem {
    h.until("settled", |h| settled(h).len() > before);
    h.item("a")
}

#[test]
fn a_settle_is_reported_once_when_every_later_frame_draws_the_same() {
    for rest in [Rest::Awake, Rest::Asleep] {
        let mut h = working();
        h.stage.play("a", Reaction::Hello);
        h.frame().unwrap();
        h.stage.settle("a", rest);
        h.frame().unwrap();
        let asked = h.last().unwrap().target_time;
        let still = until_settled(&mut h, 0);
        let reported = settled(&h);
        assert_eq!(reported.len(), 1);
        let (key, got, time) = reported[0].clone();
        assert_eq!((key.as_str(), got), ("a", rest));
        assert_eq!(time, h.t, "stamped with the frame that drew it still");
        // Hello plays to its end first, and the rest takes its eases.
        assert!(time > asked + 0.5, "{rest:?}: settled at {time}");
        match rest {
            Rest::Awake => assert_eq!((still.pose.face, still.pose.blink), (Mood::Working, 0.0)),
            _ => assert_eq!((still.pose.face, still.pose.blink), (ASLEEP_FACE, 1.0)),
        }
        assert_eq!(
            still.posed_face, still.pose.face,
            "the face drawn is the pose's"
        );
        for _ in 0..200 {
            h.frame().unwrap();
            assert!(
                same(&h.item("a"), &still),
                "{rest:?}: a later frame differs"
            );
        }
        assert_eq!(settled(&h).len(), 1, "{rest:?}: reported once");
    }
}

#[test]
fn a_settle_woken_before_it_holds_still_reports_nothing() {
    let mut h = working();
    h.stage.settle("a", Rest::Asleep);
    for _ in 0..10 {
        h.frame().unwrap();
    }
    h.stage.play("a", Reaction::Poke);
    for _ in 0..300 {
        h.frame().unwrap();
    }
    assert_eq!(settled(&h), []);
    // A second settle is reported on its own.
    h.stage.settle("a", Rest::Awake);
    until_settled(&mut h, 0);
    h.stage.settle("a", Rest::Asleep);
    until_settled(&mut h, 1);
    let rests: Vec<Rest> = settled(&h).into_iter().map(|s| s.1).collect();
    assert_eq!(rests, [Rest::Awake, Rest::Asleep]);
}

#[test]
fn after_an_all_settled_gap_the_next_frame_advances_no_time_and_drops_nothing() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.set_creatures(&[spec("a", 1), spec("b", 2)]);
    h.until_drawn(&["a", "b"]);
    h.stage.settle("a", Rest::Asleep);
    h.until("a settled", |h| settled(h).len() == 1);

    // b still moves, so a gap still steps and drops frames.
    let time = |h: &Harness| h.last().unwrap().stage_time;
    let dropped = |h: &Harness| h.stage.frame_stats().frames_dropped;
    let (before, drops) = (time(&h), dropped(&h));
    h.step(10.0);
    assert!(
        (time(&h) - before - 0.25).abs() < 1e-9,
        "a quarter-second step"
    );
    assert_eq!(dropped(&h) - drops, 599);

    h.stage.settle("b", Rest::Awake);
    h.until("b settled", |h| settled(h).len() == 2);
    let still: Vec<FakeItem> = ["a", "b"].map(|k| h.item(k)).into();
    let (before, drops) = (time(&h), dropped(&h));
    h.step(10.0);
    assert_eq!(time(&h), before, "no time passed at rest");
    assert_eq!(dropped(&h), drops, "the rest dropped no frames");
    for (k, item) in ["a", "b"].iter().zip(&still) {
        assert!(same(&h.item(k), item), "{k} drawn the same");
    }
    // A frame that finds everything still again advances nothing either.
    h.step(1.0 / 60.0);
    assert_eq!(time(&h), before);

    // A command wakes b from the pose it held, with no step on the frame
    // that takes it; time runs again from the frame after.
    h.stage.set_state("b", Mood::Happy, None);
    h.step(3.0);
    assert_eq!(time(&h), before);
    assert_eq!(dropped(&h), drops);
    assert!(same(&h.item("b"), &still[1]), "b wakes from its still pose");
    h.step(1.0 / 60.0);
    assert!(
        (time(&h) - before - 1.0 / 60.0).abs() < 1e-9,
        "time runs again"
    );
    for _ in 0..60 {
        h.frame().unwrap();
    }
    assert!(!same(&h.item("b"), &still[1]), "b moves again");
}

#[test]
fn an_instant_settle_holds_its_still_pose_on_the_very_next_frame() {
    let mut h = working();
    // Make the happy face set resident first, so the switch need not wait
    // for it.
    h.stage.set_state("a", Mood::Happy, None);
    h.until("happy drawn", |h| h.item("a").pose.face == Mood::Happy);
    h.stage
        .set_state("a", Mood::Working, Some(StatusLoop::Working));
    h.until("working drawn", |h| h.item("a").pose.face == Mood::Working);
    for _ in 0..30 {
        h.frame().unwrap();
    }

    h.stage.set_state("a", Mood::Happy, None);
    h.stage.settle_instantly("a", Rest::Awake);
    h.frame().unwrap();
    let still = h.item("a");
    assert_eq!(
        settled(&h),
        [("a".to_owned(), Rest::Awake, h.t)],
        "settled after that frame"
    );
    assert_eq!(still.pose.face, Mood::Happy, "the face switched at once");
    assert_eq!(still.posed_face, Mood::Happy);
    assert_eq!(still.pose.blink, 0.0, "without a blink");
    for _ in 0..120 {
        h.frame().unwrap();
        assert!(same(&h.item("a"), &still), "a later frame differs");
    }
    assert_eq!(h.stage.frame_stats().late_face_switches, 0);
}

#[test]
fn an_instant_settle_waits_behind_a_held_mood_until_its_face_is_drawable() {
    // Texture work is held on the workers; an inline build would wait for
    // it inside the render call.
    let mut h = harness(Target::Image, BuildMode::Workers);
    h.stage.set_creatures(&[spec("a", 1)]);
    h.until_drawn(&["a"]);
    h.stage
        .set_state("a", Mood::Working, Some(StatusLoop::Working));
    h.until("working drawn", |h| h.item("a").pose.face == Mood::Working);
    h.builder.hold_textures();
    h.stage.set_state("a", Mood::Sad, None);
    h.stage.settle_instantly("a", Rest::Awake);
    for _ in 0..3 {
        h.frame().unwrap();
        assert_eq!(h.item("a").pose.face, Mood::Working, "held");
    }
    assert_eq!(settled(&h), []);
    h.land_textures();
    h.frame().unwrap();
    let still = h.item("a");
    assert_eq!(still.pose.face, Mood::Sad, "the face switched at once");
    assert_eq!(still.pose.blink, 0.0);
    assert_eq!(settled(&h), [("a".to_owned(), Rest::Awake, h.t)]);
    for _ in 0..60 {
        h.frame().unwrap();
        assert!(same(&h.item("a"), &still));
    }
}

#[test]
fn a_robot_listed_after_a_settle_appears_at_rest() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.set_creatures(&[spec("a", 1)]);
    h.stage.set_state("a", Mood::Sleepy, None);
    h.stage.settle("a", Rest::Asleep);
    h.until_drawn(&["a"]);
    let first = h.item("a");
    assert_eq!(
        (first.pose.face, first.pose.blink),
        (ASLEEP_FACE, 1.0),
        "asleep from its first frame"
    );
    h.until("settled", |h| settled(h).len() == 1);
    assert!(same_pose(&h.item("a"), &first));
    // A settle for a key not in the cast is dropped and reported.
    h.stage.settle("zz", Rest::Awake);
    h.frame().unwrap();
    assert!(h.events.iter().any(|e| matches!(
        e,
        Event::CommandDropped { key, command: CommandKind::Settle, .. } if key == "zz"
    )));
}

#[test]
fn asleep_shows_the_neutral_face_and_wakes_into_the_moods_own() {
    // b stays awake, so stage time runs while a sleeps.
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.set_creatures(&[spec("a", 1), spec("b", 2)]);
    h.stage.set_state("a", Mood::Happy, None);
    h.until_drawn(&["a", "b"]);
    h.until("happy drawn", |h| h.item("a").pose.face == Mood::Happy);
    h.stage.settle("a", Rest::Asleep);
    let still = until_settled(&mut h, 0);
    assert_eq!(
        (still.pose.face, still.posed_face),
        (ASLEEP_FACE, ASLEEP_FACE)
    );
    assert_eq!(
        h.stage.frame_stats().late_face_switches,
        0,
        "swapped under shut eyes"
    );
    // Asleep longer than an unused set stays resident, the happy face is
    // still ready to wake into.
    let asleep_at = h.last().unwrap().stage_time;
    h.until("long asleep", |h| {
        h.last().unwrap().stage_time > asleep_at + 12.0
    });
    assert!(same_pose(&h.item("a"), &still));
    h.stage.play("a", Reaction::Poke);
    h.frame().unwrap();
    assert!(
        same_pose(&h.item("a"), &still),
        "the wake frame draws the still pose"
    );
    h.until("happy again", |h| h.item("a").pose.face == Mood::Happy);
    assert!(
        h.item("a").pose.blink >= 0.5,
        "swapped back with the eyes shut"
    );
    assert_eq!(h.stage.frame_stats().late_face_switches, 0);
}
