//! Panics stay inside the library: every call on a stage whose every
//! method panics returns the panic status with its outputs cleared, and
//! destroy and the free functions return without unwinding.
//!
//! The library ships in the release profile with unwinding panics (the
//! framework build script sets `panic = "unwind"` with fat LTO); run these
//! tests under that profile too, as the crate's README says.

use std::ffi::c_char;
use std::ptr;

use avatar_3d::motion::{Reaction, Rest, StatusLoop};
use avatar_3d_stage::{
    CreatureSpec, Event, FrameStats, Image, InvalidArgument, LayerSettings, MemoryReport,
    PictureMargins, PictureSquare, RenderStatus, ScreenAnchor, StageView,
};
use avatar_small_robots::Mood;

use super::support::*;
use crate::outputs::*;
use crate::values::{REST_AWAKE, VIEW_PLAZA};
use crate::*;

/// A stage whose every call panics, and whose drop panics too.
struct Panicking;

impl Host for Panicking {
    fn set_creatures(&self, _: &[CreatureSpec]) {
        panic!("set_creatures probe");
    }
    fn set_state(&self, _: &str, _: Mood, _: Option<StatusLoop>) {
        panic!("set_state probe");
    }
    fn play(&self, _: &str, _: Reaction) {
        panic!("play probe");
    }
    fn settle(&self, _: &str, _: Rest) {
        panic!("settle probe");
    }
    fn settle_instantly(&self, _: &str, _: Rest) {
        panic!("settle_instantly probe");
    }
    fn set_speaking(&self, _: &str, _: f32) {
        panic!("set_speaking probe");
    }
    fn set_view(&self, _: StageView) {
        panic!("set_view probe");
    }
    fn orbit(&self, _: f64, _: f64) -> Result<(), InvalidArgument> {
        panic!("orbit probe");
    }
    fn zoom(&self, _: f64) -> Result<(), InvalidArgument> {
        panic!("zoom probe");
    }
    fn set_picture(&self, _: Option<PictureSquare>) -> Result<(), InvalidArgument> {
        panic!("set_picture probe");
    }
    fn turn_in(&self, _: f64) -> Result<(), InvalidArgument> {
        panic!("turn_in probe");
    }
    fn picture_margins(&self, _: &str) -> Option<PictureMargins> {
        panic!("picture_margins probe");
    }
    fn resize(&self, _: u32, _: u32, _: f64) -> Result<(), InvalidArgument> {
        panic!("resize probe");
    }
    fn set_max_fps(&self, _: u32) {
        panic!("set_max_fps probe");
    }
    fn pause(&self) {
        panic!("pause probe");
    }
    fn resume(&self) {
        panic!("resume probe");
    }
    fn tap(&self, _: f64, _: f64) -> Option<String> {
        panic!("tap probe");
    }
    fn anchors(&self) -> Vec<ScreenAnchor> {
        panic!("anchors probe");
    }
    fn events(&self) -> Vec<Event> {
        panic!("events probe");
    }
    fn frame_stats(&self) -> FrameStats {
        panic!("frame_stats probe");
    }
    fn memory_report(&self) -> MemoryReport {
        panic!("memory_report probe");
    }
    fn layer_settings(&self) -> Option<LayerSettings> {
        panic!("layer_settings probe");
    }
    fn render_to_surface(&self, _: f64) -> Result<(), RenderStatus> {
        panic!("render_to_surface probe");
    }
    fn render_to_image(&self, _: f64) -> Result<Image, RenderStatus> {
        panic!("render_to_image probe");
    }
}

impl Drop for Panicking {
    fn drop(&mut self) {
        panic!("destroy probe");
    }
}

#[test]
fn a_panic_in_any_call_returns_the_panic_status_with_outputs_cleared() {
    let stage = Box::into_raw(Box::new(AvatarStageHandle::new(Box::new(Panicking))));
    let key = c("a");
    let mood = c("happy");
    let status_loop = c("working");
    let reaction = c("poke");
    let row = Row::robot("a", 1);
    let spec = row.spec();
    let k: *const c_char = key.as_ptr();
    unsafe {
        assert_eq!(avatar_stage_set_creatures(stage, &spec, 1), PANIC);
        assert_eq!(
            avatar_stage_set_state(stage, k, mood.as_ptr(), status_loop.as_ptr()),
            PANIC
        );
        assert_eq!(avatar_stage_play(stage, k, reaction.as_ptr()), PANIC);
        for instant in [0, 1] {
            assert_eq!(avatar_stage_settle(stage, k, REST_AWAKE, instant), PANIC);
        }
        assert_eq!(avatar_stage_set_speaking(stage, k, 0.5), PANIC);
        assert_eq!(avatar_stage_set_view(stage, VIEW_PLAZA, ptr::null()), PANIC);
        assert_eq!(avatar_stage_orbit(stage, 0.0, 0.0), PANIC);
        assert_eq!(avatar_stage_zoom(stage, 1.0), PANIC);
        let square = AvatarPictureSquare {
            x: 0.0,
            y: 0.0,
            edge: 1.0,
        };
        assert_eq!(avatar_stage_set_picture(stage, &square), PANIC);
        assert_eq!(avatar_stage_turn_in(stage, 0.25), PANIC);
        let mut margins = AvatarPictureMargins {
            top: 1.0,
            ..Default::default()
        };
        let mut ready = 1;
        assert_eq!(
            avatar_stage_picture_margins(stage, k, &mut margins, &mut ready),
            PANIC
        );
        assert_eq!((margins, ready), (AvatarPictureMargins::default(), 0));
        assert_eq!(avatar_stage_resize(stage, 1, 1, 1.0), PANIC);
        assert_eq!(avatar_stage_set_max_fps(stage, 30), PANIC);
        assert_eq!(avatar_stage_pause(stage), PANIC);
        assert_eq!(avatar_stage_resume(stage), PANIC);
        assert_eq!(avatar_stage_render(stage, 1.0), PANIC);

        let mut tapped = ptr::dangling_mut();
        assert_eq!(avatar_stage_tap(stage, 1.0, 1.0, &mut tapped), PANIC);
        assert!(tapped.is_null());

        let mut anchors = ptr::dangling_mut();
        let mut count = usize::MAX;
        assert_eq!(avatar_stage_anchors(stage, &mut anchors, &mut count), PANIC);
        assert!(anchors.is_null());
        assert_eq!(count, 0);

        let mut events = ptr::dangling_mut();
        let mut count = usize::MAX;
        assert_eq!(avatar_stage_events(stage, &mut events, &mut count), PANIC);
        assert!(events.is_null());
        assert_eq!(count, 0);

        let mut stats = AvatarFrameStats {
            cpu_count: 9,
            gpu_valid: 1,
            ..AvatarFrameStats::default()
        };
        assert_eq!(avatar_stage_frame_stats(stage, &mut stats), PANIC);
        assert_eq!(stats, AvatarFrameStats::default());

        let mut report = AvatarMemoryReport {
            layers_bytes: 9,
            cpu_worker_pixels_peak_bytes: 9,
            ..AvatarMemoryReport::default()
        };
        assert_eq!(avatar_stage_memory_report(stage, &mut report), PANIC);
        assert_eq!(report, AvatarMemoryReport::default());

        let mut settings = AvatarLayerSettings {
            device: ptr::dangling_mut(),
            pixel_format: 9,
            opaque: 1,
            ..AvatarLayerSettings::default()
        };
        assert_eq!(avatar_stage_layer_settings(stage, &mut settings), PANIC);
        assert_eq!(settings, AvatarLayerSettings::default());
    }
    let image = render_image(stage, 1.0);
    assert_eq!(image.status, PANIC);
    assert!(image.pixels.is_none());
    assert_eq!((image.len, image.width, image.height), (0, 0, 0));

    // Destroy drops the stage, whose drop panics; the panic stays here.
    unsafe { avatar_stage_destroy(stage) };
}

#[test]
fn the_boundary_turns_a_panic_into_the_panic_status() {
    assert_eq!(boundary("probe", || panic!("boundary probe")), PANIC);
    assert_eq!(boundary("probe", || OK), OK);
    quietly(|| panic!("free probe"));
}
