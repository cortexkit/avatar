//! The knit finish on a GPU, on hand-made knitted parts: a striped,
//! tapering tube with eight front columns, the same tube bent by a pose,
//! a ball and a crown with decreases, a flat circle in six wedges, and a
//! felt patch and a thread smile on the ball. Worker sandboxes and build
//! servers may have no GPU adapter, so the tests are ignored there; run
//! them on a machine with one:
//!
//! ```text
//! cargo test -p cortexkit-avatar-3d-wgpu --test render knit -- --ignored
//! ```
//!
//! With `KNIT_SHEET` set to a file path, `knit_review_sheet` writes the
//! review sheet there as a PNG.

use std::f64::consts::PI;

use avatar_3d::mesh::{tube, KnitCoord, Mesh};
use avatar_3d::model::{
    Bone, BuildOptions, Columns, Decrease, Emission, Finish, KnitRow, Material, Model, Part, Skin,
    Yarn, YarnTones,
};
use avatar_3d::motion::{Actor, Pose};
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Image, Item, Renderer, Scene};
use avatar_small_robots::{Mood, Rgb, GENOME_LEN};
use avatar_svg::wild::math;

/// A point or direction in model units.
type V3 = [f64; 3];

/// The row height, in model units.
const ROW: f64 = 0.25;

/// The tube's 2D front columns; a full round has twice as many.
const TUBE_FRONT: u32 = 8;

/// Where the bent tube's upper half turns, and by how much (to the right).
const BEND_JOINT: V3 = [0.0, 3.0, 0.0];
const BEND_DEGREES: f64 = -35.0;

/// The frame's background, unlike any yarn.
const BACKGROUND: Rgb = rgb(0x24262c);

const fn rgb(hex: u32) -> Rgb {
    Rgb {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
    }
}

/// The tube's own yarn (green), its stripes' (red) and its tip's (blue),
/// the ball's, the crown's and the flat circle's, the felt's and the
/// thread's colours.
const TUBE_YARN: Rgb = rgb(0x6c9a5a);
const STRIPE_YARN: Rgb = rgb(0xc8463c);
const TIP_YARN: Rgb = rgb(0x4a64c8);
const BALL_YARN: Rgb = rgb(0xd8a85a);
const CROWN_YARN: Rgb = rgb(0x9a6cc0);
const CIRCLE_YARN: Rgb = rgb(0xe0d6c4);
const FELT: Rgb = rgb(0xf4f0e8);
const THREAD: Rgb = rgb(0x3a2a2a);

/// A yarn's tones from its plain colour: the lit leg lighter, the shaded
/// leg a little darker, the gaps and the deep tone much darker.
fn tones(base: Rgb) -> YarnTones {
    let scale = |c: Rgb, k: f64, to: f64| {
        let f = |v: u8| (f64::from(v) + (to - f64::from(v)) * k).round() as u8;
        Rgb {
            r: f(c.r),
            g: f(c.g),
            b: f(c.b),
        }
    };
    YarnTones {
        base,
        mid: scale(base, 0.12, 0.0),
        lit: scale(base, 0.15, 255.0),
        gap: scale(base, 0.45, 0.0),
        deep: scale(base, 0.38, 0.0),
    }
}

/// A profile of a solid of revolution about the y axis: its (radius,
/// height) points from where the knitting starts, heights falling.
struct Profile {
    points: Vec<[f64; 2]>,
    /// Each point's distance along the surface from the first.
    along: Vec<f64>,
}

impl Profile {
    fn new(points: Vec<[f64; 2]>) -> Self {
        let mut along = vec![0.0];
        for w in points.windows(2) {
            let (dr, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
            assert!(dy < 0.0, "heights fall along a profile");
            along.push(along[along.len() - 1] + (dr * dr + dy * dy).sqrt());
        }
        Self { points, along }
    }

    /// The radius at distance `s` along the surface.
    fn radius_at(&self, s: f64) -> f64 {
        let last = self.points.len() - 1;
        let i = (1..=last).find(|&i| self.along[i] >= s).unwrap_or(last);
        let t = ((s - self.along[i - 1]) / (self.along[i] - self.along[i - 1])).clamp(0.0, 1.0);
        self.points[i - 1][0] + (self.points[i][0] - self.points[i - 1][0]) * t
    }

    /// The distance along the surface where the front's centre line is at
    /// height `y`, or `None` outside the profile.
    fn along_at_height(&self, y: f64) -> Option<f64> {
        self.points
            .windows(2)
            .zip(self.along.windows(2))
            .find_map(|(p, s)| {
                (y <= p[0][1] && y >= p[1][1])
                    .then(|| s[0] + (s[1] - s[0]) * (p[0][1] - y) / (p[0][1] - p[1][1]))
            })
    }

    fn rows(&self) -> usize {
        (self.along[self.along.len() - 1] / ROW).ceil() as usize
    }

    /// The row table: each row's decrease by its middle's radius, its yarn
    /// by `yarn`.
    fn row_table(&self, yarn: impl Fn(usize) -> usize) -> Vec<KnitRow> {
        let widest = self.points.iter().map(|p| p[0]).fold(0.0, f64::max);
        (0..self.rows())
            .map(|k| KnitRow {
                yarn: yarn(k),
                decrease: Decrease::at(self.radius_at((k as f64 + 0.5) * ROW), widest),
            })
            .collect()
    }

    /// The knitted solid, `segments` vertices round each round, the
    /// round's start at the back and its angle rising to the viewer's
    /// right on the front. A point of radius 0 is a pole, with a vertex
    /// for each column there.
    fn mesh(&self, segments: usize) -> Mesh {
        let p = &self.points;
        let n = p.len();
        // Each segment's outward normal in the (radius, height) plane; the
        // profile runs down, so outward is the tangent turned clockwise.
        let segment_normal: Vec<[f64; 2]> = p
            .windows(2)
            .map(|w| {
                let (dr, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
                let l = (dr * dr + dy * dy).sqrt();
                [-dy / l, dr / l]
            })
            .collect();
        let mut mesh = Mesh {
            positions: Vec::new(),
            normals: Vec::new(),
            projection: Vec::new(),
            triangles: Vec::new(),
            textured_front: Vec::new(),
            pixel_finish: None,
            knit: Some(Vec::new()),
        };
        let mut ring_at = Vec::with_capacity(n);
        for i in 0..n {
            let [r, y] = p[i];
            let normal = if r == 0.0 {
                let up = segment_normal[i.min(n - 2)][1];
                [0.0, up.signum()]
            } else {
                let a = segment_normal[i.saturating_sub(1)];
                let b = segment_normal[i.min(n - 2)];
                let (nr, ny) = (a[0] + b[0], a[1] + b[1]);
                let l = (nr * nr + ny * ny).sqrt();
                [nr / l, ny / l]
            };
            ring_at.push(mesh.positions.len() as u32);
            for j in 0..segments {
                let angle = if r == 0.0 {
                    (j as f64 + 0.5) / segments as f64
                } else {
                    j as f64 / segments as f64
                };
                let theta = 2.0 * PI * angle + PI;
                let (s, c) = (math::sin(theta), math::cos(theta));
                let position = [r * s, y, r * c];
                mesh.positions.push(position);
                mesh.normals.push([normal[0] * s, normal[1], normal[0] * c]);
                mesh.projection.push([position[0], position[1]]);
                mesh.knit.as_mut().expect("set above").push(KnitCoord {
                    angle,
                    row: self.along[i] / ROW,
                    perimeter: 2.0 * PI * r / ROW,
                });
            }
        }
        for i in 0..n - 1 {
            for j in 0..segments {
                let k = (j + 1) % segments;
                let a = ring_at[i] + j as u32;
                let b = ring_at[i] + k as u32;
                let c = ring_at[i + 1] + j as u32;
                let d = ring_at[i + 1] + k as u32;
                if p[i][0] == 0.0 {
                    mesh.triangles.push([a, c, d]);
                } else if p[i + 1][0] == 0.0 {
                    mesh.triangles.push([a, c, b]);
                } else {
                    mesh.triangles.push([a, c, d]);
                    mesh.triangles.push([a, d, b]);
                }
            }
        }
        mesh.textured_front = vec![false; mesh.triangles.len()];
        mesh
    }
}

/// `steps` points of a quarter circle of radius `r` about (0, `centre`),
/// from its top down to its side.
fn quarter(r: f64, centre: f64, steps: usize) -> Vec<[f64; 2]> {
    (0..=steps)
        .map(|k| {
            let a = 0.5 * PI * k as f64 / steps as f64;
            [r * math::sin(a), centre + r * math::cos(a)]
        })
        .collect()
}

/// The tube: a round tip of radius 0.55 at height 6, tapering to radius 1
/// at its open root at height 0.
fn tube_profile() -> Profile {
    let (tip, root, length) = (0.55, 1.0, 6.0);
    let mut points = quarter(tip, length - tip, 8);
    let top = length - tip;
    for k in 1..=24 {
        let t = f64::from(k) / 24.0;
        points.push([tip + (root - tip) * t, top * (1.0 - t)]);
    }
    Profile::new(points)
}

/// The tube's yarn: its first three rows in the tip yarn, then every
/// third row in the stripe yarn.
fn tube_yarn_of(row: usize) -> usize {
    if row < 3 {
        2
    } else if row % 3 == 1 {
        1
    } else {
        0
    }
}

/// The ball: a sphere of radius 1.6, knitted from its top pole.
fn ball_profile() -> Profile {
    let mut points = quarter(1.6, 0.0, 12);
    points.extend(
        quarter(1.6, 0.0, 12)
            .iter()
            .rev()
            .skip(1)
            .map(|&[r, y]| [r, -y]),
    );
    Profile::new(points)
}

/// The crown: a dome of radius 1.6 over a short open side.
fn crown_profile() -> Profile {
    let mut points = quarter(1.6, 0.0, 14);
    points.push([1.6, -0.7]);
    Profile::new(points)
}

/// The flat circle: a low bump of radius 1.2, knitted from its middle.
fn circle_profile() -> Profile {
    Profile::new(
        (0..=12)
            .map(|k| {
                let f = f64::from(k) / 12.0;
                [1.2 * f, 0.3 * (1.0 - f * f)]
            })
            .collect(),
    )
}

/// `mesh` with each position and normal moved by `place` and `turn`.
fn placed(mut mesh: Mesh, place: impl Fn(V3) -> V3, turn: impl Fn(V3) -> V3) -> Mesh {
    for p in &mut mesh.positions {
        *p = place(*p);
    }
    for n in &mut mesh.normals {
        let t = turn(*n);
        let l = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
        *n = t.map(|v| v / l);
    }
    mesh.projection = mesh.positions.iter().map(|p| [p[0], p[1]]).collect();
    mesh
}

fn shifted(mesh: Mesh, by: V3) -> Mesh {
    placed(mesh, |p| [p[0] + by[0], p[1] + by[1], p[2] + by[2]], |n| n)
}

/// Where each part stands.
const BALL_AT: V3 = [-7.0, 1.6, 0.0];
const TUBE_AT: V3 = [-3.5, 0.0, 0.0];
const CROWN_AT: V3 = [3.5, 1.0, 0.0];
const CIRCLE_AT: V3 = [7.2, 2.0, 0.0];

/// The test's knitted parts and their materials, and the bones that bend
/// the second tube. With `knitted` off, every part keeps its mesh and
/// colour but has no knit coordinates and no yarn: the plain-yarn render
/// of parts knitted in one yarn each. With `striped` off, every part is
/// knitted in its own yarn alone.
fn fixture(knitted: bool, striped: bool) -> Model {
    let tube_p = tube_profile();
    let yarn = |base: Rgb, extra: Vec<Rgb>, rows: Vec<KnitRow>, columns: Columns| {
        let mut yarns = vec![tones(base)];
        yarns.extend(extra.into_iter().map(tones));
        Yarn::new(yarns, rows, columns)
    };
    let rounds = |front| Columns::Rounds { front, drift: 0.0 };
    let knit_material = |name, base, yarn: Yarn| {
        let m = Material::new(name, base, Finish::YARN, Emission::None);
        if knitted {
            m.with_yarn(yarn)
        } else {
            m
        }
    };
    let ball_p = ball_profile();
    let crown_p = crown_profile();
    let circle_p = circle_profile();
    let materials = vec![
        knit_material(
            "tube",
            TUBE_YARN,
            yarn(
                TUBE_YARN,
                vec![STRIPE_YARN, TIP_YARN],
                tube_p.row_table(|k| if striped { tube_yarn_of(k) } else { 0 }),
                rounds(TUBE_FRONT),
            ),
        ),
        knit_material(
            "ball",
            BALL_YARN,
            yarn(BALL_YARN, Vec::new(), ball_p.row_table(|_| 0), rounds(12)),
        ),
        knit_material(
            "crown",
            CROWN_YARN,
            yarn(CROWN_YARN, Vec::new(), crown_p.row_table(|_| 0), rounds(12)),
        ),
        knit_material(
            "circle",
            CIRCLE_YARN,
            yarn(
                CIRCLE_YARN,
                vec![STRIPE_YARN],
                circle_p.row_table(|k| usize::from(striped && k == 3)),
                Columns::Wedges,
            ),
        ),
        Material::new("felt", FELT, Finish::FELT, Emission::None),
        Material::new("thread", THREAD, Finish::THREAD, Emission::None),
    ];

    let tube_mesh = tube_p.mesh(48);
    let bent = tube_mesh.clone();
    // The bent tube's vertices follow the turning bone over its middle.
    let weights: Vec<[f64; 4]> = bent
        .positions
        .iter()
        .map(|p| {
            let w = ((p[1] - (BEND_JOINT[1] - 0.4)) / 0.8).clamp(0.0, 1.0);
            [1.0 - w, w, 0.0, 0.0]
        })
        .collect();
    let bent_skin = Skin::Skinned {
        joints: vec![[1, 2, 0, 0]; bent.positions.len()],
        weights,
    };
    let ball = shifted(ball_p.mesh(48), BALL_AT);
    let crown = shifted(crown_p.mesh(48), CROWN_AT);
    // The circle faces the viewer: its axis turned from +y to +z.
    let circle = placed(
        circle_p.mesh(48),
        |p| {
            [
                p[0] + CIRCLE_AT[0],
                -p[2] + CIRCLE_AT[1],
                p[1] + CIRCLE_AT[2],
            ]
        },
        |n| [n[0], -n[2], n[1]],
    );
    // A felt patch on the ball's front, a flattened dome.
    let patch_at = [BALL_AT[0] + 0.15, BALL_AT[1] + 0.45];
    let patch_z = |x: f64, y: f64| {
        let (dx, dy) = (x - BALL_AT[0], y - BALL_AT[1]);
        BALL_AT[2] + (1.6 * 1.6 - dx * dx - dy * dy).sqrt()
    };
    let felt = placed(
        avatar_3d::mesh::dome(0.45, 24, 4).expect("a dome"),
        |p| {
            let (x, y) = (p[0] + patch_at[0], -p[2] + patch_at[1]);
            [x, y, patch_z(x, y) - 0.02 + 0.18 * p[1]]
        },
        |n| [n[0] * 0.18, -n[2] * 0.18, n[1]],
    );
    // A thread smile below it.
    let path: Vec<V3> = (0..=10)
        .map(|k| {
            let t = f64::from(k) / 10.0 - 0.5;
            let (x, y) = (BALL_AT[0] + 1.1 * t, BALL_AT[1] - 0.55 + 0.5 * t * t);
            [x, y, patch_z(x, y) + 0.02]
        })
        .collect();
    let thread = tube(&path, 0.045, 8).expect("a thread tube");

    let strip = |mut mesh: Mesh| {
        if !knitted {
            mesh.knit = None;
        }
        mesh
    };
    let parts = vec![
        Part::new(
            "tube",
            0,
            strip(shifted(tube_mesh, TUBE_AT)),
            Skin::Rigid { bone: 0 },
        ),
        Part::new("bent tube", 0, strip(bent), bent_skin),
        Part::new("ball", 1, strip(ball), Skin::Rigid { bone: 0 }),
        Part::new("crown", 2, strip(crown), Skin::Rigid { bone: 0 }),
        Part::new("circle", 3, strip(circle), Skin::Rigid { bone: 0 }),
        Part::new("felt", 4, felt, Skin::Rigid { bone: 0 }),
        Part::new("thread", 5, thread, Skin::Rigid { bone: 0 }),
    ];
    let bones = vec![
        Bone::new("root", None, [0.0; 3]),
        Bone::new("tube", Some(0), [0.0; 3]),
        Bone::new("bend", Some(1), BEND_JOINT),
    ];
    // Any model's motion serves, as the tests set the pose's bones
    // themselves.
    let robot = avatar_3d::robot::build_with(&[7; GENOME_LEN], BuildOptions::untextured());
    Model::new(
        parts,
        materials,
        bones,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        robot.motion.clone(),
    )
}

/// The pose that bends the second tube's upper half to the right about
/// its joint and leaves everything else at rest.
fn pose(model: &Model) -> Pose {
    let robot = avatar_3d::robot::build_with(&[7; GENOME_LEN], BuildOptions::untextured());
    let mut pose = Actor::new(&robot, Mood::Neutral)
        .without_idle()
        .evaluate(0.0);
    let a = BEND_DEGREES.to_radians();
    let (s, c) = (math::sin(a), math::cos(a));
    let j = BEND_JOINT;
    #[rustfmt::skip]
    let bend = [
        c, s, 0.0, 0.0,
        -s, c, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        j[0], j[1], j[2], 1.0,
    ];
    pose.bones = vec![model.bones[0].rest, model.bones[1].rest, bend];
    pose.face = Mood::Neutral;
    pose.blink = 0.0;
    pose.speech = 0.0;
    pose
}

/// A camera looking at `target` from far along `from`, with a field of
/// view of one degree, so the frame is nearly a parallel projection, at
/// `per_unit` pixels per model unit at the target.
fn view(target: V3, from: V3, size: [u32; 2], per_unit: f64) -> View {
    let tan_half = math::tan(0.5_f64.to_radians());
    let distance = f64::from(size[1]) / per_unit / (2.0 * tan_half);
    let l = (from[0] * from[0] + from[1] * from[1] + from[2] * from[2]).sqrt();
    View {
        eye: [0, 1, 2].map(|k| target[k] + from[k] / l * distance),
        target,
        up: [0.0, 1.0, 0.0],
        fov_y_degrees: 1.0,
        aspect: f64::from(size[0]) / f64::from(size[1]),
        shift: [0.0, 0.0],
    }
}

/// The middle of the parts, and the frame size holding them all at
/// `per_unit` pixels a model unit.
const TARGET: V3 = [0.0, 3.0, 0.0];
fn frame_size(per_unit: f64) -> [u32; 2] {
    [(19.0 * per_unit) as u32, (7.5 * per_unit) as u32]
}

struct Drawn {
    renderer: Renderer,
    knitted: Model,
    plain: Model,
    knitted_gpu: GpuRobot,
    plain_gpu: GpuRobot,
    pose: Pose,
}

impl Drawn {
    /// The fixture knitted and plain, with stripes when `striped` is on.
    fn new(striped: bool) -> Self {
        let renderer = Renderer::new().expect("a GPU adapter and device");
        let knitted = fixture(true, striped);
        let plain = fixture(false, striped);
        let knitted_gpu = renderer.upload(&knitted);
        let plain_gpu = renderer.upload(&plain);
        let pose = pose(&knitted);
        Self {
            renderer,
            knitted,
            plain,
            knitted_gpu,
            plain_gpu,
            pose,
        }
    }

    /// The knitted parts (or the plain ones) seen from `from` at
    /// `per_unit` pixels a model unit, at knit detail size `detail`.
    fn draw(&self, knitted: bool, from: V3, per_unit: f64, detail: f64) -> Image {
        let size = frame_size(per_unit);
        let (robot, gpu) = if knitted {
            (&self.knitted, &self.knitted_gpu)
        } else {
            (&self.plain, &self.plain_gpu)
        };
        let scene = Scene {
            view: view(TARGET, from, size, per_unit),
            width: size[0],
            height: size[1],
            background: Background::Opaque(BACKGROUND),
            shadows: false,
            items: &[Item {
                robot,
                gpu,
                pose: &self.pose,
                offset: [0.0; 3],
                knit_detail_px: detail,
            }],
        };
        self.renderer.render(&scene).unwrap_or_else(|error| {
            panic!(
                "the frame reads back: {error}; lost: {:?}",
                self.renderer.device_lost_reason()
            )
        })
    }
}

/// From the front, a little to the right and above.
const THREE_QUARTER: V3 = [0.25, 0.3, 1.0];
/// Straight from the front.
const FRONT: V3 = [0.0, 0.0, 1.0];
/// From behind, where each round starts.
const BEHIND: V3 = [-0.25, 0.3, -1.0];

/// How many pixels of two frames of one size differ, how many of those
/// are brighter in `b` in some channel, and by how many levels at most.
fn differences(a: &Image, b: &Image) -> (usize, usize, u8) {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let mut differ = 0;
    let mut brighter = 0;
    let mut most = 0;
    for (p, q) in a.pixels.chunks(4).zip(b.pixels.chunks(4)) {
        if p != q {
            differ += 1;
            let lighter = q.iter().zip(p).map(|(q, p)| q.saturating_sub(*p)).max();
            if let Some(levels @ 1..) = lighter {
                brighter += 1;
                most = most.max(levels);
            }
        }
    }
    (differ, brighter, most)
}

/// Under a knit detail size of 56, and wherever the rows are under 2.5 px
/// on screen whatever the detail size, a knitted part is exactly its
/// plain-yarn render. In the grooves' tier the rows show as grooves
/// darker than the plain yarn and nothing lighter, but for rounding: the
/// shading's floating-point arithmetic may light paint a hair darker a
/// hair more, which at the edge of an 8-bit level shows one level lighter
/// (lavapipe does so on a few pixels). From 100 the stitches show too,
/// lighter and darker.
#[test]
#[ignore = "needs a GPU adapter"]
fn the_knit_is_plain_yarn_below_56_and_on_rows_under_2_5_px() {
    let d = Drawn::new(false);
    for from in [THREE_QUARTER, BEHIND] {
        // 60 px a unit: rows 15 px tall where they face the viewer.
        let plain = d.draw(false, from, 60.0, 0.0);
        for detail in [0.0, 40.0, 55.9] {
            let knitted = d.draw(true, from, 60.0, detail);
            assert_eq!(
                differences(&plain, &knitted),
                (0, 0, 0),
                "detail {detail} from {from:?}"
            );
        }
        let grooves = d.draw(true, from, 60.0, 56.0);
        let (differ, brighter, most) = differences(&plain, &grooves);
        assert!(differ > 1000, "the grooves show: {differ} pixels");
        assert!(
            most <= 1 && brighter * 1000 <= differ,
            "the grooves only darken: {brighter} of {differ} pixels lighter, by up to {most} levels"
        );
        assert_eq!(grooves.pixels, d.draw(true, from, 60.0, 99.9).pixels);
        let stitches = d.draw(true, from, 60.0, 100.0);
        let (differ, brighter, _) = differences(&grooves, &stitches);
        assert!(differ > 10_000, "the stitches show: {differ} pixels");
        assert!(brighter > 1000, "the lit legs show: {brighter} pixels");

        // 5 px a unit: rows 1.25 px tall where they face the viewer at
        // rest, and under 2.5 px where the bend stretches the tube.
        let plain = d.draw(false, from, 5.0, 0.0);
        for detail in [56.0, 100.0, 256.0] {
            let knitted = d.draw(true, from, 5.0, detail);
            assert_eq!(
                differences(&plain, &knitted),
                (0, 0, 0),
                "small rows at detail {detail} from {from:?}"
            );
        }
    }
}

/// The straight tube's front centre line, in the plain tier from the
/// front, shows each row in its own yarn: the tip yarn's three rows, then
/// a stripe on every third row, with no stripe straying into the rows
/// beside it.
#[test]
#[ignore = "needs a GPU adapter"]
fn stripes_lie_on_whole_rows() {
    let d = Drawn::new(true);
    let per_unit = 60.0;
    let image = d.draw(true, FRONT, per_unit, 0.0);
    let profile = tube_profile();
    let column = ((TUBE_AT[0] - TARGET[0]) * per_unit + f64::from(image.width) / 2.0) as u32;
    let mut seen = [0; 3];
    for y in 0..image.height {
        let model_y = TARGET[1] + (f64::from(image.height) / 2.0 - (f64::from(y) + 0.5)) / per_unit;
        let Some(along) = profile.along_at_height(model_y - TUBE_AT[1]) else {
            continue;
        };
        let row = along / ROW;
        let inside = row - row.floor();
        if !(0.2..=0.8).contains(&inside) {
            continue;
        }
        let at = 4 * (y * image.width + column) as usize;
        let [r, g, b] = [0, 1, 2].map(|k| i32::from(image.pixels[at + k]));
        let shows = if r > g + 20 && r > b + 20 {
            1
        } else if b > r + 20 && b > g + 20 {
            2
        } else if g > r + 20 && g > b + 20 {
            0
        } else {
            panic!("pixel ({column}, {y}) is no yarn's colour: {r} {g} {b}")
        };
        let want = tube_yarn_of(row.floor() as usize);
        assert_eq!(shows, want, "row {row:.2} at pixel row {y}");
        seen[shows] += 1;
    }
    assert!(
        seen.iter().all(|&n| n > 10),
        "every yarn was seen: {seen:?}"
    );
}

/// Writes the review sheet when `KNIT_SHEET` names a file: from three
/// quarters and from behind at detail 256 and 60 px a unit, from three
/// quarters in the grooves' tier (detail 80) and in plain yarn (detail
/// 40), and small, at 16 px a unit, at detail 256.
#[test]
#[ignore = "needs a GPU adapter; writes the review sheet named by KNIT_SHEET"]
fn knit_review_sheet() {
    let Some(path) = std::env::var_os("KNIT_SHEET") else {
        eprintln!("skipped: KNIT_SHEET names no file");
        return;
    };
    let d = Drawn::new(true);
    let frames = [
        d.draw(true, THREE_QUARTER, 60.0, 256.0),
        d.draw(true, BEHIND, 60.0, 256.0),
        d.draw(true, THREE_QUARTER, 60.0, 80.0),
        d.draw(true, THREE_QUARTER, 60.0, 40.0),
        d.draw(true, THREE_QUARTER, 16.0, 256.0),
    ];
    let width = frames.iter().map(|f| f.width).max().expect("frames");
    let height: u32 = frames.iter().map(|f| f.height).sum();
    let mut pixels = Vec::with_capacity((4 * width * height) as usize);
    for f in &frames {
        for row in f.pixels.chunks(4 * f.width as usize) {
            pixels.extend_from_slice(row);
            for _ in f.width..width {
                pixels.extend_from_slice(&[BACKGROUND.r, BACKGROUND.g, BACKGROUND.b, 255]);
            }
        }
    }
    let file = std::fs::File::create(&path).expect("the sheet's file");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("a PNG header");
    writer
        .write_image_data(&pixels)
        .expect("the sheet's pixels");
    eprintln!("wrote {} ({width} x {height})", path.to_string_lossy());
}
