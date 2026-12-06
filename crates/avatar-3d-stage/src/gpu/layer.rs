//! A `CAMetalLayer` the host configures, drawn on with no wgpu surface.
//!
//! Setting a property of a layer on any thread but the main thread opens
//! an implicit Core Animation transaction on that thread. When the
//! thread's run loop commits it, Core Animation lays out and displays the
//! window's whole layer tree there, so a UIKit view's drawing runs off the
//! main thread. A wgpu surface sets the layer's properties each time it is
//! configured (wgpu-hal's Metal `Surface::configure`), which the stage does
//! on its render thread. So a stage on a layer keeps no surface: the host
//! sets every property on the main thread from [`LayerSettings`], and the
//! stage only takes drawables (`nextDrawable`) and presents them on a
//! command buffer of its own queue, as wgpu-hal presents a surface's, and
//! neither sets a layer property.

use std::ffi::c_void;
use std::ptr::{self, NonNull};

use avatar_3d_wgpu::{Renderer as Gpu, Scene};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::ClassType;
use objc2_metal::{
    MTLCommandBuffer, MTLCommandQueue, MTLDevice, MTLDrawable, MTLPixelFormat, MTLResource,
    MTLTexture, MTLTextureType,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use wgpu::hal::api::Metal;

use crate::renderer::{Failure, LayerSettings, RenderError};

/// A `CAMetalLayer` a stage draws on, retained for the stage's life, and
/// what drawing on it with the renderer's current device needs.
pub(super) struct Layer {
    layer: Retained<CAMetalLayer>,
    setup: Setup,
    /// The drawable taken for the frame being drawn.
    frame: Option<Drawable>,
}

#[cfg(test)]
thread_local! {
    /// The texture of the drawable presented last on this thread. For
    /// tests, which read a frame back from it.
    static PRESENTED: std::cell::RefCell<Option<Retained<ProtocolObject<dyn MTLTexture>>>> =
        const { std::cell::RefCell::new(None) };
}

// SAFETY: Core Animation lets any thread take a `CAMetalLayer`'s drawables
// and present them, and retaining and releasing an Objective-C object is
// thread-safe. The renderer uses the layer, its device and its drawables
// from one thread at a time, the one holding the stage's frame lock.
unsafe impl Send for Layer {}

/// What drawing on the layer with one device needs.
struct Setup {
    /// The device every drawable drawn on must come from.
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    /// The format the drawables must have, which is the wgpu format's.
    pixel_format: MTLPixelFormat,
    /// What the renderer set itself up with ([`Gpu::set_up_layer`]): the
    /// format, usage and view formats each drawable's texture is wrapped
    /// with.
    config: wgpu::SurfaceConfiguration,
    settings: LayerSettings,
}

/// A drawable taken from the layer, and its texture wrapped for wgpu.
pub(super) struct Drawable {
    drawable: Retained<ProtocolObject<dyn CAMetalDrawable>>,
    texture: wgpu::Texture,
}

impl Drawable {
    /// The texture's width and height in pixels: the layer's drawable size
    /// when the drawable was made.
    pub(super) fn size(&self) -> (u32, u32) {
        (self.texture.width(), self.texture.height())
    }
}

/// The Metal pixel format of a format a Metal surface offers in 8 bits.
fn pixel_format(format: wgpu::TextureFormat) -> Option<MTLPixelFormat> {
    match format {
        wgpu::TextureFormat::Bgra8UnormSrgb => Some(MTLPixelFormat::BGRA8Unorm_sRGB),
        wgpu::TextureFormat::Bgra8Unorm => Some(MTLPixelFormat::BGRA8Unorm),
        _ => None,
    }
}

impl Setup {
    /// What drawing on a layer with `gpu`'s device needs, setting `gpu` up
    /// to draw on a layer composited with `alpha_mode`. The layer settings
    /// are those wgpu-hal's Metal `Surface::configure` sets for the same
    /// configuration.
    fn new(gpu: &Gpu, alpha_mode: wgpu::CompositeAlphaMode) -> Result<Self, String> {
        let config = gpu.set_up_layer(alpha_mode).map_err(|e| e.to_string())?;
        // SAFETY: the device is only read here, and the handle is dropped
        // at once.
        let device = unsafe { gpu.device().as_hal::<Metal>() }
            .map(|device| device.raw_device().clone())
            .ok_or(
                "a Core Animation layer is drawn on with Metal, and the device is not Metal's",
            )?;
        let pixel_format = pixel_format(config.format)
            .ok_or_else(|| format!("no Metal pixel format for {:?}", config.format))?;
        // `Auto` and `Srgb` both leave the colour space nil for an 8-bit
        // format: wgpu-core resolves `Auto` to sRGB there.
        if !matches!(
            config.color_space,
            wgpu::SurfaceColorSpace::Auto | wgpu::SurfaceColorSpace::Srgb
        ) {
            return Err(format!(
                "a layer in colour space {:?} is not drawn on",
                config.color_space
            ));
        }
        let settings = LayerSettings {
            device: Retained::as_ptr(&device).cast_mut().cast::<c_void>(),
            pixel_format: pixel_format.0 as u64,
            // A Metal surface asked for premultiplied alpha is set up
            // `PostMultiplied`, which only leaves the layer not opaque.
            opaque: config.alpha_mode == wgpu::CompositeAlphaMode::Opaque,
            framebuffer_only: config.usage == wgpu::TextureUsages::RENDER_ATTACHMENT,
            maximum_drawable_count: u64::from(config.desired_maximum_frame_latency) + 1,
            allows_next_drawable_timeout: false,
            colorspace: ptr::null_mut(),
        };
        Ok(Self {
            device,
            pixel_format,
            config,
            settings,
        })
    }
}

impl Layer {
    /// Retains `layer` and sets `gpu` up to draw on it, composited with
    /// `alpha_mode`. Fails, releasing the layer again, when it is not a
    /// `CAMetalLayer` or `gpu` does not draw with Metal. Sets nothing on
    /// the layer.
    ///
    /// # Safety
    ///
    /// `layer` must be a live Objective-C object.
    pub(super) unsafe fn new(
        layer: NonNull<c_void>,
        gpu: &Gpu,
        alpha_mode: wgpu::CompositeAlphaMode,
    ) -> Result<Self, String> {
        // SAFETY: a live object, by the caller's contract.
        let object = unsafe { Retained::retain(layer.as_ptr().cast::<objc2::runtime::NSObject>()) }
            .ok_or("the layer is NULL")?;
        if !object.isKindOfClass(CAMetalLayer::class()) {
            return Err("the layer is not a CAMetalLayer".to_owned());
        }
        // SAFETY: checked to be a CAMetalLayer just above.
        let layer = unsafe { Retained::cast_unchecked::<CAMetalLayer>(object) };
        Ok(Self {
            layer,
            setup: Setup::new(gpu, alpha_mode)?,
            frame: None,
        })
    }

    /// Sets `gpu`, a new device after a lost one, up to draw on the layer.
    pub(super) fn set_up(
        &mut self,
        gpu: &Gpu,
        alpha_mode: wgpu::CompositeAlphaMode,
    ) -> Result<(), String> {
        self.frame = None;
        self.setup = Setup::new(gpu, alpha_mode)?;
        Ok(())
    }

    /// What the host sets on the layer for the current device.
    pub(super) fn settings(&self) -> LayerSettings {
        self.setup.settings
    }

    /// Takes the layer's next drawable for the frame being drawn, waiting
    /// for one while all are in use. Returns false when the layer gives
    /// none, as it does before it has a device and a drawable size, and
    /// fails with [`Failure::LayerSettings`] when the drawable is not of the
    /// device or pixel format the layer settings give.
    pub(super) fn acquire(&mut self, gpu: &Gpu) -> Result<bool, Failure> {
        self.frame = None;
        // Inside a pool of its own, as wgpu-hal takes a surface's drawable,
        // so what `nextDrawable` autoreleases is freed on the render
        // thread, which may never drain a pool of its own.
        let taken = autoreleasepool(|_| {
            // `nextDrawable` may be called on any thread, and sets no
            // property of the layer.
            let drawable = self.layer.nextDrawable()?;
            let raw = drawable.texture();
            Some((drawable, raw))
        });
        let Some((drawable, raw)) = taken else {
            return Ok(false);
        };
        let device = raw.device();
        if !ptr::eq(
            Retained::as_ptr(&device).cast::<c_void>(),
            Retained::as_ptr(&self.setup.device).cast::<c_void>(),
        ) || raw.pixelFormat() != self.setup.pixel_format
        {
            return Err(Failure::LayerSettings);
        }
        let (width, height) = (raw.width(), raw.height());
        let (Ok(width), Ok(height)) = (u32::try_from(width), u32::try_from(height)) else {
            return Err(Failure::Render(RenderError::new(format!(
                "a drawable of {width} x {height} pixels"
            ))));
        };
        let config = &self.setup.config;
        // SAFETY: the texture is a 2D, single-sampled, one-layer texture
        // with one mip level, of this size, from this device (checked
        // above) and in this format (checked above).
        let hal = unsafe {
            wgpu::hal::metal::Device::texture_from_raw(
                raw,
                config.format,
                MTLTextureType::Type2D,
                1,
                1,
                wgpu::hal::CopyExtent {
                    width,
                    height,
                    depth: 1,
                },
                None,
            )
        };
        // SAFETY: as above; the drawable's texture allows rendering to it,
        // which is all `config.usage` asks, and viewing it without the sRGB
        // encoding, which Metal allows any texture; whatever it held may be
        // discarded, as every frame clears it.
        let texture = unsafe {
            gpu.device().create_texture_from_hal::<Metal>(
                hal,
                &wgpu::TextureDescriptor {
                    label: Some("layer drawable"),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: config.format,
                    usage: config.usage,
                    view_formats: &config.view_formats,
                },
                wgpu::TextureUses::UNINITIALIZED,
            )
        };
        self.frame = Some(Drawable { drawable, texture });
        Ok(true)
    }

    /// The drawable taken for the frame being drawn, if any, given up.
    pub(super) fn take(&mut self) -> Option<Drawable> {
        self.frame.take()
    }

    /// Lets go of the drawable taken for the frame, if any, without
    /// presenting it.
    pub(super) fn release(&mut self) {
        self.frame = None;
    }

    /// Draws `scene` onto `drawable` as a surface's texture is drawn on,
    /// submits it, and presents the drawable on a command buffer of the
    /// renderer's own queue, committed after the frame's, as wgpu-hal
    /// presents a surface's drawable. The scene is drawn at the drawable's
    /// size.
    pub(super) fn draw(
        &self,
        gpu: &Gpu,
        scene: &Scene<'_>,
        drawable: Drawable,
    ) -> Result<(), Failure> {
        gpu.draw_onto_surface_texture(scene, &drawable.texture);
        #[cfg(test)]
        PRESENTED.set(Some(drawable.drawable.texture()));
        // SAFETY: the queue is only used to make one command buffer here,
        // and the handle is dropped at once.
        let queue = unsafe { gpu.queue().as_hal::<Metal>() }
            .ok_or_else(|| Failure::Render(RenderError::new("the stage's queue is not Metal's")))?;
        autoreleasepool(|_| {
            let buffer = queue.as_raw().commandBuffer().ok_or_else(|| {
                Failure::Render(RenderError::new(
                    "no command buffer to present the drawable with",
                ))
            })?;
            let shown: Retained<ProtocolObject<dyn MTLDrawable>> =
                ProtocolObject::from_retained(drawable.drawable);
            buffer.presentDrawable(&shown);
            buffer.commit();
            Ok(())
        })
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests;
