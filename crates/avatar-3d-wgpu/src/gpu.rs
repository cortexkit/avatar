//! The wgpu side: pipelines, a robot's buffers and textures on the GPU, and
//! offscreen frames read back as RGBA8 or drawn onto a window ([`surface`]).

mod surface;
mod times;

pub use surface::{SurfaceSetup, HOST_TEXTURE_FORMATS};

use std::borrow::Cow;
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError};

use avatar_3d::mesh::{KnitCoord, QuadCorner};
use avatar_3d::model::{facing, texture_slots, Facing, GroundShadow, Model, Skin, TextureSurface};
use avatar_3d::motion::Pose;
use avatar_small_robots::Rgb;

use crate::border;
use crate::colour::{linear, srgb_to_linear};
use crate::frame::{self, Shadow, ShadowEdge};
use crate::layers::{self, Residency};
use crate::upload::{convert, mip_chain, mip_levels};
use crate::view::View;
use crate::{DEPTH_FORMAT, SAMPLE_COUNT, SHADER, TARGET_FORMAT, TEXTURE_FORMAT};

/// Why the renderer could not start or finish a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RenderError {
    /// No GPU adapter was found.
    NoAdapter(String),
    /// The adapter refused a device.
    NoDevice(String),
    /// The device refused the renderer's shaders, pipelines or the other
    /// objects it makes when it starts.
    Pipeline(String),
    /// The frame could not be read back.
    Readback(String),
    /// Waiting for the GPU to finish failed.
    Wait(String),
    /// A window's surface cannot be drawn to.
    Surface(String),
    /// The GPU device was lost ([`Renderer::device_lost`]). Nothing it
    /// holds can be used again; a new renderer has to be made.
    DeviceLost,
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAdapter(m) => write!(f, "no GPU adapter: {m}"),
            Self::NoDevice(m) => write!(f, "no GPU device: {m}"),
            Self::Pipeline(m) => write!(f, "the GPU pipelines could not be made: {m}"),
            Self::Readback(m) => write!(f, "readback failed: {m}"),
            Self::Wait(m) => write!(f, "waiting for the GPU failed: {m}"),
            Self::Surface(m) => write!(f, "the window's surface: {m}"),
            Self::DeviceLost => f.write_str("the GPU device was lost"),
        }
    }
}

impl std::error::Error for RenderError {}

/// A frame read back from the GPU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width × height × 4` bytes, RGBA8 sRGB, rows top first. Alpha is 255
    /// throughout under an opaque background; under a transparent one it
    /// is each pixel's coverage, and the colour is straight or
    /// premultiplied as read back ([`Alpha`]).
    pub pixels: Vec<u8>,
}

/// What a frame shows behind its robots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Background {
    /// An sRGB colour. Every pixel of the frame has alpha 1.
    Opaque(Rgb),
    /// Nothing: the frame clears to (0, 0, 0, 0), and the robots and their
    /// ground shadows are drawn as linear colour premultiplied by their
    /// coverage, with that coverage as alpha.
    Transparent,
}

/// How the colour of a frame with a transparent background is read back
/// ([`Renderer::render_as`]). A frame with an opaque background reads back
/// the same either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alpha {
    /// The sRGB colour multiplied by alpha: the usual premultiplied form
    /// of an RGBA8 image.
    Premultiplied,
    /// The sRGB colour itself, with RGB 0 where alpha is 0.
    Straight,
}

/// One robot in a scene, in a pose, standing at an offset from the origin.
#[derive(Clone, Copy, Debug)]
pub struct Item<'a> {
    /// The robot as built.
    pub robot: &'a Model,
    /// The same robot uploaded with [`Renderer::upload`] or
    /// [`Renderer::upload_consuming`].
    pub gpu: &'a GpuRobot,
    /// Its pose this frame.
    pub pose: &'a Pose,
    /// Where its model origin stands in the scene, in model units.
    pub offset: [f64; 3],
    /// Its knit detail size this frame: the size in pixels the creature's
    /// 2D drawing would be shown at for the same apparent creature, which
    /// decides how much of a knitted part's knitting shows
    /// ([`avatar_3d::model::GROOVES_FROM`],
    /// [`avatar_3d::model::STITCHES_FROM`]). 0 shows plain yarn; a creature
    /// with no knitted part draws the same whatever it is.
    pub knit_detail_px: f64,
}

/// What one frame draws.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    /// The camera; its aspect should be `width / height`.
    pub view: View,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// What shows behind the robots.
    pub background: Background,
    /// Whether each robot's ground shadow is drawn. With shadows off a frame
    /// shows the robots alone: the 3D counterpart of dropping the 2D
    /// creatures' `ground_shadow` role, for a host that shows the robots
    /// with no ground plane under them.
    pub shadows: bool,
    /// The robots, each at most once: a robot's per-frame buffers hold one
    /// pose.
    pub items: &'a [Item<'a>],
}

/// The offscreen renderer: one device, its pipelines, and the frame targets
/// of the last size drawn.
///
/// # A lost device
///
/// A renderer that made its own device ([`Renderer::new`],
/// [`Renderer::for_surface`]) watches it: when the device is lost, wgpu's
/// errors from then on are recorded instead of panicking,
/// [`Renderer::device_lost`] turns true, [`Renderer::device_lost_reason`]
/// says why, and the calls that report errors return
/// [`RenderError::DeviceLost`]. A renderer on a host's device
/// ([`Renderer::from_device`]) leaves the device's callbacks to the host.
///
/// # Renderers per process
///
/// A renderer on a device with timestamp queries ([`Renderer::timestamps`])
/// keeps them in one query set, which on Metal holds one counter sample
/// buffer for as long as the renderer lives. A process can hold at most 32
/// of those (measured on an Apple M5 Max), counting any its host made
/// itself, so at most 32 such renderers live at once. Metal refuses the
/// next one's buffer and wgpu then loses its device: [`Renderer::new`] and
/// [`Renderer::for_surface`] report that as [`RenderError::NoDevice`], and
/// a renderer made with [`Renderer::from_device`] leaves the host's device
/// lost.
pub struct Renderer {
    /// The adapter the device came from; `None` on a host's device, which
    /// then cannot configure a surface.
    adapter: Option<wgpu::Adapter>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    info: wgpu::AdapterInfo,
    /// Whether the multisampled colour and depth targets are made
    /// transient ([`makes_transient_targets`]).
    transient: bool,
    robot_layout: wgpu::BindGroupLayout,
    robot_pipeline: wgpu::RenderPipeline,
    border_pipelines: BorderPipelines,
    shadow_pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    /// The nearest-neighbour sampler the pixel finish's textures are read
    /// with, so each texel keeps its square edges.
    texel_sampler: wgpu::Sampler,
    frame_buffer: wgpu::Buffer,
    frame_group: wgpu::BindGroup,
    targets: Mutex<Option<Targets>>,
    /// The buffers a frame's per-frame data passes through.
    per_frame: Mutex<PerFrame>,
    timer: Option<Timer>,
    /// The GPU times of frames presented or read back, read without
    /// waiting; `None` without timestamp queries.
    frame_times: Option<Mutex<times::FrameTimes>>,
    /// What draws frames onto windows, made for the first one.
    blit: Mutex<Option<surface::Blit>>,
    /// The formats of the surfaces [`Renderer::configure`] set up to
    /// composite premultiplied alpha from sRGB-encoded colour, which
    /// [`Renderer::present`] writes as premultiplied sRGB.
    premultiplied_surfaces: Mutex<Vec<wgpu::TextureFormat>>,
    /// Robot array textures replaced or given back, kept until the GPU has
    /// finished the frames that could sample them.
    retired: Mutex<Vec<Retired>>,
    /// The bytes of the textures in `retired`.
    retired_bytes: AtomicU64,
    /// Set once the device is lost, by wgpu's device-lost callback or
    /// [`Renderer::lose_device`].
    lost: Arc<Lost>,
    /// Set by [`Renderer::submit_as`] until [`Renderer::read_image`] reads
    /// that frame back.
    image_waiting: AtomicBool,
}

/// What draws the creatures' borders: each creature once more, enlarged by
/// its border's width, keeping only the triangles that face away from the
/// viewer.
struct BorderPipelines {
    /// For parts as built, whose triangles wind outward.
    built: wgpu::RenderPipeline,
    /// For parts a bone mirrors, whose triangles wind the other way.
    mirrored: wgpu::RenderPipeline,
}

/// Whether a renderer's device is lost, and why.
#[derive(Debug, Default)]
struct Lost {
    flag: AtomicBool,
    /// The first reason recorded: why the device went. Anything reported
    /// after that follows from the loss.
    reason: Mutex<Option<String>>,
}

impl Lost {
    /// Records that the device is lost, and why, unless a reason is
    /// recorded already.
    fn record(&self, reason: String) {
        // The reason is in place before the flag is, so whoever sees the
        // flag can read why.
        self.reason
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert(reason);
        self.flag.store(true, Ordering::Release);
    }

    fn is_set(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }

    fn reason(&self) -> Option<String> {
        self.reason
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// A robot array texture no later frame samples, which the GPU may still be
/// reading.
struct Retired {
    texture: wgpu::Texture,
    /// Its bytes, mip levels included.
    bytes: u64,
    /// Set once the GPU has finished every submission made up to its
    /// retirement.
    done: Arc<AtomicBool>,
}

/// The timestamp queries that time a drawn frame's scene pass on the GPU.
struct Timer {
    /// Every timestamp query the renderer has, in one set: the first two
    /// are the scene pass's start and end for [`Submitted::wait`], and
    /// the frame times' slots take the rest ([`times::FrameTimes`]). On
    /// Metal each query set takes a counter sample buffer, of which a
    /// process can hold at most 32, so the renderer makes only one.
    queries: wgpu::QuerySet,
    /// Where the queries resolve to, on the GPU.
    resolve: wgpu::Buffer,
    /// The resolved timestamps copied where the CPU can map them.
    readback: wgpu::Buffer,
    /// Nanoseconds per timestamp tick.
    period: f64,
}

/// The bytes of two resolved timestamps.
const TIMESTAMP_BYTES: u64 = 2 * wgpu::QUERY_SIZE as u64;

/// The timestamp queries [`Submitted::wait`] reads, at the start of the
/// renderer's query set ([`Timer::queries`]): the scene pass's start and
/// end.
const TIMER_QUERIES: u32 = 2;

impl fmt::Debug for Renderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Renderer")
            .field("adapter", &self.info.name)
            .field("backend", &self.info.backend)
            .finish_non_exhaustive()
    }
}

/// A robot's geometry, textures and per-frame buffers on the GPU.
#[derive(Debug)]
pub struct GpuRobot {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    uniform: wgpu::Buffer,
    joints: wgpu::Buffer,
    materials: wgpu::Buffer,
    /// Per material, its colours under the pixel finish
    /// ([`frame::pixel_lanes`]), written once at upload.
    pixel_colours: wgpu::Buffer,
    /// The knitted materials' yarns ([`frame::yarn_words`]), written once
    /// at upload.
    yarns: wgpu::Buffer,
    /// Per material, the colour of the border round its parts
    /// ([`frame::ink_lanes`]), written once at upload.
    inks: wgpu::Buffer,
    /// Where each part's indices end, and the bone that decides whether the
    /// part is mirrored: its own, or a skinned part's strongest. Empty for
    /// a creature without a border.
    bordered: Vec<(u32, usize)>,
    /// Per texture, its canvas and its layer ([`layers::binding_data`]).
    bindings: wgpu::Buffer,
    /// Per texture, its canvas as `bindings` holds it.
    canvases: Vec<[f32; 3]>,
    /// The resident textures, one layer each.
    texture: wgpu::Texture,
    /// Which layer of `texture` holds each texture.
    residency: Residency,
    group: wgpu::BindGroup,
    bones: usize,
    material_count: usize,
    /// The robot's rest bounds ([`frame::rest_bounds`]), which place its
    /// ground shadow in every frame.
    rest_bounds: [[f64; 3]; 2],
    /// The ground shadow under the robot: its drawing's
    /// ([`Model::ground_shadow`]) unless a host places it otherwise, as one
    /// does that lays the robot over its own 2D picture and wants the
    /// shadow exactly where the picture has it.
    pub ground_shadow: Option<GroundShadow>,
    /// Bytes of the array texture holding the resident textures, mip
    /// levels included.
    pub texture_bytes: u64,
    /// Bytes of vertex and index memory, and of the pixel-finish colours,
    /// yarns and border colours written with them.
    pub geometry_bytes: u64,
    /// Bytes of the buffers rewritten every frame (placement, skin
    /// matrices, material colours) and of the texture bindings.
    pub frame_bytes: u64,
    /// Triangles drawn.
    pub triangles: u32,
}

impl GpuRobot {
    /// Which of the robot's textures are resident, at which layer and edge.
    pub fn residency(&self) -> &Residency {
        &self.residency
    }
}

struct Targets {
    width: u32,
    height: u32,
    colour: wgpu::TextureView,
    resolve: wgpu::Texture,
    resolve_view: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// The buffer a frame is copied into to be read back, made for the
    /// first frame read back at this size ([`readback_bytes`]). A frame
    /// drawn onto a window is never read back, so a renderer that only
    /// presents never makes one.
    readback: Option<wgpu::Buffer>,
    /// The read-back buffer's row length in bytes: a row of the frame
    /// padded to the copy's alignment.
    padded_row: u32,
    /// Binds the resolved frame for the passes that read it: the copy onto
    /// a window and the alpha pass before a read-back. Made for the first
    /// frame that needs it, and kept with the targets.
    resolved_group: Option<wgpu::BindGroup>,
    /// Where a frame with a transparent background is converted to the
    /// alpha it is read back with, made for the first such frame at this
    /// size.
    image: Option<ImageTarget>,
}

/// An RGBA8 texture the alpha pass draws a read-back image into.
struct ImageTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl Targets {
    /// Makes [`Targets::resolved_group`] with `blit`'s layout unless it is
    /// made already.
    fn make_resolved_group(&mut self, device: &wgpu::Device, blit: &surface::Blit) {
        if self.resolved_group.is_none() {
            self.resolved_group = Some(blit.group(device, &self.resolve_view));
        }
    }
}

/// The buffers a frame's per-frame data passes through on its way to the
/// GPU, kept from frame to frame.
#[derive(Default)]
struct PerFrame {
    /// Takes every byte a frame rewrites (the camera, each robot's
    /// placement, skin matrices and material colours, and the
    /// ground-shadow instances) into a buffer mapped for writing, from
    /// which the frame's own command buffer copies each into place before
    /// the scene pass. Its buffers are mapped again once the GPU has
    /// copied out of them, and reused, so a frame makes no buffer, where a
    /// queue write would make a staging buffer for each write.
    belt: Option<wgpu::util::StagingBelt>,
    /// The frame's ground-shadow instances, made larger when a frame needs
    /// more.
    shadows: Option<wgpu::Buffer>,
}

/// The size of the staging belt's buffers: room for the per-frame data of
/// dozens of robots. A frame that needs more gets a buffer of its own size.
const UPLOAD_CHUNK_BYTES: u64 = 1 << 18;

/// Where a frame's upload starts within a staging belt buffer: as copies
/// out of a buffer require.
const UPLOAD_ALIGNMENT: wgpu::BufferSize =
    wgpu::BufferSize::new(wgpu::COPY_BUFFER_ALIGNMENT).expect("a non-zero alignment");

/// Makes `buffer` hold at least `size` bytes: a new, larger buffer when it
/// is smaller. Sizes go up in powers of two, so a scene that grows makes
/// few buffers.
fn grow(
    device: &wgpu::Device,
    buffer: &mut Option<wgpu::Buffer>,
    label: &'static str,
    usage: wgpu::BufferUsages,
    size: u64,
) {
    if buffer.as_ref().is_some_and(|b| b.size() >= size) {
        return;
    }
    *buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size.max(4096).next_power_of_two(),
        usage,
        mapped_at_creation: false,
    }));
}

/// One vertex as the robot pipeline reads it.
const VERTEX_BYTES: u64 = 108;
/// One shadow instance: the disc's middle and its two spans, its colour and
/// opacity, how its edge runs and how far past the rim it is drawn.
const SHADOW_BYTES: u64 = 60;
/// The bytes of the frame's uniform: the view and projection matrices and
/// the background.
const FRAME_BYTES: u64 = 144;
/// Where a vertex holds the way it moves outward for the border: after its
/// place in the knitting.
const PUSH_OFFSET: u64 = 100;
/// The no-texture marker of a vertex's shaded-layer slot.
const NO_TEXTURE: u32 = u32::MAX;
/// A vertex flag: its triangle is tagged textured front.
const FLAG_TEXTURED_FRONT: u32 = 1;
/// A vertex flag: its triangle's outward normal has z > 0 at rest.
const FLAG_FACING_FRONT: u32 = 2;
/// A vertex flag: its triangle's shaded layer is bound to the back
/// ([`avatar_3d::model::TextureSurface::FacingBack`]), so the shader fades
/// it by the rest normal's −z.
const FLAG_BACK_LAYER: u32 = 4;
/// A vertex flag: its part is drawn with the pixel finish, and the flags
/// also hold its quad's rest direction and step edges.
const FLAG_PIXEL: u32 = 8;
/// Where a pixel-finish vertex's flags hold its rest direction's index
/// ([`avatar_3d::mesh::Direction::index`]), in three bits.
const DIRECTION_SHIFT: u32 = 4;
/// Where a pixel-finish vertex's flags hold its quad's step edges
/// ([`avatar_3d::mesh::QuadCorner::step_bits`]), in four bits.
const STEPS_SHIFT: u32 = 8;
/// A vertex flag: its part is knitted, and the vertex carries its knit
/// coordinates.
const FLAG_KNIT: u32 = 1 << 12;
/// Where a vertex's flags hold the drawing that runs straight through its
/// part ([`Model::through_layer`]): one more than its index, or 0 for none.
const THROUGH_SHIFT: u32 = 16;
/// The bytes of the uniform each robot's per-frame data starts with: its
/// placement matrix, its face slots, and its knit detail size with its
/// border's reach.
const UNIFORM_BYTES: u64 = 96;
/// The format a frame with a transparent background is converted into
/// before it is read back: plain RGBA8, as the alpha pass encodes sRGB
/// itself.
const IMAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// What a submitted frame is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    /// An image to read back, its colour with this alpha.
    Image(Alpha),
    /// A frame drawn with [`Renderer::draw`], timed for
    /// [`Submitted::wait`] and not read back.
    Timed,
    /// A frame drawn onto a window or a host's texture, not read back.
    Shown,
}

/// A frame [`Renderer::draw`] submitted, which the GPU may still be
/// drawing.
#[must_use = "wait for the frame before drawing the next one"]
#[derive(Debug)]
pub struct Submitted<'r> {
    renderer: &'r Renderer,
}

impl Submitted<'_> {
    /// Waits until the GPU has finished the frame and returns how long its
    /// scene pass took there, in seconds, from timestamps written at the
    /// pass's start and end. `None` when the device has no timestamp
    /// queries, or they read back as no time at all.
    pub fn wait(self) -> Result<Option<f64>, RenderError> {
        let renderer = self.renderer;
        renderer.wait_idle()?;
        let Some(timer) = &renderer.timer else {
            return Ok(None);
        };
        // The timestamps are resolved only once the frame has finished. On
        // Metal, a resolve recorded after the pass in the frame's own
        // submission read the end timestamp before the GPU had written it,
        // so each frame's end came back with the next frame.
        let mut encoder = renderer
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame time"),
            });
        encoder.resolve_query_set(&timer.queries, 0..TIMER_QUERIES, &timer.resolve, 0);
        encoder.copy_buffer_to_buffer(&timer.resolve, 0, &timer.readback, 0, TIMESTAMP_BYTES);
        renderer.queue.submit([encoder.finish()]);
        let slice = timer.readback.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            // The receiver waits below, so the send cannot fail.
            let _ = tx.send(r);
        });
        renderer.wait_idle()?;
        rx.recv()
            .map_err(|e| RenderError::Readback(e.to_string()))?
            .map_err(|e| RenderError::Readback(e.to_string()))?;
        let ticks = {
            let data = slice
                .get_mapped_range()
                .map_err(|e| RenderError::Readback(e.to_string()))?;
            let stamp = |i: usize| {
                let mut bytes = [0; 8];
                bytes.copy_from_slice(&data[8 * i..8 * i + 8]);
                u64::from_le_bytes(bytes)
            };
            stamp(1).checked_sub(stamp(0))
        };
        timer.readback.unmap();
        Ok(ticks
            .filter(|t| *t > 0)
            .map(|t| t as f64 * timer.period * 1e-9))
    }
}

/// The bytes of the frame targets [`Renderer`] keeps for a frame of this
/// size that is read back, when every target takes memory of its own: the
/// multisampled colour and depth, the resolved colour, and the read-back
/// buffer ([`readback_bytes`]). Reading back a frame with a transparent
/// background adds [`transparent_image_bytes`]. A frame drawn onto a window
/// needs no read-back buffer, so its targets take [`readback_bytes`] less.
///
/// That is the count on an adapter where transient attachments save no
/// memory. Where they do, the multisampled colour and depth are transient
/// ([`Renderer::transient_targets`]) and take none, and
/// [`Renderer::frame_target_bytes`] counts only the resolved colour.
pub fn target_bytes(width: u32, height: u32) -> u64 {
    targets_in_memory(width, height, false) + readback_bytes(width, height)
}

/// The bytes of the targets every frame of this size draws into, the
/// read-back buffer aside: the multisampled colour and depth, counted as
/// none when they are `transient`, and the resolved colour.
fn targets_in_memory(width: u32, height: u32, transient: bool) -> u64 {
    let pixels = u64::from(width) * u64::from(height);
    let samples = u64::from(SAMPLE_COUNT);
    // Rgba8UnormSrgb colour and Depth32Float depth both take four bytes a
    // sample.
    let multisampled = if transient {
        0
    } else {
        4 * pixels * samples + 4 * pixels * samples
    };
    multisampled + 4 * pixels
}

/// The row length in bytes of a frame `width` pixels wide as the read-back
/// buffer holds it: 4 bytes a pixel, padded to the copy's alignment.
fn padded_row(width: u32) -> u32 {
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    (4 * width).div_ceil(align) * align
}

/// The bytes [`Renderer`] adds to a frame's targets once a frame of this
/// size has been read back: the buffer its pixels are copied into, each
/// row padded to the copy's alignment. The buffer stays until the frame
/// size changes or the targets are released. Frames drawn onto a window
/// ([`Renderer::present`]) or timed ([`Renderer::draw`]) never make it.
pub fn readback_bytes(width: u32, height: u32) -> u64 {
    u64::from(padded_row(width)) * u64::from(height)
}

/// Whether the renderer makes its multisampled colour and depth targets
/// transient on the adapter `info` describes: only where the adapter says
/// that transient attachments save memory, as Apple's GPUs do by keeping
/// such a texture in tile memory for the length of the pass. Where they
/// save nothing, or the adapter cannot say, as on the web, the targets are
/// made as ordinary textures.
fn makes_transient_targets(info: &wgpu::AdapterInfo) -> bool {
    info.transient_saves_memory == Some(true)
}

/// The usage of the multisampled colour and depth targets. A transient
/// texture's contents last only for the pass that writes them, so the
/// scene pass clears both when it begins and discards both when it ends,
/// keeping the colour only through its resolve; no other pass uses them.
fn multisampled_usage(transient: bool) -> wgpu::TextureUsages {
    if transient {
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TRANSIENT_ATTACHMENT
    } else {
        wgpu::TextureUsages::RENDER_ATTACHMENT
    }
}

/// The bytes [`Renderer`] adds to a frame's targets ([`target_bytes`]) once
/// a frame of this size with a transparent background has been read back:
/// the RGBA8 image its colour is converted into before the copy out
/// ([`Renderer::render_as`]). They stay until the frame size changes.
pub fn transparent_image_bytes(width: u32, height: u32) -> u64 {
    4 * u64::from(width) * u64::from(height)
}

impl Renderer {
    /// Starts a renderer on the system's preferred high-performance adapter.
    /// The `WGPU_BACKEND` environment variable can pick the backend.
    ///
    /// Fails with [`RenderError::NoDevice`], saying why, when the device is
    /// lost while the renderer starts, as it is when the process already
    /// holds as many renderers as Metal allows (see "Renderers per
    /// process" on [`Renderer`]).
    pub fn new() -> Result<Self, RenderError> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        Self::on_instance(&instance, None)
    }

    /// Starts a renderer on `instance`'s preferred high-performance adapter
    /// among those that can present to `surface`, if one is given.
    fn on_instance(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self, RenderError> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: surface,
            apply_limit_buckets: false,
        }))
        .map_err(|e| RenderError::NoAdapter(e.to_string()))?;
        // Timestamp queries time frames on the GPU when the adapter has
        // them ([`Renderer::draw`]); without them frames draw the same.
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("avatar-3d"),
            required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
            required_limits: required_limits(&adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| RenderError::NoDevice(e.to_string()))?;
        let lost = Arc::new(Lost::default());
        watch(&device, &lost);
        // A shader, pipeline or buffer the device refuses would otherwise
        // reach the error handler `watch` sets, which panics. Captured
        // here, the refusal is reported as an error that says what failed.
        // Each scope catches one kind of error; a Metal shader that fails
        // to compile is an internal error, a descriptor the device does not
        // support a validation error.
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let renderer = Self::with_device(Some(adapter), device, queue, lost);
        // Popped in the reverse order of pushing, as error scopes nest.
        let refused =
            pollster::block_on(validation.pop()).or_else(|| pollster::block_on(internal.pop()));
        Self::started(renderer, refused)
    }

    /// `renderer`, made on a device of its own, unless it failed to start:
    /// the device refused one of the objects it makes (`refused`), or the
    /// device was lost while it started.
    fn started(renderer: Self, refused: Option<wgpu::Error>) -> Result<Self, RenderError> {
        match refused {
            Some(error) => Err(RenderError::Pipeline(error.to_string())),
            // wgpu reports no error for a call that loses the device, such
            // as a timestamp query set Metal refuses, so the loss is seen
            // only through the lost callback `watch` set.
            None if renderer.device_lost() => Err(RenderError::NoDevice(format!(
                "the device was lost while the renderer started: {}",
                renderer.device_lost_reason().unwrap_or_default()
            ))),
            None => Ok(renderer),
        }
    }

    /// Starts a renderer on a device and queue the host made, so it draws
    /// with the host's GPU and its frames can stay there. The renderer
    /// sets no device-lost callback or error handler on the device, so the
    /// host keeps its own: a renderer made here never reports
    /// [`Renderer::device_lost`], and the host learns of a loss from its
    /// own callback. It has no adapter, so it cannot configure a surface
    /// ([`Renderer::configure`]). Timestamp queries time frames when the
    /// device was made with [`wgpu::Features::TIMESTAMP_QUERY`].
    pub fn from_device(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        Self::with_device(None, device, queue, Arc::new(Lost::default()))
    }

    /// The adapter's name and backend.
    pub fn adapter(&self) -> &wgpu::AdapterInfo {
        &self.info
    }

    /// The device the renderer draws with, for a host that wraps a texture
    /// of its own for the renderer to draw into, such as a Core Animation
    /// layer's drawable ([`Renderer::set_up_layer`]).
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// The queue the renderer submits its frames on. Work a host submits on
    /// it after a frame, such as presenting a layer's drawable, runs after
    /// that frame.
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Whether the multisampled colour and depth targets are transient:
    /// kept in the GPU's tile memory while the scene pass draws and
    /// resolves, with no memory of their own. They are where the adapter
    /// reports that transient attachments save memory
    /// ([`wgpu::AdapterInfo::transient_saves_memory`]), as Apple's GPUs do;
    /// elsewhere they are ordinary textures. What is drawn is the same
    /// either way.
    pub fn transient_targets(&self) -> bool {
        self.transient
    }

    /// The bytes of the targets every frame of this size draws into: the
    /// multisampled colour and depth, counted as none when they are
    /// transient ([`Renderer::transient_targets`]), as they then take no
    /// memory, and the resolved colour. Reading a frame back adds
    /// [`readback_bytes`], and reading back a frame with a transparent
    /// background [`transparent_image_bytes`] as well; a renderer that
    /// only presents to a window adds neither.
    pub fn frame_target_bytes(&self, width: u32, height: u32) -> u64 {
        targets_in_memory(width, height, self.transient)
    }

    /// Whether frames are timed on the GPU: the device has timestamp
    /// queries. Frames drawn with [`Renderer::draw`] give their time to
    /// [`Submitted::wait`]; frames presented ([`Renderer::present`]) or
    /// read back ([`Renderer::submit_as`], [`Renderer::render_as`]) give
    /// theirs to [`Renderer::take_frame_times`], except a frame drawn
    /// while earlier frames' results are all still on their way.
    pub fn timestamps(&self) -> bool {
        self.timer.is_some()
    }

    /// The GPU times, in seconds, of the scene passes of frames presented
    /// or read back, as far as their results have come back since the last
    /// call, oldest first. Never waits for the GPU: a frame's time arrives
    /// a few frames after it was drawn, and a frame drawn while the
    /// earlier frames' results are all still on their way is not timed.
    /// Empty without timestamp queries ([`Renderer::timestamps`]) and once
    /// the device is lost. At most the latest 240 times are kept.
    pub fn take_frame_times(&self) -> Vec<f64> {
        let Some(times) = &self.frame_times else {
            return Vec::new();
        };
        if self.device_lost() {
            return Vec::new();
        }
        let mut times = times.lock().expect("the frame times lock");
        times.read();
        times.take()
    }

    /// Whether the device is lost: the driver reset or removed it, it ran
    /// out of memory, or [`Renderer::lose_device`] destroyed it. Nothing
    /// the renderer holds can be drawn again; make a new renderer and
    /// upload the robots again.
    pub fn device_lost(&self) -> bool {
        self.lost.is_set()
    }

    /// Why the device was lost, once it is ([`Renderer::device_lost`]):
    /// the reason and message wgpu gave, such as memory running out or the
    /// driver losing the device, or that [`Renderer::lose_device`]
    /// destroyed it. `None` while the device is there, and on a host's
    /// device ([`Renderer::from_device`]), whose loss reaches the host's own
    /// callback.
    pub fn device_lost_reason(&self) -> Option<String> {
        self.lost.reason()
    }

    /// Destroys the device, as a driver reset would lose it, so a test can
    /// see how a lost device is reported. Not for use outside tests.
    #[doc(hidden)]
    pub fn lose_device(&self) {
        self.lost
            .record("destroyed on purpose by Renderer::lose_device".to_owned());
        self.device.destroy();
    }

    fn with_device(
        adapter: Option<wgpu::Adapter>,
        device: wgpu::Device,
        queue: wgpu::Queue,
        lost: Arc<Lost>,
    ) -> Self {
        let info = device.adapter_info();
        let transient = makes_transient_targets(&info);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("robots"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SHADER)),
        });
        let uniform = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let storage = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let frag = wgpu::ShaderStages::FRAGMENT;
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &[uniform(0, both)],
        });
        let robot_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("robot"),
            entries: &[
                uniform(0, both),
                storage(1, wgpu::ShaderStages::VERTEX),
                storage(9, wgpu::ShaderStages::VERTEX),
                storage(2, frag),
                storage(3, frag),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: frag,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: frag,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                storage(6, frag),
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: frag,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    count: None,
                },
                storage(8, frag),
            ],
        });
        let robot_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("robot"),
                bind_group_layouts: &[Some(&frame_layout), Some(&robot_layout)],
                immediate_size: 0,
            });
        let shadow_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("shadow"),
                bind_group_layouts: &[Some(&frame_layout)],
                immediate_size: 0,
            });
        let robot_attributes = wgpu::vertex_attr_array![
            0 => Float32x3,
            1 => Float32x3,
            2 => Float32x2,
            3 => Uint32x4,
            4 => Float32x4,
            5 => Uint32x4,
            6 => Uint16x4,
            7 => Float32x3,
        ];
        // The border reads the same buffer: the position, the joints and
        // their weights, the material and, last, the way outward.
        let border_attributes = [
            robot_attributes[0],
            robot_attributes[3],
            robot_attributes[4],
            robot_attributes[5],
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Snorm16x4,
                offset: PUSH_OFFSET,
                shader_location: 8,
            },
        ];
        let shadow_attributes = wgpu::vertex_attr_array![
            0 => Float32x3,
            1 => Float32x3,
            2 => Float32x3,
            3 => Float32x4,
            4 => Float32x2,
        ];
        let multisample = wgpu::MultisampleState {
            count: SAMPLE_COUNT,
            mask: !0,
            alpha_to_coverage_enabled: false,
        };
        let robot_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("robot"),
            layout: Some(&robot_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_robot"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: VERTEX_BYTES,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &robot_attributes,
                })],
            },
            // Open solids show their insides, and a bone may mirror its
            // part, so nothing is culled; the shader turns back faces'
            // normals round.
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample,
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_robot"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: TARGET_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let border_pipeline = |label, near: wgpu::Face| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&robot_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_border"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: VERTEX_BYTES,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &border_attributes,
                    })],
                },
                // Only the far side of the enlarged copy is kept: it lies
                // behind the part, so all of it that shows is what sticks
                // out round the part's edge.
                primitive: wgpu::PrimitiveState {
                    cull_mode: Some(near),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample,
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_border"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: TARGET_FORMAT,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let border_pipelines = BorderPipelines {
            built: border_pipeline("border", wgpu::Face::Front),
            mirrored: border_pipeline("mirrored border", wgpu::Face::Back),
        };
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow"),
            layout: Some(&shadow_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_shadow"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: SHADOW_BYTES,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &shadow_attributes,
                })],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            // The shadows are drawn first and write no depth, so they lie
            // behind every creature and overlapping ones blend.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample,
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_shadow"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: TARGET_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("layers"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 4,
            ..Default::default()
        });
        // The pixel finish reads each texel whole, within a mip level and
        // between levels, so a texel's edges stay where the texture's
        // binding puts them.
        let texel_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("texels"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame"),
            size: FRAME_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame"),
            layout: &frame_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: frame_buffer.as_entire_binding(),
            }],
        });
        let timer = device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY)
            .then(|| Timer {
                queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("frame times"),
                    ty: wgpu::QueryType::Timestamp,
                    count: TIMER_QUERIES + times::QUERIES,
                }),
                resolve: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("frame time resolve"),
                    size: TIMESTAMP_BYTES,
                    usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                }),
                readback: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("frame time readback"),
                    size: TIMESTAMP_BYTES,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                period: f64::from(queue.get_timestamp_period()),
            });
        let frame_times = timer.as_ref().map(|timer| {
            Mutex::new(times::FrameTimes::new(
                &device,
                &queue,
                &timer.queries,
                TIMER_QUERIES,
            ))
        });
        Self {
            adapter,
            device,
            queue,
            info,
            transient,
            robot_layout,
            robot_pipeline,
            border_pipelines,
            shadow_pipeline,
            sampler,
            texel_sampler,
            frame_buffer,
            frame_group,
            targets: Mutex::new(None),
            per_frame: Mutex::new(PerFrame::default()),
            timer,
            frame_times,
            blit: Mutex::new(None),
            premultiplied_surfaces: Mutex::new(Vec::new()),
            retired: Mutex::new(Vec::new()),
            retired_bytes: AtomicU64::new(0),
            lost,
            image_waiting: AtomicBool::new(false),
        }
    }

    /// Uploads a robot: its geometry, its textures converted for sRGB
    /// sampling ([`crate::upload`]) with their mip chains, and per-frame
    /// buffers sized for its bones and materials.
    ///
    /// Every texture is resident at its own index ([`Residency::every`]),
    /// at the edge the robot's textures share; the talking faces
    /// ([`avatar_3d::model::texture_slots`]) are not resident. A texture
    /// built without
    /// pixels, such as a face of a mood outside the build's
    /// [`avatar_3d::model::BuildOptions::moods`], takes a transparent layer
    /// that [`Renderer::restock`] can fill later. The robot keeps its
    /// pixels; [`Renderer::upload_consuming`] frees them instead.
    ///
    /// # Panics
    ///
    /// Panics when the robot's textures do not share one edge.
    pub fn upload(&self, robot: &Model) -> GpuRobot {
        let own: Vec<usize> = (0..robot.textures.len()).collect();
        let residency = Residency::packed(texture_slots(robot), layers::edge(robot), &own);
        let texture = self.layer_texture(&residency);
        for (binding, t) in robot.textures.iter().enumerate() {
            if let (Some(pixels), Some(layer)) = (&t.pixels, residency.layer(binding)) {
                self.write_layer(&texture, layer, residency.px(), pixels);
            }
        }
        self.upload_with(robot, residency, texture)
    }

    /// Uploads a robot as [`Renderer::upload`] does, but takes each
    /// texture's pixels out of the robot and frees them once uploaded, so
    /// no copy stays on the CPU. Only the textures that had pixels are
    /// resident, packed in binding order ([`Residency::packed`]); the
    /// others draw nothing until [`Renderer::restock`] brings them in.
    ///
    /// # Panics
    ///
    /// As [`Renderer::upload`].
    pub fn upload_consuming(&self, robot: &mut Model) -> GpuRobot {
        let resident: Vec<usize> = robot
            .textures
            .iter()
            .enumerate()
            .filter(|(_, t)| t.pixels.is_some())
            .map(|(binding, _)| binding)
            .collect();
        let residency = Residency::packed(texture_slots(robot), layers::edge(robot), &resident);
        let texture = self.layer_texture(&residency);
        for (binding, t) in robot.textures.iter_mut().enumerate() {
            if let (Some(pixels), Some(layer)) = (t.pixels.take(), residency.layer(binding)) {
                self.write_layer(&texture, layer, residency.px(), &pixels);
            }
        }
        self.upload_with(robot, residency, texture)
    }

    /// Moves an uploaded robot to a new resident set at `px` pixels a side:
    /// the textures in `keep`, copied from their current layers on the GPU
    /// with every mip level, and the textures in `fresh`, uploaded from
    /// their pixels (sRGB premultiplied by alpha, `px` × `px` RGBA8, as
    /// [`avatar_3d::robot::face_set`] returns them), which are freed once
    /// uploaded. A change of edge keeps nothing, so `fresh` then holds
    /// every texture the robot needs, marks and chest included.
    ///
    /// The robot gets a new array texture holding exactly the new set,
    /// packed in binding order ([`Residency::plan`]), its bindings buffer's
    /// layer lanes are rewritten, and its bind group is rebuilt. Nothing
    /// waits for the GPU. The old array texture is retired: it is freed
    /// once the GPU has finished every frame submitted before this call,
    /// the last that can sample it, and until then it counts in
    /// [`Renderer::retired_bytes`]. A frame drawn after this call samples
    /// the new set.
    ///
    /// # Panics
    ///
    /// As [`Residency::plan`], and when a texture in `fresh` does not have
    /// `px` × `px` × 4 bytes.
    pub fn restock(
        &self,
        gpu: &mut GpuRobot,
        px: u32,
        keep: &[usize],
        fresh: Vec<(usize, Vec<u8>)>,
    ) {
        self.free_retired();
        let named: Vec<usize> = fresh.iter().map(|(binding, _)| *binding).collect();
        let plan = gpu.residency.plan(px, keep, &named);
        if fresh.is_empty() && plan.residency == gpu.residency {
            return;
        }
        let texture = self.layer_texture(&plan.residency);
        for ((_, pixels), &layer) in fresh.into_iter().zip(&plan.uploads) {
            self.write_layer(&texture, layer, px, &pixels);
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("robot layers"),
            });
        let layer_copy = |texture, mip_level, z| wgpu::TexelCopyTextureInfo {
            texture,
            mip_level,
            origin: wgpu::Origin3d { x: 0, y: 0, z },
            aspect: wgpu::TextureAspect::All,
        };
        for &(from, to) in &plan.copies {
            for level in 0..mip_levels(px) {
                let edge = (px >> level).max(1);
                encoder.copy_texture_to_texture(
                    layer_copy(&gpu.texture, level, from),
                    layer_copy(&texture, level, to),
                    wgpu::Extent3d {
                        width: edge,
                        height: edge,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
        self.queue.write_buffer(
            &gpu.bindings,
            0,
            &layers::canvas_data(&gpu.canvases, &plan.residency),
        );
        // The copies, the fresh layers and the new layer lanes go to the GPU
        // in one submission, after every frame already submitted.
        self.queue.submit([encoder.finish()]);
        gpu.group = self.robot_group(
            [
                &gpu.uniform,
                &gpu.joints,
                &gpu.materials,
                &gpu.bindings,
                &gpu.pixel_colours,
                &gpu.yarns,
                &gpu.inks,
            ],
            &texture,
        );
        let old = std::mem::replace(&mut gpu.texture, texture);
        self.retire_texture(old, gpu.texture_bytes);
        gpu.texture_bytes = plan.residency.texture_bytes();
        gpu.residency = plan.residency;
    }

    /// Gives back an uploaded robot that no later frame draws. Its array
    /// texture is retired as [`Renderer::restock`] retires an old one; its
    /// buffers are dropped at once, and wgpu keeps them for as long as
    /// submitted frames use them.
    pub fn retire(&self, gpu: GpuRobot) {
        self.free_retired();
        // Submits any upload still queued for the robot, so that the
        // texture counts as retired until that upload is done too.
        self.queue.submit([]);
        self.retire_texture(gpu.texture, gpu.texture_bytes);
    }

    /// The bytes of robot array textures retired by [`Renderer::restock`]
    /// or [`Renderer::retire`] and not freed yet, mip levels included. A
    /// retired texture is freed on the first [`Renderer::restock`],
    /// [`Renderer::retire`], drawn frame or [`Renderer::finish_uploads`]
    /// after the GPU has finished the frames that could sample it.
    pub fn retired_bytes(&self) -> u64 {
        self.retired_bytes.load(Ordering::Acquire)
    }

    /// Keeps `texture` until the GPU has finished everything submitted so
    /// far, then lets [`Renderer::free_retired`] drop it.
    fn retire_texture(&self, texture: wgpu::Texture, bytes: u64) {
        let done = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&done);
        // wgpu runs this once the last submission so far has finished on
        // the GPU, from whichever later submit or poll notices it.
        self.queue
            .on_submitted_work_done(move || flag.store(true, Ordering::Release));
        self.retired_bytes.fetch_add(bytes, Ordering::AcqRel);
        self.retired
            .lock()
            .expect("the retired textures lock")
            .push(Retired {
                texture,
                bytes,
                done,
            });
    }

    /// Drops every retired texture the GPU has finished with, which frees
    /// it: no bind group a later frame uses refers to it.
    fn free_retired(&self) {
        let finished: Vec<Retired> = self
            .retired
            .lock()
            .expect("the retired textures lock")
            .extract_if(.., |r| r.done.load(Ordering::Acquire))
            .collect();
        for r in finished {
            drop(r.texture);
            self.retired_bytes.fetch_sub(r.bytes, Ordering::AcqRel);
        }
    }

    /// The rest of an upload once its array texture is made: the geometry,
    /// the per-frame buffers, the bindings buffer with `residency`'s layer
    /// lanes, and the bind group.
    fn upload_with(&self, robot: &Model, residency: Residency, texture: wgpu::Texture) -> GpuRobot {
        let (vertices, indices) = vertex_data(robot);
        let device = &self.device;
        let vertex_buffer =
            self.buffer_with("robot vertices", wgpu::BufferUsages::VERTEX, &vertices);
        let index_buffer = self.buffer_with(
            "robot indices",
            wgpu::BufferUsages::INDEX,
            &bytes_u32(&indices),
        );
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("robot uniform"),
            size: UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let joints = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("robot joints"),
            size: 128 * robot.bones.len().max(1) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let materials = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("robot materials"),
            size: 48 * robot.materials.len().max(1) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let canvases = layers::canvases(robot);
        // Rewritten when the resident set changes ([`Renderer::restock`]).
        let bindings = self.buffer_with(
            "robot texture bindings",
            wgpu::BufferUsages::STORAGE,
            &layers::canvas_data(&canvases, &residency),
        );
        let pixel_colours = self.buffer_with(
            "robot pixel colours",
            wgpu::BufferUsages::STORAGE,
            &pixel_colour_data(robot),
        );
        let yarns = self.buffer_with(
            "robot yarns",
            wgpu::BufferUsages::STORAGE,
            &bytes_u32(&frame::yarn_words(robot).concat()),
        );
        // A binding needs an entry even on a model without materials.
        let mut lanes = frame::ink_lanes(robot).concat();
        lanes.resize(lanes.len().max(4), 0.0);
        let lanes: Vec<u8> = lanes
            .iter()
            .flat_map(|v| (*v as f32).to_le_bytes())
            .collect();
        let inks = self.buffer_with("robot inks", wgpu::BufferUsages::STORAGE, &lanes);
        let group = self.robot_group(
            [
                &uniform,
                &joints,
                &materials,
                &bindings,
                &pixel_colours,
                &yarns,
                &inks,
            ],
            &texture,
        );
        GpuRobot {
            index_count: indices.len() as u32,
            geometry_bytes: (vertices.len() + 4 * indices.len()) as u64
                + pixel_colours.size()
                + yarns.size()
                + inks.size(),
            frame_bytes: uniform.size() + joints.size() + materials.size() + bindings.size(),
            triangles: (indices.len() / 3) as u32,
            vertices: vertex_buffer,
            indices: index_buffer,
            uniform,
            joints,
            materials,
            pixel_colours,
            yarns,
            inks,
            bordered: bordered(robot),
            bindings,
            canvases,
            group,
            bones: robot.bones.len(),
            material_count: robot.materials.len(),
            rest_bounds: frame::rest_bounds(robot),
            ground_shadow: robot.ground_shadow,
            texture_bytes: residency.texture_bytes(),
            texture,
            residency,
        }
    }

    /// A buffer holding `contents`, sized as wgpu's `create_buffer_init`
    /// sizes one: whole 4-byte words, padded with zeros, or no bytes for no
    /// contents. It can be written to, and the contents reach it through
    /// the queue, with the next submission, rather than through a mapping:
    /// on a lost device wgpu makes a buffer that cannot be used, without
    /// reporting an error, and asking for its mapping panics, while a
    /// queue write there is dropped as every call on a lost device is. The
    /// loss is then reported by [`Renderer::device_lost`] and the next
    /// frame.
    fn buffer_with(&self, label: &str, usage: wgpu::BufferUsages, contents: &[u8]) -> wgpu::Buffer {
        let size = (contents.len() as u64).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if size > 0 {
            let data = if contents.len() as u64 == size {
                Cow::Borrowed(contents)
            } else {
                let mut padded = contents.to_vec();
                padded.resize(size as usize, 0);
                Cow::Owned(padded)
            };
            self.queue.write_buffer(&buffer, 0, &data);
        }
        buffer
    }

    /// A robot's bind group over its uniform, joints, materials, bindings,
    /// pixel-colour and yarn buffers, in that order, its array texture and
    /// the two samplers.
    fn robot_group(&self, buffers: [&wgpu::Buffer; 7], texture: &wgpu::Texture) -> wgpu::BindGroup {
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let [uniform, joints, materials, bindings, pixel_colours, yarns, inks] = buffers;
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("robot"),
            layout: &self.robot_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: joints.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: materials.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: bindings.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: pixel_colours.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::Sampler(&self.texel_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: yarns.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: inks.as_entire_binding(),
                },
            ],
        })
    }

    /// An empty array texture for a resident set, with a full mip chain.
    /// Its layers start transparent, as wgpu clears every new texture. It
    /// can be copied from, so a later [`Renderer::restock`] can keep its
    /// layers.
    fn layer_texture(&self, residency: &Residency) -> wgpu::Texture {
        let px = residency.px();
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("robot textures"),
            size: wgpu::Extent3d {
                width: px,
                height: px,
                depth_or_array_layers: residency.texture_layers(),
            },
            mip_level_count: mip_levels(px),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TEXTURE_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    /// Queues one texture's pixels, converted ([`convert`]) with their mip
    /// chain, into a layer of an array texture `px` pixels a side.
    fn write_layer(&self, texture: &wgpu::Texture, layer: u32, px: u32, pixels: &[u8]) {
        assert_eq!(
            pixels.len(),
            4 * px as usize * px as usize,
            "a texture's pixels are {px} × {px} RGBA8"
        );
        for (level, data) in mip_chain(convert(pixels), px).iter().enumerate() {
            let edge = (px >> level).max(1);
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * edge),
                    rows_per_image: Some(edge),
                },
                wgpu::Extent3d {
                    width: edge,
                    height: edge,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// Draws a scene and reads it back. A frame with a transparent
    /// background comes back premultiplied; [`Renderer::render_as`] reads
    /// it back either way.
    ///
    /// # Panics
    ///
    /// Panics when an item's robot and uploaded robot disagree on their
    /// bones or materials, or when one uploaded robot appears twice.
    pub fn render(&self, scene: &Scene<'_>) -> Result<Image, RenderError> {
        self.render_as(scene, Alpha::Premultiplied)
    }

    /// Draws a scene and reads it back with its colour in the form `alpha`
    /// names.
    ///
    /// The frame is drawn as linear colour premultiplied by coverage, and
    /// stored sRGB-encoded. Under an opaque background every pixel has
    /// alpha 1, so the pixels are copied out as drawn. Under a transparent
    /// one a last pass on the GPU decodes each pixel, divides its colour by
    /// its alpha in linear light, encodes the result to sRGB and, for
    /// [`Alpha::Premultiplied`], multiplies it by alpha. That pass draws
    /// into an image the renderer keeps from then on
    /// ([`transparent_image_bytes`]).
    ///
    /// # Panics
    ///
    /// As [`Renderer::render`].
    pub fn render_as(&self, scene: &Scene<'_>, alpha: Alpha) -> Result<Image, RenderError> {
        let targets = self.submit(scene, Purpose::Image(alpha));
        self.read_back(targets.as_ref().expect("the frame targets were just made"))
    }

    /// Draws a scene for [`Renderer::read_image`] to read back, with its
    /// colour in the form `alpha` names, and returns once the frame is
    /// submitted: [`Renderer::render_as`] in two steps, so the time the
    /// CPU takes to draw a frame and the time it waits for its pixels can
    /// be told apart. A frame submitted and not read back is replaced by
    /// the next.
    ///
    /// # Panics
    ///
    /// As [`Renderer::render`].
    pub fn submit_as(&self, scene: &Scene<'_>, alpha: Alpha) -> Result<(), RenderError> {
        if self.device_lost() {
            return Err(RenderError::DeviceLost);
        }
        drop(self.submit(scene, Purpose::Image(alpha)));
        self.image_waiting.store(true, Ordering::Release);
        if self.device_lost() {
            return Err(RenderError::DeviceLost);
        }
        Ok(())
    }

    /// Waits for the frame [`Renderer::submit_as`] submitted and reads it
    /// back. Fails when no frame waits to be read, or it already was.
    pub fn read_image(&self) -> Result<Image, RenderError> {
        if !self.image_waiting.swap(false, Ordering::AcqRel) {
            return Err(RenderError::Readback(
                "no frame waits to be read back".to_owned(),
            ));
        }
        let targets = self.targets.lock().expect("the frame targets lock");
        let targets = targets
            .as_ref()
            .ok_or_else(|| RenderError::Readback("the frame targets were released".to_owned()))?;
        self.read_back(targets)
    }

    /// Frees the frame targets, and stops holding the robot textures
    /// retired so far, without waiting for the GPU: wgpu itself keeps
    /// what a frame still in flight uses until that frame is done, then
    /// frees it. [`Renderer::retired_bytes`] is 0 after the call. The next
    /// frame makes its targets again; a frame submitted with
    /// [`Renderer::submit_as`] and not read back can no longer be.
    pub fn release_frames(&self) {
        *self.targets.lock().expect("the frame targets lock") = None;
        self.image_waiting.store(false, Ordering::Release);
        let retired = std::mem::take(&mut *self.retired.lock().expect("the retired textures lock"));
        for r in retired {
            drop(r.texture);
            self.retired_bytes.fetch_sub(r.bytes, Ordering::AcqRel);
        }
    }

    /// Draws a scene without reading it back, and returns as soon as the
    /// frame is submitted, so the CPU's share of a frame can be timed apart
    /// from the GPU's. [`Submitted::wait`] then waits for the GPU and gives
    /// its time for the frame.
    ///
    /// # Panics
    ///
    /// As [`Renderer::render`].
    pub fn draw(&self, scene: &Scene<'_>) -> Submitted<'_> {
        drop(self.submit(scene, Purpose::Timed));
        Submitted { renderer: self }
    }

    /// Submits every upload still queued and waits until the GPU has
    /// finished it. [`Renderer::upload`] queues its texture copies, which
    /// otherwise run with the next frame. Every retired texture is freed
    /// ([`Renderer::retired_bytes`]).
    pub fn finish_uploads(&self) -> Result<(), RenderError> {
        self.queue.submit([]);
        self.wait_idle()?;
        self.free_retired();
        Ok(())
    }

    /// Waits until the GPU has finished everything submitted.
    fn wait_idle(&self) -> Result<(), RenderError> {
        self.poll_wait(RenderError::Wait)
    }

    /// Waits until the GPU has finished everything submitted; a failed wait
    /// is reported with `failed`, or as [`RenderError::DeviceLost`] when
    /// the device is lost.
    fn poll_wait(&self, failed: fn(String) -> RenderError) -> Result<(), RenderError> {
        // wgpu panics when a wait finds the device lost, after its lost
        // callback has recorded the loss; that panic is reported as the
        // loss. Any other panic goes on as it would have.
        let polled = panic::catch_unwind(AssertUnwindSafe(|| {
            self.device.poll(wgpu::PollType::wait_indefinitely())
        }));
        match polled {
            _ if self.device_lost() => Err(RenderError::DeviceLost),
            Ok(Ok(_)) => Ok(()),
            Ok(Err(e)) => Err(failed(e.to_string())),
            Err(panic) => panic::resume_unwind(panic),
        }
    }

    /// Writes a scene's per-frame buffers, records its pass and submits it:
    /// for an image with the copy to the readback buffer (after the alpha
    /// pass, under a transparent background), and with timestamps when the
    /// device has them, for [`Submitted::wait`] or the frame times. Returns
    /// the frame targets, still locked, for the readback.
    fn submit(&self, scene: &Scene<'_>, purpose: Purpose) -> MutexGuard<'_, Option<Targets>> {
        self.submit_then(scene, purpose, |_, _| {})
    }

    /// [`Renderer::submit`], with `then` recording more passes into the
    /// frame's command encoder after the scene pass and any copy out, so
    /// that the whole frame goes to the GPU in one command buffer.
    fn submit_then(
        &self,
        scene: &Scene<'_>,
        purpose: Purpose,
        then: impl FnOnce(&mut wgpu::CommandEncoder, &mut Targets),
    ) -> MutexGuard<'_, Option<Targets>> {
        for (i, a) in scene.items.iter().enumerate() {
            assert!(
                scene.items[..i].iter().all(|b| !std::ptr::eq(a.gpu, b.gpu)),
                "an uploaded robot appears once per scene"
            );
        }
        // Every byte the frame rewrites goes into one upload, and the
        // frame's command buffer copies each buffer's share into place
        // before the scene pass ([`PerFrame::belt`]).
        let (near, far) = scene.view.clip_range();
        let mut upload = Vec::with_capacity(4096);
        push_matrix(&mut upload, &scene.view.view_matrix());
        push_matrix(&mut upload, &scene.view.projection_matrix(near, far));
        // The background as the shadows mix with it: its sRGB colour, and 0
        // where there is none.
        let behind = match scene.background {
            Background::Opaque(c) => [c.r, c.g, c.b, 255].map(|v| f32::from(v) / 255.0),
            Background::Transparent => [0.0; 4],
        };
        for v in behind {
            upload.extend_from_slice(&v.to_le_bytes());
        }
        let mut copies: Vec<(u64, &wgpu::Buffer, u64)> =
            vec![(0, &self.frame_buffer, upload.len() as u64)];
        let mut mirrored: Vec<Vec<bool>> = Vec::with_capacity(scene.items.len());
        for item in scene.items {
            mirrored.push(item_data(item, scene, &mut upload, &mut copies));
        }
        let shadows_at = upload.len() as u64;
        if scene.shadows {
            for item in scene.items {
                let mut shadow = frame::shadow_within(
                    item.robot,
                    item.pose,
                    &item.gpu.rest_bounds,
                    item.gpu.ground_shadow,
                );
                for (at, by) in shadow.centre.iter_mut().zip(item.offset) {
                    *at += by;
                }
                for v in shadow_data(&shadow, scene) {
                    upload.extend_from_slice(&(v as f32).to_le_bytes());
                }
            }
        }
        let shadow_bytes = upload.len() as u64 - shadows_at;

        let mut guard = self.targets.lock().expect("the frame targets lock");
        if guard
            .as_ref()
            .is_none_or(|t| t.width != scene.width || t.height != scene.height)
        {
            *guard = Some(self.targets(scene.width, scene.height));
        }
        let targets = guard.as_mut().expect("the frame targets were just made");
        let mut per_frame = self.per_frame.lock().expect("the per-frame buffers lock");
        let PerFrame { belt, shadows } = &mut *per_frame;
        if shadow_bytes > 0 {
            let usage = wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST;
            grow(&self.device, shadows, "shadows", usage, shadow_bytes);
        }
        let shadow_buffer = shadows.as_ref().filter(|_| shadow_bytes > 0);
        let belt = belt.get_or_insert_with(|| {
            wgpu::util::StagingBelt::new(self.device.clone(), UPLOAD_CHUNK_BYTES)
        });
        // The upload is never empty: it starts with the camera.
        let size = wgpu::BufferSize::new(upload.len() as u64).expect("the camera's bytes");
        let (upload_buffer, base) = {
            let slice = belt.allocate(size, UPLOAD_ALIGNMENT);
            // The belt hands out buffers mapped for writing, made mapped or
            // mapped again once the GPU has copied out of them. A buffer
            // made on a lost device, or one whose mapping failed because
            // the device was lost, has no mapping, and the frame is not
            // drawn: the call reports the loss ([`Renderer::device_lost`],
            // and the read back or wait that follows).
            if let Ok(mut mapped) = slice.get_mapped_range_mut() {
                mapped.copy_from_slice(&upload);
            }
            (slice.buffer().clone(), slice.offset())
        };

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        // A frame drawn with `draw` writes the timestamps `Submitted::wait`
        // reads; any other frame reads the frame times that have come back,
        // has those of finished frames resolved in its own command buffer,
        // then takes a free slot, if any, for its own.
        let mut frame_times = match purpose {
            Purpose::Timed => None,
            Purpose::Image(_) | Purpose::Shown => self
                .frame_times
                .as_ref()
                .map(|t| t.lock().expect("the frame times lock")),
        };
        let resolved = frame_times.as_mut().map(|times| {
            times.read();
            times.resolve(&mut encoder)
        });
        let slot = frame_times.as_ref().and_then(|times| times.start());
        // The query set and the first of the two queries the scene pass
        // writes its start and end to.
        let queries = match purpose {
            Purpose::Timed => self.timer.as_ref().map(|t| (t.queries.clone(), 0)),
            Purpose::Image(_) | Purpose::Shown => {
                slot.and_then(|(_, first)| self.timer.as_ref().map(|t| (t.queries.clone(), first)))
            }
        };

        for &(offset, buffer, size) in &copies {
            encoder.copy_buffer_to_buffer(&upload_buffer, base + offset, buffer, 0, size);
        }
        if let Some(buffer) = shadow_buffer {
            encoder.copy_buffer_to_buffer(
                &upload_buffer,
                base + shadows_at,
                buffer,
                0,
                shadow_bytes,
            );
        }
        {
            let clear = match scene.background {
                Background::Opaque(colour) => {
                    let [r, g, b] = linear(colour);
                    wgpu::Color { r, g, b, a: 1.0 }
                }
                Background::Transparent => wgpu::Color::TRANSPARENT,
            };
            // Both multisampled targets are cleared on load and discarded
            // on store, the colour kept only through its resolve, as
            // transient targets must be ([`multisampled_usage`]).
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.colour,
                    depth_slice: None,
                    resolve_target: Some(&targets.resolve_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: queries.as_ref().map(|(set, first)| {
                    wgpu::RenderPassTimestampWrites {
                        query_set: set,
                        beginning_of_pass_write_index: Some(*first),
                        end_of_pass_write_index: Some(first + 1),
                    }
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.frame_group, &[]);
            // The shadows first, so that none of them covers a foot or a
            // border.
            if let Some(buffer) = shadow_buffer {
                pass.set_pipeline(&self.shadow_pipeline);
                pass.set_vertex_buffer(0, buffer.slice(..shadow_bytes));
                pass.draw(0..6, 0..scene.items.len() as u32);
            }
            pass.set_pipeline(&self.robot_pipeline);
            for item in scene.items {
                pass.set_bind_group(1, &item.gpu.group, &[]);
                pass.set_vertex_buffer(0, item.gpu.vertices.slice(..));
                pass.set_index_buffer(item.gpu.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..item.gpu.index_count, 0, 0..1);
            }
            // The borders last, when the creatures' depths already hide
            // nearly all of each enlarged copy.
            pass.set_pipeline(&self.border_pipelines.built);
            for (item, mirrored) in scene.items.iter().zip(&mirrored) {
                if item.gpu.bordered.is_empty() {
                    continue;
                }
                pass.set_bind_group(1, &item.gpu.group, &[]);
                pass.set_vertex_buffer(0, item.gpu.vertices.slice(..));
                pass.set_index_buffer(item.gpu.indices.slice(..), wgpu::IndexFormat::Uint32);
                if mirrored.is_empty() {
                    pass.draw_indexed(0..item.gpu.index_count, 0, 0..1);
                    continue;
                }
                let mut start = 0;
                for &(end, bone) in &item.gpu.bordered {
                    pass.set_pipeline(if mirrored[bone] {
                        &self.border_pipelines.mirrored
                    } else {
                        &self.border_pipelines.built
                    });
                    pass.draw_indexed(start..end, 0, 0..1);
                    start = end;
                }
                pass.set_pipeline(&self.border_pipelines.built);
            }
        }
        if let Purpose::Image(alpha) = purpose {
            if targets.readback.is_none() {
                targets.readback = Some(self.readback_buffer(scene.width, scene.height));
            }
            // Under an opaque background every pixel has alpha 1, so the
            // frame is the same straight or premultiplied and is copied out
            // as drawn.
            let source = match scene.background {
                Background::Opaque(_) => &targets.resolve,
                Background::Transparent => {
                    if targets.image.is_none() {
                        targets.image = Some(self.image_target(scene.width, scene.height));
                    }
                    let mut blit = self.blit.lock().expect("the blit lock");
                    let blit = blit.get_or_insert_with(|| surface::Blit::new(&self.device));
                    targets.make_resolved_group(&self.device, blit);
                    let group = targets.resolved_group.as_ref().expect("made above");
                    let image = targets.image.as_ref().expect("made above");
                    self.alpha_pass(&mut encoder, blit, group, &image.view, alpha);
                    &image.texture
                }
            };
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: source,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: targets.readback.as_ref().expect("made above"),
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(targets.padded_row),
                        rows_per_image: Some(scene.height),
                    },
                },
                wgpu::Extent3d {
                    width: scene.width,
                    height: scene.height,
                    depth_or_array_layers: 1,
                },
            );
        }
        then(&mut encoder, targets);
        belt.finish();
        self.queue.submit([encoder.finish()]);
        // The belt's buffer comes back for reuse once the GPU has copied
        // out of it.
        belt.recall();
        if let (Some(times), Some(resolved)) = (frame_times.as_mut(), resolved) {
            times.submitted(resolved, slot.map(|(index, _)| index), &self.queue);
        }
        drop(frame_times);
        drop(per_frame);
        self.free_retired();
        guard
    }

    fn targets(&self, width: u32, height: u32) -> Targets {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = |label, format, samples, usage| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size,
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let attach = wgpu::TextureUsages::RENDER_ATTACHMENT;
        // Written and then resolved or discarded within the scene pass, so
        // transient where that saves memory.
        let multisampled = multisampled_usage(self.transient);
        let colour = texture("colour", TARGET_FORMAT, SAMPLE_COUNT, multisampled);
        // The resolved frame is copied out for readback, or sampled to
        // draw it onto a window.
        let resolve = texture(
            "resolve",
            TARGET_FORMAT,
            1,
            attach | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let depth = texture("depth", DEPTH_FORMAT, SAMPLE_COUNT, multisampled);
        Targets {
            width,
            height,
            colour: colour.create_view(&Default::default()),
            resolve_view: resolve.create_view(&Default::default()),
            resolve,
            depth: depth.create_view(&Default::default()),
            readback: None,
            padded_row: padded_row(width),
            resolved_group: None,
            image: None,
        }
    }

    /// The buffer a frame of this size is copied into to be read back
    /// ([`readback_bytes`]).
    fn readback_buffer(&self, width: u32, height: u32) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: readback_bytes(width, height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// The texture a frame with a transparent background is converted into
    /// before it is read back ([`IMAGE_FORMAT`]).
    fn image_target(&self, width: u32, height: u32) -> ImageTarget {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("image"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: IMAGE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        ImageTarget {
            view: texture.create_view(&Default::default()),
            texture,
        }
    }

    fn read_back(&self, targets: &Targets) -> Result<Image, RenderError> {
        // The frame to be read made the buffer when it copied itself out.
        // There is none only when, since then, a frame of another size was
        // drawn just to be shown and replaced the targets.
        let readback = targets.readback.as_ref().ok_or_else(|| {
            RenderError::Readback("no frame at this size was drawn to be read back".to_owned())
        })?;
        let slice = readback.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            // The receiver waits below, so the send cannot fail.
            let _ = tx.send(r);
        });
        self.poll_wait(RenderError::Readback)?;
        let mapped = rx
            .recv()
            .map_err(|e| RenderError::Readback(e.to_string()))?
            .map_err(|e| RenderError::Readback(e.to_string()));
        if mapped.is_err() && self.device_lost() {
            return Err(RenderError::DeviceLost);
        }
        mapped?;
        let mut pixels = Vec::with_capacity((4 * targets.width * targets.height) as usize);
        {
            let data = slice
                .get_mapped_range()
                .map_err(|e| RenderError::Readback(e.to_string()))?;
            for row in data.chunks(targets.padded_row as usize) {
                pixels.extend_from_slice(&row[..4 * targets.width as usize]);
            }
        }
        readback.unmap();
        Ok(Image {
            width: targets.width,
            height: targets.height,
            pixels,
        })
    }
}

/// The most values any of the renderer's shaders passes from its vertex
/// stage to its fragment stage: the robot shader's seven locations
/// (`VertexOut` in `shader.wgsl`).
const INTER_STAGE_VARIABLES: u32 = 7;

/// The limits the renderer asks the adapter's device for: WebGPU's
/// defaults, except that the inter-stage shader variables are lowered to
/// what the adapter offers when it offers fewer, though never below the
/// [`INTER_STAGE_VARIABLES`] the shaders pass, so an adapter offering
/// fewer still gets no device, with a reason naming the limit. The default
/// asks for 16 and the iOS simulator's Metal device offers 15, so asking
/// for the default there gets no device at all. An adapter that meets the
/// defaults is asked for exactly them, as before.
fn required_limits(adapter: &wgpu::Limits) -> wgpu::Limits {
    let defaults = wgpu::Limits::default();
    wgpu::Limits {
        max_inter_stage_shader_variables: defaults
            .max_inter_stage_shader_variables
            .min(adapter.max_inter_stage_shader_variables)
            .max(INTER_STAGE_VARIABLES),
        ..defaults
    }
}

/// Records in `lost` when `device` is lost, with the reason and message
/// wgpu gives, and keeps the errors wgpu reports for a lost device from
/// panicking.
fn watch(device: &wgpu::Device, lost: &Arc<Lost>) {
    let record = Arc::clone(lost);
    device.set_device_lost_callback(move |reason, message| {
        record.record(if message.is_empty() {
            format!("wgpu lost the device ({reason:?})")
        } else {
            format!("wgpu lost the device ({reason:?}): {message}")
        });
    });
    let flag = Arc::clone(lost);
    device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
        // Every call on a lost device fails. The loss is recorded, and the
        // next call that reports errors returns it.
        if flag.is_set() {
            return;
        }
        // Any other error is a bug in the renderer, which wgpu's own
        // handler would turn into a panic too.
        panic!("wgpu error: {error}");
    }));
}

/// A model's vertices and indices as the robot pipeline reads them.
///
/// Each vertex carries its position, normal and projection coordinate in
/// f32, its joints and weights (a rigid part's bone with weight one), and
/// its material, flags, face slot ([`avatar_3d::model::Part::face_slot`])
/// and shaded layer. The flags say whether the triangle is tagged textured
/// front, whether its outward normal at rest has z > 0, whether its shaded
/// layer is bound to the back, and which drawing runs straight through its
/// part. The shaded layer is the one [`Model::shaded_layer`] picks for the
/// triangle, or none. A vertex shared
/// by triangles with different flags or shaded layers is split, so every
/// triangle's flags and layer hold over its whole surface.
///
/// A vertex of a part drawn with the pixel finish
/// ([`avatar_3d::mesh::Mesh::pixel_finish`]) also has the pixel flag, its
/// quad's rest direction and step edges in its flags, and last its
/// distance in voxels from each of its quad's four edges as u16
/// ([`avatar_3d::mesh::QuadCorner::edge_distances`]), which every other
/// vertex has as zeros.
///
/// A vertex of a knitted part ([`avatar_3d::mesh::Mesh::knit`]) also has
/// the knit flag, and last its angle, row and perimeter in f32, which
/// every other vertex has as zeros. A triangle whose corners' angles
/// spread over more than half a turn crosses its round's start, so its
/// corners with angles under half a turn carry them one turn further on,
/// and the angle runs on across the triangle; such a corner is a copy of
/// its own.
///
/// Last, every vertex has how it makes its part's border
/// ([`border::pushes`]) as four signed 16-bit shares: the way it moves
/// outward, of [`border::FARTHEST`], and half its part's thickness there, of
/// [`border::THICKEST`] border widths.
///
/// # Panics
///
/// When a part's pixel-finish data does not have one entry per vertex, a
/// corner lies beyond its quad or a quad is wider than u16 counts, or the
/// part's material has no per-direction colours; when a part's knit
/// coordinates do not have one entry per vertex or its material has no
/// yarn; or when a part is both knitted and drawn with the pixel finish.
pub fn vertex_data(robot: &Model) -> (Vec<u8>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut count: u32 = 0;
    for (index, part) in robot.parts.iter().enumerate() {
        let mesh = &part.mesh;
        let slot = part.face_slot;
        let pixel = mesh.pixel_finish.as_deref();
        if let Some(corners) = pixel {
            assert_eq!(
                corners.len(),
                mesh.positions.len(),
                "part {}: the pixel finish's data has one entry per vertex",
                part.name
            );
            assert!(
                robot.materials[part.material].directions.is_some(),
                "part {}: a part drawn with the pixel finish has a material with per-direction colours",
                part.name
            );
        }
        let knit = mesh.knit.as_deref();
        if let Some(coords) = knit {
            assert_eq!(
                coords.len(),
                mesh.positions.len(),
                "part {}: the knit coordinates have one entry per vertex",
                part.name
            );
            assert!(
                robot.materials[part.material].yarn.is_some(),
                "part {}: a knitted part has a material with a yarn",
                part.name
            );
            assert!(
                pixel.is_none(),
                "part {}: a part is knitted or drawn with the pixel finish, not both",
                part.name
            );
        }
        // The part's shaded layers, in texture order: a triangle shows the
        // first its surface admits.
        let layers: Vec<(u32, TextureSurface)> = robot
            .textures
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                let binding = &t.binding;
                binding.part == index && !binding.content.is_face() && !binding.surface.is_through()
            })
            .map(|(i, t)| (i as u32, t.binding.surface))
            .collect();
        let through = robot.through_layer(index).map_or(0, |i| {
            let entry = i as u32 + 1;
            assert!(entry < 1 << 16, "a model has fewer than 65,535 textures");
            entry << THROUGH_SHIFT
        });
        // Each original vertex's copies so far: the flags and shaded layer
        // of the triangles that share the copy, whether it carries its
        // angle a turn further on, and its new index.
        let mut split: Vec<Vec<(u32, u32, bool, u32)>> = vec![Vec::new(); mesh.positions.len()];
        let width = robot.border.unwrap_or(0.0);
        let pushes = if width > 0.0 {
            border::pushes(mesh, width)
        } else {
            vec![border::Push::default(); mesh.positions.len()]
        };
        for (t, tri) in mesh.triangles.iter().enumerate() {
            let facing = facing(mesh, t);
            let layer = layers
                .iter()
                .find(|(_, surface)| surface.admits(mesh.textured_front[t], facing));
            let mut flags = through;
            if mesh.textured_front[t] {
                flags |= FLAG_TEXTURED_FRONT;
            }
            if facing == Facing::Front {
                flags |= FLAG_FACING_FRONT;
            }
            if layer.is_some_and(|(_, surface)| surface.is_back()) {
                flags |= FLAG_BACK_LAYER;
            }
            let shaded = layer.map_or(NO_TEXTURE, |(i, _)| *i);
            let on = knit.map_or([false; 3], |coords| across_the_start(coords, *tri));
            for (&v, on) in tri.iter().zip(on) {
                let (flags, edges) = match pixel {
                    Some(corners) => pixel_vertex(&corners[v as usize], flags, &part.name),
                    None => (flags, [0; 4]),
                };
                let flags = if knit.is_some() {
                    flags | FLAG_KNIT
                } else {
                    flags
                };
                let copies = &mut split[v as usize];
                if let Some(&(_, _, _, at)) = copies
                    .iter()
                    .find(|(f, s, o, _)| *f == flags && *s == shaded && *o == on)
                {
                    indices.push(at);
                    continue;
                }
                copies.push((flags, shaded, on, count));
                indices.push(count);
                count += 1;
                let v = v as usize;
                let (joints, weights) = match &part.skin {
                    avatar_3d::model::Skin::Rigid { bone } => {
                        ([*bone as u32, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
                    }
                    avatar_3d::model::Skin::Skinned { joints, weights } => (joints[v], weights[v]),
                    _ => ([0; 4], [1.0, 0.0, 0.0, 0.0]),
                };
                let floats = mesh.positions[v]
                    .iter()
                    .chain(&mesh.normals[v])
                    .chain(&mesh.projection[v])
                    .copied();
                for f in floats {
                    vertices.extend_from_slice(&(f as f32).to_le_bytes());
                }
                for j in joints {
                    vertices.extend_from_slice(&j.to_le_bytes());
                }
                for w in weights {
                    vertices.extend_from_slice(&(w as f32).to_le_bytes());
                }
                for i in [part.material as u32, flags, slot, shaded] {
                    vertices.extend_from_slice(&i.to_le_bytes());
                }
                for d in edges {
                    vertices.extend_from_slice(&d.to_le_bytes());
                }
                let place = knit.map_or([0.0; 3], |coords| {
                    let k = coords[v];
                    [k.angle + if on { 1.0 } else { 0.0 }, k.row, k.perimeter]
                });
                for f in place {
                    vertices.extend_from_slice(&(f as f32).to_le_bytes());
                }
                for f in border::packed(pushes[v], width) {
                    vertices.extend_from_slice(&f.to_le_bytes());
                }
            }
        }
    }
    debug_assert_eq!(vertices.len() as u64, u64::from(count) * VERTEX_BYTES);
    (vertices, indices)
}

/// Which corners of a knitted triangle carry their angle one turn further
/// on: when the corners' angles spread over more than half a turn, the
/// triangle crosses its round's start, and its corners under half a turn
/// lie past it.
fn across_the_start(coords: &[KnitCoord], tri: [u32; 3]) -> [bool; 3] {
    let angles = tri.map(|v| coords[v as usize].angle);
    let low = angles.iter().copied().fold(f64::INFINITY, f64::min);
    let high = angles.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if high - low > 0.5 {
        angles.map(|a| a < 0.5)
    } else {
        [false; 3]
    }
}

/// A pixel-finish vertex's flags, its triangle's `flags` with the pixel
/// flag, its rest direction and its quad's step edges added, and its
/// distances from its quad's edges.
fn pixel_vertex(corner: &QuadCorner, flags: u32, part: &str) -> (u32, [u16; 4]) {
    let edges = corner
        .edge_distances()
        .unwrap_or_else(|| panic!("part {part}: a corner lies beyond its quad: {corner:?}"))
        .map(|d| {
            u16::try_from(d)
                .unwrap_or_else(|_| panic!("part {part}: a quad wider than u16 counts: {corner:?}"))
        });
    let flags = flags
        | FLAG_PIXEL
        | (corner.direction.index() as u32) << DIRECTION_SHIFT
        | corner.step_bits() << STEPS_SHIFT;
    (flags, edges)
}

/// Each material's colours under the pixel finish as the shader's
/// `PixelColours` reads them ([`frame::pixel_lanes`]) in f32, in material
/// order. A model none of whose materials has them gets a single entry of
/// zeros, which no vertex reads, as the binding needs one.
fn pixel_colour_data(robot: &Model) -> Vec<u8> {
    let entries = if robot.materials.iter().any(|m| m.directions.is_some()) {
        robot.materials.len()
    } else {
        1
    };
    let mut out = Vec::with_capacity(entries * 4 * frame::PIXEL_LANES);
    for i in 0..entries {
        let lanes = robot
            .materials
            .get(i)
            .map_or([0.0; frame::PIXEL_LANES], frame::pixel_lanes);
        for v in lanes {
            out.extend_from_slice(&(v as f32).to_le_bytes());
        }
    }
    out
}

fn push_matrix(out: &mut Vec<u8>, m: &[f64; 16]) {
    for v in m {
        out.extend_from_slice(&(*v as f32).to_le_bytes());
    }
}

/// Each part's last index and the bone that decides whether it is mirrored,
/// as [`GpuRobot::bordered`] keeps them, for a model with a border.
fn bordered(robot: &Model) -> Vec<(u32, usize)> {
    if robot.border.is_none() || robot.materials.iter().all(|m| m.ink.is_none()) {
        return Vec::new();
    }
    let mut end = 0;
    robot
        .parts
        .iter()
        .map(|part| {
            end += 3 * part.mesh.triangles.len() as u32;
            let bone = match &part.skin {
                Skin::Rigid { bone } => *bone,
                Skin::Skinned { joints, weights } => {
                    let mut pull = vec![0.0; robot.bones.len().max(1)];
                    for (joints, weights) in joints.iter().zip(weights) {
                        for (j, w) in joints.iter().zip(weights) {
                            pull[*j as usize] += w;
                        }
                    }
                    let strongest = pull.iter().copied().fold(0.0, f64::max);
                    pull.iter().position(|p| *p == strongest).unwrap_or(0)
                }
                _ => 0,
            };
            (end, bone)
        })
        .collect()
}

/// One shadow instance as the shader's `ShadowIn` reads it: the disc as the
/// scene's camera shows it ([`Shadow::disc`]), its colour and opacity, how
/// its edge runs (0 hard, 1 soft, 2 the spot), and how far past the rim it
/// is drawn, as a share of the radius: a pixel or two, over which a hard
/// rim is smoothed.
fn shadow_data(shadow: &Shadow, scene: &Scene<'_>) -> [f64; 15] {
    let disc = shadow.disc(&scene.view);
    let (edge, colour) = match shadow.edge {
        ShadowEdge::Hard => (0.0, shadow.colour),
        ShadowEdge::Soft => (1.0, shadow.colour),
        // Mixed in linear light, so its colour is handed over so.
        ShadowEdge::Spot => (2.0, shadow.colour.map(srgb_to_linear)),
    };
    let past = if shadow.edge == ShadowEdge::Hard {
        let pixel = 2.0 * scene.view.projector().tan_half_fov() / f64::from(scene.height.max(1));
        let away = |k: usize| disc.middle[k] - scene.view.eye[k];
        let far = (0..3).map(|k| away(k) * away(k)).sum::<f64>().sqrt();
        let size = |v: [f64; 3]| v.iter().map(|c| c * c).sum::<f64>().sqrt();
        let radius = size(disc.across).min(size(disc.down)).max(1e-9);
        (2.0 * pixel * far / radius).min(4.0)
    } else {
        0.0
    };
    let mut out = [0.0; 15];
    out[0..3].copy_from_slice(&disc.middle);
    out[3..6].copy_from_slice(&disc.across);
    out[6..9].copy_from_slice(&disc.down);
    out[9..12].copy_from_slice(&colour);
    out[12..].copy_from_slice(&[shadow.opacity, edge, past]);
    out
}

/// Appends one item's per-frame data to a frame's `upload` (placement,
/// face textures and knit detail size with the border's reach, skin
/// matrices, material colours), and to `copies` where each share goes: its
/// offset in the upload, the robot's buffer and its length. Returns which
/// bones mirror their parts, or nothing when none does, as in every pose of
/// a creature this crate's builders make.
///
/// # Panics
///
/// When the item's robot and uploaded robot disagree on their bones,
/// materials or textures, or the pose on the bones.
fn item_data<'a>(
    item: &Item<'a>,
    scene: &Scene<'_>,
    upload: &mut Vec<u8>,
    copies: &mut Vec<(u64, &'a wgpu::Buffer, u64)>,
) -> Vec<bool> {
    let robot = item.robot;
    let pose = item.pose;
    assert_eq!(
        item.gpu.bones,
        robot.bones.len(),
        "the uploaded robot's bones"
    );
    assert_eq!(pose.bones.len(), robot.bones.len(), "the pose's bones");
    assert_eq!(
        item.gpu.material_count,
        robot.materials.len(),
        "the uploaded robot's materials"
    );
    assert_eq!(
        item.gpu.residency.bindings(),
        texture_slots(robot),
        "the uploaded robot's texture slots"
    );
    // Records the bytes appended since `start` as a copy into `buffer`,
    // unless there are none.
    let mut copy_into = |upload: &Vec<u8>, start: usize, buffer: &'a wgpu::Buffer| {
        let size = (upload.len() - start) as u64;
        if size > 0 {
            copies.push((start as u64, buffer, size));
        }
    };

    let start = upload.len();
    let mut model = [0.0; 16];
    for k in [0, 5, 10, 15] {
        model[k] = 1.0;
    }
    model[12..15].copy_from_slice(&item.offset);
    push_matrix(upload, &model);
    let mut faces = frame::faces(robot, pose);
    // A talking face shows over the face set's own only once it is
    // resident; the stage keeps resident only the drawn mood's.
    if let Some(talking) = frame::talking_face(robot, pose) {
        if item.gpu.residency.layer(talking).is_some() {
            faces.head = Some(talking);
        }
    }
    let slot = |t: Option<usize>| t.map_or(-1, |i| i as i32);
    for v in [
        -1,
        slot(faces.head),
        slot(faces.stalks[0]),
        slot(faces.stalks[1]),
    ] {
        upload.extend_from_slice(&v.to_le_bytes());
    }
    let [lo, hi] = item.gpu.rest_bounds;
    let middle = [0, 1, 2].map(|k| 0.5 * (lo[k] + hi[k]) + item.offset[k]);
    let thickest = border::THICKEST * robot.border.unwrap_or(0.0);
    let border = robot.border.map_or(0.0, |border| {
        frame::border_reach(border, middle, &scene.view, scene.height)
    });
    for v in [
        item.knit_detail_px as f32,
        border as f32,
        thickest as f32,
        0.0,
    ] {
        upload.extend_from_slice(&v.to_le_bytes());
    }
    copy_into(upload, start, &item.gpu.uniform);

    let start = upload.len();
    let skins = frame::skin_matrices(robot, pose);
    for skin in &skins {
        push_matrix(upload, skin);
        push_matrix(upload, &frame::normal_matrix(skin));
    }
    copy_into(upload, start, &item.gpu.joints);

    let start = upload.len();
    for i in 0..robot.materials.len() {
        for v in frame::material_lanes(robot, i, pose) {
            upload.extend_from_slice(&(v as f32).to_le_bytes());
        }
    }
    copy_into(upload, start, &item.gpu.materials);

    let mirrored: Vec<bool> = skins.iter().map(frame::mirrors).collect();
    if mirrored.contains(&true) {
        mirrored
    } else {
        Vec::new()
    }
}

fn bytes_u32(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flags and shaded layer of every corner of part 0's triangles,
    /// in triangle order, from a model's vertex data.
    fn corners_of_part_zero(model: &Model) -> Vec<[(u32, u32); 3]> {
        let (vertices, indices) = vertex_data(model);
        let info = |v: u32| {
            let at = v as usize * VERTEX_BYTES as usize + 64;
            let lane = |k: usize| {
                u32::from_le_bytes(vertices[at + 4 * k..at + 4 * k + 4].try_into().unwrap())
            };
            (lane(1), lane(3))
        };
        let triangles = model.parts[0].mesh.triangles.len();
        indices[..3 * triangles]
            .chunks(3)
            .map(|c| [info(c[0]), info(c[1]), info(c[2])])
            .collect()
    }

    /// A layer bound to the back lies only on the triangles facing away
    /// from the front, flagged to fade by the rest normal's −z, and a layer
    /// bound to the front of the same part only on those facing it. A
    /// robot's own layers never carry the back flag.
    #[test]
    fn a_back_layer_lies_only_on_back_facing_triangles() {
        use avatar_3d::model::{BuildOptions, Texture, TextureBinding, TextureContent, TEXTURE_PX};
        use avatar_small_robots::GENOME_LEN;

        let robot = avatar_3d::robot::build_with(&[7; GENOME_LEN], BuildOptions::untextured());
        let (vertices, _) = vertex_data(&robot);
        for v in vertices.chunks(VERTEX_BYTES as usize) {
            let flags = u32::from_le_bytes(v[68..72].try_into().unwrap());
            assert_eq!(
                flags & FLAG_BACK_LAYER,
                0,
                "a robot draws no layer on a back"
            );
        }

        let mut model = robot.clone();
        model.textures.retain(|t| t.binding.part != 0);
        let layer = |surface| {
            let binding =
                TextureBinding::new(0, TextureContent::Marks, surface, [-500.0, -500.0], 1000);
            Texture::new(binding, TEXTURE_PX, None)
        };
        model.textures.push(layer(TextureSurface::FacingFront));
        model.textures.push(layer(TextureSurface::FacingBack));
        let (front, back) = (model.textures.len() - 2, model.textures.len() - 1);
        let mesh = &model.parts[0].mesh;
        let mut seen = [0; 3];
        for (t, corners) in corners_of_part_zero(&model).into_iter().enumerate() {
            let want = match facing(mesh, t) {
                Facing::Front => {
                    seen[0] += 1;
                    (FLAG_FACING_FRONT, front as u32)
                }
                Facing::Back => {
                    seen[1] += 1;
                    (FLAG_BACK_LAYER, back as u32)
                }
                Facing::Edge => {
                    seen[2] += 1;
                    (0, NO_TEXTURE)
                }
            };
            for (flags, shaded) in corners {
                let flags = flags & (FLAG_FACING_FRONT | FLAG_BACK_LAYER);
                assert_eq!((flags, shaded), want, "triangle {t}");
            }
        }
        assert!(seen[0] > 0 && seen[1] > 0, "{seen:?}");

        // Bound to the back alone, the layer leaves the front bare.
        model.textures.remove(front);
        let back = model.textures.len() as u32 - 1;
        for (t, corners) in corners_of_part_zero(&model).into_iter().enumerate() {
            let behind = facing(mesh, t) == Facing::Back;
            for (flags, shaded) in corners {
                assert_eq!(flags & FLAG_BACK_LAYER != 0, behind, "triangle {t}");
                assert_eq!(shaded, if behind { back } else { NO_TEXTURE });
            }
        }
    }

    /// A robot with its first part replaced by one quad facing up, three
    /// voxels by one, drawn with the pixel finish when `colours` is on.
    fn with_a_pixel_quad(colours: bool) -> Model {
        use avatar_3d::mesh::{Direction, Mesh, QuadCorner};
        use avatar_3d::model::{BuildOptions, DirectionColours};
        use avatar_small_robots::GENOME_LEN;

        let mut model = avatar_3d::robot::build_with(&[7; GENOME_LEN], BuildOptions::untextured());
        model.textures.clear();
        let at = [[0, 0], [3, 0], [3, 1], [0, 1]];
        let positions: Vec<[f64; 3]> = at
            .iter()
            .map(|[u, v]| [f64::from(*u), 1.0, f64::from(*v)])
            .collect();
        model.parts[0].mesh = Mesh {
            projection: positions.iter().map(|p| [p[0], p[1]]).collect(),
            positions,
            normals: vec![[0.0, 1.0, 0.0]; 4],
            // x × z points down, so the winding is reversed to face up.
            triangles: vec![[0, 2, 1], [0, 3, 2]],
            textured_front: vec![false; 2],
            pixel_finish: Some(
                at.map(|at| QuadCorner {
                    direction: Direction::Top,
                    at,
                    extent: [3, 1],
                    steps: [true, false, false, true],
                })
                .to_vec(),
            ),
            knit: None,
        };
        let material = &mut model.materials[model.parts[0].material];
        material.directions = colours.then(|| {
            let c = avatar_small_robots::Rgb {
                r: 9,
                g: 99,
                b: 199,
            };
            DirectionColours::stepped(c, c, avatar_small_robots::Rgb { r: 9, g: 9, b: 9 })
        });
        model.parts[0].skin = avatar_3d::model::Skin::Rigid { bone: 0 };
        model
    }

    /// A pixel-finish vertex carries the pixel flag, its rest direction
    /// and its quad's steps in its flags, and its distances from the quad's
    /// four edges after them; every other vertex carries none of it.
    #[test]
    fn a_pixel_finish_vertex_carries_its_direction_steps_and_edge_distances() {
        let model = with_a_pixel_quad(true);
        let (vertices, indices) = vertex_data(&model);
        let lane = |v: &[u8], at: usize| u32::from_le_bytes(v[at..at + 4].try_into().unwrap());
        let edges = |v: &[u8]| {
            [0, 1, 2, 3].map(|k| u16::from_le_bytes(v[80 + 2 * k..82 + 2 * k].try_into().unwrap()))
        };
        let vertex =
            |i: u32| &vertices[i as usize * VERTEX_BYTES as usize..][..VERTEX_BYTES as usize];
        // The quad's two triangles come first.
        for &i in &indices[..6] {
            let v = vertex(i);
            let flags = lane(v, 68);
            let x = f32::from_le_bytes(v[0..4].try_into().unwrap());
            let z = f32::from_le_bytes(v[8..12].try_into().unwrap());
            assert_eq!(flags & FLAG_PIXEL, FLAG_PIXEL);
            assert_eq!(flags >> DIRECTION_SHIFT & 7, 1, "the top's index");
            assert_eq!(flags >> STEPS_SHIFT & 15, 0b1001);
            let (u, v_) = (x as u16, z as u16);
            assert_eq!(edges(v), [u, 3 - u, v_, 1 - v_], "vertex at ({x}, {z})");
        }
        for &i in &indices[6..] {
            let v = vertex(i);
            assert_eq!(
                lane(v, 68) & !(FLAG_TEXTURED_FRONT | FLAG_FACING_FRONT | FLAG_BACK_LAYER),
                0
            );
            assert_eq!(edges(v), [0; 4]);
        }
    }

    /// A part drawn with the pixel finish needs its material's
    /// per-direction colours.
    #[test]
    #[should_panic(expected = "per-direction colours")]
    fn a_pixel_finish_part_without_direction_colours_is_refused() {
        vertex_data(&with_a_pixel_quad(false));
    }

    /// A robot with its first part replaced by a knitted strip in the
    /// plane z = 0: a quad whose angles run from 0.95 on its left to 0.05
    /// on its right, across its round's start, and beside it a triangle
    /// whose angles stay on one side of it. Its material has a yarn when
    /// `yarn` is on.
    fn with_a_knitted_strip(yarn: bool) -> Model {
        use avatar_3d::mesh::Mesh;
        use avatar_3d::model::{BuildOptions, Columns, Yarn, YarnTones};
        use avatar_small_robots::GENOME_LEN;

        let mut model = avatar_3d::robot::build_with(&[7; GENOME_LEN], BuildOptions::untextured());
        model.textures.clear();
        let positions = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [2.0, 0.0, 0.0],
        ];
        let knit = [
            (0.95, 0.0),
            (0.05, 0.0),
            (0.05, 1.0),
            (0.95, 1.0),
            (0.15, 0.0),
        ]
        .map(|(angle, row)| KnitCoord {
            angle,
            row,
            perimeter: 20.0,
        });
        model.parts[0].mesh = Mesh {
            projection: positions.iter().map(|p| [p[0], p[1]]).collect(),
            positions,
            normals: vec![[0.0, 0.0, 1.0]; 5],
            triangles: vec![[0, 1, 2], [0, 2, 3], [1, 4, 2]],
            textured_front: vec![false; 3],
            pixel_finish: None,
            knit: Some(knit.to_vec()),
        };
        model.parts[0].skin = avatar_3d::model::Skin::Rigid { bone: 0 };
        if yarn {
            let material = &mut model.materials[model.parts[0].material];
            let base = material.base;
            let tones = YarnTones {
                base,
                mid: base,
                lit: base,
                gap: base,
                deep: base,
            };
            let columns = Columns::Rounds {
                front: 4,
                drift: 0.0,
            };
            *material = material.clone().with_yarn(Yarn::plain(tones, columns));
        }
        model
    }

    /// A knitted vertex carries the knit flag and its angle, row and
    /// perimeter last; on the triangles that cross the round's start the
    /// corners under half a turn carry their angle a turn further on, as
    /// copies of their own; every other vertex carries no knit flag and
    /// zeros.
    #[test]
    fn a_knitted_vertex_carries_its_place_in_the_knitting() {
        let model = with_a_knitted_strip(true);
        let (vertices, indices) = vertex_data(&model);
        let vertex =
            |i: u32| &vertices[i as usize * VERTEX_BYTES as usize..][..VERTEX_BYTES as usize];
        let flags = |v: &[u8]| u32::from_le_bytes(v[68..72].try_into().unwrap());
        let knit = |v: &[u8]| {
            [0, 1, 2].map(|k| f32::from_le_bytes(v[88 + 4 * k..92 + 4 * k].try_into().unwrap()))
        };
        let x = |v: &[u8]| f32::from_le_bytes(v[0..4].try_into().unwrap());
        let mut angles = Vec::new();
        for &i in &indices[..9] {
            let v = vertex(i);
            assert_eq!(flags(v) & FLAG_KNIT, FLAG_KNIT);
            assert_eq!(flags(v) & FLAG_PIXEL, 0);
            let [angle, _, perimeter] = knit(v);
            assert_eq!(perimeter, 20.0);
            angles.push((x(v), angle));
        }
        // The quad's two triangles cross the start: their right corners
        // run on to 1.05.
        for &(x, angle) in &angles[..6] {
            let want = if x == 0.0 { 0.95 } else { 1.05 };
            assert_eq!(angle, want, "a quad corner at x = {x}");
        }
        // The triangle beside them does not.
        for &(x, angle) in &angles[6..] {
            let want = if x == 2.0 { 0.15 } else { 0.05 };
            assert_eq!(angle, want, "a corner of the triangle beside at x = {x}");
        }
        // The quad's right corners and the triangle's left ones are the
        // same mesh vertices but different copies.
        assert_ne!(indices[1], indices[6]);
        assert_ne!(indices[2], indices[8]);
        let rows: Vec<f32> = indices[..9].iter().map(|&i| knit(vertex(i))[1]).collect();
        assert_eq!(rows, [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0]);
        for &i in &indices[9..] {
            let v = vertex(i);
            assert_eq!(flags(v) & FLAG_KNIT, 0);
            assert_eq!(knit(v), [0.0; 3]);
        }
    }

    /// A knitted part needs its material's yarn.
    #[test]
    #[should_panic(expected = "a knitted part has a material with a yarn")]
    fn a_knitted_part_without_a_yarn_is_refused() {
        vertex_data(&with_a_knitted_strip(false));
    }

    /// The limits Apple's iOS simulator GPU offers, as wgpu 30's Metal
    /// backend reports them: every WebGPU default or better, but 15
    /// inter-stage shader variables where the default is 16.
    fn ios_simulator() -> wgpu::Limits {
        wgpu::Limits {
            max_inter_stage_shader_variables: 15,
            ..wgpu::Limits::default()
        }
    }

    /// An adapter that reports `saves` for whether transient attachments
    /// save memory.
    fn adapter_reporting(saves: Option<bool>) -> wgpu::AdapterInfo {
        let mut info =
            wgpu::AdapterInfo::new(wgpu::DeviceType::IntegratedGpu, wgpu::Backend::Metal);
        info.transient_saves_memory = saves;
        info
    }

    /// The multisampled colour and depth targets are transient, and count
    /// as no memory, only on an adapter that says transient attachments
    /// save memory. On one that says they save nothing, or cannot say, they
    /// are made and counted as ordinary textures. Needs no GPU.
    #[test]
    fn the_multisampled_targets_are_transient_only_where_that_saves_memory() {
        use wgpu::TextureUsages as U;
        let (width, height) = (1000, 1000);
        // 4 samples of 4-byte colour and of 4-byte depth a pixel.
        let multisampled = 2 * 4 * 4 * 1_000_000;

        let transient = makes_transient_targets(&adapter_reporting(Some(true)));
        assert!(transient);
        assert_eq!(
            multisampled_usage(transient),
            U::RENDER_ATTACHMENT | U::TRANSIENT_ATTACHMENT
        );
        // The resolved colour, 4 bytes a pixel; a frame read back adds the
        // read-back buffer, its 4000-byte rows padded to 4096 for the copy.
        assert_eq!(targets_in_memory(width, height, transient), 4 * 1_000_000);
        assert_eq!(readback_bytes(width, height), 4096 * 1000);
        assert_eq!(
            targets_in_memory(width, height, transient) + readback_bytes(width, height),
            target_bytes(width, height) - multisampled
        );

        for saves in [Some(false), None] {
            let transient = makes_transient_targets(&adapter_reporting(saves));
            assert!(!transient, "an adapter reporting {saves:?}");
            assert_eq!(multisampled_usage(transient), U::RENDER_ATTACHMENT);
            assert_eq!(
                targets_in_memory(width, height, transient) + readback_bytes(width, height),
                target_bytes(width, height)
            );
        }
    }

    /// With no backend to look in there is no adapter, and the error names
    /// the adapter and gives wgpu's reason. Needs no GPU.
    #[test]
    fn a_missing_adapter_is_reported_with_wgpus_reason() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::empty(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        match Renderer::on_instance(&instance, None) {
            Err(error @ RenderError::NoAdapter(_)) => {
                let text = error.to_string();
                let reason = text.strip_prefix("no GPU adapter: ");
                assert!(reason.is_some_and(|r| !r.is_empty()), "{text}");
            }
            other => panic!("expected no adapter, got {other:?}"),
        }
    }

    /// wgpu's own report of a lost device reaches the renderer with wgpu's
    /// reason. Here the device is destroyed behind the renderer's back,
    /// which wgpu reports once it next polls the device.
    #[test]
    #[ignore = "needs a GPU adapter"]
    fn a_device_wgpu_reports_lost_is_lost_with_wgpus_reason() {
        let renderer = Renderer::new().expect("a GPU adapter and device");
        assert_eq!(renderer.device_lost_reason(), None);
        renderer.device.destroy();
        assert_eq!(renderer.wait_idle(), Err(RenderError::DeviceLost));
        assert_eq!(
            renderer.device_lost_reason().as_deref(),
            Some("wgpu lost the device (Destroyed)")
        );
    }

    /// A device lost while the renderer starts fails the start, saying why.
    /// wgpu reports no error for the call that lost it, as it does when
    /// Metal refuses the renderer's timestamp queries, so the start looks
    /// at the loss itself. Here the device is lost on purpose.
    #[test]
    #[ignore = "needs a GPU adapter"]
    fn a_device_lost_while_starting_fails_the_start_with_the_reason() {
        let renderer = Renderer::new().expect("a GPU adapter and device");
        renderer.lose_device();
        match Renderer::started(renderer, None) {
            Err(RenderError::NoDevice(m)) => assert_eq!(
                m,
                "the device was lost while the renderer started: \
                 destroyed on purpose by Renderer::lose_device"
            ),
            other => panic!("expected no device, got {other:?}"),
        }
    }

    /// A device destroyed by [`Renderer::lose_device`] says so, and keeps
    /// saying so once wgpu has reported the loss too.
    #[test]
    #[ignore = "needs a GPU adapter"]
    fn a_device_lost_on_purpose_says_so() {
        let renderer = Renderer::new().expect("a GPU adapter and device");
        renderer.lose_device();
        assert_eq!(renderer.wait_idle(), Err(RenderError::DeviceLost));
        assert_eq!(
            renderer.device_lost_reason().as_deref(),
            Some("destroyed on purpose by Renderer::lose_device")
        );
    }

    /// The renderer's device request fits the iOS simulator, which refused
    /// a device for the WebGPU default limits.
    #[test]
    fn the_requested_limits_fit_the_ios_simulator() {
        let offered = ios_simulator();
        let mut over = Vec::new();
        required_limits(&offered).check_limits_with_fail_fn(&offered, false, |name, _, _| {
            over.push(name);
        });
        assert!(over.is_empty(), "asks for more than offered: {over:?}");
        assert!(
            required_limits(&offered).max_inter_stage_shader_variables >= INTER_STAGE_VARIABLES
        );
        // An adapter offering fewer than the shaders pass is still asked
        // for what they pass, so it is refused a device for that limit.
        let fewer = wgpu::Limits {
            max_inter_stage_shader_variables: INTER_STAGE_VARIABLES - 1,
            ..wgpu::Limits::default()
        };
        assert_eq!(
            required_limits(&fewer).max_inter_stage_shader_variables,
            INTER_STAGE_VARIABLES
        );
    }

    /// An adapter that meets the defaults, as on macOS and phones, is asked
    /// for exactly WebGPU's defaults, however much more it offers.
    #[test]
    fn an_adapter_meeting_the_defaults_is_asked_for_the_defaults() {
        let better = wgpu::Limits {
            max_inter_stage_shader_variables: 31,
            max_texture_dimension_2d: 16384,
            ..wgpu::Limits::default()
        };
        assert_eq!(required_limits(&better), wgpu::Limits::default());
        assert_eq!(
            required_limits(&wgpu::Limits::default()),
            wgpu::Limits::default()
        );
    }

    /// The shaders pass no more values between stages than
    /// [`INTER_STAGE_VARIABLES`]: of the vertex outputs of the robot and
    /// blit shaders, the robot's, the largest, has exactly that many
    /// locations.
    #[test]
    fn the_shaders_pass_at_most_the_counted_inter_stage_variables() {
        let most = [SHADER, crate::BLIT_SHADER]
            .into_iter()
            .flat_map(|source| {
                let module = naga::front::wgsl::parse_str(source).expect("the shader parses");
                // A vertex output is the struct holding the clip position.
                module
                    .types
                    .iter()
                    .filter_map(|(_, ty)| match &ty.inner {
                        naga::TypeInner::Struct { members, .. }
                            if members.iter().any(|m| {
                                matches!(
                                    m.binding,
                                    Some(naga::Binding::BuiltIn(naga::BuiltIn::Position { .. }))
                                )
                            }) =>
                        {
                            Some(
                                members
                                    .iter()
                                    .filter(|m| {
                                        matches!(m.binding, Some(naga::Binding::Location { .. }))
                                    })
                                    .count(),
                            )
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })
            .max();
        assert_eq!(most, Some(INTER_STAGE_VARIABLES as usize));
    }
}
