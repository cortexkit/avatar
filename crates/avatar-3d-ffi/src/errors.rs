//! Why a call failed: the message `avatar_stage_last_error` returns.
//!
//! Every call that returns a status runs inside [`crate::boundary`], which
//! clears the calling thread's message when the call starts and, when the
//! call returns a status other than OK, stores a message naming the call and
//! the reason. A call that knows more than its status records the reason
//! with [`reason`] before it returns: the step that failed and wgpu's own
//! text for a stage that could not be made, the renderer's text for a frame
//! that failed, the panic's message for a panic. Without one the message
//! names the status.

use std::cell::RefCell;
use std::ffi::{c_char, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

use crate::{
    BUSY, DEVICE_LOST, INVALID_ARGUMENT, LAYER_SETTINGS, NOT_DUE, PANIC, PAUSED, RENDER_ERROR,
    SURFACE_LOST, UNKNOWN_MOOD, WRONG_TARGET,
};

thread_local! {
    /// The message of the last call on this thread that returned a status,
    /// if that status was not OK. While a call runs it holds the reason the
    /// call recorded, if any, which the boundary turns into the message.
    static LAST_ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Clears this thread's message as a call starts.
pub(crate) fn clear() {
    LAST_ERROR.with_borrow_mut(|message| *message = None);
}

/// Records why the running call is about to fail.
pub(crate) fn reason(reason: impl Into<String>) {
    let reason = reason.into();
    LAST_ERROR.with_borrow_mut(|message| *message = Some(reason));
}

/// Records why the running call refuses an argument and returns
/// `INVALID_ARGUMENT`.
pub(crate) fn invalid(why: impl std::fmt::Display) -> i32 {
    reason(format!("invalid argument: {why}"));
    INVALID_ARGUMENT
}

/// Turns the reason the call `call` recorded, or its status when it
/// recorded none, into this thread's message, once the call has returned
/// `status`, which is not OK.
pub(crate) fn finish(call: &str, status: i32) {
    LAST_ERROR.with_borrow_mut(|message| {
        let why = message
            .take()
            .unwrap_or_else(|| status_text(status).to_owned());
        *message = Some(format!("{call}: {why}"));
    });
}

/// The message for a status when the call recorded no reason.
fn status_text(status: i32) -> &'static str {
    match status {
        UNKNOWN_MOOD => "unknown mood",
        INVALID_ARGUMENT => "invalid argument",
        RENDER_ERROR => "the renderer failed",
        PANIC => "panic",
        PAUSED => "the stage is paused",
        NOT_DUE => "no frame is due",
        SURFACE_LOST => "the surface was lost",
        BUSY => "another render call is running",
        DEVICE_LOST => "the GPU device was lost",
        WRONG_TARGET => "the stage renders to the other target",
        LAYER_SETTINGS => "the layer's drawable does not match the stage's layer settings",
        _ => "failed",
    }
}

/// The text of a caught panic's payload: the message `panic!` was given,
/// when it was a string.
pub(crate) fn panic_text(payload: &(dyn std::any::Any + Send)) -> &str {
    if let Some(text) = payload.downcast_ref::<&str>() {
        text
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text
    } else {
        "a panic without a message"
    }
}

/// Why the last call on this thread failed; see `avatar_stage_last_error`
/// in the header.
#[no_mangle]
pub extern "C" fn avatar_stage_last_error() -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        LAST_ERROR.with_borrow(|message| match message {
            // A C string ends at its first NUL, so any NUL inside the
            // message (none is expected) becomes a replacement character
            // rather than cutting it short.
            Some(message) => CString::new(message.replace('\0', "\u{FFFD}"))
                .map_or(ptr::null_mut(), CString::into_raw),
            None => ptr::null_mut(),
        })
    }))
    .unwrap_or(ptr::null_mut())
}
