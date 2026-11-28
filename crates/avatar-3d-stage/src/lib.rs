//! The 3D stage: a scene of small robots keyed by the caller's strings (an
//! agent's id, say), their motion, and a clock, drawn through a renderer.
//!
//! [`Stage`] is the whole interface a host uses. Its scene core decides on
//! the CPU everything a frame shows: the cast and each key's builds, the
//! actors and their commands, the clock and fps cap, pause, events and
//! statistics. It drives the GPU only through the [`Renderer`] trait;
//! [`fake::FakeRenderer`] implements that trait without a GPU, so every
//! rule here is tested on any machine.
//!
//! # The host contract
//!
//! - **Threads.** `create` (a constructor) may run on any thread. Commands
//!   ([`Stage::set_creatures`], [`Stage::set_state`], [`Stage::play`],
//!   [`Stage::set_view`], [`Stage::orbit`], [`Stage::zoom`],
//!   [`Stage::resize`], [`Stage::set_max_fps`], [`Stage::tap`],
//!   [`Stage::pause`], [`Stage::resume`]) and reads ([`Stage::anchors`],
//!   [`Stage::events`], [`Stage::frame_stats`]) may come from any thread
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
//! - **Units.** Positions on screen, for [`Stage::tap`] and
//!   [`Stage::anchors`], are in view points: origin top-left, y down. The
//!   `scale` given with the size converts points to device pixels.
//! - **Pause** frees the GPU memory (robots, faces, frame targets) as soon
//!   as no frame is in flight: at once, or at the end of a running render
//!   call, with no further call from the host. Until [`Stage::resume`],
//!   render calls return [`RenderStatus::Paused`] at once without drawing.
//!   Resume rebuilds lazily: the next frames upload what the scene needs,
//!   and creatures appear as they are rebuilt.
//! - **Builds.** Robots build on worker threads and appear when ready,
//!   which depends on wall-clock time; the plaza is laid out on a thread
//!   of its own. [`StageOptions`] with [`BuildMode::Inline`] builds robots
//!   and lays out the plaza inside the first render call that needs them
//!   instead, so a script driving the stage with a virtual clock gets the
//!   same frames every run. Face sets and new texture edges are rasterized
//!   the same way, on the workers or inline. A robot's reach box (the
//!   space it moves through, which the stage camera frames) and stage
//!   camera are worked out on the thread that builds it, never in a
//!   command or a read. [`Stage::events`] reports each creature ready.
//! - **Faces.** A face changes only to a face set already on the GPU, and
//!   only under a blink, so no frame shows a missing face, two faces, or
//!   lights from another mood than the face. [`Stage`] documents the rules:
//!   drawn moods, face commands held until their set is drawable, which
//!   sets stay resident, and the texture edge a robot is drawn at.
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
    BuildMode, BuildRequest, Builder, FaceRequest, JobInfo, LayersRequest, RobotBuilder,
    StageOptions, Work,
};
pub use camera::{MAX_PITCH, MAX_ZOOM, MIN_PITCH, MIN_ZOOM};
pub use clock::{DUE_SLACK, MAX_STEP, UNCAPPED_PERIOD};
pub use events::{CommandKind, Event, EVENT_CAPACITY};
pub use faces::{
    edge_target, FIRST_EDGE, HOLD_AT_MOST, LATE_AFTER, RELEASE_AFTER, SHRINK_AFTER, SHUT,
};
#[cfg(feature = "gpu")]
pub use gpu::{DeviceLoss, WgpuRenderer, WgpuRobot};
pub use layout::{rest_footprint, LayoutRequest, LAYOUT_INTERVAL};
pub use memory::{Gauge, MemoryReport};
pub use renderer::{
    DrawItem, Failure, Frame, GpuMemory, Image, LayerChange, RenderError, Renderer, Target,
};
pub use screen::{ScreenAnchor, ANCHOR_NAMES};
pub use spec::{CreatureSpec, SkipReason, SMALL_ROBOTS, SMALL_ROBOTS_VERSION};
pub use stage::{InvalidArgument, RenderStatus, Stage, StageError, StageView};
pub use stats::{FrameStats, Series, Times, STATS_WINDOW};
/// The wgpu the stage draws with, for the instance, surface, device and
/// queue a host hands it: the 30.0 series, the one copy a build links.
#[cfg(feature = "gpu")]
pub use wgpu;
