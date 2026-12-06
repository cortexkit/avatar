//! What crosses the boundary as C structs, how the stage's values become
//! them, and the free functions that take back what was handed out.

use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;

use avatar_3d::motion::Rest;
use avatar_3d_stage::ANCHOR_NAMES;
use avatar_3d_stage::{
    CommandKind, Event, FrameStats, LayerSettings, MemoryReport, PictureMargins, ScreenAnchor,
    Series, SkipReason,
};

use crate::quietly;
use crate::values::{REST_ASLEEP, REST_AWAKE};

/// `AVATAR_EVENT_*`: what an [`AvatarEvent`] reports.
pub(crate) const EVENT_READY: u32 = 1;
pub(crate) const EVENT_SKIPPED: u32 = 2;
pub(crate) const EVENT_COMMAND_DROPPED: u32 = 3;
pub(crate) const EVENT_OVERFLOW: u32 = 4;
pub(crate) const EVENT_SETTLED: u32 = 5;

/// `AVATAR_SKIP_*`: why a row of `avatar_stage_set_creatures` was skipped.
pub(crate) const SKIP_UNKNOWN_TYPE: u32 = 1;
pub(crate) const SKIP_UNKNOWN_VERSION: u32 = 2;
pub(crate) const SKIP_GENOME_LENGTH: u32 = 3;
pub(crate) const SKIP_DUPLICATE_KEY: u32 = 4;

/// `AVATAR_COMMAND_*`: which command was dropped.
pub(crate) const COMMAND_SET_STATE: u32 = 1;
pub(crate) const COMMAND_PLAY: u32 = 2;
pub(crate) const COMMAND_SETTLE: u32 = 3;

/// One row of `avatar_stage_set_creatures`, as the caller passes it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AvatarCreatureSpec {
    /// The creature's key: NUL-terminated UTF-8.
    pub key: *const c_char,
    /// `genome_len` bytes; NULL only when `genome_len` is 0.
    pub genome: *const u8,
    /// The genome's length in bytes.
    pub genome_len: usize,
    /// The stored creature type: NUL-terminated UTF-8.
    pub r#type: *const c_char,
    /// The stored version of that type.
    pub version: u32,
}

/// A named point of a drawn creature, on screen, as
/// `avatar_stage_anchors` returns it.
#[repr(C)]
#[derive(Debug)]
pub struct AvatarAnchor {
    /// The creature's key, owned with the array.
    pub key: *mut c_char,
    /// One of the stage's anchor names; static.
    pub name: *const c_char,
    /// View points from the left edge.
    pub x: f32,
    /// View points down from the top edge.
    pub y: f32,
    /// 1 in front of the camera and inside the view, else 0.
    pub visible: u8,
}

/// An event as `avatar_stage_events` returns it. Fields its kind does not
/// use are NULL or 0.
#[repr(C)]
#[derive(Debug)]
pub struct AvatarEvent {
    /// `AVATAR_EVENT_*`.
    pub kind: u32,
    /// The creature's key, owned with the array; NULL for an overflow.
    pub key: *mut c_char,
    /// `AVATAR_SKIP_*`, for a skipped row.
    pub reason: u32,
    /// `AVATAR_COMMAND_*`, for a dropped command.
    pub command: u32,
    /// How many events an overflow dropped, at most `u32::MAX`.
    pub dropped: u32,
    /// `AVATAR_REST_*`, for a settled robot; 0 otherwise. It sits where
    /// the struct had padding, so every other field keeps its place.
    pub rest: u32,
    /// The `target_time` of the frame the event belongs to; 0 for an
    /// overflow.
    pub time: f64,
}

/// What `avatar_stage_frame_stats` fills: each timing series as a count
/// and its p50, p99 and largest sample in microseconds rounded to the
/// nearest (0 when the count is 0), and the stage's counters. The acquire
/// series was added after the counters, at the end, so every field before
/// it keeps its place.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AvatarFrameStats {
    pub cpu_count: u32,
    pub cpu_p50_us: u64,
    pub cpu_p99_us: u64,
    pub cpu_max_us: u64,
    /// 1 when the device has timestamp queries and at least one GPU time
    /// has arrived; otherwise 0, with the GPU count and times 0.
    pub gpu_valid: u8,
    pub gpu_count: u32,
    pub gpu_p50_us: u64,
    pub gpu_p99_us: u64,
    pub gpu_max_us: u64,
    pub readback_count: u32,
    pub readback_p50_us: u64,
    pub readback_p99_us: u64,
    pub readback_max_us: u64,
    pub frames_dropped: u64,
    pub held_face_commands: u64,
    pub late_face_switches: u64,
    pub gpu_memory_bytes: u64,
    /// The wait for each surface frame's drawable, which `cpu` leaves out.
    pub acquire_count: u32,
    pub acquire_p50_us: u64,
    pub acquire_p99_us: u64,
    pub acquire_max_us: u64,
}

/// What `avatar_stage_memory_report` fills: each figure of
/// [`MemoryReport`] in bytes, its value now then its peak.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AvatarMemoryReport {
    pub layers_bytes: u64,
    pub layers_peak_bytes: u64,
    pub resident_layers_bytes: u64,
    pub resident_layers_peak_bytes: u64,
    pub targets_bytes: u64,
    pub targets_peak_bytes: u64,
    pub meshes_bytes: u64,
    pub meshes_peak_bytes: u64,
    pub cpu_pixels_bytes: u64,
    pub cpu_pixels_peak_bytes: u64,
    pub cpu_robot_pixels_bytes: u64,
    pub cpu_robot_pixels_peak_bytes: u64,
    pub cpu_stage_pixels_bytes: u64,
    pub cpu_stage_pixels_peak_bytes: u64,
    pub cpu_worker_pixels_bytes: u64,
    pub cpu_worker_pixels_peak_bytes: u64,
}

/// Where the host shows a creature's 2D picture in the stage view, as
/// `avatar_stage_set_picture` takes it: view points from the view's
/// top-left corner.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AvatarPictureSquare {
    /// The square's left edge, in view points from the view's left edge.
    pub x: f64,
    /// The square's top edge, in view points down from the view's top.
    pub y: f64,
    /// The square's edge in view points.
    pub edge: f64,
}

/// How far a creature reaches beyond its picture's square when fitted to
/// it, as `avatar_stage_picture_margins` fills it: each side a share of the
/// square's edge, 0 or more.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AvatarPictureMargins {
    pub top: f64,
    pub left: f64,
    pub right: f64,
    pub bottom: f64,
}

impl From<PictureMargins> for AvatarPictureMargins {
    fn from(m: PictureMargins) -> Self {
        Self {
            top: m.top,
            left: m.left,
            right: m.right,
            bottom: m.bottom,
        }
    }
}

/// What `avatar_stage_layer_settings` fills: the properties the host sets
/// on a layer stage's `CAMetalLayer`, each named after its property, with
/// the flags as 1 or 0.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvatarLayerSettings {
    /// `device`: the stage's `id<MTLDevice>`, held by the stage.
    pub device: *mut c_void,
    /// `colorspace`: a `CGColorSpaceRef`, or NULL for nil.
    pub colorspace: *mut c_void,
    /// `pixelFormat`: an `MTLPixelFormat` raw value.
    pub pixel_format: u64,
    /// `maximumDrawableCount`.
    pub maximum_drawable_count: u64,
    /// `opaque`.
    pub opaque: u8,
    /// `framebufferOnly`.
    pub framebuffer_only: u8,
    /// `allowsNextDrawableTimeout`.
    pub allows_next_drawable_timeout: u8,
}

impl Default for AvatarLayerSettings {
    /// Every field NULL or 0, as an output is cleared before a call can
    /// fail.
    fn default() -> Self {
        Self {
            device: ptr::null_mut(),
            colorspace: ptr::null_mut(),
            pixel_format: 0,
            maximum_drawable_count: 0,
            opaque: 0,
            framebuffer_only: 0,
            allows_next_drawable_timeout: 0,
        }
    }
}

impl From<&LayerSettings> for AvatarLayerSettings {
    fn from(settings: &LayerSettings) -> Self {
        Self {
            device: settings.device,
            colorspace: settings.colorspace,
            pixel_format: settings.pixel_format,
            maximum_drawable_count: settings.maximum_drawable_count,
            opaque: u8::from(settings.opaque),
            framebuffer_only: u8::from(settings.framebuffer_only),
            allows_next_drawable_timeout: u8::from(settings.allows_next_drawable_timeout),
        }
    }
}

// The sizes and offsets `include/AvatarStage.h` asserts for the same
// structs, so a layout changed on one side only fails to build.
#[cfg(target_pointer_width = "64")]
const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(size_of::<AvatarCreatureSpec>() == 40);
    assert!(size_of::<AvatarAnchor>() == 32);
    assert!(size_of::<AvatarEvent>() == 40);
    assert!(offset_of!(AvatarEvent, rest) == 28);
    assert!(offset_of!(AvatarEvent, time) == 32);
    assert!(size_of::<AvatarFrameStats>() == 160);
    assert!(offset_of!(AvatarFrameStats, gpu_memory_bytes) == 120);
    assert!(offset_of!(AvatarFrameStats, acquire_count) == 128);
    assert!(offset_of!(AvatarFrameStats, acquire_max_us) == 152);
    assert!(size_of::<AvatarMemoryReport>() == 128);
    assert!(offset_of!(AvatarMemoryReport, cpu_worker_pixels_peak_bytes) == 120);
    assert!(size_of::<AvatarPictureSquare>() == 24);
    assert!(offset_of!(AvatarPictureSquare, edge) == 16);
    assert!(size_of::<AvatarPictureMargins>() == 32);
    assert!(offset_of!(AvatarPictureMargins, bottom) == 24);
    assert!(size_of::<AvatarLayerSettings>() == 40);
    assert!(offset_of!(AvatarLayerSettings, pixel_format) == 16);
    assert!(offset_of!(AvatarLayerSettings, opaque) == 32);
    assert!(offset_of!(AvatarLayerSettings, allows_next_drawable_timeout) == 34);
};

/// The stage's anchor names as static C strings, in [`ANCHOR_NAMES`]'
/// order, so an [`AvatarAnchor`] can point at its name without owning it.
pub(crate) const ANCHOR_C_NAMES: [&CStr; ANCHOR_NAMES.len()] = [c"headTop", c"face", c"ground"];

/// A key as a C string. Every key reached the stage through this
/// boundary as a C string, so none holds a NUL.
fn c_key(key: &str) -> CString {
    CString::new(key).expect("keys come from C strings, which hold no NUL")
}

/// Hands out `items` as a boxed slice: NULL and 0 when empty.
fn into_raw_array<T>(items: Vec<T>) -> (*mut T, usize) {
    if items.is_empty() {
        return (ptr::null_mut(), 0);
    }
    let items = items.into_boxed_slice();
    let len = items.len();
    (Box::into_raw(items).cast::<T>(), len)
}

/// Takes back an array [`into_raw_array`] handed out.
///
/// # Safety
/// `items` must be non-NULL, from [`into_raw_array`] with exactly `len`,
/// and not taken back before.
unsafe fn from_raw_array<T>(items: *mut T, len: usize) -> Box<[T]> {
    // SAFETY: a boxed slice of `len` items, by the caller's contract.
    unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(items, len)) }
}

/// Hands out a frame's anchors.
pub(crate) fn anchor_array(anchors: &[ScreenAnchor]) -> (*mut AvatarAnchor, usize) {
    // Every key and name is worked out before any key is handed out, so a
    // panic here leaks nothing.
    let rows: Vec<(CString, &'static CStr, &ScreenAnchor)> = anchors
        .iter()
        .map(|anchor| {
            let index = ANCHOR_NAMES
                .iter()
                .position(|name| *name == anchor.name)
                .expect("the stage names anchors from ANCHOR_NAMES");
            (c_key(&anchor.key), ANCHOR_C_NAMES[index], anchor)
        })
        .collect();
    into_raw_array(
        rows.into_iter()
            .map(|(key, name, anchor)| AvatarAnchor {
                key: key.into_raw(),
                name: name.as_ptr(),
                x: anchor.x as f32,
                y: anchor.y as f32,
                visible: u8::from(anchor.visible),
            })
            .collect(),
    )
}

/// One event's fields as C reads them, its key not yet handed out.
struct Row {
    kind: u32,
    key: Option<CString>,
    reason: u32,
    command: u32,
    dropped: u32,
    rest: u32,
    time: f64,
}

impl Row {
    /// A row of `kind` for `key` at `time`, its other fields 0.
    fn new(kind: u32, key: Option<&str>, time: f64) -> Self {
        Self {
            kind,
            key: key.map(c_key),
            reason: 0,
            command: 0,
            dropped: 0,
            rest: 0,
            time,
        }
    }
}

/// An event as C reads it, with its key not yet handed out; `None` for an
/// event kind this boundary does not know, which is left out rather than
/// reported as another kind.
fn event_row(event: &Event) -> Option<Row> {
    Some(match event {
        Event::Ready { key, time } => Row::new(EVENT_READY, Some(key), *time),
        Event::Skipped { key, reason, time } => Row {
            reason: match reason {
                SkipReason::UnknownType => SKIP_UNKNOWN_TYPE,
                SkipReason::UnknownVersion => SKIP_UNKNOWN_VERSION,
                SkipReason::GenomeLength => SKIP_GENOME_LENGTH,
                SkipReason::DuplicateKey => SKIP_DUPLICATE_KEY,
            },
            ..Row::new(EVENT_SKIPPED, Some(key), *time)
        },
        Event::CommandDropped { key, command, time } => Row {
            command: match command {
                CommandKind::SetState => COMMAND_SET_STATE,
                CommandKind::Play => COMMAND_PLAY,
                CommandKind::Settle => COMMAND_SETTLE,
            },
            ..Row::new(EVENT_COMMAND_DROPPED, Some(key), *time)
        },
        Event::Overflow { dropped } => Row {
            dropped: u32::try_from(*dropped).unwrap_or(u32::MAX),
            ..Row::new(EVENT_OVERFLOW, None, 0.0)
        },
        Event::Settled { key, rest, time } => Row {
            rest: match rest {
                Rest::Awake => REST_AWAKE,
                Rest::Asleep => REST_ASLEEP,
                _ => return None,
            },
            ..Row::new(EVENT_SETTLED, Some(key), *time)
        },
        _ => return None,
    })
}

/// Hands out drained events, in order.
pub(crate) fn event_array(events: &[Event]) -> (*mut AvatarEvent, usize) {
    // Every key is made before any is handed out, so a panic here leaks
    // nothing.
    let rows: Vec<Row> = events.iter().filter_map(event_row).collect();
    into_raw_array(
        rows.into_iter()
            .map(|row| AvatarEvent {
                kind: row.kind,
                key: row.key.map_or(ptr::null_mut(), CString::into_raw),
                reason: row.reason,
                command: row.command,
                dropped: row.dropped,
                rest: row.rest,
                time: row.time,
            })
            .collect(),
    )
}

/// Seconds as whole microseconds, rounded to the nearest.
fn micros(seconds: f64) -> u64 {
    // `as` saturates, so a negative or NaN time reads 0.
    (seconds * 1e6).round() as u64
}

/// A series as its count, p50, p99 and largest sample in microseconds; all
/// 0 without samples.
fn series(series: &Series) -> (u32, u64, u64, u64) {
    match series.times {
        Some(times) if series.count > 0 => (
            u32::try_from(series.count).unwrap_or(u32::MAX),
            micros(times.p50),
            micros(times.p99),
            micros(times.max),
        ),
        _ => (0, 0, 0, 0),
    }
}

impl From<&FrameStats> for AvatarFrameStats {
    fn from(stats: &FrameStats) -> Self {
        let (cpu_count, cpu_p50_us, cpu_p99_us, cpu_max_us) = series(&stats.cpu);
        // GPU times count only from a device that has timestamp queries.
        let gpu = if stats.gpu_timestamps {
            series(&stats.gpu)
        } else {
            (0, 0, 0, 0)
        };
        let (gpu_count, gpu_p50_us, gpu_p99_us, gpu_max_us) = gpu;
        let (readback_count, readback_p50_us, readback_p99_us, readback_max_us) =
            series(&stats.readback);
        let (acquire_count, acquire_p50_us, acquire_p99_us, acquire_max_us) =
            series(&stats.acquire);
        Self {
            cpu_count,
            cpu_p50_us,
            cpu_p99_us,
            cpu_max_us,
            gpu_valid: u8::from(gpu_count > 0),
            gpu_count,
            gpu_p50_us,
            gpu_p99_us,
            gpu_max_us,
            readback_count,
            readback_p50_us,
            readback_p99_us,
            readback_max_us,
            frames_dropped: stats.frames_dropped,
            held_face_commands: stats.held_face_commands,
            late_face_switches: stats.late_face_switches,
            gpu_memory_bytes: stats.gpu_memory_bytes,
            acquire_count,
            acquire_p50_us,
            acquire_p99_us,
            acquire_max_us,
        }
    }
}

impl From<&MemoryReport> for AvatarMemoryReport {
    fn from(report: &MemoryReport) -> Self {
        Self {
            layers_bytes: report.layers.current,
            layers_peak_bytes: report.layers.peak,
            resident_layers_bytes: report.resident_layers.current,
            resident_layers_peak_bytes: report.resident_layers.peak,
            targets_bytes: report.targets.current,
            targets_peak_bytes: report.targets.peak,
            meshes_bytes: report.meshes.current,
            meshes_peak_bytes: report.meshes.peak,
            cpu_pixels_bytes: report.cpu_pixels.current,
            cpu_pixels_peak_bytes: report.cpu_pixels.peak,
            cpu_robot_pixels_bytes: report.cpu_robot_pixels.current,
            cpu_robot_pixels_peak_bytes: report.cpu_robot_pixels.peak,
            cpu_stage_pixels_bytes: report.cpu_stage_pixels.current,
            cpu_stage_pixels_peak_bytes: report.cpu_stage_pixels.peak,
            cpu_worker_pixels_bytes: report.cpu_worker_pixels.current,
            cpu_worker_pixels_peak_bytes: report.cpu_worker_pixels.peak,
        }
    }
}

/// Frees a string this library returned: a key from `avatar_stage_tap` or
/// a message from `avatar_stage_last_error`; NULL is a no-op.
///
/// # Safety
/// `key` must be NULL, or a string one of those calls returned and not
/// freed before.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_string_free(key: *mut c_char) {
    quietly(|| {
        if !key.is_null() {
            // SAFETY: a CString this library handed out, by the contract.
            drop(unsafe { CString::from_raw(key) });
        }
    });
}

/// Frees anchors returned by `avatar_stage_anchors`, keys included; NULL is
/// a no-op.
///
/// # Safety
/// `anchors` must be NULL, or an array `avatar_stage_anchors` returned with
/// exactly `count`, not freed before.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_anchors_free(anchors: *mut AvatarAnchor, count: usize) {
    quietly(|| {
        if anchors.is_null() {
            return;
        }
        // SAFETY: an array this library handed out, by the contract.
        for anchor in unsafe { from_raw_array(anchors, count) }.iter() {
            if !anchor.key.is_null() {
                // SAFETY: each key is a CString handed out with the array.
                drop(unsafe { CString::from_raw(anchor.key) });
            }
        }
    });
}

/// Frees events returned by `avatar_stage_events`, keys included; NULL is a
/// no-op.
///
/// # Safety
/// `events` must be NULL, or an array `avatar_stage_events` returned with
/// exactly `count`, not freed before.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_events_free(events: *mut AvatarEvent, count: usize) {
    quietly(|| {
        if events.is_null() {
            return;
        }
        // SAFETY: an array this library handed out, by the contract.
        for event in unsafe { from_raw_array(events, count) }.iter() {
            if !event.key.is_null() {
                // SAFETY: each key is a CString handed out with the array.
                drop(unsafe { CString::from_raw(event.key) });
            }
        }
    });
}

/// Frees pixels returned by `avatar_stage_render_image`; NULL is a no-op.
///
/// # Safety
/// `pixels` must be NULL, or pixels `avatar_stage_render_image` returned
/// with exactly `len`, not freed before.
#[no_mangle]
pub unsafe extern "C" fn avatar_stage_image_free(pixels: *mut u8, len: usize) {
    quietly(|| {
        if !pixels.is_null() {
            // SAFETY: a boxed slice this library handed out, by the contract.
            drop(unsafe { from_raw_array(pixels, len) });
        }
    });
}

/// Hands out an image's pixels as `avatar_stage_image_free` takes them
/// back: a boxed slice, whose allocation is exactly its length. NULL and 0
/// for no pixels.
pub(crate) fn pixel_array(pixels: Vec<u8>) -> (*mut u8, usize) {
    into_raw_array(pixels)
}
