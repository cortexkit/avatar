//! The seam between the scene and the GPU: what the stage asks a renderer
//! to do, and what a frame hands it.
//!
//! The scene core decides everything a frame shows on the CPU and calls a
//! [`Renderer`] only from the thread running a render call, one call at a
//! time, so a renderer needs no locks of its own for the stage's sake.
//! [`crate::fake::FakeRenderer`] implements it without a GPU for tests.

use std::ffi::c_void;
use std::fmt;
use std::time::Duration;

use avatar_3d::model::{GroundShadow, Model};
use avatar_3d::motion::Pose;
use avatar_3d_wgpu::view::View;
use avatar_small_robots::Mood;

/// Where a stage's frames go. A stage has one, chosen when it is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// A window's or layer's surface: [`crate::Stage::render_to_surface`].
    Surface,
    /// Images read back to the CPU: [`crate::Stage::render_to_image`].
    Image,
    /// A texture the host owns, handed in with each render call and drawn
    /// into on the host's device, with nothing read back:
    /// `Stage::render_to_texture`, with the `gpu` feature.
    Texture,
}

/// Why a renderer could not do what it was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The surface is lost or out of date, and the renderer has
    /// reconfigured it, or it gave no texture this time (a timeout, or a
    /// hidden window). The next frame may draw.
    SurfaceLost,
    /// The drawable a Core Animation layer gave is not one the renderer
    /// can draw on: its device or pixel format is not the one
    /// [`Renderer::layer_settings`] gives, because the host has not set
    /// them on the layer yet, or the renderer has made a new device since.
    /// Nothing was drawn.
    LayerSettings,
    /// The GPU device is lost. The stage calls [`Renderer::recover`] on its
    /// next render call that gets that far.
    DeviceLost,
    /// Anything else.
    Render(RenderError),
}

/// A renderer error other than a lost surface or device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderError {
    /// What went wrong, for logs.
    pub message: String,
}

impl RenderError {
    /// An error with this message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RenderError {}

/// The properties a host sets on the `CAMetalLayer` a stage draws on, on
/// the main thread, before the stage's first render call and again
/// whenever a render call returns [`crate::RenderStatus::LayerSettings`];
/// [`crate::Stage::layer_settings`] gives them. Each field is named after
/// the layer property it is for. The host leaves every other property at
/// its default, except the drawable size (its bounds times its contents
/// scale) and the contents scale, which it sets on each layout.
///
/// The stage itself never sets a property of the layer, on any thread:
/// setting one off the main thread opens an implicit Core Animation
/// transaction on that thread, and when the thread's run loop commits it,
/// Core Animation lays out and displays the window's layer tree there, so
/// a view's drawing runs off the main thread. The stage only takes the
/// layer's drawables and presents them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerSettings {
    /// `device`: the `id<MTLDevice>` the stage draws with. The stage holds
    /// it; the host hands it to the layer, which retains it, and never
    /// releases it itself. It stays valid while the stage lives and keeps
    /// that device; after a lost device the stage may draw with another
    /// (see [`crate::RenderStatus::LayerSettings`]).
    pub device: *mut c_void,
    /// `pixelFormat`: the raw value of an `MTLPixelFormat`,
    /// `MTLPixelFormatBGRA8Unorm_sRGB`, so the stage's linear-light shading
    /// is encoded to sRGB on write.
    pub pixel_format: u64,
    /// `opaque`: true over an opaque background; false over a transparent
    /// one, whose premultiplied pixels Core Animation composites over what
    /// lies behind the layer.
    pub opaque: bool,
    /// `framebufferOnly`: true, as the stage only renders into the
    /// drawables.
    pub framebuffer_only: bool,
    /// `maximumDrawableCount`: 3.
    pub maximum_drawable_count: u64,
    /// `allowsNextDrawableTimeout`: false, so a render call waits for a
    /// drawable to come back rather than giving up after a second.
    pub allows_next_drawable_timeout: bool,
    /// `colorspace`: a `CGColorSpaceRef`, or null for nil, the layer's
    /// default, under which Core Animation reads the drawables' bytes as
    /// sRGB. The stage holds any colour space it gives.
    pub colorspace: *mut c_void,
}

// SAFETY: the pointers are addresses of objects the stage holds, handed to
// the host to set on its layer; nothing reads or writes through them by way
// of this value, so it may move between and be shared by threads.
unsafe impl Send for LayerSettings {}
// SAFETY: as above.
unsafe impl Sync for LayerSettings {}

/// A frame read back from the GPU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width × height × 4` bytes of sRGB RGBA8, rows top first, tightly
    /// packed.
    pub pixels: Vec<u8>,
}

/// A change to which of a robot's texture layers the GPU holds, made at the
/// start of a frame through [`Renderer::set_layers`].
///
/// Every texture binding of [`Model::textures`] keeps its place whatever is
/// resident: a resident binding is drawn from its layer, and a binding not
/// resident is never drawn, because the stage draws only the face sets it
/// keeps resident. The robot's talking-face slots follow its textures
/// ([`avatar_3d::model::texture_slots`]): the stage makes them resident with
/// the talking faces of one mood, and they are indices past the textures in
/// `resident` and `fresh`.
#[derive(Debug)]
#[non_exhaustive]
pub struct LayerChange {
    /// The edge in pixels every layer has after the change. All of a
    /// robot's layers share one edge.
    pub edge: u32,
    /// The knit detail size in pixels a Knitted toy's faces in the layers
    /// are drawn at after the change; 0 for every other type. A renderer
    /// needs nothing of it: it names what the layers' drawings are, as
    /// `edge` names their size, and a change to it alone redraws every
    /// layer.
    pub knit_detail_px: u32,
    /// The bindings resident after the change, in binding order: every
    /// mark and chest binding, and the bindings of the face sets the stage
    /// keeps.
    pub resident: Vec<usize>,
    /// The pixels of each binding that needs them, in binding order: every
    /// binding resident after the change and not before, or, when the edge
    /// changes or a Knitted toy's faces are drawn again at another knit
    /// detail size, every resident binding. Each is `edge` × `edge` RGBA8,
    /// as [`avatar_3d::model::Texture::pixels`] holds them. A binding
    /// resident before and after that has no pixels here keeps the layer it
    /// has on the GPU. The renderer takes the pixels and keeps no copy once
    /// uploaded.
    pub fresh: Vec<(usize, Vec<u8>)>,
}

/// One robot a frame draws.
#[derive(Debug)]
#[non_exhaustive]
pub struct DrawItem<'a, G> {
    /// The creature's key.
    pub key: &'a str,
    /// The build of the key this robot is.
    pub generation: u64,
    /// The robot as built.
    pub robot: &'a Model,
    /// The same robot as [`Renderer::upload`] returned it.
    pub gpu: &'a G,
    /// Its pose this frame, as drawn: `face` is the robot's drawn mood,
    /// whose face set the head and both stalk eyes show (the blinking
    /// textures when `blink` is at least 0.5), and `status`, `leds`, `lit`
    /// and `rays` are that mood's own, so the lights always agree with the
    /// face. The drawn mood follows the actor's face only under a blink,
    /// so it may lag [`DrawItem::posed_face`]. Its face set is always
    /// resident. Its `speech` is the actor's while the drawn mood's
    /// talking faces are resident, and 0 otherwise, so a renderer shows
    /// the talking face at the opening nearest it
    /// (`avatar_3d_wgpu::frame::talking_face`) only when it has it.
    pub pose: &'a Pose,
    /// The face set the actor's pose asks for this frame, which the drawn
    /// mood moves to on a blink once that set is resident.
    pub posed_face: Mood,
    /// Where its model origin stands, in model units: its place in the
    /// installed plaza layout, or the origin when shown alone.
    pub offset: [f64; 3],
    /// For a Knitted toy, the knit detail size its knitting is drawn at
    /// this frame (`avatar_3d_wgpu::gpu::Item::knit_detail_px`): the size
    /// its 2D drawing's whole frame would be shown at for the toy to look
    /// as large as it is drawn, kept within the detail tier
    /// ([`crate::KNIT_TIERS`]) of the faces its layers hold, so its
    /// knitting and its faces always show one tier. 0 for every other
    /// type.
    pub knit_detail_px: f64,
}

/// What one frame draws.
#[derive(Debug)]
#[non_exhaustive]
pub struct Frame<'a, G> {
    /// The frame's width in device pixels; never 0.
    pub width_px: u32,
    /// The frame's height in device pixels; never 0.
    pub height_px: u32,
    /// Device pixels per view point.
    pub scale: f64,
    /// The host's `target_time` for this frame.
    pub target_time: f64,
    /// Stage time, which the poses were taken at.
    pub stage_time: f64,
    /// The camera, with the frame's aspect: the stage camera, orbited and
    /// zoomed, framing the robot shown alone, or the plaza layout's camera.
    /// `None` when there is none yet (a key not built, or no plaza layout
    /// installed); a frame then draws no robot.
    pub view: Option<View>,
    /// The robots, each once, in cast order.
    pub items: &'a [DrawItem<'a, G>],
}

/// What the stage needs from the GPU. Every call comes from the thread
/// running a render call, or from a command thread while no render call
/// runs (pause releases at once), never from two threads at a time.
///
/// A drawn frame calls [`Renderer::begin`], then [`Renderer::upload`] for
/// robots whose builds landed, [`Renderer::set_layers`] for robots whose
/// resident textures change and [`Renderer::retire`] for robots no longer
/// shown, then [`Renderer::submit`], then [`Renderer::present`] or
/// [`Renderer::read_back`] as the target is.
pub trait Renderer: Send + 'static {
    /// A robot's resources on the GPU.
    type Model: Send + 'static;

    /// Where the renderer's frames go.
    fn target(&self) -> Target;

    /// Whether the device times frames with timestamp queries.
    fn timestamps(&self) -> bool;

    /// Starts a frame of this size: reconfigures the surface or the frame
    /// targets when the size changed, and acquires the surface's next
    /// drawable. Returns the wall-clock time spent waiting for that
    /// drawable alone, without the reconfiguring: on a surface stage the
    /// stage reports it as [`crate::FrameStats::acquire`] and leaves it out
    /// of [`crate::FrameStats::cpu`]. A renderer whose frames are read back
    /// waits for no drawable and returns zero. A failure here leaves the
    /// frame uncommitted.
    fn begin(&mut self, width_px: u32, height_px: u32, scale: f64) -> Result<Duration, Failure>;

    /// Uploads a newly built robot. The textures with pixels are its
    /// resident layers, all at one edge; the rest are not resident until
    /// [`Renderer::set_layers`] makes them so. A renderer may take the
    /// pixels, so none stay on the CPU after upload.
    fn upload(
        &mut self,
        key: &str,
        generation: u64,
        robot: &mut Model,
    ) -> Result<Self::Model, Failure>;

    /// Changes which of a robot's texture layers are resident, and their
    /// edge, without waiting for the GPU: the layers drawn by frames
    /// already submitted stay until those frames are done. Called at the
    /// start of a frame, before the frame is drawn.
    fn set_layers(&mut self, robot: &mut Self::Model, change: LayerChange) -> Result<(), Failure>;

    /// Has the frames from the next one on draw this ground shadow under a
    /// robot ([`Model::ground_shadow`]), which a frame shown over the
    /// creature's own picture has where the picture has it. Called before
    /// every frame that draws the robot; a renderer that draws no shadows
    /// need not take it.
    fn set_ground_shadow(&mut self, _robot: &mut Self::Model, _shadow: Option<GroundShadow>) {}

    /// Gives back a robot no later frame draws. Its resources are freed
    /// once the GPU has finished the frames already submitted with it.
    fn retire(&mut self, robot: Self::Model);

    /// Draws a frame and submits it to the GPU.
    fn submit(&mut self, frame: &Frame<'_, Self::Model>) -> Result<(), Failure>;

    /// Presents the submitted frame on the surface.
    fn present(&mut self) -> Result<(), Failure>;

    /// Reads the submitted frame back.
    fn read_back(&mut self) -> Result<Image, Failure>;

    /// The GPU times, in seconds, of earlier presented or read-back frames
    /// whose timestamp results arrived since the last call. Empty without
    /// timestamp queries.
    fn take_gpu_times(&mut self) -> Vec<f64>;

    /// Frees every GPU resource but the surface: frame and readback targets
    /// and anything retired. The stage retires every robot first. Called
    /// when the stage is paused; the next frame after resume makes what it
    /// needs again.
    fn release(&mut self);

    /// Makes a new device after [`Failure::DeviceLost`]. The stage drops
    /// every robot uploaded before without retiring it, and uploads them
    /// again as they are rebuilt.
    fn recover(&mut self) -> Result<(), Failure>;

    /// What the host sets on the Core Animation layer this renderer draws
    /// on, for its current device; `None`, the default, for a renderer that
    /// draws on no layer. The stage publishes it for
    /// [`crate::Stage::layer_settings`] when it is made and after each
    /// [`Renderer::recover`].
    fn layer_settings(&self) -> Option<LayerSettings> {
        None
    }

    /// What the renderer holds on the GPU now, in bytes.
    fn memory(&self) -> GpuMemory;

    /// An estimate of the GPU memory the renderer holds, in bytes: the sum
    /// of [`Renderer::memory`].
    fn memory_bytes(&self) -> u64 {
        self.memory().total()
    }
}

/// What a renderer holds on the GPU, in bytes, as [`Renderer::memory`]
/// estimates it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GpuMemory {
    /// Robot layer storage: each robot's array texture of resident layers
    /// with every mip level, from its allocation until it is freed. A
    /// texture replaced or given back counts until the GPU has finished
    /// the frames that may read it, so while a robot's layers are packed
    /// anew the old and new textures both count.
    pub layers: u64,
    /// The resident layers alone, every mip level included: `layers` less
    /// the textures waiting to be freed and the one empty layer a robot
    /// with no resident texture still takes.
    pub resident_layers: u64,
    /// The frame targets: multisampled colour and depth and the resolved
    /// frame, and for a renderer whose frames are read back, the read-back
    /// buffer and image; a renderer presenting to a surface reads nothing
    /// back and holds neither. A target the GPU keeps only in tile memory
    /// while it draws, with no memory of its own, counts as nothing: the
    /// wgpu renderer's multisampled colour and depth are such targets where
    /// the adapter reports that transient attachments save memory, as
    /// Apple's GPUs do.
    pub targets: u64,
    /// Each robot's vertex and index buffers and the buffers rewritten
    /// every frame.
    pub meshes: u64,
}

impl GpuMemory {
    /// Everything counted: layers, targets and meshes. Resident layers are
    /// part of the layers, so they are not added again.
    pub fn total(&self) -> u64 {
        self.layers + self.targets + self.meshes
    }
}
