//! The 3D stage: a scene of creatures keyed by the caller's strings (an
//! agent's id, say), their motion, and a clock, drawn through a renderer.
//! It draws six creature types, mixed freely in one plaza: the small
//! robots ([`SMALL_ROBOTS`] versions 1 and 2), the Wild creatures
//! ([`WILD`] versions 3 and 4), the Wild++ creatures ([`WILD_PLUS`]
//! versions 1 and 2), the Pixel critters ([`PIXEL_CRITTERS`] versions 1
//! and 2), the Sprouts ([`SPROUTS`] versions 1 and 2) and the Knitted toys
//! ([`KNITTED_TOYS`] versions 1 and 2). Rows of any other type or version
//! are skipped and reported, so the host keeps drawing those creatures in
//! 2D.
//!
//! [`Stage`] is the whole interface a host uses. Its scene core decides on
//! the CPU everything a frame shows: the cast and each key's builds, the
//! actors and their commands, the clock and fps cap, pause, events and
//! statistics. It drives the GPU only through the [`Renderer`] trait. With
//! the default `gpu` feature, `WgpuRenderer` implements it on wgpu, behind
//! `Stage::offscreen`, `Stage::offscreen_with_device`, `Stage::with_surface`
//! and `Stage::with_surface_unsafe`, `Stage::with_layer` for a
//! `CAMetalLayer` on Apple platforms, and
//! `WgpuRenderer::texture_with_device` for a stage drawing into a host's
//! textures; [`fake::FakeRenderer`]
//! implements it without a GPU, so every rule here is tested on any
//! machine. Without the `gpu` feature the crate links no wgpu or naga.
//!
//! # The host contract
//!
//! - **Threads.** `create` (a constructor) may run on any thread. Commands
//!   ([`Stage::set_creatures`], [`Stage::set_state`], [`Stage::play`],
//!   [`Stage::settle`], [`Stage::settle_instantly`], [`Stage::set_speaking`],
//!   [`Stage::set_view`], [`Stage::orbit`], [`Stage::zoom`],
//!   [`Stage::set_picture`], [`Stage::resize`], [`Stage::set_max_fps`],
//!   [`Stage::tap`], [`Stage::pause`], [`Stage::resume`]) and reads
//!   ([`Stage::anchors`], [`Stage::events`], [`Stage::frame_stats`],
//!   [`Stage::picture_margins`], [`Stage::layer_settings`]) may come from
//!   any thread
//!   at any time, also while a render call runs on another. They never
//!   wait on a frame, a GPU fence, a build, a layout or a lock held across
//!   GPU work: commands go into a lock-free queue, reads load what a frame
//!   published atomically, and events wait in their own lock-free queue.
//! - **Render calls** run on one thread at a time, the host's render
//!   thread driven by its display link. A call made while another runs is
//!   refused with [`RenderStatus::Busy`]. Render calls may block, so they
//!   belong off the main thread.
//! - **Time.** A render call's `target_time` is seconds on the platform's
//!   monotonic media clock (on Apple platforms, a `CADisplayLink`'s
//!   `targetTimestamp`). It is the stage's only time base: motion, events
//!   and the plaza layout's pace take time from it alone, and wall-clock
//!   time is used only for [`Stage::frame_stats`]. A command takes effect
//!   at the target time of the first frame drawn after it, and events are
//!   stamped with that time.
//! - **Rest.** [`Stage::settle`] brings a creature to a pose that no later
//!   frame changes, and [`Event::Settled`] says when it holds. Once every
//!   creature in view has settled, the host may stop calling render until
//!   its next command; the frame after the gap advances no stage time and
//!   counts no dropped frames.
//! - **Units.** Positions on screen, for [`Stage::tap`] and
//!   [`Stage::anchors`], are in view points: origin top-left, y down. The
//!   `scale` given with the size converts points to device pixels.
//! - **Pause** frees the GPU memory (robots, faces, frame targets) as soon
//!   as no frame is in flight: at once, or at the end of a running render
//!   call, with no further call from the host. Until [`Stage::resume`],
//!   render calls return [`RenderStatus::Paused`] at once without drawing.
//!   Resume rebuilds lazily: the next frames upload what the scene needs,
//!   and creatures appear as they are rebuilt.
//! - **Builds.** Creatures build on worker threads and appear when ready,
//!   which depends on wall-clock time; the plaza is laid out on a thread
//!   of its own. [`StageOptions`] with [`BuildMode::Inline`] builds
//!   creatures and lays out the plaza inside the first render call that
//!   needs them instead, so a script driving the stage with a virtual
//!   clock gets the same frames every run. Face sets and new texture edges
//!   are rasterized the same way, on the workers or inline. A creature's
//!   reach box (the space it moves through, which the stage camera frames),
//!   stage camera and fit to its 2D picture are worked out on the thread
//!   that builds it, never in a command or a read. [`Stage::events`]
//!   reports each creature ready.
//! - **Faces.** A face changes only to a face set already on the GPU, and
//!   only under a blink, so no frame shows a missing face, two faces, or
//!   lights from another mood than the face. [`Stage`] documents the rules:
//!   drawn moods, face commands held until their set is drawable, which
//!   sets stay resident, and the texture edge a robot is drawn at.
//! - **Surface and colour.** The stage configures a window's surface
//!   itself: an sRGB format where the surface offers one, and the size of
//!   the latest [`Stage::resize`], set by the next render call on the
//!   render thread, so no frame is drawn at another size. A
//!   `CAMetalLayer` (`Stage::with_layer`) is the exception: the stage never
//!   sets a property of the layer, on any thread, because setting one off
//!   the main thread opens an implicit Core Animation transaction that
//!   lays out and displays the window's layers on the render thread. The
//!   host sets the layer's properties on the main thread from
//!   [`Stage::layer_settings`] (pixel format `bgra8Unorm_srgb`, the
//!   stage's device, opacity and the rest) and its drawable size on each
//!   layout; the stage only takes drawables and presents them, and draws
//!   each frame at its drawable's own size. Shading runs in
//!   linear light. Over an opaque background the surface is opaque and
//!   stores the frame encoded to sRGB on write. Over a transparent
//!   background every frame clears to (0, 0, 0, 0), the surface
//!   composites premultiplied alpha, and each pixel is stored as
//!   premultiplied sRGB: the straight colour encoded to sRGB, then
//!   multiplied by alpha (`encode(c)·a`), written through a view of the
//!   surface without its sRGB encoding. These are the bytes a
//!   premultiplied image of the same frame holds, and what a window
//!   system reads from a layer that is not opaque, so the host's own
//!   background shows through and the ground shadow blends over it. A
//!   layer's drawables store the same bytes as a surface on that layer
//!   would.
//! - **A host's texture.** `Stage::render_to_texture` draws each frame
//!   into a texture the host owns, on the host's device and queue
//!   (`WgpuRenderer::texture_with_device`), for a host that composites the
//!   stage into its own frame. The texture is one of `Rgba8UnormSrgb`,
//!   `Bgra8UnormSrgb`, `Rgba8Unorm` and `Bgra8Unorm`, chosen when the stage
//!   is made, with render-attachment usage and the size of the latest
//!   [`Stage::resize`]; any other is refused with
//!   [`RenderStatus::WrongTarget`] and changes nothing. The frame is
//!   submitted on the host's queue before the call returns, which never
//!   waits on the GPU and reads nothing back. Each pixel holds the bytes a
//!   premultiplied image of the frame holds, as a surface does: over a
//!   transparent background premultiplied sRGB, `encode(c)·a`, written
//!   through the texture's own view, so the host lists no extra view
//!   formats.
//! - **Images.** [`Stage::render_to_image`] returns sRGB RGBA8, top row
//!   first, tightly packed, in the straight or premultiplied alpha chosen
//!   when the stage was made. [`Stage::frame_stats`] times the read-back
//!   apart from the drawing, and on a surface the wait for a drawable, so
//!   its CPU time counts the frame's work and not its waiting.
//! - **Devices.** `Stage::offscreen`, the surface constructors and
//!   `Stage::with_layer` make a device of their own; `Stage::offscreen_with_device` and
//!   `WgpuRenderer::texture_with_device` draw with the
//!   host's `wgpu::Device` and `wgpu::Queue` and leave that device's
//!   callbacks to the host. Every constructor returns
//!   [`StageError::NoGraphicsDevice`] when no GPU adapter exists, never a
//!   panic. The stage uses only the `wgpu` crate's own API, of the 30.0
//!   series, re-exported as `avatar_3d_stage::wgpu`, so a host's patched
//!   wgpu is the one copy a build links.
//! - **Memory.** [`Stage::frame_stats`] reports the GPU memory the
//!   renderer estimates it holds. [`Stage::memory_report`], a diagnostic,
//!   breaks it down with peaks, and counts the texture pixels held on the
//!   CPU: none once uploaded.
//!
//! [`Stage`] documents the order of steps within a render call, the commit
//! point, the creatures' lifecycle, the plaza and the stage camera, and
//! destroy's bound.

pub mod fake;

mod build;
mod camera;
mod clock;
mod events;
mod faces;
#[cfg(feature = "gpu")]
mod gpu;
mod held;
mod layout;
mod memory;
mod renderer;
mod scene;
mod screen;
mod spec;
mod stage;
mod stats;

pub use avatar_3d_wgpu::plaza::{Footprint, Plaza};
pub use avatar_3d_wgpu::view::View;
#[cfg(feature = "gpu")]
pub use avatar_3d_wgpu::{Alpha, Background};
pub use build::{
    BuildMode, BuildRequest, Builder, CreatureBuilder, FaceRequest, JobInfo, LayersRequest,
    StageOptions, Work,
};
pub use camera::{
    picture_fit, picture_view, PictureMargins, PictureSquare, MAX_PITCH, MAX_TURN_IN, MAX_ZOOM,
    MIN_PITCH, MIN_ZOOM, WILD_AZIMUTH,
};
pub use clock::{DUE_SLACK, MAX_STEP, UNCAPPED_PERIOD};
pub use events::{CommandKind, Event, EVENT_CAPACITY};
pub use faces::{
    edge_target, knit_detail_target, EdgeCanvas, FIRST_EDGE, FIRST_KNIT_DETAIL, HOLD_AT_MOST,
    KNIT_HYSTERESIS, KNIT_TIERS, LATE_AFTER, RELEASE_AFTER, SHRINK_AFTER, SHUT,
};
#[cfg(feature = "gpu")]
pub use gpu::{DeviceLoss, WgpuRenderer, WgpuRobot};
pub use layout::{rest_footprint, LayoutRequest, LAYOUT_INTERVAL};
pub use memory::{Gauge, MemoryReport};
pub use renderer::{
    DrawItem, Failure, Frame, GpuMemory, Image, LayerChange, LayerSettings, RenderError, Renderer,
    Target,
};
pub use screen::{ScreenAnchor, ANCHOR_NAMES};
pub use spec::{
    CreatureSpec, SkipReason, KNITTED_TOYS, PIXEL_CRITTERS, SMALL_ROBOTS, SMALL_ROBOTS_VERSION,
    SPROUTS, WILD, WILD_PLUS,
};
pub use stage::{InvalidArgument, RenderStatus, Stage, StageError, StageView};
pub use stats::{FrameStats, Series, Times, STATS_WINDOW};
/// The `wgpu` crate the stage draws with, re-exported so a host makes the
/// instance, surface, device and queue it hands the stage with the same
/// version, rather than linking a second copy of wgpu.
#[cfg(feature = "gpu")]
pub use wgpu;
