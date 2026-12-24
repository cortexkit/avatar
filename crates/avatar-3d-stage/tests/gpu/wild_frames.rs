//! The reference frames in `vectors/wild-3d-frames/`: Wild creatures
//! (`creature.wild` version 3, and version 5 in Blocked) drawn through the stage into a host's
//! texture on lavapipe, Mesa's software Vulkan driver, for a desktop app's
//! Linux tests to compare its own frames with. They are made and checked as
//! the small robots' frames in `vectors/robots-3d-frames/` are (see the
//! `frames` module), with a README and a tolerance of their own.
//!
//! `the_wild_reference_frames_match_lavapipe` draws every frame again on
//! lavapipe and checks it against the stored one within the tolerance the
//! frames' README states, and byte for byte where the lavapipe is the
//! version the README names; where lavapipe is not present it says so and
//! passes without drawing. The mint, ignored by default, draws every frame
//! on lavapipe and writes the frames and the README:
//!
//! ```text
//! UPDATE_WILD_FRAMES=1 cargo test -p cortexkit-avatar-3d-stage --test gpu \
//!     wild_frames::mint_wild_reference_frames -- --exact --ignored --nocapture
//! ```
//!
//! `wild_frames::compare_wild_frames_with_this_adapter`, also ignored, draws
//! the frames on the default adapter (or the one `WGPU_BACKEND` picks) and
//! prints how far they are from the stored ones, which is how the tolerance
//! was measured.

use std::fs;
use std::path::PathBuf;

use avatar_3d::motion::StatusLoop;
use avatar_3d_stage::wgpu;
use avatar_3d_stage::{Background, CreatureSpec, Event, StageView, WgpuRenderer};
use avatar_small_robots::Mood;
use avatar_svg::wild::GENOME_LEN;

use crate::frames::{lavapipe, read_png, root, spread, write_png};
use crate::inline_stage;
use crate::texture::{host_device, host_texture, read_texture, DRAWN_AND_READ};

/// The Wild reference genomes drawn, by their file names in `vectors/wild/`
/// less `.hex`; each is also the creature's key.
const GENOMES: [&str; 2] = ["wild-port-0005", "wild-port-0031"];

/// The Wild version every frame draws its creature at.
const VERSION: u32 = 3;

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
/// in by 0.5 s.
const WORKING_CALLS: u32 = 10;

/// What a frame shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Moment {
    /// The creature neutral, with no status loop, in the stage's first
    /// frame: stage time 0.
    Neutral,
    /// The creature in the Working mood playing the Working status loop,
    /// both set before the first frame, at stage time 1.8 s.
    Working,
    /// The creature at version [`BLOCKED_VERSION`], which draws the Blocked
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

/// The version the `blocked` frames draw their creature at: the first that
/// draws the Blocked mood as worried waiting rather than anger.
const BLOCKED_VERSION: u32 = 5;

/// The tolerance a frame drawn elsewhere is held to: at most
/// [`TOLERANCE_PERCENT`] per cent of its pixels may have a channel more
/// than [`TOLERANCE_LEVELS`] levels (of 255) from the reference. Drawn on
/// an Apple GPU through Metal, the worst of the frames had 0.863% of
/// its pixels more than 4 levels off; the tolerance allows about three
/// and a quarter times that, near the three and a half times the small
/// robots' frames' tolerance (`vectors/robots-3d-frames/`) allows theirs.
const TOLERANCE_LEVELS: u8 = 4;
const TOLERANCE_PERCENT: f64 = 2.75;

/// The README's row for the frames drawn on an Apple GPU through Metal:
/// the share of the worst frame's pixels with a channel more than N levels
/// off, measured with `compare_wild_frames_with_this_adapter`.
const METAL_ROW: &str =
    "| Apple Paravirtual device, Metal | 7.142% | 1.636% | 1.272% | 0.863% | 0.518% | 0.258% | 0.122% | 0.027% |";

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

/// Where the frames are kept.
fn frames_dir() -> PathBuf {
    root().join("vectors/wild-3d-frames")
}

/// A frame's file name.
fn file_name(genome: &str, moment: Moment, size: u32) -> String {
    format!("{genome}-{}-{size}.png", moment.name())
}

/// A Wild reference genome's bytes.
fn genome_bytes(name: &str) -> Vec<u8> {
    let path = root().join(format!("vectors/wild/{name}.hex"));
    let hex = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let hex = hex.trim();
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex digits"))
        .collect();
    assert_eq!(bytes.len(), GENOME_LEN, "{name}: a Wild genome's length");
    bytes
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
    let version = match moment {
        Moment::Blocked => BLOCKED_VERSION,
        Moment::Neutral | Moment::Working => VERSION,
    };
    stage.set_creatures(&[CreatureSpec::wild(genome, genome_bytes(genome), version)]);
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
        "# Wild creatures on lavapipe\n\
         \n\
         Reference frames of two Wild creatures drawn by the 3D stage on lavapipe, Mesa's \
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
         `creature.wild` version {VERSION} (`CreatureSpec::wild`) under its own name as the \
         key, whatever version its corpus row pins, and the `blocked` frames at version \
         {BLOCKED_VERSION}, which draws the Blocked mood as worried waiting rather than anger. \
         Each frame is drawn by a stage of its own, \
         made with `WgpuRenderer::texture_with_device` for `Rgba8UnormSrgb` over \
         `Background::Transparent` and `Stage::new` at the frame's size, scale 1, with \
         `StageOptions {{ build: BuildMode::Inline, build_threads: 1 }}`, then given \
         `set_creatures` with the one creature and `set_view(StageView::Stage {{ key }})` \
         before any render call. The creature is drawn from the first frame, through the \
         stage camera a Wild creature shown alone starts with.\n\
         \n\
         - `neutral`: one call, `render_to_texture({START:.1}, ..)`, which is stage time 0.\n\
         - `working`: `set_state(key, Mood::Working, Some(StatusLoop::Working))` before any \
         render call, then {WORKING_CALLS} calls at target times {START:.1} + {STEP}·i for \
         i = 0 to {last}; the last, at stage time 1.8 s, is the frame. The loop has faded in by \
         then.\n\
         - `blocked`: `set_state(key, Mood::Blocked, None)` before any render call, then the \
         same {WORKING_CALLS} calls; the last, at stage time 1.8 s, is the frame. The mood has \
         blended in by then.\n\
         \n\
         The texture was then copied out.\n\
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
         {METAL_ROW}\n\
         \n\
         lavapipe of the same version drew every frame byte for byte the same. Most pixels a \
         GPU draws differently are a level or two off; the tolerance allows about three and a \
         quarter times the share the Apple GPU had more than 4 levels off, near the three and \
         a half times the small robots' frames' tolerance allows theirs. Another GPU or driver \
         may need more.\n\
         \n\
         ## Minting\n\
         \n\
         The mint draws every frame on lavapipe and writes the frames and this README, so \
         none of them is edited by hand:\n\
         \n\
         \x20   UPDATE_WILD_FRAMES=1 cargo test -p cortexkit-avatar-3d-stage --test gpu \
         wild_frames::mint_wild_reference_frames -- --exact --ignored --nocapture\n\
         \n\
         `wild_frames::the_wild_reference_frames_match_lavapipe` draws them again and checks \
         them against the tolerance wherever lavapipe is present, and says it skipped \
         otherwise.\n",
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
fn the_wild_reference_frames_match_lavapipe() {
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
/// off, for several N, and the worst frame's share at each N.
#[test]
#[ignore = "needs a GPU adapter; prints a measurement"]
fn compare_wild_frames_with_this_adapter() {
    let Some((device, queue)) = host_device() else {
        return;
    };
    println!("adapter: {:?}", device.adapter_info());
    let levels = [0, 1, 2, 4, 8, 16, 32, 64, 128];
    let mut worst = vec![0.0_f64; levels.len()];
    for (genome, moment, size) in shots() {
        let name = file_name(genome, moment, size);
        let (_, stored) = read_png(&frames_dir().join(&name));
        let drawn = draw(&device, &queue, genome, moment, size);
        let spread = spread(&stored, &drawn, &levels);
        for (w, (_, percent)) in worst.iter_mut().zip(&spread) {
            *w = w.max(*percent);
        }
        let row: Vec<String> = spread
            .into_iter()
            .map(|(n, percent)| format!(">{n}: {percent:.3}%"))
            .collect();
        println!("{name}: {}", row.join(", "));
    }
    let row: Vec<String> = levels
        .iter()
        .zip(&worst)
        .map(|(n, percent)| format!(">{n}: {percent:.3}%"))
        .collect();
    println!("worst frame at each level: {}", row.join(", "));
}

/// Draws every frame on lavapipe and writes the frames and the README.
#[test]
#[ignore = "writes vectors/wild-3d-frames/ when UPDATE_WILD_FRAMES=1"]
fn mint_wild_reference_frames() {
    if std::env::var("UPDATE_WILD_FRAMES").as_deref() != Ok("1") {
        eprintln!("skipped: set UPDATE_WILD_FRAMES=1 to write the frames");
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
