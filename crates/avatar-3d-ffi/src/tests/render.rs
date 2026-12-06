//! Render calls through the C API: every outcome a render call has, each
//! with its own status, and outputs cleared whenever it fails.

use std::time::Duration;

use avatar_3d_stage::fake::Step;
use avatar_3d_stage::{Failure, RenderError, Target};

use super::support::*;
use crate::*;

/// Checks that a failed image call left every output cleared.
fn assert_cleared(image: &ImageCall) {
    assert!(image.pixels.is_none(), "{image:?}");
    assert_eq!(
        (image.len, image.width, image.height),
        (0, 0, 0),
        "{image:?}"
    );
}

#[test]
fn an_image_call_returns_the_frame_at_its_size() {
    let f = Fixture::new(Target::Image);
    let image = render_image(f.stage, 1.0);
    assert_eq!(image.status, OK);
    assert_eq!((image.width, image.height), (WIDTH, HEIGHT));
    let len = WIDTH as usize * HEIGHT as usize * 4;
    assert_eq!(image.len, len);
    assert_eq!(image.pixels.map(|p| p.len()), Some(len));
}

#[test]
fn an_image_call_refuses_a_missing_output_and_clears_the_others() {
    let f = Fixture::new(Target::Image);
    for missing in 0..4 {
        let mut pixels = std::ptr::dangling_mut();
        let mut len = usize::MAX;
        let mut width = u32::MAX;
        let mut height = u32::MAX;
        let status = unsafe {
            avatar_stage_render_image(
                f.stage,
                1.0,
                if missing == 0 {
                    std::ptr::null_mut()
                } else {
                    &mut pixels
                },
                if missing == 1 {
                    std::ptr::null_mut()
                } else {
                    &mut len
                },
                if missing == 2 {
                    std::ptr::null_mut()
                } else {
                    &mut width
                },
                if missing == 3 {
                    std::ptr::null_mut()
                } else {
                    &mut height
                },
            )
        };
        assert_eq!(status, INVALID_ARGUMENT, "output {missing} missing");
        if missing != 0 {
            assert!(pixels.is_null());
        }
        if missing != 1 {
            assert_eq!(len, 0);
        }
        if missing != 2 {
            assert_eq!(width, 0);
        }
        if missing != 3 {
            assert_eq!(height, 0);
        }
    }
    assert_eq!(f.fake.frame_count(), 0, "a refused call draws nothing");
}

#[test]
fn each_refusal_and_failure_has_its_status_and_clears_the_image() {
    let f = Fixture::new(Target::Image);
    let mut t = 10.0;
    let mut next = || {
        t += TICK;
        t
    };

    // A target time that is not finite.
    for bad in [f64::NAN, f64::INFINITY] {
        let image = render_image(f.stage, bad);
        assert_eq!(image.status, INVALID_ARGUMENT);
        assert_cleared(&image);
    }
    // A surface call on an offscreen stage.
    assert_eq!(
        unsafe { avatar_stage_render(f.stage, next()) },
        WRONG_TARGET
    );

    // The surface or device failing as the frame begins, a layer whose
    // drawable does not match its settings, and the renderer failing as it
    // draws.
    for (step, failure, status) in [
        (Step::Begin, Failure::SurfaceLost, SURFACE_LOST),
        (Step::Begin, Failure::LayerSettings, LAYER_SETTINGS),
        (Step::Begin, Failure::DeviceLost, DEVICE_LOST),
        (
            Step::Submit,
            Failure::Render(RenderError::new("probe")),
            RENDER_ERROR,
        ),
        (Step::Finish, Failure::DeviceLost, DEVICE_LOST),
    ] {
        f.fake.fail(step, failure.clone());
        let image = render_image(f.stage, next());
        assert_eq!(image.status, status, "{step:?} {failure:?}");
        assert_cleared(&image);
    }
    // The stage draws again after each.
    assert_eq!(render_image(f.stage, next()).status, OK);

    // A frame with no area.
    assert_eq!(unsafe { avatar_stage_resize(f.stage, 0, 0, 1.0) }, OK);
    let image = render_image(f.stage, next());
    assert_eq!(image.status, NOT_DUE);
    assert_cleared(&image);
    assert_eq!(
        unsafe { avatar_stage_resize(f.stage, WIDTH, HEIGHT, SCALE) },
        OK
    );

    // A paused stage.
    assert_eq!(unsafe { avatar_stage_pause(f.stage) }, OK);
    let image = render_image(f.stage, next());
    assert_eq!(image.status, PAUSED);
    assert_cleared(&image);
    assert_eq!(unsafe { avatar_stage_resume(f.stage) }, OK);
    assert_eq!(render_image(f.stage, next()).status, OK);
}

#[test]
fn a_layer_stage_refuses_an_image_call() {
    let mut f = Fixture::new(Target::Surface);
    assert_eq!(f.frame(), OK);
    let image = render_image(f.stage, f.t + TICK);
    assert_eq!(image.status, WRONG_TARGET);
    assert_cleared(&image);
    // The surface failures map as the image ones do.
    f.fake.fail(Step::Begin, Failure::SurfaceLost);
    assert_eq!(f.frame(), SURFACE_LOST);
    f.fake.fail(Step::Finish, Failure::DeviceLost);
    assert_eq!(f.frame(), DEVICE_LOST);
    assert_eq!(f.frame(), OK);
}

#[test]
fn a_render_call_made_while_another_runs_is_busy() {
    let f = Fixture::new(Target::Image);
    f.fake.hold_finish();
    std::thread::scope(|scope| {
        let stage = Handle(f.stage);
        let held = scope.spawn(move || render_image(stage.get(), 1.0).status);
        assert!(
            f.fake.wait_held(Duration::from_secs(30)),
            "the first call reached its read-back"
        );
        let image = render_image(f.stage, 1.0 + TICK);
        assert_eq!(image.status, BUSY);
        assert_cleared(&image);
        assert_eq!(unsafe { avatar_stage_render(f.stage, 1.0 + TICK) }, BUSY);
        // Commands and reads still return at once.
        assert_eq!(unsafe { avatar_stage_set_max_fps(f.stage, 0) }, OK);
        assert_eq!(f.anchors(), []);
        f.fake.release_finish();
        assert_eq!(held.join().unwrap(), OK);
    });
}

/// A handle moved to another thread, as a C host shares one.
#[derive(Clone, Copy)]
struct Handle(*mut AvatarStageHandle);

// SAFETY: the stage behind a handle is `Send + Sync`, as the header
// promises a host.
unsafe impl Send for Handle {}

impl Handle {
    fn get(self) -> *mut AvatarStageHandle {
        self.0
    }
}
