//! Tests of the stage drawn by the wgpu renderer. Each needs a GPU adapter,
//! so each is ignored by default: run them with `--ignored`. Where wgpu
//! finds no adapter at all, a test prints why and passes without drawing;
//! a software adapter such as lavapipe on Linux counts as one.

mod alpha;
mod frames;
mod latency;
mod layers;
mod loss;
mod memory;
mod shadow;
mod texture;
mod times;

use std::cell::RefCell;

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
/// GPU adapter exists.
pub fn renderer(background: Background, alpha: Alpha) -> Option<WgpuRenderer> {
    match WgpuRenderer::offscreen(background, alpha) {
        Ok(renderer) => {
            LOSSES.with(|losses| losses.borrow_mut().push(renderer.device_loss()));
            Some(renderer)
        }
        Err(StageError::NoGraphicsDevice(reason)) => {
            eprintln!("skipped: wgpu finds no GPU adapter, not even a software one: {reason}");
            None
        }
        Err(e) => panic!("the renderer: {e}"),
    }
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
