//! Tests of the stage drawn by the wgpu renderer. Each needs a GPU adapter,
//! so each is ignored by default: run them with `--ignored`. Where wgpu
//! finds no adapter at all, a test prints why and passes without drawing;
//! a software adapter such as lavapipe on Linux counts as one.

mod alpha;
mod fitted;
mod frames;
mod knitted_toys_frames;
mod latency;
mod layers;
mod loss;
mod memory;
mod pixel_critters_frames;
mod shadow;
mod species_frames;
mod sprouts_frames;
mod texture;
mod times;
mod wild;
mod wild_frames;
mod wild_plus_frames;

use std::cell::RefCell;
use std::sync::{Condvar, Mutex, PoisonError};

use avatar_3d_stage::{
    Alpha, Background, BuildMode, CreatureSpec, DeviceLoss, Event, Image, RenderStatus, Stage,
    StageError, StageOptions, StageView, WgpuRenderer,
};
use avatar_small_robots::GENOME_LEN;

/// One frame at 60 Hz.
pub const TICK: f64 = 1.0 / 60.0;

/// Genome `index` of the sheet drawn with `seed`, as the review sheets
/// derive their robots': the BLAKE3 extendable output of the text `avatar
/// random_sheet genome`, keyed by the seed and the index as little-endian
/// u64 values followed by 16 zero bytes.
pub fn genome(seed: u64, index: u64) -> Vec<u8> {
    let mut key = [0_u8; 32];
    key[..8].copy_from_slice(&seed.to_le_bytes());
    key[8..16].copy_from_slice(&index.to_le_bytes());
    let mut hasher = blake3::Hasher::new_keyed(&key);
    hasher.update(b"avatar random_sheet genome");
    let mut genome = vec![0_u8; GENOME_LEN];
    hasher.finalize_xof().fill(&mut genome);
    genome
}

/// The small robot of genome `index` of seed 503, the plaza's seed.
pub fn robot_spec(key: &str, index: u64) -> CreatureSpec {
    CreatureSpec::small_robot(key, genome(503, index))
}

/// A renderer whose frames are read back, or `None`, said aloud, when no
/// GPU adapter exists; any other failure to start one fails the test. The
/// test holds a GPU permit from then on ([`gpu_permit`]).
pub fn renderer(background: Background, alpha: Alpha) -> Option<WgpuRenderer> {
    gpu_permit();
    match WgpuRenderer::offscreen(background, alpha) {
        Ok(renderer) => {
            LOSSES.with(|losses| losses.borrow_mut().push(renderer.device_loss()));
            Some(renderer)
        }
        Err(StageError::NoGraphicsDevice(reason)) if reason.starts_with("no GPU adapter") => {
            eprintln!("skipped: wgpu finds no GPU adapter, not even a software one: {reason}");
            None
        }
        Err(e) => panic!("the renderer: {e}"),
    }
}

/// The most tests that hold GPU devices at once. Metal lets a process hold
/// at most 32 counter sample buffers, which back timestamp queries
/// (measured on an Apple M5 Max: the 33rd renderer is refused, and wgpu
/// loses its device). Every renderer here has timestamp queries and holds
/// one buffer for as long as it lives, and no test here holds more than
/// three renderers at once, so eight tests hold at most 24, whatever the
/// number of test threads.
const GPU_TESTS_AT_ONCE: usize = 8;

/// How many tests hold a GPU permit now, and the signal that one let go.
static GPU_HOLDERS: Mutex<usize> = Mutex::new(0);
static GPU_FREED: Condvar = Condvar::new();

/// A test's place among the [`GPU_TESTS_AT_ONCE`].
struct GpuPermit;

impl Drop for GpuPermit {
    fn drop(&mut self) {
        *GPU_HOLDERS.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        GPU_FREED.notify_one();
    }
}

thread_local! {
    /// The permit of the test running on this thread, held until the
    /// thread ends, after the test has dropped its renderers. The test
    /// harness runs each test on a thread of its own.
    static GPU_PERMIT: RefCell<Option<GpuPermit>> = const { RefCell::new(None) };
}

/// Waits, before a test makes its first GPU device, until fewer than
/// [`GPU_TESTS_AT_ONCE`] other tests hold one, then holds a permit for the
/// rest of the test. A test that already holds one goes on at once.
pub fn gpu_permit() {
    GPU_PERMIT.with(|permit| {
        let mut permit = permit.borrow_mut();
        if permit.is_some() {
            return;
        }
        let mut holders = GPU_HOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
        while *holders >= GPU_TESTS_AT_ONCE {
            holders = GPU_FREED
                .wait(holders)
                .unwrap_or_else(PoisonError::into_inner);
        }
        *holders += 1;
        *permit = Some(GpuPermit);
    });
}

/// A stage over `renderer`, building inline so its frames are the same on
/// every run.
pub fn inline_stage(renderer: WgpuRenderer, width: u32, height: u32) -> Stage<WgpuRenderer> {
    let options = StageOptions {
        build: BuildMode::Inline,
        build_threads: 1,
    };
    Stage::new(renderer, width, height, 1.0, options).expect("a valid scale")
}

thread_local! {
    /// The device-loss handles of the renderers this test has made
    /// ([`renderer`]), so that a frame that fails can say why a device was
    /// lost. The test harness runs each test on a thread of its own, so
    /// these are the test's own.
    static LOSSES: RefCell<Vec<DeviceLoss>> = const { RefCell::new(Vec::new()) };
}

/// The image of a frame that has to draw. A frame that fails panics with
/// its status and, for each of the test's renderers whose device has been
/// lost, why: the reason wgpu gave, such as memory running out.
pub fn drawn(result: Result<Image, RenderStatus>) -> Image {
    result.unwrap_or_else(|status| {
        let reasons: Vec<String> = LOSSES.with(|losses| {
            losses
                .borrow()
                .iter()
                .filter_map(DeviceLoss::reason)
                .collect()
        });
        if reasons.is_empty() {
            panic!("the frame draws: {status:?}");
        }
        panic!("the frame draws: {status:?}; devices lost: {reasons:?}")
    })
}

/// A stage that reads frames back, builds inline and shows `key` alone, or
/// `None` without an adapter.
pub fn staged(
    key: &str,
    index: u64,
    size: u32,
    background: Background,
    alpha: Alpha,
) -> Option<Stage<WgpuRenderer>> {
    let stage = inline_stage(renderer(background, alpha)?, size, size);
    stage.set_creatures(&[robot_spec(key, index)]);
    stage.set_view(StageView::Stage {
        key: key.to_owned(),
    });
    Some(stage)
}

/// Renders frames `step` seconds apart from `*t` until every one of `keys`
/// has been reported ready, and returns the last image.
pub fn until_ready(stage: &Stage<WgpuRenderer>, keys: &[&str], t: &mut f64, step: f64) -> Image {
    let mut waiting: Vec<&str> = keys.to_vec();
    for _ in 0..2000 {
        *t += step;
        let image = drawn(stage.render_to_image(*t));
        for event in stage.events() {
            if let Event::Ready { key, .. } = event {
                waiting.retain(|k| *k != key);
            }
        }
        if waiting.is_empty() {
            return image;
        }
    }
    panic!("{waiting:?} not ready within 2000 frames");
}

/// Renders frames `step` seconds apart from `*t` for `seconds` of the
/// host's clock, and returns the last image.
pub fn run_for(stage: &Stage<WgpuRenderer>, t: &mut f64, step: f64, seconds: f64) -> Image {
    let end = *t + seconds;
    let mut last = None;
    while *t < end {
        *t += step;
        last = Some(drawn(stage.render_to_image(*t)));
    }
    last.expect("at least one frame")
}

/// The render call's result, without the image.
pub fn status(result: Result<Image, RenderStatus>) -> Result<(), RenderStatus> {
    result.map(drop)
}

/// The RGBA of pixel `(x, y)`.
pub fn pixel(image: &Image, x: u32, y: u32) -> [u8; 4] {
    let at = 4 * (y * image.width + x) as usize;
    image.pixels[at..at + 4].try_into().expect("four channels")
}
