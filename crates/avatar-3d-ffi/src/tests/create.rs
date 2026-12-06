//! Making and ending stages through the C API. Making one needs a GPU
//! adapter, so only the refusals run on every machine; the rest are
//! ignored and run where an adapter exists.

use std::ptr;

use super::support::*;
use crate::outputs::*;
use crate::values::*;
use crate::*;

/// Calls `avatar_stage_create_offscreen` with its output set to a value a
/// cleared output never holds, and returns the status and output.
fn create_offscreen(
    width_px: u32,
    height_px: u32,
    scale: f64,
    background: u32,
    alpha: u32,
) -> (i32, *mut AvatarStageHandle) {
    let mut stage = ptr::dangling_mut();
    let status = unsafe {
        avatar_stage_create_offscreen(
            width_px, height_px, scale, background, 10, 20, 30, alpha, &mut stage,
        )
    };
    (status, stage)
}

#[test]
fn create_offscreen_refuses_bad_arguments_before_making_a_device() {
    for (label, scale, background, alpha) in [
        ("background 2", 1.0, 2, ALPHA_STRAIGHT),
        ("alpha 2", 1.0, BACKGROUND_TRANSPARENT, 2),
        ("scale 0", 0.0, BACKGROUND_TRANSPARENT, ALPHA_STRAIGHT),
        ("scale -1", -1.0, BACKGROUND_OPAQUE, ALPHA_PREMULTIPLIED),
        (
            "scale NaN",
            f64::NAN,
            BACKGROUND_OPAQUE,
            ALPHA_PREMULTIPLIED,
        ),
        (
            "scale infinite",
            f64::INFINITY,
            BACKGROUND_OPAQUE,
            ALPHA_STRAIGHT,
        ),
    ] {
        let (status, stage) = create_offscreen(64, 64, scale, background, alpha);
        assert_eq!(status, INVALID_ARGUMENT, "{label}");
        assert!(stage.is_null(), "{label}");
    }
    let status =
        unsafe { avatar_stage_create_offscreen(64, 64, 1.0, 0, 0, 0, 0, 0, ptr::null_mut()) };
    assert_eq!(status, INVALID_ARGUMENT);
    // Destroying NULL does nothing.
    unsafe { avatar_stage_destroy(ptr::null_mut()) };
}

#[test]
#[ignore = "needs a GPU adapter"]
fn an_offscreen_stage_draws_a_robot_through_the_c_api() {
    let (status, stage) = create_offscreen(160, 120, 2.0, BACKGROUND_TRANSPARENT, ALPHA_STRAIGHT);
    if status == RENDER_ERROR {
        println!("skipped: no GPU adapter");
        assert!(stage.is_null());
        return;
    }
    assert_eq!(status, OK);
    assert!(!stage.is_null());
    let row = Row::robot("a", 1);
    let spec = row.spec();
    let key = c("a");
    unsafe {
        assert_eq!(avatar_stage_set_creatures(stage, &spec, 1), OK);
        assert_eq!(avatar_stage_set_view(stage, VIEW_STAGE, key.as_ptr()), OK);
        assert_eq!(avatar_stage_render(stage, 0.0), WRONG_TARGET);
    }

    // The C stage builds on worker threads, so the robot is ready after
    // some wall time; frames go on until it is, for at most 30 s.
    let start = std::time::Instant::now();
    let mut t = 0.0;
    let mut ready_at = None;
    while ready_at.is_none() {
        assert!(
            start.elapsed().as_secs() < 30,
            "the robot is ready within 30 s"
        );
        t += TICK;
        let image = render_image(stage, t);
        assert_eq!(image.status, OK);
        let mut events = ptr::dangling_mut();
        let mut count = usize::MAX;
        assert_eq!(
            unsafe { avatar_stage_events(stage, &mut events, &mut count) },
            OK
        );
        if count > 0 {
            let list = unsafe { std::slice::from_raw_parts(events, count) };
            ready_at = list.iter().find(|e| e.kind == EVENT_READY).map(|e| e.time);
            unsafe { avatar_stage_events_free(events, count) };
        }
    }
    assert_eq!(ready_at, Some(t), "stamped with the frame that showed it");

    // The frame that showed it has the stage's size, and the robot covers
    // some of it over the transparent background.
    t += TICK;
    let image = render_image(stage, t);
    assert_eq!(image.status, OK);
    assert_eq!((image.width, image.height), (160, 120));
    let pixels = image.pixels.expect("pixels");
    assert_eq!(pixels.len(), 160 * 120 * 4);
    let covered = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 0)
        .count();
    assert!(
        covered > 0 && covered < 160 * 120,
        "{covered} pixels covered"
    );

    let mut stats = AvatarFrameStats::default();
    assert_eq!(unsafe { avatar_stage_frame_stats(stage, &mut stats) }, OK);
    assert!(stats.cpu_count > 0 && stats.readback_count > 0, "{stats:?}");
    assert_eq!(
        stats.acquire_count, 0,
        "an image stage waits for no drawable"
    );
    // GPU times come from timestamp queries, where the device has them, a
    // few frames after each frame.
    let timestamps = unsafe { host(stage) }
        .expect("a live stage")
        .frame_stats()
        .gpu_timestamps;
    if timestamps {
        assert!(stats.gpu_valid == 1 && stats.gpu_count > 0, "{stats:?}");
    } else {
        assert_eq!(stats.gpu_valid, 0, "{stats:?}");
    }
    assert!(stats.gpu_memory_bytes > 0, "{stats:?}");

    // The memory report's GPU figures are the stage's own, with the robot's
    // layers and the frame targets held. Only render calls change them,
    // and none runs between the two reads; the CPU figures may change as
    // the build workers finish face sets.
    let mut report = AvatarMemoryReport::default();
    assert_eq!(
        unsafe { avatar_stage_memory_report(stage, &mut report) },
        OK
    );
    let own = AvatarMemoryReport::from(
        &unsafe { host(stage) }
            .expect("a live stage")
            .memory_report(),
    );
    let gpu = |r: &AvatarMemoryReport| {
        [
            r.layers_bytes,
            r.layers_peak_bytes,
            r.resident_layers_bytes,
            r.resident_layers_peak_bytes,
            r.targets_bytes,
            r.targets_peak_bytes,
            r.meshes_bytes,
            r.meshes_peak_bytes,
        ]
    };
    assert_eq!(gpu(&report), gpu(&own));
    assert!(
        report.layers_bytes > 0 && report.targets_bytes > 0,
        "{report:?}"
    );

    let mut anchors = ptr::dangling_mut();
    let mut count = usize::MAX;
    assert_eq!(
        unsafe { avatar_stage_anchors(stage, &mut anchors, &mut count) },
        OK
    );
    assert_eq!(count, 3);
    unsafe { avatar_stage_anchors_free(anchors, count) };

    unsafe { avatar_stage_destroy(stage) };
}

#[cfg(target_vendor = "apple")]
mod metal {
    use std::ffi::{c_char, c_void};
    use std::ptr;

    use crate::tests::support::Row;
    use crate::values::*;
    use crate::*;

    fn create_metal(layer: *mut c_void, background: u32) -> (i32, *mut AvatarStageHandle) {
        let mut stage = ptr::dangling_mut();
        let status = unsafe {
            avatar_stage_create_metal(layer, 64, 64, 2.0, background, 1, 2, 3, &mut stage)
        };
        (status, stage)
    }

    #[test]
    fn create_metal_refuses_bad_arguments_before_touching_the_layer() {
        let (status, stage) = create_metal(ptr::null_mut(), BACKGROUND_OPAQUE);
        assert_eq!(status, INVALID_ARGUMENT);
        assert!(stage.is_null());
        // A pointer that is not a layer is never touched when the call is
        // refused first.
        let (status, stage) = create_metal(ptr::dangling_mut(), 2);
        assert_eq!(status, INVALID_ARGUMENT);
        assert!(stage.is_null());
        let status = unsafe {
            avatar_stage_create_metal(
                ptr::dangling_mut(),
                64,
                64,
                1.0,
                BACKGROUND_OPAQUE,
                0,
                0,
                0,
                ptr::null_mut(),
            )
        };
        assert_eq!(status, INVALID_ARGUMENT);
    }

    #[link(name = "QuartzCore", kind = "framework")]
    extern "C" {}

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    /// Sends a message that takes no arguments and returns an object or an
    /// integer.
    unsafe fn send(receiver: *mut c_void, selector: &std::ffi::CStr) -> usize {
        let send: unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { send(receiver, sel_registerName(selector.as_ptr())) }
    }

    /// A `CGSize`, as `setDrawableSize:` takes it.
    #[repr(C)]
    struct CGSize {
        width: f64,
        height: f64,
    }

    /// Sets `layer` up from `stage`'s layer settings, as a host does on its
    /// main thread, with a drawable of 64 x 64 pixels; returns the settings.
    unsafe fn apply_layer_settings(
        layer: *mut c_void,
        stage: *mut AvatarStageHandle,
    ) -> AvatarLayerSettings {
        let mut s = AvatarLayerSettings::default();
        assert_eq!(unsafe { avatar_stage_layer_settings(stage, &mut s) }, OK);
        type SetPointer = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
        type SetInteger = unsafe extern "C" fn(*mut c_void, *mut c_void, usize);
        type SetFlag = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
        type SetSize = unsafe extern "C" fn(*mut c_void, *mut c_void, CGSize);
        let send = objc_msgSend as unsafe extern "C" fn();
        // SAFETY: each setter is sent with the argument type it takes.
        unsafe {
            let set_pointer: SetPointer = std::mem::transmute(send);
            let set_integer: SetInteger = std::mem::transmute(send);
            let set_flag: SetFlag = std::mem::transmute(send);
            let set_size: SetSize = std::mem::transmute(send);
            let sel = |name: &std::ffi::CStr| sel_registerName(name.as_ptr());
            set_pointer(layer, sel(c"setDevice:"), s.device);
            set_integer(layer, sel(c"setPixelFormat:"), s.pixel_format as usize);
            set_flag(layer, sel(c"setOpaque:"), s.opaque != 0);
            set_flag(layer, sel(c"setFramebufferOnly:"), s.framebuffer_only != 0);
            set_integer(
                layer,
                sel(c"setMaximumDrawableCount:"),
                s.maximum_drawable_count as usize,
            );
            set_flag(
                layer,
                sel(c"setAllowsNextDrawableTimeout:"),
                s.allows_next_drawable_timeout != 0,
            );
            set_pointer(layer, sel(c"setColorspace:"), s.colorspace);
            set_size(
                layer,
                sel(c"setDrawableSize:"),
                CGSize {
                    width: 64.0,
                    height: 64.0,
                },
            );
        }
        s
    }

    /// A layer stage reports the settings its host sets on the layer:
    /// its own device, `MTLPixelFormatBGRA8Unorm_sRGB`, opaque only over an
    /// opaque background, framebuffer-only, three drawables, no drawable
    /// timeout and a nil colour space.
    #[test]
    #[ignore = "needs a GPU adapter"]
    fn a_metal_stage_reports_its_layer_settings() {
        for (background, opaque) in [(BACKGROUND_TRANSPARENT, 0), (BACKGROUND_OPAQUE, 1)] {
            unsafe {
                let class = objc_getClass(c"CAMetalLayer".as_ptr());
                let layer = send(class, c"new") as *mut c_void;
                let (status, stage) = create_metal(layer, background);
                if status == RENDER_ERROR {
                    println!("skipped: no GPU device can draw on the layer here");
                    send(layer, c"release");
                    return;
                }
                assert_eq!(status, OK);
                // Nothing is set on the layer by the stage.
                assert_eq!(send(layer, c"device"), 0, "the layer has no device yet");
                let settings = apply_layer_settings(layer, stage);
                assert!(!settings.device.is_null());
                assert_eq!(
                    (
                        settings.pixel_format,
                        settings.opaque,
                        settings.framebuffer_only,
                        settings.maximum_drawable_count,
                        settings.allows_next_drawable_timeout,
                        settings.colorspace,
                    ),
                    (81, opaque, 1, 3, 0, ptr::null_mut())
                );
                assert_eq!(send(layer, c"device"), settings.device as usize);
                avatar_stage_destroy(stage);
                send(layer, c"release");
            }
        }
    }

    #[test]
    #[ignore = "needs a GPU adapter"]
    fn a_metal_stage_retains_its_layer_until_destroy() {
        unsafe {
            let class = objc_getClass(c"CAMetalLayer".as_ptr());
            assert!(!class.is_null());
            let layer = send(class, c"new") as *mut c_void;
            let held = send(layer, c"retainCount");
            let (status, stage) = create_metal(layer, BACKGROUND_TRANSPARENT);
            if status == RENDER_ERROR {
                println!("skipped: no GPU device can draw on the layer here");
                assert!(stage.is_null());
                assert_eq!(send(layer, c"retainCount"), held, "released again");
                send(layer, c"release");
                return;
            }
            assert_eq!(status, OK);
            assert!(send(layer, c"retainCount") > held, "retained by the stage");
            let status = avatar_stage_render(stage, 1.0);
            assert!(
                [OK, SURFACE_LOST].contains(&status),
                "a layer outside a window draws or has no drawable: {status}"
            );
            let mut pixels = ptr::dangling_mut();
            let (mut len, mut width, mut height) = (usize::MAX, u32::MAX, u32::MAX);
            let status = avatar_stage_render_image(
                stage,
                2.0,
                &mut pixels,
                &mut len,
                &mut width,
                &mut height,
            );
            assert_eq!(status, WRONG_TARGET);
            assert!(pixels.is_null());
            avatar_stage_destroy(stage);
            assert_eq!(send(layer, c"retainCount"), held, "released by destroy");
            send(layer, c"release");
        }
    }

    /// Frames presented on a layer report their GPU times, a few frames
    /// later, when the device has timestamp queries, and none when it has
    /// not, as on the iOS simulator.
    #[test]
    #[ignore = "needs a GPU adapter"]
    fn a_metal_stage_reports_gpu_times_when_the_device_has_timestamps() {
        unsafe {
            let class = objc_getClass(c"CAMetalLayer".as_ptr());
            let layer = send(class, c"new") as *mut c_void;
            let (status, stage) = create_metal(layer, BACKGROUND_TRANSPARENT);
            if status == RENDER_ERROR {
                println!("skipped: no GPU device can draw on the layer here");
                send(layer, c"release");
                return;
            }
            assert_eq!(status, OK);
            let row = Row::robot("a", 1);
            let spec = row.spec();
            assert_eq!(avatar_stage_set_creatures(stage, &spec, 1), OK);
            // As the host sets the layer up on its main thread.
            apply_layer_settings(layer, stage);
            // A layer outside a window may give no drawable at times; frames
            // go on until 60 are presented, a few milliseconds apart.
            let mut presented = 0;
            for frame in 0..600 {
                let status = avatar_stage_render(stage, 1.0 + f64::from(frame) / 60.0);
                assert!([OK, SURFACE_LOST].contains(&status), "{status}");
                presented += usize::from(status == OK);
                if presented == 60 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
            let mut stats = AvatarFrameStats::default();
            assert_eq!(avatar_stage_frame_stats(stage, &mut stats), OK);
            let timestamps = host(stage)
                .expect("a live stage")
                .frame_stats()
                .gpu_timestamps;
            println!("{presented} frames presented; timestamp queries: {timestamps}; {stats:?}");
            if presented == 0 {
                println!("skipped: the layer gave no drawable here");
            } else if timestamps {
                assert_eq!(stats.gpu_valid, 1, "{stats:?}");
                assert!(
                    stats.gpu_count >= 30 && stats.gpu_max_us > 0,
                    "most presented frames are timed: {stats:?}"
                );
            } else {
                assert_eq!((stats.gpu_valid, stats.gpu_count), (0, 0), "{stats:?}");
            }
            avatar_stage_destroy(stage);
            send(layer, c"release");
        }
    }
}
