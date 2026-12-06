//! A stage on a `CAMetalLayer` with no window, on macOS, set up as a host
//! sets its layer up: the stage sets no property of the layer, opens no
//! Core Animation transaction on its render thread, and draws the frames
//! a stage drawing into a host's texture draws.
//!
//! Each test needs a Metal GPU, so each is ignored by default: run them on
//! a Mac with `--ignored`.

use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::mpsc;
use std::thread;

use avatar_3d_wgpu::Background;
use avatar_small_robots::Rgb;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_core_foundation::{CFRunLoop, CGSize};
use objc2_metal::{MTLDevice, MTLPixelFormat, MTLTexture, MTLTextureType};
use objc2_quartz_core::CAMetalLayer;
use wgpu::hal::api::Metal;

use super::PRESENTED;
use crate::{
    BuildMode, CreatureSpec, Event, LayerSettings, RenderStatus, Stage, StageOptions, StageView,
    WgpuRenderer,
};

/// The frame's size in device pixels.
const WIDTH: u32 = 160;
const HEIGHT: u32 = 120;

/// One frame at 60 Hz.
const TICK: f64 = 1.0 / 60.0;

/// The two backgrounds a layer is drawn over.
const BACKGROUNDS: [Background; 2] = [
    Background::Transparent,
    Background::Opaque(Rgb {
        r: 0x20,
        g: 0x90,
        b: 0xe0,
    }),
];

/// A small robot whose genome is `byte` repeated.
fn robot(key: &str, byte: u8) -> CreatureSpec {
    CreatureSpec::small_robot(key, vec![byte; avatar_small_robots::GENOME_LEN])
}

/// A stage on `layer` over `background`, building inline so two stages
/// given the same calls draw the same frames, showing robot `a` alone.
fn layer_stage(layer: &CAMetalLayer, background: Background) -> Stage<WgpuRenderer> {
    let layer = NonNull::from(layer).cast::<c_void>();
    // SAFETY: a live layer, which the stage retains.
    let renderer = unsafe { WgpuRenderer::with_layer(layer, background) }
        .expect("a Metal device that can draw on the layer");
    staged(renderer)
}

/// A stage over `renderer`, building inline, showing robot `a` alone.
fn staged(renderer: WgpuRenderer) -> Stage<WgpuRenderer> {
    let options = StageOptions {
        build: BuildMode::Inline,
        build_threads: 1,
    };
    let stage = Stage::new(renderer, WIDTH, HEIGHT, 1.0, options).expect("a valid scale");
    stage.set_creatures(&[robot("a", 0x5a)]);
    stage.set_view(StageView::Stage {
        key: "a".to_owned(),
    });
    stage
}

/// Sets `settings` on `layer` as a host does on its main thread, with the
/// drawable size of the frame, and `framebuffer_only` in place of the
/// setting's own when given.
fn apply(layer: &CAMetalLayer, settings: &LayerSettings, framebuffer_only: Option<bool>) {
    assert!(!settings.device.is_null());
    assert!(settings.colorspace.is_null(), "nil for sRGB");
    // SAFETY: an `id<MTLDevice>` the stage holds while it lives.
    let device = unsafe { &*settings.device.cast::<ProtocolObject<dyn MTLDevice>>() };
    layer.setDevice(Some(device));
    layer.setPixelFormat(MTLPixelFormat(settings.pixel_format as usize));
    layer.setOpaque(settings.opaque);
    layer.setFramebufferOnly(framebuffer_only.unwrap_or(settings.framebuffer_only));
    layer.setMaximumDrawableCount(settings.maximum_drawable_count as usize);
    layer.setAllowsNextDrawableTimeout(settings.allows_next_drawable_timeout);
    layer.setColorspace(None);
    layer.setDrawableSize(CGSize::new(f64::from(WIDTH), f64::from(HEIGHT)));
    layer.setContentsScale(1.0);
}

/// Every property of a layer that wgpu's Metal surface sets, and others a
/// host's view or Core Animation could change, as read back.
#[derive(Debug, PartialEq)]
struct Properties {
    device: *const c_void,
    pixel_format: usize,
    opaque: bool,
    framebuffer_only: bool,
    maximum_drawable_count: usize,
    allows_next_drawable_timeout: bool,
    colorspace: *const c_void,
    drawable_size: (f64, f64),
    contents_scale: f64,
    presents_with_transaction: bool,
    wants_extended_dynamic_range_content: bool,
    display_sync_enabled: bool,
    bounds: (f64, f64, f64, f64),
    opacity: f32,
    hidden: bool,
}

fn properties(layer: &CAMetalLayer) -> Properties {
    let size = layer.drawableSize();
    let bounds = layer.bounds();
    Properties {
        device: layer
            .device()
            .map_or(ptr::null(), |d| Retained::as_ptr(&d).cast()),
        pixel_format: layer.pixelFormat().0,
        opaque: layer.isOpaque(),
        framebuffer_only: layer.framebufferOnly(),
        maximum_drawable_count: layer.maximumDrawableCount(),
        allows_next_drawable_timeout: layer.allowsNextDrawableTimeout(),
        colorspace: layer
            .colorspace()
            .map_or(ptr::null(), |c| Retained::as_ptr(&c).cast()),
        drawable_size: (size.width, size.height),
        contents_scale: layer.contentsScale(),
        presents_with_transaction: layer.presentsWithTransaction(),
        wants_extended_dynamic_range_content: layer.wantsExtendedDynamicRangeContent(),
        display_sync_enabled: layer.displaySyncEnabled(),
        bounds: (
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.width,
            bounds.size.height,
        ),
        opacity: layer.opacity(),
        hidden: layer.isHidden(),
    }
}

/// The description of this thread's run loop, which names the observers
/// on it: an implicit Core Animation transaction adds one that commits it.
fn run_loop() -> String {
    let run_loop = CFRunLoop::current().expect("this thread's run loop");
    format!("{run_loop:?}")
}

/// Whether `description`, a run loop's, holds Core Animation's observer
/// that commits a transaction when the run loop next waits or exits.
fn commits_a_transaction(description: &str) -> bool {
    description.contains("CA11Transaction") || description.contains("CA::Transaction")
}

/// Renders frames on `stage` from `*t` until robot `a` is ready and then
/// `more` frames, a tick apart, each of which must present; how many did.
fn present_frames(stage: &Stage<WgpuRenderer>, t: &mut f64, more: usize) -> usize {
    let mut presented = 0;
    let mut ready = false;
    let mut after = 0;
    for _ in 0..2000 {
        *t += TICK;
        match stage.render_to_surface(*t) {
            Ok(()) => presented += 1,
            // A layer outside a window may give no drawable at times.
            Err(RenderStatus::SurfaceLost) => continue,
            Err(status) => panic!("the frame presents: {status:?}"),
        }
        ready |= stage
            .events()
            .iter()
            .any(|e| matches!(e, Event::Ready { key, .. } if key == "a"));
        if ready {
            after += 1;
            if after > more {
                return presented;
            }
        }
    }
    panic!("robot a not ready within 2000 frames");
}

/// The stage reads no property of the layer as set and changes none: not
/// when it is made, nor across frames that draw a robot, nor when it is
/// dropped. Its settings are those a Metal surface on the layer gets
/// from wgpu. The frames run on a thread of their own, whose run loop holds
/// no Core Animation transaction afterwards; a thread that sets one layer
/// property does hold one, so the check can see one.
#[test]
#[ignore = "needs a Metal GPU; run on a Mac with --ignored"]
fn a_layer_stage_sets_no_property_of_its_layer_and_opens_no_transaction() {
    // The check's control: setting a property opens a transaction that
    // the thread's run loop is to commit.
    let control = thread::spawn(|| {
        let before = run_loop();
        let other = CAMetalLayer::new();
        other.setOpaque(true);
        (
            commits_a_transaction(&before),
            commits_a_transaction(&run_loop()),
        )
    })
    .join()
    .expect("the control thread");
    assert_eq!(
        control,
        (false, true),
        "a property set off the main thread shows on the run loop"
    );

    for background in BACKGROUNDS {
        let layer = CAMetalLayer::new();
        let fresh = properties(&layer);
        let stage = layer_stage(&layer, background);
        assert_eq!(properties(&layer), fresh, "made without setting anything");
        let settings = stage.layer_settings().expect("a layer stage's settings");
        println!("{background:?}: {settings:?}");
        assert_eq!(
            settings.pixel_format,
            MTLPixelFormat::BGRA8Unorm_sRGB.0 as u64
        );
        assert_eq!(settings.opaque, background != Background::Transparent);
        assert!(settings.framebuffer_only);
        assert_eq!(settings.maximum_drawable_count, 3);
        assert!(!settings.allows_next_drawable_timeout);
        assert!(settings.colorspace.is_null());

        apply(&layer, &settings, None);
        let set = properties(&layer);
        assert_eq!(set.device, settings.device.cast_const());
        let (presented, transaction) = thread::scope(|s| {
            s.spawn(|| {
                let mut t = 10.0;
                let presented = present_frames(&stage, &mut t, 30);
                (presented, commits_a_transaction(&run_loop()))
            })
            .join()
            .expect("the render thread")
        });
        println!("{background:?}: {presented} frames presented");
        assert!(presented > 30);
        assert!(
            !transaction,
            "the render thread's run loop holds no Core Animation transaction"
        );
        assert_eq!(properties(&layer), set, "frames set nothing");
        drop(stage);
        assert_eq!(properties(&layer), set, "dropping the stage sets nothing");
    }
}

/// A layer whose pixel format is not the one the settings give makes a
/// render call return `LayerSettings` and draw nothing, and once the host
/// sets it the frames present.
#[test]
#[ignore = "needs a Metal GPU; run on a Mac with --ignored"]
fn a_drawable_unlike_the_settings_reports_layer_settings() {
    let layer = CAMetalLayer::new();
    let stage = layer_stage(&layer, Background::Transparent);
    let settings = stage.layer_settings().expect("a layer stage's settings");
    apply(&layer, &settings, None);
    layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
    let mut t = 10.0;
    for _ in 0..3 {
        t += TICK;
        assert_eq!(stage.render_to_surface(t), Err(RenderStatus::LayerSettings));
    }
    assert_eq!(stage.frame_stats().acquire.count, 0, "no frame presented");
    apply(&layer, &settings, None);
    assert!(present_frames(&stage, &mut t, 2) > 0);
}

/// After a lost device the stage draws with a new one. Its settings name
/// that device; while the layer's own is another, render calls return
/// `LayerSettings`, and once the host sets them again the frames present.
#[test]
#[ignore = "needs a Metal GPU; run on a Mac with --ignored"]
fn a_layer_stage_recovers_from_a_lost_device() {
    let layer = CAMetalLayer::new();
    let renderer = {
        let layer = NonNull::from(&*layer).cast::<c_void>();
        // SAFETY: a live layer, which the stage retains.
        unsafe { WgpuRenderer::with_layer(layer, Background::Transparent) }
            .expect("a Metal device that can draw on the layer")
    };
    let loss = renderer.device_loss();
    let stage = staged(renderer);
    let before = stage.layer_settings().expect("a layer stage's settings");
    apply(&layer, &before, None);
    let mut t = 10.0;
    present_frames(&stage, &mut t, 2);

    loss.before_begin();
    t += TICK;
    assert_eq!(stage.render_to_surface(t), Err(RenderStatus::DeviceLost));
    let set = properties(&layer);
    let mut statuses = Vec::new();
    let mut presented = 0;
    for _ in 0..600 {
        t += TICK;
        let status = stage.render_to_surface(t);
        if status == Err(RenderStatus::LayerSettings) {
            assert_eq!(properties(&layer), set, "the stage set nothing");
            // As the host does on its main thread.
            apply(&layer, &stage.layer_settings().expect("settings"), None);
        }
        presented += usize::from(status.is_ok());
        statuses.push(status);
        if presented == 10 {
            break;
        }
    }
    let after = stage.layer_settings().expect("a layer stage's settings");
    println!(
        "device before the loss {:?}, after {:?}; statuses {:?}",
        before.device,
        after.device,
        &statuses[..statuses.len().min(5)]
    );
    assert_eq!(presented, 10, "{statuses:?}");
    assert_eq!(
        statuses.contains(&Err(RenderStatus::LayerSettings)),
        after.device != before.device,
        "only a device the layer does not have is reported"
    );
}

/// Copies a texture of four bytes a pixel out, rows top first, tightly
/// packed, in RGBA order, and waits for it.
fn read_texture(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> Vec<u8> {
    let (width, height) = (texture.width(), texture.height());
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let row = (4 * width).div_ceil(align) * align;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test read-back"),
        size: u64::from(row * height),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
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
    queue.submit([encoder.finish()]);
    let (tx, rx) = mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("the GPU finishes");
    rx.recv().expect("the map").expect("the buffer maps");
    let mut pixels: Vec<u8> = {
        let data = buffer
            .slice(..)
            .get_mapped_range()
            .expect("the mapped bytes");
        data.chunks(row as usize)
            .flat_map(|r| r[..4 * width as usize].to_vec())
            .collect()
    };
    if matches!(
        texture.format(),
        wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Bgra8Unorm
    ) {
        for p in pixels.chunks_mut(4) {
            p.swap(0, 2);
        }
    }
    pixels
}

/// The texture of the drawable presented last on this thread, wrapped for
/// `device` so it can be copied out: the test's layer is set up without
/// `framebufferOnly`, which a copy needs, and its drawables allow it.
fn presented(device: &wgpu::Device) -> wgpu::Texture {
    let raw = PRESENTED
        .take()
        .expect("a drawable was presented on this thread");
    let (width, height) = (raw.width() as u32, raw.height() as u32);
    // SAFETY: a 2D, single-sampled, one-layer, one-level drawable texture
    // of this size and format from this device, not framebuffer-only, and
    // drawn and presented already.
    unsafe {
        let hal = wgpu::hal::metal::Device::texture_from_raw(
            raw,
            wgpu::TextureFormat::Bgra8UnormSrgb,
            MTLTextureType::Type2D,
            1,
            1,
            wgpu::hal::CopyExtent {
                width,
                height,
                depth: 1,
            },
            None,
        );
        device.create_texture_from_hal::<Metal>(
            hal,
            &wgpu::TextureDescriptor {
                label: Some("presented drawable"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Bgra8UnormSrgb,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            },
            wgpu::TextureUses::COLOR_TARGET,
        )
    }
}

/// A frame presented on the layer holds, byte for byte, the frame a stage
/// drawing into a host's `Bgra8UnormSrgb` texture draws of the same scene
/// at the same time on the same device, over a transparent background
/// (premultiplied sRGB) and an opaque one. The layer is set up from its
/// settings except that it is not framebuffer-only, so the test can copy
/// its drawable out.
#[test]
#[ignore = "needs a Metal GPU; run on a Mac with --ignored"]
fn a_layer_frame_is_the_host_texture_frame() {
    for background in BACKGROUNDS {
        let layer = CAMetalLayer::new();
        let renderer = {
            let layer = NonNull::from(&*layer).cast::<c_void>();
            // SAFETY: a live layer, which the stage retains.
            unsafe { WgpuRenderer::with_layer(layer, background) }
                .expect("a Metal device that can draw on the layer")
        };
        let device = renderer.gpu.device().clone();
        let queue = renderer.gpu.queue().clone();
        let on_layer = staged(renderer);
        apply(
            &layer,
            &on_layer.layer_settings().expect("settings"),
            Some(false),
        );
        let format = wgpu::TextureFormat::Bgra8UnormSrgb;
        let into_texture = staged(
            WgpuRenderer::texture_with_device(device.clone(), queue.clone(), format, background)
                .expect("a host texture format"),
        );
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("host texture"),
            size: wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        // The same calls at the same times draw the same frames; a frame
        // the layer gives no drawable for is drawn again at the next time
        // on both.
        let mut t = 10.0;
        let mut compared = 0;
        let mut frames = 0;
        while compared < 3 && frames < 2000 {
            t += TICK;
            frames += 1;
            match on_layer.render_to_surface(t) {
                Ok(()) => {}
                Err(RenderStatus::SurfaceLost) => continue,
                Err(status) => panic!("the layer frame presents: {status:?}"),
            }
            into_texture
                .render_to_texture(t, &target)
                .expect("the texture frame draws");
            let ready = on_layer.events();
            assert_eq!(ready, into_texture.events(), "the same events");
            let shown = read_texture(&device, &queue, &presented(&device));
            let drawn = read_texture(&device, &queue, &target);
            let covered = drawn.chunks(4).filter(|p| p[3] > 0).count();
            if compared > 0 || ready.iter().any(|e| matches!(e, Event::Ready { .. })) {
                let differ = shown
                    .chunks(4)
                    .zip(drawn.chunks(4))
                    .filter(|(a, b)| a != b)
                    .count();
                let worst = shown.iter().zip(&drawn).map(|(a, b)| a.abs_diff(*b)).max();
                println!(
                    "{background:?}, frame at {t:.3}: {covered} pixels covered, {differ} differ, \
                     by at most {worst:?}"
                );
                assert_eq!(
                    differ, 0,
                    "{background:?}: the layer frame is the texture frame"
                );
                compared += 1;
            }
        }
        assert_eq!(
            compared, 3,
            "{background:?}: three frames with the robot compared"
        );
    }
}
