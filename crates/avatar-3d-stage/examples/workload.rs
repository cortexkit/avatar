//! The phone's measured workloads, without a window, for profiling what the
//! stage costs per frame and the memory its process holds.
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d-stage --example workload -- stage
//! cargo run --release -p cortexkit-avatar-3d-stage --example workload -- plaza --seconds 60
//! cargo run --release -p cortexkit-avatar-3d-stage --example workload -- stage --offscreen
//! cargo run --release -p cortexkit-avatar-3d-stage --example workload -- mixed --offscreen
//! cargo run --release -p cortexkit-avatar-3d-stage --example workload -- stage --snapshots DIR
//! cargo run --release -p cortexkit-avatar-3d-stage --example workload -- images DIR
//! ```
//!
//! It opens no window and shows nothing on screen. Every workload draws a
//! frame of 1000 × 1000 device pixels at scale 3, over an opaque
//! background, from one render thread, as a phone host drives the stage
//! from its display link:
//!
//! - `stage`: genome 14 of seed 501 shown alone, uncapped;
//! - `plaza`: genomes 0 to 11 of seed 503 in the plaza, capped at 30 fps;
//! - `mixed`: the mixed cast of 42 in the plaza, capped at 30 fps: all four
//!   types the stage draws, 11 Wild++ creatures, 11 Pixel critters, 10
//!   Wild creatures (`creature.wild` version 3) and 10 small robots, as the
//!   stage's four-type plaza test casts them (see `shared/cast.rs`). It
//!   measures the robots-only `plaza`
//!   first, then the mixed cast with the same options, and prints the
//!   render thread's CPU per creature of both side by side.
//!
//! Render calls come at each tick of a 120 Hz clock standing in for the
//! display link; the plaza's cap turns most of them away. On macOS the
//! frames are presented, as on a phone, to a `CAMetalLayer` the example
//! makes and never puts in a window or view ([`Stage::with_surface_unsafe`]),
//! so acquiring and presenting drawables are measured with the rest. With
//! `--offscreen`, or on another system, each frame is read back instead
//! ([`Stage::render_to_image`]).
//!
//! The robots' genomes are the ones the `live` example shows. Every
//! creature stays neutral, with no status loop and no reaction: they idle,
//! blink and breathe. The run draws frames with an empty cast for
//! [`EMPTY_SECONDS`], lists the creatures, waits for every one to be
//! ready, lets [`WARM_UP`] pass, then measures `--seconds` (30 by default)
//! and exits. Over the measured span it prints the frames drawn, the
//! process's CPU time (all threads) and the render thread's per frame and
//! per creature, and what [`Stage::frame_stats`] and
//! [`Stage::memory_report`] say.
//!
//! With `--snapshots DIR` it also saves `footprint` and `vmmap -summary` of
//! its own process (macOS tools) into `DIR` at each step: `start` before
//! anything, `before` once the layer (if any) exists, `device` once the
//! renderer has made its device, queue and pipelines, `stage` once the
//! stage exists and before its first frame, `frames` after the empty
//! frames, `ready` once every robot has been drawn, and `steady` after the
//! measured span.
//!
//! `images DIR` draws the `stage` and `plaza` workloads offscreen, with builds inline and a
//! clock of its own, so every run gives the same frames: [`IMAGE_FRAMES`]
//! frames 1/30 s apart from each workload's first frame with every robot
//! ready, each read back and hashed, with the anchors it published; then
//! what a tap hits on a grid over the last frame. It writes the hashes to
//! `DIR/hashes.txt` and every 30th frame's RGBA bytes beside them, so two
//! builds' frames can be compared byte for byte.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use avatar_3d_stage::{
    Alpha, Background, BuildMode, CreatureSpec, Event, FrameStats, MemoryReport, RenderStatus,
    Series, Stage, StageOptions, StageView, Target, WgpuRenderer,
};
use avatar_small_robots::{Rgb, GENOME_LEN};

/// How to run it.
const USAGE: &str = "\
usage: workload stage|plaza|mixed [--seconds N] [--snapshots DIR] [--offscreen]
       workload images DIR";
/// What `--help` prints after the usage: every workload and option, one per
/// line.
const OPTIONS: &str = "\
workloads:
  stage            one robot shown alone, uncapped
  plaza            twelve robots in the plaza, capped at 30 fps
  mixed            the robots-only plaza, then the mixed cast of 42 of all four types, capped at 30 fps
  images DIR       draw the stage and plaza workloads offscreen; write their frame hashes and every 30th frame to DIR
options:
  --seconds N      how long to measure, in seconds (default 30)
  --snapshots DIR  save memory snapshots of this process into DIR at each step
  --offscreen      read each frame back instead of presenting it
  -h, --help       print this help and exit";

/// The frame, in device pixels, and the device pixels per point.
const FRAME_PX: u32 = 1000;
const SCALE: f64 = 3.0;
/// The robot shown alone: a seed and a genome index.
const STATED: (u64, u64) = (501, 14);
/// The plaza's seed and how many of its genomes, from genome 0.
const PLAZA_SEED: u64 = 503;
const PLAZA_ROBOTS: u64 = 12;
/// The plaza's frame rate cap.
const PLAZA_FPS: u32 = 30;
/// The display link the render calls stand in for, in Hz.
const LINK_HZ: f64 = 120.0;
/// The key of the robot shown alone.
const STAGE_KEY: &str = "stage";
/// Behind every frame, as in the `live` example.
const BACKGROUND: Rgb = Rgb {
    r: 0xf2,
    g: 0xf3,
    b: 0xf5,
};
/// How long frames are drawn with an empty cast before the creatures are
/// listed.
const EMPTY_SECONDS: f64 = 2.0;
/// How long frames are drawn after every robot is ready before measuring.
const WARM_UP: Duration = Duration::from_secs(3);
/// The measured span unless `--seconds` says otherwise.
const SECONDS: f64 = 30.0;
/// The longest `--seconds` taken: a day, well inside what a `Duration`
/// holds, so a large value is refused rather than overflowing.
const MAX_SECONDS: f64 = 86_400.0;
/// How long the creatures may take to be ready.
const READY_WITHIN: Duration = Duration::from_secs(60);
/// Frames each workload draws in `images`, and every how many one is saved.
const IMAGE_FRAMES: u32 = 150;
const SAVE_EVERY: u32 = 30;
/// The render thread's CPU per creature in the mixed cast, over the
/// robots-only plaza's, above which the measurement is to be reported for
/// review: it is printed, never a failure.
const MIXED_LIMIT: f64 = 1.5;

/// Genome `index` of the sheet drawn with `seed`, as avatar-3d-wgpu's
/// `review_sheets` example derives its robots': the BLAKE3 extendable
/// output of the text `avatar random_sheet genome`, keyed by the seed and
/// the index as little-endian u64 values followed by 16 zero bytes.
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

/// A measured workload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Workload {
    /// One robot shown alone, uncapped.
    Stage,
    /// Twelve robots in the plaza at 30 fps.
    Plaza,
    /// The mixed cast of 42 of all four types in the plaza at 30 fps.
    Mixed,
}

impl Workload {
    fn name(self) -> &'static str {
        match self {
            Self::Stage => "stage",
            Self::Plaza => "plaza",
            Self::Mixed => "mixed",
        }
    }

    /// The cast and the view.
    fn cast(self) -> (Vec<CreatureSpec>, StageView) {
        match self {
            Self::Stage => (
                vec![CreatureSpec::small_robot(
                    STAGE_KEY,
                    genome(STATED.0, STATED.1),
                )],
                StageView::Stage {
                    key: STAGE_KEY.to_owned(),
                },
            ),
            Self::Plaza => (
                (0..PLAZA_ROBOTS)
                    .map(|i| CreatureSpec::small_robot(format!("plaza-{i}"), genome(PLAZA_SEED, i)))
                    .collect(),
                StageView::Plaza,
            ),
            Self::Mixed => (cast::mixed_cast(), StageView::Plaza),
        }
    }

    /// The fps cap: 0 for none.
    fn max_fps(self) -> u32 {
        match self {
            Self::Stage => 0,
            Self::Plaza | Self::Mixed => PLAZA_FPS,
        }
    }
}

/// What the command line asks for.
enum Mode {
    Measure {
        workload: Workload,
        seconds: f64,
        snapshots: Option<PathBuf>,
        offscreen: bool,
    },
    Images(PathBuf),
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Mode, String> {
    let first = args.next().ok_or("no workload")?;
    let workload = match first.as_str() {
        "stage" => Workload::Stage,
        "plaza" => Workload::Plaza,
        "mixed" => Workload::Mixed,
        "images" => {
            let dir = args.next().ok_or("images needs a directory")?;
            return match args.next() {
                None => Ok(Mode::Images(PathBuf::from(dir))),
                Some(other) => Err(format!("unknown argument {other}")),
            };
        }
        other => return Err(format!("unknown workload {other}")),
    };
    let mut seconds = SECONDS;
    let mut snapshots = None;
    let mut offscreen = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--seconds" => {
                let n = args.next().ok_or("--seconds needs a number")?;
                seconds = n
                    .parse()
                    .ok()
                    .filter(|s: &f64| s.is_finite() && *s > 0.0 && *s <= MAX_SECONDS)
                    .ok_or_else(|| {
                        format!("--seconds {n}: not a number of seconds from 0 to {MAX_SECONDS}")
                    })?;
            }
            "--snapshots" => {
                snapshots = Some(PathBuf::from(
                    args.next().ok_or("--snapshots needs a directory")?,
                ));
            }
            "--offscreen" => offscreen = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(Mode::Measure {
        workload,
        seconds,
        snapshots,
        offscreen,
    })
}

/// CPU time in seconds: the whole process's and the calling thread's.
#[path = "shared/cpu_time.rs"]
mod cpu_time;

/// The mixed cast of all four creature types.
#[path = "shared/cast.rs"]
mod cast;

/// A `CAMetalLayer` that no window or view shows, made through the
/// Objective-C runtime: the kind of surface a phone host hands the stage,
/// here presented to without ever reaching the screen.
#[cfg(target_os = "macos")]
mod layer {
    use std::ffi::{c_char, c_void, CStr};

    #[link(name = "QuartzCore", kind = "framework")]
    extern "C" {}

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    /// Sends `receiver` the message `selector`, which takes no arguments
    /// and returns an object.
    ///
    /// # Safety
    ///
    /// `receiver` must be an object or class that answers `selector` so.
    unsafe fn send(receiver: *mut c_void, selector: &CStr) -> *mut c_void {
        type Send0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        // SAFETY: `objc_msgSend` is called with the signature of the method
        // it reaches, which the caller vouches for.
        unsafe {
            let send = std::mem::transmute::<unsafe extern "C" fn(), Send0>(objc_msgSend);
            send(receiver, sel_registerName(selector.as_ptr()))
        }
    }

    /// A new layer, which the process keeps until it ends; `None` when it
    /// could not be made.
    pub fn new() -> Option<*mut c_void> {
        // SAFETY: `+alloc` and `-init` take no arguments and return an
        // object, the class first, then its new instance.
        unsafe {
            let class = objc_getClass(c"CAMetalLayer".as_ptr());
            if class.is_null() {
                return None;
            }
            let layer = send(send(class, c"alloc"), c"init");
            (!layer.is_null()).then_some(layer)
        }
    }
}

/// Where `--snapshots` saves its files, numbered in the order taken.
struct Snapshots {
    dir: PathBuf,
    taken: AtomicU64,
}

impl Snapshots {
    fn new(dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Self {
            dir: dir.to_owned(),
            taken: AtomicU64::new(0),
        })
    }

    /// Saves `footprint` and `vmmap -summary` of this process as step
    /// `name`.
    fn take(&self, name: &str) {
        let n = self.taken.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id().to_string();
        for (tool, args) in [
            ("footprint", vec!["--pid", pid.as_str()]),
            ("vmmap", vec!["-summary", pid.as_str()]),
        ] {
            let path = self.dir.join(format!("{n}-{name}.{tool}.txt"));
            match Command::new(tool).args(&args).output() {
                Ok(out) => {
                    let mut text = out.stdout;
                    text.extend_from_slice(&out.stderr);
                    if let Err(e) = std::fs::write(&path, text) {
                        eprintln!("workload: {}: {e}", path.display());
                    }
                }
                Err(e) => eprintln!("workload: {tool}: {e}"),
            }
        }
        println!("snapshot {n}: {name}");
    }
}

fn ms(series: &Series) -> String {
    match series.times {
        Some(t) => format!(
            "p50 {:.3} ms, p99 {:.3} ms, max {:.3} ms ({} frames)",
            1e3 * t.p50,
            1e3 * t.p99,
            1e3 * t.max,
            series.count
        ),
        None => "no samples".to_owned(),
    }
}

fn mb(bytes: u64) -> String {
    format!("{:.2} MB", bytes as f64 / 1e6)
}

/// Prints the stage's own statistics and memory figures.
fn print_stage(stats: &FrameStats, memory: &MemoryReport) {
    println!(
        "  frame_stats cpu (entry to submit, less the drawable wait): {}",
        ms(&stats.cpu)
    );
    println!(
        "  frame_stats acquire (drawable wait): {}",
        ms(&stats.acquire)
    );
    println!("  frame_stats gpu (scene pass): {}", ms(&stats.gpu));
    println!("  frame_stats readback: {}", ms(&stats.readback));
    println!(
        "  frame_stats gpu_memory_bytes: {}; frames dropped {}",
        mb(stats.gpu_memory_bytes),
        stats.frames_dropped
    );
    println!(
        "  memory_report: layers {} (resident {}), targets {}, meshes {}, CPU pixels {}",
        mb(memory.layers.current),
        mb(memory.resident_layers.current),
        mb(memory.targets.current),
        mb(memory.meshes.current),
        mb(memory.cpu_pixels.current)
    );
}

/// What the render thread is to run.
struct Run {
    workload: Workload,
    seconds: f64,
    snapshots: Option<Snapshots>,
}

/// Render calls by outcome, with the render thread's CPU time and the
/// wall-clock time spent in them.
#[derive(Clone, Copy, Debug, Default)]
struct Calls {
    drawn: u64,
    not_due: u64,
    surface_lost: u64,
    /// Seconds of the render thread's CPU in calls that drew, and in the
    /// rest.
    drawn_cpu: f64,
    other_cpu: f64,
    /// Seconds of wall-clock time in calls that drew.
    drawn_wall: f64,
}

impl Calls {
    /// The calls made since `before`.
    fn since(&self, before: &Self) -> Self {
        Self {
            drawn: self.drawn - before.drawn,
            not_due: self.not_due - before.not_due,
            surface_lost: self.surface_lost - before.surface_lost,
            drawn_cpu: self.drawn_cpu - before.drawn_cpu,
            other_cpu: self.other_cpu - before.other_cpu,
            drawn_wall: self.drawn_wall - before.drawn_wall,
        }
    }
}

/// Makes render calls at each tick of a [`LINK_HZ`] clock, as a display
/// link calls a phone host, with the tick's time as `target_time`.
struct Link<'a> {
    stage: &'a Stage<WgpuRenderer>,
    clock: Instant,
    tick: u64,
    calls: Calls,
}

impl Link<'_> {
    /// Sleeps until the next tick and makes its render call; whether it
    /// drew a frame.
    fn call(&mut self) -> Result<bool, String> {
        self.tick += 1;
        let now = self.clock.elapsed().as_secs_f64();
        if self.tick as f64 / LINK_HZ <= now {
            // Behind: skip to the first tick still to come, as a display link
            // does, so no call is made for a time already past.
            self.tick = (now * LINK_HZ).floor() as u64 + 1;
        }
        let at = self.tick as f64 / LINK_HZ;
        let wait = at - self.clock.elapsed().as_secs_f64();
        if wait > 0.0 {
            thread::sleep(Duration::from_secs_f64(wait));
        }
        let cpu = cpu_time::thread();
        let wall = Instant::now();
        let result = match self.stage.target() {
            Target::Surface => self.stage.render_to_surface(at),
            Target::Image => self.stage.render_to_image(at).map(|_| ()),
            Target::Texture => unreachable!("the workloads draw into no host texture"),
        };
        let wall = wall.elapsed().as_secs_f64();
        let cpu = cpu.zip(cpu_time::thread()).map_or(0.0, |(a, b)| b - a);
        if result.is_ok() {
            self.calls.drawn_cpu += cpu;
            self.calls.drawn_wall += wall;
        } else {
            self.calls.other_cpu += cpu;
        }
        match result {
            Ok(()) => {
                self.calls.drawn += 1;
                Ok(true)
            }
            Err(RenderStatus::NotDue) => {
                self.calls.not_due += 1;
                Ok(false)
            }
            Err(RenderStatus::SurfaceLost) => {
                self.calls.surface_lost += 1;
                Ok(false)
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// Calls for `span` of wall-clock time.
    fn run_for(&mut self, span: Duration) -> Result<(), String> {
        let end = Instant::now() + span;
        while Instant::now() < end {
            self.call()?;
        }
        Ok(())
    }
}

/// The render thread's run: empty frames, the creatures listed and drawn
/// until ready, a warm-up, then the measured span. Returns the render
/// thread's CPU time per creature per frame drawn over the measured span, in
/// seconds: the CPU of every render call, drawing or not, over the frames
/// drawn and the creatures listed.
fn drive(stage: &Stage<WgpuRenderer>, run: &Run) -> Result<f64, String> {
    let snapshot = |name: &str| {
        if let Some(s) = &run.snapshots {
            s.take(name);
        }
    };
    stage.set_max_fps(run.workload.max_fps());
    let mut link = Link {
        stage,
        clock: Instant::now(),
        tick: 0,
        calls: Calls::default(),
    };
    link.run_for(Duration::from_secs_f64(EMPTY_SECONDS))?;
    snapshot("frames");

    let (specs, view) = run.workload.cast();
    let mut waiting: Vec<String> = specs.iter().map(|s| s.key.clone()).collect();
    stage.set_view(view);
    stage.set_creatures(&specs);
    let listed = Instant::now();
    while !waiting.is_empty() {
        if listed.elapsed() > READY_WITHIN {
            return Err(format!(
                "{waiting:?} not ready within {READY_WITHIN:?}; calls so far: {:?}",
                link.calls
            ));
        }
        link.call()?;
        for event in stage.events() {
            match event {
                Event::Ready { key, .. } => waiting.retain(|k| *k != key),
                Event::Skipped { key, reason, .. } => {
                    return Err(format!("{key} was skipped: {reason:?}"))
                }
                _ => {}
            }
        }
    }
    println!(
        "ready: {} creatures after {:.2} s",
        specs.len(),
        listed.elapsed().as_secs_f64()
    );
    snapshot("ready");
    link.run_for(WARM_UP)?;

    let before = link.calls;
    let cpu_start = cpu_time::process();
    let start = Instant::now();
    link.run_for(Duration::from_secs_f64(run.seconds))?;
    let elapsed = start.elapsed().as_secs_f64();
    let cpu_end = cpu_time::process();
    let calls = link.calls.since(&before);
    let drawn = calls.drawn.max(1) as f64;
    let stats = stage.frame_stats();
    let memory = stage.memory_report();

    let mut out = String::new();
    let _ = writeln!(
        out,
        "[{}] {FRAME_PX} x {FRAME_PX} px at scale {SCALE}, {} creatures, cap {} fps, {:?} target; measured {elapsed:.1} s",
        run.workload.name(),
        specs.len(),
        run.workload.max_fps(),
        stage.target(),
    );
    let _ = writeln!(
        out,
        "  frames drawn {} ({:.1} fps); calls not due {}, surface lost {}",
        calls.drawn,
        calls.drawn as f64 / elapsed,
        calls.not_due,
        calls.surface_lost,
    );
    match cpu_start.zip(cpu_end) {
        Some((a, b)) => {
            let cpu = b - a;
            let _ = writeln!(
                out,
                "  process CPU {cpu:.2} s: {:.1}% of a core, {:.3} ms per frame drawn",
                100.0 * cpu / elapsed,
                1e3 * cpu / drawn,
            );
        }
        None => out.push_str("  process CPU: no clock\n"),
    }
    let _ = writeln!(
        out,
        "  render thread in calls that drew: CPU {:.3} ms, wall {:.3} ms per frame; in the other calls: CPU {:.3} ms per frame drawn",
        1e3 * calls.drawn_cpu / drawn,
        1e3 * calls.drawn_wall / drawn,
        1e3 * calls.other_cpu / drawn,
    );
    let creatures = specs.len().max(1) as f64;
    let per_creature = (calls.drawn_cpu + calls.other_cpu) / drawn / creatures;
    let _ = writeln!(
        out,
        "  render thread per creature: CPU {:.2} us per frame drawn, every call counted, over {} creatures",
        1e6 * per_creature,
        specs.len(),
    );
    print!("{out}");
    print_stage(&stats, &memory);
    snapshot("steady");
    Ok(per_creature)
}

/// The renderer a measured run draws with: presenting to `layer`, a
/// `CAMetalLayer` no window shows, when there is one; otherwise reading
/// frames back.
fn renderer(layer: Option<*mut std::ffi::c_void>) -> Result<WgpuRenderer, String> {
    #[cfg(target_os = "macos")]
    if let Some(layer) = layer {
        let target = avatar_3d_stage::wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer);
        // SAFETY: the layer is never released, so it outlives the
        // renderer.
        return unsafe {
            WgpuRenderer::with_surface_unsafe(target, Background::Opaque(BACKGROUND))
        }
        .map_err(|e| e.to_string());
    }
    #[cfg(not(target_os = "macos"))]
    let _ = layer;
    WgpuRenderer::offscreen(Background::Opaque(BACKGROUND), Alpha::Straight)
        .map_err(|e| e.to_string())
}

/// Measures `workload` for `seconds`; the render thread's CPU per creature
/// per frame drawn, in seconds, as [`drive`] returns it.
fn measure(
    workload: Workload,
    seconds: f64,
    snapshots: Option<Snapshots>,
    offscreen: bool,
) -> Result<f64, String> {
    let snapshot = |name: &str| {
        if let Some(s) = &snapshots {
            s.take(name);
        }
    };
    snapshot("start");
    #[cfg(target_os = "macos")]
    let layer = match offscreen {
        true => None,
        false => Some(layer::new().ok_or("no CAMetalLayer could be made")?),
    };
    #[cfg(not(target_os = "macos"))]
    let layer = {
        let _ = offscreen;
        None
    };
    snapshot("before");
    let renderer = renderer(layer)?;
    let adapter = renderer.adapter();
    println!("workload: {} on {:?}", adapter.name, adapter.backend);
    snapshot("device");
    let stage = Stage::new(renderer, FRAME_PX, FRAME_PX, SCALE, StageOptions::default())
        .map_err(|e| e.to_string())?;
    snapshot("stage");
    let run = Run {
        workload,
        seconds,
        snapshots,
    };
    // One render thread makes every render call, as a host's display link
    // does; the stage is dropped here after it ends.
    thread::scope(|scope| {
        thread::Builder::new()
            .name("workload render".to_owned())
            .spawn_scoped(scope, || drive(&stage, &run))
            .map_err(|e| format!("start the render thread: {e}"))?
            .join()
            .map_err(|_| "the render thread panicked".to_owned())?
    })
}

/// Draws the `stage` and `plaza` workloads offscreen with builds inline and a clock of its
/// own, and writes each frame's hash, and every [`SAVE_EVERY`]th frame's
/// bytes, into `dir`.
fn images(dir: &Path) -> Result<(), String> {
    use avatar_3d::motion::Reaction;
    use avatar_small_robots::Mood;

    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut hashes = String::new();
    let variants = [
        ("opaque", Background::Opaque(BACKGROUND), Alpha::Straight),
        ("transparent", Background::Transparent, Alpha::Premultiplied),
    ];
    for workload in [Workload::Stage, Workload::Plaza] {
        for (variant, background, alpha) in variants {
            let renderer = WgpuRenderer::offscreen(background, alpha).map_err(|e| e.to_string())?;
            let options = StageOptions {
                build: BuildMode::Inline,
                ..StageOptions::default()
            };
            let stage = Stage::new(renderer, FRAME_PX, FRAME_PX, SCALE, options)
                .map_err(|e| e.to_string())?;
            stage.set_max_fps(workload.max_fps());
            let (specs, view) = workload.cast();
            let keys: Vec<String> = specs.iter().map(|s| s.key.clone()).collect();
            stage.set_view(view);
            stage.set_creatures(&specs);
            let step = 1.0 / 30.0;
            let mut t = 0.0;
            let mut waiting = keys.clone();
            let mut tries = 0;
            while !waiting.is_empty() {
                tries += 1;
                if tries > 600 {
                    return Err(format!("{waiting:?} not ready after {tries} frames"));
                }
                t += step;
                stage.render_to_image(t).map_err(|e| e.to_string())?;
                for event in stage.events() {
                    if let Event::Ready { key, .. } = event {
                        waiting.retain(|k| *k != key);
                    }
                }
            }
            for frame in 0..IMAGE_FRAMES {
                // A reaction, then a mood with a face set of its own, so
                // faces are drawn, rasterized and switched.
                if frame == 30 {
                    for key in &keys {
                        stage.play(key, Reaction::Hello);
                    }
                }
                if frame == 90 {
                    for key in &keys {
                        stage.set_state(key, Mood::Happy, None);
                    }
                }
                t += step;
                let image = stage.render_to_image(t).map_err(|e| e.to_string())?;
                let name = format!("{}-{variant}-{frame:03}", workload.name());
                let _ = writeln!(hashes, "{name} {}", blake3::hash(&image.pixels).to_hex());
                // The anchors the frame published, to the bit.
                let mut anchors = blake3::Hasher::new();
                for a in stage.anchors() {
                    anchors.update(a.key.as_bytes());
                    anchors.update(a.name.as_bytes());
                    anchors.update(&a.x.to_bits().to_le_bytes());
                    anchors.update(&a.y.to_bits().to_le_bytes());
                    anchors.update(&[u8::from(a.visible)]);
                }
                let _ = writeln!(hashes, "{name}-anchors {}", anchors.finalize().to_hex());
                if frame % SAVE_EVERY == 0 {
                    let path = dir.join(format!("{name}.rgba"));
                    std::fs::write(&path, &image.pixels)
                        .map_err(|e| format!("{}: {e}", path.display()))?;
                }
            }
            // What a tap hits across the last frame, on a grid of points;
            // each hit queues a poke, which no later frame draws.
            let mut taps = blake3::Hasher::new();
            let points = f64::from(FRAME_PX) / SCALE;
            for row in 0..60 {
                for column in 0..60 {
                    let x = points * f64::from(column) / 60.0;
                    let y = points * f64::from(row) / 60.0;
                    let hit = stage.tap(x, y).unwrap_or_default();
                    taps.update(hit.as_bytes());
                    taps.update(b"|");
                }
            }
            let _ = writeln!(
                hashes,
                "{}-{variant}-taps {}",
                workload.name(),
                taps.finalize().to_hex()
            );
            println!(
                "images: {} {variant}: {IMAGE_FRAMES} frames after {tries} to be ready",
                workload.name()
            );
        }
    }
    let path = dir.join("hashes.txt");
    std::fs::write(&path, hashes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Measures `workload`; for the mixed cast, the robots-only plaza first and
/// then the mixed cast, each `seconds` long, with their render threads' CPU
/// per creature side by side. `--snapshots` covers the mixed run alone.
fn measured(
    workload: Workload,
    seconds: f64,
    snapshots: Option<Snapshots>,
    offscreen: bool,
) -> Result<(), String> {
    if workload != Workload::Mixed {
        return measure(workload, seconds, snapshots, offscreen).map(drop);
    }
    let robots = measure(Workload::Plaza, seconds, None, offscreen)?;
    let mixed = measure(Workload::Mixed, seconds, snapshots, offscreen)?;
    let ratio = mixed / robots;
    println!(
        "[mixed against plaza] render thread per creature: mixed {:.2} us, robots-only plaza {:.2} us per frame drawn: {ratio:.2} times the robots-only run's{}",
        1e6 * mixed,
        1e6 * robots,
        if ratio > MIXED_LIMIT {
            format!("; above {MIXED_LIMIT} times, to be reported")
        } else {
            String::new()
        },
    );
    Ok(())
}

fn main() -> ExitCode {
    // Help wins wherever it appears, for every workload, even where a flag
    // expects its value.
    if std::env::args()
        .skip(1)
        .any(|arg| arg == "--help" || arg == "-h")
    {
        println!("{USAGE}\n\n{OPTIONS}");
        return ExitCode::SUCCESS;
    }
    let mode = match parse(std::env::args().skip(1)) {
        Ok(mode) => mode,
        Err(e) => {
            eprintln!("workload: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = match mode {
        Mode::Images(dir) => images(&dir),
        Mode::Measure {
            workload,
            seconds,
            snapshots,
            offscreen,
        } => snapshots
            .as_deref()
            .map(Snapshots::new)
            .transpose()
            .and_then(|snapshots| measured(workload, seconds, snapshots, offscreen)),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("workload: {e}");
            ExitCode::from(1)
        }
    }
}
