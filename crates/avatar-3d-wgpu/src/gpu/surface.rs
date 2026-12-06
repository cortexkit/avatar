//! Frames on a window or a host's texture, and the pass that converts a
//! frame drawn over a transparent background before it is read back. A
//! scene is drawn into the renderer's offscreen targets as for any frame,
//! and the resolved frame is then drawn onto the target by one triangle
//! that covers it ([`BLIT_SHADER`]). The robot pipelines keep their one
//! target format whatever format the window's surface or the host's
//! texture takes, and a frame shown there is not read back. A surface that
//! composites premultiplied alpha gets premultiplied sRGB, `encode(c)·a`,
//! the bytes a premultiplied read-back returns, written through a view
//! without the sRGB encoding. A Core Animation layer that the host
//! configures itself ([`Renderer::set_up_layer`]) gets the same on each
//! drawable, drawn as a surface's texture is. A host's texture gets the
//! same bytes through its own view ([`Renderer::render_into`]).

use super::{Alpha, Purpose, RenderError, Renderer, Scene, IMAGE_FORMAT};
use crate::BLIT_SHADER;

/// How [`Renderer::configure`] set a window's surface up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceSetup {
    /// The format of the surface's textures.
    pub format: wgpu::TextureFormat,
    /// How the window system composites the surface's alpha with what lies
    /// behind the window.
    pub alpha_mode: wgpu::CompositeAlphaMode,
}

/// The formats of a host's texture that [`Renderer::render_into`] draws
/// into: 8-bit RGBA or BGRA, sRGB or not.
pub const HOST_TEXTURE_FORMATS: [wgpu::TextureFormat; 4] = [
    wgpu::TextureFormat::Rgba8UnormSrgb,
    wgpu::TextureFormat::Bgra8UnormSrgb,
    wgpu::TextureFormat::Rgba8Unorm,
    wgpu::TextureFormat::Bgra8Unorm,
];

/// What copies drawn frames onto windows and converts transparent frames
/// for read-back: the shader, its bindings and a pipeline for each target
/// format and fragment entry point met so far.
pub(super) struct Blit {
    shader: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    pipelines: Vec<((wgpu::TextureFormat, &'static str), wgpu::RenderPipeline)>,
}

/// Whether a target format takes linear light: an sRGB format encodes on
/// write, and a floating-point one holds linear values. Any other format
/// stores what it is given, so the blit encodes to sRGB itself.
fn takes_linear(format: wgpu::TextureFormat) -> bool {
    format.is_srgb() || is_float(format)
}

/// Whether a target format holds floating-point colour, which a window
/// system reads as linear light.
fn is_float(format: wgpu::TextureFormat) -> bool {
    use wgpu::TextureFormat as F;
    matches!(format, F::Rgba16Float | F::Rgba32Float | F::Rg11b10Ufloat)
}

/// Whether a window system reads a target format's pixels as sRGB-encoded
/// colour: any format but a floating-point one. A premultiplied pixel of
/// such a format is the sRGB colour times alpha.
fn stores_encoded(format: wgpu::TextureFormat) -> bool {
    !is_float(format)
}

/// The composite alpha mode to configure a surface of `backend` with:
/// `wanted` when the surface supports it, else opaque when it supports
/// that, else the first mode it lists. `Auto` is never among the listed
/// modes, so asking for it gets the fallback.
///
/// Asking for premultiplied alpha on Metal gets `PostMultiplied` instead,
/// which is all a Metal surface offers besides opaque (wgpu-hal 30,
/// `metal/adapter.rs`, `surface_capabilities`). There it does nothing but
/// set the `CAMetalLayer` not opaque (`metal/surface.rs`, `configure`:
/// `CompositeAlphaMode::PostMultiplied => render_layer.setOpaque(false)`),
/// and Core Animation composites a layer's contents as premultiplied
/// colour, so the premultiplied pixels [`Renderer::present`] writes show
/// correctly. On any other backend `PostMultiplied` may mean straight
/// colour, so it is never taken for premultiplied pixels there.
fn alpha_mode(
    supported: &[wgpu::CompositeAlphaMode],
    wanted: wgpu::CompositeAlphaMode,
    backend: wgpu::Backend,
) -> wgpu::CompositeAlphaMode {
    use wgpu::CompositeAlphaMode as M;
    let metal_premultiplied = (wanted == M::PreMultiplied && backend == wgpu::Backend::Metal)
        .then_some(M::PostMultiplied);
    [Some(wanted), metal_premultiplied, Some(M::Opaque)]
        .into_iter()
        .flatten()
        .find(|m| supported.contains(m))
        .or_else(|| supported.first().copied())
        .unwrap_or(M::Auto)
}

/// Whether the window system composites a surface of `backend` set up with
/// `mode` as premultiplied colour: `PreMultiplied` anywhere, and on Metal
/// also `PostMultiplied`, for the reason [`alpha_mode`] gives.
fn composites_premultiplied(mode: wgpu::CompositeAlphaMode, backend: wgpu::Backend) -> bool {
    use wgpu::CompositeAlphaMode as M;
    mode == M::PreMultiplied || (mode == M::PostMultiplied && backend == wgpu::Backend::Metal)
}

/// The configuration [`Renderer::configure`] gives a surface of `backend`
/// in `format`, composited with `alpha_mode`, at `width` × `height` (each
/// at least 1), and whether each pixel is to be stored as premultiplied
/// sRGB through a view without the sRGB encoding, which an sRGB surface
/// then lists among its view formats.
fn surface_configuration(
    format: wgpu::TextureFormat,
    alpha_mode: wgpu::CompositeAlphaMode,
    backend: wgpu::Backend,
    width: u32,
    height: u32,
) -> (wgpu::SurfaceConfiguration, bool) {
    let premultiplied = composites_premultiplied(alpha_mode, backend) && stores_encoded(format);
    // The view the premultiplied sRGB bytes are written through, which an
    // sRGB surface must list as one it may be viewed as.
    let view_formats = if premultiplied && format.is_srgb() {
        vec![format.remove_srgb_suffix()]
    } else {
        Vec::new()
    };
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        color_space: wgpu::SurfaceColorSpace::Auto,
        width: width.max(1),
        height: height.max(1),
        desired_maximum_frame_latency: 2,
        present_mode: wgpu::PresentMode::AutoVsync,
        alpha_mode,
        view_formats,
    };
    (config, premultiplied)
}

/// The format of a Core Animation layer's drawables that
/// [`Renderer::set_up_layer`] sets up: the first sRGB format a Metal
/// surface lists (wgpu-hal 30, `metal/adapter.rs`, `surface_capabilities`:
/// `Bgra8Unorm`, `Bgra8UnormSrgb`, then wider formats), which is the one
/// [`Renderer::configure`] picks on a Metal surface.
const LAYER_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;

/// The composite alpha modes a Metal surface lists (wgpu-hal 30,
/// `surface_capabilities`).
const METAL_ALPHA_MODES: [wgpu::CompositeAlphaMode; 2] = [
    wgpu::CompositeAlphaMode::Opaque,
    wgpu::CompositeAlphaMode::PostMultiplied,
];

/// The configuration [`Renderer::configure`] gives a Metal surface made on
/// a Core Animation layer when asked for `alpha_mode`, at a size of 1 × 1,
/// and whether its pixels are stored as premultiplied sRGB.
fn layer_configuration(alpha_mode: wgpu::CompositeAlphaMode) -> (wgpu::SurfaceConfiguration, bool) {
    let metal = wgpu::Backend::Metal;
    let alpha_mode = self::alpha_mode(&METAL_ALPHA_MODES, alpha_mode, metal);
    surface_configuration(LAYER_FORMAT, alpha_mode, metal, 1, 1)
}

impl Blit {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("blit"),
            source: wgpu::ShaderSource::Wgsl(BLIT_SHADER.into()),
        });
        let frag = wgpu::ShaderStages::FRAGMENT;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blit"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: frag,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: frag,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("blit"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        // Linear filtering, so a frame of another size than the target is
        // stretched smoothly; at the same size every sample lands on a
        // texel's centre and copies it exactly.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("blit"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            shader,
            layout,
            pipeline_layout,
            sampler,
            pipelines: Vec::new(),
        }
    }

    /// The pipeline that draws onto targets of `format` with the fragment
    /// entry point `entry`, made the first time it is asked for.
    fn pipeline(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        entry: &'static str,
    ) -> &wgpu::RenderPipeline {
        let at = match self
            .pipelines
            .iter()
            .position(|(k, _)| *k == (format, entry))
        {
            Some(at) => at,
            None => {
                let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("blit"),
                    layout: Some(&self.pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &self.shader,
                        entry_point: Some("vs_blit"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &self.shader,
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
                self.pipelines.push(((format, entry), pipeline));
                self.pipelines.len() - 1
            }
        };
        &self.pipelines[at].1
    }

    /// Binds a resolved frame for the blit's entry points to read.
    pub(super) fn group(
        &self,
        device: &wgpu::Device,
        frame: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blit"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(frame),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }
}

/// Records one pass that draws the blit's covering triangle onto `target`.
fn cover(
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::RenderPipeline,
    group: &wgpu::BindGroup,
    target: &wgpu::TextureView,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("blit"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                // The triangle covers every pixel, so the clear never shows.
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..1);
}

impl Renderer {
    /// Starts a renderer on `instance`'s preferred high-performance adapter
    /// among those that can present to `surface`, which must come from the
    /// same instance. The `WGPU_BACKEND` environment variable can pick the
    /// backend when the instance is made from the environment.
    pub fn for_surface(
        instance: &wgpu::Instance,
        surface: &wgpu::Surface<'_>,
    ) -> Result<Self, RenderError> {
        Self::on_instance(instance, Some(surface))
    }

    /// Configures `surface` for this renderer at `width` × `height` pixels
    /// (each at least 1) and returns how. The format is the first sRGB
    /// format the surface offers, else its first, so shading stays in
    /// linear light with the sRGB encoding on write. The composite alpha
    /// mode is `alpha_mode` when the surface supports it, else opaque when
    /// it supports that, else the first mode it lists; except that on
    /// Metal, whose surfaces never offer premultiplied alpha, asking for it
    /// gets [`wgpu::CompositeAlphaMode::PostMultiplied`], which there
    /// composites premultiplied colour (see `alpha_mode`).
    ///
    /// To show frames with a transparent background over what lies behind
    /// the window, ask for [`wgpu::CompositeAlphaMode::PreMultiplied`].
    /// When the surface gets it (or Metal's stand-in) and its format holds
    /// 8-bit sRGB or plain colour, [`Renderer::present`] stores each pixel
    /// as the window system reads premultiplied pixels: the straight colour
    /// encoded to sRGB, then multiplied by alpha (`encode(c)·a`), the bytes
    /// [`Renderer::render_as`] returns with [`Alpha::Premultiplied`]. It
    /// writes them through a view without the sRGB encoding, which this
    /// call adds to an sRGB surface's view formats; the surface's own
    /// format stays sRGB. A floating-point surface keeps linear colour
    /// premultiplied by alpha. Under any other mode the window does not
    /// show through as it should, so draw an opaque background.
    ///
    /// A renderer on a host's device ([`Renderer::from_device`]) has no
    /// adapter to ask what the surface supports, and fails here. A
    /// renderer presenting to several surfaces of one format sets them all
    /// up with the same alpha mode.
    ///
    /// Frames are presented in step with the display's refresh, so
    /// [`Renderer::present`] paces a loop that draws as fast as it can to
    /// the display.
    pub fn configure(
        &self,
        surface: &wgpu::Surface<'_>,
        width: u32,
        height: u32,
        alpha_mode: wgpu::CompositeAlphaMode,
    ) -> Result<SurfaceSetup, RenderError> {
        let adapter = self.adapter.as_ref().ok_or_else(|| {
            RenderError::Surface(
                "a renderer on a host's device has no adapter to present with".to_owned(),
            )
        })?;
        let caps = surface.get_capabilities(adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| {
                RenderError::Surface(format!(
                    "the adapter {} cannot present to it",
                    self.info.name
                ))
            })?;
        let alpha_mode = self::alpha_mode(&caps.alpha_modes, alpha_mode, self.info.backend);
        let (config, premultiplied) =
            surface_configuration(format, alpha_mode, self.info.backend, width, height);
        surface.configure(&self.device, &config);
        self.remember_surface(format, premultiplied);
        Ok(SurfaceSetup { format, alpha_mode })
    }

    /// Sets the renderer up to draw onto the drawables of a `CAMetalLayer`
    /// that the host configures itself, with no wgpu surface, and returns
    /// the configuration [`Renderer::configure`] would give a Metal surface
    /// made on that layer for `alpha_mode`, for the host to apply: format
    /// `Bgra8UnormSrgb`, the first sRGB format a Metal surface lists; the
    /// alpha mode a Metal surface gets for `alpha_mode` (`PostMultiplied`
    /// for premultiplied alpha, see `alpha_mode`); render-attachment usage
    /// only; colour space `Auto`, which is sRGB for that format; a frame
    /// latency of 2; and, under premultiplied alpha, the format without the
    /// sRGB encoding among the view formats, which each drawable's texture
    /// lists when it is wrapped for wgpu. Its width and height are 1: the
    /// host sets the layer's drawable size.
    ///
    /// A frame drawn onto such a drawable's texture with
    /// [`Renderer::draw_onto_surface_texture`] stores the bytes
    /// [`Renderer::present`] stores on that Metal surface. Fails with
    /// [`RenderError::Surface`] on any backend but Metal.
    pub fn set_up_layer(
        &self,
        alpha_mode: wgpu::CompositeAlphaMode,
    ) -> Result<wgpu::SurfaceConfiguration, RenderError> {
        if self.info.backend != wgpu::Backend::Metal {
            return Err(RenderError::Surface(format!(
                "a Core Animation layer is drawn on with Metal, not {}",
                self.info.backend
            )));
        }
        let (config, premultiplied) = layer_configuration(alpha_mode);
        self.remember_surface(config.format, premultiplied);
        Ok(config)
    }

    /// Records whether surfaces of `format` composite premultiplied sRGB
    /// colour, for [`Renderer::present`].
    fn remember_surface(&self, format: wgpu::TextureFormat, premultiplied: bool) {
        let mut surfaces = self
            .premultiplied_surfaces
            .lock()
            .expect("the premultiplied surfaces lock");
        surfaces.retain(|f| *f != format);
        if premultiplied {
            surfaces.push(format);
        }
    }

    /// Draws a scene onto a surface texture and presents it. Draw the
    /// scene at the texture's size: a frame of another size is stretched to
    /// fill it. On a surface [`Renderer::configure`] set up to composite
    /// premultiplied alpha, each pixel is stored as premultiplied sRGB,
    /// `encode(c)·a`, so a frame with a transparent background shows what
    /// lies behind the window where nothing covers it; any other surface
    /// gets the frame as drawn, linear colour premultiplied by alpha and
    /// encoded on write.
    ///
    /// # Panics
    ///
    /// As [`Renderer::render`].
    pub fn present(&self, scene: &Scene<'_>, frame: wgpu::SurfaceTexture) {
        self.draw_onto_surface_texture(scene, &frame.texture);
        self.queue.present(frame);
    }

    /// Draws a scene onto `texture` exactly as [`Renderer::present`] draws
    /// onto a surface texture of its format, and submits it, without
    /// presenting: for a layer's drawable that the host presents itself
    /// ([`Renderer::set_up_layer`]). The texture must allow rendering to it
    /// and, where the setup lists one, be viewable in the format without
    /// the sRGB encoding.
    ///
    /// # Panics
    ///
    /// As [`Renderer::render`].
    pub fn draw_onto_surface_texture(&self, scene: &Scene<'_>, texture: &wgpu::Texture) {
        let premultiplied = self.premultiplied_surface(texture.format());
        self.draw_onto(scene, texture, premultiplied);
    }

    /// Whether [`Renderer::configure`] last set up surfaces of `format` to
    /// composite premultiplied sRGB colour.
    fn premultiplied_surface(&self, format: wgpu::TextureFormat) -> bool {
        self.premultiplied_surfaces
            .lock()
            .expect("the premultiplied surfaces lock")
            .contains(&format)
    }

    /// Draws a scene into the offscreen targets, then onto `target`, which
    /// must allow rendering to it, in one command buffer, and submits it.
    /// With `premultiplied` each pixel is written as premultiplied sRGB
    /// through a view of `target` without the sRGB encoding, which an sRGB
    /// target must list among its view formats.
    fn draw_onto(&self, scene: &Scene<'_>, target: &wgpu::Texture, premultiplied: bool) {
        let format = target.format();
        let (format, entry) = if premultiplied && stores_encoded(format) {
            (format.remove_srgb_suffix(), "fs_surface_premultiplied")
        } else if takes_linear(format) {
            (format, "fs_linear")
        } else {
            (format, "fs_encode")
        };
        let view = target.create_view(&wgpu::TextureViewDescriptor {
            format: Some(format),
            ..Default::default()
        });
        let guard = self.submit_then(scene, Purpose::Shown, |encoder, targets| {
            let mut blit = self.blit.lock().expect("the blit lock");
            let blit = blit.get_or_insert_with(|| Blit::new(&self.device));
            targets.make_resolved_group(&self.device, blit);
            let group = targets.resolved_group.as_ref().expect("made above");
            let pipeline = blit.pipeline(&self.device, format, entry);
            cover(encoder, pipeline, group, &view);
        });
        drop(guard);
    }

    /// Draws a scene into `texture`, a texture the host made on this
    /// renderer's device, and submits the frame on the renderer's queue. It
    /// returns without waiting for the GPU and reads nothing back: the
    /// frame is in the texture once the GPU has drawn it, before any later
    /// work the host submits on the same queue runs.
    ///
    /// The texture is 2D, single-sampled, one layer of the scene's size,
    /// with [`wgpu::TextureUsages::RENDER_ATTACHMENT`], in one of
    /// [`HOST_TEXTURE_FORMATS`]; its first mip level is drawn. Each pixel is
    /// stored as the same frame read back with [`Alpha::Premultiplied`]
    /// holds it: under a transparent background premultiplied sRGB,
    /// `encode(c)·a`, and under an opaque one the opaque frame, so a frame
    /// read back and a frame drawn here have the same bytes. Each is
    /// written through the texture's own view, so the host lists no extra
    /// view formats: a plain format takes the bytes as they are, and an
    /// sRGB one is given the linear value its encoding on write turns into
    /// exactly those bytes. BGRA formats hold the same colours in their
    /// own channel order.
    ///
    /// Frames drawn here are timed as presented frames are
    /// ([`Renderer::take_frame_times`]), and make no read-back buffer.
    ///
    /// # Panics
    ///
    /// As [`Renderer::render`]; and when the texture's format is not one of
    /// [`HOST_TEXTURE_FORMATS`] or its size is not the scene's. A texture
    /// without the usage, of another dimension or sample count, or from
    /// another device fails wgpu's validation, which the device's error
    /// handler reports.
    pub fn render_into(&self, scene: &Scene<'_>, texture: &wgpu::Texture) {
        let format = texture.format();
        assert!(
            HOST_TEXTURE_FORMATS.contains(&format),
            "a host's texture in {format:?}, not one of {HOST_TEXTURE_FORMATS:?}"
        );
        assert_eq!(
            (texture.width(), texture.height()),
            (scene.width, scene.height),
            "a host's texture of the scene's size"
        );
        // Each pixel reads the one frame pixel at its own place, as the
        // read-back's alpha pass does, so both store the same values.
        let entry = if format.is_srgb() {
            "fs_premultiplied_srgb"
        } else {
            "fs_premultiplied"
        };
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("host texture"),
            dimension: Some(wgpu::TextureViewDimension::D2),
            base_mip_level: 0,
            mip_level_count: Some(1),
            base_array_layer: 0,
            array_layer_count: Some(1),
            ..Default::default()
        });
        let guard = self.submit_then(scene, Purpose::Shown, |encoder, targets| {
            let mut blit = self.blit.lock().expect("the blit lock");
            let blit = blit.get_or_insert_with(|| Blit::new(&self.device));
            targets.make_resolved_group(&self.device, blit);
            let group = targets.resolved_group.as_ref().expect("made above");
            let pipeline = blit.pipeline(&self.device, format, entry);
            cover(encoder, pipeline, group, &view);
        });
        drop(guard);
    }

    /// Records the pass that converts a resolved frame drawn over a
    /// transparent background into `image`, a plain RGBA8 target, with its
    /// colour straight or premultiplied as `alpha` says. `frame` binds the
    /// resolved frame ([`Blit::group`]).
    pub(super) fn alpha_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        blit: &mut Blit,
        frame: &wgpu::BindGroup,
        image: &wgpu::TextureView,
        alpha: Alpha,
    ) {
        let entry = match alpha {
            Alpha::Premultiplied => "fs_premultiplied",
            Alpha::Straight => "fs_straight",
        };
        let pipeline = blit.pipeline(&self.device, IMAGE_FORMAT, entry);
        cover(encoder, pipeline, frame, image);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use avatar_3d::motion::Actor;
    use avatar_3d::robot::build;
    use avatar_small_robots::{Mood, Rgb, GENOME_LEN};

    use super::*;
    use crate::gpu::readback_bytes;
    use crate::view::View;
    use crate::{Background, Item};

    /// `result`'s value. A failure panics with `what`, the error and, once
    /// the renderer's device is lost, why it was lost.
    fn ok<T>(renderer: &Renderer, result: Result<T, RenderError>, what: &str) -> T {
        result.unwrap_or_else(|error| match renderer.device_lost_reason() {
            Some(reason) => panic!("{what}: {error}; the device was lost: {reason}"),
            None => panic!("{what}: {error}"),
        })
    }

    /// Reads a 4-byte-per-pixel texture back, rows top first.
    fn read(renderer: &Renderer, texture: &wgpu::Texture) -> Vec<u8> {
        let (width, height) = (texture.width(), texture.height());
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let row = (4 * width).div_ceil(align) * align;
        let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test readback"),
            size: u64::from(row * height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = renderer.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            texture.size(),
        );
        renderer.queue.submit([encoder.finish()]);
        let (tx, rx) = mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        ok(renderer, renderer.wait_idle(), "the GPU finishes");
        rx.recv().expect("the map").expect("the buffer maps");
        let data = buffer
            .slice(..)
            .get_mapped_range()
            .expect("the mapped bytes");
        data.chunks(row as usize)
            .flat_map(|r| r[..4 * width as usize].to_vec())
            .collect()
    }

    /// The formats a window's surface may take: sRGB or not, in RGBA or
    /// BGRA order.
    const WINDOW_FORMATS: [wgpu::TextureFormat; 4] = [
        wgpu::TextureFormat::Rgba8UnormSrgb,
        wgpu::TextureFormat::Bgra8UnormSrgb,
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Bgra8Unorm,
    ];

    /// Draws a scene onto a window-like target of `format` at the scene's
    /// size and reads the target back, in RGBA order.
    fn shown(renderer: &Renderer, scene: &Scene<'_>, format: wgpu::TextureFormat) -> Vec<u8> {
        shown_on(renderer, scene, format, &[])
    }

    /// As [`shown`], on a target that may also be viewed as `view_formats`,
    /// as a surface is, and drawn as [`Renderer::present`] draws onto a
    /// surface of `format`.
    fn shown_on(
        renderer: &Renderer,
        scene: &Scene<'_>,
        format: wgpu::TextureFormat,
        view_formats: &[wgpu::TextureFormat],
    ) -> Vec<u8> {
        let target = renderer.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("window stand-in"),
            size: wgpu::Extent3d {
                width: scene.width,
                height: scene.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats,
        });
        renderer.draw_onto(scene, &target, renderer.premultiplied_surface(format));
        let mut shown = read(renderer, &target);
        if matches!(
            format,
            wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Bgra8Unorm
        ) {
            for p in shown.chunks_mut(4) {
                p.swap(0, 2);
            }
        }
        shown
    }

    /// The largest difference of any channel between two pixel buffers.
    fn worst(a: &[u8], b: &[u8]) -> Option<u8> {
        assert_eq!(a.len(), b.len());
        a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max()
    }

    /// Drawn onto a window-like target, sRGB or not, in RGBA or BGRA order,
    /// a frame matches the same frame read back, within the rounding of
    /// one decode and encode.
    #[test]
    #[ignore = "needs a GPU adapter"]
    fn a_frame_drawn_onto_a_target_matches_the_frame_read_back() {
        let renderer = Renderer::new().expect("a GPU adapter and device");
        let robot = build(&[0x5a; GENOME_LEN]);
        let gpu = renderer.upload(&robot);
        let pose = Actor::new(&robot, Mood::Happy).evaluate(0.0);
        let (width, height) = (160, 120);
        let items = [Item {
            robot: &robot,
            gpu: &gpu,
            pose: &pose,
            offset: [0.0; 3],
            knit_detail_px: 0.0,
        }];
        let scene = Scene {
            view: View::from(&robot.camera()).with_aspect(f64::from(width) / f64::from(height)),
            width,
            height,
            background: Background::Opaque(Rgb {
                r: 0x20,
                g: 0x90,
                b: 0xe0,
            }),
            shadows: true,
            items: &items,
        };
        let image = ok(&renderer, renderer.render(&scene), "the frame reads back");
        for format in WINDOW_FORMATS {
            let worst = worst(&image.pixels, &shown(&renderer, &scene, format));
            assert!(
                worst.is_some_and(|w| w <= 1),
                "{format:?}: a channel differs by {worst:?}"
            );
        }
    }

    /// Frames drawn onto window-like targets one after another, at one
    /// size, then another, then the first again, each in a new pose, each
    /// match the same frame read back: every frame's own per-frame data
    /// reaches the GPU, and the copy onto the window reads the frame
    /// targets of the frame's own size.
    #[test]
    #[ignore = "needs a GPU adapter"]
    fn frames_drawn_onto_targets_across_a_resize_each_match_their_read_back() {
        let renderer = Renderer::new().expect("a GPU adapter and device");
        let robot = build(&[0x5a; GENOME_LEN]);
        let gpu = renderer.upload(&robot);
        let actor = Actor::new(&robot, Mood::Happy);
        let format = wgpu::TextureFormat::Bgra8UnormSrgb;
        let mut last: Option<Vec<u8>> = None;
        for (i, (width, height)) in [(160, 120), (96, 140), (160, 120)].into_iter().enumerate() {
            let pose = actor.evaluate(0.7 * i as f64);
            let items = [Item {
                robot: &robot,
                gpu: &gpu,
                pose: &pose,
                offset: [0.0; 3],
                knit_detail_px: 0.0,
            }];
            let scene = Scene {
                view: View::from(&robot.camera()).with_aspect(f64::from(width) / f64::from(height)),
                width,
                height,
                background: Background::Opaque(Rgb {
                    r: 0x20,
                    g: 0x90,
                    b: 0xe0,
                }),
                shadows: true,
                items: &items,
            };
            let shown = shown(&renderer, &scene, format);
            let image = ok(&renderer, renderer.render(&scene), "the frame reads back");
            let worst = worst(&image.pixels, &shown);
            assert!(
                worst.is_some_and(|w| w <= 1),
                "frame {i}, {width} x {height}: a channel differs by {worst:?}"
            );
            // Each pose is drawn as itself, not as the frame before.
            assert_ne!(last.as_ref(), Some(&shown), "frame {i} repeats the last");
            last = Some(shown);
        }
    }

    /// A frame drawn onto a window is never read back, so it makes no
    /// read-back buffer; the first frame read back at that size makes one
    /// of [`readback_bytes`], and it stays for later frames shown.
    #[test]
    #[ignore = "needs a GPU adapter"]
    fn only_a_frame_read_back_makes_the_read_back_buffer() {
        let renderer = Renderer::new().expect("a GPU adapter and device");
        let robot = build(&[0x5a; GENOME_LEN]);
        let gpu = renderer.upload(&robot);
        let pose = Actor::new(&robot, Mood::Happy).evaluate(0.0);
        let (width, height) = (160, 120);
        let items = [Item {
            robot: &robot,
            gpu: &gpu,
            pose: &pose,
            offset: [0.0; 3],
            knit_detail_px: 0.0,
        }];
        let scene = Scene {
            view: View::from(&robot.camera()).with_aspect(f64::from(width) / f64::from(height)),
            width,
            height,
            background: Background::Transparent,
            shadows: true,
            items: &items,
        };
        // The read-back buffer's size, if the frame targets hold one.
        let readback = || {
            let guard = renderer.targets.lock().expect("the frame targets lock");
            let targets = guard.as_ref().expect("frame targets");
            targets.readback.as_ref().map(wgpu::Buffer::size)
        };
        let format = wgpu::TextureFormat::Bgra8UnormSrgb;
        shown(&renderer, &scene, format);
        assert_eq!(readback(), None, "a frame shown makes no read-back buffer");
        ok(&renderer, renderer.render(&scene), "the frame reads back");
        assert_eq!(readback(), Some(readback_bytes(width, height)));
        shown(&renderer, &scene, format);
        assert_eq!(readback(), Some(readback_bytes(width, height)));
    }

    /// A frame with a transparent background reaches a window-like target
    /// that is not set up to composite premultiplied alpha with its alpha
    /// unchanged and its colour still premultiplied, as the frame target
    /// holds it: within the rounding of one decode and encode of the
    /// frame's own pixels, in any of the formats.
    #[test]
    #[ignore = "needs a GPU adapter"]
    fn a_transparent_frame_reaches_a_target_with_its_alpha() {
        let renderer = Renderer::new().expect("a GPU adapter and device");
        let robot = build(&[0x5a; GENOME_LEN]);
        let gpu = renderer.upload(&robot);
        let pose = Actor::new(&robot, Mood::Happy).evaluate(0.0);
        let (width, height) = (160, 120);
        let items = [Item {
            robot: &robot,
            gpu: &gpu,
            pose: &pose,
            offset: [0.0; 3],
            knit_detail_px: 0.0,
        }];
        let scene = Scene {
            view: View::from(&robot.camera()).with_aspect(f64::from(width) / f64::from(height)),
            width,
            height,
            background: Background::Transparent,
            shadows: true,
            items: &items,
        };
        for format in WINDOW_FORMATS {
            let shown = shown(&renderer, &scene, format);
            // The frame as drawn, from the targets the draw just used.
            let drawn = {
                let guard = renderer.targets.lock().expect("the frame targets lock");
                read(&renderer, &guard.as_ref().expect("frame targets").resolve)
            };
            let alphas: Vec<u8> = drawn.chunks(4).map(|p| p[3]).collect();
            assert!(
                alphas.contains(&0)
                    && alphas.contains(&255)
                    && alphas.iter().any(|a| (1..255).contains(a)),
                "the frame has clear, covered and partly covered pixels"
            );
            let worst = worst(&drawn, &shown);
            assert!(
                worst.is_some_and(|w| w <= 1),
                "{format:?}: a channel differs by {worst:?}"
            );
        }
    }

    /// A frame with a transparent background presented to a surface set up
    /// to composite premultiplied alpha, as a phone's layer is
    /// (`Bgra8UnormSrgb`, viewable without its sRGB encoding), stores the
    /// bytes the same frame reads back with [`Alpha::Premultiplied`],
    /// `encode(c)·a`, within one level; so do the other window formats.
    #[test]
    #[ignore = "needs a GPU adapter"]
    fn a_premultiplied_surface_stores_what_a_premultiplied_read_back_returns() {
        let renderer = Renderer::new().expect("a GPU adapter and device");
        let robot = build(&[0x5a; GENOME_LEN]);
        let gpu = renderer.upload(&robot);
        let pose = Actor::new(&robot, Mood::Happy).evaluate(0.0);
        let (width, height) = (160, 120);
        let items = [Item {
            robot: &robot,
            gpu: &gpu,
            pose: &pose,
            offset: [0.0; 3],
            knit_detail_px: 0.0,
        }];
        let scene = Scene {
            view: View::from(&robot.camera()).with_aspect(f64::from(width) / f64::from(height)),
            width,
            height,
            background: Background::Transparent,
            shadows: true,
            items: &items,
        };
        let image = ok(
            &renderer,
            renderer.render_as(&scene, Alpha::Premultiplied),
            "the frame reads back",
        );
        let partly = image
            .pixels
            .chunks(4)
            .filter(|p| (1..255).contains(&p[3]))
            .count();
        assert!(partly > 100, "the frame has partly covered pixels");
        for format in WINDOW_FORMATS {
            // As `configure` sets up a surface that gets premultiplied
            // alpha.
            renderer.remember_surface(format, stores_encoded(format));
            let view_formats = if format.is_srgb() {
                vec![format.remove_srgb_suffix()]
            } else {
                Vec::new()
            };
            let shown = shown_on(&renderer, &scene, format, &view_formats);
            let worst = worst(&image.pixels, &shown);
            assert!(
                worst.is_some_and(|w| w <= 1),
                "{format:?}: a channel differs by {worst:?}"
            );
        }
    }

    /// The surface gets the composite alpha mode asked for when it supports
    /// it, else opaque, else whatever it supports first.
    #[test]
    fn the_composite_alpha_mode_falls_back_to_opaque_then_the_first_listed() {
        use wgpu::Backend as B;
        use wgpu::CompositeAlphaMode as M;
        // On every backend but Metal, which these lists do not depend on.
        for backend in [B::Vulkan, B::Dx12, B::Gl, B::BrowserWebGpu, B::Noop] {
            assert_eq!(
                alpha_mode(&[M::Opaque, M::PreMultiplied], M::PreMultiplied, backend),
                M::PreMultiplied
            );
            assert_eq!(
                alpha_mode(&[M::Opaque, M::PreMultiplied], M::Opaque, backend),
                M::Opaque
            );
            assert_eq!(
                alpha_mode(&[M::PostMultiplied, M::Opaque], M::PreMultiplied, backend),
                M::Opaque,
                "{backend:?}: straight-colour compositing never takes premultiplied pixels"
            );
            assert_eq!(
                alpha_mode(&[M::Inherit], M::PreMultiplied, backend),
                M::Inherit
            );
            assert_eq!(
                alpha_mode(&[M::Inherit, M::Opaque], M::Auto, backend),
                M::Opaque,
                "Auto is never listed, so it gets the fallback"
            );
            assert_eq!(alpha_mode(&[], M::PreMultiplied, backend), M::Auto);
            assert!(composites_premultiplied(M::PreMultiplied, backend));
            assert!(!composites_premultiplied(M::PostMultiplied, backend));
            assert!(!composites_premultiplied(M::Opaque, backend));
        }
    }

    /// A Metal surface offers opaque and `PostMultiplied` only (wgpu-hal
    /// 30). Asking it for premultiplied alpha gets `PostMultiplied`, which
    /// there leaves the layer not opaque for Core Animation to composite
    /// premultiplied colour; asking for opaque still gets opaque.
    #[test]
    fn a_metal_surface_composites_premultiplied_colour_through_post_multiplied() {
        use wgpu::Backend as B;
        use wgpu::CompositeAlphaMode as M;
        let metal = [M::Opaque, M::PostMultiplied];
        assert_eq!(
            alpha_mode(&metal, M::PreMultiplied, B::Metal),
            M::PostMultiplied
        );
        assert_eq!(alpha_mode(&metal, M::Opaque, B::Metal), M::Opaque);
        assert!(composites_premultiplied(M::PostMultiplied, B::Metal));
        assert!(composites_premultiplied(M::PreMultiplied, B::Metal));
        assert!(!composites_premultiplied(M::Opaque, B::Metal));
        // Should a Metal surface ever offer premultiplied alpha itself, that
        // is taken first.
        assert_eq!(
            alpha_mode(
                &[M::Opaque, M::PostMultiplied, M::PreMultiplied],
                M::PreMultiplied,
                B::Metal
            ),
            M::PreMultiplied
        );
    }

    /// A layer the host configures is set up as [`Renderer::configure`]
    /// sets up a Metal surface: the first sRGB format a Metal surface lists,
    /// `PostMultiplied` for premultiplied alpha (opaque for opaque), render
    /// attachment usage only, an `Auto` colour space, a frame latency of 2,
    /// and under premultiplied alpha the format without the sRGB encoding
    /// among its view formats, the view its pixels are written through.
    #[test]
    fn a_layer_is_set_up_as_configure_sets_up_a_metal_surface() {
        use wgpu::CompositeAlphaMode as M;
        use wgpu::TextureFormat as F;
        // A Metal surface's formats, in the order wgpu-hal 30 lists them.
        let metal_formats = [F::Bgra8Unorm, F::Bgra8UnormSrgb, F::Rgba16Float];
        let first_srgb = metal_formats.into_iter().find(|f| f.is_srgb());
        for (wanted, mode, premultiplied, view_formats) in [
            (
                M::PreMultiplied,
                M::PostMultiplied,
                true,
                vec![F::Bgra8Unorm],
            ),
            (M::Opaque, M::Opaque, false, vec![]),
        ] {
            let (config, stored) = layer_configuration(wanted);
            assert_eq!(Some(config.format), first_srgb);
            assert_eq!(config.alpha_mode, mode, "{wanted:?}");
            assert_eq!(stored, premultiplied, "{wanted:?}");
            assert_eq!(config.view_formats, view_formats, "{wanted:?}");
            assert_eq!(config.usage, wgpu::TextureUsages::RENDER_ATTACHMENT);
            assert_eq!(config.color_space, wgpu::SurfaceColorSpace::Auto);
            assert_eq!(config.desired_maximum_frame_latency, 2);
            assert_eq!(config.present_mode, wgpu::PresentMode::AutoVsync);
            // What `configure` itself gives that Metal surface.
            let mode = alpha_mode(&METAL_ALPHA_MODES, wanted, wgpu::Backend::Metal);
            let (surface, surface_stored) =
                surface_configuration(config.format, mode, wgpu::Backend::Metal, 1, 1);
            assert_eq!((config, stored), (surface, surface_stored));
        }
    }
}
