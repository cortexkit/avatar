//! The header and the Rust side agree: names, enum values, statuses and
//! the functions declared.

use std::collections::BTreeMap;
use std::ffi::CStr;

use avatar_3d::motion::{Rest, REACTIONS, STATUS_LOOPS};
use avatar_3d_stage::{Alpha, Background, RenderError, RenderStatus, ANCHOR_NAMES};
use avatar_small_robots::{Mood, Rgb};

use crate::outputs::*;
use crate::values::{self, *};
use crate::*;

/// `include/AvatarStage.h`.
fn header() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/include/AvatarStage.h"
    ))
    .expect("the header is readable")
}

/// Every `#define NAME VALUE` of the header whose value is a number, with
/// any `u` suffix dropped.
fn header_numbers() -> BTreeMap<String, i64> {
    header()
        .lines()
        .filter_map(|line| {
            let mut words = line.strip_prefix("#define ")?.split_whitespace();
            let name = words.next()?;
            let value = words.next()?.trim_end_matches('u').parse().ok()?;
            Some((name.to_owned(), value))
        })
        .collect()
}

#[test]
fn the_header_defines_the_values_the_rust_side_uses() {
    let expected: BTreeMap<String, i64> = [
        ("AVATAR_STAGE_STATUS_OK", OK),
        ("AVATAR_STAGE_STATUS_UNKNOWN_TYPE", UNKNOWN_TYPE),
        ("AVATAR_STAGE_STATUS_UNKNOWN_VERSION", UNKNOWN_VERSION),
        ("AVATAR_STAGE_STATUS_GENOME_LENGTH", GENOME_LENGTH),
        ("AVATAR_STAGE_STATUS_UNKNOWN_MOOD", UNKNOWN_MOOD),
        ("AVATAR_STAGE_STATUS_INVALID_ARGUMENT", INVALID_ARGUMENT),
        ("AVATAR_STAGE_STATUS_RENDER_ERROR", RENDER_ERROR),
        ("AVATAR_STAGE_STATUS_PANIC", PANIC),
        ("AVATAR_STAGE_STATUS_PAUSED", PAUSED),
        ("AVATAR_STAGE_STATUS_NOT_DUE", NOT_DUE),
        ("AVATAR_STAGE_STATUS_SURFACE_LOST", SURFACE_LOST),
        ("AVATAR_STAGE_STATUS_BUSY", BUSY),
        ("AVATAR_STAGE_STATUS_DEVICE_LOST", DEVICE_LOST),
        ("AVATAR_STAGE_STATUS_WRONG_TARGET", WRONG_TARGET),
        ("AVATAR_STAGE_STATUS_LAYER_SETTINGS", LAYER_SETTINGS),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), i64::from(value)))
    .chain(
        [
            ("AVATAR_VIEW_STAGE", VIEW_STAGE),
            ("AVATAR_VIEW_PLAZA", VIEW_PLAZA),
            ("AVATAR_BACKGROUND_OPAQUE", BACKGROUND_OPAQUE),
            ("AVATAR_BACKGROUND_TRANSPARENT", BACKGROUND_TRANSPARENT),
            ("AVATAR_ALPHA_PREMULTIPLIED", ALPHA_PREMULTIPLIED),
            ("AVATAR_ALPHA_STRAIGHT", ALPHA_STRAIGHT),
            ("AVATAR_REST_AWAKE", REST_AWAKE),
            ("AVATAR_REST_ASLEEP", REST_ASLEEP),
            ("AVATAR_EVENT_READY", EVENT_READY),
            ("AVATAR_EVENT_SKIPPED", EVENT_SKIPPED),
            ("AVATAR_EVENT_COMMAND_DROPPED", EVENT_COMMAND_DROPPED),
            ("AVATAR_EVENT_OVERFLOW", EVENT_OVERFLOW),
            ("AVATAR_EVENT_SETTLED", EVENT_SETTLED),
            ("AVATAR_SKIP_UNKNOWN_TYPE", SKIP_UNKNOWN_TYPE),
            ("AVATAR_SKIP_UNKNOWN_VERSION", SKIP_UNKNOWN_VERSION),
            ("AVATAR_SKIP_GENOME_LENGTH", SKIP_GENOME_LENGTH),
            ("AVATAR_SKIP_DUPLICATE_KEY", SKIP_DUPLICATE_KEY),
            ("AVATAR_COMMAND_SET_STATE", COMMAND_SET_STATE),
            ("AVATAR_COMMAND_PLAY", COMMAND_PLAY),
            ("AVATAR_COMMAND_SETTLE", COMMAND_SETTLE),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), i64::from(value))),
    )
    .collect();
    assert_eq!(header_numbers(), expected);
}

#[test]
fn statuses_one_to_seven_mean_what_they_mean_in_avatar_core() {
    // AvatarCore.h's numbering, which the stage's statuses extend.
    let core = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../avatar-ffi/include/AvatarCore.h"
    ))
    .expect("AvatarCore.h is readable");
    let stage = header_numbers();
    let mut compared = 0;
    for line in core.lines() {
        let Some(rest) = line.strip_prefix("#define AVATAR_STATUS_") else {
            continue;
        };
        let mut words = rest.split_whitespace();
        let (name, value) = (words.next().unwrap(), words.next().unwrap());
        assert_eq!(
            stage[&format!("AVATAR_STAGE_STATUS_{name}")],
            value.parse::<i64>().unwrap(),
            "{name}"
        );
        compared += 1;
    }
    assert_eq!(compared, 8);
}

#[test]
fn the_header_declares_exactly_the_exported_functions() {
    // Each name is paired with the function itself, so a function the
    // header declares but Rust lacks fails to compile here.
    let exported: Vec<(&str, *const ())> = vec![
        (
            "avatar_stage_create_offscreen",
            avatar_stage_create_offscreen as *const (),
        ),
        ("avatar_stage_destroy", avatar_stage_destroy as *const ()),
        (
            "avatar_stage_set_creatures",
            avatar_stage_set_creatures as *const (),
        ),
        (
            "avatar_stage_set_state",
            avatar_stage_set_state as *const (),
        ),
        ("avatar_stage_play", avatar_stage_play as *const ()),
        ("avatar_stage_settle", avatar_stage_settle as *const ()),
        (
            "avatar_stage_set_speaking",
            avatar_stage_set_speaking as *const (),
        ),
        ("avatar_stage_set_view", avatar_stage_set_view as *const ()),
        ("avatar_stage_orbit", avatar_stage_orbit as *const ()),
        ("avatar_stage_zoom", avatar_stage_zoom as *const ()),
        (
            "avatar_stage_set_picture",
            avatar_stage_set_picture as *const (),
        ),
        ("avatar_stage_turn_in", avatar_stage_turn_in as *const ()),
        (
            "avatar_stage_picture_margins",
            avatar_stage_picture_margins as *const (),
        ),
        ("avatar_stage_resize", avatar_stage_resize as *const ()),
        (
            "avatar_stage_set_max_fps",
            avatar_stage_set_max_fps as *const (),
        ),
        ("avatar_stage_pause", avatar_stage_pause as *const ()),
        ("avatar_stage_resume", avatar_stage_resume as *const ()),
        ("avatar_stage_tap", avatar_stage_tap as *const ()),
        (
            "avatar_stage_string_free",
            avatar_stage_string_free as *const (),
        ),
        (
            "avatar_stage_last_error",
            avatar_stage_last_error as *const (),
        ),
        ("avatar_stage_anchors", avatar_stage_anchors as *const ()),
        (
            "avatar_stage_anchors_free",
            avatar_stage_anchors_free as *const (),
        ),
        ("avatar_stage_events", avatar_stage_events as *const ()),
        (
            "avatar_stage_events_free",
            avatar_stage_events_free as *const (),
        ),
        (
            "avatar_stage_frame_stats",
            avatar_stage_frame_stats as *const (),
        ),
        (
            "avatar_stage_memory_report",
            avatar_stage_memory_report as *const (),
        ),
        (
            "avatar_stage_layer_settings",
            avatar_stage_layer_settings as *const (),
        ),
        ("avatar_stage_render", avatar_stage_render as *const ()),
        (
            "avatar_stage_render_image",
            avatar_stage_render_image as *const (),
        ),
        (
            "avatar_stage_image_free",
            avatar_stage_image_free as *const (),
        ),
        #[cfg(target_vendor = "apple")]
        (
            "avatar_stage_create_metal",
            avatar_stage_create_metal as *const (),
        ),
    ];
    let mut exported: Vec<&str> = exported.into_iter().map(|(name, _)| name).collect();
    exported.sort_unstable();

    // A declaration is a line, outside a comment, naming a function and
    // opening its parameters.
    let mut declared: Vec<String> = header()
        .lines()
        .filter(|line| !line.trim_start().starts_with('*') && !line.trim_start().starts_with("/*"))
        .filter_map(|line| {
            let start = line.find("avatar_stage_")?;
            let name: String = line[start..]
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                .collect();
            line[start + name.len()..].starts_with('(').then_some(name)
        })
        .collect();
    declared.sort_unstable();
    if !cfg!(target_vendor = "apple") {
        // Declared for Apple platforms only.
        declared.retain(|name| name != "avatar_stage_create_metal");
    }
    assert_eq!(declared, exported);
}

#[test]
fn every_mood_loop_and_reaction_name_the_header_lists_is_read() {
    let moods = [
        ("neutral", Mood::Neutral),
        ("working", Mood::Working),
        ("happy", Mood::Happy),
        ("waiting", Mood::Waiting),
        ("blocked", Mood::Blocked),
        ("sad", Mood::Sad),
        ("sleepy", Mood::Sleepy),
    ];
    for (name, mood) in moods {
        assert_eq!(values::mood(&support_c(name)), Some(mood), "{name}");
    }
    let loops = ["working", "waiting", "blocked", "sleepy"];
    assert_eq!(STATUS_LOOPS.map(|l| l.name()), loops);
    for l in STATUS_LOOPS {
        assert_eq!(values::status_loop(&support_c(l.name())), Some(l));
    }
    let reactions = ["hello", "ask", "done", "blocked", "poke"];
    assert_eq!(REACTIONS.map(|r| r.name()), reactions);
    for r in REACTIONS {
        assert_eq!(values::reaction(&support_c(r.name())), Some(r));
    }
    // The header lists each name in its comments.
    let header = header();
    for name in moods.map(|(n, _)| n).iter().chain(&loops).chain(&reactions) {
        assert!(header.contains(&format!("\"{name}\"")), "{name}");
    }
    // Names are exact: no other case, no padding, no other vocabulary.
    for name in ["Happy", "happy ", "", "poke!", "loop.working", "angry"] {
        let name = support_c(name);
        assert_eq!(values::mood(&name), None);
        assert_eq!(values::status_loop(&name), None);
        assert_eq!(values::reaction(&name), None);
    }
}

fn support_c(text: &str) -> std::ffi::CString {
    super::support::c(text)
}

#[test]
fn backgrounds_alphas_and_rests_read_only_their_defined_values() {
    assert_eq!(
        values::background(BACKGROUND_OPAQUE, 1, 2, 3),
        Some(Background::Opaque(Rgb { r: 1, g: 2, b: 3 }))
    );
    assert_eq!(
        values::background(BACKGROUND_TRANSPARENT, 1, 2, 3),
        Some(Background::Transparent)
    );
    assert_eq!(values::background(2, 0, 0, 0), None);
    assert_eq!(
        values::alpha(ALPHA_PREMULTIPLIED),
        Some(Alpha::Premultiplied)
    );
    assert_eq!(values::alpha(ALPHA_STRAIGHT), Some(Alpha::Straight));
    assert_eq!(values::alpha(2), None);
    assert_eq!(values::rest(REST_AWAKE), Some(Rest::Awake));
    assert_eq!(values::rest(REST_ASLEEP), Some(Rest::Asleep));
    for other in [0, 3, u32::MAX] {
        assert_eq!(values::rest(other), None);
    }
}

#[test]
fn every_render_status_has_its_own_code() {
    let codes = [
        (RenderStatus::NotDue, NOT_DUE),
        (RenderStatus::Paused, PAUSED),
        (RenderStatus::Busy, BUSY),
        (RenderStatus::InvalidArgument, INVALID_ARGUMENT),
        (RenderStatus::SurfaceLost, SURFACE_LOST),
        (RenderStatus::LayerSettings, LAYER_SETTINGS),
        (RenderStatus::DeviceLost, DEVICE_LOST),
        (RenderStatus::WrongTarget, WRONG_TARGET),
        (
            RenderStatus::Render(RenderError::new("probe")),
            RENDER_ERROR,
        ),
    ];
    for (status, code) in &codes {
        assert_eq!(render_status(status), *code, "{status:?}");
    }
    let mut distinct: Vec<i32> = codes.iter().map(|(_, code)| *code).collect();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct.len(), codes.len());
}

#[test]
fn anchor_names_are_the_stage_names_as_static_c_strings() {
    let names: Vec<&str> = ANCHOR_C_NAMES
        .iter()
        .map(|name: &&CStr| name.to_str().unwrap())
        .collect();
    assert_eq!(names, ANCHOR_NAMES);
}
