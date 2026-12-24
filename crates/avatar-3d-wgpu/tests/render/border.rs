//! The border round a creature's parts, the flat shadow under it and the
//! shade on a drawing over a saturated paint, checked pixel by pixel on a
//! GPU. Run them as the `gpu` module's tests:
//!
//! ```text
//! cargo test -p cortexkit-avatar-3d-wgpu --test render border -- --ignored
//! ```

use avatar_3d::mesh::{cylinder, lathe, sphere, Axis, Mesh};
use avatar_3d::model::fit::{PictureFit, Square};
use avatar_3d::model::{
    Bone, BuildOptions, Emission, Finish, Material, Model, Part, Skin, Texture, TextureBinding,
    TextureContent, TextureSurface, TEXTURE_PX_MIN,
};
use avatar_3d::motion::math::{M4, V3};
use avatar_3d::motion::{Actor, Pose, REACTIONS};
use avatar_3d_wgpu::colour::linear;
use avatar_3d_wgpu::frame::drawn_reach;
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Image, Item, Renderer, Scene};
use avatar_small_robots::{Mood, Rgb, GENOME_LEN};
use avatar_svg::wild::{math, probe_genome, Generation};

/// A light page, yellow enough to tell from a white part.
const PAGE: Rgb = rgb(0xfff3b0);
const WHITE: Rgb = rgb(0xffffff);
const INK: Rgb = rgb(0x000000);

const IDENTITY: M4 = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// Where the toys are looked at from: straight on, from above and beside,
/// from behind.
const FROM: [V3; 3] = [[0.0, 0.0, 1.0], [0.7, 0.8, 0.9], [-0.5, 0.3, -1.0]];

const fn rgb(hex: u32) -> Rgb {
    Rgb {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
    }
}

/// A creature of one bone and the parts a test gives it.
struct Toy {
    model: Model,
    pose: Pose,
}

impl Toy {
    /// `meshes` in one paint, with a black border `border` units wide.
    fn new(meshes: Vec<Mesh>, paint: Rgb, border: Option<f64>) -> Self {
        let finish = Finish::new("vinyl", 0.0).expect("a preset finish");
        let material = Material::new("paint", paint, finish, Emission::None).with_ink(INK);
        let names = ["first", "second"];
        let parts = names
            .iter()
            .zip(meshes)
            .map(|(name, mesh)| Part::new(*name, 0, mesh, Skin::Rigid { bone: 0 }))
            .collect();
        // Any model's motion serves, as the test sets the pose's bone itself.
        let robot = avatar_3d::robot::build_with(&[7; GENOME_LEN], BuildOptions::untextured());
        let mut pose = Actor::new(&robot, Mood::Neutral)
            .without_idle()
            .evaluate(0.0);
        pose.bones = vec![IDENTITY];
        let mut model = Model::new(
            parts,
            vec![material],
            vec![Bone::new("root", None, [0.0; 3])],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            robot.motion.clone(),
        );
        model.border = border;
        Self { model, pose }
    }

    /// The toy seen from `from`, `per_unit` pixels to a model unit, 400
    /// pixels a side.
    fn draw(&self, renderer: &Renderer, from: V3, per_unit: f64) -> Image {
        let gpu = renderer.upload(&self.model);
        let image = render(
            renderer,
            view(from, per_unit),
            [SIDE, SIDE],
            Background::Opaque(PAGE),
            false,
            &self.model,
            &gpu,
            &self.pose,
        );
        renderer.retire(gpu);
        image
    }
}

/// The edge of the toys' frames, in pixels.
const SIDE: u32 = 400;

/// A camera looking at the origin from far along `from`, with a field of
/// view of one degree, so the frame is nearly a parallel projection.
fn view(from: V3, per_unit: f64) -> View {
    let distance =
        f64::from(SIDE) / per_unit / (2.0 * math::tan(0.5 * std::f64::consts::PI / 180.0));
    let l = (from[0] * from[0] + from[1] * from[1] + from[2] * from[2]).sqrt();
    View {
        eye: from.map(|v| v / l * distance),
        target: [0.0; 3],
        up: [0.0, 1.0, 0.0],
        fov_y_degrees: 1.0,
        aspect: 1.0,
        shift: [0.0, 0.0],
    }
}

#[allow(clippy::too_many_arguments)]
fn render(
    renderer: &Renderer,
    view: View,
    [width, height]: [u32; 2],
    background: Background,
    shadows: bool,
    model: &Model,
    gpu: &GpuRobot,
    pose: &Pose,
) -> Image {
    let scene = Scene {
        view,
        width,
        height,
        background,
        shadows,
        items: &[Item {
            robot: model,
            gpu,
            pose,
            offset: [0.0; 3],
            knit_detail_px: 0.0,
        }],
    };
    renderer.render(&scene).unwrap_or_else(|error| {
        panic!(
            "the frame reads back: {error}; lost: {:?}",
            renderer.device_lost_reason()
        )
    })
}

fn renderer() -> Renderer {
    Renderer::new().expect("a GPU adapter and device")
}

fn at(image: &Image, x: usize, y: usize) -> [u8; 4] {
    let i = 4 * (y * image.width as usize + x);
    [0, 1, 2, 3].map(|k| image.pixels[i + k])
}

/// Every pixel of `image` with its place.
fn pixels(image: &Image) -> impl Iterator<Item = (usize, usize, [u8; 4])> + '_ {
    let width = image.width as usize;
    (0..image.height as usize).flat_map(move |y| (0..width).map(move |x| (x, y, at(image, x, y))))
}

fn is_page(p: [u8; 4]) -> bool {
    [PAGE.r, PAGE.g, PAGE.b]
        .iter()
        .zip(p)
        .all(|(a, b)| a.abs_diff(b) <= 2)
}

/// Black, or nearly: nothing else in a toy's frame is this dark.
fn is_ink(p: [u8; 4]) -> bool {
    p[..3].iter().all(|&v| v < 60)
}

/// A part's white paint, in the light or in the shade.
fn is_paint(p: [u8; 4]) -> bool {
    p[..3].iter().all(|&v| v > 85) && p[0].abs_diff(p[2]) < 24 && !is_page(p)
}

fn ball() -> Mesh {
    sphere(1.0, 48, 24).expect("a sphere")
}

fn drum() -> Mesh {
    cylinder(0.9, 1.4, Axis::Y, 48).expect("a cylinder")
}

fn moved(mut mesh: Mesh, by: V3) -> Mesh {
    for p in &mut mesh.positions {
        *p = [p[0] + by[0], p[1] + by[1], p[2] + by[2]];
    }
    mesh
}

/// Asserts that `image` shows paint, and that no paint comes near the page
/// without ink between them.
fn assert_bordered(image: &Image, what: &str) {
    let mut paint = 0;
    for (x, y, p) in pixels(image) {
        if !is_paint(p) {
            continue;
        }
        paint += 1;
        for dy in -2_isize..=2 {
            for dx in -2_isize..=2 {
                let (nx, ny) = (x.saturating_add_signed(dx), y.saturating_add_signed(dy));
                assert!(
                    !is_page(at(image, nx, ny)),
                    "{what}: the paint at {x}, {y} touches the page"
                );
            }
        }
    }
    assert!(paint > 5_000, "{what}: only {paint} pixels of paint");
}

#[test]
#[ignore = "needs a GPU adapter"]
fn a_white_part_on_a_light_page_has_a_border_on_every_side() {
    let renderer = renderer();
    for (name, mesh) in [("a ball", ball()), ("a drum", drum())] {
        let toy = Toy::new(vec![mesh], WHITE, Some(0.06));
        for from in FROM {
            let image = toy.draw(&renderer, from, 100.0);
            assert_bordered(&image, &format!("{name} from {from:?}"));
        }
    }
}

/// How many pixels wide the ink is where `line` crosses it, from the page
/// to the paint: whole pixels of ink, and the share of ink in the pixels it
/// has with the page and with the paint, each read from its linear light.
fn ink_width(line: impl Iterator<Item = [u8; 4]>) -> f64 {
    let light = |[r, g, b, _]: [u8; 4]| linear(Rgb { r, g, b })[0];
    let lights: Vec<f64> = line.map(light).collect();
    let mut width = 0.0_f64;
    for (i, &l) in lights.iter().enumerate() {
        if l > 0.99 && width == 0.0 {
            continue;
        }
        let rising = i > 0 && l > lights[i - 1] + 1e-3;
        if rising {
            // The last pixel with ink in it; the next is all paint.
            return width + (1.0 - l / lights[i + 1].max(l)).max(0.0);
        }
        width += 1.0 - l;
    }
    panic!("the line never reaches the paint");
}

#[test]
#[ignore = "needs a GPU adapter"]
fn the_border_is_as_wide_as_the_model_says_at_three_sizes() {
    let renderer = renderer();
    let border = 0.05;
    let toy = Toy::new(vec![ball()], WHITE, Some(border));
    let last = SIDE as usize - 1;
    let middle = SIDE as usize / 2;
    for per_unit in [40.0, 90.0, 180.0] {
        let image = toy.draw(&renderer, FROM[0], per_unit);
        let want = border * per_unit;
        let sides = [
            (
                "left",
                ink_width((0..middle).map(|i| at(&image, i, middle))),
            ),
            (
                "right",
                ink_width((0..middle).map(|i| at(&image, last - i, middle))),
            ),
            ("top", ink_width((0..middle).map(|i| at(&image, middle, i)))),
            (
                "bottom",
                ink_width((0..middle).map(|i| at(&image, middle, last - i))),
            ),
        ];
        for (side, got) in sides {
            assert!(
                (got - want).abs() <= 1.0,
                "{side}, {per_unit} px a unit: {got:.2} px of ink, not {want:.2}"
            );
        }
    }
}

#[test]
#[ignore = "needs a GPU adapter"]
fn a_mirrored_part_has_the_same_border() {
    let renderer = renderer();
    let meshes = || vec![ball(), moved(drum(), [0.7, -0.4, 0.5])];
    let built = Toy::new(meshes(), WHITE, Some(0.06));
    let mut mirrored = Toy::new(meshes(), WHITE, Some(0.06));
    mirrored.pose.bones[0][0] = -1.0;
    let front = built.draw(&renderer, FROM[0], 90.0);
    let other = mirrored.draw(&renderer, FROM[0], 90.0);
    assert_bordered(&other, "the mirrored toy");
    let last = SIDE as usize - 1;
    let ink = pixels(&front).filter(|(_, _, p)| is_ink(*p)).count();
    // The two images are each other's mirror images but for how the edges
    // fall on a pixel's samples.
    let differ = pixels(&front)
        .filter(|&(x, y, p)| is_ink(p) != is_ink(at(&other, last - x, y)))
        .count();
    assert!(
        ink > 1_500 && differ * 10 < ink,
        "{differ} of {ink} pixels of ink differ"
    );
}

#[test]
#[ignore = "needs a GPU adapter"]
fn no_border_shows_inside_an_open_solid() {
    let renderer = renderer();
    // A cup of radius 1 with no lid, its rim at height 0.7.
    let cup = lathe(&[[0.0, -0.7], [1.0, -0.7], [1.0, 0.7]], 48).expect("a cup");
    let toy = Toy::new(vec![cup], WHITE, Some(0.06));
    let per_unit = 100.0;
    let from: V3 = [0.0, 0.8, 0.6];
    let image = toy.draw(&renderer, from, per_unit);
    assert_bordered(&image, "the cup");
    let view = view(from, per_unit);
    let centre = view
        .to_screen([0.0, 0.7, 0.0], SIDE, SIDE)
        .expect("in front of the camera");
    // The rim is an ellipse as high as the camera's height makes it, and
    // what shows within it is the inside.
    let inside = |x: usize, y: usize| {
        let dx = (x as f64 + 0.5 - centre[0]) / (per_unit - 3.0);
        let dy = (y as f64 + 0.5 - centre[1]) / (0.8 * per_unit - 3.0);
        dx * dx + dy * dy < 1.0
    };
    let mut seen = 0;
    for (x, y, p) in pixels(&image) {
        if inside(x, y) {
            seen += 1;
            assert!(!is_ink(p), "ink inside the cup at {x}, {y}: {p:?}");
        }
    }
    assert!(seen > 20_000, "{seen} pixels show the inside");
}

/// The types whose drawings have a ground shadow, at the latest versions
/// the 3D draws.
fn shadowed(genome: &[u8; GENOME_LEN]) -> [(&'static str, Model); 5] {
    let o = BuildOptions::default().with_texture_px(TEXTURE_PX_MIN);
    [
        (
            "small robot",
            avatar_3d::robot::build_at(genome, avatar_3d::robot::Version::V4, o),
        ),
        (
            "wild",
            avatar_3d::wild::build_with(genome, Generation::V6, o).expect("builds"),
        ),
        (
            "wild++",
            avatar_3d::wild_plus::build_with(genome, avatar_wild_plus::Version::V3, o)
                .expect("builds"),
        ),
        (
            "sprout",
            avatar_3d::sprouts::build_with(genome, avatar_sprouts::layout::Version::V3, o)
                .expect("builds"),
        ),
        (
            "knitted toy",
            avatar_3d::knitted_toys::build_with(
                genome,
                avatar_knitted_toys::layout::Version::V3,
                o,
            )
            .expect("builds"),
        ),
    ]
}

/// Straight on, the shadow round a creature fitted to its picture is the
/// ellipse its 2D drawing has there, mixed with the page as the 2D mixes it.
#[test]
#[ignore = "needs a GPU adapter"]
fn the_level_shadow_is_the_drawings_ellipse() {
    let renderer = renderer();
    let mut kinds = 0;
    for seed in [3, 8, 21] {
        for (kind, model) in shadowed(&probe_genome(seed)) {
            for edge in [288.0, 640.0] {
                check_level_shadow(&renderer, &format!("{kind} probe/{seed}"), &model, edge);
                kinds += 1;
            }
        }
    }
    assert_eq!(kinds, 30);
}

fn check_level_shadow(renderer: &Renderer, what: &str, model: &Model, edge: f64) {
    let room = 0.25 * edge;
    let size = edge + 2.0 * room;
    let square = Square {
        x: room,
        y: room,
        edge,
    };
    let fit = PictureFit::new(model, 0.0, 0.0, &[]).expect("a picture");
    let fitted = fit
        .fit(size, size, square, Some(edge as u32))
        .expect("the picture fits");
    let drawn = model.ground_shadow.expect("the drawing has a shadow");
    let mut gpu = renderer.upload(model);
    gpu.ground_shadow = fit.ground_shadow(drawn, &fitted, square);
    assert!(gpu.ground_shadow.is_some(), "{what}: seen straight on");
    let pose = Actor::new(model, Mood::Neutral)
        .without_idle()
        .evaluate(0.0);
    let frame = |background, shadows| {
        let view = View::from(&fitted.camera());
        let size = [size as u32; 2];
        render(
            renderer, view, size, background, shadows, model, &gpu, &pose,
        )
    };
    let image = frame(Background::Opaque(PAGE), true);
    let creature = frame(Background::Transparent, false);
    renderer.retire(gpu);

    // The ellipse the 2D drawing itself draws, on the frame.
    let picture = model.picture().expect("a picture");
    let unit = edge / picture.canvas;
    let [cx, cy, rx, ry] = picture.shadow.expect("the drawing has a shadow");
    let (cx, cy) = (room + cx * unit, room + cy * unit);
    let (rx, ry) = (rx * unit, ry * unit);
    let page = [PAGE.r, PAGE.g, PAGE.b].map(f64::from);
    let colour = [drawn.colour.r, drawn.colour.g, drawn.colour.b].map(f64::from);
    let (mut shaded, mut clear) = (0, 0);
    for (x, y, p) in pixels(&image) {
        if at(&creature, x, y)[3] != 0 {
            continue;
        }
        let (dx, dy) = (x as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
        // How far the pixel lies from the rim, inside where negative.
        let r = ((dx / rx) * (dx / rx) + (dy / ry) * (dy / ry)).sqrt();
        let (gx, gy) = (dx / (rx * rx), dy / (ry * ry));
        let slope = (gx * gx + gy * gy).sqrt() / r.max(1e-9);
        let out = (r - 1.0) / slope.max(1e-9);
        if out.abs() <= 1.0 {
            continue;
        }
        let opacity = match (out > 0.0, drawn.soft) {
            (true, _) => 0.0,
            (false, true) => drawn.opacity * (1.0 - r),
            (false, false) => drawn.opacity,
        };
        // A soft shadow a pixel off is lighter or darker by its slope.
        let slack = if drawn.soft && out < 0.0 {
            2.0 + 255.0 * drawn.opacity * slope
        } else {
            2.0
        };
        for k in 0..3 {
            let want = page[k] + (colour[k] - page[k]) * opacity;
            assert!(
                (f64::from(p[k]) - want).abs() <= slack,
                "{what} at {edge} px: {p:?} at {x}, {y}, {out:.1} px off the rim, \
                 where the drawing has {want:.1} in channel {k}"
            );
        }
        if out < 0.0 {
            shaded += 1;
        } else {
            clear += 1;
        }
    }
    assert!(shaded > 100 && clear > 1_000, "{what}: {shaded}, {clear}");
}

/// In the smallest view that holds a creature's margins nothing it is drawn
/// with is cut off, its border and shadow included, whatever it does: with
/// the frame larger by a strip on every side, the strip stays empty.
#[test]
#[ignore = "needs a GPU adapter"]
fn everything_drawn_lies_within_the_margins() {
    let renderer = renderer();
    let (edge, strip) = (288.0, 16.0);
    for seed in [3, 21] {
        for (kind, model) in shadowed(&probe_genome(seed)) {
            let fit = PictureFit::new(&model, 0.0, 0.0, &drawn_reach(&model)).expect("a picture");
            let m = fit.margins.expect("fitted in every view");
            let size = [
                (1.0 + m.left + m.right) * edge + 2.0 * strip,
                (1.0 + m.top + m.bottom) * edge + 2.0 * strip,
            ]
            .map(f64::ceil);
            let square = Square {
                x: m.left * edge + strip,
                y: m.top * edge + strip,
                edge,
            };
            let fitted = fit
                .fit(size[0], size[1], square, Some(edge as u32))
                .expect("the picture fits");
            let mut gpu = renderer.upload(&model);
            gpu.ground_shadow = model
                .ground_shadow
                .and_then(|s| fit.ground_shadow(s, &fitted, square));
            for reaction in REACTIONS {
                let mut actor = Actor::new(&model, Mood::Neutral).without_idle();
                actor.play(0.0, reaction);
                let clip = model.motion.reaction(reaction);
                let pose = actor.evaluate(clip.peak.unwrap_or(0.5 * clip.duration));
                let image = render(
                    &renderer,
                    View::from(&fitted.camera()),
                    size.map(|v| v as u32),
                    Background::Transparent,
                    true,
                    &model,
                    &gpu,
                    &pose,
                );
                let (w, h) = (image.width as usize, image.height as usize);
                let s = strip as usize - 1;
                for (x, y, p) in pixels(&image) {
                    let outside = x < s || y < s || x >= w - s || y >= h - s;
                    assert!(
                        !outside || p[3] == 0,
                        "{kind} probe/{seed}, {reaction:?}: {p:?} at {x}, {y} of {w} x {h}"
                    );
                }
            }
            renderer.retire(gpu);
        }
    }
}

/// A pink belly on a fully saturated red body stays pink in the shade: the
/// red paint has no green, and what its dark tone gains there is not the
/// belly's to gain.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_layer_over_a_saturated_paint_keeps_its_hue_in_the_shade() {
    let renderer = renderer();
    let mut toy = Toy::new(vec![ball()], rgb(0xe0_0000), None);
    let px = TEXTURE_PX_MIN;
    let pink = [0xf9, 0xb4, 0xc8, 0xff];
    // Three model units a side about the middle, so the ball lies within it.
    let binding = TextureBinding::new(
        0,
        TextureContent::Marks,
        TextureSurface::FacingFront,
        [-1.5, -1.5],
        3,
    );
    let pixels_of = pink.repeat((px * px) as usize);
    toy.model.textures = vec![Texture::new(binding, px, Some(pixels_of))];
    let image = toy.draw(&renderer, FROM[0], 120.0);
    let (mut pinkish, mut shaded) = (0, 0);
    for (x, y, p) in pixels(&image) {
        if is_page(p) {
            continue;
        }
        // Edge pixels mix with the page, whose red is as strong.
        assert!(
            p[0] >= p[1] && p[0] >= p[2],
            "at {x}, {y} the red is not the strongest: {p:?}"
        );
        let (dx, dy) = (x as f64 - 200.0, y as f64 - 200.0);
        if dx * dx + dy * dy < 80.0 * 80.0 {
            // Where only the pink shows.
            assert!(p[1] > 40, "no pink at {x}, {y}: {p:?}");
            pinkish += 1;
            if dx < -30.0 && dy > 30.0 {
                shaded += usize::from(p[0] < 0xe8);
            }
        }
    }
    assert!(pinkish > 15_000 && shaded > 300, "{pinkish}, {shaded}");
}
