//! Making and ending a stage.

use std::ptr;

use avatar_3d_stage::{Stage, StageError};

use crate::values;
use crate::{boundary, errors, quietly, AvatarStageHandle, OK, RENDER_ERROR};

/// The status a create call reports for a stage that could not be made;
/// records the reason: the step that failed, with wgpu's own text.
pub(crate) fn create_status(error: &StageError) -> i32 {
    match error {
        StageError::InvalidArgument => errors::invalid("the scale is not finite and above 0"),
        // No GPU adapter or device, pipelines the device refused, or a
        // layer that cannot be drawn on.
        _ => {
            errors::reason(error.to_string());
            RENDER_ERROR
        }
    }
}

/// Hands a new stage to the caller.
///
/// # Safety
/// `out_stage` must be writable.
unsafe fn hand_out(out_stage: *mut *mut AvatarStageHandle, handle: AvatarStageHandle) -> i32 {
    // SAFETY: writable, by the caller's contract.
    unsafe { *out_stage = Box::into_raw(Box::new(handle)) };
    OK
}

/// Makes a stage whose frames are read back as images; see
/// `avatar_stage_create_offscreen` in the header.
///
/// # Safety
/// `out_stage` must be NULL or writable.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_create_offscreen(
    width_px: u32,
    height_px: u32,
    scale: f64,
    background: u32,
    red: u8,
    green: u8,
    blue: u8,
    alpha: u32,
    out_stage: *mut *mut AvatarStageHandle,
) -> i32 {
    boundary("avatar_stage_create_offscreen", || {
        if out_stage.is_null() {
            return errors::invalid("out_stage is NULL");
        }
        // SAFETY: writable, by the contract.
        unsafe { *out_stage = ptr::null_mut() };
        let Some(background) = values::background(background, red, green, blue) else {
            return errors::invalid(format_args!(
                "background {background} is not an AVATAR_BACKGROUND_ value"
            ));
        };
        let Some(alpha) = values::alpha(alpha) else {
            return errors::invalid(format_args!("alpha {alpha} is not an AVATAR_ALPHA_ value"));
        };
        match Stage::offscreen(width_px, height_px, scale, background, alpha) {
            // SAFETY: writable, checked above.
            Ok(stage) => unsafe { hand_out(out_stage, AvatarStageHandle::new(Box::new(stage))) },
            Err(error) => create_status(&error),
        }
    })
}

/// Ends a stage; see `avatar_stage_destroy` in the header.
///
/// # Safety
/// `stage` must be NULL, or a handle a create call returned that no other
/// call is using and that was not destroyed before.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_destroy(stage: *mut AvatarStageHandle) {
    quietly(|| {
        if !stage.is_null() {
            // SAFETY: a handle this library boxed, by the contract. Dropping
            // the stage cancels its queued builds and waits for the running
            // ones; then the layer, if any, is released.
            drop(unsafe { Box::from_raw(stage) });
        }
    });
}

#[cfg(target_vendor = "apple")]
pub use metal::*;

#[cfg(target_vendor = "apple")]
mod metal {
    use std::ffi::c_void;
    use std::ptr::{self, NonNull};

    use avatar_3d_stage::Stage;

    use super::{create_status, hand_out};
    use crate::values;
    use crate::{boundary, errors, AvatarStageHandle};

    /// Makes a stage drawing on a `CAMetalLayer`; see
    /// `avatar_stage_create_metal` in the header. The stage retains the
    /// layer until it is dropped and never sets a property of it.
    ///
    /// # Safety
    /// `layer` must be NULL or a live `CAMetalLayer`; `out_stage` NULL or
    /// writable.
    #[allow(clippy::too_many_arguments)]
    #[no_mangle]
    pub unsafe extern "C" fn avatar_stage_create_metal(
        layer: *mut c_void,
        width_px: u32,
        height_px: u32,
        scale: f64,
        background: u32,
        red: u8,
        green: u8,
        blue: u8,
        out_stage: *mut *mut AvatarStageHandle,
    ) -> i32 {
        boundary("avatar_stage_create_metal", || {
            if out_stage.is_null() {
                return errors::invalid("out_stage is NULL");
            }
            // SAFETY: writable, by the contract.
            unsafe { *out_stage = ptr::null_mut() };
            let Some(layer) = NonNull::new(layer) else {
                return errors::invalid("layer is NULL");
            };
            let Some(background) = values::background(background, red, green, blue) else {
                return errors::invalid(format_args!(
                    "background {background} is not an AVATAR_BACKGROUND_ value"
                ));
            };
            // SAFETY: a live CAMetalLayer, by the contract; the stage
            // retains it for as long as it draws on it.
            let made = unsafe { Stage::with_layer(layer, width_px, height_px, scale, background) };
            match made {
                Ok(stage) => {
                    let handle = AvatarStageHandle::new(Box::new(stage));
                    // SAFETY: writable, checked above.
                    unsafe { hand_out(out_stage, handle) }
                }
                Err(error) => create_status(&error),
            }
        })
    }
}
