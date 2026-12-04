//! Allocation-owning C boundary for the canonical Rust render-tree pipeline,
//! the finished images drawn from it, the colour that identifies an avatar,
//! and the list of creature types a person can pick.

use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::sync::OnceLock;

use avatar::{
    identity_colour, render_image, render_tree_for_bytes, serialize_tree_json, types, Alpha,
    DispatchError, GroundShadow, ImageOptions, Mood,
};

const OK: i32 = 0;
const UNKNOWN_TYPE: i32 = 1;
const UNKNOWN_VERSION: i32 = 2;
const GENOME_LENGTH: i32 = 3;
const UNKNOWN_MOOD: i32 = 4;
const INVALID_ARGUMENT: i32 = 5;
const RENDER_ERROR: i32 = 6;
const PANIC: i32 = 7;

fn boundary(f: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(PANIC)
}

/// The mood a caller named, or `None` for a name the core does not know.
fn parse_mood(name: &CStr) -> Option<Mood> {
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

/// The status a dispatch refusal is reported with.
fn dispatch_status(error: &DispatchError) -> i32 {
    match error {
        DispatchError::UnsupportedType { .. } => UNKNOWN_TYPE,
        DispatchError::UnsupportedVersion { .. } => UNKNOWN_VERSION,
        DispatchError::GenomeLength { .. } => GENOME_LENGTH,
        // An edge length outside 1..=2,048 is a bad argument from the
        // caller, like an image flag other than 0 or 1. Only the image call
        // checks a size, so the tree call never returns it.
        DispatchError::ImageSize { .. } => INVALID_ARGUMENT,
        // Only the image call rasterizes, so the tree call never returns
        // Raster.
        DispatchError::Render(_) | DispatchError::Raster(_) => RENDER_ERROR,
    }
}

/// Renders through the versioned dispatch without retaining any caller memory.
///
/// # Safety
/// Non-null inputs must be readable for their declared lengths; strings must
/// be NUL-terminated. `out_json` must be writable and must not alias the inputs.
/// The returned allocation must be released with `avatar_string_free`.
#[no_mangle]
pub unsafe extern "C" fn avatar_render_tree_json(
    genome_ptr: *const u8,
    genome_len: usize,
    type_cstr: *const c_char,
    version: u32,
    mood_cstr: *const c_char,
    out_json: *mut *mut c_char,
) -> i32 {
    boundary(|| {
        if out_json.is_null() {
            return INVALID_ARGUMENT;
        }
        *out_json = ptr::null_mut();
        if genome_ptr.is_null() || type_cstr.is_null() || mood_cstr.is_null() {
            return INVALID_ARGUMENT;
        }
        // No length check here. Dispatch checks type, then version, then
        // the length THAT TYPE requires, and that order is what lets a
        // client draw nothing for a type it cannot depict while reporting a
        // malformed row. A fixed length here would refuse every genome of a
        // newer, differently sized type as corrupt.
        let Ok(avatar_type) = CStr::from_ptr(type_cstr).to_str() else {
            return UNKNOWN_TYPE;
        };
        let Some(mood) = parse_mood(CStr::from_ptr(mood_cstr)) else {
            return UNKNOWN_MOOD;
        };
        let bytes = std::slice::from_raw_parts(genome_ptr, genome_len);
        let tree = match render_tree_for_bytes(bytes, avatar_type, version, mood) {
            Ok(tree) => tree,
            Err(error) => return dispatch_status(&error),
        };
        let Ok(json) = CString::new(serialize_tree_json(&tree)) else {
            return RENDER_ERROR;
        };
        *out_json = json.into_raw();
        OK
    })
}

/// Releases a string allocated by this library; null is a no-op.
///
/// # Safety
/// `ptr` must be null or a still-live allocation returned by
/// `avatar_render_tree_json`, and must not be freed more than once.
#[no_mangle]
pub unsafe extern "C" fn avatar_string_free(ptr: *mut c_char) {
    // Reconstructing a valid CString cannot panic; keeping the boundary here
    // also prevents future cleanup changes from unwinding into a C caller.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !ptr.is_null() {
            drop(CString::from_raw(ptr));
        }
    }));
}

/// Draws a stored avatar as a finished square RGBA image through the
/// versioned dispatch, without retaining any caller memory.
///
/// `drop_ground_shadow` and `straight_alpha` must each be 0 or 1. Any other
/// value, a null argument or a `size_px` outside 1..=2,048 returns
/// `INVALID_ARGUMENT`. The size is checked after the type, version and
/// genome length, as `avatar::render_image` checks it, so a stored avatar
/// whose type, version or genome length this build refuses is reported as
/// such whatever size was asked for.
///
/// # Safety
/// Non-null inputs must be readable for their declared lengths; strings must
/// be NUL-terminated. `out_pixels` and `out_len` must be writable and must
/// not alias each other or the inputs. The returned allocation must be
/// released with `avatar_image_free`, passing the length returned with it.
#[no_mangle]
pub unsafe extern "C" fn avatar_render_image(
    genome_ptr: *const u8,
    genome_len: usize,
    type_cstr: *const c_char,
    version: u32,
    mood_cstr: *const c_char,
    size_px: u32,
    drop_ground_shadow: u32,
    straight_alpha: u32,
    out_pixels: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    boundary(|| {
        // Clear every output the caller gave before anything can fail. The
        // outputs are written again only once the image exists, so every
        // failure, a contained panic included, leaves them null and 0.
        if !out_pixels.is_null() {
            *out_pixels = ptr::null_mut();
        }
        if !out_len.is_null() {
            *out_len = 0;
        }
        if out_pixels.is_null() || out_len.is_null() {
            return INVALID_ARGUMENT;
        }
        if genome_ptr.is_null() || type_cstr.is_null() || mood_cstr.is_null() {
            return INVALID_ARGUMENT;
        }
        let ground_shadow = match drop_ground_shadow {
            0 => GroundShadow::Keep,
            1 => GroundShadow::Drop,
            _ => return INVALID_ARGUMENT,
        };
        let alpha = match straight_alpha {
            0 => Alpha::Premultiplied,
            1 => Alpha::Straight,
            _ => return INVALID_ARGUMENT,
        };
        // As in the tree call, no length or size check happens here:
        // dispatch checks type, then version, then length, then size.
        let Ok(avatar_type) = CStr::from_ptr(type_cstr).to_str() else {
            return UNKNOWN_TYPE;
        };
        let Some(mood) = parse_mood(CStr::from_ptr(mood_cstr)) else {
            return UNKNOWN_MOOD;
        };
        let bytes = std::slice::from_raw_parts(genome_ptr, genome_len);
        let options = ImageOptions {
            ground_shadow,
            alpha,
        };
        let image = match render_image(bytes, avatar_type, version, mood, size_px, &options) {
            Ok(image) => image,
            Err(error) => return dispatch_status(&error),
        };
        // A boxed slice's allocation is exactly its length, so the pointer
        // and length handed out are all avatar_image_free needs to rebuild
        // it. Each call boxes a new image, so no later call can touch it.
        let pixels = image.pixels.into_boxed_slice();
        let len = pixels.len();
        *out_pixels = Box::into_raw(pixels).cast::<u8>();
        *out_len = len;
        OK
    })
}

/// Releases pixels returned by `avatar_render_image`; null is a no-op.
///
/// # Safety
/// `pixels` must be null, or a still-live allocation returned by
/// `avatar_render_image` with `len` exactly the length returned with it, and
/// must not be freed more than once.
#[no_mangle]
pub unsafe extern "C" fn avatar_image_free(pixels: *mut u8, len: usize) {
    // Rebuilding the boxed slice cannot panic; the boundary keeps any future
    // cleanup change from unwinding into a C caller.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !pixels.is_null() {
            drop(Box::from_raw(ptr::slice_from_raw_parts_mut(pixels, len)));
        }
    }));
}

/// Writes the colour that identifies a stored avatar, computed from its
/// genome as `avatar::identity_colour` computes it, to `out_r`, `out_g` and
/// `out_b`. Nothing is allocated, so there is nothing to free.
///
/// A null argument returns `INVALID_ARGUMENT`. Then type, version and
/// genome length are checked in that order, as the tree call checks them,
/// with the same statuses.
///
/// # Safety
/// Non-null inputs must be readable for their declared lengths; the type
/// must be NUL-terminated. The three outputs must be writable and must not
/// alias each other or the inputs.
#[no_mangle]
pub unsafe extern "C" fn avatar_identity_colour(
    genome_ptr: *const u8,
    genome_len: usize,
    type_cstr: *const c_char,
    version: u32,
    out_r: *mut u8,
    out_g: *mut u8,
    out_b: *mut u8,
) -> i32 {
    boundary(|| {
        // Clear every output the caller gave before anything can fail. They
        // are written again only once the colour exists, so every failure,
        // a contained panic included, leaves them 0.
        for output in [out_r, out_g, out_b] {
            if !output.is_null() {
                *output = 0;
            }
        }
        if out_r.is_null() || out_g.is_null() || out_b.is_null() {
            return INVALID_ARGUMENT;
        }
        if genome_ptr.is_null() || type_cstr.is_null() {
            return INVALID_ARGUMENT;
        }
        // As in the tree call, no length check happens here: dispatch checks
        // type, then version, then the length that type requires.
        let Ok(avatar_type) = CStr::from_ptr(type_cstr).to_str() else {
            return UNKNOWN_TYPE;
        };
        let bytes = std::slice::from_raw_parts(genome_ptr, genome_len);
        let colour = match identity_colour(bytes, avatar_type, version) {
            Ok(colour) => colour,
            Err(error) => return dispatch_status(&error),
        };
        *out_r = colour.r;
        *out_g = colour.g;
        *out_b = colour.b;
        OK
    })
}

/// One creature type a person can pick, as `avatar_type_info` writes it:
/// an entry of `avatar::types`. Every pointer is static, valid for the life
/// of the process, and must not be freed.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AvatarTypeInfo {
    /// The type string stored with an avatar: NUL-terminated UTF-8.
    pub wire: *const c_char,
    /// The name a person sees: NUL-terminated UTF-8.
    pub label: *const c_char,
    /// The version a new avatar of this type is written at.
    pub current_version: u32,
    /// The `version_count` versions this library draws, oldest first.
    pub versions: *const u32,
    /// How many versions `versions` holds.
    pub version_count: usize,
}

// The size and offsets `include/AvatarCore.h` asserts for the same struct,
// so a layout changed on one side only fails to build.
#[cfg(target_pointer_width = "64")]
const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(size_of::<AvatarTypeInfo>() == 40);
    assert!(offset_of!(AvatarTypeInfo, current_version) == 16);
    assert!(offset_of!(AvatarTypeInfo, versions) == 24);
    assert!(offset_of!(AvatarTypeInfo, version_count) == 32);
};

impl AvatarTypeInfo {
    /// The value written for a failed call: every pointer null, every number 0.
    const EMPTY: Self = Self {
        wire: ptr::null(),
        label: ptr::null(),
        current_version: 0,
        versions: ptr::null(),
        version_count: 0,
    };
}

/// The wire type and label of each entry of `avatar::types`, as C strings
/// made on first use and kept for the life of the process, so the pointers
/// `avatar_type_info` hands out never dangle and never need freeing.
fn type_c_strings() -> &'static [(CString, CString)] {
    static STRINGS: OnceLock<Vec<(CString, CString)>> = OnceLock::new();
    STRINGS.get_or_init(|| {
        types()
            .iter()
            .map(|info| {
                let c_string =
                    |text: &str| CString::new(text).expect("a type name holds no NUL byte");
                (c_string(info.wire), c_string(info.label))
            })
            .collect()
    })
}

/// How many creature types a person can pick: the number of entries
/// `avatar_type_info` accepts.
#[no_mangle]
pub extern "C" fn avatar_type_count() -> usize {
    types().len()
}

/// Writes the creature type at `index` (0 to `avatar_type_count() - 1`, in
/// the order an app shows them) to `out`.
///
/// A null `out` or an `index` past the last type returns
/// `INVALID_ARGUMENT`; after any failure a non-null `out` holds null
/// pointers and zeros.
///
/// # Safety
/// `out` must be null or writable.
#[no_mangle]
pub unsafe extern "C" fn avatar_type_info(index: usize, out: *mut AvatarTypeInfo) -> i32 {
    boundary(|| {
        if out.is_null() {
            return INVALID_ARGUMENT;
        }
        *out = AvatarTypeInfo::EMPTY;
        let (Some(info), Some((wire, label))) = (types().get(index), type_c_strings().get(index))
        else {
            return INVALID_ARGUMENT;
        };
        *out = AvatarTypeInfo {
            wire: wire.as_ptr(),
            label: label.as_ptr(),
            current_version: info.current_version,
            versions: info.versions.as_ptr(),
            version_count: info.versions.len(),
        };
        OK
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(bytes: &[u8], avatar_type: &str, version: u32, mood: &str) -> (i32, *mut c_char) {
        let avatar_type = CString::new(avatar_type).unwrap();
        let mood = CString::new(mood).unwrap();
        let mut output = ptr::dangling_mut();
        let status = unsafe {
            avatar_render_tree_json(
                bytes.as_ptr(),
                bytes.len(),
                avatar_type.as_ptr(),
                version,
                mood.as_ptr(),
                &mut output,
            )
        };
        (status, output)
    }

    #[test]
    fn success_returns_the_existing_canonical_json_for_every_mood() {
        let bytes = [0x5a; 1_024];
        for (name, mood) in [
            ("neutral", Mood::Neutral),
            ("working", Mood::Working),
            ("happy", Mood::Happy),
            ("waiting", Mood::Waiting),
            ("blocked", Mood::Blocked),
            ("sad", Mood::Sad),
            ("sleepy", Mood::Sleepy),
        ] {
            let (status, output) = render(&bytes, avatar::CLASSIC, 2, name);
            assert_eq!(status, OK);
            assert!(!output.is_null());
            let expected = serialize_tree_json(
                &render_tree_for_bytes(&bytes, avatar::CLASSIC, 2, mood).unwrap(),
            );
            unsafe {
                assert_eq!(CStr::from_ptr(output).to_str().unwrap(), expected);
                avatar_string_free(output);
            }
        }
    }

    #[test]
    fn errors_have_distinct_statuses_and_clear_the_output() {
        for (bytes, avatar_type, version, mood, expected) in [
            (&[0; 1_024][..], "unknown", 2, "neutral", UNKNOWN_TYPE),
            (
                &[0; 1_024][..],
                avatar::CLASSIC,
                999,
                "neutral",
                UNKNOWN_VERSION,
            ),
            (
                &[0; 1_023][..],
                avatar::CLASSIC,
                2,
                "neutral",
                GENOME_LENGTH,
            ),
            (&[0; 1_024][..], avatar::CLASSIC, 2, "unknown", UNKNOWN_MOOD),
        ] {
            let (status, output) = render(bytes, avatar_type, version, mood);
            assert_eq!(status, expected);
            assert!(output.is_null());
        }
    }

    #[test]
    fn an_unknown_type_is_reported_as_unknown_whatever_its_genome_length() {
        // A row of a type this build does not implement arrives with that
        // type's own genome size. It must read as "cannot depict" so the
        // client draws nothing, never as "malformed" so the client raises
        // a false corruption report for every such row.
        let newer_type_genome = [0x5a; 16_384];
        let (status, output) = render(&newer_type_genome, "creature.newer", 1, "neutral");
        assert_eq!(status, UNKNOWN_TYPE);
        assert!(output.is_null());

        // The same length under the KNOWN type is still a malformed row.
        let (status, output) = render(&newer_type_genome, avatar::CLASSIC, 2, "neutral");
        assert_eq!(status, GENOME_LENGTH);
        assert!(output.is_null());
    }

    #[test]
    fn null_arguments_are_rejected_and_null_free_is_safe() {
        let mut output = ptr::dangling_mut();
        unsafe {
            assert_eq!(
                avatar_render_tree_json(
                    ptr::null(),
                    1_024,
                    ptr::null(),
                    2,
                    ptr::null(),
                    &mut output
                ),
                INVALID_ARGUMENT
            );
            assert!(output.is_null());
            assert_eq!(
                avatar_render_tree_json(
                    ptr::null(),
                    0,
                    ptr::null(),
                    2,
                    ptr::null(),
                    ptr::null_mut()
                ),
                INVALID_ARGUMENT
            );
            avatar_string_free(ptr::null_mut());
        }
    }

    #[test]
    fn panics_are_contained_as_a_distinct_status() {
        assert_eq!(boundary(|| panic!("boundary probe")), PANIC);
    }

    #[test]
    fn concurrent_calls_own_independent_strings() {
        let expected: Vec<_> = (0..8)
            .map(|seed| {
                let (status, output) = render(&[seed; 1_024], avatar::CLASSIC, 2, "happy");
                assert_eq!(status, OK);
                assert!(!output.is_null());
                unsafe {
                    let bytes = CStr::from_ptr(output).to_bytes().to_vec();
                    avatar_string_free(output);
                    bytes
                }
            })
            .collect();
        let outputs = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|seed| {
                    scope.spawn(move || {
                        let (status, output) = render(&[seed; 1_024], avatar::CLASSIC, 2, "happy");
                        assert_eq!(status, OK);
                        assert!(!output.is_null());
                        // Transfer ownership across the join without copying or
                        // releasing the allocation returned by the FFI.
                        unsafe { CString::from_raw(output) }
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().unwrap())
                .collect::<Vec<_>>()
        });
        for (index, (output, expected)) in outputs.iter().zip(&expected).enumerate() {
            assert_eq!(output.to_bytes(), expected);
            for other in &outputs[..index] {
                assert_ne!(output.as_ptr(), other.as_ptr());
            }
        }
        for output in outputs {
            unsafe { avatar_string_free(output.into_raw()) };
        }
    }

    const MOODS: [(&str, Mood); 7] = [
        ("neutral", Mood::Neutral),
        ("working", Mood::Working),
        ("happy", Mood::Happy),
        ("waiting", Mood::Waiting),
        ("blocked", Mood::Blocked),
        ("sad", Mood::Sad),
        ("sleepy", Mood::Sleepy),
    ];

    /// A length no successful image has, so a test can see that a failed
    /// call reset `out_len` to 0.
    const UNSET_LEN: usize = usize::MAX;

    /// Calls `avatar_render_image` with both outputs set to values a cleared
    /// output never holds, and returns the status and both outputs.
    fn render_image_raw(
        bytes: &[u8],
        avatar_type: &str,
        version: u32,
        mood: &str,
        size_px: u32,
        drop_ground_shadow: u32,
        straight_alpha: u32,
    ) -> (i32, *mut u8, usize) {
        let avatar_type = CString::new(avatar_type).unwrap();
        let mood = CString::new(mood).unwrap();
        let mut pixels = ptr::dangling_mut();
        let mut len = UNSET_LEN;
        let status = unsafe {
            avatar_render_image(
                bytes.as_ptr(),
                bytes.len(),
                avatar_type.as_ptr(),
                version,
                mood.as_ptr(),
                size_px,
                drop_ground_shadow,
                straight_alpha,
                &mut pixels,
                &mut len,
            )
        };
        (status, pixels, len)
    }

    /// Copies an image out of the core's allocation, then frees it.
    fn take_pixels(pixels: *mut u8, len: usize) -> Vec<u8> {
        assert!(!pixels.is_null());
        unsafe {
            let copy = std::slice::from_raw_parts(pixels, len).to_vec();
            avatar_image_free(pixels, len);
            copy
        }
    }

    fn first_difference(actual: &[u8], expected: &[u8]) -> Option<usize> {
        if actual.len() != expected.len() {
            return Some(actual.len().min(expected.len()));
        }
        actual.iter().zip(expected).position(|(a, b)| a != b)
    }

    fn vectors_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors")
    }

    /// The cells of the golden image matrix, `vectors/image/manifest.json`,
    /// each as a map from field name to value.
    ///
    /// Each cell is a flat object whose values are strings and integers
    /// without commas, colons or braces, so splitting on those characters
    /// reads it without a JSON dependency. Every cell must have exactly the
    /// known fields, so a change to the format fails here instead of being
    /// misread.
    fn golden_cells() -> Vec<std::collections::BTreeMap<String, String>> {
        const FIELDS: [&str; 10] = [
            "alpha",
            "file",
            "genome",
            "genome_hex",
            "ground_shadow",
            "mood",
            "size_px",
            "tree",
            "type",
            "version",
        ];
        let manifest = std::fs::read_to_string(vectors_root().join("image/manifest.json"))
            .expect("vectors/image/manifest.json is readable");
        let (_, entries) = manifest
            .split_once("\"entries\"")
            .expect("the manifest lists entries");
        entries
            .split('{')
            .skip(1)
            .map(|object| {
                let (fields, _) = object.split_once('}').expect("each entry is closed");
                let cell: std::collections::BTreeMap<String, String> = fields
                    .split(',')
                    .map(|field| {
                        let (key, value) = field.split_once(':').expect("a field is key: value");
                        let unquote = |text: &str| text.trim().trim_matches('"').to_owned();
                        (unquote(key), unquote(value))
                    })
                    .collect();
                assert_eq!(cell.keys().collect::<Vec<_>>(), FIELDS, "{fields}");
                cell
            })
            .collect()
    }

    fn read_genome(path: &std::path::Path) -> Vec<u8> {
        let hex = std::fs::read_to_string(path).expect("the genome file is readable");
        let hex = hex.trim().as_bytes();
        assert_eq!(hex.len() % 2, 0, "{}", path.display());
        hex.chunks(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    #[test]
    fn every_golden_image_cell_returns_the_pixels_render_image_draws() {
        // avatar-vectors pins avatar::render_image to the committed PNGs for
        // every cell, so equal bytes here mean the C call draws the golden
        // images too.
        let cells = golden_cells();
        let mut flags_seen = std::collections::BTreeSet::new();
        let mut types_seen = std::collections::BTreeSet::new();
        for cell in &cells {
            let label = &cell["file"];
            let genome = read_genome(&vectors_root().join(&cell["genome_hex"]));
            let version: u32 = cell["version"].parse().unwrap();
            let size_px: u32 = cell["size_px"].parse().unwrap();
            let (drop_ground_shadow, ground_shadow) = match cell["ground_shadow"].as_str() {
                "keep" => (0, GroundShadow::Keep),
                "drop" => (1, GroundShadow::Drop),
                other => panic!("{label}: unknown ground_shadow {other}"),
            };
            let (straight_alpha, alpha) = match cell["alpha"].as_str() {
                "premultiplied" => (0, Alpha::Premultiplied),
                "straight" => (1, Alpha::Straight),
                other => panic!("{label}: unknown alpha {other}"),
            };
            let (_, mood) = MOODS
                .into_iter()
                .find(|(name, _)| *name == cell["mood"])
                .unwrap_or_else(|| panic!("{label}: unknown mood"));
            let options = ImageOptions {
                ground_shadow,
                alpha,
            };
            let expected = render_image(&genome, &cell["type"], version, mood, size_px, &options)
                .unwrap_or_else(|error| panic!("{label}: {error}"));

            let (status, pixels, len) = render_image_raw(
                &genome,
                &cell["type"],
                version,
                &cell["mood"],
                size_px,
                drop_ground_shadow,
                straight_alpha,
            );
            assert_eq!(status, OK, "{label}");
            assert_eq!(len, size_px as usize * size_px as usize * 4, "{label}");
            let actual = take_pixels(pixels, len);
            if let Some(offset) = first_difference(&actual, &expected.pixels) {
                panic!("{label}: the C image differs from render_image at byte {offset}");
            }
            flags_seen.insert((drop_ground_shadow, straight_alpha));
            types_seen.insert(cell["type"].clone());
        }
        // A swapped or ignored flag passes unless the matrix sets each flag
        // both ways.
        assert_eq!(flags_seen.len(), 4);
        assert!(types_seen.contains(avatar::CLASSIC));
        assert!(types_seen.contains(avatar::WILD));
        println!("the C image call matched {} golden cells", cells.len());
    }

    #[test]
    fn invalid_image_arguments_return_invalid_argument_and_clear_both_outputs() {
        let classic = [0x5a; 1_024];
        for (label, size_px, drop_ground_shadow, straight_alpha) in [
            ("size 0", 0, 0, 0),
            ("size 2,049", 2_049, 0, 0),
            ("size u32::MAX", u32::MAX, 0, 0),
            ("ground shadow flag 2", 256, 2, 0),
            ("alpha flag 2", 256, 0, 2),
        ] {
            let (status, pixels, len) = render_image_raw(
                &classic,
                avatar::CLASSIC,
                2,
                "neutral",
                size_px,
                drop_ground_shadow,
                straight_alpha,
            );
            assert_eq!(status, INVALID_ARGUMENT, "{label}");
            assert!(pixels.is_null(), "{label}");
            assert_eq!(len, 0, "{label}");
        }

        // Either output missing is refused, and the one that was given is
        // still cleared.
        let avatar_type = CString::new(avatar::CLASSIC).unwrap();
        let mood = CString::new("neutral").unwrap();
        let mut pixels = ptr::dangling_mut();
        let mut len = UNSET_LEN;
        unsafe {
            let status = avatar_render_image(
                classic.as_ptr(),
                classic.len(),
                avatar_type.as_ptr(),
                2,
                mood.as_ptr(),
                256,
                0,
                0,
                ptr::null_mut(),
                &mut len,
            );
            assert_eq!(status, INVALID_ARGUMENT);
            assert_eq!(len, 0);

            let status = avatar_render_image(
                classic.as_ptr(),
                classic.len(),
                avatar_type.as_ptr(),
                2,
                mood.as_ptr(),
                256,
                0,
                0,
                &mut pixels,
                ptr::null_mut(),
            );
            assert_eq!(status, INVALID_ARGUMENT);
            assert!(pixels.is_null());

            // Null inputs are refused the same way.
            pixels = ptr::dangling_mut();
            len = UNSET_LEN;
            let status = avatar_render_image(
                ptr::null(),
                1_024,
                ptr::null(),
                2,
                ptr::null(),
                256,
                0,
                0,
                &mut pixels,
                &mut len,
            );
            assert_eq!(status, INVALID_ARGUMENT);
            assert!(pixels.is_null());
            assert_eq!(len, 0);

            avatar_image_free(ptr::null_mut(), 0);
        }
    }

    #[test]
    fn image_sizes_1_and_2_048_are_accepted() {
        let classic = [0x5a; 1_024];
        for size_px in [1, 2_048] {
            let (status, pixels, len) =
                render_image_raw(&classic, avatar::CLASSIC, 2, "neutral", size_px, 0, 0);
            assert_eq!(status, OK, "size {size_px}");
            let expected = size_px as usize * size_px as usize * 4;
            assert_eq!(take_pixels(pixels, len).len(), expected, "size {size_px}");
        }
    }

    #[test]
    fn image_refusals_check_the_row_before_the_size_and_clear_both_outputs() {
        // A stored avatar whose type, version or genome length this build
        // refuses is reported as such, never as a bad size, so each of these
        // asks for a size the call would also refuse.
        for (bytes, avatar_type, version, mood, size_px, expected) in [
            (
                &[0; 16_384][..],
                "creature.newer",
                1,
                "neutral",
                0,
                UNKNOWN_TYPE,
            ),
            (
                &[0; 1_024][..],
                avatar::CLASSIC,
                999,
                "neutral",
                2_049,
                UNKNOWN_VERSION,
            ),
            (
                &[0; 1_023][..],
                avatar::CLASSIC,
                2,
                "neutral",
                0,
                GENOME_LENGTH,
            ),
            (
                &[0; 1_024][..],
                avatar::CLASSIC,
                2,
                "unknown",
                256,
                UNKNOWN_MOOD,
            ),
        ] {
            let (status, pixels, len) =
                render_image_raw(bytes, avatar_type, version, mood, size_px, 0, 0);
            assert_eq!(status, expected, "{avatar_type} {version} {mood} {size_px}");
            assert!(pixels.is_null());
            assert_eq!(len, 0);
        }
    }

    #[test]
    fn a_second_image_call_leaves_the_first_image_intact() {
        let first_genome = [7; 16_384];
        let second_genome = [0x5a; 16_384];
        let expected = render_image(
            &first_genome,
            avatar::WILD,
            2,
            Mood::Happy,
            64,
            &ImageOptions::default(),
        )
        .unwrap()
        .pixels;

        let (status, first, first_len) =
            render_image_raw(&first_genome, avatar::WILD, 2, "happy", 64, 0, 0);
        assert_eq!(status, OK);
        // The second call draws a different creature at a different size
        // with different options while the first image is still held.
        let (status, second, second_len) =
            render_image_raw(&second_genome, avatar::WILD, 2, "sad", 96, 1, 1);
        assert_eq!(status, OK);
        assert_ne!(first, second);

        let first_pixels = take_pixels(first, first_len);
        assert!(first_difference(&first_pixels, &expected).is_none());
        assert_eq!(take_pixels(second, second_len).len(), 96 * 96 * 4);
    }

    /// A value no failed call leaves in an output, so a test can see that a
    /// failure cleared all three.
    const UNSET_CHANNEL: u8 = 0xa5;

    /// Calls `avatar_identity_colour` with every output set to
    /// `UNSET_CHANNEL`, and returns the status and the three outputs.
    fn identity_colour_raw(bytes: &[u8], avatar_type: &CStr, version: u32) -> (i32, [u8; 3]) {
        let mut rgb = [UNSET_CHANNEL; 3];
        let [r, g, b] = &mut rgb;
        let status = unsafe {
            avatar_identity_colour(
                bytes.as_ptr(),
                bytes.len(),
                avatar_type.as_ptr(),
                version,
                r,
                g,
                b,
            )
        };
        (status, rgb)
    }

    /// The genomes committed as `.hex` files in one corpus directory.
    fn corpus_genomes(directory: &str) -> Vec<(String, Vec<u8>)> {
        let directory = vectors_root().join(directory);
        let mut paths: Vec<_> = std::fs::read_dir(&directory)
            .expect("the corpus directory is readable")
            .map(|entry| entry.expect("a directory entry").path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "hex"))
            .collect();
        paths.sort();
        paths
            .into_iter()
            .map(|path| (path.display().to_string(), read_genome(&path)))
            .collect()
    }

    /// The wild reference genomes: those the rows of `vectors/wild/corpus.tsv`
    /// at versions 1 to 3 draw, each once, read from its committed `.hex`
    /// file. The version 4 rows add a derived genome for each version 1
    /// genome, which this test leaves out.
    fn wild_reference_genomes() -> Vec<(String, Vec<u8>)> {
        let directory = vectors_root().join("wild");
        let corpus = std::fs::read_to_string(directory.join("corpus.tsv"))
            .expect("vectors/wild/corpus.tsv is readable");
        let ids: std::collections::BTreeSet<&str> = corpus
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .filter_map(|line| {
                let fields: Vec<&str> = line.split('\t').collect();
                let [id, _moods, version] = fields[..] else {
                    panic!("corpus row is not project_id, moods and version: {line:?}")
                };
                let version: u32 = version.parse().expect("a corpus row's version");
                (version <= 3).then_some(id)
            })
            .collect();
        ids.into_iter()
            .map(|id| {
                let path = directory.join(format!("{id}.hex"));
                (path.display().to_string(), read_genome(&path))
            })
            .collect()
    }

    #[test]
    fn identity_colour_returns_the_dispatch_colour_for_every_corpus_genome() {
        let wild_rows = [
            (avatar::WILD, 1),
            (avatar::WILD, 2),
            (avatar::WILD, 3),
            (avatar::WILD_PLUS, 1),
            (avatar::SPROUTS, 1),
            (avatar::PIXEL_CRITTERS, 1),
            (avatar::KNITTED_TOYS, 1),
            (avatar::SMALL_ROBOTS, 1),
            (avatar::DRAWN_HEADS, 1),
        ];
        let rows = wild_reference_genomes()
            .into_iter()
            .flat_map(|(label, genome)| {
                wild_rows.map(|(avatar_type, version)| {
                    (label.clone(), genome.clone(), avatar_type, version)
                })
            })
            .chain(
                corpus_genomes("dna")
                    .into_iter()
                    .map(|(label, genome)| (label, genome, avatar::CLASSIC, 2)),
            )
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 13 * wild_rows.len() + 22);
        let mut colours = std::collections::BTreeSet::new();
        for (label, genome, avatar_type, version) in rows {
            let expected = avatar::identity_colour(&genome, avatar_type, version)
                .unwrap_or_else(|error| panic!("{label}: {error}"));
            let avatar_type = CString::new(avatar_type).unwrap();
            let (status, rgb) = identity_colour_raw(&genome, &avatar_type, version);
            assert_eq!(status, OK, "{label} as {avatar_type:?}");
            assert_eq!(
                rgb,
                [expected.r, expected.g, expected.b],
                "{label} as {avatar_type:?}"
            );
            colours.insert(rgb);
        }
        // A call that wrote a fixed colour could not match every genome.
        assert!(colours.len() > 1);
    }

    #[test]
    fn identity_colour_refusals_have_distinct_statuses_and_clear_the_outputs() {
        let classic = CString::new(avatar::CLASSIC).unwrap();
        for (bytes, avatar_type, version, expected) in [
            // An unknown type is reported as such whatever its length.
            (&[0; 16_384][..], c"creature.newer", 1, UNKNOWN_TYPE),
            (&[0; 1_024][..], c"creature.newer", 1, UNKNOWN_TYPE),
            // A type name that is not UTF-8 names no known type.
            (&[0; 1_024][..], c"creature.\xffclassic", 2, UNKNOWN_TYPE),
            (&[0; 1_024][..], classic.as_c_str(), 999, UNKNOWN_VERSION),
            (&[0; 16_384][..], classic.as_c_str(), 999, UNKNOWN_VERSION),
            (&[0; 1_023][..], classic.as_c_str(), 2, GENOME_LENGTH),
            (&[0; 16_384][..], classic.as_c_str(), 2, GENOME_LENGTH),
        ] {
            let (status, rgb) = identity_colour_raw(bytes, avatar_type, version);
            assert_eq!(
                status,
                expected,
                "{avatar_type:?} version {version}, {} bytes",
                bytes.len()
            );
            assert_eq!(rgb, [0; 3], "{avatar_type:?} version {version}");
        }

        let genome = [0x5a; 1_024];
        unsafe {
            // Null inputs are refused, and every output given is cleared.
            for (genome_ptr, type_cstr) in [
                (ptr::null(), classic.as_ptr()),
                (genome.as_ptr(), ptr::null()),
            ] {
                let (mut r, mut g, mut b) = (UNSET_CHANNEL, UNSET_CHANNEL, UNSET_CHANNEL);
                let status = avatar_identity_colour(
                    genome_ptr,
                    genome.len(),
                    type_cstr,
                    2,
                    &mut r,
                    &mut g,
                    &mut b,
                );
                assert_eq!(status, INVALID_ARGUMENT);
                assert_eq!([r, g, b], [0; 3]);
            }
            // Any one output missing is refused, and the others are cleared.
            for missing in 0..3 {
                let (mut r, mut g, mut b) = (UNSET_CHANNEL, UNSET_CHANNEL, UNSET_CHANNEL);
                let mut outputs: [*mut u8; 3] = [&mut r, &mut g, &mut b];
                outputs[missing] = ptr::null_mut();
                let status = avatar_identity_colour(
                    genome.as_ptr(),
                    genome.len(),
                    classic.as_ptr(),
                    2,
                    outputs[0],
                    outputs[1],
                    outputs[2],
                );
                assert_eq!(status, INVALID_ARGUMENT, "output {missing} missing");
                let mut cleared = [r, g, b];
                cleared[missing] = 0;
                assert_eq!(cleared, [0; 3], "output {missing} missing");
            }
        }
    }

    /// Calls `avatar_type_info` with `out` set to values no written entry
    /// holds, and returns the status and what the call left in `out`.
    fn type_info_raw(index: usize) -> (i32, AvatarTypeInfo) {
        let mut out = AvatarTypeInfo {
            wire: ptr::dangling(),
            label: ptr::dangling(),
            current_version: u32::MAX,
            versions: ptr::dangling(),
            version_count: usize::MAX,
        };
        let status = unsafe { avatar_type_info(index, &mut out) };
        (status, out)
    }

    #[test]
    fn type_info_returns_every_entry_of_the_rust_list_in_order() {
        assert_eq!(avatar_type_count(), types().len());
        let genome = [0x5a; 16_384];
        for (index, info) in types().iter().enumerate() {
            let (status, out) = type_info_raw(index);
            assert_eq!(status, OK, "entry {index}");
            let (wire, label, versions) = unsafe {
                (
                    CStr::from_ptr(out.wire).to_str().unwrap(),
                    CStr::from_ptr(out.label).to_str().unwrap(),
                    std::slice::from_raw_parts(out.versions, out.version_count),
                )
            };
            assert_eq!(wire, info.wire, "entry {index}");
            assert_eq!(label, info.label, "entry {index}");
            assert_eq!(out.current_version, info.current_version, "entry {index}");
            assert_eq!(versions, info.versions, "entry {index}");

            // The strings are static: a second call hands out the same ones.
            let (_, again) = type_info_raw(index);
            assert_eq!((again.wire, again.label), (out.wire, out.label));

            // Every listed version draws through the C tree call.
            for &version in versions {
                let (status, json) = render(&genome, wire, version, "neutral");
                assert_eq!(status, OK, "{wire} version {version}");
                unsafe { avatar_string_free(json) };
            }
        }
    }

    #[test]
    fn type_info_refuses_an_index_past_the_last_type_and_a_null_output() {
        let count = avatar_type_count();
        for index in [count, count + 1, usize::MAX] {
            let (status, out) = type_info_raw(index);
            assert_eq!(status, INVALID_ARGUMENT, "index {index}");
            assert!(out.wire.is_null(), "index {index}");
            assert!(out.label.is_null(), "index {index}");
            assert!(out.versions.is_null(), "index {index}");
            assert_eq!(out.current_version, 0, "index {index}");
            assert_eq!(out.version_count, 0, "index {index}");
        }
        assert_eq!(
            unsafe { avatar_type_info(0, ptr::null_mut()) },
            INVALID_ARGUMENT
        );
    }
}
