//! A stage over the fake renderer behind a C handle, and helpers that call
//! the C API and copy what it returns into Rust values, freeing each
//! output with its free function.

use std::ffi::{c_char, CStr, CString};
use std::ptr;
use std::sync::Arc;

use avatar_3d_stage::fake::{FakeControl, FakeRenderer};
use avatar_3d_stage::{BuildMode, CreatureBuilder, Stage, StageOptions, Target};

use crate::outputs::{AvatarAnchor, AvatarCreatureSpec, AvatarEvent, AvatarFrameStats};
use crate::{
    avatar_stage_anchors, avatar_stage_anchors_free, avatar_stage_destroy, avatar_stage_events,
    avatar_stage_events_free, avatar_stage_frame_stats, avatar_stage_image_free,
    avatar_stage_render, avatar_stage_render_image, avatar_stage_set_creatures, AvatarStageHandle,
    OK,
};

/// The frame every fixture starts with: 100 × 80 view points at scale 2.
pub const WIDTH: u32 = 200;
pub const HEIGHT: u32 = 160;
pub const SCALE: f64 = 2.0;

/// One frame at 60 Hz.
pub const TICK: f64 = 1.0 / 60.0;

/// The most frames [`Fixture::until_ready`] renders. Builds land in the
/// render call that asks for them, so a robot shows within a few frames.
const UNTIL_FRAMES: usize = 50;

/// The genome length of the one type the stage draws.
pub const GENOME_LEN: usize = 16_384;

/// A genome from a seed, by xorshift.
pub fn genome(seed: u32) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9).wrapping_add(0x7F4A_7C15) | 1;
    (0..GENOME_LEN)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x >> 24) as u8
        })
        .collect()
}

/// A C string for a test input.
pub fn c(text: &str) -> CString {
    CString::new(text).expect("test strings hold no NUL")
}

/// A row of `avatar_stage_set_creatures`, owning what its C form points at.
pub struct Row {
    pub key: CString,
    pub genome: Vec<u8>,
    pub avatar_type: CString,
    pub version: u32,
}

impl Row {
    /// A small robot at the version the stage draws.
    pub fn robot(key: &str, seed: u32) -> Self {
        Self {
            key: c(key),
            genome: genome(seed),
            avatar_type: c("creature.small-robots"),
            version: 1,
        }
    }

    /// A Wild creature at `version`.
    pub fn wild(key: &str, seed: u32, version: u32) -> Self {
        Self {
            avatar_type: c("creature.wild"),
            version,
            ..Self::robot(key, seed)
        }
    }

    /// A Wild++ creature at `version`.
    pub fn wild_plus(key: &str, seed: u32, version: u32) -> Self {
        Self {
            avatar_type: c("creature.wild-plus"),
            version,
            ..Self::robot(key, seed)
        }
    }

    /// A Pixel critter at `version`.
    pub fn pixel_critter(key: &str, seed: u32, version: u32) -> Self {
        Self {
            avatar_type: c("creature.pixel-critters"),
            version,
            ..Self::robot(key, seed)
        }
    }

    /// A Sprout at `version`.
    pub fn sprout(key: &str, seed: u32, version: u32) -> Self {
        Self {
            avatar_type: c("creature.sprouts"),
            version,
            ..Self::robot(key, seed)
        }
    }

    /// A Knitted toy at `version`.
    pub fn knitted_toy(key: &str, seed: u32, version: u32) -> Self {
        Self {
            avatar_type: c("creature.knitted-toys"),
            version,
            ..Self::robot(key, seed)
        }
    }

    /// The row as C passes it; it points into `self`.
    pub fn spec(&self) -> AvatarCreatureSpec {
        AvatarCreatureSpec {
            key: self.key.as_ptr(),
            genome: if self.genome.is_empty() {
                ptr::null()
            } else {
                self.genome.as_ptr()
            },
            genome_len: self.genome.len(),
            r#type: self.avatar_type.as_ptr(),
            version: self.version,
        }
    }
}

/// An event as the C API returned it, copied out.
#[derive(Clone, Debug, PartialEq)]
pub struct Ev {
    pub kind: u32,
    pub key: Option<String>,
    pub reason: u32,
    pub command: u32,
    pub dropped: u32,
    pub rest: u32,
    pub time: f64,
}

/// An anchor as the C API returned it, copied out.
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    pub key: String,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub visible: u8,
}

/// A C string the API returned, copied out; `None` for NULL.
///
/// # Safety
/// `ptr` must be NULL or a live NUL-terminated string.
pub unsafe fn copy_str(ptr: *const c_char) -> Option<String> {
    (!ptr.is_null()).then(|| {
        unsafe { CStr::from_ptr(ptr) }
            .to_str()
            .expect("the API returns UTF-8")
            .to_owned()
    })
}

/// A stage over the fake renderer behind a C handle, building robots
/// inline with the stage's own builder, and the host's clock.
pub struct Fixture {
    pub stage: *mut AvatarStageHandle,
    pub fake: FakeControl,
    pub target: Target,
    /// The `target_time` of the latest render call.
    pub t: f64,
}

// SAFETY: the handle is `Send + Sync`, as the C API promises; the raw
// pointer only hides that from the compiler.
unsafe impl Sync for Fixture {}

impl Fixture {
    /// A fixture drawing to `target` on a device with timestamp queries.
    pub fn new(target: Target) -> Self {
        Self::with(target, true)
    }

    /// A fixture drawing to `target`, with or without timestamp queries.
    pub fn with(target: Target, timestamps: bool) -> Self {
        let (renderer, fake) = FakeRenderer::new(target, timestamps);
        let options = StageOptions {
            build: BuildMode::Inline,
            build_threads: 1,
        };
        let stage = Stage::with_builder(
            renderer,
            WIDTH,
            HEIGHT,
            SCALE,
            options,
            Arc::new(CreatureBuilder),
        )
        .expect("a valid scale");
        let handle = AvatarStageHandle::new(Box::new(stage));
        Self {
            stage: Box::into_raw(Box::new(handle)),
            fake,
            target,
            t: 100.0,
        }
    }

    /// A render call at `t` through the C call for the fixture's target,
    /// freeing any image it returns; its status.
    pub fn render_at(&mut self, t: f64) -> i32 {
        self.t = t;
        match self.target {
            Target::Surface => unsafe { avatar_stage_render(self.stage, t) },
            Target::Image => {
                let image = render_image(self.stage, t);
                image.status
            }
            Target::Texture => unreachable!("the C boundary makes no texture stages"),
        }
    }

    /// A render call one 60 Hz tick after the last.
    pub fn frame(&mut self) -> i32 {
        self.render_at(self.t + TICK)
    }

    /// Replaces the cast with `rows`; the status.
    pub fn set_creatures(&self, rows: &[Row]) -> i32 {
        let specs: Vec<AvatarCreatureSpec> = rows.iter().map(Row::spec).collect();
        unsafe { avatar_stage_set_creatures(self.stage, specs.as_ptr(), specs.len()) }
    }

    /// The waiting events, through the C API.
    pub fn events(&self) -> Vec<Ev> {
        let mut events = ptr::dangling_mut();
        let mut count = usize::MAX;
        let status = unsafe { avatar_stage_events(self.stage, &mut events, &mut count) };
        assert_eq!(status, OK);
        if count == 0 {
            assert!(events.is_null(), "an empty array is NULL");
            return Vec::new();
        }
        let copied = unsafe { std::slice::from_raw_parts(events, count) }
            .iter()
            .map(|e: &AvatarEvent| Ev {
                kind: e.kind,
                key: unsafe { copy_str(e.key) },
                reason: e.reason,
                command: e.command,
                dropped: e.dropped,
                rest: e.rest,
                time: e.time,
            })
            .collect();
        unsafe { avatar_stage_events_free(events, count) };
        copied
    }

    /// The latest drawn frame's anchors, through the C API.
    pub fn anchors(&self) -> Vec<Anchor> {
        let mut anchors = ptr::dangling_mut();
        let mut count = usize::MAX;
        let status = unsafe { avatar_stage_anchors(self.stage, &mut anchors, &mut count) };
        assert_eq!(status, OK);
        if count == 0 {
            assert!(anchors.is_null(), "an empty array is NULL");
            return Vec::new();
        }
        let copied = unsafe { std::slice::from_raw_parts(anchors, count) }
            .iter()
            .map(|a: &AvatarAnchor| Anchor {
                key: unsafe { copy_str(a.key) }.expect("every anchor has a key"),
                name: unsafe { copy_str(a.name) }.expect("every anchor has a name"),
                x: a.x,
                y: a.y,
                visible: a.visible,
            })
            .collect();
        unsafe { avatar_stage_anchors_free(anchors, count) };
        copied
    }

    /// The latest drawn frame's statistics, through the C API.
    pub fn stats(&self) -> AvatarFrameStats {
        let mut stats = AvatarFrameStats {
            cpu_count: u32::MAX,
            ..AvatarFrameStats::default()
        };
        let status = unsafe { avatar_stage_frame_stats(self.stage, &mut stats) };
        assert_eq!(status, OK);
        stats
    }

    /// Renders frames, a tick apart, until every one of `keys` has been
    /// reported ready, and returns every event drained on the way.
    pub fn until_ready(&mut self, keys: &[&str]) -> Vec<Ev> {
        let mut seen: Vec<Ev> = Vec::new();
        for _ in 0..UNTIL_FRAMES {
            assert_eq!(self.frame(), OK, "the frame draws");
            seen.extend(self.events());
            let ready = |key: &str| {
                seen.iter()
                    .any(|e| e.kind == crate::outputs::EVENT_READY && e.key.as_deref() == Some(key))
            };
            if keys.iter().all(|key| ready(key)) {
                return seen;
            }
        }
        panic!("{keys:?} not ready within {UNTIL_FRAMES} frames; events {seen:?}");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // A failed test may have left a frame held; let it go so the
        // stage can end.
        self.fake.release_finish();
        unsafe { avatar_stage_destroy(self.stage) };
    }
}

/// What `avatar_stage_render_image` returned, the pixels copied out.
#[derive(Debug)]
pub struct ImageCall {
    pub status: i32,
    pub pixels: Option<Vec<u8>>,
    pub len: usize,
    pub width: u32,
    pub height: u32,
}

/// Calls `avatar_stage_render_image` with every output set to a value a
/// cleared output never holds, and frees the pixels it returns.
pub fn render_image(stage: *mut AvatarStageHandle, t: f64) -> ImageCall {
    let mut pixels = ptr::dangling_mut();
    let mut len = usize::MAX;
    let mut width = u32::MAX;
    let mut height = u32::MAX;
    let status = unsafe {
        avatar_stage_render_image(stage, t, &mut pixels, &mut len, &mut width, &mut height)
    };
    let copied = (!pixels.is_null()).then(|| {
        let copy = unsafe { std::slice::from_raw_parts(pixels, len) }.to_vec();
        unsafe { avatar_stage_image_free(pixels, len) };
        copy
    });
    ImageCall {
        status,
        pixels: copied,
        len,
        width,
        height,
    }
}
