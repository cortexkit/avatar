//! The WebAssembly side of the colour-scheme playground: the shipped
//! generators behind a few plain C-ABI functions, which the page calls after
//! loading the module with `WebAssembly.instantiate`. There is no binding
//! generator: the page passes byte buffers it allocates in the module's
//! memory, and reads results back out of that memory.
//!
//! Every genome is the 16,384 bytes wild and the types after it share. A type
//! is given by its index in `avatar::types()`; a mood is its index in
//! neutral, working, happy, waiting, blocked, sad, sleepy. A scheme is 0 for
//! today's colours and 1 for the TOG colours, named after the earlier project
//! whose hand-curated palette table the classic creature still draws from.
//!
//! The scheme reaches the generators only through the genome. Wild version 4,
//! version 2 of the six newer types, folded paper and abstract read it from bit 0 of
//! genome byte 16,002, so each call draws the page's genome as a stored row would hold
//! it: the genome with that bit set to the scheme and every other byte
//! unchanged, at the type's version that reads the bit (see
//! [`effective_row`]). The creature's image and its background colour both
//! come from that one row, through the same public calls an app makes.

use std::alloc::Layout;

use avatar::{
    background_colour, render_image, types, Alpha, GroundShadow, ImageOptions, Mood, ABSTRACT,
    FOLDED_PAPER, WILD,
};

/// The length of every genome the page passes.
const GENOME_LEN: usize = 16_384;

/// The genome byte whose bit 0 picks the colour scheme.
const SCHEME_BYTE: usize = 16_002;

/// Statuses the calls return; 0 is success.
const BAD_TYPE: u32 = 1;
const BAD_MOOD: u32 = 2;
const BAD_SCHEME: u32 = 3;
const RENDER_FAILED: u32 = 4;
const BACKGROUND_FAILED: u32 = 5;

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

/// The version of a type that reads its colour scheme from the genome:
/// wild version 4, version 2 of each of the six newer types, and version 1
/// of folded paper and abstract. The earlier versions of wild and of the six draw
/// today's colours whatever the genome holds.
fn scheme_version(wire: &str) -> u32 {
    match wire {
        WILD => 4,
        FOLDED_PAPER | ABSTRACT => 1,
        _ => 2,
    }
}

/// The stored row a cell draws: `genome` with bit 0 of byte 16,002 set to
/// `scheme` (0 for today's colours, 1 for TOG) and every other byte kept,
/// at the version of type `wire` that reads that bit. Returns the genome and
/// the version, or `None` for a scheme other than 0 or 1.
fn effective_row(genome: &[u8; GENOME_LEN], wire: &str, scheme: u32) -> Option<(Vec<u8>, u32)> {
    let bit = match scheme {
        0 => 0,
        1 => 1,
        _ => return None,
    };
    let mut row = genome.to_vec();
    row[SCHEME_BYTE] = (row[SCHEME_BYTE] & !1) | bit;
    Some((row, scheme_version(wire)))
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

/// The genome the page passes, as the fixed-length array the calls read.
///
/// # Safety
///
/// `genome` must point to 16,384 readable bytes that stay unchanged for `'a`.
unsafe fn genome_at<'a>(genome: *const u8) -> &'a [u8; GENOME_LEN] {
    // SAFETY: the caller passes 16,384 readable bytes, and a byte array has
    // no alignment requirement.
    unsafe { &*genome.cast::<[u8; GENOME_LEN]>() }
}

/// Draws the genome at `genome` as type `type_index` in `mood` and `scheme`,
/// `size_px` pixels square, into `out`: `size_px * size_px * 4` bytes of
/// RGBA with straight alpha, rows top first, the layout a canvas `ImageData`
/// takes. It draws the row [`effective_row`] gives with `avatar::render_image`.
/// The ground shadow is left out, because the page draws creatures on
/// coloured backgrounds with no floor. Returns 0, or a status saying what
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
    // SAFETY: the caller passes a genome of GENOME_LEN bytes.
    let genome = unsafe { genome_at(genome) };
    let Some((row, version)) = effective_row(genome, info.wire, scheme) else {
        return BAD_SCHEME;
    };
    let options = ImageOptions {
        ground_shadow: GroundShadow::Drop,
        alpha: Alpha::Straight,
    };
    match render_image(&row, info.wire, version, mood, size_px, &options) {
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

/// Writes the colour to draw behind the genome at `genome`, as type
/// `type_index` in `scheme`, to `out` as three bytes: red, green, blue. It
/// asks `avatar::background_colour` for the same row [`render`] draws, the
/// one [`effective_row`] gives, so a cell's background always belongs to
/// the creature drawn in it. Returns 0, or a status saying what was refused.
///
/// # Safety
///
/// `genome` must point to 16,384 readable bytes, and `out` to 3 writable
/// bytes.
#[no_mangle]
pub unsafe extern "C" fn background(
    genome: *const u8,
    type_index: u32,
    scheme: u32,
    out: *mut u8,
) -> u32 {
    let Some(info) = types().get(type_index as usize) else {
        return BAD_TYPE;
    };
    // SAFETY: the caller passes a genome of GENOME_LEN bytes.
    let genome = unsafe { genome_at(genome) };
    let Some((row, version)) = effective_row(genome, info.wire, scheme) else {
        return BAD_SCHEME;
    };
    let Ok(colour) = background_colour(&row, info.wire, version) else {
        return BACKGROUND_FAILED;
    };
    let bytes = [colour.r, colour.g, colour.b];
    // SAFETY: the caller passes room for these three bytes.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len()) };
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use avatar::identity_colour;

    /// A genome of splitmix64 output, so every seed gives the same bytes.
    fn genome(seed: u64) -> [u8; GENOME_LEN] {
        let mut state = seed;
        let mut out = [0; GENOME_LEN];
        for chunk in out.as_chunks_mut::<8>().0 {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            *chunk = z.to_le_bytes();
        }
        out
    }

    /// `genome` with bit 0 of byte 16,002 set to `bit`, built here rather
    /// than through `effective_row`, so the tests check that function
    /// instead of repeating it.
    fn with_bit(genome: &[u8; GENOME_LEN], bit: u8) -> Vec<u8> {
        let mut row = genome.to_vec();
        row[SCHEME_BYTE] = (row[SCHEME_BYTE] & !1) | bit;
        row
    }

    #[test]
    fn effective_row_sets_only_the_scheme_bit_at_the_version_that_reads_it() {
        let mut genome = genome(7);
        for stored in [0b1010_1010, 0b1010_1011] {
            genome[SCHEME_BYTE] = stored;
            for info in types() {
                let expected_version = match info.wire {
                    WILD => 4,
                    FOLDED_PAPER | ABSTRACT => 1,
                    _ => 2,
                };
                for (scheme, byte) in [(0, 0b1010_1010), (1, 0b1010_1011)] {
                    let (row, version) = effective_row(&genome, info.wire, scheme)
                        .expect("schemes 0 and 1 are accepted");
                    assert_eq!(version, expected_version, "{}", info.wire);
                    assert_eq!(row[SCHEME_BYTE], byte, "{} scheme {scheme}", info.wire);
                    for (index, (&kept, &given)) in row.iter().zip(&genome).enumerate() {
                        if index != SCHEME_BYTE {
                            assert_eq!(kept, given, "{} byte {index}", info.wire);
                        }
                    }
                }
                assert_eq!(effective_row(&genome, info.wire, 2), None);
            }
        }
    }

    /// The two cells of a "Both" view of one genome: each draws its image
    /// and its background from its own row, the genome with the scheme bit
    /// cleared at the scheme-reading version, or set. The genome is one
    /// whose two identity colours differ, so the two sides cannot agree by
    /// accident.
    #[test]
    fn each_side_of_both_draws_its_image_and_background_from_its_own_row() {
        let genome = (0..)
            .map(genome)
            .find(|genome| {
                identity_colour(&with_bit(genome, 0), WILD, 4)
                    != identity_colour(&with_bit(genome, 1), WILD, 4)
            })
            .expect("some genome's TOG colour differs from today's");
        let size_px = 32;
        let options = ImageOptions {
            ground_shadow: GroundShadow::Drop,
            alpha: Alpha::Straight,
        };
        for (type_index, info) in types().iter().enumerate() {
            let version = match info.wire {
                WILD => 4,
                FOLDED_PAPER | ABSTRACT => 1,
                _ => 2,
            };
            let mut sides = Vec::new();
            for scheme in [0, 1] {
                let row = with_bit(&genome, scheme as u8);
                let expected_image =
                    render_image(&row, info.wire, version, Mood::Neutral, size_px, &options)
                        .expect("the row draws");
                let mut pixels = vec![0; expected_image.pixels.len()];
                // SAFETY: the genome holds GENOME_LEN bytes and `pixels` is
                // the size of a `size_px` image.
                let status = unsafe {
                    render(
                        genome.as_ptr(),
                        type_index as u32,
                        0,
                        size_px,
                        scheme,
                        pixels.as_mut_ptr(),
                    )
                };
                assert_eq!(status, 0, "{} scheme {scheme}", info.wire);
                assert_eq!(
                    pixels, expected_image.pixels,
                    "{} scheme {scheme} image",
                    info.wire
                );

                let expected_background =
                    background_colour(&row, info.wire, version).expect("the row has a background");
                let mut rgb = [0; 3];
                // SAFETY: the genome holds GENOME_LEN bytes and `rgb` three.
                let status = unsafe {
                    background(genome.as_ptr(), type_index as u32, scheme, rgb.as_mut_ptr())
                };
                assert_eq!(status, 0, "{} scheme {scheme}", info.wire);
                assert_eq!(
                    rgb,
                    [
                        expected_background.r,
                        expected_background.g,
                        expected_background.b
                    ],
                    "{} scheme {scheme} background",
                    info.wire
                );
                sides.push((pixels, rgb));
            }
            assert_ne!(
                sides[0].0, sides[1].0,
                "{}: both sides drew the same image",
                info.wire
            );
            assert_ne!(
                sides[0].1, sides[1].1,
                "{}: both sides have the same background",
                info.wire
            );
        }
    }

    #[test]
    fn refusals_name_what_was_refused() {
        let genome = genome(1);
        let mut pixels = vec![0; 16 * 16 * 4];
        let mut rgb = [0; 3];
        let types = types().len() as u32;
        // SAFETY: the genome holds GENOME_LEN bytes, `pixels` a 16 px image
        // and `rgb` three bytes.
        unsafe {
            let render_with = |type_index, mood, scheme, out: &mut Vec<u8>| {
                render(
                    genome.as_ptr(),
                    type_index,
                    mood,
                    16,
                    scheme,
                    out.as_mut_ptr(),
                )
            };
            assert_eq!(render_with(types, 0, 0, &mut pixels), BAD_TYPE);
            assert_eq!(render_with(0, 7, 0, &mut pixels), BAD_MOOD);
            assert_eq!(render_with(0, 0, 2, &mut pixels), BAD_SCHEME);
            assert_eq!(
                background(genome.as_ptr(), types, 0, rgb.as_mut_ptr()),
                BAD_TYPE
            );
            assert_eq!(
                background(genome.as_ptr(), 0, 2, rgb.as_mut_ptr()),
                BAD_SCHEME
            );
        }
    }
}
