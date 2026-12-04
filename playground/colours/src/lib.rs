//! The WebAssembly side of the colour-scheme playground: the shipped
//! generators behind a few plain C-ABI functions, which the page calls after
//! loading the module with `WebAssembly.instantiate`. There is no binding
//! generator: the page passes byte buffers it allocates in the module's
//! memory, and reads results back out of that memory.
//!
//! Every genome is the 16,384 bytes wild and the six newer types share. A type
//! is given by its index in `avatar::types()`, and is drawn at the version
//! `preview_version` names: the newest version that draws in the preview's
//! scheme. A scheme is 0 for today's colours and 1 for the
//! TOG preview scheme, named after the earlier project whose hand-curated
//! palette table the classic creature still draws from: it takes each body
//! colour from that table (see `avatar_svg::colour_scheme`); a
//! mood is its index in neutral, working, happy, waiting, blocked, sad,
//! sleepy.

use std::alloc::Layout;

use avatar::{
    identity_colour_with_scheme, render_image_with_scheme, types, Alpha, ColourScheme,
    GroundShadow, ImageOptions, Mood, WILD,
};
use avatar_svg::colour_scheme::{rgb_to_hsl, TogColour};

/// The length of every genome the page passes.
const GENOME_LEN: usize = 16_384;

/// Statuses the calls return; 0 is success.
const BAD_TYPE: u32 = 1;
const BAD_MOOD: u32 = 2;
const BAD_SCHEME: u32 = 3;
const RENDER_FAILED: u32 = 4;

/// Allocates `len` bytes in the module's memory for the page to fill or
/// read, or returns null. Release them with [`buffer_free`].
#[no_mangle]
pub extern "C" fn buffer_alloc(len: usize) -> *mut u8 {
    match Layout::array::<u8>(len) {
        // SAFETY: the layout is non-zero-sized, as `alloc` requires.
        Ok(layout) if len > 0 => unsafe { std::alloc::alloc(layout) },
        _ => std::ptr::null_mut(),
    }
}

/// Releases a buffer from [`buffer_alloc`].
///
/// # Safety
///
/// `ptr` and `len` must be a pointer [`buffer_alloc`] returned and the length
/// it was asked for, not yet released.
#[no_mangle]
pub unsafe extern "C" fn buffer_free(ptr: *mut u8, len: usize) {
    if let (false, Ok(layout)) = (ptr.is_null(), Layout::array::<u8>(len)) {
        // SAFETY: the caller passes back an allocation of this layout.
        unsafe { std::alloc::dealloc(ptr, layout) }
    }
}

/// How many types the page can pick from.
#[no_mangle]
pub extern "C" fn type_count() -> u32 {
    types().len() as u32
}

/// The address of the label a person sees for type `index`, or null.
#[no_mangle]
pub extern "C" fn type_label_ptr(index: u32) -> *const u8 {
    types()
        .get(index as usize)
        .map_or(std::ptr::null(), |info| info.label.as_ptr())
}

/// The length in bytes of the label at [`type_label_ptr`], or 0.
#[no_mangle]
pub extern "C" fn type_label_len(index: u32) -> u32 {
    types()
        .get(index as usize)
        .map_or(0, |info| info.label.len() as u32)
}

fn scheme_of(scheme: u32) -> Option<ColourScheme> {
    match scheme {
        0 => Some(ColourScheme::Today),
        1 => Some(ColourScheme::Tog),
        _ => None,
    }
}

/// The version the page draws a type at: wild version 3, and version 1 of
/// every other type. A newer version, such as wild version 4, takes its
/// colour scheme from bit 0 of the genome's byte 16,002 and ignores the
/// preview's scheme, so it would draw the same colours under both.
fn preview_version(wire: &str) -> u32 {
    if wire == WILD {
        3
    } else {
        1
    }
}

fn mood_of(mood: u32) -> Option<Mood> {
    Some(match mood {
        0 => Mood::Neutral,
        1 => Mood::Working,
        2 => Mood::Happy,
        3 => Mood::Waiting,
        4 => Mood::Blocked,
        5 => Mood::Sad,
        6 => Mood::Sleepy,
        _ => return None,
    })
}

/// Draws the genome at `genome` as type `type_index` in `mood` and `scheme`,
/// `size_px` pixels square, into `out`: `size_px * size_px * 4` bytes of
/// RGBA with straight alpha, rows top first, the layout a canvas `ImageData`
/// takes. The ground shadow is left out, because the page draws creatures
/// on coloured backgrounds with no floor. Returns 0, or a status saying what
/// was refused.
///
/// # Safety
///
/// `genome` must point to 16,384 readable bytes, and `out` to
/// `size_px * size_px * 4` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn render(
    genome: *const u8,
    type_index: u32,
    mood: u32,
    size_px: u32,
    scheme: u32,
    out: *mut u8,
) -> u32 {
    let Some(info) = types().get(type_index as usize) else {
        return BAD_TYPE;
    };
    let Some(mood) = mood_of(mood) else {
        return BAD_MOOD;
    };
    let Some(scheme) = scheme_of(scheme) else {
        return BAD_SCHEME;
    };
    let version = preview_version(info.wire);
    // SAFETY: the caller passes a genome of GENOME_LEN bytes.
    let genome = unsafe { std::slice::from_raw_parts(genome, GENOME_LEN) };
    let options = ImageOptions {
        ground_shadow: GroundShadow::Drop,
        alpha: Alpha::Straight,
    };
    match render_image_with_scheme(genome, info.wire, version, mood, size_px, &options, scheme) {
        Ok(image) => {
            // SAFETY: the caller passes room for exactly this many bytes,
            // which is what an image of `size_px` holds.
            let out = unsafe { std::slice::from_raw_parts_mut(out, image.pixels.len()) };
            out.copy_from_slice(&image.pixels);
            0
        }
        Err(_) => RENDER_FAILED,
    }
}

/// Writes ten bytes about the genome's colours to `out`: the identity colour
/// in `scheme` (red, green, blue); that colour's hue in hundredths of a
/// degree (two bytes, high byte first); the slot of the classic creature's
/// palette table that the genome's hue bytes pick, whatever the scheme (two
/// bytes, high byte first); and that slot's background colour (red, green,
/// blue). Returns 0, or a status saying what was refused.
///
/// # Safety
///
/// `genome` must point to 16,384 readable bytes, and `out` to 10 writable
/// bytes.
#[no_mangle]
pub unsafe extern "C" fn colour_info(genome: *const u8, scheme: u32, out: *mut u8) -> u32 {
    let Some(scheme) = scheme_of(scheme) else {
        return BAD_SCHEME;
    };
    // SAFETY: the caller passes a genome of GENOME_LEN bytes.
    let genome = unsafe { std::slice::from_raw_parts(genome, GENOME_LEN) };
    // Every type that reads this genome has the same identity colour, so
    // wild's stands for all of them.
    let Ok(colour) = identity_colour_with_scheme(genome, WILD, 2, scheme) else {
        return RENDER_FAILED;
    };
    let hue = (rgb_to_hsl(colour)[0] * 100.0).round() as u16;
    let tog = TogColour::from_hue_bytes(genome[161], genome[162]);
    let slot = tog.slot as u16;
    let bytes = [
        colour.r,
        colour.g,
        colour.b,
        (hue >> 8) as u8,
        hue as u8,
        (slot >> 8) as u8,
        slot as u8,
        tog.background.r,
        tog.background.g,
        tog.background.b,
    ];
    // SAFETY: the caller passes room for these ten bytes.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len()) };
    0
}
