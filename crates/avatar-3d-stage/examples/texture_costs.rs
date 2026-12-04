//! What a frame costs drawn into a host's texture
//! ([`Stage::render_to_texture`]) against the same frame read back as an
//! image ([`Stage::render_to_image`]), on this machine's GPU, offscreen.
//!
//! One robot, genome 14 of seed 501, is shown alone over a transparent
//! background in a square frame of 192 and of 320 px at scale 1: into an
//! `Rgba8UnormSrgb` texture made on a device the example makes as a host
//! makes its own, and read back premultiplied on the same device. Each
//! case builds the robot, draws 60 frames to settle, then 240 frames 1/60 s
//! apart on the host's clock and on the wall clock, as a 60 Hz display
//! drives a host; a texture frame then waits for nothing, as a host that
//! composites the texture into its own frame does not wait. It prints a
//! Markdown table: the render call's wall time, the stage's CPU, GPU and
//! read-back times from [`Stage::frame_stats`] over the last 120 frames,
//! and the GPU memory from [`Stage::memory_report`].
//!
//! Run with `cargo run --release -p cortexkit-avatar-3d-stage --example
//! texture_costs`. It opens no window. Times are medians and 99th
//! percentiles by nearest rank; MB are 10^6 bytes.

use std::thread;
use std::time::{Duration, Instant};

use avatar_3d_stage::wgpu;
use avatar_3d_stage::{
    Alpha, Background, BuildMode, CreatureSpec, Event, FrameStats, MemoryReport, RenderStatus,
    Series, Stage, StageOptions, StageView, WgpuRenderer,
};
use avatar_small_robots::GENOME_LEN;

/// The robot: genome 14 of seed 501, the stated robot the `numbers`
/// example draws on the stage.
const ROBOT: (u64, u64) = (501, 14);
/// The frame edges measured, in pixels.
const SIZES: [u32; 2] = [192, 320];
/// Frames drawn before measuring, and measured.
const SETTLE: u32 = 60;
const MEASURED: u32 = 240;
/// Time between frames, on the host's clock and the wall clock.
const PERIOD: f64 = 1.0 / 60.0;
/// The format of the host's texture.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Genome `index` of the set drawn with `seed`, derived the same way as the
/// `review_sheets` example of `avatar-3d-wgpu` derives its robots, so the
/// same seed and index give the same robot there: the BLAKE3 extendable
/// output of the text `avatar random_sheet genome`, keyed by the seed and the
/// index as little-endian u64 values followed by 16 zero bytes.
fn genome(seed: u64, index: u64) -> Vec<u8> {
    let mut key = [0_u8; 32];
    key[..8].copy_from_slice(&seed.to_le_bytes());
    key[8..16].copy_from_slice(&index.to_le_bytes());
    let mut hasher = blake3::Hasher::new_keyed(&key);
    hasher.update(b"avatar random_sheet genome");
    let mut genome = vec![0_u8; GENOME_LEN];
    hasher.finalize_xof().fill(&mut genome);
    genome
}

/// A device and queue as a host makes its own, with timestamp queries
/// where the adapter has them.
fn host_device() -> (wgpu::Device, wgpu::Queue) {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .expect("a GPU adapter");
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("host"),
        required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
        ..Default::default()
    }))
    .expect("a device on the adapter")
}

/// One case's figures.
struct Measured {
    /// The render call's wall time, entry to return, in seconds, sorted.
    calls: Vec<f64>,
    stats: FrameStats,
    memory: MemoryReport,
}

/// Shows the robot on `stage`, draws it until ready, settles, then measures
/// [`MEASURED`] frames drawn by `draw`.
fn measure(
    stage: &Stage<WgpuRenderer>,
    mut draw: impl FnMut(f64) -> Result<(), RenderStatus>,
) -> Measured {
    stage.set_creatures(&[CreatureSpec::small_robot("robot", genome(ROBOT.0, ROBOT.1))]);
    stage.set_view(StageView::Stage {
        key: "robot".to_owned(),
    });
    let mut t = 0.0;
    let mut ready = false;
    while !ready {
        t += PERIOD;
        draw(t).expect("the frame draws");
        ready = stage
            .events()
            .iter()
            .any(|e| matches!(e, Event::Ready { .. }));
    }
    let mut calls = Vec::new();
    let clock = Instant::now();
    for i in 0..SETTLE + MEASURED {
        let due = Duration::from_secs_f64(f64::from(i) * PERIOD);
        if let Some(wait) = due.checked_sub(clock.elapsed()) {
            thread::sleep(wait);
        }
        t += PERIOD;
        let start = Instant::now();
        draw(t).expect("the frame draws");
        if i >= SETTLE {
            calls.push(start.elapsed().as_secs_f64());
        }
    }
    calls.sort_by(f64::total_cmp);
    Measured {
        calls,
        stats: stage.frame_stats(),
        memory: stage.memory_report(),
    }
}

/// Median and 99th percentile of sorted samples, by nearest rank, in ms.
fn ranks(sorted: &[f64]) -> String {
    let rank = |p: usize| sorted[(p * sorted.len()).div_ceil(100) - 1];
    format!("{:.2} / {:.2}", 1e3 * rank(50), 1e3 * rank(99))
}

fn series(series: &Series) -> String {
    match series.times {
        Some(t) => format!("{:.2} / {:.2}", 1e3 * t.p50, 1e3 * t.p99),
        None => "none".to_owned(),
    }
}

fn mb(bytes: u64) -> String {
    format!("{:.2}", bytes as f64 / 1e6)
}

/// What `--help` prints. This example takes no other arguments.
const USAGE: &str = "\
usage: texture_costs [-h | --help]

Measures what a frame of one robot costs drawn into a host's texture against
the same frame read back as an image, at 192 and 320 px, on this machine's GPU
without a window, and prints a Markdown table of the times and GPU memory. It
takes no options; -h or --help prints this help and exits.
";

fn main() {
    // Help wins wherever it appears; any other argument is refused by name,
    // since this example takes none.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{USAGE}");
        return;
    }
    if let Some(arg) = args.first() {
        eprint!("texture_costs: unknown argument {arg:?}\n\n{USAGE}");
        std::process::exit(2);
    }
    let (device, queue) = host_device();
    let options = || StageOptions {
        build: BuildMode::Inline,
        build_threads: 1,
    };
    println!(
        "adapter: {:?}; {MEASURED} frames 1/60 s apart, after {SETTLE}; the stage's series cover the last 120",
        device.adapter_info()
    );
    println!();
    println!(
        "| Path | Size (px) | Call, wall (ms, p50 / p99) | CPU (ms) | GPU (ms) | Read-back (ms) | Targets (MB) | Layers (MB) | Meshes (MB) | GPU total (MB) |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|");
    for size in SIZES {
        let texture_stage = Stage::new(
            WgpuRenderer::texture_with_device(
                device.clone(),
                queue.clone(),
                FORMAT,
                Background::Transparent,
            )
            .expect("a format the stage draws into"),
            size,
            size,
            1.0,
            options(),
        )
        .expect("a valid scale");
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("host texture"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let textured = measure(&texture_stage, |t| {
            texture_stage.render_to_texture(t, &texture)
        });
        drop(texture_stage);

        let image_stage = Stage::new(
            WgpuRenderer::offscreen_with_device(
                device.clone(),
                queue.clone(),
                Background::Transparent,
                Alpha::Premultiplied,
            ),
            size,
            size,
            1.0,
            options(),
        )
        .expect("a valid scale");
        let imaged = measure(&image_stage, |t| image_stage.render_to_image(t).map(drop));
        drop(image_stage);

        for (path, m) in [
            ("`render_to_texture`", &textured),
            ("`render_to_image`", &imaged),
        ] {
            println!(
                "| {path} | {size} | {} | {} | {} | {} | {} | {} | {} | {} |",
                ranks(&m.calls),
                series(&m.stats.cpu),
                series(&m.stats.gpu),
                series(&m.stats.readback),
                mb(m.memory.targets.current),
                mb(m.memory.layers.current),
                mb(m.memory.meshes.current),
                mb(m.memory.gpu_total()),
            );
        }
    }
}
