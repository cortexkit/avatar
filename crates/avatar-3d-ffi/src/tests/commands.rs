//! Commands through the C API: argument checks, value encodings, and the
//! effect each command has on the frames that follow.

use std::ffi::c_char;
use std::ptr;

use avatar_3d_stage::Target;

use super::support::*;
use crate::outputs::*;
use crate::values::{REST_ASLEEP, REST_AWAKE, VIEW_PLAZA, VIEW_STAGE};
use crate::*;

/// A string that is not UTF-8.
const NOT_UTF8: &[u8] = b"\xff\xfe\0";

fn not_utf8() -> *const c_char {
    NOT_UTF8.as_ptr().cast()
}

#[test]
fn every_call_refuses_a_null_stage() {
    let stage: *mut AvatarStageHandle = ptr::null_mut();
    let key = c("a");
    let mood = c("happy");
    let reaction = c("poke");
    let row = Row::robot("a", 1);
    let spec = row.spec();
    unsafe {
        assert_eq!(
            avatar_stage_set_creatures(stage, &spec, 1),
            INVALID_ARGUMENT
        );
        assert_eq!(
            avatar_stage_set_creatures(stage, ptr::null(), 0),
            INVALID_ARGUMENT
        );
        assert_eq!(
            avatar_stage_set_state(stage, key.as_ptr(), mood.as_ptr(), ptr::null()),
            INVALID_ARGUMENT
        );
        assert_eq!(
            avatar_stage_play(stage, key.as_ptr(), reaction.as_ptr()),
            INVALID_ARGUMENT
        );
        assert_eq!(
            avatar_stage_settle(stage, key.as_ptr(), REST_AWAKE, 0),
            INVALID_ARGUMENT
        );
        assert_eq!(
            avatar_stage_set_speaking(stage, key.as_ptr(), 0.5),
            INVALID_ARGUMENT
        );
        assert_eq!(
            avatar_stage_set_view(stage, VIEW_PLAZA, ptr::null()),
            INVALID_ARGUMENT
        );
        assert_eq!(avatar_stage_orbit(stage, 0.0, 0.0), INVALID_ARGUMENT);
        assert_eq!(avatar_stage_zoom(stage, 1.0), INVALID_ARGUMENT);
        assert_eq!(
            avatar_stage_set_picture(stage, ptr::null()),
            INVALID_ARGUMENT
        );
        assert_eq!(avatar_stage_turn_in(stage, 0.25), INVALID_ARGUMENT);
        let mut margins = AvatarPictureMargins {
            top: 1.0,
            ..Default::default()
        };
        let mut ready = 7;
        assert_eq!(
            avatar_stage_picture_margins(stage, key.as_ptr(), &mut margins, &mut ready),
            INVALID_ARGUMENT
        );
        assert_eq!((margins, ready), (AvatarPictureMargins::default(), 0));
        assert_eq!(avatar_stage_resize(stage, 10, 10, 1.0), INVALID_ARGUMENT);
        assert_eq!(avatar_stage_set_max_fps(stage, 30), INVALID_ARGUMENT);
        assert_eq!(avatar_stage_pause(stage), INVALID_ARGUMENT);
        assert_eq!(avatar_stage_resume(stage), INVALID_ARGUMENT);
        assert_eq!(avatar_stage_render(stage, 1.0), INVALID_ARGUMENT);

        let mut tapped = ptr::dangling_mut();
        assert_eq!(
            avatar_stage_tap(stage, 1.0, 1.0, &mut tapped),
            INVALID_ARGUMENT
        );
        assert!(tapped.is_null());

        let mut anchors = ptr::dangling_mut();
        let mut count = usize::MAX;
        assert_eq!(
            avatar_stage_anchors(stage, &mut anchors, &mut count),
            INVALID_ARGUMENT
        );
        assert!(anchors.is_null());
        assert_eq!(count, 0);

        let mut events = ptr::dangling_mut();
        let mut count = usize::MAX;
        assert_eq!(
            avatar_stage_events(stage, &mut events, &mut count),
            INVALID_ARGUMENT
        );
        assert!(events.is_null());
        assert_eq!(count, 0);

        let mut stats = AvatarFrameStats {
            cpu_count: 9,
            frames_dropped: 9,
            ..AvatarFrameStats::default()
        };
        assert_eq!(
            avatar_stage_frame_stats(stage, &mut stats),
            INVALID_ARGUMENT
        );
        assert_eq!(stats, AvatarFrameStats::default());
    }
    let image = render_image(stage, 1.0);
    assert_eq!(image.status, INVALID_ARGUMENT);
    assert!(image.pixels.is_none());
    assert_eq!((image.len, image.width, image.height), (0, 0, 0));
}

#[test]
fn per_row_refusals_return_ok_and_arrive_as_skipped_events() {
    let mut f = Fixture::new(Target::Image);
    let mut unknown_type = Row::robot("b", 2);
    unknown_type.avatar_type = c("creature.unknown");
    // An unknown type with a genome of another length is still an unknown
    // type, never a malformed row.
    unknown_type.genome.truncate(100);
    let mut unknown_version = Row::robot("c", 3);
    unknown_version.version = 3;
    let mut short = Row::robot("d", 4);
    short.genome.pop();
    let mut empty = Row::robot("e", 5);
    empty.genome.clear();
    let rows = [
        Row::robot("a", 1),
        unknown_type,
        unknown_version,
        short,
        empty,
        Row::robot("a", 6),
    ];
    assert_eq!(f.set_creatures(&rows), OK);
    let applied_at = f.t + TICK;
    // The first valid row of "a" is the cast.
    let events = f.until_ready(&["a"]);
    let skipped: Vec<(Option<String>, u32, u32, u32)> = events
        .into_iter()
        .filter(|e| e.kind == EVENT_SKIPPED)
        .map(|e| {
            assert_eq!(
                e.time, applied_at,
                "stamped with the frame that applied the call"
            );
            (e.key, e.reason, e.command, e.dropped)
        })
        .collect();
    let row = |key: &str, reason| (Some(key.to_owned()), reason, 0, 0);
    assert_eq!(
        skipped,
        [
            row("b", SKIP_UNKNOWN_TYPE),
            row("c", SKIP_UNKNOWN_VERSION),
            row("d", SKIP_GENOME_LENGTH),
            row("e", SKIP_GENOME_LENGTH),
            row("a", SKIP_DUPLICATE_KEY),
        ]
    );
    let drawn = f.fake.last_frame().expect("a frame was drawn");
    assert_eq!(drawn.keys(), ["a"]);
    assert_eq!(f.fake.uploads().len(), 1);
}

#[test]
fn wild_rows_at_version_3_are_drawn_beside_robots_and_earlier_versions_skipped() {
    let mut f = Fixture::new(Target::Image);
    let rows = [
        Row::wild("w1", 7, 1),
        Row::wild("w2", 7, 2),
        Row::wild("w", 7, 3),
        Row::robot("r", 1),
        Row::robot("w", 2),
    ];
    assert_eq!(f.set_creatures(&rows), OK);
    let events = f.until_ready(&["w", "r"]);
    let skipped: Vec<(Option<String>, u32)> = events
        .into_iter()
        .filter(|e| e.kind == EVENT_SKIPPED)
        .map(|e| (e.key, e.reason))
        .collect();
    let row = |key: &str, reason| (Some(key.to_owned()), reason);
    assert_eq!(
        skipped,
        [
            row("w1", SKIP_UNKNOWN_VERSION),
            row("w2", SKIP_UNKNOWN_VERSION),
            row("w", SKIP_DUPLICATE_KEY),
        ]
    );
    let drawn = f.fake.last_frame().expect("a frame was drawn");
    assert_eq!(drawn.keys(), ["w", "r"]);
}

#[test]
fn wild_plus_and_pixel_critter_rows_at_versions_1_and_2_are_drawn_and_others_skipped() {
    let mut f = Fixture::new(Target::Image);
    let mut short = Row::pixel_critter("s", 7, 1);
    short.genome.pop();
    let rows = [
        Row::wild_plus("p0", 7, 0),
        Row::wild_plus("p1", 7, 1),
        Row::pixel_critter("c3", 7, 3),
        Row::pixel_critter("c1", 7, 1),
        Row::wild_plus("p3", 7, 3),
        short,
        Row::wild_plus("p2", 8, 2),
        Row::pixel_critter("c2", 8, 2),
    ];
    assert_eq!(f.set_creatures(&rows), OK);
    let keys = ["p1", "c1", "p2", "c2"];
    let events = f.until_ready(&keys);
    let skipped: Vec<(Option<String>, u32)> = events
        .into_iter()
        .filter(|e| e.kind == EVENT_SKIPPED)
        .map(|e| (e.key, e.reason))
        .collect();
    let row = |key: &str, reason| (Some(key.to_owned()), reason);
    assert_eq!(
        skipped,
        [
            row("p0", SKIP_UNKNOWN_VERSION),
            row("c3", SKIP_UNKNOWN_VERSION),
            row("p3", SKIP_UNKNOWN_VERSION),
            row("s", SKIP_GENOME_LENGTH),
        ]
    );
    let drawn = f.fake.last_frame().expect("a frame was drawn");
    assert_eq!(drawn.keys(), keys);
}

#[test]
fn sprout_and_knitted_toy_rows_at_versions_1_and_2_are_drawn_beside_every_other_type() {
    let mut f = Fixture::new(Target::Image);
    let mut short = Row::knitted_toy("s", 7, 1);
    short.genome.pop();
    let rows = [
        Row::sprout("sp0", 7, 0),
        Row::sprout("sp1", 7, 1),
        Row::knitted_toy("kt3", 7, 3),
        Row::knitted_toy("kt1", 7, 1),
        Row::sprout("sp3", 7, 3),
        short,
        Row::sprout("sp2", 8, 2),
        Row::knitted_toy("kt2", 8, 2),
        Row::wild_plus("p", 9, 1),
        Row::pixel_critter("c", 9, 2),
        Row::wild("w", 9, 3),
        Row::robot("r", 9),
    ];
    assert_eq!(f.set_creatures(&rows), OK);
    let keys = ["sp1", "kt1", "sp2", "kt2", "p", "c", "w", "r"];
    let events = f.until_ready(&keys);
    let skipped: Vec<(Option<String>, u32)> = events
        .into_iter()
        .filter(|e| e.kind == EVENT_SKIPPED)
        .map(|e| (e.key, e.reason))
        .collect();
    let row = |key: &str, reason| (Some(key.to_owned()), reason);
    assert_eq!(
        skipped,
        [
            row("sp0", SKIP_UNKNOWN_VERSION),
            row("kt3", SKIP_UNKNOWN_VERSION),
            row("sp3", SKIP_UNKNOWN_VERSION),
            row("s", SKIP_GENOME_LENGTH),
        ]
    );
    let drawn = f.fake.last_frame().expect("a frame was drawn");
    assert_eq!(drawn.keys(), keys);
}

#[test]
fn a_malformed_set_creatures_leaves_the_cast_untouched() {
    let mut f = Fixture::new(Target::Image);
    assert_eq!(f.set_creatures(&[Row::robot("a", 1)]), OK);
    f.until_ready(&["a"]);
    let uploads = f.fake.uploads();

    // Each call names a new key "b" first, so a call taken even in part
    // would build "b" and remove "a".
    let b = Row::robot("b", 2);
    let bad = Row::robot("c", 3);
    let calls: Vec<(&str, Vec<AvatarCreatureSpec>)> = vec![
        ("a NULL key", {
            let mut spec = bad.spec();
            spec.key = ptr::null();
            vec![b.spec(), spec]
        }),
        ("a NULL type", {
            let mut spec = bad.spec();
            spec.r#type = ptr::null();
            vec![b.spec(), spec]
        }),
        ("a NULL genome with a length", {
            let mut spec = bad.spec();
            spec.genome = ptr::null();
            vec![b.spec(), spec]
        }),
        ("a key that is not UTF-8", {
            let mut spec = bad.spec();
            spec.key = not_utf8();
            vec![b.spec(), spec]
        }),
        ("a type that is not UTF-8", {
            let mut spec = bad.spec();
            spec.r#type = not_utf8();
            vec![b.spec(), spec]
        }),
    ];
    for (label, specs) in &calls {
        let status = unsafe { avatar_stage_set_creatures(f.stage, specs.as_ptr(), specs.len()) };
        assert_eq!(status, INVALID_ARGUMENT, "{label}");
    }
    // NULL rows with a count are malformed too.
    let status = unsafe { avatar_stage_set_creatures(f.stage, ptr::null(), 2) };
    assert_eq!(status, INVALID_ARGUMENT);

    for _ in 0..3 {
        assert_eq!(f.frame(), OK);
    }
    assert_eq!(f.events(), [], "no row was reported");
    assert_eq!(f.fake.uploads(), uploads, "nothing was built");
    let drawn = f.fake.last_frame().expect("a frame was drawn");
    assert_eq!(drawn.keys(), ["a"]);

    // NULL rows with no count empty the cast.
    assert_eq!(
        unsafe { avatar_stage_set_creatures(f.stage, ptr::null(), 0) },
        OK
    );
    assert_eq!(f.frame(), OK);
    let drawn = f.fake.last_frame().expect("a frame was drawn");
    assert!(drawn.keys().is_empty());
}

#[test]
fn set_state_reads_moods_and_loops_and_drops_unknown_keys() {
    let mut f = Fixture::new(Target::Image);
    let (stage, key) = (f.stage, c("nobody"));
    let call = |key: *const c_char, mood: *const c_char, status_loop: *const c_char| unsafe {
        avatar_stage_set_state(stage, key, mood, status_loop)
    };
    let happy = c("happy");
    let working = c("working");
    let bogus = c("bogus");
    assert_eq!(
        call(key.as_ptr(), bogus.as_ptr(), ptr::null()),
        UNKNOWN_MOOD
    );
    assert_eq!(call(key.as_ptr(), not_utf8(), ptr::null()), UNKNOWN_MOOD);
    assert_eq!(
        call(key.as_ptr(), happy.as_ptr(), bogus.as_ptr()),
        INVALID_ARGUMENT
    );
    // The mood is checked before the loop.
    assert_eq!(
        call(key.as_ptr(), bogus.as_ptr(), bogus.as_ptr()),
        UNKNOWN_MOOD
    );
    assert_eq!(
        call(key.as_ptr(), ptr::null(), ptr::null()),
        INVALID_ARGUMENT
    );
    assert_eq!(
        call(ptr::null(), happy.as_ptr(), ptr::null()),
        INVALID_ARGUMENT
    );
    assert_eq!(
        call(not_utf8(), happy.as_ptr(), ptr::null()),
        INVALID_ARGUMENT
    );
    assert_eq!(f.frame(), OK);
    assert_eq!(f.events(), [], "refused calls reach no frame");

    for mood in [
        "neutral", "working", "happy", "waiting", "blocked", "sad", "sleepy",
    ] {
        assert_eq!(
            call(key.as_ptr(), c(mood).as_ptr(), ptr::null()),
            OK,
            "{mood}"
        );
    }
    for status_loop in ["working", "waiting", "blocked", "sleepy"] {
        let status_loop = c(status_loop);
        assert_eq!(call(key.as_ptr(), happy.as_ptr(), status_loop.as_ptr()), OK);
    }
    assert_eq!(call(key.as_ptr(), working.as_ptr(), working.as_ptr()), OK);
    assert_eq!(f.frame(), OK);
    let events = f.events();
    assert_eq!(events.len(), 7 + 4 + 1);
    for event in events {
        assert_eq!(
            event,
            Ev {
                kind: EVENT_COMMAND_DROPPED,
                key: Some("nobody".into()),
                reason: 0,
                command: COMMAND_SET_STATE,
                dropped: 0,
                rest: 0,
                time: f.t,
            }
        );
    }
}

#[test]
fn play_reads_reactions_and_drops_unknown_keys() {
    let mut f = Fixture::new(Target::Image);
    let (stage, key) = (f.stage, c("nobody"));
    let call = |key: *const c_char, reaction: *const c_char| unsafe {
        avatar_stage_play(stage, key, reaction)
    };
    let poke = c("poke");
    assert_eq!(call(key.as_ptr(), c("bogus").as_ptr()), INVALID_ARGUMENT);
    assert_eq!(call(key.as_ptr(), c("happy").as_ptr()), INVALID_ARGUMENT);
    assert_eq!(call(key.as_ptr(), ptr::null()), INVALID_ARGUMENT);
    assert_eq!(call(ptr::null(), poke.as_ptr()), INVALID_ARGUMENT);
    assert_eq!(call(not_utf8(), poke.as_ptr()), INVALID_ARGUMENT);
    for reaction in ["hello", "ask", "done", "blocked", "poke"] {
        assert_eq!(call(key.as_ptr(), c(reaction).as_ptr()), OK, "{reaction}");
    }
    assert_eq!(f.frame(), OK);
    let events = f.events();
    assert_eq!(events.len(), 5);
    for event in events {
        assert_eq!(event.kind, EVENT_COMMAND_DROPPED);
        assert_eq!(event.key.as_deref(), Some("nobody"));
        assert_eq!(event.command, COMMAND_PLAY);
        assert_eq!((event.reason, event.dropped, event.time), (0, 0, f.t));
    }
}

#[test]
fn settle_reads_rests_and_drops_unknown_keys() {
    let mut f = Fixture::new(Target::Image);
    let (stage, key) = (f.stage, c("nobody"));
    let call = |key: *const c_char, rest: u32, instant: u8| unsafe {
        avatar_stage_settle(stage, key, rest, instant)
    };
    for rest in [0, 3, u32::MAX] {
        assert_eq!(call(key.as_ptr(), rest, 0), INVALID_ARGUMENT, "{rest}");
    }
    for instant in [2, u8::MAX] {
        assert_eq!(call(key.as_ptr(), REST_AWAKE, instant), INVALID_ARGUMENT);
    }
    assert_eq!(call(ptr::null(), REST_AWAKE, 0), INVALID_ARGUMENT);
    assert_eq!(call(not_utf8(), REST_AWAKE, 0), INVALID_ARGUMENT);
    assert_eq!(
        unsafe { avatar_stage_settle(ptr::null_mut(), key.as_ptr(), REST_AWAKE, 0) },
        INVALID_ARGUMENT
    );
    assert_eq!(f.frame(), OK);
    assert_eq!(f.events(), [], "refused calls reach no frame");

    for rest in [REST_AWAKE, REST_ASLEEP] {
        for instant in [0, 1] {
            assert_eq!(call(key.as_ptr(), rest, instant), OK);
        }
    }
    assert_eq!(f.frame(), OK);
    let events = f.events();
    assert_eq!(events.len(), 4);
    for event in events {
        assert_eq!(
            event,
            Ev {
                kind: EVENT_COMMAND_DROPPED,
                key: Some("nobody".into()),
                reason: 0,
                command: COMMAND_SETTLE,
                dropped: 0,
                rest: 0,
                time: f.t,
            }
        );
    }
}

#[test]
fn set_speaking_refuses_a_null_or_unreadable_key_and_drops_unknown_keys_quietly() {
    let mut f = Fixture::new(Target::Image);
    let (stage, key) = (f.stage, c("nobody"));
    let call =
        |key: *const c_char, level: f32| unsafe { avatar_stage_set_speaking(stage, key, level) };
    assert_eq!(call(ptr::null(), 0.5), INVALID_ARGUMENT);
    assert_eq!(call(not_utf8(), 0.5), INVALID_ARGUMENT);
    // Any level is taken, clamped to 0..1 with NaN read as 0, and a key
    // not in the cast drops it without an event.
    for level in [0.0, 0.3, 1.0, 7.0, -2.0, f32::NAN, f32::INFINITY] {
        assert_eq!(call(key.as_ptr(), level), OK, "{level}");
    }
    assert_eq!(f.frame(), OK);
    assert_eq!(f.events(), []);
}

#[test]
fn a_settled_robot_is_reported_with_its_rest() {
    let mut f = Fixture::new(Target::Image);
    assert_eq!(f.set_creatures(&[Row::robot("a", 1)]), OK);
    f.until_ready(&["a"]);
    let a = c("a");
    for (rest, instant) in [(REST_ASLEEP, 1), (REST_AWAKE, 1)] {
        assert_eq!(
            unsafe { avatar_stage_settle(f.stage, a.as_ptr(), rest, instant) },
            OK
        );
        // An instant settle holds still on the frame that applies it.
        assert_eq!(f.frame(), OK);
        assert_eq!(
            f.events(),
            [Ev {
                kind: EVENT_SETTLED,
                key: Some("a".into()),
                reason: 0,
                command: 0,
                dropped: 0,
                rest,
                time: f.t,
            }]
        );
    }
    // A gradual settle reports once its pose is still.
    assert_eq!(
        unsafe { avatar_stage_settle(f.stage, a.as_ptr(), REST_ASLEEP, 0) },
        OK
    );
    let mut settled = Vec::new();
    for _ in 0..240 {
        assert_eq!(f.frame(), OK);
        settled.extend(f.events().into_iter().filter(|e| e.kind == EVENT_SETTLED));
    }
    assert_eq!(settled.len(), 1, "{settled:?}");
    assert_eq!(settled[0].rest, REST_ASLEEP);
}

#[test]
fn set_view_orbit_and_zoom_check_their_arguments_and_frame_the_creature() {
    let mut f = Fixture::new(Target::Image);
    assert_eq!(
        f.set_creatures(&[Row::robot("a", 1), Row::robot("b", 2)]),
        OK
    );
    let a = c("a");
    unsafe {
        assert_eq!(
            avatar_stage_set_view(f.stage, 2, a.as_ptr()),
            INVALID_ARGUMENT
        );
        assert_eq!(
            avatar_stage_set_view(f.stage, VIEW_STAGE, ptr::null()),
            INVALID_ARGUMENT
        );
        assert_eq!(
            avatar_stage_set_view(f.stage, VIEW_STAGE, not_utf8()),
            INVALID_ARGUMENT
        );
        // The plaza takes no key, and ignores one given.
        assert_eq!(avatar_stage_set_view(f.stage, VIEW_PLAZA, not_utf8()), OK);
        assert_eq!(avatar_stage_set_view(f.stage, VIEW_PLAZA, ptr::null()), OK);
    }
    f.until_ready(&["a", "b"]);
    assert_eq!(f.frame(), OK);
    let keys = |anchors: &[Anchor]| {
        let mut keys: Vec<String> = anchors.iter().map(|a| a.key.clone()).collect();
        keys.dedup();
        keys
    };
    assert_eq!(keys(&f.anchors()), ["a", "b"]);

    assert_eq!(
        unsafe { avatar_stage_set_view(f.stage, VIEW_STAGE, a.as_ptr()) },
        OK
    );
    assert_eq!(f.frame(), OK);
    let front = f.anchors();
    assert_eq!(keys(&front), ["a"]);

    for (yaw, pitch) in [
        (f64::NAN, 0.0),
        (0.0, f64::INFINITY),
        (f64::NEG_INFINITY, 0.0),
    ] {
        let status = unsafe { avatar_stage_orbit(f.stage, yaw, pitch) };
        assert_eq!(status, INVALID_ARGUMENT, "{yaw} {pitch}");
    }
    for zoom in [f64::NAN, f64::INFINITY] {
        assert_eq!(
            unsafe { avatar_stage_zoom(f.stage, zoom) },
            INVALID_ARGUMENT
        );
    }
    // Each frame from here is drawn at the same time, so the pose holds
    // still and only the camera can move the anchors.
    assert_eq!(f.render_at(f.t), OK);
    assert_eq!(f.anchors(), front, "refused calls change nothing");

    // Seen from its side and from twice as far, the creature's anchors move.
    assert_eq!(unsafe { avatar_stage_orbit(f.stage, 90.0, 30.0) }, OK);
    assert_eq!(f.render_at(f.t), OK);
    let side = f.anchors();
    assert_ne!(side, front);
    assert_eq!(unsafe { avatar_stage_zoom(f.stage, 2.0) }, OK);
    assert_eq!(f.render_at(f.t), OK);
    assert_ne!(f.anchors(), side);
}

#[test]
fn a_picture_square_fits_the_creature_and_its_margins_arrive() {
    let mut f = Fixture::new(Target::Image);
    assert_eq!(f.set_creatures(&[Row::robot("a", 3)]), OK);
    f.until_ready(&["a"]);
    let a = c("a");
    let margins = |f: &Fixture, key: *const c_char| {
        let mut margins = AvatarPictureMargins::default();
        let mut ready = 0;
        let status =
            unsafe { avatar_stage_picture_margins(f.stage, key, &mut margins, &mut ready) };
        (status, margins, ready)
    };

    // Refused arguments change nothing and fill nothing.
    for square in [
        AvatarPictureSquare {
            x: f64::NAN,
            y: 0.0,
            edge: 10.0,
        },
        AvatarPictureSquare {
            x: 0.0,
            y: 0.0,
            edge: 0.0,
        },
    ] {
        assert_eq!(
            unsafe { avatar_stage_set_picture(f.stage, &square) },
            INVALID_ARGUMENT
        );
    }
    let mut ready = 0;
    let none: *mut AvatarPictureMargins = ptr::null_mut();
    assert_eq!(
        unsafe { avatar_stage_picture_margins(f.stage, a.as_ptr(), none, &mut ready) },
        INVALID_ARGUMENT
    );
    assert_eq!(margins(&f, ptr::null()).0, INVALID_ARGUMENT);
    assert_eq!(margins(&f, not_utf8()).0, INVALID_ARGUMENT);

    // The first read asks for the work and reports none yet; a drawn frame
    // later the margins are there.
    assert_eq!(
        margins(&f, a.as_ptr()),
        (OK, AvatarPictureMargins::default(), 0)
    );
    assert_eq!(f.frame(), OK);
    let (status, known, ready) = margins(&f, a.as_ptr());
    assert_eq!((status, ready), (OK, 1));
    assert!(known.top > 0.0, "{known:?}");
    assert!(known.left >= 0.0 && known.right >= 0.0 && known.bottom >= 0.0);
    assert_eq!(margins(&f, c("nobody").as_ptr()).2, 0);

    // A square fits the creature shown alone: its anchors move with the
    // square, and NULL brings back the camera framed without one.
    assert_eq!(
        unsafe { avatar_stage_set_view(f.stage, VIEW_STAGE, a.as_ptr()) },
        OK
    );
    assert_eq!(f.render_at(f.t), OK);
    let framed = f.anchors();
    let square = AvatarPictureSquare {
        x: 20.0,
        y: 10.0,
        edge: 40.0,
    };
    assert_eq!(unsafe { avatar_stage_set_picture(f.stage, &square) }, OK);
    assert_eq!(f.render_at(f.t), OK);
    let fitted = f.anchors();
    assert_ne!(fitted, framed);
    let moved = AvatarPictureSquare { x: 26.0, ..square };
    assert_eq!(unsafe { avatar_stage_set_picture(f.stage, &moved) }, OK);
    assert_eq!(f.render_at(f.t), OK);
    for (there, here) in f.anchors().iter().zip(&fitted) {
        assert!(
            ((there.x - here.x) - 6.0).abs() < 1e-3,
            "{there:?} {here:?}"
        );
        assert!((there.y - here.y).abs() < 1e-3, "{there:?} {here:?}");
    }
    assert_eq!(
        unsafe { avatar_stage_set_picture(f.stage, ptr::null()) },
        OK
    );
    assert_eq!(f.render_at(f.t), OK);
    assert_eq!(f.anchors(), framed);
}

#[test]
fn turn_in_turns_the_fitted_creature_in_from_straight_on() {
    let mut f = Fixture::new(Target::Image);
    assert_eq!(f.set_creatures(&[Row::robot("a", 3)]), OK);
    f.until_ready(&["a"]);
    let a = c("a");
    assert_eq!(
        unsafe { avatar_stage_set_view(f.stage, VIEW_STAGE, a.as_ptr()) },
        OK
    );
    // At rest, so only the camera moves the anchors.
    assert_eq!(
        unsafe { avatar_stage_settle(f.stage, a.as_ptr(), REST_AWAKE, 1) },
        OK
    );
    assert_eq!(f.frame(), OK);
    // Without a square there is nothing to turn.
    assert_eq!(
        unsafe { avatar_stage_turn_in(f.stage, 0.25) },
        INVALID_ARGUMENT
    );
    let square = AvatarPictureSquare {
        x: 20.0,
        y: 10.0,
        edge: 40.0,
    };
    assert_eq!(unsafe { avatar_stage_set_picture(f.stage, &square) }, OK);
    assert_eq!(f.frame(), OK);
    let fitted = f.anchors();
    for seconds in [f64::NAN, f64::INFINITY, 0.0, -1.0, 5.5] {
        assert_eq!(
            unsafe { avatar_stage_turn_in(f.stage, seconds) },
            INVALID_ARGUMENT,
            "{seconds}"
        );
    }
    assert_eq!(f.frame(), OK);
    assert_eq!(f.anchors(), fitted, "refused calls change nothing");

    // The next frame sees the creature from straight on; a little over a
    // quarter of a second later the turn has ended on the fitted view.
    assert_eq!(unsafe { avatar_stage_turn_in(f.stage, 0.25) }, OK);
    assert_eq!(f.frame(), OK);
    assert_ne!(f.anchors(), fitted);
    for _ in 0..20 {
        assert_eq!(f.frame(), OK);
    }
    assert_eq!(f.anchors(), fitted);
}

#[test]
fn resize_checks_its_scale_and_sizes_the_next_image() {
    let f = Fixture::new(Target::Image);
    for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let status = unsafe { avatar_stage_resize(f.stage, 30, 20, scale) };
        assert_eq!(status, INVALID_ARGUMENT, "{scale}");
    }
    let image = render_image(f.stage, 1.0);
    assert_eq!(image.status, OK);
    assert_eq!((image.width, image.height), (WIDTH, HEIGHT));

    assert_eq!(unsafe { avatar_stage_resize(f.stage, 30, 20, 1.5) }, OK);
    let image = render_image(f.stage, 1.0 + TICK);
    assert_eq!(image.status, OK);
    assert_eq!(
        (image.width, image.height, image.len),
        (30, 20, 30 * 20 * 4)
    );
    assert_eq!(image.pixels.map(|p| p.len()), Some(30 * 20 * 4));
}

#[test]
fn set_max_fps_caps_the_frames_drawn() {
    let mut f = Fixture::new(Target::Image);
    assert_eq!(unsafe { avatar_stage_set_max_fps(f.stage, 30) }, OK);
    assert_eq!(f.render_at(10.0), OK);
    assert_eq!(f.render_at(10.0 + 1.0 / 120.0), NOT_DUE);
    assert_eq!(f.render_at(10.0 + 1.0 / 30.0), OK);
    assert_eq!(unsafe { avatar_stage_set_max_fps(f.stage, 0) }, OK);
    assert_eq!(f.render_at(10.0 + 1.0 / 30.0 + 1.0 / 120.0), OK);
}

#[test]
fn pause_frees_the_gpu_and_resume_draws_again() {
    let mut f = Fixture::new(Target::Surface);
    assert_eq!(f.set_creatures(&[Row::robot("a", 1)]), OK);
    f.until_ready(&["a"]);
    assert!(!f.fake.resident().is_empty());
    assert_eq!(unsafe { avatar_stage_pause(f.stage) }, OK);
    // Freed by the pause call itself: no render call was running.
    assert!(f.fake.resident().is_empty());
    assert_eq!(f.fake.releases(), 1);
    assert_eq!(f.frame(), PAUSED);
    assert_eq!(f.anchors(), []);
    assert_eq!(unsafe { avatar_stage_resume(f.stage) }, OK);
    f.until_ready(&["a"]);
}
