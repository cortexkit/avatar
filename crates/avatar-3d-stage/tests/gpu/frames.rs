//! The reference frames in `vectors/robots-3d-frames/`: small robots
//! (`creature.small-robots` version 1, and version 3 in Blocked) drawn
//! through the stage into a host's texture on lavapipe, Mesa's software
//! Vulkan driver, for a desktop app's Linux tests to compare its own frames
//! with.
//!
//! `the_reference_frames_match_lavapipe` draws every frame again on
//! lavapipe and checks it against the stored one within the tolerance the
//! frames' README states, and byte for byte where the lavapipe is the
//! version the README names; where lavapipe is not present it says so and
//! passes without drawing. The mint, ignored by default, draws every frame
//! on lavapipe and writes the frames and the README:
//!
//! ```text
//! UPDATE_ROBOT_FRAMES=1 cargo test -p cortexkit-avatar-3d-stage --test gpu \
//!     frames::mint_reference_frames -- --exact --ignored --nocapture
//! ```
//!
//! `frames::compare_with_this_adapter`, also ignored, draws the frames on
//! the default adapter (or the one `WGPU_BACKEND` picks) and prints how far
//! they are from the stored ones, which is how the tolerance was measured.

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use avatar_3d::motion::StatusLoop;
use avatar_3d_stage::wgpu;
use avatar_3d_stage::{Background, CreatureSpec, Event, StageView, WgpuRenderer};
use avatar_small_robots::{Mood, GENOME_LEN};

use crate::inline_stage;
use crate::texture::{host_device, host_texture, read_texture, DRAWN_AND_READ};

/// The wild reference genomes drawn, by their file names in `vectors/wild/`
/// less `.hex`; each is also the creature's key.
const GENOMES: [&str; 2] = ["wild-port-0005", "wild-port-0031"];

/// The frames' edges in pixels; every frame is square, at scale 1.
const SIZES: [u32; 2] = [192, 320];

/// The format of the texture each frame is drawn into.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// The host's `target_time` of each frame's first render call.
const START: f64 = 100.0;

/// The host's time between the render calls that bring a working frame to
/// its stage time, under the stage's 0.25 s cap on one frame's step.
const STEP: f64 = 0.2;

/// Render calls before the working frame: it is the tenth, at stage time
/// 9 × 0.2 = 1.8 s. The Working loop, started at stage time 0, has faded
/// in by 0.5 s and repeats every 1.2 s, so 1.8 s is half way through its
/// second cycle.
const WORKING_CALLS: u32 = 10;

/// What a frame shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Moment {
    /// The robot neutral, with no status loop, in the stage's first frame:
    /// stage time 0.
    Neutral,
    /// The robot in the Working mood playing the Working status loop, both
    /// set before the first frame, at stage time 1.8 s.
    Working,
    /// The robot at version [`BLOCKED_VERSION`], which draws the Blocked
    /// mood as worried waiting rather than anger, in the Blocked mood with
    /// no status loop, set before the first frame, at stage time 1.8 s.
    Blocked,
}

impl Moment {
    fn name(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Working => "working",
            Self::Blocked => "blocked",
        }
    }
}

/// The version the `blocked` frames draw their robot at: the first that
/// draws the Blocked mood as worried waiting rather than anger.
const BLOCKED_VERSION: u32 = 3;

/// The tolerance a frame drawn elsewhere is held to: at most
/// [`TOLERANCE_PERCENT`] per cent of its pixels may have a channel more
/// than [`TOLERANCE_LEVELS`] levels (of 255) from the reference. Drawn on
/// an Apple GPU through Metal, the worst of the frames had 0.144% of
/// its pixels more than 4 levels off; the tolerance allows about three
/// and a half times that.
const TOLERANCE_LEVELS: u8 = 4;
const TOLERANCE_PERCENT: f64 = 0.5;

/// Every frame: each genome, at each moment, at each size.
fn shots() -> Vec<(&'static str, Moment, u32)> {
    let mut shots = Vec::new();
    for genome in GENOMES {
        for moment in [Moment::Neutral, Moment::Working, Moment::Blocked] {
            for size in SIZES {
                shots.push((genome, moment, size));
            }
        }
    }
    shots
}

/// The repository's root.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Where the frames are kept.
fn frames_dir() -> PathBuf {
    root().join("vectors/robots-3d-frames")
}

/// A frame's file name.
fn file_name(genome: &str, moment: Moment, size: u32) -> String {
    format!("{genome}-{}-{size}.png", moment.name())
}

/// A wild reference genome's bytes.
fn genome_bytes(name: &str) -> Vec<u8> {
    let path = root().join(format!("vectors/wild/{name}.hex"));
    let hex = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let hex = hex.trim();
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex digits"))
        .collect();
    assert_eq!(
        bytes.len(),
        GENOME_LEN,
        "{name}: a small robot's genome length"
    );
    bytes
}

/// lavapipe's device and queue, and its description, or `None` where no
/// Vulkan adapter is Mesa's software driver.
pub fn lavapipe() -> Option<(wgpu::Device, wgpu::Queue, wgpu::AdapterInfo)> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(descriptor);
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
    let adapter = adapters.into_iter().find(|a| {
        let info = a.get_info();
        info.device_type == wgpu::DeviceType::Cpu && info.name.contains("llvmpipe")
    })?;
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("lavapipe"),
        ..Default::default()
    }))
    .expect("a device on lavapipe");
    Some((device, queue, info))
}

/// Draws one frame through a texture stage on `device` and reads it back:
/// RGBA8, sRGB, premultiplied, rows top first.
fn draw(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    genome: &str,
    moment: Moment,
    size: u32,
) -> Vec<u8> {
    let renderer = WgpuRenderer::texture_with_device(
        device.clone(),
        queue.clone(),
        FORMAT,
        Background::Transparent,
    )
    .expect("a format the stage draws into");
    let stage = inline_stage(renderer, size, size);
    let mut row = CreatureSpec::small_robot(genome, genome_bytes(genome));
    if moment == Moment::Blocked {
        row.avatar_version = BLOCKED_VERSION;
    }
    stage.set_creatures(&[row]);
    stage.set_view(StageView::Stage {
        key: genome.to_owned(),
    });
    match moment {
        Moment::Neutral => {}
        Moment::Working => stage.set_state(genome, Mood::Working, Some(StatusLoop::Working)),
        Moment::Blocked => stage.set_state(genome, Mood::Blocked, None),
    }
    let texture = host_texture(device, FORMAT, (size, size), DRAWN_AND_READ);
    let calls = match moment {
        Moment::Neutral => 1,
        Moment::Working | Moment::Blocked => WORKING_CALLS,
    };
    for i in 0..calls {
        let t = START + f64::from(i) * STEP;
        stage
            .render_to_texture(t, &texture)
            .expect("the frame draws");
        if i == 0 {
            let ready = stage.events().into_iter().any(
                |e| matches!(e, Event::Ready { ref key, time } if key == genome && time == START),
            );
            assert!(ready, "{genome} is drawn from the first frame");
        }
    }
    read_texture(device, queue, &texture)
}

/// Reads a stored frame's RGBA bytes.
pub fn read_png(path: &Path) -> (u32, Vec<u8>) {
    let file = File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut reader = png::Decoder::new(file).read_info().expect("a PNG");
    let mut pixels = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut pixels).expect("the PNG's pixels");
    assert_eq!(
        (frame.color_type, frame.bit_depth),
        (png::ColorType::Rgba, png::BitDepth::Eight),
        "{}: RGBA8",
        path.display()
    );
    assert_eq!(frame.width, frame.height, "{}: square", path.display());
    pixels.truncate(frame.buffer_size());
    (frame.width, pixels)
}

/// Writes RGBA bytes as a PNG.
pub fn write_png(path: &Path, size: u32, pixels: &[u8]) {
    let file = File::create(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut encoder = png::Encoder::new(BufWriter::new(file), size, size);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Best);
    let mut writer = encoder.write_header().expect("the PNG header");
    writer.write_image_data(pixels).expect("the PNG's pixels");
    writer.finish().expect("the PNG written");
}

/// How far a frame is from its reference: the per cent of pixels with a
/// channel more than `levels` off, for each of `levels`.
pub fn spread(reference: &[u8], drawn: &[u8], levels: &[u8]) -> Vec<(u8, f64)> {
    assert_eq!(reference.len(), drawn.len());
    let worst: Vec<u8> = reference
        .chunks(4)
        .zip(drawn.chunks(4))
        .map(|(p, q)| {
            p.iter()
                .zip(q)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap_or(0)
        })
        .collect();
    levels
        .iter()
        .map(|&n| {
            let over = worst.iter().filter(|w| **w > n).count();
            (n, 100.0 * over as f64 / worst.len() as f64)
        })
        .collect()
}

/// The per cent of pixels with a channel more than [`TOLERANCE_LEVELS`]
/// off.
fn outside_tolerance(reference: &[u8], drawn: &[u8]) -> f64 {
    spread(reference, drawn, &[TOLERANCE_LEVELS])[0].1
}

/// The frames' README, as the mint writes it.
fn readme(adapter: &wgpu::AdapterInfo) -> String {
    let files: String = shots()
        .into_iter()
        .map(|(genome, moment, size)| format!("- `{}`\n", file_name(genome, moment, size)))
        .collect();
    format!(
        "# Small robots on lavapipe\n\
         \n\
         Reference frames of two small robots drawn by the 3D stage on lavapipe, Mesa's \
         software Vulkan driver, for a host's Linux tests to compare its own frames with:\n\
         \n\
         {files}\
         \n\
         Each is RGBA, 8 bits a channel, sRGB, rows top first, on a transparent background, \
         with its colour **premultiplied** by alpha (`encode(c)·a`), as the stage stores it in \
         a host's texture. PNG readers take PNG colour to be straight, so compare the bytes; \
         do not composite them as a PNG.\n\
         \n\
         ## How each was made\n\
         \n\
         The genome is the wild reference genome of the same name in `vectors/wild/`, drawn as \
         `creature.small-robots` version 1 (`CreatureSpec::small_robot`) under its own name as \
         the key, and the `blocked` frames at version {BLOCKED_VERSION}, which draws the \
         Blocked mood as worried waiting rather than anger. Each frame is drawn by a stage of its own, made with \
         `WgpuRenderer::texture_with_device` for `Rgba8UnormSrgb` over `Background::Transparent` \
         and `Stage::new` at the frame's size, scale 1, with `StageOptions {{ build: \
         BuildMode::Inline, build_threads: 1 }}`, then given `set_creatures` with the one robot \
         and `set_view(StageView::Stage {{ key }})` before any render call. The robot is drawn \
         from the first frame.\n\
         \n\
         - `neutral`: one call, `render_to_texture({START:.1}, ..)`, which is stage time 0.\n\
         - `working`: `set_state(key, Mood::Working, Some(StatusLoop::Working))` before any \
         render call, then {WORKING_CALLS} calls at target times {START:.1} + {STEP}·i for \
         i = 0 to {last}; the last, at stage time 1.8 s, is the frame. The loop has faded in by \
         then, and is half way through its 1.2 s cycle.\n\
         - `blocked`: `set_state(key, Mood::Blocked, None)` before any render call, then the \
         same {WORKING_CALLS} calls; the last, at stage time 1.8 s, is the frame. The mood has \
         blended in by then.\n\
         \n\
         The texture was then copied out. `render_to_image` with `Alpha::Premultiplied` on the \
         same device gives the same bytes.\n\
         \n\
         Drawn on {name}: driver {driver}, {driver_info}.\n\
         \n\
         ## Tolerance\n\
         \n\
         A frame drawn elsewhere matches one of these when **at most {percent}% of its pixels \
         have any channel more than {levels}/255 off**; every other pixel has no channel more \
         than {levels}/255 off.\n\
         \n\
         Measured on these frames, as the share of a frame's pixels with a channel more than N \
         levels off, worst frame of the twelve:\n\
         \n\
         | Drawn on | N = 0 | 1 | 2 | 4 | 8 | 16 | 32 | 64 |\n\
         |---|---|---|---|---|---|---|---|---|\n\
         | lavapipe again, in another run | 0% | 0% | 0% | 0% | 0% | 0% | 0% | 0% |\n\
         | Apple Paravirtual device, Metal | 5.504% | 1.267% | 0.659% | 0.144% | 0.008% | 0.005% | 0.001% | 0% |\n\
         \n\
         lavapipe of the same version drew every frame byte for byte the same. Most pixels a \
         GPU draws differently are a level or two off; the tolerance allows about three and a \
         half times the share the Apple GPU had more than 4 levels off. Another GPU or driver \
         may need more.\n\
         \n\
         ## Minting\n\
         \n\
         The mint draws every frame on lavapipe and writes the frames and this README, so \
         none of them is edited by hand:\n\
         \n\
         \x20   UPDATE_ROBOT_FRAMES=1 cargo test -p cortexkit-avatar-3d-stage --test gpu \
         frames::mint_reference_frames -- --exact --ignored --nocapture\n\
         \n\
         `frames::the_reference_frames_match_lavapipe` draws them again and checks them \
         against the tolerance wherever lavapipe is present, and says it skipped otherwise.\n",
        last = WORKING_CALLS - 1,
        name = adapter.name,
        driver = adapter.driver,
        driver_info = adapter.driver_info,
        levels = TOLERANCE_LEVELS,
        percent = TOLERANCE_PERCENT,
    )
}

/// Whether `adapter` is the lavapipe the stored frames were drawn on: the
/// README's "Drawn on" line, which the mint writes, names the same
/// device, driver and driver version.
fn drew_the_stored_frames(adapter: &wgpu::AdapterInfo) -> bool {
    let path = frames_dir().join("README.md");
    let readme = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let line = format!(
        "Drawn on {}: driver {}, {}.",
        adapter.name, adapter.driver, adapter.driver_info
    );
    readme.lines().any(|l| l == line)
}

/// Every stored frame, drawn again on lavapipe, is within the README's
/// tolerance of the stored one; drawn on the very lavapipe version the
/// README names, it is the stored frame byte for byte, as lavapipe of one
/// version draws a frame the same way every run.
#[test]
fn the_reference_frames_match_lavapipe() {
    let Some((device, queue, info)) = lavapipe() else {
        eprintln!("skipped: no lavapipe adapter, which the reference frames are drawn on");
        return;
    };
    let same_version = drew_the_stored_frames(&info);
    println!(
        "lavapipe: {} ({}); the README's version: {same_version}",
        info.name, info.driver_info
    );
    for (genome, moment, size) in shots() {
        let name = file_name(genome, moment, size);
        let (stored_size, stored) = read_png(&frames_dir().join(&name));
        assert_eq!(stored_size, size, "{name}");
        let drawn = draw(&device, &queue, genome, moment, size);
        let exact = drawn == stored;
        let outside = outside_tolerance(&stored, &drawn);
        println!("{name}: identical {exact}; {outside:.3}% of pixels outside the tolerance");
        assert!(
            exact || !same_version,
            "{name}: drawn on the README's lavapipe, the frame differs from the stored one"
        );
        assert!(
            outside <= TOLERANCE_PERCENT,
            "{name}: {outside:.3}% of pixels have a channel more than {TOLERANCE_LEVELS} levels off"
        );
    }
}

/// Draws every frame on the default adapter and prints how far each is from
/// the stored one: the share of pixels with a channel more than N levels
/// off, for several N.
#[test]
#[ignore = "needs a GPU adapter; prints a measurement"]
fn compare_with_this_adapter() {
    let Some((device, queue)) = host_device() else {
        return;
    };
    println!("adapter: {:?}", device.adapter_info());
    let levels = [0, 1, 2, 4, 8, 16, 32, 64, 128];
    for (genome, moment, size) in shots() {
        let name = file_name(genome, moment, size);
        let (_, stored) = read_png(&frames_dir().join(&name));
        let drawn = draw(&device, &queue, genome, moment, size);
        let row: Vec<String> = spread(&stored, &drawn, &levels)
            .into_iter()
            .map(|(n, percent)| format!(">{n}: {percent:.3}%"))
            .collect();
        println!("{name}: {}", row.join(", "));
    }
}

/// Draws every frame on lavapipe and writes the frames and the README.
#[test]
#[ignore = "writes vectors/robots-3d-frames/ when UPDATE_ROBOT_FRAMES=1"]
fn mint_reference_frames() {
    if std::env::var("UPDATE_ROBOT_FRAMES").as_deref() != Ok("1") {
        eprintln!("skipped: set UPDATE_ROBOT_FRAMES=1 to write the frames");
        return;
    }
    let (device, queue, info) = lavapipe().expect("lavapipe, which the frames are drawn on");
    let dir = frames_dir();
    fs::create_dir_all(&dir).expect("the frames' folder");
    for (genome, moment, size) in shots() {
        let name = file_name(genome, moment, size);
        let pixels = draw(&device, &queue, genome, moment, size);
        write_png(&dir.join(&name), size, &pixels);
        println!("wrote {name}");
    }
    fs::write(dir.join("README.md"), readme(&info)).expect("the README");
    println!("wrote README.md");
}
