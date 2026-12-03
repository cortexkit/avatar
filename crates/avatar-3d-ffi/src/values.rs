//! Reading the caller's inputs: strings, names and enum values, as
//! `include/AvatarStage.h` encodes them.

use std::ffi::{c_char, CStr};

use avatar_3d::motion::{Reaction, Rest, StatusLoop, REACTIONS, STATUS_LOOPS};
use avatar_3d_stage::{Alpha, Background};
use avatar_small_robots::{Mood, Rgb};

/// `AVATAR_VIEW_STAGE` and `AVATAR_VIEW_PLAZA`.
pub(crate) const VIEW_STAGE: u32 = 0;
pub(crate) const VIEW_PLAZA: u32 = 1;

/// `AVATAR_BACKGROUND_OPAQUE` and `AVATAR_BACKGROUND_TRANSPARENT`.
pub(crate) const BACKGROUND_OPAQUE: u32 = 0;
pub(crate) const BACKGROUND_TRANSPARENT: u32 = 1;

/// `AVATAR_ALPHA_PREMULTIPLIED` and `AVATAR_ALPHA_STRAIGHT`.
pub(crate) const ALPHA_PREMULTIPLIED: u32 = 0;
pub(crate) const ALPHA_STRAIGHT: u32 = 1;

/// `AVATAR_REST_AWAKE` and `AVATAR_REST_ASLEEP`; an event of another kind
/// carries 0.
pub(crate) const REST_AWAKE: u32 = 1;
pub(crate) const REST_ASLEEP: u32 = 2;

/// A NUL-terminated string the caller passed, or `None` when it is NULL or
/// not UTF-8.
///
/// # Safety
/// `ptr` must be NULL or point to a NUL-terminated string that stays
/// readable for `'a`.
pub(crate) unsafe fn utf8<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: non-NULL, so a NUL-terminated string by the caller's contract.
    unsafe { CStr::from_ptr(ptr) }.to_str().ok()
}

/// The mood a caller named, as AvatarCore's calls name moods, or `None` for
/// a name the stage does not know.
pub(crate) fn mood(name: &CStr) -> Option<Mood> {
    Some(match name.to_bytes() {
        b"neutral" => Mood::Neutral,
        b"working" => Mood::Working,
        b"happy" => Mood::Happy,
        b"waiting" => Mood::Waiting,
        b"blocked" => Mood::Blocked,
        b"sad" => Mood::Sad,
        b"sleepy" => Mood::Sleepy,
        _ => return None,
    })
}

/// The status loop a caller named by [`StatusLoop::name`].
pub(crate) fn status_loop(name: &CStr) -> Option<StatusLoop> {
    STATUS_LOOPS
        .into_iter()
        .find(|l| l.name().as_bytes() == name.to_bytes())
}

/// The reaction a caller named by [`Reaction::name`].
pub(crate) fn reaction(name: &CStr) -> Option<Reaction> {
    REACTIONS
        .into_iter()
        .find(|r| r.name().as_bytes() == name.to_bytes())
}

/// The background a caller asked for; the colour is read only for an
/// opaque one.
pub(crate) fn background(kind: u32, red: u8, green: u8, blue: u8) -> Option<Background> {
    match kind {
        BACKGROUND_OPAQUE => Some(Background::Opaque(Rgb {
            r: red,
            g: green,
            b: blue,
        })),
        BACKGROUND_TRANSPARENT => Some(Background::Transparent),
        _ => None,
    }
}

/// The alpha an offscreen stage's images carry.
pub(crate) fn alpha(kind: u32) -> Option<Alpha> {
    match kind {
        ALPHA_PREMULTIPLIED => Some(Alpha::Premultiplied),
        ALPHA_STRAIGHT => Some(Alpha::Straight),
        _ => None,
    }
}

/// The rest a caller asked for.
pub(crate) fn rest(kind: u32) -> Option<Rest> {
    match kind {
        REST_AWAKE => Some(Rest::Awake),
        REST_ASLEEP => Some(Rest::Asleep),
        _ => None,
    }
}
