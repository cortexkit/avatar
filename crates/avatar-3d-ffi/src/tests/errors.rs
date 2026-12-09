//! Why a call failed, through `avatar_stage_last_error`: the refused
//! argument, the step a create call failed at with wgpu's text, the
//! renderer's text for a failed frame, and a panic's message. Each runs
//! without a GPU: the GPU steps are reported as the stage reports them.

use std::ptr;

use avatar_3d_stage::fake::Step;
use avatar_3d_stage::{Failure, RenderError, StageError, Target};

use super::support::*;
use crate::values::*;
use crate::*;

/// The calling thread's message, read and freed through the C calls.
fn last_error() -> Option<String> {
    let message = avatar_stage_last_error();
    // SAFETY: NULL or a NUL-terminated string the library just returned.
    let text = unsafe { copy_str(message) };
    // SAFETY: returned by avatar_stage_last_error, freed once.
    unsafe { avatar_stage_string_free(message) };
    text
}

/// An offscreen create call with these arguments; its status, the stage
/// freed if one was made.
fn create_offscreen(scale: f64, background: u32, alpha: u32) -> i32 {
    let mut stage = ptr::dangling_mut();
    let status = unsafe {
        avatar_stage_create_offscreen(64, 64, scale, background, 0, 0, 0, alpha, &mut stage)
    };
    if status == OK {
        unsafe { avatar_stage_destroy(stage) };
    }
    status
}

#[test]
fn a_refused_create_names_the_call_and_the_argument() {
    for (scale, background, alpha, expected) in [
        (
            1.0,
            2,
            ALPHA_STRAIGHT,
            "avatar_stage_create_offscreen: invalid argument: background 2 is not an \
             AVATAR_BACKGROUND_ value",
        ),
        (
            1.0,
            BACKGROUND_TRANSPARENT,
            7,
            "avatar_stage_create_offscreen: invalid argument: alpha 7 is not an AVATAR_ALPHA_ \
             value",
        ),
        (
            0.0,
            BACKGROUND_OPAQUE,
            ALPHA_STRAIGHT,
            "avatar_stage_create_offscreen: invalid argument: the scale is not finite and \
             above 0",
        ),
        (
            f64::NAN,
            BACKGROUND_OPAQUE,
            ALPHA_STRAIGHT,
            "avatar_stage_create_offscreen: invalid argument: the scale is not finite and \
             above 0",
        ),
    ] {
        assert_eq!(create_offscreen(scale, background, alpha), INVALID_ARGUMENT);
        assert_eq!(last_error().as_deref(), Some(expected));
    }
    let status =
        unsafe { avatar_stage_create_offscreen(64, 64, 1.0, 0, 0, 0, 0, 0, ptr::null_mut()) };
    assert_eq!(status, INVALID_ARGUMENT);
    assert_eq!(
        last_error().as_deref(),
        Some("avatar_stage_create_offscreen: invalid argument: out_stage is NULL")
    );
}

/// A stage that could not be made names the step that failed, with the
/// reason the renderer gave in wgpu's words: here the words wgpu 30 gives
/// on the iOS simulator, and the stage's own wording for each step.
#[test]
fn a_create_that_fails_on_the_gpu_names_the_step_and_wgpus_text() {
    let simulator = "Limit 'max_inter_stage_shader_variables' value 16 is better than allowed 15";
    for (error, expected) in [
        (
            StageError::NoGraphicsDevice("no GPU adapter: wgpu's reason".to_owned()),
            "avatar_stage_create_metal: no graphics device: no GPU adapter: wgpu's reason"
                .to_owned(),
        ),
        (
            StageError::NoGraphicsDevice(format!("no GPU device: {simulator}")),
            format!("avatar_stage_create_metal: no graphics device: no GPU device: {simulator}"),
        ),
        (
            StageError::Pipeline("Validation Error: robot".to_owned()),
            "avatar_stage_create_metal: the GPU pipelines could not be made: Validation Error: \
             robot"
                .to_owned(),
        ),
        (
            StageError::Surface("not a CAMetalLayer".to_owned()),
            "avatar_stage_create_metal: the surface: not a CAMetalLayer".to_owned(),
        ),
    ] {
        let status = boundary("avatar_stage_create_metal", || {
            create::create_status(&error)
        });
        assert_eq!(status, RENDER_ERROR, "{error}");
        assert_eq!(last_error(), Some(expected));
    }
}

#[test]
fn a_successful_call_clears_the_message_and_freeing_keeps_it() {
    let f = Fixture::new(Target::Image);
    assert_eq!(
        unsafe { avatar_stage_orbit(f.stage, f64::NAN, 0.0) },
        INVALID_ARGUMENT
    );
    assert_eq!(
        last_error().as_deref(),
        Some("avatar_stage_orbit: invalid argument")
    );
    // Reading it, freeing outputs and destroying NULL leave it as it is.
    assert_eq!(
        last_error().as_deref(),
        Some("avatar_stage_orbit: invalid argument")
    );
    unsafe {
        avatar_stage_string_free(ptr::null_mut());
        avatar_stage_events_free(ptr::null_mut(), 0);
        avatar_stage_destroy(ptr::null_mut());
    }
    assert!(last_error().is_some());
    // The next call that returns a status starts afresh.
    assert_eq!(unsafe { avatar_stage_set_max_fps(f.stage, 30) }, OK);
    assert_eq!(last_error(), None);
}

#[test]
fn a_refused_turn_in_says_which_argument() {
    let f = Fixture::new(Target::Image);
    assert_eq!(
        unsafe { avatar_stage_turn_in(f.stage, 0.25) },
        INVALID_ARGUMENT
    );
    assert_eq!(
        last_error().as_deref(),
        Some("avatar_stage_turn_in: invalid argument: no picture square is set")
    );
    let square = AvatarPictureSquare {
        x: 0.0,
        y: 0.0,
        edge: 10.0,
    };
    assert_eq!(unsafe { avatar_stage_set_picture(f.stage, &square) }, OK);
    for (seconds, text) in [(f64::NAN, "NaN"), (0.0, "0"), (6.0, "6")] {
        assert_eq!(
            unsafe { avatar_stage_turn_in(f.stage, seconds) },
            INVALID_ARGUMENT
        );
        assert_eq!(
            last_error(),
            Some(format!(
                "avatar_stage_turn_in: invalid argument: the seconds must be finite, above 0 \
                 and at most 5, not {text}"
            ))
        );
    }
    assert_eq!(unsafe { avatar_stage_turn_in(f.stage, 0.25) }, OK);
    assert_eq!(last_error(), None);
}

#[test]
fn each_thread_reads_its_own_message() {
    assert_eq!(
        unsafe { avatar_stage_pause(ptr::null_mut()) },
        INVALID_ARGUMENT
    );
    assert_eq!(
        std::thread::spawn(last_error).join().expect("the thread"),
        None
    );
    assert_eq!(
        last_error().as_deref(),
        Some("avatar_stage_pause: invalid argument")
    );
}

#[test]
fn a_failed_frame_gives_the_renderers_text_and_a_refusal_its_status() {
    let f = Fixture::new(Target::Image);
    assert_eq!(unsafe { avatar_stage_render(f.stage, 1.0) }, WRONG_TARGET);
    assert_eq!(
        last_error().as_deref(),
        Some("avatar_stage_render: the stage renders to the other target")
    );
    f.fake.fail(
        Step::Submit,
        Failure::Render(RenderError::new("the probe's frame failed")),
    );
    assert_eq!(render_image(f.stage, 2.0).status, RENDER_ERROR);
    assert_eq!(
        last_error().as_deref(),
        Some("avatar_stage_render_image: rendering failed: the probe's frame failed")
    );
    assert_eq!(render_image(f.stage, 3.0).status, OK);
    assert_eq!(last_error(), None);
}

#[test]
fn a_panic_gives_its_message() {
    assert_eq!(
        boundary("avatar_stage_play", || panic!("the probe panicked")),
        PANIC
    );
    assert_eq!(
        last_error().as_deref(),
        Some("avatar_stage_play: panic: the probe panicked")
    );
    let value = 42;
    assert_eq!(
        boundary("avatar_stage_zoom", || panic!("formatted {value}")),
        PANIC
    );
    assert_eq!(
        last_error().as_deref(),
        Some("avatar_stage_zoom: panic: formatted 42")
    );
}

#[cfg(target_vendor = "apple")]
#[test]
fn a_refused_metal_create_names_the_argument() {
    let mut stage = ptr::dangling_mut();
    let status = unsafe {
        avatar_stage_create_metal(
            ptr::null_mut(),
            64,
            64,
            2.0,
            BACKGROUND_OPAQUE,
            0,
            0,
            0,
            &mut stage,
        )
    };
    assert_eq!(status, INVALID_ARGUMENT);
    assert_eq!(
        last_error().as_deref(),
        Some("avatar_stage_create_metal: invalid argument: layer is NULL")
    );
    // A pointer that is not a layer is never touched when the background
    // is refused first.
    let status = unsafe {
        avatar_stage_create_metal(ptr::dangling_mut(), 64, 64, 2.0, 5, 0, 0, 0, &mut stage)
    };
    assert_eq!(status, INVALID_ARGUMENT);
    assert_eq!(
        last_error().as_deref(),
        Some(
            "avatar_stage_create_metal: invalid argument: background 5 is not an \
             AVATAR_BACKGROUND_ value"
        )
    );
}
