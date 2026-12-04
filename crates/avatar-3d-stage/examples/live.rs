//! A desktop reference host for the 3D stage: a window on the small robots,
//! driven through [`Stage`] alone, as the phone and desktop apps drive it.
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d-stage --example live
//! cargo run --release -p cortexkit-avatar-3d-stage --example live -- --offscreen
//! cargo run --release -p cortexkit-avatar-3d-stage --example live -- --offscreen --frames 3
//! ```
//!
//! By default the stage presents on the window's surface with
//! [`Stage::render_to_surface`], over an opaque background, at the
//! display's refresh rate. With `--offscreen` it reads each frame back with
//! [`Stage::render_to_image`] at 30 fps, in straight alpha over a
//! transparent background, and the window shows each image over its own
//! background: what a desktop host that takes its frames on the CPU does.
//!
//! In both, one render thread makes every render call, as the stage asks:
//! render calls may block, so they stay off the window's thread. Their
//! `target_time` is seconds on a monotonic clock started with the window.
//! The window's thread only sends commands (keys, the mouse, resizes) and
//! makes reads (events, statistics, taps), none of which waits on a frame.
//!
//! `--offscreen --frames N` opens no window and needs no display. It renders
//! at 30 fps until the stage reports the robot ready, failing after 30 s,
//! then N more frames. It checks that the last image has the size asked
//! for and that not all of its pixels are background, and exits 0, or 1
//! when a check fails. Without a GPU adapter it exits 2.
//!
//! The keys and the mouse are in [`HELP`], printed at start. The window's
//! title shows the robot, its mood, the last reaction sent, the status
//! loop and the frame times: from one frame to the next, and the stage's
//! own median CPU time per frame (and read-back time, offscreen).
//!
//! It starts on the stage robot, genome 14 of seed 501, under the key
//! `stage`. The arrows step through the genomes of the seed shown, which is
//! 501 until G picks another, and go back to the stage from the plaza. The
//! plaza (genomes 0 to 32 of seed 503, keys `plaza-0` to `plaza-32`) joins
//! the cast the first time V is pressed and stays in it, hidden while one
//! robot is shown alone; while the plaza shows, the stage robot leaves the
//! cast. Every mood, reaction and loop goes to every robot in the cast,
//! plaza robot `i` [`PLAZA_LAG`] × `i` seconds after the first, so a change
//! ripples across the plaza.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use avatar_3d::model::{AZIMUTH, ELEVATION};
use avatar_3d::motion::{Reaction, StatusLoop};
use avatar_3d_stage::{
    wgpu, Alpha, Background, CreatureSpec, Event, Image, RenderStatus, Series, Stage, StageError,
    StageOptions, StageView, WgpuRenderer, DUE_SLACK, MAX_PITCH, MAX_ZOOM, MIN_PITCH, MIN_ZOOM,
};
use avatar_3d_wgpu::colour::decode_table;
use avatar_small_robots::{mood_name, Mood, Rgb, GENOME_LEN, MOODS};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
use winit::window::{Window, WindowId};

/// The keys and the mouse.
const HELP: &str = "\
keys
  1 to 7       mood: neutral, working, happy, waiting, blocked, sad, sleepy
  H A D B P    reaction: hello, ask, done, blocked, poke
  W Q X Z      status loop: working, waiting, blocked, sleepy
  0            stop the status loop
  Left Right   the previous or next genome of the seed shown (501 at start)
  G            a random seed, from its genome 0
  V            the plaza of seed 503, or back to the stage robot
  Esc          quit
mouse
  drag         orbit the camera round the robot shown alone
               (pitch 0 to 60 degrees; the plaza is seen straight ahead)
  scroll       zoom out from the robot shown alone, up to 4 times
  click        poke the robot under the pointer";

/// How to run it.
const USAGE: &str = "\
usage: live [--offscreen [--frames N]]
  (none)         present on the window's surface at the display's rate
  --offscreen    read frames back at 30 fps and show them in the window
  --frames N     with --offscreen: no window; render until the robot is
                 ready, then N frames, check the last and exit
  -h, --help     print this help and exit";

/// The stated robot, shown alone at start: a seed and a genome index.
const STATED: (u64, u64) = (501, 14);
/// The plaza's seed and its robots: genomes 0 to 32.
const PLAZA_SEED: u64 = 503;
const PLAZA_ROBOTS: u64 = 33;
/// The key of the robot shown alone.
const STAGE_KEY: &str = "stage";
/// Behind every frame: a light grey, so white parts still show.
const BACKGROUND: Rgb = Rgb {
    r: 0xf2,
    g: 0xf3,
    b: 0xf5,
};
/// Seconds each plaza robot gets a command after the one before it.
const PLAZA_LAG: f64 = 0.04;
/// Degrees the camera turns per point dragged.
const DRAG_DEGREES: f64 = 0.3;
/// Points the pointer may move between press and release for a click.
const CLICK_SLOP: f64 = 4.0;
/// The window's first size, in points.
const WINDOW_POINTS: f64 = 760.0;
/// The frame without a window, in pixels at scale 1.
const HEADLESS_SIZE: (u32, u32) = (760, 760);
/// The frame rate offscreen.
const OFFSCREEN_FPS: u32 = 30;
/// How long the robot may take to be ready without a window.
const READY_WITHIN: Duration = Duration::from_secs(30);
/// Between updates of the window's title.
const TITLE_EVERY: Duration = Duration::from_millis(250);
/// How long the render thread waits after a call that drew nothing.
const IDLE: Duration = Duration::from_millis(2);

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

/// The key of plaza robot `index`.
fn plaza_key(index: u64) -> String {
    format!("plaza-{index}")
}

/// What the command line asks for.
#[derive(Debug, Default)]
struct Options {
    offscreen: bool,
    /// Frames to render without a window after the robot is ready.
    frames: Option<u32>,
    help: bool,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let args: Vec<String> = args.collect();
    // Help wins wherever it appears, even where --frames expects its count or
    // beside an argument that would be refused.
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Ok(Options {
            help: true,
            ..Options::default()
        });
    }
    let mut options = Options::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--offscreen" => options.offscreen = true,
            "--frames" => {
                let n = args.next().ok_or("--frames needs a count")?;
                let n = n
                    .parse()
                    .map_err(|_| format!("--frames {n}: not a count of frames"))?;
                options.frames = Some(n);
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if options.frames.is_some() && !options.offscreen {
        return Err("--frames needs --offscreen".to_owned());
    }
    Ok(options)
}

/// Prints the adapter a stage draws with.
fn announce(renderer: &WgpuRenderer) {
    let adapter = renderer.adapter();
    println!("live: {} on {:?}", adapter.name, adapter.backend);
}

/// A stage reading frames back in straight alpha over a transparent
/// background, as a desktop host takes them, on a device of its own.
fn offscreen_stage(
    width_px: u32,
    height_px: u32,
    scale: f64,
) -> Result<Stage<WgpuRenderer>, StageError> {
    let renderer = WgpuRenderer::offscreen(Background::Transparent, Alpha::Straight)?;
    announce(&renderer);
    let stage = Stage::new(
        renderer,
        width_px,
        height_px,
        scale,
        StageOptions::default(),
    )?;
    stage.set_max_fps(OFFSCREEN_FPS);
    Ok(stage)
}

/// Sleeps until `clock` reads `at` seconds, if it does not yet.
fn sleep_until(clock: Instant, at: f64) {
    let wait = at - clock.elapsed().as_secs_f64();
    if wait > 0.0 {
        thread::sleep(Duration::from_secs_f64(wait));
    }
}

/// The median of a series in milliseconds, or a dash without samples.
fn median_ms(series: &Series) -> String {
    series
        .times
        .map_or_else(|| "-".to_owned(), |t| format!("{:.1} ms", 1e3 * t.p50))
}

/// Prints events as a host would log them. Dropped commands are counted:
/// a reaction sent to a plaza robot not built yet is dropped, and the
/// plaza has many.
fn report(events: Vec<Event>) {
    let mut commands = 0;
    for event in events {
        match event {
            Event::Ready { key, time } => println!("ready: {key} at {time:.2} s"),
            Event::Skipped { key, reason, .. } => println!("skipped: {key}: {reason:?}"),
            Event::CommandDropped { .. } => commands += 1,
            Event::Overflow { dropped } => println!("{dropped} events were lost"),
            other => println!("{other:?}"),
        }
    }
    if commands > 0 {
        println!("{commands} commands dropped: their robots were not built yet");
    }
}

/// Renders without a window: `frames` frames after the robot is first
/// ready, then checks the last one.
fn headless(frames: u32) -> ExitCode {
    let (width, height) = HEADLESS_SIZE;
    let stage = match offscreen_stage(width, height, 1.0) {
        Ok(stage) => stage,
        Err(e) => {
            eprintln!("live: {e}");
            return ExitCode::from(2);
        }
    };
    stage.set_creatures(&[CreatureSpec::small_robot(
        STAGE_KEY,
        genome(STATED.0, STATED.1),
    )]);
    stage.set_view(StageView::Stage {
        key: STAGE_KEY.to_owned(),
    });
    let period = 1.0 / f64::from(OFFSCREEN_FPS);
    let clock = Instant::now();
    // Until the robot is ready, then for the frames after it at their pace
    // and as long again for a device that must be recovered.
    let mut deadline = READY_WITHIN;
    let mut ready = false;
    let mut after = 0;
    let mut last: Option<Image> = None;
    while !ready || after < frames {
        if clock.elapsed() > deadline {
            if ready {
                eprintln!(
                    "live: {after} of {frames} frames after the robot was ready drew in time"
                );
            } else {
                eprintln!(
                    "live: the robot was not ready within {} s",
                    READY_WITHIN.as_secs()
                );
            }
            return ExitCode::from(1);
        }
        let t = clock.elapsed().as_secs_f64();
        match stage.render_to_image(t) {
            Ok(image) => {
                if ready {
                    after += 1;
                }
                last = Some(image);
                sleep_until(clock, t + period - DUE_SLACK);
            }
            Err(RenderStatus::NotDue) => thread::sleep(IDLE),
            Err(RenderStatus::DeviceLost) => {
                eprintln!("live: the GPU device was lost; the next frame makes a new one");
            }
            Err(e) => {
                eprintln!("live: {e}");
                return ExitCode::from(1);
            }
        }
        for event in stage.events() {
            match event {
                Event::Ready { key, time } => {
                    println!("ready: {key} at {time:.2} s");
                    if !ready {
                        ready = true;
                        let rest = f64::from(frames) * period;
                        deadline = clock.elapsed() + READY_WITHIN + Duration::from_secs_f64(rest);
                    }
                }
                Event::Skipped { key, reason, .. } => {
                    eprintln!("live: {key} was skipped: {reason:?}");
                    return ExitCode::from(1);
                }
                other => println!("{other:?}"),
            }
        }
    }
    // A robot was ready, so a frame was read back.
    let Some(image) = last else {
        eprintln!("live: no frame was read back");
        return ExitCode::from(1);
    };
    let pixels = width as usize * height as usize;
    if (image.width, image.height) != (width, height) || image.pixels.len() != 4 * pixels {
        eprintln!(
            "live: the last frame is {} x {} px with {} bytes, not {width} x {height} px",
            image.width,
            image.height,
            image.pixels.len()
        );
        return ExitCode::from(1);
    }
    // Over a transparent background in straight alpha, background is
    // (0, 0, 0, 0), and any other pixel has some alpha.
    let shown = image
        .pixels
        .iter()
        .skip(3)
        .step_by(4)
        .filter(|&&alpha| alpha > 0)
        .count();
    if shown == 0 {
        eprintln!("live: the last frame shows only background");
        return ExitCode::from(1);
    }
    let stats = stage.frame_stats();
    println!(
        "live: {frames} frames after the robot was ready; the last is {width} x {height} px, {shown} of {pixels} pixels not background; draw {}, read-back {} (medians)",
        median_ms(&stats.cpu),
        median_ms(&stats.readback)
    );
    ExitCode::SUCCESS
}

/// Where the render thread's frames go.
enum Output {
    /// The stage presents them on the window's surface.
    Surface,
    /// They are read back, left in `latest` and the window's thread woken
    /// to show them.
    Images {
        latest: Arc<Mutex<Option<Image>>>,
        proxy: EventLoopProxy<FrameReady>,
    },
}

/// Wakes the window's thread: a read-back frame waits to be shown.
#[derive(Debug)]
struct FrameReady;

/// The render thread's time from one drawn frame to the next, smoothed,
/// as the bits of an `f64` in seconds, for the window's title.
#[derive(Default)]
struct Meter(AtomicU64);

impl Meter {
    fn interval(&self) -> f64 {
        f64::from_bits(self.0.load(Ordering::Relaxed))
    }
}

/// The render thread: renders until `stop` is set, with `target_time` read
/// from `clock`.
fn render_loop(
    stage: &Stage<WgpuRenderer>,
    output: &Output,
    clock: Instant,
    stop: &AtomicBool,
    meter: &Meter,
) {
    let mut last: Option<Instant> = None;
    while !stop.load(Ordering::Relaxed) {
        let t = clock.elapsed().as_secs_f64();
        let drawn = match output {
            // Paced by the display: acquiring the surface's next texture
            // waits for one to come free.
            Output::Surface => stage.render_to_surface(t),
            Output::Images { latest, proxy } => stage.render_to_image(t).map(|image| {
                *latest.lock().unwrap_or_else(PoisonError::into_inner) = Some(image);
                // Fails only once the window's event loop has ended.
                let _ = proxy.send_event(FrameReady);
                sleep_until(clock, t + 1.0 / f64::from(OFFSCREEN_FPS) - DUE_SLACK);
            }),
        };
        match drawn {
            Ok(()) => {
                let now = Instant::now();
                if let Some(last) = last {
                    let interval = (now - last).as_secs_f64();
                    let old = meter.interval();
                    let smoothed = if old == 0.0 {
                        interval
                    } else {
                        0.9 * old + 0.1 * interval
                    };
                    meter.0.store(smoothed.to_bits(), Ordering::Relaxed);
                }
                last = Some(now);
            }
            // Nothing drawn: no area (a minimised window), not due yet at
            // the fps cap, or no texture from the surface this time.
            Err(RenderStatus::NotDue | RenderStatus::Paused | RenderStatus::SurfaceLost) => {
                thread::sleep(IDLE);
            }
            Err(RenderStatus::DeviceLost) => {
                eprintln!("live: the GPU device was lost; the next frame makes a new one");
            }
            Err(e) => {
                eprintln!("live: {e}");
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

/// The presenter's shader, which follows a line defining `BACKGROUND`, the
/// window's background in linear light.
const PRESENT_SHADER: &str = r"
struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// One triangle covering the target, with uv (0, 0) at its top-left corner
// and (1, 1) at its bottom-right.
@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Varyings {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Varyings;
    out.position = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

// The read-back frame: sRGB in straight alpha, decoded to linear light when
// loaded.
@group(0) @binding(0) var frame: texture_2d<f32>;

// The frame's texel under uv, over the background in linear light. Texels
// are loaded, not filtered: filtering straight alpha would darken the
// edges, and at the frame's own size each pixel is its texel.
fn shown(uv: vec2<f32>) -> vec3<f32> {
    let size = textureDimensions(frame);
    let texel = min(vec2<u32>(uv * vec2<f32>(size)), size - vec2<u32>(1u));
    let c = textureLoad(frame, texel, 0);
    return mix(BACKGROUND, c.rgb, c.a);
}

fn encode(l: f32) -> f32 {
    if l <= 0.0031308 {
        return 12.92 * l;
    }
    return 1.055 * pow(l, 1.0 / 2.4) - 0.055;
}

// For an sRGB surface, which encodes on write.
@fragment
fn fs_linear(in: Varyings) -> @location(0) vec4<f32> {
    return vec4<f32>(shown(in.uv), 1.0);
}

// For a surface without the sRGB encoding.
@fragment
fn fs_encode(in: Varyings) -> @location(0) vec4<f32> {
    let c = shown(in.uv);
    return vec4<f32>(encode(c.r), encode(c.g), encode(c.b), 1.0);
}
";

/// Shows read-back frames in the window, as a desktop host shows frames
/// it takes on the CPU: on a device and surface of its own, apart from the
/// stage's, each frame over [`BACKGROUND`].
struct Presenter {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    /// The latest frame on the GPU, its binding and its size.
    frame: Option<(wgpu::Texture, wgpu::BindGroup, (u32, u32))>,
}

impl Presenter {
    fn new(instance: &wgpu::Instance, window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("the window's surface: {e}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::default(),
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("no adapter shows the window: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("live window"),
            ..Default::default()
        }))
        .map_err(|e| format!("no device shows the window: {e}"))?;
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .ok_or("the window's surface offers no format")?;
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto)
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width.max(1),
            height: size.height.max(1),
            desired_maximum_frame_latency: 2,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode,
            view_formats: Vec::new(),
        };
        surface.configure(&device, &config);

        let decode = decode_table();
        let background = [BACKGROUND.r, BACKGROUND.g, BACKGROUND.b].map(|c| decode[usize::from(c)]);
        let source = format!(
            "const BACKGROUND: vec3<f32> = vec3<f32>({:.6}, {:.6}, {:.6});\n{PRESENT_SHADER}",
            background[0], background[1], background[2]
        );
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("live present"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("live present"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("live present"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let entry = if format.is_srgb() {
            "fs_linear"
        } else {
            "fs_encode"
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("live present"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Ok(Self {
            surface,
            device,
            queue,
            config,
            layout,
            pipeline,
            frame: None,
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    /// Takes a read-back frame onto the GPU, for [`Presenter::draw`].
    fn upload(&mut self, image: &Image) {
        let size = (image.width, image.height);
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        let extent = wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        };
        if self.frame.as_ref().is_none_or(|f| f.2 != size) {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("live frame"),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("live frame"),
                layout: &self.layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                }],
            });
            self.frame = Some((texture, group, size));
        }
        let Some((texture, _, _)) = &self.frame else {
            return;
        };
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &image.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * size.0),
                rows_per_image: Some(size.1),
            },
            extent,
        );
    }

    /// Shows the latest frame, stretched to the window if a resize has not
    /// reached the stage's frames yet.
    fn draw(&mut self) {
        let Some((_, group, _)) = &self.frame else {
            return;
        };
        let target = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(target)
            | wgpu::CurrentSurfaceTexture::Suboptimal(target) => target,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            _ => return,
        };
        let view = target
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("live present"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("live present"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // The triangle covers every pixel, so the clear
                        // never shows.
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(target);
    }
}

/// What a key asks for.
#[derive(Clone, Copy, Debug)]
enum Command {
    Mood(Mood),
    Play(Reaction),
    /// Start a status loop, or stop the one running.
    Loop(Option<StatusLoop>),
    /// The next genome of the seed shown, or the previous one.
    Step(bool),
    RandomSeed,
    /// The plaza, or back to the stage robot.
    Plaza,
    Quit,
}

/// The command a pressed key gives, as [`HELP`] lists them. Moods and
/// stopping the loop go by the key's place, so the digit row works on
/// every keyboard layout; letters go by the character the layout types.
fn command(event: &KeyEvent) -> Option<Command> {
    if let PhysicalKey::Code(code) = event.physical_key {
        let digit = match code {
            KeyCode::Digit0 | KeyCode::Numpad0 => Some(0),
            KeyCode::Digit1 | KeyCode::Numpad1 => Some(1),
            KeyCode::Digit2 | KeyCode::Numpad2 => Some(2),
            KeyCode::Digit3 | KeyCode::Numpad3 => Some(3),
            KeyCode::Digit4 | KeyCode::Numpad4 => Some(4),
            KeyCode::Digit5 | KeyCode::Numpad5 => Some(5),
            KeyCode::Digit6 | KeyCode::Numpad6 => Some(6),
            KeyCode::Digit7 | KeyCode::Numpad7 => Some(7),
            _ => None,
        };
        match digit {
            Some(0) => return Some(Command::Loop(None)),
            Some(d) => return Some(Command::Mood(MOODS[d - 1])),
            None => {}
        }
    }
    match &event.logical_key {
        Key::Named(NamedKey::Escape) => Some(Command::Quit),
        Key::Named(NamedKey::ArrowLeft) => Some(Command::Step(false)),
        Key::Named(NamedKey::ArrowRight) => Some(Command::Step(true)),
        Key::Character(c) => match c.to_lowercase().as_str() {
            "h" => Some(Command::Play(Reaction::Hello)),
            "a" => Some(Command::Play(Reaction::Ask)),
            "d" => Some(Command::Play(Reaction::Done)),
            "b" => Some(Command::Play(Reaction::Blocked)),
            "p" => Some(Command::Play(Reaction::Poke)),
            "w" => Some(Command::Loop(Some(StatusLoop::Working))),
            "q" => Some(Command::Loop(Some(StatusLoop::Waiting))),
            "x" => Some(Command::Loop(Some(StatusLoop::Blocked))),
            "z" => Some(Command::Loop(Some(StatusLoop::Sleepy))),
            "g" => Some(Command::RandomSeed),
            "v" => Some(Command::Plaza),
            _ => None,
        },
        _ => None,
    }
}

/// A command for one robot.
#[derive(Clone, Copy, Debug)]
enum ToRobot {
    /// A mood with the status loop, which [`Stage::set_state`] sets
    /// together.
    State(Mood, Option<StatusLoop>),
    Play(Reaction),
}

impl ToRobot {
    fn send(self, stage: &Stage<WgpuRenderer>, key: &str) {
        match self {
            Self::State(mood, status) => stage.set_state(key, mood, status),
            Self::Play(reaction) => stage.play(key, reaction),
        }
    }
}

/// A command waiting for its plaza robot's turn.
struct Pending {
    due: Instant,
    key: String,
    command: ToRobot,
}

/// The window, the stage drawing for it, and the render thread.
struct Running {
    window: Arc<Window>,
    stage: Arc<Stage<WgpuRenderer>>,
    /// Shows the read-back frames, offscreen.
    presenter: Option<Presenter>,
    /// The latest read-back frame not shown yet.
    latest: Arc<Mutex<Option<Image>>>,
    stop: Arc<AtomicBool>,
    render: Option<JoinHandle<()>>,
    meter: Arc<Meter>,
}

impl Running {
    fn new(
        event_loop: &ActiveEventLoop,
        offscreen: bool,
        proxy: &EventLoopProxy<FrameReady>,
        clock: Instant,
    ) -> Result<Self, String> {
        let attributes = Window::default_attributes()
            .with_title("avatar 3D stage")
            .with_inner_size(LogicalSize::new(WINDOW_POINTS, WINDOW_POINTS));
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|e| format!("open the window: {e}"))?,
        );
        let size = window.inner_size();
        let scale = window.scale_factor();
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(
                Box::new(event_loop.owned_display_handle()),
            ));
        let latest = Arc::new(Mutex::new(None));
        let (stage, presenter, output) = if offscreen {
            let presenter = Presenter::new(&instance, Arc::clone(&window))?;
            let stage =
                offscreen_stage(size.width, size.height, scale).map_err(|e| e.to_string())?;
            let output = Output::Images {
                latest: Arc::clone(&latest),
                proxy: proxy.clone(),
            };
            (stage, Some(presenter), output)
        } else {
            let surface = instance
                .create_surface(Arc::clone(&window))
                .map_err(|e| format!("the window's surface: {e}"))?;
            // The stage configures the surface itself, at each resize.
            let renderer =
                WgpuRenderer::with_surface(instance, surface, Background::Opaque(BACKGROUND))
                    .map_err(|e| e.to_string())?;
            announce(&renderer);
            let stage = Stage::new(
                renderer,
                size.width,
                size.height,
                scale,
                StageOptions::default(),
            )
            .map_err(|e| e.to_string())?;
            (stage, None, Output::Surface)
        };
        let stage = Arc::new(stage);
        let stop = Arc::new(AtomicBool::new(false));
        let meter = Arc::new(Meter::default());
        let render = {
            let (stage, stop, meter) = (Arc::clone(&stage), Arc::clone(&stop), Arc::clone(&meter));
            thread::Builder::new()
                .name("live render".to_owned())
                .spawn(move || render_loop(&stage, &output, clock, &stop, &meter))
                .map_err(|e| format!("start the render thread: {e}"))?
        };
        Ok(Self {
            window,
            stage,
            presenter,
            latest,
            stop,
            render: Some(render),
            meter,
        })
    }
}

impl Drop for Running {
    /// Stops the render thread before the stage goes, so the stage is
    /// dropped here, on the window's thread, after the last render call.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(render) = self.render.take() {
            if render.join().is_err() {
                eprintln!("live: the render thread panicked");
            }
        }
    }
}

/// The window's thread: what the host has asked the stage for, and the
/// window's events.
struct Live {
    offscreen: bool,
    clock: Instant,
    proxy: EventLoopProxy<FrameReady>,
    running: Option<Running>,
    /// Whether the window or the stage could not be made.
    failed: bool,
    /// The genome shown alone.
    seed: u64,
    index: u64,
    /// Whether the plaza's robots are in the cast, and shown.
    plaza_listed: bool,
    show_plaza: bool,
    /// The keys in the cast, each with the seconds its commands wait.
    listed: Vec<(String, f64)>,
    mood: Mood,
    status: Option<StatusLoop>,
    /// The last reaction sent, and when.
    reaction: Option<(Instant, Reaction)>,
    /// The stage camera: yaw and pitch in degrees, and zoom.
    yaw: f64,
    pitch: f64,
    zoom: f64,
    pending: Vec<Pending>,
    /// Where the left button went down, and whether it has moved far
    /// enough since for a drag rather than a click.
    pressed: Option<PhysicalPosition<f64>>,
    dragged: bool,
    cursor: Option<PhysicalPosition<f64>>,
    title_at: Instant,
}

impl Live {
    fn new(offscreen: bool, proxy: EventLoopProxy<FrameReady>) -> Self {
        Self {
            offscreen,
            clock: Instant::now(),
            proxy,
            running: None,
            failed: false,
            seed: STATED.0,
            index: STATED.1,
            plaza_listed: false,
            show_plaza: false,
            listed: Vec::new(),
            mood: Mood::Neutral,
            status: None,
            reaction: None,
            yaw: AZIMUTH,
            pitch: ELEVATION,
            zoom: 1.0,
            pending: Vec::new(),
            pressed: None,
            dragged: false,
            cursor: None,
            title_at: Instant::now(),
        }
    }

    /// Sends the cast and the view the host's state asks for. A key new to
    /// the cast starts in the mood and loop the others have.
    fn list(&mut self) {
        let Some(running) = &self.running else { return };
        let mut specs = Vec::new();
        let mut listed = Vec::new();
        if !self.show_plaza {
            specs.push(CreatureSpec::small_robot(
                STAGE_KEY,
                genome(self.seed, self.index),
            ));
            listed.push((STAGE_KEY.to_owned(), 0.0));
        }
        if self.plaza_listed {
            for i in 0..PLAZA_ROBOTS {
                specs.push(CreatureSpec::small_robot(
                    plaza_key(i),
                    genome(PLAZA_SEED, i),
                ));
                listed.push((plaza_key(i), PLAZA_LAG * i as f64));
            }
        }
        running.stage.set_creatures(&specs);
        for (key, _) in &listed {
            if !self.listed.iter().any(|(k, _)| k == key) {
                running.stage.set_state(key, self.mood, self.status);
            }
        }
        running.stage.set_view(if self.show_plaza {
            StageView::Plaza
        } else {
            StageView::Stage {
                key: STAGE_KEY.to_owned(),
            }
        });
        self.listed = listed;
    }

    /// Sends `command` to every robot in the cast, each plaza robot after
    /// its lag.
    fn send(&mut self, command: ToRobot) {
        let Some(running) = &self.running else { return };
        let now = Instant::now();
        for (key, lag) in &self.listed {
            if *lag == 0.0 {
                command.send(&running.stage, key);
            } else {
                self.pending.push(Pending {
                    due: now + Duration::from_secs_f64(*lag),
                    key: key.clone(),
                    command,
                });
            }
        }
    }

    /// Sends the waiting commands that are due, in the order they were
    /// given; returns when the next is due.
    fn send_due(&mut self, now: Instant) -> Option<Instant> {
        let running = self.running.as_ref()?;
        let mut next: Option<Instant> = None;
        self.pending.retain(|p| {
            if p.due <= now {
                p.command.send(&running.stage, &p.key);
                false
            } else {
                next = Some(next.map_or(p.due, |n| n.min(p.due)));
                true
            }
        });
        next
    }

    /// Sends the stage camera's orbit and zoom.
    fn send_camera(&self) {
        let Some(running) = &self.running else { return };
        // Finite angles and zooms, which are never refused.
        let orbit = running.stage.orbit(self.yaw, self.pitch);
        let zoom = running.stage.zoom(self.zoom);
        if orbit.is_err() || zoom.is_err() {
            eprintln!("live: the camera was refused");
        }
    }

    fn reset_camera(&mut self) {
        self.yaw = AZIMUTH;
        self.pitch = ELEVATION;
        self.zoom = 1.0;
        self.send_camera();
    }

    /// Shows genome `index` of `seed` alone.
    fn show(&mut self, seed: u64, index: u64) {
        self.seed = seed;
        self.index = index;
        if self.show_plaza {
            self.show_plaza = false;
            self.reset_camera();
        }
        println!("robot {seed}/{index}");
        self.list();
    }

    /// Switches between the robot shown alone and the plaza, adding the
    /// plaza's robots to the cast the first time.
    fn toggle_plaza(&mut self) {
        if !self.plaza_listed {
            println!(
                "plaza: genomes 0 to {} of seed {PLAZA_SEED} join the cast and appear as they are built",
                PLAZA_ROBOTS - 1
            );
            self.plaza_listed = true;
        }
        self.show_plaza = !self.show_plaza;
        self.reset_camera();
        self.list();
    }

    /// Carries out one command.
    fn apply(&mut self, event_loop: &ActiveEventLoop, command: Command) {
        match command {
            Command::Mood(mood) => {
                self.mood = mood;
                self.send(ToRobot::State(mood, self.status));
            }
            Command::Loop(status) => {
                self.status = status;
                self.send(ToRobot::State(self.mood, status));
            }
            Command::Play(reaction) => {
                self.reaction = Some((Instant::now(), reaction));
                self.send(ToRobot::Play(reaction));
            }
            Command::Step(forward) => {
                let index = if forward {
                    self.index + 1
                } else {
                    self.index.saturating_sub(1)
                };
                if index != self.index || self.show_plaza {
                    self.show(self.seed, index);
                }
            }
            Command::RandomSeed => {
                let seed = RandomState::new().hash_one(self.clock.elapsed()) % 1_000_000;
                self.show(seed, 0);
            }
            Command::Plaza => self.toggle_plaza(),
            Command::Quit => event_loop.exit(),
        }
        self.title_at = Instant::now();
    }

    /// Pokes the robot under the pointer, if any.
    fn tap(&self, at: PhysicalPosition<f64>) {
        let Some(running) = &self.running else { return };
        let scale = running.window.scale_factor();
        if let Some(key) = running.stage.tap(at.x / scale, at.y / scale) {
            println!("tap: {key}, poked");
        }
    }

    fn update_title(&self) {
        let Some(running) = &self.running else { return };
        let stats = running.stage.frame_stats();
        let who = if self.show_plaza {
            format!("plaza of seed {PLAZA_SEED}, {PLAZA_ROBOTS} robots")
        } else {
            format!("robot {}/{}", self.seed, self.index)
        };
        let reaction = self.reaction.map_or_else(
            || "none".to_owned(),
            |(at, reaction)| {
                format!(
                    "{} {:.0} s ago",
                    reaction.name(),
                    at.elapsed().as_secs_f64()
                )
            },
        );
        let mut frames = format!(
            "frame {:.1} ms, drawing {}",
            1e3 * running.meter.interval(),
            median_ms(&stats.cpu)
        );
        if self.offscreen {
            frames.push_str(&format!(", read-back {}", median_ms(&stats.readback)));
        }
        running.window.set_title(&format!(
            "{who} | mood {} | last reaction {reaction} | loop {} | {frames}",
            mood_name(self.mood),
            self.status.map_or("none", StatusLoop::name),
        ));
    }
}

impl ApplicationHandler<FrameReady> for Live {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        match Running::new(event_loop, self.offscreen, &self.proxy, self.clock) {
            Ok(running) => {
                self.running = Some(running);
                println!("robot {}/{}", self.seed, self.index);
                self.send_camera();
                self.list();
            }
            Err(e) => {
                eprintln!("live: {e}");
                self.failed = true;
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, _: FrameReady) {
        let Some(running) = &mut self.running else {
            return;
        };
        let image = running
            .latest
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let (Some(presenter), Some(image)) = (&mut running.presenter, image) {
            presenter.upload(&image);
            running.window.pre_present_notify();
            presenter.draw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                let Some(running) = &mut self.running else {
                    return;
                };
                let scale = running.window.scale_factor();
                if running
                    .stage
                    .resize(size.width, size.height, scale)
                    .is_err()
                {
                    eprintln!("live: the scale {scale} was refused");
                }
                if let Some(presenter) = &mut running.presenter {
                    presenter.resize(size.width, size.height);
                    presenter.draw();
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let Some(running) = &self.running else { return };
                let size = running.window.inner_size();
                if running
                    .stage
                    .resize(size.width, size.height, scale_factor)
                    .is_err()
                {
                    eprintln!("live: the scale {scale_factor} was refused");
                }
            }
            WindowEvent::RedrawRequested => {
                if let Some(presenter) = self.running.as_mut().and_then(|r| r.presenter.as_mut()) {
                    presenter.draw();
                }
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                if let Some(command) = command(&event) {
                    self.apply(event_loop, command);
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => {
                    self.pressed = self.cursor;
                    self.dragged = false;
                }
                ElementState::Released => {
                    if let (Some(_), false, Some(at)) =
                        (self.pressed.take(), self.dragged, self.cursor)
                    {
                        self.tap(at);
                    }
                }
            },
            WindowEvent::CursorMoved { position, .. } => {
                if let (Some(pressed), Some(last), Some(running)) =
                    (self.pressed, self.cursor, &self.running)
                {
                    let scale = running.window.scale_factor();
                    let (dx, dy) = (position.x - pressed.x, position.y - pressed.y);
                    let slop = CLICK_SLOP * scale;
                    if dx * dx + dy * dy > slop * slop {
                        self.dragged = true;
                    }
                    if self.dragged {
                        self.yaw -= DRAG_DEGREES * (position.x - last.x) / scale;
                        self.pitch = (self.pitch + DRAG_DEGREES * (position.y - last.y) / scale)
                            .clamp(MIN_PITCH, MAX_PITCH);
                        self.send_camera();
                    }
                }
                self.cursor = Some(position);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // Scrolling up, away from the user, comes closer.
                let up = match delta {
                    MouseScrollDelta::LineDelta(_, y) => f64::from(y),
                    MouseScrollDelta::PixelDelta(p) => p.y / 40.0,
                };
                let step = 1.0 + 0.1 * up.abs();
                let zoom = if up > 0.0 {
                    self.zoom / step
                } else {
                    self.zoom * step
                };
                self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
                self.send_camera();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let next_command = self.send_due(now);
        if let Some(running) = &self.running {
            report(running.stage.events());
        }
        if now >= self.title_at {
            self.update_title();
            self.title_at = now + TITLE_EVERY;
        }
        let wake = next_command.map_or(self.title_at, |next| next.min(self.title_at));
        event_loop.set_control_flow(ControlFlow::WaitUntil(wake));
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        // Stops the render thread, then drops the stage.
        self.running = None;
    }
}

fn main() -> ExitCode {
    let options = match parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(e) => {
            eprintln!("live: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    if options.help {
        println!("{USAGE}\n\n{HELP}");
        return ExitCode::SUCCESS;
    }
    if let Some(frames) = options.frames {
        return headless(frames);
    }
    println!("{HELP}");
    let event_loop = match EventLoop::<FrameReady>::with_user_event().build() {
        Ok(event_loop) => event_loop,
        Err(e) => {
            eprintln!("live: {e}");
            return ExitCode::from(1);
        }
    };
    let mut live = Live::new(options.offscreen, event_loop.create_proxy());
    if let Err(e) = event_loop.run_app(&mut live) {
        eprintln!("live: {e}");
        return ExitCode::from(1);
    }
    if live.failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
