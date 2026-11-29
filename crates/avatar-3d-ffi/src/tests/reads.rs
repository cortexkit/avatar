//! Reads through the C API: anchors, tap, events and frame statistics,
//! and the functions that free what they return.

use std::ptr;

use avatar_3d_stage::fake::FAKE_GPU_SECONDS;
use avatar_3d_stage::{FrameStats, Series, Target, Times, EVENT_CAPACITY};

use super::support::*;
use crate::outputs::*;
use crate::values::VIEW_STAGE;
use crate::*;

#[test]
fn anchors_and_tap_find_the_drawn_creature_in_view_points() {
    let mut f = Fixture::new(Target::Image);
    // Before the first frame: no anchors, and a tap hits nothing.
    assert_eq!(f.anchors(), []);
    let mut key = ptr::dangling_mut();
    assert_eq!(
        unsafe { avatar_stage_tap(f.stage, 50.0, 40.0, &mut key) },
        OK
    );
    assert!(key.is_null());

    assert_eq!(f.set_creatures(&[Row::robot("a", 1)]), OK);
    let a = c("a");
    assert_eq!(
        unsafe { avatar_stage_set_view(f.stage, VIEW_STAGE, a.as_ptr()) },
        OK
    );
    f.until_ready(&["a"]);
    let anchors = f.anchors();
    let names: Vec<&str> = anchors.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["headTop", "face", "ground"]);
    let (width, height) = (f64::from(WIDTH) / SCALE, f64::from(HEIGHT) / SCALE);
    for anchor in &anchors {
        assert_eq!(anchor.key, "a");
        assert_eq!(anchor.visible, 1, "{anchor:?}");
        let (x, y) = (f64::from(anchor.x), f64::from(anchor.y));
        assert!(
            (0.0..=width).contains(&x) && (0.0..=height).contains(&y),
            "{anchor:?}"
        );
    }
    // The head is above the ground: y grows down.
    assert!(anchors[0].y < anchors[2].y);

    // A tap on the face hits the creature and returns its key.
    let face = &anchors[1];
    let mut key = ptr::dangling_mut();
    let status =
        unsafe { avatar_stage_tap(f.stage, f64::from(face.x), f64::from(face.y), &mut key) };
    assert_eq!(status, OK);
    assert_eq!(unsafe { copy_str(key) }.as_deref(), Some("a"));
    unsafe { avatar_stage_string_free(key) };

    // A corner is a miss.
    let mut key = ptr::dangling_mut();
    assert_eq!(unsafe { avatar_stage_tap(f.stage, 0.5, 0.5, &mut key) }, OK);
    assert!(key.is_null());

    // A coordinate that is not finite, or no output, is refused.
    for (x, y) in [(f64::NAN, 1.0), (1.0, f64::INFINITY)] {
        let mut key = ptr::dangling_mut();
        let status = unsafe { avatar_stage_tap(f.stage, x, y, &mut key) };
        assert_eq!(status, INVALID_ARGUMENT);
        assert!(key.is_null());
    }
    let status = unsafe { avatar_stage_tap(f.stage, 1.0, 1.0, ptr::null_mut()) };
    assert_eq!(status, INVALID_ARGUMENT);
}

#[test]
fn array_reads_refuse_a_missing_output_and_clear_the_other() {
    let f = Fixture::new(Target::Image);
    unsafe {
        let mut anchors = ptr::dangling_mut();
        assert_eq!(
            avatar_stage_anchors(f.stage, &mut anchors, ptr::null_mut()),
            INVALID_ARGUMENT
        );
        assert!(anchors.is_null());
        let mut count = usize::MAX;
        assert_eq!(
            avatar_stage_anchors(f.stage, ptr::null_mut(), &mut count),
            INVALID_ARGUMENT
        );
        assert_eq!(count, 0);

        let mut events = ptr::dangling_mut();
        assert_eq!(
            avatar_stage_events(f.stage, &mut events, ptr::null_mut()),
            INVALID_ARGUMENT
        );
        assert!(events.is_null());
        let mut count = usize::MAX;
        assert_eq!(
            avatar_stage_events(f.stage, ptr::null_mut(), &mut count),
            INVALID_ARGUMENT
        );
        assert_eq!(count, 0);

        assert_eq!(
            avatar_stage_frame_stats(f.stage, ptr::null_mut()),
            INVALID_ARGUMENT
        );

        // Every free function takes NULL.
        avatar_stage_string_free(ptr::null_mut());
        avatar_stage_anchors_free(ptr::null_mut(), 3);
        avatar_stage_events_free(ptr::null_mut(), 3);
        avatar_stage_image_free(ptr::null_mut(), 12);
    }
}

#[test]
fn a_full_event_queue_reports_an_overflow_first() {
    let mut f = Fixture::new(Target::Image);
    let mood = c("happy");
    let extra = 44;
    for i in 0..EVENT_CAPACITY + extra {
        let key = c(&format!("k{i}"));
        let status =
            unsafe { avatar_stage_set_state(f.stage, key.as_ptr(), mood.as_ptr(), ptr::null()) };
        assert_eq!(status, OK);
    }
    assert_eq!(f.frame(), OK);
    let events = f.events();
    assert_eq!(events.len(), 1 + EVENT_CAPACITY);
    assert_eq!(
        events[0],
        Ev {
            kind: EVENT_OVERFLOW,
            key: None,
            reason: 0,
            command: 0,
            dropped: extra as u32,
            time: 0.0,
        }
    );
    // The oldest were dropped.
    assert_eq!(events[1].key.as_deref(), Some(format!("k{extra}").as_str()));
    assert!(events[1..].iter().all(|e| e.kind == EVENT_COMMAND_DROPPED));
    assert_eq!(f.events(), [], "each event is delivered once");
}

#[test]
fn stats_without_a_gpu_sample_report_gpu_invalid_and_zero_gpu_times() {
    let mut f = Fixture::new(Target::Image);
    assert_eq!(f.stats(), AvatarFrameStats::default(), "nothing drawn yet");

    // GPU times arrive one frame late, so the first frame has none.
    assert_eq!(f.frame(), OK);
    let stats = f.stats();
    assert_eq!(stats.cpu_count, 1);
    assert_eq!(
        stats.readback_count, 1,
        "an image stage reads every frame back"
    );
    assert_eq!(stats.gpu_valid, 0);
    assert_eq!(
        (
            stats.gpu_count,
            stats.gpu_p50_us,
            stats.gpu_p99_us,
            stats.gpu_max_us
        ),
        (0, 0, 0, 0)
    );
    assert!(stats.gpu_memory_bytes > 0, "the frame targets are counted");
    assert_eq!(stats.gpu_memory_bytes, f.fake.memory_bytes());

    // Then the fake's GPU time, 1 ms, in microseconds.
    assert_eq!(f.frame(), OK);
    let stats = f.stats();
    assert_eq!(stats.cpu_count, 2);
    assert_eq!(stats.gpu_valid, 1);
    assert_eq!(stats.gpu_count, 1);
    let micros = (FAKE_GPU_SECONDS * 1e6) as u64;
    assert_eq!(
        (stats.gpu_p50_us, stats.gpu_p99_us, stats.gpu_max_us),
        (micros, micros, micros)
    );

    // A host gap of 0.1 s at 60 Hz skips five frames.
    assert_eq!(f.render_at(f.t + 0.1), OK);
    assert_eq!(f.stats().frames_dropped, 5);
}

#[test]
fn stats_without_timestamp_queries_never_report_gpu_times() {
    let mut f = Fixture::with(Target::Surface, false);
    for _ in 0..5 {
        assert_eq!(f.frame(), OK);
    }
    let stats = f.stats();
    assert_eq!(stats.cpu_count, 5);
    assert_eq!(
        stats.readback_count, 0,
        "a presented frame is not read back"
    );
    assert_eq!(stats.gpu_valid, 0);
    assert_eq!(
        (
            stats.gpu_count,
            stats.gpu_p50_us,
            stats.gpu_p99_us,
            stats.gpu_max_us
        ),
        (0, 0, 0, 0)
    );
}

#[test]
fn stats_round_to_the_nearest_microsecond_and_copy_every_counter() {
    let times = |p50, p99, max| Times { p50, p99, max };
    let mut stats = FrameStats::default();
    stats.cpu = Series {
        count: 3,
        times: Some(times(0.000_001_4, 0.000_001_6, 2.5)),
    };
    stats.gpu = Series {
        count: 2,
        times: Some(times(0.001_000_4, 0.001_000_6, 0.001_000_9)),
    };
    stats.gpu_timestamps = true;
    stats.readback = Series {
        count: 1,
        times: Some(times(0.25, 0.25, 0.25)),
    };
    stats.frames_dropped = 7;
    stats.held_face_commands = 8;
    stats.late_face_switches = 9;
    stats.gpu_memory_bytes = 1 << 40;
    assert_eq!(
        AvatarFrameStats::from(&stats),
        AvatarFrameStats {
            cpu_count: 3,
            cpu_p50_us: 1,
            cpu_p99_us: 2,
            cpu_max_us: 2_500_000,
            gpu_valid: 1,
            gpu_count: 2,
            gpu_p50_us: 1000,
            gpu_p99_us: 1001,
            gpu_max_us: 1001,
            readback_count: 1,
            readback_p50_us: 250_000,
            readback_p99_us: 250_000,
            readback_max_us: 250_000,
            frames_dropped: 7,
            held_face_commands: 8,
            late_face_switches: 9,
            gpu_memory_bytes: 1 << 40,
        }
    );

    // Without timestamp queries no GPU time is reported, whatever the
    // series holds.
    stats.gpu_timestamps = false;
    let copied = AvatarFrameStats::from(&stats);
    assert_eq!(
        (
            copied.gpu_valid,
            copied.gpu_count,
            copied.gpu_p50_us,
            copied.gpu_p99_us,
            copied.gpu_max_us
        ),
        (0, 0, 0, 0, 0)
    );
    // With them but no samples, likewise.
    stats.gpu_timestamps = true;
    stats.gpu = Series::default();
    let copied = AvatarFrameStats::from(&stats);
    assert_eq!(
        (copied.gpu_valid, copied.gpu_count, copied.gpu_max_us),
        (0, 0, 0)
    );
}
