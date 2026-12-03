//! Frames drawn into a host's texture, on a device the test makes as a host
//! makes its own, against the same frames read back as premultiplied
//! images on that device; and the textures and calls a texture stage
//! refuses.

use std::sync::mpsc;

use avatar_3d_stage::wgpu;
use avatar_3d_stage::{
    Alpha, Background, CreatureSpec, Event, RenderStatus, Stage, StageError, StageView, Target,
    WgpuRenderer,
};
use avatar_small_robots::Rgb;

use crate::{gpu_permit, inline_stage, robot_spec, TICK};

/// The formats a texture stage draws into.
const FORMATS: [wgpu::TextureFormat; 4] = [
    wgpu::TextureFormat::Rgba8UnormSrgb,
    wgpu::TextureFormat::Bgra8UnormSrgb,
    wgpu::TextureFormat::Rgba8Unorm,
    wgpu::TextureFormat::Bgra8Unorm,
];

/// The frame's edge in pixels.
const SIZE: u32 = 192;

/// The opaque background the opaque frames are drawn over.
const BACKDROP: Rgb = Rgb {
    r: 0x20,
    g: 0x90,
    b: 0xe0,
};

/// A device and queue made as a host makes its own: the default adapter,
/// or the one the `WGPU_BACKEND` environment variable picks, asked for
/// timestamp queries where it has them. `None`, said aloud, without an
/// adapter. The test holds a GPU permit from then on ([`gpu_permit`]).
pub fn host_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    gpu_permit();
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter =
        match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        {
            Ok(adapter) => adapter,
            Err(reason) => {
                eprintln!("skipped: wgpu finds no GPU adapter, not even a software one: {reason}");
                return None;
            }
        };
    let device = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("host"),
        required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
        ..Default::default()
    }))
    .expect("a device on the adapter");
    let info = adapter.get_info();
    println!(
        "adapter: {} ({:?}, {})",
        info.name, info.backend, info.driver_info
    );
    Some(device)
}

/// A texture the host might make to composite: `format`, `size`, with
/// `usage`.
pub fn host_texture(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    (width, height): (u32, u32),
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("host texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

/// What a test texture is made with: drawn into by the stage, and copied
/// out by the test.
pub const DRAWN_AND_READ: wgpu::TextureUsages =
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::COPY_SRC);

/// Copies a texture of four bytes a pixel out, rows top first, tightly
/// packed, in RGBA order whatever the texture's order, and waits for it.
pub fn read_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
) -> Vec<u8> {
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

/// Shows robot 7 of the plaza's seed alone on `stage`.
fn show(stage: &Stage<WgpuRenderer>) {
    stage.set_creatures(&[robot_spec("a", 7)]);
    stage.set_view(StageView::Stage {
        key: "a".to_owned(),
    });
}

/// Draws frames `TICK` apart from 10 s with `draw` until robot `a` has been
/// reported ready, then the frame at 12 s, so stages driven alike draw the
/// same last frame.
fn drive(stage: &Stage<WgpuRenderer>, mut draw: impl FnMut(f64) -> Result<(), RenderStatus>) {
    let mut t = 10.0;
    'ready: for _ in 0..2000 {
        t += TICK;
        draw(t).expect("the frame draws");
        for event in stage.events() {
            if matches!(event, Event::Ready { ref key, .. } if key == "a") {
                break 'ready;
            }
        }
    }
    // A fixed time well after the robot appeared, the same in each.
    draw(12.0).expect("the frame draws");
}

/// The pixels at which two frames differ, and by how much at most.
fn differences(a: &[u8], b: &[u8]) -> (usize, u8) {
    assert_eq!(a.len(), b.len());
    let pixels = a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p != q).count();
    let worst = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max();
    (pixels, worst.unwrap_or(0))
}

/// Over a transparent and an opaque background, a frame drawn into a host's
/// texture of each format holds exactly the bytes the same frame read back
/// as a premultiplied image holds, on the same device: premultiplied sRGB,
/// `encode(c)·a`, under the transparent one, through the sRGB formats' own
/// views as well as the plain ones.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_frame_in_a_host_texture_holds_the_premultiplied_image_of_the_frame() {
    let Some((device, queue)) = host_device() else {
        return;
    };
    for background in [Background::Transparent, Background::Opaque(BACKDROP)] {
        let image = {
            let renderer = WgpuRenderer::offscreen_with_device(
                device.clone(),
                queue.clone(),
                background,
                Alpha::Premultiplied,
            );
            let stage = inline_stage(renderer, SIZE, SIZE);
            show(&stage);
            let mut last = None;
            drive(&stage, |t| {
                last = Some(stage.render_to_image(t)?);
                Ok(())
            });
            last.expect("a frame").pixels
        };
        if background == Background::Transparent {
            let alphas: Vec<u8> = image.chunks(4).map(|p| p[3]).collect();
            let partly = alphas.iter().filter(|a| (1..255).contains(*a)).count();
            assert!(
                alphas.contains(&0) && alphas.contains(&255) && partly > 100,
                "the frame has clear, covered and partly covered pixels"
            );
        }
        for format in FORMATS {
            let renderer = WgpuRenderer::texture_with_device(
                device.clone(),
                queue.clone(),
                format,
                background,
            )
            .expect("a format the stage draws into");
            let stage = inline_stage(renderer, SIZE, SIZE);
            assert_eq!(stage.target(), Target::Texture);
            show(&stage);
            let texture = host_texture(&device, format, (SIZE, SIZE), DRAWN_AND_READ);
            drive(&stage, |t| stage.render_to_texture(t, &texture));
            let drawn = read_texture(&device, &queue, &texture);
            let (pixels, worst) = differences(&image, &drawn);
            println!("{background:?}, {format:?}: {pixels} pixels differ, by {worst} at most");
            assert_eq!(
                (pixels, worst),
                (0, 0),
                "{background:?}, {format:?}: the texture differs from the image"
            );
        }
    }
}

/// Frames drawn into a host's texture count CPU time and, where the device
/// has timestamp queries, GPU time as any frame does, and neither a
/// read-back nor a drawable wait.
#[test]
#[ignore = "needs a GPU adapter"]
fn frames_in_a_host_texture_count_cpu_and_gpu_time_and_no_read_back() {
    let Some((device, queue)) = host_device() else {
        return;
    };
    let format = wgpu::TextureFormat::Bgra8UnormSrgb;
    let renderer =
        WgpuRenderer::texture_with_device(device.clone(), queue, format, Background::Transparent)
            .expect("a format the stage draws into");
    let stage = inline_stage(renderer, SIZE, SIZE);
    show(&stage);
    let texture = host_texture(&device, format, (SIZE, SIZE), DRAWN_AND_READ);
    let mut t = 0.0;
    for _ in 0..40 {
        t += TICK;
        stage
            .render_to_texture(t, &texture)
            .expect("the frame draws");
        // Nothing in a render call waits for the GPU, so the test gives it
        // time to finish each frame for the times to come back.
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the GPU finishes");
    }
    let stats = stage.frame_stats();
    println!(
        "timestamp queries: {}; CPU {:?}; GPU {:?}",
        stats.gpu_timestamps, stats.cpu, stats.gpu
    );
    assert_eq!(stats.cpu.count, 40);
    assert_eq!(stats.readback.count, 0, "nothing is read back");
    assert_eq!(stats.acquire.count, 0, "no drawable is waited for");
    if stats.gpu_timestamps {
        assert!(stats.gpu.count >= 20, "{:?}", stats.gpu);
    } else {
        assert_eq!(stats.gpu.count, 0, "no times without queries");
    }
    let memory = stage.memory_report();
    println!("{memory:?}");
}

/// A texture stage takes only a texture of its format, of the size of the
/// latest resize, that it can draw into; any other, and an image or surface
/// call, is refused before the call takes a command or draws.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_texture_stage_refuses_other_textures_and_calls_and_takes_nothing() {
    let Some((device, queue)) = host_device() else {
        return;
    };
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let renderer = WgpuRenderer::texture_with_device(
        device.clone(),
        queue.clone(),
        format,
        Background::Transparent,
    )
    .expect("a format the stage draws into");
    let stage = inline_stage(renderer, SIZE, SIZE);
    // A row the next drawn frame reports as skipped, at its time.
    stage.set_creatures(&[CreatureSpec::small_robot("short", vec![0; 3])]);
    let texture = |format, size, usage| host_texture(&device, format, size, usage);
    let wrong = [
        (
            "too wide",
            texture(format, (SIZE + 1, SIZE), DRAWN_AND_READ),
        ),
        (
            "too short",
            texture(format, (SIZE, SIZE - 1), DRAWN_AND_READ),
        ),
        (
            "not a render attachment",
            texture(
                format,
                (SIZE, SIZE),
                wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            ),
        ),
        (
            "plain RGBA",
            texture(
                wgpu::TextureFormat::Rgba8Unorm,
                (SIZE, SIZE),
                DRAWN_AND_READ,
            ),
        ),
        (
            "sRGB BGRA",
            texture(
                wgpu::TextureFormat::Bgra8UnormSrgb,
                (SIZE, SIZE),
                DRAWN_AND_READ,
            ),
        ),
    ];
    for (what, texture) in &wrong {
        assert_eq!(
            stage.render_to_texture(1.0, texture),
            Err(RenderStatus::WrongTarget),
            "{what}"
        );
    }
    assert_eq!(
        stage.render_to_image(1.0).map(drop),
        Err(RenderStatus::WrongTarget)
    );
    assert_eq!(stage.render_to_surface(1.0), Err(RenderStatus::WrongTarget));
    assert_eq!(stage.events(), Vec::new(), "no command was taken");
    assert_eq!(stage.frame_stats().cpu.count, 0, "no frame was drawn");
    assert_eq!(stage.memory_report().targets.peak, 0, "no target was made");

    // The size of a resize counts from the call after it, even before a
    // frame has drawn at that size.
    stage.resize(SIZE / 2, SIZE, 1.0).expect("a valid scale");
    let full = texture(format, (SIZE, SIZE), DRAWN_AND_READ);
    assert_eq!(
        stage.render_to_texture(1.0, &full),
        Err(RenderStatus::WrongTarget)
    );
    assert_eq!(stage.events(), Vec::new(), "no command was taken");
    let half = texture(format, (SIZE / 2, SIZE), DRAWN_AND_READ);
    assert_eq!(stage.render_to_texture(2.0, &half), Ok(()));
    let skipped: Vec<f64> = stage
        .events()
        .into_iter()
        .filter_map(|e| match e {
            Event::Skipped { key, time, .. } if key == "short" => Some(time),
            _ => None,
        })
        .collect();
    assert_eq!(skipped, [2.0], "the first drawn frame took the commands");
    assert_eq!(stage.frame_stats().cpu.count, 1);

    // A stage of another target refuses a texture.
    let image = inline_stage(
        WgpuRenderer::offscreen_with_device(
            device.clone(),
            queue.clone(),
            Background::Transparent,
            Alpha::Premultiplied,
        ),
        SIZE,
        SIZE,
    );
    let fitting = texture(format, (SIZE, SIZE), DRAWN_AND_READ);
    assert_eq!(
        image.render_to_texture(1.0, &fitting),
        Err(RenderStatus::WrongTarget)
    );
    assert_eq!(image.frame_stats().cpu.count, 0);
}

/// A texture stage is made only for a format it draws into.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_texture_stage_is_made_only_for_its_four_formats() {
    let Some((device, queue)) = host_device() else {
        return;
    };
    for format in [
        wgpu::TextureFormat::Rgba16Float,
        wgpu::TextureFormat::Rgb10a2Unorm,
        wgpu::TextureFormat::R8Unorm,
    ] {
        let made = WgpuRenderer::texture_with_device(
            device.clone(),
            queue.clone(),
            format,
            Background::Transparent,
        );
        match made {
            Err(StageError::UnsupportedFormat(m)) => {
                assert!(m.contains(&format!("{format:?}")), "{m}");
            }
            other => panic!("{format:?}: {other:?}"),
        }
    }
    for format in FORMATS {
        assert!(WgpuRenderer::texture_with_device(
            device.clone(),
            queue.clone(),
            format,
            Background::Transparent
        )
        .is_ok());
    }
}
