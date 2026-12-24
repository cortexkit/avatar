//! The wgpu renderer: the stage's frames drawn by [`avatar_3d_wgpu`] onto a
//! window's or layer's surface or into a host's texture, or read back as
//! images.
//!
//! [`WgpuRenderer`] implements [`Renderer`] over
//! [`avatar_3d_wgpu::Renderer`]: robots are uploaded with their pixels taken
//! ([`avatar_3d_wgpu::Renderer::upload_consuming`]), their resident layers
//! change without a GPU wait ([`avatar_3d_wgpu::Renderer::restock`]), and a
//! frame is drawn offscreen, then copied onto the surface or the host's
//! texture, or converted to the image's alpha and read back. On Apple
//! platforms a frame can also go onto a `CAMetalLayer` that the host
//! configures, with no wgpu surface (the `layer` module).

#[cfg(target_vendor = "apple")]
mod layer;

use std::fmt;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use avatar_3d::model::{GroundShadow, Model};
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{
    readback_bytes, transparent_image_bytes, Alpha, Background, GpuRobot, Item,
    RenderError as Error, Renderer as Gpu, Scene, HOST_TEXTURE_FORMATS,
};

use crate::build::StageOptions;
use crate::renderer::{
    Failure, Frame, GpuMemory, Image, LayerChange, LayerSettings, RenderError, Renderer, Target,
};
use crate::stage::{RenderStatus, Stage, StageError};

/// A robot uploaded by [`WgpuRenderer`].
#[derive(Debug)]
pub struct WgpuRobot {
    gpu: GpuRobot,
}

/// Where a [`WgpuRenderer`]'s frames go.
enum Output {
    /// Images read back, in this alpha.
    Image {
        alpha: Alpha,
        /// Whether the device is the host's, which the stage cannot make
        /// again after a loss.
        host_device: bool,
    },
    /// A window's or layer's surface.
    Surface(Box<Window>),
    /// A `CAMetalLayer` whose properties the host sets, drawn on with no
    /// surface.
    #[cfg(target_vendor = "apple")]
    Layer(Box<layer::Layer>),
    /// A texture the host owns on its own device, handed in with each
    /// render call.
    Texture {
        /// The format every texture handed in has.
        format: wgpu::TextureFormat,
        /// The texture of the render call running, from its check until
        /// the call ends; `None` between calls, so the renderer never keeps
        /// a host's texture alive.
        frame: Option<wgpu::Texture>,
    },
}

/// A surface and what drawing on it needs.
struct Window {
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    /// The size the surface is configured at; `None` when it must be
    /// configured before the next frame.
    configured: Option<(u32, u32)>,
    /// The texture acquired for the frame being drawn.
    frame: Option<wgpu::SurfaceTexture>,
}

/// The bytes the robots uploaded and not given back hold.
#[derive(Clone, Copy, Debug, Default)]
struct Held {
    /// Their array textures, mip levels included.
    layers: u64,
    /// Their resident layers, mip levels included.
    resident: u64,
    /// Their vertex, index and per-frame buffers.
    meshes: u64,
}

impl Held {
    fn add(&mut self, gpu: &GpuRobot) {
        self.layers += gpu.texture_bytes;
        self.resident += gpu.residency().resident_bytes();
        self.meshes += gpu.geometry_bytes + gpu.frame_bytes;
    }

    fn remove(&mut self, gpu: &GpuRobot) {
        self.layers -= gpu.texture_bytes;
        self.resident -= gpu.residency().resident_bytes();
        self.meshes -= gpu.geometry_bytes + gpu.frame_bytes;
    }
}

/// When the device is to be lost on purpose, for tests.
const LOSE_NEVER: u8 = 0;
const LOSE_BEFORE_BEGIN: u8 = 1;
const LOSE_AFTER_SUBMIT: u8 = 2;
const LOSE_BEFORE_UPLOAD: u8 = 3;

/// Makes a [`WgpuRenderer`] lose its device on purpose, once, so a test
/// can see how the stage recovers, and tells a test why the renderer's
/// device was lost. Not for use outside tests.
#[doc(hidden)]
#[derive(Clone, Debug, Default)]
pub struct DeviceLoss {
    when: Arc<AtomicU8>,
    reason: Arc<Mutex<Option<String>>>,
}

impl DeviceLoss {
    /// Loses the device when the next frame begins, before it acquires
    /// anything or commits.
    pub fn before_begin(&self) {
        self.when.store(LOSE_BEFORE_BEGIN, Ordering::SeqCst);
    }

    /// Loses the device once the next drawn frame is submitted, before it
    /// is presented or read back.
    pub fn after_submit(&self) {
        self.when.store(LOSE_AFTER_SUBMIT, Ordering::SeqCst);
    }

    /// Loses the device as the next robot upload starts, after the
    /// renderer has checked that the device is still there, as a driver
    /// can lose it at any moment.
    pub fn before_upload(&self) {
        self.when.store(LOSE_BEFORE_UPLOAD, Ordering::SeqCst);
    }

    /// Why the renderer's device was last lost, as the renderer gave it
    /// ([`avatar_3d_wgpu::Renderer::device_lost_reason`]), once the loss
    /// has been reported to the stage; `None` before that, and on a host's
    /// device, whose loss reaches the host's own callback.
    pub fn reason(&self) -> Option<String> {
        self.reason
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Keeps `reason`, when there is one, as why the device was last lost.
    fn record(&self, reason: Option<String>) {
        if let Some(reason) = reason {
            *self.reason.lock().unwrap_or_else(PoisonError::into_inner) = Some(reason);
        }
    }

    /// Whether the loss is set for `step`; clears it if so.
    fn take(&self, step: u8) -> bool {
        self.when
            .compare_exchange(step, LOSE_NEVER, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }
}

/// The stage's renderer on wgpu.
///
/// Frames are drawn in linear light into an sRGB target, so a stored texel
/// is the sRGB encoding of linear colour times coverage. Under
/// [`Background::Opaque`] every pixel has alpha 255. Under
/// [`Background::Transparent`] the frame clears to (0, 0, 0, 0) and robots
/// and their ground shadows carry their coverage as alpha: an image comes
/// back in the [`Alpha`] chosen at creation, and a surface is set up to
/// composite premultiplied alpha and stores premultiplied sRGB,
/// `encode(c)·a`, the bytes an [`Alpha::Premultiplied`] image of the frame
/// holds, so what lies behind it shows through. A host's texture
/// ([`WgpuRenderer::texture_with_device`]) stores those same bytes.
///
/// GPU times are measured when the device has timestamp queries
/// ([`Renderer::timestamps`]): frames presented or read back time their
/// scene pass, and each time reaches the stage's GPU series a few frames
/// later, read without waiting for the GPU
/// ([`avatar_3d_wgpu::Renderer::take_frame_times`]); a frame drawn while
/// earlier results are all still on their way goes untimed. Without them
/// the series stays empty.
///
/// Where the adapter reports that transient attachments save memory, as
/// Apple's GPUs do, the multisampled colour and depth targets are transient
/// ([`avatar_3d_wgpu::Renderer::transient_targets`]): they live in tile
/// memory while a frame is drawn, and [`Renderer::memory`] counts them as
/// nothing. Elsewhere they are ordinary textures, counted in full. Only a
/// renderer whose frames are read back holds a read-back buffer, and under
/// a transparent background the image each frame is converted into for it;
/// one presenting to a surface or drawing into a host's texture holds
/// neither, and the host's texture is the host's own memory, not counted.
///
/// # A lost device
///
/// A renderer that made its own device notices when that device is lost
/// and reports [`Failure::DeviceLost`]; the stage then has it make a new
/// device and rebuilds every creature. On a host's device
/// ([`WgpuRenderer::offscreen_with_device`],
/// [`WgpuRenderer::texture_with_device`]) the host keeps the device's
/// callbacks, so a loss shows as failed frames, and the host makes a new
/// device and a new stage.
pub struct WgpuRenderer {
    gpu: Gpu,
    background: Background,
    /// Whether robots' ground shadows are drawn.
    shadows: bool,
    output: Output,
    held: Held,
    /// The size of the frame targets the renderer holds, if any.
    targets: Option<(u32, u32)>,
    /// Whether it also holds the image a transparent frame is converted
    /// into before read-back.
    image_target: bool,
    loss: DeviceLoss,
}

impl fmt::Debug for WgpuRenderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WgpuRenderer")
            .field("adapter", &self.gpu.adapter().name)
            .field("background", &self.background)
            .finish_non_exhaustive()
    }
}

/// What a constructor reports when [`avatar_3d_wgpu::Renderer`] could not
/// start, with wgpu's reason.
fn start_error(error: Error) -> StageError {
    match error {
        // The text says whether the adapter or the device was missing.
        Error::NoAdapter(_) | Error::NoDevice(_) => StageError::NoGraphicsDevice(error.to_string()),
        Error::Pipeline(m) => StageError::Pipeline(m),
        other => StageError::Surface(other.to_string()),
    }
}

/// What the stage is told of an error from drawing.
fn failure(gpu: &Gpu, loss: &DeviceLoss, error: Error) -> Failure {
    if gpu.device_lost() || error == Error::DeviceLost {
        lost(gpu, loss)
    } else {
        Failure::Render(RenderError::new(error.to_string()))
    }
}

/// The failure that reports `gpu`'s lost device, with why it was lost
/// kept in `loss`.
fn lost(gpu: &Gpu, loss: &DeviceLoss) -> Failure {
    loss.record(gpu.device_lost_reason());
    Failure::DeviceLost
}

/// How a surface or layer composites a frame over `background`:
/// premultiplied alpha over a transparent one, so what lies behind shows
/// through, and opaque otherwise.
fn composite(background: Background) -> wgpu::CompositeAlphaMode {
    match background {
        Background::Transparent => wgpu::CompositeAlphaMode::PreMultiplied,
        Background::Opaque(_) => wgpu::CompositeAlphaMode::Opaque,
    }
}

impl WgpuRenderer {
    fn with(gpu: Gpu, background: Background, output: Output) -> Self {
        Self {
            gpu,
            background,
            shadows: true,
            output,
            held: Held::default(),
            targets: None,
            image_target: false,
            loss: DeviceLoss::default(),
        }
    }

    /// A renderer whose frames are read back as images
    /// ([`Stage::render_to_image`]) in `alpha`, on a device of its own: the
    /// system's preferred high-performance adapter, or the one the
    /// `WGPU_BACKEND` environment variable picks. Fails with
    /// [`StageError::NoGraphicsDevice`] when there is none.
    pub fn offscreen(background: Background, alpha: Alpha) -> Result<Self, StageError> {
        let gpu = Gpu::new().map_err(start_error)?;
        Ok(Self::with(
            gpu,
            background,
            Output::Image {
                alpha,
                host_device: false,
            },
        ))
    }

    /// A renderer whose frames are read back as images in `alpha`, drawing
    /// with the host's own device and queue. The renderer leaves the
    /// device's lost and error callbacks to the host; after a loss, make a
    /// new device and a new stage.
    pub fn offscreen_with_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        background: Background,
        alpha: Alpha,
    ) -> Self {
        Self::with(
            Gpu::from_device(device, queue),
            background,
            Output::Image {
                alpha,
                host_device: true,
            },
        )
    }

    /// A renderer drawing into textures the host owns
    /// ([`Stage::render_to_texture`]), with the host's own device and
    /// queue, so the host composites each frame into its own with no
    /// read-back. Every texture handed in has `format`, one of
    /// `Rgba8UnormSrgb`, `Bgra8UnormSrgb`, `Rgba8Unorm` and `Bgra8Unorm`;
    /// any other fails with [`StageError::UnsupportedFormat`].
    ///
    /// Each pixel is stored as an [`Alpha::Premultiplied`] image of the
    /// same frame holds it: under a transparent background premultiplied
    /// sRGB, `encode(c)·a`, as a surface stores it, and under an opaque one
    /// the opaque frame. An sRGB format stores them
    /// through the texture's own view, so the host makes its texture with
    /// no extra view formats. As with
    /// [`WgpuRenderer::offscreen_with_device`], the renderer leaves the
    /// device's lost and error callbacks to the host; after a loss, make a
    /// new device and a new stage.
    pub fn texture_with_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        background: Background,
    ) -> Result<Self, StageError> {
        if !HOST_TEXTURE_FORMATS.contains(&format) {
            return Err(StageError::UnsupportedFormat(format!(
                "{format:?}; a stage draws into Rgba8UnormSrgb, Bgra8UnormSrgb, Rgba8Unorm \
                 or Bgra8Unorm"
            )));
        }
        Ok(Self::with(
            Gpu::from_device(device, queue),
            background,
            Output::Texture {
                format,
                frame: None,
            },
        ))
    }

    /// A renderer presenting on `surface`, made by `instance` from a window
    /// or layer, with a device of its own that can present to it. The
    /// renderer configures the surface: an sRGB format where the surface
    /// offers one, its size at each frame, and under a transparent
    /// background premultiplied composite alpha with each pixel stored as
    /// premultiplied sRGB, `encode(c)·a`, through a view without the sRGB
    /// encoding (opaque otherwise).
    pub fn with_surface(
        instance: wgpu::Instance,
        surface: wgpu::Surface<'static>,
        background: Background,
    ) -> Result<Self, StageError> {
        let gpu = Gpu::for_surface(&instance, &surface).map_err(start_error)?;
        let window = Window {
            instance,
            surface,
            configured: None,
            frame: None,
        };
        Ok(Self::with(
            gpu,
            background,
            Output::Surface(Box::new(window)),
        ))
    }

    /// A renderer presenting on a surface made from a raw window or layer
    /// handle, with an instance of its own; as
    /// [`WgpuRenderer::with_surface`] otherwise, so it sets the window's or
    /// layer's properties each time it configures the surface, on the
    /// render thread. A `CAMetalLayer` in a window's layer tree is drawn on
    /// with `WgpuRenderer::with_layer` instead, which sets none.
    ///
    /// # Safety
    ///
    /// The handle must be valid to make a surface on, and stay valid until
    /// the renderer is dropped, as [`wgpu::Instance::create_surface_unsafe`]
    /// requires.
    pub unsafe fn with_surface_unsafe(
        target: wgpu::SurfaceTargetUnsafe,
        background: Background,
    ) -> Result<Self, StageError> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        // SAFETY: the caller keeps the handle valid for the renderer's life,
        // which is the surface's.
        let surface = unsafe { instance.create_surface_unsafe(target) }
            .map_err(|e| StageError::Surface(e.to_string()))?;
        Self::with_surface(instance, surface, background)
    }

    /// A renderer drawing on `layer`, a `CAMetalLayer`, with no wgpu
    /// surface, on a device of its own (as [`WgpuRenderer::offscreen`]
    /// makes one). It retains the layer until it is dropped and never sets
    /// a property of it, on any thread; the host sets them all on the main
    /// thread from [`Renderer::layer_settings`] (see
    /// [`crate::LayerSettings`]), and its drawable size on each layout. Each
    /// frame takes the layer's next drawable, draws on it at its own size
    /// exactly as a surface made on the layer would be drawn on, with the
    /// same format and alpha, and presents it on a command buffer of the
    /// renderer's own queue. Fails with [`StageError::Surface`] when
    /// `layer` is not a `CAMetalLayer` or the device does not draw with
    /// Metal, and as [`WgpuRenderer::offscreen`] otherwise.
    ///
    /// # Safety
    ///
    /// `layer` must be a live Objective-C object.
    #[cfg(target_vendor = "apple")]
    pub unsafe fn with_layer(
        layer: std::ptr::NonNull<std::ffi::c_void>,
        background: Background,
    ) -> Result<Self, StageError> {
        let gpu = Gpu::new().map_err(start_error)?;
        // SAFETY: a live object, by the caller's contract.
        let layer = unsafe { layer::Layer::new(layer, &gpu, composite(background)) }
            .map_err(StageError::Surface)?;
        Ok(Self::with(gpu, background, Output::Layer(Box::new(layer))))
    }

    /// The adapter's name and backend.
    pub fn adapter(&self) -> &wgpu::AdapterInfo {
        self.gpu.adapter()
    }

    /// Draws no ground shadows: frames show the robots alone. For tests
    /// that compare the robots' own pixels with and without the shadows.
    #[doc(hidden)]
    pub fn without_shadows(mut self) -> Self {
        self.shadows = false;
        self
    }

    /// The switch that loses the device on purpose. For tests.
    #[doc(hidden)]
    pub fn device_loss(&self) -> DeviceLoss {
        self.loss.clone()
    }

    /// Fails with [`Failure::DeviceLost`] once the device is lost.
    fn alive(&self) -> Result<(), Failure> {
        if self.gpu.device_lost() {
            Err(lost(&self.gpu, &self.loss))
        } else {
            Ok(())
        }
    }

    /// Configures the surface at `width` × `height` unless it already is.
    fn configure(&mut self, width: u32, height: u32) -> Result<(), Failure> {
        let Output::Surface(window) = &mut self.output else {
            return Ok(());
        };
        if window.configured == Some((width, height)) {
            return Ok(());
        }
        let mode = composite(self.background);
        self.gpu
            .configure(&window.surface, width, height, mode)
            .map_err(|e| failure(&self.gpu, &self.loss, e))?;
        window.configured = Some((width, height));
        Ok(())
    }

    /// Takes `texture` for the render call starting, if this renderer draws
    /// into a host's textures and the texture is one it can draw a frame of
    /// `size` into: 2D, single-sampled, one layer of that size, with
    /// render-attachment usage and the renderer's format. Returns whether
    /// it took it; a texture refused leaves everything as it was.
    fn hand(&mut self, texture: &wgpu::Texture, size: (u32, u32)) -> bool {
        let Output::Texture { format, frame } = &mut self.output else {
            return false;
        };
        let fits = texture.format() == *format
            && texture
                .usage()
                .contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
            && texture.dimension() == wgpu::TextureDimension::D2
            && texture.sample_count() == 1
            && texture.depth_or_array_layers() == 1
            && (texture.width(), texture.height()) == size;
        if fits {
            *frame = Some(texture.clone());
        }
        fits
    }

    /// Lets go of the host's texture once a render call ends.
    fn let_go(&mut self) {
        if let Output::Texture { frame, .. } = &mut self.output {
            *frame = None;
        }
    }
}

impl Renderer for WgpuRenderer {
    type Model = WgpuRobot;

    fn target(&self) -> Target {
        match self.output {
            Output::Image { .. } => Target::Image,
            Output::Surface(_) => Target::Surface,
            #[cfg(target_vendor = "apple")]
            Output::Layer(_) => Target::Surface,
            Output::Texture { .. } => Target::Texture,
        }
    }

    fn timestamps(&self) -> bool {
        self.gpu.timestamps()
    }

    fn begin(&mut self, width_px: u32, height_px: u32, _scale: f64) -> Result<Duration, Failure> {
        if self.loss.take(LOSE_BEFORE_BEGIN) {
            self.gpu.lose_device();
        }
        self.alive()?;
        self.configure(width_px, height_px)?;
        if let Output::Texture { frame, .. } = &self.output {
            // The texture was checked against the latest resize when it was
            // handed in; a resize from another thread since then can still
            // have changed the frame's size before this call took it.
            return match frame {
                Some(texture) if (texture.width(), texture.height()) == (width_px, height_px) => {
                    Ok(Duration::ZERO)
                }
                _ => Err(Failure::Render(RenderError::new(format!(
                    "the host's texture is not {width_px} x {height_px}, the size of a resize \
                     made while the call began"
                )))),
            };
        }
        #[cfg(target_vendor = "apple")]
        if let Output::Layer(layer) = &mut self.output {
            // As a surface's acquire, only the wait for the drawable is
            // timed.
            let start = Instant::now();
            let acquired = layer.acquire(&self.gpu);
            let waited = start.elapsed();
            if self.gpu.device_lost() {
                layer.release();
                return Err(lost(&self.gpu, &self.loss));
            }
            // No drawable this time is skipped as a surface's timeout is,
            // and the host's next call tries again.
            return match acquired? {
                true => Ok(waited),
                false => Err(Failure::SurfaceLost),
            };
        }
        let Output::Surface(window) = &mut self.output else {
            return Ok(Duration::ZERO);
        };
        // Only the acquire is timed: it blocks until the surface has a
        // drawable free, which is waiting, not work.
        let start = Instant::now();
        let acquired = window.surface.get_current_texture();
        let waited = start.elapsed();
        if self.gpu.device_lost() {
            return Err(lost(&self.gpu, &self.loss));
        }
        match acquired {
            wgpu::CurrentSurfaceTexture::Success(frame) => {
                window.frame = Some(frame);
                Ok(waited)
            }
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                // Drawn as it is, and set up again for the next frame.
                window.configured = None;
                window.frame = Some(frame);
                Ok(waited)
            }
            // The frame is skipped and the host's next call tries again.
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                Err(Failure::SurfaceLost)
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                window.configured = None;
                self.configure(width_px, height_px)?;
                Err(Failure::SurfaceLost)
            }
            wgpu::CurrentSurfaceTexture::Validation => Err(Failure::Render(RenderError::new(
                "the surface's texture could not be acquired",
            ))),
        }
    }

    fn upload(
        &mut self,
        _key: &str,
        _generation: u64,
        robot: &mut Model,
    ) -> Result<WgpuRobot, Failure> {
        self.alive()?;
        if self.loss.take(LOSE_BEFORE_UPLOAD) {
            self.gpu.lose_device();
        }
        // A device lost during the upload leaves the robot unusable; the
        // check after it reports the loss.
        let gpu = self.gpu.upload_consuming(robot);
        self.alive()?;
        self.held.add(&gpu);
        Ok(WgpuRobot { gpu })
    }

    fn set_layers(&mut self, robot: &mut WgpuRobot, change: LayerChange) -> Result<(), Failure> {
        self.alive()?;
        // A binding resident before and after at the same edge keeps its
        // layer, copied on the GPU; the rest come with pixels.
        let keep: Vec<usize> = change
            .resident
            .iter()
            .copied()
            .filter(|b| change.fresh.iter().all(|(f, _)| f != b))
            .collect();
        self.held.remove(&robot.gpu);
        self.gpu
            .restock(&mut robot.gpu, change.edge, &keep, change.fresh);
        self.held.add(&robot.gpu);
        self.alive()
    }

    fn retire(&mut self, robot: WgpuRobot) {
        self.held.remove(&robot.gpu);
        self.gpu.retire(robot.gpu);
    }

    fn set_ground_shadow(&mut self, robot: &mut WgpuRobot, shadow: Option<GroundShadow>) {
        robot.gpu.ground_shadow = shadow;
    }

    fn submit(&mut self, frame: &Frame<'_, WgpuRobot>) -> Result<(), Failure> {
        self.alive()?;
        let aspect = f64::from(frame.width_px) / f64::from(frame.height_px);
        // A frame without a camera draws no robot, so any camera will do.
        let (view, robots) = match frame.view {
            Some(view) => (view, frame.items),
            None => (
                View {
                    eye: [0.0, 0.0, 1.0],
                    target: [0.0; 3],
                    up: [0.0, 1.0, 0.0],
                    fov_y_degrees: 30.0,
                    aspect,
                    shift: [0.0, 0.0],
                },
                &[][..],
            ),
        };
        let items: Vec<Item<'_>> = robots
            .iter()
            .map(|item| Item {
                robot: item.robot,
                gpu: &item.gpu.gpu,
                pose: item.pose,
                offset: item.offset,
                knit_detail_px: item.knit_detail_px,
            })
            .collect();
        let scene = Scene {
            view,
            width: frame.width_px,
            height: frame.height_px,
            background: self.background,
            shadows: self.shadows,
            items: &items,
        };
        self.targets = Some((frame.width_px, frame.height_px));
        match &mut self.output {
            Output::Image { alpha, .. } => {
                if self.background == Background::Transparent {
                    self.image_target = true;
                }
                self.gpu
                    .submit_as(&scene, *alpha)
                    .map_err(|e| failure(&self.gpu, &self.loss, e))?;
            }
            Output::Surface(window) => {
                let texture = window.frame.take().ok_or_else(|| {
                    Failure::Render(RenderError::new("no surface texture was acquired"))
                })?;
                // Drawn onto the surface's texture and presented with it:
                // the frame is shown once the GPU has drawn it.
                self.gpu.present(&scene, texture);
            }
            #[cfg(target_vendor = "apple")]
            Output::Layer(layer) => {
                let drawable = layer.take().ok_or_else(|| {
                    Failure::Render(RenderError::new("no drawable was taken from the layer"))
                })?;
                // Drawn at the drawable's own size, which the host sets on
                // the main thread and which can still differ from the
                // latest resize while a resize is on its way: that frame is
                // seen through the same camera at the drawable's aspect.
                let (width, height) = drawable.size();
                let view = if (width, height) == (scene.width, scene.height) {
                    scene.view
                } else {
                    scene.view.with_aspect(f64::from(width) / f64::from(height))
                };
                let scene = Scene {
                    view,
                    width,
                    height,
                    ..scene
                };
                self.targets = Some((width, height));
                // Presented once the GPU has drawn it, as on a surface.
                layer.draw(&self.gpu, &scene, drawable)?;
            }
            Output::Texture { frame, .. } => {
                let texture = frame.as_ref().ok_or_else(|| {
                    Failure::Render(RenderError::new("no host texture was handed in"))
                })?;
                // Submitted on the host's queue, so the host's own work
                // submitted after this call sees the frame; nothing waits.
                self.gpu.render_into(&scene, texture);
            }
        }
        if self.loss.take(LOSE_AFTER_SUBMIT) {
            self.gpu.lose_device();
        }
        self.alive()
    }

    fn present(&mut self) -> Result<(), Failure> {
        self.alive()
    }

    fn read_back(&mut self) -> Result<Image, Failure> {
        let image = self
            .gpu
            .read_image()
            .map_err(|e| failure(&self.gpu, &self.loss, e))?;
        Ok(Image {
            width: image.width,
            height: image.height,
            pixels: image.pixels,
        })
    }

    fn take_gpu_times(&mut self) -> Vec<f64> {
        self.gpu.take_frame_times()
    }

    fn release(&mut self) {
        self.gpu.release_frames();
        self.targets = None;
        self.image_target = false;
        if let Output::Surface(window) = &mut self.output {
            window.frame = None;
        }
        #[cfg(target_vendor = "apple")]
        if let Output::Layer(layer) = &mut self.output {
            layer.release();
        }
    }

    fn recover(&mut self) -> Result<(), Failure> {
        let gpu = match &mut self.output {
            Output::Image {
                host_device: false, ..
            } => Gpu::new(),
            Output::Image {
                host_device: true, ..
            }
            | Output::Texture { .. } => {
                return Err(Failure::Render(RenderError::new(
                    "the host's device was lost; make a new device and a new stage",
                )))
            }
            Output::Surface(window) => {
                window.frame = None;
                window.configured = None;
                Gpu::for_surface(&window.instance, &window.surface)
            }
            #[cfg(target_vendor = "apple")]
            Output::Layer(layer) => {
                layer.release();
                Gpu::new()
            }
        };
        // Without a device yet, the stage asks again on its next call.
        self.gpu = gpu.map_err(|e| {
            self.loss
                .record(Some(format!("no new device after a loss: {e}")));
            Failure::DeviceLost
        })?;
        // The new device draws on the layer as the old one did. Nothing is
        // set on the layer: the host sets the new device's settings, and
        // until it has, its drawables come from the old device and frames
        // return `LayerSettings`.
        #[cfg(target_vendor = "apple")]
        if let Output::Layer(layer) = &mut self.output {
            layer
                .set_up(&self.gpu, composite(self.background))
                .map_err(|e| Failure::Render(RenderError::new(e)))?;
        }
        self.held = Held::default();
        self.targets = None;
        self.image_target = false;
        Ok(())
    }

    fn memory(&self) -> GpuMemory {
        // The multisampled colour and depth count as nothing where they are
        // transient, which takes them out of memory. Only frames read back
        // make the read-back buffer, so a renderer presenting to a surface
        // or drawing into a host's texture never holds one.
        let targets = self.targets.map_or(0, |(w, h)| {
            let readback = match self.output {
                Output::Image { .. } => readback_bytes(w, h),
                Output::Surface(_) | Output::Texture { .. } => 0,
                #[cfg(target_vendor = "apple")]
                Output::Layer(_) => 0,
            };
            let image = if self.image_target {
                transparent_image_bytes(w, h)
            } else {
                0
            };
            self.gpu.frame_target_bytes(w, h) + readback + image
        });
        GpuMemory {
            layers: self.held.layers + self.gpu.retired_bytes(),
            resident_layers: self.held.resident,
            targets,
            meshes: self.held.meshes,
        }
    }

    fn layer_settings(&self) -> Option<LayerSettings> {
        match &self.output {
            #[cfg(target_vendor = "apple")]
            Output::Layer(layer) => Some(layer.settings()),
            _ => None,
        }
    }
}

impl Stage<WgpuRenderer> {
    /// A stage whose frames are read back as images
    /// ([`Stage::render_to_image`]): sRGB RGBA8, rows top first, tightly
    /// packed, `width_px` × `height_px`, in `alpha` under a transparent
    /// background. It draws on a device of its own
    /// ([`WgpuRenderer::offscreen`]) and builds robots on worker threads;
    /// [`Stage::new`] with a [`WgpuRenderer`] takes other
    /// [`StageOptions`]. Fails with [`StageError::InvalidArgument`] for a
    /// scale that is not finite and above 0, before any device is made, and
    /// with [`StageError::NoGraphicsDevice`] without a GPU adapter.
    pub fn offscreen(
        width_px: u32,
        height_px: u32,
        scale: f64,
        background: Background,
        alpha: Alpha,
    ) -> Result<Self, StageError> {
        check_scale(scale)?;
        let renderer = WgpuRenderer::offscreen(background, alpha)?;
        Self::new(
            renderer,
            width_px,
            height_px,
            scale,
            StageOptions::default(),
        )
    }

    /// A stage as [`Stage::offscreen`] makes, drawing with the host's own
    /// device and queue ([`WgpuRenderer::offscreen_with_device`]).
    pub fn offscreen_with_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        width_px: u32,
        height_px: u32,
        scale: f64,
        background: Background,
        alpha: Alpha,
    ) -> Result<Self, StageError> {
        check_scale(scale)?;
        let renderer = WgpuRenderer::offscreen_with_device(device, queue, background, alpha);
        Self::new(
            renderer,
            width_px,
            height_px,
            scale,
            StageOptions::default(),
        )
    }

    /// A stage presenting on `surface`, which `instance` made from a window
    /// or layer ([`Stage::render_to_surface`]). The stage configures the
    /// surface itself, at the size of each [`Stage::resize`] on the next
    /// render call: the host never sets its format, colour space or size.
    /// Under a transparent background the surface composites premultiplied
    /// alpha and stores premultiplied sRGB, `encode(c)·a`, the bytes a
    /// premultiplied image of the frame holds, so what lies behind it shows
    /// through; under an opaque one it is opaque. Fails as
    /// [`Stage::offscreen`] does, and with [`StageError::Surface`] when the
    /// surface cannot be drawn to.
    pub fn with_surface(
        instance: wgpu::Instance,
        surface: wgpu::Surface<'static>,
        width_px: u32,
        height_px: u32,
        scale: f64,
        background: Background,
    ) -> Result<Self, StageError> {
        check_scale(scale)?;
        let renderer = WgpuRenderer::with_surface(instance, surface, background)?;
        Self::new(
            renderer,
            width_px,
            height_px,
            scale,
            StageOptions::default(),
        )
    }

    /// A stage as [`Stage::with_surface`] makes, on a surface made from a
    /// raw window or layer handle ([`WgpuRenderer::with_surface_unsafe`]).
    /// The stage configures the surface, setting the window's or layer's
    /// properties on the render thread; for a `CAMetalLayer` in a window's
    /// layer tree, use `Stage::with_layer`, which sets none.
    ///
    /// # Safety
    ///
    /// The handle must be valid to make a surface on, and stay valid until
    /// the stage is dropped.
    pub unsafe fn with_surface_unsafe(
        target: wgpu::SurfaceTargetUnsafe,
        width_px: u32,
        height_px: u32,
        scale: f64,
        background: Background,
    ) -> Result<Self, StageError> {
        check_scale(scale)?;
        // SAFETY: the caller keeps the handle valid for the stage's life.
        let renderer = unsafe { WgpuRenderer::with_surface_unsafe(target, background) }?;
        Self::new(
            renderer,
            width_px,
            height_px,
            scale,
            StageOptions::default(),
        )
    }

    /// A stage drawing on `layer`, a `CAMetalLayer`, on a device of its own
    /// ([`WgpuRenderer::with_layer`]), presented with
    /// [`Stage::render_to_surface`]. The stage retains the layer until it is
    /// dropped and never sets a property of it, on any thread. The host
    /// sets the layer's properties on the main thread from
    /// [`Stage::layer_settings`] before the first render call, and again
    /// whenever a render call returns [`RenderStatus::LayerSettings`]; it
    /// sets the layer's drawable size (its bounds times its scale) and
    /// contents scale on each layout, and gives the same size and scale to
    /// [`Stage::resize`]. Each frame is drawn at its drawable's own size,
    /// with the colour a surface on the layer would get: an sRGB format,
    /// and under a transparent background premultiplied sRGB, `encode(c)·a`.
    /// Until the host has set the settings, render calls return
    /// [`RenderStatus::SurfaceLost`] (no drawable) or
    /// [`RenderStatus::LayerSettings`]. Fails as
    /// [`WgpuRenderer::with_layer`] does, and with
    /// [`StageError::InvalidArgument`] for a scale that is not finite and
    /// above 0, before the layer is touched.
    ///
    /// # Safety
    ///
    /// `layer` must be a live Objective-C object.
    #[cfg(target_vendor = "apple")]
    pub unsafe fn with_layer(
        layer: std::ptr::NonNull<std::ffi::c_void>,
        width_px: u32,
        height_px: u32,
        scale: f64,
        background: Background,
    ) -> Result<Self, StageError> {
        check_scale(scale)?;
        // SAFETY: a live object, by the caller's contract.
        let renderer = unsafe { WgpuRenderer::with_layer(layer, background) }?;
        Self::new(
            renderer,
            width_px,
            height_px,
            scale,
            StageOptions::default(),
        )
    }

    /// Draws a frame at `target_time` into `texture`, a texture the host
    /// owns, on a stage whose renderer draws into the host's textures
    /// ([`WgpuRenderer::texture_with_device`]). The texture must come from
    /// that renderer's device, and be 2D, single-sampled and one layer,
    /// with [`wgpu::TextureUsages::RENDER_ATTACHMENT`], the renderer's
    /// format, and the size of the latest [`Stage::resize`] (or of
    /// creation); its first mip level is drawn. Any other texture, or this
    /// call on a stage of another target, returns
    /// [`RenderStatus::WrongTarget`] before the call takes any command, so
    /// nothing changes; so do [`Stage::render_to_image`] and
    /// [`Stage::render_to_surface`] on a texture stage.
    ///
    /// The frame is encoded and submitted on the host's queue before the
    /// call returns, so work the host submits on that queue afterwards,
    /// such as compositing the texture into its own frame, sees it. The
    /// call never waits on the GPU and reads nothing back: its
    /// [`crate::FrameStats`] count CPU and GPU time as for any frame, and
    /// no read-back or drawable wait. It follows the steps every render
    /// call does (see [`Stage`]); a resize made on another thread while the
    /// call begins can make it fail with [`RenderStatus::Render`] before
    /// its commit point. The renderer keeps no hold on the texture after
    /// the call.
    pub fn render_to_texture(
        &self,
        target_time: f64,
        texture: &wgpu::Texture,
    ) -> Result<(), RenderStatus> {
        self.render_into(
            target_time,
            Target::Texture,
            |renderer, size| renderer.hand(texture, size),
            WgpuRenderer::let_go,
        )
        .map(|_| ())
    }
}

/// Refuses a scale that is not finite and above 0 before a device is made.
fn check_scale(scale: f64) -> Result<(), StageError> {
    if scale.is_finite() && scale > 0.0 {
        Ok(())
    } else {
        Err(StageError::InvalidArgument)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A renderer that could not start reports the step that failed with
    /// wgpu's reason, which the stage passes on in its error.
    #[test]
    fn a_start_error_keeps_the_step_and_wgpus_reason() {
        let reason = "Limit 'max_inter_stage_shader_variables' value 16 is better than allowed 15";
        assert_eq!(
            start_error(Error::NoDevice(reason.to_owned())).to_string(),
            format!("no graphics device: no GPU device: {reason}")
        );
        assert_eq!(
            start_error(Error::NoAdapter("none found".to_owned())),
            StageError::NoGraphicsDevice("no GPU adapter: none found".to_owned())
        );
        assert_eq!(
            start_error(Error::Pipeline("refused".to_owned())).to_string(),
            "the GPU pipelines could not be made: refused"
        );
    }
}
