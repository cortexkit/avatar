//! A real frame on a GPU. Worker sandboxes and build servers have no GPU
//! adapter, so this test is ignored there; run it on a machine with one:
//!
//! ```text
//! cargo test -p cortexkit-avatar-3d-wgpu --test render gpu -- --ignored
//! ```

use avatar_3d::model::camera::frame_box;
use avatar_3d::model::{
    texture_slots, BuildOptions, Model, MoodSet, Texture, TextureBinding, TextureContent,
    TextureSurface, TEXTURE_PX,
};
use avatar_3d::motion::Actor;
use avatar_3d::robot::{build, build_with, face_set};
use avatar_3d_wgpu::layers::{layer_bytes, Residency};
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{
    frame, Alpha, Background, GpuRobot, Image, Item, RenderError, Renderer, Scene,
};
use avatar_small_robots::{Mood, Rgb, GENOME_LEN};

use crate::genomes;

/// `result`'s value. A failure panics with `what`, the error and, once the
/// renderer's device is lost, why it was lost.
fn ok<T>(renderer: &Renderer, result: Result<T, RenderError>, what: &str) -> T {
    result.unwrap_or_else(|error| match renderer.device_lost_reason() {
        Some(reason) => panic!("{what}: {error}; the device was lost: {reason}"),
        None => panic!("{what}: {error}"),
    })
}

#[test]
#[ignore = "needs a GPU adapter"]
fn a_rear_render_of_a_patterned_wild_creature_shows_its_hide() {
    use avatar_svg::wild::{probe_genome, Generation, Layout};
    let renderer = Renderer::new().expect("a GPU adapter and device");
    // The first probe creature with a hide pattern.
    let seed = (0..)
        .find(|s| {
            let layout = Layout::from_genome(&probe_genome(*s), Generation::V3).expect("v3");
            !layout.hide().is_empty()
        })
        .expect("some probe creature has a hide");
    let genome = probe_genome(seed);
    let full = avatar_3d::wild::build(&genome, Generation::V3).expect("v3 builds");
    // The same creature with its back layer, the hide alone, cleared.
    let mut bare = full.clone();
    let back = bare
        .textures
        .iter()
        .position(|t| t.binding.surface == TextureSurface::FacingBack)
        .expect("a creature with a hide has a back layer");
    if let Some(pixels) = &mut bare.textures[back].pixels {
        pixels.fill(0);
    }
    let draw = |model: &Model, azimuth: f64| {
        let gpu = renderer.upload(model);
        let pose = Actor::new(model, Mood::Neutral)
            .without_idle()
            .evaluate(0.0);
        let image = ok(
            &renderer,
            renderer.render(&Scene {
                view: View::from(&model.camera()).orbit(azimuth, 12.0),
                width: 256,
                height: 256,
                background: Background::Opaque(Rgb { r: 0, g: 0, b: 0 }),
                shadows: false,
                items: &[Item {
                    robot: model,
                    gpu: &gpu,
                    pose: &pose,
                    offset: [0.0; 3],
                    knit_detail_px: 0.0,
                }],
            }),
            "the frame reads back",
        );
        renderer.retire(gpu);
        image
    };
    let differing = |a: &Image, b: &Image| {
        a.pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(b.pixels.as_chunks::<4>().0)
            .filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| x.abs_diff(*y) > 2))
            .count()
    };
    // From behind, the hide changes a visible share of the frame; from the
    // front, where the back layer fades out, next to nothing.
    let behind = differing(&draw(&full, 180.0), &draw(&bare, 180.0));
    let front = differing(&draw(&full, 0.0), &draw(&bare, 0.0));
    assert!(
        behind > 256 * 256 / 200,
        "probe/{seed}: {behind} pixels show the hide from behind"
    );
    assert!(
        front * 10 < behind,
        "probe/{seed}: {front} pixels change from the front"
    );
}

#[test]
#[ignore = "needs a GPU adapter"]
fn a_render_returns_rgba8_of_the_requested_size_with_the_robot_on_it() {
    let renderer = Renderer::new().expect("a GPU adapter and device");
    let robot = build(&genomes::corpus()[0]);
    let gpu = renderer.upload(&robot);
    let pose = Actor::new(&robot, Mood::Neutral).evaluate(0.0);
    let (width, height) = (200, 150);
    let background = Rgb {
        r: 0xee,
        g: 0xf0,
        b: 0xf3,
    };
    let image = ok(
        &renderer,
        renderer.render(&Scene {
            view: View::from(&robot.camera()).with_aspect(f64::from(width) / f64::from(height)),
            width,
            height,
            background: Background::Opaque(background),
            shadows: true,
            items: &[Item {
                robot: &robot,
                gpu: &gpu,
                pose: &pose,
                offset: [0.0; 3],
                knit_detail_px: 0.0,
            }],
        }),
        "the frame reads back",
    );
    assert_eq!((image.width, image.height), (width, height));
    assert_eq!(image.pixels.len(), (width * height * 4) as usize);
    let bg = [background.r, background.g, background.b];
    // The clear colour goes through the target's sRGB encoding, which may
    // round either way.
    let near_bg = |p: &[u8]| p.iter().zip(bg).all(|(a, b)| a.abs_diff(b) <= 1);
    assert!(near_bg(&image.pixels[..3]) && image.pixels[3] == 255);
    let robot_pixels = image
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| !near_bg(&p[..3]))
        .count();
    let total = (width * height) as usize;
    assert!(
        robot_pixels > total / 20 && robot_pixels < total * 9 / 10,
        "{robot_pixels} of {total} pixels differ from the background"
    );
}

#[test]
#[ignore = "needs a GPU adapter"]
fn every_drawn_frame_is_timed_on_the_gpu_when_the_device_has_timestamps() {
    let renderer = Renderer::new().expect("a GPU adapter and device");
    let robot = build(&genomes::corpus()[0]);
    let gpu = renderer.upload(&robot);
    ok(&renderer, renderer.finish_uploads(), "the upload finishes");
    let actor = Actor::new(&robot, Mood::Neutral);
    let background = Rgb {
        r: 0xee,
        g: 0xf0,
        b: 0xf3,
    };
    for frame in 0..8 {
        let pose = actor.evaluate(f64::from(frame) / 30.0);
        let scene = Scene {
            view: View::from(&robot.camera()),
            width: 288,
            height: 288,
            background: Background::Opaque(background),
            shadows: true,
            items: &[Item {
                robot: &robot,
                gpu: &gpu,
                pose: &pose,
                offset: [0.0; 3],
                knit_detail_px: 0.0,
            }],
        };
        let time = ok(
            &renderer,
            renderer.draw(&scene).wait(),
            "the frame finishes",
        );
        if renderer.timestamps() {
            // A time read before the GPU had written the frame's end would
            // come back missing, or end before it started.
            let t = time.unwrap_or_else(|| panic!("frame {frame} was not timed"));
            assert!(t > 0.0 && t < 0.25, "frame {frame} took {t} s on the GPU");
        } else {
            assert_eq!(time, None, "frame {frame} without timestamp queries");
        }
    }
}

/// The background of the layer tests' frames.
const BACKGROUND: Rgb = Rgb {
    r: 0x20,
    g: 0x24,
    b: 0x30,
};

/// A robot in `mood` at rest, drawn alone at 288 × 288 px.
fn draw(renderer: &Renderer, view: View, robot: &Model, gpu: &GpuRobot, mood: Mood) -> Image {
    let pose = Actor::new(robot, mood).evaluate(0.0);
    ok(
        renderer,
        renderer.render(&Scene {
            view,
            width: 288,
            height: 288,
            background: Background::Opaque(BACKGROUND),
            shadows: true,
            items: &[Item {
                robot,
                gpu,
                pose: &pose,
                offset: [0.0; 3],
                knit_detail_px: 0.0,
            }],
        }),
        "the frame reads back",
    )
}

/// The largest difference of any channel between two images of one size.
fn worst(a: &Image, b: &Image) -> u8 {
    assert_eq!((a.width, a.height), (b.width, b.height));
    a.pixels
        .iter()
        .zip(&b.pixels)
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

/// The indices of a robot's textures whose content passes `want`.
fn textures(robot: &Model, want: impl Fn(TextureContent) -> bool) -> Vec<usize> {
    robot
        .textures
        .iter()
        .enumerate()
        .filter(|(_, t)| want(t.binding.content))
        .map(|(b, _)| b)
        .collect()
}

/// The face and stalk-eye textures of one mood, open and blinking.
fn face_textures(robot: &Model, mood: Mood) -> Vec<usize> {
    textures(robot, |c| match c {
        TextureContent::Face { mood: m, .. } | TextureContent::StalkEye { mood: m, .. } => {
            m == mood
        }
        _ => false,
    })
}

/// The marks and chest textures, which every mood shows.
fn shared_textures(robot: &Model) -> Vec<usize> {
    textures(robot, |c| {
        matches!(c, TextureContent::Marks | TextureContent::Chest)
    })
}

/// Every texture resident at its own index, at `px`, and the talking
/// faces' slots after them not resident: what an upload of a robot whose
/// textures all have pixels lays out.
fn own_layers(robot: &Model, px: u32) -> Residency {
    let own: Vec<usize> = (0..robot.textures.len()).collect();
    Residency::packed(texture_slots(robot), px, &own)
}

/// The first corpus genome whose robot has marks.
fn marked_genome() -> Box<[u8; GENOME_LEN]> {
    genomes::corpus()
        .into_iter()
        .find(|g| {
            build_with(g, BuildOptions::untextured())
                .textures
                .iter()
                .any(|t| t.binding.content == TextureContent::Marks)
        })
        .expect("a corpus robot has marks")
}

#[test]
#[ignore = "needs a GPU adapter"]
fn compacted_layers_draw_as_every_layer_resident_does() {
    let renderer = Renderer::new().expect("a GPU adapter and device");
    let genome = marked_genome();
    let robot = build(&genome);
    let view = View::from(&robot.camera());
    let mood = Mood::Sad;
    let all = renderer.upload(&robot);
    let reference = draw(&renderer, view, &robot, &all, mood);

    // Every texture has pixels, so the consuming upload makes them all
    // resident at their own layers, and frees the robot's copies.
    let mut owned = robot.clone();
    let mut gpu = renderer.upload_consuming(&mut owned);
    assert!(owned.textures.iter().all(|t| t.pixels.is_none()));
    assert_eq!(gpu.residency(), &own_layers(&robot, TEXTURE_PX));
    assert_eq!(gpu.texture_bytes, all.texture_bytes);

    // Keeping one mood's faces with the marks and chest copies them on the
    // GPU into fewer layers, each below its own index.
    let mut keep = face_textures(&robot, mood);
    let marks = textures(&robot, |c| c == TextureContent::Marks);
    keep.extend(shared_textures(&robot));
    let before = gpu.texture_bytes;
    renderer.restock(&mut gpu, TEXTURE_PX, &keep, Vec::new());
    for &b in &keep {
        let layer = gpu.residency().layer(b);
        assert!(
            layer.is_some_and(|l| l < b as u32),
            "texture {b} is kept at layer {layer:?}"
        );
    }
    assert!(!marks.is_empty() && marks.iter().all(|m| keep.contains(m)));
    assert_eq!(gpu.residency().layer_count() as usize, keep.len());
    assert_eq!(
        gpu.texture_bytes,
        keep.len() as u64 * layer_bytes(TEXTURE_PX)
    );
    assert_eq!(
        renderer.retired_bytes(),
        before,
        "the old layers are retired"
    );

    let compacted = draw(&renderer, view, &owned, &gpu, mood);
    let diff = worst(&reference, &compacted);
    assert!(diff <= 1, "compacted, a channel differs by {diff}");

    // Once the GPU has finished the frames that sampled it, the old array
    // texture is freed.
    renderer.finish_uploads().expect("the GPU finishes");
    assert_eq!(renderer.retired_bytes(), 0);
}

#[test]
#[ignore = "needs a GPU adapter"]
fn fresh_face_sets_fill_compacted_layers_at_either_edge() {
    let renderer = Renderer::new().expect("a GPU adapter and device");
    let genome = marked_genome();
    let reference = build(&genome);
    let view = View::from(&reference.camera());
    let reference_gpu = renderer.upload(&reference);
    let mood = Mood::Sad;

    // Built with the neutral faces only, as a robot first shown neutral is.
    let neutral = MoodSet::NONE.with(Mood::Neutral);
    let mut robot = build_with(&genome, BuildOptions::default().with_moods(neutral));
    let mut gpu = renderer.upload_consuming(&mut robot);
    let shared = shared_textures(&robot);
    let neutral_faces = face_textures(&robot, Mood::Neutral);
    assert_eq!(
        gpu.residency().layer_count() as usize,
        shared.len() + neutral_faces.len(),
        "only the textures with pixels are resident"
    );

    // The sad faces come in fresh in place of the neutral ones; the marks
    // and chest are copied.
    let sad_faces = face_textures(&robot, mood);
    renderer.restock(
        &mut gpu,
        TEXTURE_PX,
        &shared,
        face_set(&genome, mood, TEXTURE_PX),
    );
    assert!(neutral_faces
        .iter()
        .all(|&b| gpu.residency().layer(b).is_none()));
    assert!(sad_faces
        .iter()
        .all(|&b| gpu.residency().layer(b).is_some_and(|l| l < b as u32)));
    let diff = worst(
        &draw(&renderer, view, &reference, &reference_gpu, mood),
        &draw(&renderer, view, &robot, &gpu, mood),
    );
    assert!(diff <= 1, "a fresh face set: a channel differs by {diff}");

    // At half the edge nothing is kept: the marks and chest come from a
    // build at that edge, with the face set drawn at it.
    let half = TEXTURE_PX / 2;
    let small = build_with(&genome, BuildOptions::default().with_texture_px(half));
    let small_gpu = renderer.upload(&small);
    let mut fresh = face_set(&genome, mood, half);
    for &b in &shared {
        let pixels = small.textures[b].pixels.clone();
        fresh.push((b, pixels.expect("marks and chest are drawn")));
    }
    renderer.restock(&mut gpu, half, &[], fresh);
    assert_eq!(gpu.residency().px(), half);
    assert_eq!(
        gpu.texture_bytes,
        (shared.len() + sad_faces.len()) as u64 * layer_bytes(half)
    );
    let diff = worst(
        &draw(&renderer, view, &small, &small_gpu, mood),
        &draw(&renderer, view, &robot, &gpu, mood),
    );
    assert!(diff <= 1, "at {half} px: a channel differs by {diff}");

    renderer.finish_uploads().expect("the GPU finishes");
    assert_eq!(renderer.retired_bytes(), 0);
}

#[test]
#[ignore = "needs a GPU adapter"]
fn a_128_px_build_of_two_moods_uploads_at_its_edge_with_layers_left_to_fill() {
    let renderer = Renderer::new().expect("a GPU adapter and device");
    let genome = &genomes::corpus()[0];
    let options = BuildOptions::default().with_texture_px(128);
    let two = build_with(
        genome,
        options.with_moods([Mood::Neutral, Mood::Happy].into_iter().collect()),
    );
    let every = build_with(genome, options);
    let view = View::from(&every.camera());
    let n = two.textures.len();

    let mut gpu = renderer.upload(&two);
    assert_eq!(gpu.residency(), &own_layers(&two, 128));
    assert_eq!(gpu.texture_bytes, n as u64 * layer_bytes(128));
    let every_gpu = renderer.upload(&every);
    assert_eq!(gpu.texture_bytes, every_gpu.texture_bytes);

    // A mood of the build draws as a build of every mood does.
    let diff = worst(
        &draw(&renderer, view, &two, &gpu, Mood::Happy),
        &draw(&renderer, view, &every, &every_gpu, Mood::Happy),
    );
    assert!(diff <= 1, "happy: a channel differs by {diff}");

    // Another mood's layers are empty, so its face is missing...
    let sad = draw(&renderer, view, &every, &every_gpu, Mood::Sad);
    let diff = worst(&draw(&renderer, view, &two, &gpu, Mood::Sad), &sad);
    assert!(diff > 1, "an empty face layer draws as the drawn face");

    // ...until its face set fills them.
    let fill = face_set(genome, Mood::Sad, 128);
    let keep: Vec<usize> = (0..n)
        .filter(|b| fill.iter().all(|(f, _)| f != b))
        .collect();
    renderer.restock(&mut gpu, 128, &keep, fill);
    assert_eq!(gpu.residency(), &own_layers(&two, 128));
    let diff = worst(&draw(&renderer, view, &two, &gpu, Mood::Sad), &sad);
    assert!(diff <= 1, "sad, filled: a channel differs by {diff}");
}

/// A robot at rest in the neutral mood, alone at 288 × 288 px over a
/// transparent background, with or without its ground shadow, read back
/// with `alpha`, or as [`Renderer::render`] reads it back when `None`.
fn transparent(
    renderer: &Renderer,
    robot: &Model,
    gpu: &GpuRobot,
    shadows: bool,
    alpha: Option<Alpha>,
) -> Image {
    let pose = Actor::new(robot, Mood::Neutral).evaluate(0.0);
    let scene = Scene {
        view: View::from(&robot.camera()),
        width: 288,
        height: 288,
        background: Background::Transparent,
        shadows,
        items: &[Item {
            robot,
            gpu,
            pose: &pose,
            offset: [0.0; 3],
            knit_detail_px: 0.0,
        }],
    };
    let image = match alpha {
        Some(alpha) => renderer.render_as(&scene, alpha),
        None => renderer.render(&scene),
    };
    ok(renderer, image, "the frame reads back")
}

#[test]
#[ignore = "needs a GPU adapter"]
fn a_transparent_frame_reads_back_premultiplied_and_clear_around_the_robot() {
    let renderer = Renderer::new().expect("a GPU adapter and device");
    let robot = build(&genomes::corpus()[0]);
    let gpu = renderer.upload(&robot);
    let image = transparent(&renderer, &robot, &gpu, true, Some(Alpha::Premultiplied));
    assert_eq!((image.width, image.height), (288, 288));
    let pixels = image.pixels.as_chunks::<4>().0;
    for (i, p) in pixels.iter().enumerate() {
        assert!(
            p[..3].iter().all(|c| *c <= p[3]),
            "pixel {i} is {p:?}: premultiplied colour never exceeds alpha"
        );
    }
    for (x, y) in [(0, 0), (287, 0), (0, 287), (287, 287)] {
        assert_eq!(pixels[288 * y + x], [0; 4], "corner ({x}, {y})");
    }
    let clear = pixels.iter().filter(|p| **p == [0; 4]).count();
    let covered = pixels.iter().filter(|p| p[3] == 255).count();
    let total = pixels.len();
    assert!(
        clear > total / 10 && covered > total / 20,
        "{clear} clear and {covered} fully covered of {total} pixels"
    );
    assert_eq!(
        transparent(&renderer, &robot, &gpu, true, None),
        image,
        "a plain render reads a transparent frame back premultiplied"
    );
}

#[test]
#[ignore = "needs a GPU adapter"]
fn the_ground_shadow_reads_back_partly_transparent() {
    let renderer = Renderer::new().expect("a GPU adapter and device");
    let robot = build(&genomes::corpus()[0]);
    let gpu = renderer.upload(&robot);
    let with = transparent(&renderer, &robot, &gpu, true, Some(Alpha::Premultiplied));
    let alone = transparent(&renderer, &robot, &gpu, false, Some(Alpha::Premultiplied));
    // The pixels the robot alone leaves clear and the shadow covers show
    // the shadow alone.
    let shadow: Vec<u8> = with
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(alone.pixels.as_chunks::<4>().0)
        .filter(|(s, r)| r[3] == 0 && s[3] > 0)
        .map(|(s, _)| s[3])
        .collect();
    assert!(
        shadow.len() > 100,
        "{} pixels show the shadow alone",
        shadow.len()
    );
    // Its alpha never exceeds its opacity at the centre.
    let pose = Actor::new(&robot, Mood::Neutral).evaluate(0.0);
    let most = (frame::shadow(&robot, &pose).opacity * 255.0).round() as u8 + 1;
    let top = shadow.iter().copied().max().unwrap_or(0);
    assert!(
        top <= most && top < 255,
        "the shadow's alpha reaches {top}, above {most}"
    );

    // Pixels the robot fully covers show the robot alone.
    let changed = with
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(alone.pixels.as_chunks::<4>().0)
        .filter(|(s, r)| r[3] == 255 && s != r)
        .count();
    assert_eq!(changed, 0, "covered pixels the shadow changes");
}

#[test]
#[ignore = "needs a GPU adapter"]
fn straight_read_back_matches_premultiplied() {
    let renderer = Renderer::new().expect("a GPU adapter and device");
    let robot = build(&genomes::corpus()[0]);
    let gpu = renderer.upload(&robot);
    let straight = transparent(&renderer, &robot, &gpu, true, Some(Alpha::Straight));
    let premultiplied = transparent(&renderer, &robot, &gpu, true, Some(Alpha::Premultiplied));
    let mut partly = 0;
    for (i, (s, p)) in straight
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(premultiplied.pixels.as_chunks::<4>().0)
        .enumerate()
    {
        assert_eq!(s[3], p[3], "pixel {i}: alpha");
        let a = f64::from(s[3]);
        if s[3] == 0 {
            assert_eq!((s, p), (&[0; 4], &[0; 4]), "pixel {i}: nothing covers it");
            continue;
        }
        partly += usize::from(s[3] < 255);
        for k in 0..3 {
            let (s, p) = (f64::from(s[k]), f64::from(p[k]));
            // Both come from one straight colour, each rounded to a byte
            // once, so straight times alpha lands within a level of
            // premultiplied.
            assert!(
                (s * a / 255.0 - p).abs() <= 1.0,
                "pixel {i}, channel {k}: straight {s} times alpha {a} against {p}"
            );
            // Divided back, premultiplied's rounding grows by 255 / alpha:
            // within a level of straight where the pixel is fully covered,
            // and within half a level plus that growth elsewhere.
            assert!(
                (p * 255.0 / a - s).abs() <= 0.5 + 127.5 / a + 1e-6,
                "pixel {i}, channel {k}: premultiplied {p} divided by alpha {a} against {s}"
            );
        }
    }
    assert!(partly > 100, "{partly} partly covered pixels");
}

/// A device can be lost at any moment: a driver reset, the system taking
/// the GPU back, or memory running out. A robot uploaded after the device
/// is lost, and the frames drawn after that, report the loss instead of
/// panicking, so the caller can make a new renderer and upload again.
/// wgpu fails every call on a lost device without an error, so a buffer
/// made there cannot even be mapped to be filled.
#[test]
#[ignore = "needs a GPU adapter"]
fn uploads_and_frames_after_the_device_is_lost_report_the_loss() {
    let renderer = Renderer::new().expect("a GPU adapter and device");
    let mut robot = build(&genomes::corpus()[0]);
    renderer.lose_device();
    let gpu = renderer.upload(&robot);
    let consumed = renderer.upload_consuming(&mut robot);
    assert!(renderer.device_lost());
    let pose = Actor::new(&robot, Mood::Neutral).evaluate(0.0);
    for background in [
        Background::Transparent,
        Background::Opaque(Rgb { r: 0, g: 0, b: 0 }),
    ] {
        for uploaded in [&gpu, &consumed] {
            let scene = Scene {
                view: View::from(&robot.camera()),
                width: 96,
                height: 96,
                background,
                shadows: true,
                items: &[Item {
                    robot: &robot,
                    gpu: uploaded,
                    pose: &pose,
                    offset: [0.0; 3],
                    knit_detail_px: 0.0,
                }],
            };
            assert_eq!(renderer.render(&scene), Err(RenderError::DeviceLost));
            assert_eq!(
                renderer.submit_as(&scene, Alpha::Straight),
                Err(RenderError::DeviceLost)
            );
            assert_eq!(renderer.draw(&scene).wait(), Err(RenderError::DeviceLost));
        }
    }
    assert_eq!(renderer.finish_uploads(), Err(RenderError::DeviceLost));
}

/// A layer bound to the back of a part shows on its back and nothing on its
/// front. The head of a corpus robot, its own textures taken off, is drawn
/// with and without an opaque red layer bound to its back over a canvas
/// that covers it: straight from the front, where only triangles facing
/// the front show, the two frames are the same; straight from behind, the
/// red shows on the head's back.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_layer_bound_to_the_back_shows_only_from_behind() {
    let renderer = Renderer::new().expect("a GPU adapter and device");
    let mut bare = build(&genomes::corpus()[0]);
    bare.textures.retain(|t| t.binding.part != 0);
    assert_eq!(bare.parts[0].name, "head");
    let mut backed = bare.clone();
    let red: Vec<u8> = [0xff, 0, 0, 0xff].repeat((TEXTURE_PX * TEXTURE_PX) as usize);
    let binding = TextureBinding::new(
        0,
        TextureContent::Marks,
        TextureSurface::FacingBack,
        [-1000.0, -1000.0],
        2000,
    );
    backed
        .textures
        .push(Texture::new(binding, TEXTURE_PX, Some(red)));
    let bare_gpu = renderer.upload(&bare);
    let backed_gpu = renderer.upload(&backed);
    let reach = bare.reach();
    let view_from = |yaw: f64| View::from(&frame_box(reach.lo, reach.hi, yaw, 0.0, 1.0, 1.0));

    let front = view_from(0.0);
    let without = draw(&renderer, front, &bare, &bare_gpu, Mood::Neutral);
    let with = draw(&renderer, front, &backed, &backed_gpu, Mood::Neutral);
    assert_eq!(worst(&without, &with), 0, "the back layer shows in front");

    let behind = view_from(180.0);
    let without = draw(&renderer, behind, &bare, &bare_gpu, Mood::Neutral);
    let with = draw(&renderer, behind, &backed, &backed_gpu, Mood::Neutral);
    let reddened = without
        .pixels
        .chunks(4)
        .zip(with.pixels.chunks(4))
        .filter(|(a, b)| b[0] > a[0].saturating_add(32) && b[1] < a[1])
        .count();
    assert!(
        reddened > 500,
        "{reddened} pixels turned red on the head's back"
    );
}
