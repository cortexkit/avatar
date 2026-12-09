//! The stage's commands, reads and render calls.

use std::ffi::{c_char, CStr};
use std::ptr;

use avatar_3d_stage::{CreatureSpec, PictureSquare, StageView, MAX_TURN_IN};

use crate::outputs::{
    anchor_array, event_array, pixel_array, AvatarAnchor, AvatarCreatureSpec, AvatarEvent,
    AvatarFrameStats, AvatarLayerSettings, AvatarMemoryReport, AvatarPictureMargins,
    AvatarPictureSquare,
};
use crate::values::{self, utf8, VIEW_PLAZA, VIEW_STAGE};
use crate::{
    boundary, errors, host, render_status, AvatarStageHandle, INVALID_ARGUMENT, OK, UNKNOWN_MOOD,
    WRONG_TARGET,
};

/// Copies one row of `avatar_stage_set_creatures`; `None` when it is
/// malformed: a NULL key or type, a NULL genome with a nonzero length, or
/// a key or type that is not UTF-8.
///
/// # Safety
/// Each non-NULL pointer of `row` must be readable as the header says.
unsafe fn creature(row: &AvatarCreatureSpec) -> Option<CreatureSpec> {
    // SAFETY: NULL or NUL-terminated strings, by the caller's contract.
    let key = unsafe { utf8(row.key) }?;
    // SAFETY: as for the key.
    let avatar_type = unsafe { utf8(row.r#type) }?;
    let genome = if row.genome_len == 0 {
        Vec::new()
    } else if row.genome.is_null() {
        return None;
    } else {
        // SAFETY: `genome_len` readable bytes, by the caller's contract.
        unsafe { std::slice::from_raw_parts(row.genome, row.genome_len) }.to_vec()
    };
    Some(CreatureSpec {
        key: key.to_owned(),
        genome,
        avatar_type: avatar_type.to_owned(),
        avatar_version: row.version,
    })
}

/// Replaces the cast; see `avatar_stage_set_creatures` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle. `specs` must be NULL or address
/// `count` rows whose non-NULL pointers are readable as the header says.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_set_creatures(
    stage: *mut AvatarStageHandle,
    specs: *const AvatarCreatureSpec,
    count: usize,
) -> i32 {
    boundary("avatar_stage_set_creatures", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        let rows = if count == 0 {
            &[][..]
        } else if specs.is_null() {
            return INVALID_ARGUMENT;
        } else {
            // SAFETY: `count` rows, by the contract.
            unsafe { std::slice::from_raw_parts(specs, count) }
        };
        // Every row is read before the stage hears of any, so a malformed
        // call leaves the cast as it was.
        let mut cast = Vec::with_capacity(rows.len());
        for row in rows {
            // SAFETY: the row's pointers are readable, by the contract.
            let Some(spec) = (unsafe { creature(row) }) else {
                return INVALID_ARGUMENT;
            };
            cast.push(spec);
        }
        stage.set_creatures(&cast);
        OK
    })
}

/// Sets a creature's mood and status loop; see `avatar_stage_set_state` in
/// the header.
///
/// # Safety
/// `stage` must be NULL or a live handle; each string NULL or
/// NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_set_state(
    stage: *mut AvatarStageHandle,
    key: *const c_char,
    mood: *const c_char,
    status_loop: *const c_char,
) -> i32 {
    boundary("avatar_stage_set_state", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        // SAFETY: NULL or NUL-terminated, by the contract.
        let Some(key) = (unsafe { utf8(key) }) else {
            return INVALID_ARGUMENT;
        };
        if mood.is_null() {
            return INVALID_ARGUMENT;
        }
        // SAFETY: non-NULL, so NUL-terminated by the contract.
        let Some(mood) = values::mood(unsafe { CStr::from_ptr(mood) }) else {
            return UNKNOWN_MOOD;
        };
        let status_loop = if status_loop.is_null() {
            None
        } else {
            // SAFETY: non-NULL, so NUL-terminated by the contract.
            match values::status_loop(unsafe { CStr::from_ptr(status_loop) }) {
                Some(status_loop) => Some(status_loop),
                None => return INVALID_ARGUMENT,
            }
        };
        stage.set_state(key, mood, status_loop);
        OK
    })
}

/// Plays a reaction; see `avatar_stage_play` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle; each string NULL or
/// NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_play(
    stage: *mut AvatarStageHandle,
    key: *const c_char,
    reaction: *const c_char,
) -> i32 {
    boundary("avatar_stage_play", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        // SAFETY: NULL or NUL-terminated, by the contract.
        let Some(key) = (unsafe { utf8(key) }) else {
            return INVALID_ARGUMENT;
        };
        if reaction.is_null() {
            return INVALID_ARGUMENT;
        }
        // SAFETY: non-NULL, so NUL-terminated by the contract.
        let Some(reaction) = values::reaction(unsafe { CStr::from_ptr(reaction) }) else {
            return INVALID_ARGUMENT;
        };
        stage.play(key, reaction);
        OK
    })
}

/// Settles a creature, gradually or at once; see `avatar_stage_settle` in
/// the header.
///
/// # Safety
/// `stage` must be NULL or a live handle; `key` NULL or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_settle(
    stage: *mut AvatarStageHandle,
    key: *const c_char,
    rest: u32,
    instant: u8,
) -> i32 {
    boundary("avatar_stage_settle", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        // SAFETY: NULL or NUL-terminated, by the contract.
        let Some(key) = (unsafe { utf8(key) }) else {
            return INVALID_ARGUMENT;
        };
        let Some(rest) = values::rest(rest) else {
            return INVALID_ARGUMENT;
        };
        match instant {
            0 => stage.settle(key, rest),
            1 => stage.settle_instantly(key, rest),
            _ => return INVALID_ARGUMENT,
        }
        OK
    })
}

/// Gives the level of a creature's voice; see `avatar_stage_set_speaking`
/// in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle; `key` NULL or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_set_speaking(
    stage: *mut AvatarStageHandle,
    key: *const c_char,
    level: f32,
) -> i32 {
    boundary("avatar_stage_set_speaking", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        // SAFETY: NULL or NUL-terminated, by the contract.
        let Some(key) = (unsafe { utf8(key) }) else {
            return INVALID_ARGUMENT;
        };
        stage.set_speaking(key, level);
        OK
    })
}

/// Chooses the view; see `avatar_stage_set_view` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle; `key` NULL or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_set_view(
    stage: *mut AvatarStageHandle,
    view: u32,
    key: *const c_char,
) -> i32 {
    boundary("avatar_stage_set_view", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        let view = match view {
            // SAFETY: NULL or NUL-terminated, by the contract.
            VIEW_STAGE => match unsafe { utf8(key) } {
                Some(key) => StageView::Stage {
                    key: key.to_owned(),
                },
                None => return INVALID_ARGUMENT,
            },
            VIEW_PLAZA => StageView::Plaza,
            _ => return INVALID_ARGUMENT,
        };
        stage.set_view(view);
        OK
    })
}

/// Turns the stage camera; see `avatar_stage_orbit` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_orbit(
    stage: *mut AvatarStageHandle,
    yaw_deg: f64,
    pitch_deg: f64,
) -> i32 {
    boundary("avatar_stage_orbit", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        match stage.orbit(yaw_deg, pitch_deg) {
            Ok(()) => OK,
            Err(_) => INVALID_ARGUMENT,
        }
    })
}

/// Sets the stage camera's zoom; see `avatar_stage_zoom` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_zoom(stage: *mut AvatarStageHandle, zoom: f64) -> i32 {
    boundary("avatar_stage_zoom", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        match stage.zoom(zoom) {
            Ok(()) => OK,
            Err(_) => INVALID_ARGUMENT,
        }
    })
}

/// Fits the creature shown alone to its 2D picture, or stops; see
/// `avatar_stage_set_picture` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle; `square` NULL or readable.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_set_picture(
    stage: *mut AvatarStageHandle,
    square: *const AvatarPictureSquare,
) -> i32 {
    boundary("avatar_stage_set_picture", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        // SAFETY: NULL or readable, by the contract; copied at once.
        let square = unsafe { square.as_ref() }.map(|s| PictureSquare {
            x: s.x,
            y: s.y,
            edge: s.edge,
        });
        match stage.set_picture(square) {
            Ok(()) => OK,
            Err(_) => INVALID_ARGUMENT,
        }
    })
}

/// Turns the creature fitted to its picture in from straight on; see
/// `avatar_stage_turn_in` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_turn_in(stage: *mut AvatarStageHandle, seconds: f64) -> i32 {
    boundary("avatar_stage_turn_in", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        // The stage refuses these too; checked here first to say which
        // argument it was.
        if !(seconds.is_finite() && seconds > 0.0 && seconds <= MAX_TURN_IN) {
            return errors::invalid(format_args!(
                "the seconds must be finite, above 0 and at most {MAX_TURN_IN}, not {seconds}"
            ));
        }
        match stage.turn_in(seconds) {
            Ok(()) => OK,
            // With the seconds in range, only a missing square refuses it.
            Err(_) => errors::invalid("no picture square is set"),
        }
    })
}

/// A creature's picture margins, once known; see
/// `avatar_stage_picture_margins` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle; `key` NULL or a NUL-terminated
/// string; each output NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_picture_margins(
    stage: *mut AvatarStageHandle,
    key: *const c_char,
    out_margins: *mut AvatarPictureMargins,
    out_ready: *mut u8,
) -> i32 {
    boundary("avatar_stage_picture_margins", || {
        if out_margins.is_null() || out_ready.is_null() {
            return INVALID_ARGUMENT;
        }
        // SAFETY: writable pointers, by the contract.
        unsafe {
            *out_margins = AvatarPictureMargins::default();
            *out_ready = 0;
        }
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        // SAFETY: NULL or a NUL-terminated string, by the contract.
        let Some(key) = (unsafe { utf8(key) }) else {
            return INVALID_ARGUMENT;
        };
        if let Some(margins) = stage.picture_margins(key) {
            // SAFETY: as above.
            unsafe {
                *out_margins = margins.into();
                *out_ready = 1;
            }
        }
        OK
    })
}

/// Sets the frame's size and scale; see `avatar_stage_resize` in the
/// header.
///
/// # Safety
/// `stage` must be NULL or a live handle.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_resize(
    stage: *mut AvatarStageHandle,
    width_px: u32,
    height_px: u32,
    scale: f64,
) -> i32 {
    boundary("avatar_stage_resize", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        match stage.resize(width_px, height_px, scale) {
            Ok(()) => OK,
            Err(_) => INVALID_ARGUMENT,
        }
    })
}

/// Caps the frame rate; see `avatar_stage_set_max_fps` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_set_max_fps(stage: *mut AvatarStageHandle, fps: u32) -> i32 {
    boundary("avatar_stage_set_max_fps", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        stage.set_max_fps(fps);
        OK
    })
}

/// Pauses the stage; see `avatar_stage_pause` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_pause(stage: *mut AvatarStageHandle) -> i32 {
    boundary("avatar_stage_pause", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        stage.pause();
        OK
    })
}

/// Resumes the stage; see `avatar_stage_resume` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_resume(stage: *mut AvatarStageHandle) -> i32 {
    boundary("avatar_stage_resume", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        stage.resume();
        OK
    })
}

/// Finds the creature at a point and pokes it; see `avatar_stage_tap` in
/// the header.
///
/// # Safety
/// `stage` must be NULL or a live handle; `out_key` NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_tap(
    stage: *mut AvatarStageHandle,
    x: f64,
    y: f64,
    out_key: *mut *mut c_char,
) -> i32 {
    boundary("avatar_stage_tap", || {
        if out_key.is_null() {
            return INVALID_ARGUMENT;
        }
        // SAFETY: a writable pointer, by the contract.
        unsafe { *out_key = ptr::null_mut() };
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        if !x.is_finite() || !y.is_finite() {
            return INVALID_ARGUMENT;
        }
        if let Some(key) = stage.tap(x, y) {
            let key =
                std::ffi::CString::new(key).expect("keys come from C strings, which hold no NUL");
            // SAFETY: as above.
            unsafe { *out_key = key.into_raw() };
        }
        OK
    })
}

/// The latest drawn frame's anchors; see `avatar_stage_anchors` in the
/// header.
///
/// # Safety
/// `stage` must be NULL or a live handle; each output NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_anchors(
    stage: *mut AvatarStageHandle,
    out_anchors: *mut *mut AvatarAnchor,
    out_count: *mut usize,
) -> i32 {
    boundary("avatar_stage_anchors", || {
        // SAFETY: each output is NULL or writable, by the contract.
        unsafe { clear_array(out_anchors, out_count) };
        if out_anchors.is_null() || out_count.is_null() {
            return INVALID_ARGUMENT;
        }
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        let (anchors, count) = anchor_array(&stage.anchors());
        // SAFETY: both writable, checked above.
        unsafe {
            *out_anchors = anchors;
            *out_count = count;
        }
        OK
    })
}

/// Takes the waiting events; see `avatar_stage_events` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle; each output NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_events(
    stage: *mut AvatarStageHandle,
    out_events: *mut *mut AvatarEvent,
    out_count: *mut usize,
) -> i32 {
    boundary("avatar_stage_events", || {
        // SAFETY: each output is NULL or writable, by the contract.
        unsafe { clear_array(out_events, out_count) };
        if out_events.is_null() || out_count.is_null() {
            return INVALID_ARGUMENT;
        }
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        let (events, count) = event_array(&stage.events());
        // SAFETY: both writable, checked above.
        unsafe {
            *out_events = events;
            *out_count = count;
        }
        OK
    })
}

/// Fills the latest drawn frame's statistics; see
/// `avatar_stage_frame_stats` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle; `out_stats` NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_frame_stats(
    stage: *mut AvatarStageHandle,
    out_stats: *mut AvatarFrameStats,
) -> i32 {
    boundary("avatar_stage_frame_stats", || {
        if out_stats.is_null() {
            return INVALID_ARGUMENT;
        }
        // SAFETY: a writable struct, by the contract; `write` reads nothing
        // the caller left there.
        unsafe { out_stats.write(AvatarFrameStats::default()) };
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        let stats = AvatarFrameStats::from(&stage.frame_stats());
        // SAFETY: as above.
        unsafe { out_stats.write(stats) };
        OK
    })
}

/// Fills the memory the stage holds now and at its peaks; see
/// `avatar_stage_memory_report` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle; `out_report` NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_memory_report(
    stage: *mut AvatarStageHandle,
    out_report: *mut AvatarMemoryReport,
) -> i32 {
    boundary("avatar_stage_memory_report", || {
        if out_report.is_null() {
            return INVALID_ARGUMENT;
        }
        // SAFETY: a writable struct, by the contract; `write` reads nothing
        // the caller left there.
        unsafe { out_report.write(AvatarMemoryReport::default()) };
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        let report = AvatarMemoryReport::from(&stage.memory_report());
        // SAFETY: as above.
        unsafe { out_report.write(report) };
        OK
    })
}

/// Fills the properties the host sets on a layer stage's `CAMetalLayer`;
/// see `avatar_stage_layer_settings` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle; `out_settings` NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_layer_settings(
    stage: *mut AvatarStageHandle,
    out_settings: *mut AvatarLayerSettings,
) -> i32 {
    boundary("avatar_stage_layer_settings", || {
        if out_settings.is_null() {
            return INVALID_ARGUMENT;
        }
        // SAFETY: a writable struct, by the contract; `write` reads nothing
        // the caller left there.
        unsafe { out_settings.write(AvatarLayerSettings::default()) };
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        let Some(settings) = stage.layer_settings() else {
            errors::reason("the stage draws on no layer");
            return WRONG_TARGET;
        };
        // SAFETY: as above.
        unsafe { out_settings.write(AvatarLayerSettings::from(&settings)) };
        OK
    })
}

/// Draws and presents a frame; see `avatar_stage_render` in the header.
///
/// # Safety
/// `stage` must be NULL or a live handle.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_render(
    stage: *mut AvatarStageHandle,
    target_time: f64,
) -> i32 {
    boundary("avatar_stage_render", || {
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        match stage.render_to_surface(target_time) {
            Ok(()) => OK,
            Err(status) => render_status(&status),
        }
    })
}

/// Draws a frame and reads it back; see `avatar_stage_render_image` in the
/// header.
///
/// # Safety
/// `stage` must be NULL or a live handle; each output NULL or writable,
/// none aliasing another.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_render_image(
    stage: *mut AvatarStageHandle,
    target_time: f64,
    out_pixels: *mut *mut u8,
    out_len: *mut usize,
    out_width: *mut u32,
    out_height: *mut u32,
) -> i32 {
    boundary("avatar_stage_render_image", || {
        // SAFETY: each output is NULL or writable, by the contract.
        unsafe {
            clear_array(out_pixels, out_len);
            for out in [out_width, out_height] {
                if !out.is_null() {
                    *out = 0;
                }
            }
        }
        if out_pixels.is_null() || out_len.is_null() || out_width.is_null() || out_height.is_null()
        {
            return INVALID_ARGUMENT;
        }
        // SAFETY: NULL or a live handle, by the contract.
        let Some(stage) = (unsafe { host(stage) }) else {
            return INVALID_ARGUMENT;
        };
        let image = match stage.render_to_image(target_time) {
            Ok(image) => image,
            Err(status) => return render_status(&status),
        };
        let (pixels, len) = pixel_array(image.pixels);
        // SAFETY: every output writable, checked above.
        unsafe {
            *out_pixels = pixels;
            *out_len = len;
            *out_width = image.width;
            *out_height = image.height;
        }
        OK
    })
}

/// Clears an array output and its count, each when given.
///
/// # Safety
/// Each pointer must be NULL or writable.
unsafe fn clear_array<T>(out_items: *mut *mut T, out_count: *mut usize) {
    if !out_items.is_null() {
        // SAFETY: writable, by the caller's contract.
        unsafe { *out_items = ptr::null_mut() };
    }
    if !out_count.is_null() {
        // SAFETY: as above.
        unsafe { *out_count = 0 };
    }
}
