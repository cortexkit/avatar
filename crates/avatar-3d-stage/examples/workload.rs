//! The phone's measured workloads on a desktop window, for profiling what
//! the stage costs per frame and the memory its process holds.
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d-stage --example workload -- stage
//! cargo run --release -p cortexkit-avatar-3d-stage --example workload -- plaza --seconds 60
//! cargo run --release -p cortexkit-avatar-3d-stage --example workload -- stage --snapshots DIR
//! cargo run --release -p cortexkit-avatar-3d-stage --example workload -- images DIR
//! ```
//!
//! Both window workloads draw a frame of 1000 × 1000 device pixels at scale
//! 3 on the window's surface, over an opaque background, from one render
//! thread, as a phone host drives the stage from its display link:
//!
//! - `stage`: genome 14 of seed 501 shown alone, uncapped, so presentation
//!   paces the frames at the display's refresh rate;
//! - `plaza`: genomes 0 to 11 of seed 503 in the plaza, capped at 30 fps,
//!   with a render call at each tick of a 120 Hz clock standing in for the
//!   display link, most of which the cap turns away.
//!
//! The genomes are the ones the `live` example shows. Every robot stays
//! neutral, with no status loop and no reaction: the robots idle, blink and
//! breathe. The run draws frames with an empty cast for
//! [`EMPTY_SECONDS`], lists the robots, waits for every one to be ready,
//! lets [`WARM_UP`] pass, then measures `--seconds` (30 by default) and
//! exits. Over the measured span it prints the frames drawn, the process's
//! CPU time (all threads, from `ps`) per second and per frame, and what
//! [`Stage::frame_stats`] and [`Stage::memory_report`] say.
//!
//! With `--snapshots DIR` it also saves `footprint` and `vmmap --summary`
//! of its own process (macOS tools) into `DIR` at each step: `start`
//! before the window, `window` once the window and its surface exist,
//! `stage` once the stage exists and before its first frame, `frames`
//! after the empty frames, `ready` once every robot has been drawn, and
//! `steady` after the measured span.
//!
//! `images DIR` opens no window. It draws both workloads offscreen, with
//! builds inline and a clock of its own, so every run gives the same
//! frames: [`IMAGE_FRAMES`] frames 1/30 s apart from each workload's first
//! frame with every robot ready, each read back and hashed, with the
//! anchors it published; then what a tap hits on a grid over the last
//! frame. It writes the hashes to `DIR/hashes.txt` and every 30th frame's
//! RGBA bytes beside them, so two builds' frames can be compared byte for
//! byte.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use avatar_3d_stage::{
    wgpu, Background, BuildMode, CreatureSpec, Event, MemoryReport, RenderStatus, Series, Stage,
    StageOptions, StageView, WgpuRenderer,
};
use avatar_3d_stage::{Alpha, FrameStats};
use avatar_small_robots::{Rgb, GENOME_LEN};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId, WindowLevel};

/// How to run it.
const USAGE: &str = "\
usage: workload stage|plaza [--seconds N] [--snapshots DIR]
       workload images DIR";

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
/// The display link the plaza's render calls stand in for, in Hz.
const LINK_HZ: f64 = 120.0;
/// The key of the robot shown alone.
const STAGE_KEY: &str = "stage";
/// Behind every frame, as in the `live` example.
const BACKGROUND: Rgb = Rgb {
    r: 0xf2,
    g: 0xf3,
    b: 0xf5,
};
/// How long frames are drawn with an empty cast before the robots are
/// listed.
const EMPTY_SECONDS: f64 = 2.0;
/// How long frames are drawn after every robot is ready before measuring.
const WARM_UP: Duration = Duration::from_secs(3);
/// The measured span unless `--seconds` says otherwise.
const SECONDS: f64 = 30.0;
/// How long the robots may take to be ready.
const READY_WITHIN: Duration = Duration::from_secs(60);
/// Frames each workload draws in `images`, and every how many one is saved.
const IMAGE_FRAMES: u32 = 150;
const SAVE_EVERY: u32 = 30;

/// Genome `index` of the sheet drawn with `seed`, as the review sheets
/// derive their robots': the BLAKE3 extendable output of the text `avatar
/// random_sheet genome`, keyed by the seed and the index as little-endian
/// u64 values followed by 16 zero bytes.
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

/// A window workload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Workload {
    /// One robot shown alone, uncapped.
    Stage,
    /// Twelve robots in the plaza at 30 fps.
    Plaza,
}

impl Workload {
    fn name(self) -> &'static str {
        match self {
            Self::Stage => "stage",
            Self::Plaza => "plaza",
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
        }
    }

    /// The fps cap: 0 for none.
    fn max_fps(self) -> u32 {
        match self {
            Self::Stage => 0,
            Self::Plaza => PLAZA_FPS,
        }
    }
}

/// What the command line asks for.
enum Mode {
    Window {
        workload: Workload,
        seconds: f64,
        snapshots: Option<PathBuf>,
    },
    Images(PathBuf),
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Mode, String> {
    let first = args.next().ok_or("no workload")?;
    let workload = match first.as_str() {
        "stage" => Workload::Stage,
        "plaza" => Workload::Plaza,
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
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--seconds" => {
                let n = args.next().ok_or("--seconds needs a number")?;
                seconds = n
                    .parse()
                    .ok()
                    .filter(|s: &f64| s.is_finite() && *s > 0.0)
                    .ok_or_else(|| format!("--seconds {n}: not a number of seconds"))?;
            }
            "--snapshots" => {
                snapshots = Some(PathBuf::from(
                    args.next().ok_or("--snapshots needs a directory")?,
                ));
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(Mode::Window {
        workload,
        seconds,
        snapshots,
    })
}

/// CPU time in seconds, from the C library's `clock_gettime`: the whole
/// process's, all threads together, and the calling thread's alone.
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod cpu_time {
    #[repr(C)]
    struct Timespec {
        tv_sec: i64,
        tv_nsec: i64,
    }

    extern "C" {
        fn clock_gettime(clock: i32, time: *mut Timespec) -> i32;
    }

    #[cfg(target_os = "macos")]
    const PROCESS: i32 = 12;
    #[cfg(target_os = "macos")]
    const THREAD: i32 = 16;
    #[cfg(target_os = "linux")]
    const PROCESS: i32 = 2;
    #[cfg(target_os = "linux")]
    const THREAD: i32 = 3;

    fn read(clock: i32) -> Option<f64> {
        let mut time = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `time` is a timespec the call may write.
        let status = unsafe { clock_gettime(clock, &mut time) };
        (status == 0).then(|| time.tv_sec as f64 + time.tv_nsec as f64 * 1e-9)
    }

    pub fn process() -> Option<f64> {
        read(PROCESS)
    }

    pub fn thread() -> Option<f64> {
        read(THREAD)
    }
}

/// Without a known clock, no CPU times.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod cpu_time {
    pub fn process() -> Option<f64> {
        None
    }

    pub fn thread() -> Option<f64> {
        None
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

    /// Saves `footprint` and `vmmap --summary` of this process as step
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
    println!("  frame_stats cpu (entry to submit): {}", ms(&stats.cpu));
    println!("  frame_stats gpu (scene pass): {}", ms(&stats.gpu));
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
    snapshots: Option<Arc<Snapshots>>,
    /// Set when the window closes, to end the run early.
    stop: Arc<AtomicBool>,
}

/// Wakes the window's thread: the run is over.
#[derive(Debug)]
struct Done;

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
    stop: &'a AtomicBool,
    clock: Instant,
    tick: u64,
    calls: Calls,
}

impl Link<'_> {
    /// Sleeps until the next tick and makes its render call; whether it
    /// drew a frame.
    fn call(&mut self) -> Result<bool, String> {
        if self.stop.load(Ordering::Relaxed) {
            return Err("the window was closed".to_owned());
        }
        self.tick += 1;
        let at = self.tick as f64 / LINK_HZ;
        let wait = at - self.clock.elapsed().as_secs_f64();
        if wait > 0.0 {
            thread::sleep(Duration::from_secs_f64(wait));
        } else {
            // Behind: the next tick is the first one still to come.
            self.tick = (self.clock.elapsed().as_secs_f64() * LINK_HZ) as u64;
        }
        let cpu = cpu_time::thread();
        let wall = Instant::now();
        let result = self.stage.render_to_surface(at);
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

/// The render thread's run: empty frames, the robots listed and drawn
/// until ready, a warm-up, then the measured span.
fn drive(stage: &Stage<WgpuRenderer>, run: &Run) -> Result<(), String> {
    let snapshot = |name: &str| {
        if let Some(s) = &run.snapshots {
            s.take(name);
        }
    };
    stage.set_max_fps(run.workload.max_fps());
    let mut link = Link {
        stage,
        stop: &run.stop,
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
        "ready: {} robots after {:.2} s",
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
        "[{}] {FRAME_PX} x {FRAME_PX} px at scale {SCALE}, {} robots, cap {} fps; measured {elapsed:.1} s",
        run.workload.name(),
        specs.len(),
        run.workload.max_fps(),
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
    print!("{out}");
    print_stage(&stats, &memory);
    snapshot("steady");
    Ok(())
}

/// The window, the stage drawing on it, and the render thread.
struct Running {
    _window: Arc<Window>,
    stage: Arc<Stage<WgpuRenderer>>,
    stop: Arc<AtomicBool>,
    render: Option<JoinHandle<Result<(), String>>>,
}

/// The window's thread.
struct App {
    workload: Workload,
    seconds: f64,
    snapshots: Option<Arc<Snapshots>>,
    proxy: EventLoopProxy<Done>,
    running: Option<Running>,
    failed: bool,
}

impl App {
    fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<Running, String> {
        // Kept above other windows: a window the display does not show gets
        // no drawables at the display's pace, and its frames time out.
        let attributes = Window::default_attributes()
            .with_title(format!(
                "avatar 3D stage workload: {}",
                self.workload.name()
            ))
            .with_inner_size(PhysicalSize::new(FRAME_PX, FRAME_PX))
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop);
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|e| format!("open the window: {e}"))?,
        );
        let size = window.inner_size();
        if (size.width, size.height) != (FRAME_PX, FRAME_PX) {
            println!(
                "workload: the window is {} x {} px, not {FRAME_PX} x {FRAME_PX}",
                size.width, size.height
            );
        }
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(
                Box::new(event_loop.owned_display_handle()),
            ));
        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|e| format!("the window's surface: {e}"))?;
        if let Some(s) = &self.snapshots {
            s.take("window");
        }
        let renderer =
            WgpuRenderer::with_surface(instance, surface, Background::Opaque(BACKGROUND))
                .map_err(|e| e.to_string())?;
        let adapter = renderer.adapter();
        println!("workload: {} on {:?}", adapter.name, adapter.backend);
        let stage = Stage::new(
            renderer,
            size.width,
            size.height,
            SCALE,
            StageOptions::default(),
        )
        .map_err(|e| e.to_string())?;
        if let Some(s) = &self.snapshots {
            s.take("stage");
        }
        let stage = Arc::new(stage);
        let stop = Arc::new(AtomicBool::new(false));
        let run = Run {
            workload: self.workload,
            seconds: self.seconds,
            snapshots: self.snapshots.clone(),
            stop: Arc::clone(&stop),
        };
        let proxy = self.proxy.clone();
        let render = {
            let stage = Arc::clone(&stage);
            thread::Builder::new()
                .name("workload render".to_owned())
                .spawn(move || {
                    let result = drive(&stage, &run);
                    // Fails only once the event loop has ended.
                    let _ = proxy.send_event(Done);
                    result
                })
                .map_err(|e| format!("start the render thread: {e}"))?
        };
        Ok(Running {
            _window: window,
            stage,
            stop,
            render: Some(render),
        })
    }

    /// Waits for the render thread, then drops the stage on this thread.
    fn finish(&mut self) {
        let Some(mut running) = self.running.take() else {
            return;
        };
        if let Some(render) = running.render.take() {
            match render.join() {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    eprintln!("workload: {e}");
                    self.failed = true;
                }
                Err(_) => {
                    eprintln!("workload: the render thread panicked");
                    self.failed = true;
                }
            }
        }
    }
}

impl ApplicationHandler<Done> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        match self.start(event_loop) {
            Ok(running) => self.running = Some(running),
            Err(e) => {
                eprintln!("workload: {e}");
                self.failed = true;
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, _: Done) {
        event_loop.exit();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            // Ends the run early.
            WindowEvent::CloseRequested => {
                if let Some(running) = &self.running {
                    running.stop.store(true, Ordering::Relaxed);
                }
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(running) = &self.running {
                    // The scale is the phone's, whatever the display's.
                    if running
                        .stage
                        .resize(size.width, size.height, SCALE)
                        .is_err()
                    {
                        eprintln!("workload: the resize was refused");
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(ControlFlow::Wait);
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.finish();
    }
}

/// Draws both workloads offscreen with builds inline and a clock of its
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
                    let (x, y) = (
                        points * f64::from(column) / 60.0,
                        points * f64::from(row) / 60.0,
                    );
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

fn main() -> ExitCode {
    let mode = match parse(std::env::args().skip(1)) {
        Ok(mode) => mode,
        Err(e) => {
            eprintln!("workload: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let (workload, seconds, snapshots) = match mode {
        Mode::Images(dir) => {
            return match images(&dir) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("workload: {e}");
                    ExitCode::from(1)
                }
            }
        }
        Mode::Window {
            workload,
            seconds,
            snapshots,
        } => (workload, seconds, snapshots),
    };
    let snapshots = match snapshots.as_deref().map(Snapshots::new).transpose() {
        Ok(s) => s.map(Arc::new),
        Err(e) => {
            eprintln!("workload: {e}");
            return ExitCode::from(2);
        }
    };
    if let Some(s) = &snapshots {
        s.take("start");
    }
    let event_loop = match EventLoop::<Done>::with_user_event().build() {
        Ok(event_loop) => event_loop,
        Err(e) => {
            eprintln!("workload: {e}");
            return ExitCode::from(1);
        }
    };
    let mut app = App {
        workload,
        seconds,
        snapshots,
        proxy: event_loop.create_proxy(),
        running: None,
        failed: false,
    };
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("workload: {e}");
        return ExitCode::from(1);
    }
    app.finish();
    if app.failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
