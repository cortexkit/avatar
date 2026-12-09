//! The C boundary over the 3D stage ([`avatar_3d_stage::Stage`]), built
//! into the Swift package's `AvatarStageCore` static library.
//!
//! `include/AvatarStage.h` is the contract the app builds against: every
//! call with its threading, statuses, value encodings and ownership, and
//! the layouts of the structs passed across. The rules this crate keeps for
//! every call:
//!
//! - Every exported function that returns a status runs inside
//!   `boundary`, so a panic returns `AVATAR_STAGE_STATUS_PANIC` instead of
//!   unwinding into the caller, and a failure leaves a message naming the
//!   call and the reason for `avatar_stage_last_error` (see `errors`).
//!   Destroy and the free functions, which return nothing, run inside
//!   `quietly`, which swallows a panic and leaves the message alone. Both
//!   need unwinding panics, so the crate refuses to build with
//!   `panic = "abort"`.
//! - Every output pointer given is cleared first, before anything can fail,
//!   and written again only once the call has succeeded.
//! - Inputs are copied before the call returns. Returned arrays, strings and
//!   pixels are boxed allocations of this library, handed out with
//!   `Box::into_raw` and taken back by the matching free function.
//! - Commands and reads go straight to the stage, which never makes them
//!   wait; render calls go to the stage's render calls, which refuse a
//!   second caller with `Busy`.

#[cfg(panic = "abort")]
compile_error!(
    "the C boundary turns panics into AVATAR_STAGE_STATUS_PANIC, which needs panic = \"unwind\""
);

mod calls;
mod create;
mod errors;
mod outputs;
mod values;

#[cfg(test)]
mod tests;

use std::panic::{catch_unwind, AssertUnwindSafe};

use avatar_3d::motion::{Reaction, Rest, StatusLoop};
use avatar_3d_stage::{
    CreatureSpec, Event, FrameStats, Image, InvalidArgument, LayerSettings, MemoryReport,
    PictureMargins, PictureSquare, RenderStatus, Renderer, ScreenAnchor, Stage, StageView,
};
use avatar_small_robots::Mood;

pub use calls::*;
pub use create::*;
pub use errors::avatar_stage_last_error;
pub use outputs::*;

// The statuses of `include/AvatarStage.h`. 0 to 7 are AvatarCore's.
pub(crate) const OK: i32 = 0;
// 1 to 3 are reported as skip reasons in events rather than as statuses,
// so only the tests name them.
#[cfg(test)]
pub(crate) const UNKNOWN_TYPE: i32 = 1;
#[cfg(test)]
pub(crate) const UNKNOWN_VERSION: i32 = 2;
#[cfg(test)]
pub(crate) const GENOME_LENGTH: i32 = 3;
pub(crate) const UNKNOWN_MOOD: i32 = 4;
pub(crate) const INVALID_ARGUMENT: i32 = 5;
pub(crate) const RENDER_ERROR: i32 = 6;
pub(crate) const PANIC: i32 = 7;
pub(crate) const PAUSED: i32 = 8;
pub(crate) const NOT_DUE: i32 = 9;
pub(crate) const SURFACE_LOST: i32 = 10;
pub(crate) const BUSY: i32 = 11;
pub(crate) const DEVICE_LOST: i32 = 12;
pub(crate) const WRONG_TARGET: i32 = 13;
pub(crate) const LAYER_SETTINGS: i32 = 14;

/// Runs the exported call named `call`, turning a panic into [`PANIC`].
/// It clears the thread's last error as the call starts and, when the call
/// fails, sets it from the reason the call recorded, the panic's message,
/// or the status.
pub(crate) fn boundary(call: &str, f: impl FnOnce() -> i32) -> i32 {
    errors::clear();
    let status = catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|payload| {
        errors::reason(format!("panic: {}", errors::panic_text(&*payload)));
        PANIC
    });
    if status == OK {
        errors::clear();
    } else {
        errors::finish(call, status);
    }
    status
}

/// Runs a free function or destroy, which return nothing, so a panic in
/// one never unwinds into the caller.
pub(crate) fn quietly(f: impl FnOnce()) {
    let _ = catch_unwind(AssertUnwindSafe(f));
}

/// The status a render call's refusal or failure is reported with; records
/// the reason, with the renderer's own text for a failed frame.
pub(crate) fn render_status(status: &RenderStatus) -> i32 {
    errors::reason(status.to_string());
    match status {
        RenderStatus::NotDue => NOT_DUE,
        RenderStatus::Paused => PAUSED,
        RenderStatus::Busy => BUSY,
        RenderStatus::InvalidArgument => INVALID_ARGUMENT,
        RenderStatus::SurfaceLost => SURFACE_LOST,
        RenderStatus::LayerSettings => LAYER_SETTINGS,
        RenderStatus::DeviceLost => DEVICE_LOST,
        RenderStatus::WrongTarget => WRONG_TARGET,
        RenderStatus::Render(_) => RENDER_ERROR,
    }
}

/// The calls the boundary makes on a stage, whatever renderer draws it, so
/// one handle type holds the wgpu stage a host makes and the stages the
/// tests make over the stage's fake renderer. Each method is the
/// [`Stage`] method of the same name.
pub(crate) trait Host: Send + Sync {
    fn set_creatures(&self, specs: &[CreatureSpec]);
    fn set_state(&self, key: &str, mood: Mood, status_loop: Option<StatusLoop>);
    fn play(&self, key: &str, reaction: Reaction);
    fn settle(&self, key: &str, rest: Rest);
    fn settle_instantly(&self, key: &str, rest: Rest);
    fn set_speaking(&self, key: &str, level: f32);
    fn set_view(&self, view: StageView);
    fn orbit(&self, yaw_deg: f64, pitch_deg: f64) -> Result<(), InvalidArgument>;
    fn zoom(&self, zoom: f64) -> Result<(), InvalidArgument>;
    fn set_picture(&self, square: Option<PictureSquare>) -> Result<(), InvalidArgument>;
    fn turn_in(&self, seconds: f64) -> Result<(), InvalidArgument>;
    fn picture_margins(&self, key: &str) -> Option<PictureMargins>;
    fn resize(&self, width_px: u32, height_px: u32, scale: f64) -> Result<(), InvalidArgument>;
    fn set_max_fps(&self, fps: u32);
    fn pause(&self);
    fn resume(&self);
    fn tap(&self, x: f64, y: f64) -> Option<String>;
    fn anchors(&self) -> Vec<ScreenAnchor>;
    fn events(&self) -> Vec<Event>;
    fn frame_stats(&self) -> FrameStats;
    fn memory_report(&self) -> MemoryReport;
    fn layer_settings(&self) -> Option<LayerSettings>;
    fn render_to_surface(&self, target_time: f64) -> Result<(), RenderStatus>;
    fn render_to_image(&self, target_time: f64) -> Result<Image, RenderStatus>;
}

impl<R: Renderer> Host for Stage<R> {
    fn set_creatures(&self, specs: &[CreatureSpec]) {
        Stage::set_creatures(self, specs);
    }

    fn set_state(&self, key: &str, mood: Mood, status_loop: Option<StatusLoop>) {
        Stage::set_state(self, key, mood, status_loop);
    }

    fn play(&self, key: &str, reaction: Reaction) {
        Stage::play(self, key, reaction);
    }

    fn settle(&self, key: &str, rest: Rest) {
        Stage::settle(self, key, rest);
    }

    fn settle_instantly(&self, key: &str, rest: Rest) {
        Stage::settle_instantly(self, key, rest);
    }

    fn set_speaking(&self, key: &str, level: f32) {
        Stage::set_speaking(self, key, level);
    }

    fn set_view(&self, view: StageView) {
        Stage::set_view(self, view);
    }

    fn orbit(&self, yaw_deg: f64, pitch_deg: f64) -> Result<(), InvalidArgument> {
        Stage::orbit(self, yaw_deg, pitch_deg)
    }

    fn zoom(&self, zoom: f64) -> Result<(), InvalidArgument> {
        Stage::zoom(self, zoom)
    }

    fn set_picture(&self, square: Option<PictureSquare>) -> Result<(), InvalidArgument> {
        Stage::set_picture(self, square)
    }

    fn turn_in(&self, seconds: f64) -> Result<(), InvalidArgument> {
        Stage::turn_in(self, seconds)
    }

    fn picture_margins(&self, key: &str) -> Option<PictureMargins> {
        Stage::picture_margins(self, key)
    }

    fn resize(&self, width_px: u32, height_px: u32, scale: f64) -> Result<(), InvalidArgument> {
        Stage::resize(self, width_px, height_px, scale)
    }

    fn set_max_fps(&self, fps: u32) {
        Stage::set_max_fps(self, fps);
    }

    fn pause(&self) {
        Stage::pause(self);
    }

    fn resume(&self) {
        Stage::resume(self);
    }

    fn tap(&self, x: f64, y: f64) -> Option<String> {
        Stage::tap(self, x, y)
    }

    fn anchors(&self) -> Vec<ScreenAnchor> {
        Stage::anchors(self)
    }

    fn events(&self) -> Vec<Event> {
        Stage::events(self)
    }

    fn frame_stats(&self) -> FrameStats {
        Stage::frame_stats(self)
    }

    fn memory_report(&self) -> MemoryReport {
        Stage::memory_report(self)
    }

    fn layer_settings(&self) -> Option<LayerSettings> {
        Stage::layer_settings(self)
    }

    fn render_to_surface(&self, target_time: f64) -> Result<(), RenderStatus> {
        Stage::render_to_surface(self, target_time)
    }

    fn render_to_image(&self, target_time: f64) -> Result<Image, RenderStatus> {
        Stage::render_to_image(self, target_time)
    }
}

/// A stage as C holds it: `AvatarStageHandle *` in the header, made by a
/// create call and ended by `avatar_stage_destroy`. A stage made on a
/// layer holds the layer retained itself.
pub struct AvatarStageHandle {
    host: Box<dyn Host>,
}

impl AvatarStageHandle {
    /// A handle on `host`.
    pub(crate) fn new(host: Box<dyn Host>) -> Self {
        Self { host }
    }
}

/// The stage behind a handle the caller passed; `None` for NULL.
///
/// # Safety
/// `stage` must be NULL or a live handle from a create call, and stay live
/// (not destroyed) for `'a`. Each exported call uses the returned stage
/// only until it returns, and the header requires that destroy is never
/// called while another call on the stage is running.
pub(crate) unsafe fn host<'a>(stage: *const AvatarStageHandle) -> Option<&'a dyn Host> {
    // SAFETY: NULL or a handle that stays live for 'a, by the contract
    // above.
    unsafe { stage.as_ref() }.map(|handle| &*handle.host)
}
