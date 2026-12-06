//! The pixel finish on a GPU, on a hand-made voxel fixture: each face in
//! the flat colour of the direction it faced at rest, crisp texels, and
//! step lines in the outline colour only where faces of different
//! directions meet. Worker sandboxes and build servers may have no GPU
//! adapter, so the test is ignored there; run it on a machine with one:
//!
//! ```text
//! cargo test -p cortexkit-avatar-3d-wgpu --test render pixel -- --ignored
//! ```

use std::collections::{HashMap, HashSet};

use avatar_3d::mesh::{Direction, Mesh, QuadCorner};
use avatar_3d::model::{
    Bone, BuildOptions, DirectionColours, Emission, Finish, Material, Model, Part, Skin, Texture,
    TextureBinding, TextureContent, TextureSurface, FACE, STEP_LINE, TEXTURE_PX_MIN,
};
use avatar_3d::motion::Actor;
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Image, Item, Renderer, Scene};
use avatar_small_robots::{Mood, Rgb, GENOME_LEN};

/// A unit voxel, by its low corner, in voxels; one voxel is one model
/// unit.
type Cell = [i32; 3];

/// A point or direction in model units.
type V3 = [f64; 3];

/// The most a step line's pixel may differ from the outline colour in any
/// channel: one, in case a GPU's sRGB encoding rounds the other way. Face
/// colours are checked exactly. Pixels that a face's own edge crosses are
/// not judged, as multisampling mixes them with whatever lies beyond.
const LINE_TOLERANCE: u8 = 1;

/// The face texture's canvas edge in voxels: 32 cells, as a Pixel
/// critter's face canvas is, so at [`TEXTURE_PX_MIN`] each voxel holds two
/// texels a side.
const CANVAS: u32 = 32;

/// The voxel the pose turns 90 degrees about y, on a bone of its own whose
/// joint is its centre.
const TURNED: Cell = [11, 0, 0];

const fn rgb(hex: u32) -> Rgb {
    Rgb {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
    }
}

/// The frame's background, unlike any colour the fixture shows.
const BACKGROUND: Rgb = rgb(0x202430);

/// The colour of the face texture's opaque cells.
const TEXEL: Rgb = rgb(0x3050d0);

/// The static part's voxels: a 3 × 2 × 1 block; beside it on the right a
/// column one voxel deeper, a one-voxel step; and apart from both an L of
/// five voxels, whose bottom row's top border is a step over its last voxel
/// and lies flush with the row above over the rest.
fn blocks() -> HashSet<Cell> {
    let mut cells = HashSet::new();
    for x in 0..3 {
        for y in 0..2 {
            cells.insert([x, y, 0]);
        }
    }
    cells.insert([3, 0, 0]);
    cells.insert([3, 0, 1]);
    for (x, y) in [(6, 0), (7, 0), (8, 0), (6, 1), (7, 1)] {
        cells.insert([x, y, 0]);
    }
    cells
}

/// Whether a face of the static part shows the face texture: the block's
/// front.
fn textured(face: &UnitFace) -> bool {
    face.direction == Direction::Front && face.cell[0] < 3 && face.cell[2] == 0
}

/// Whether the face texture is opaque over a cell of the block's front:
/// a checkerboard, so colour changes at every cell boundary.
fn opaque_cell(x: u32, y: u32) -> bool {
    x < 3 && y < 2 && (x + y).is_multiple_of(2)
}

/// A direction's outward normal and its in-plane axes u and v, as voxel
/// steps.
fn axes(direction: Direction) -> (Cell, Cell, Cell) {
    match direction {
        Direction::Front => ([0, 0, 1], [1, 0, 0], [0, 1, 0]),
        Direction::Back => ([0, 0, -1], [1, 0, 0], [0, 1, 0]),
        Direction::Top => ([0, 1, 0], [1, 0, 0], [0, 0, 1]),
        Direction::Underside => ([0, -1, 0], [1, 0, 0], [0, 0, 1]),
        Direction::Right => ([1, 0, 0], [0, 0, 1], [0, 1, 0]),
        Direction::Left => ([-1, 0, 0], [0, 0, 1], [0, 1, 0]),
    }
}

fn plus(a: Cell, b: Cell) -> Cell {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn minus(a: Cell) -> Cell {
    [-a[0], -a[1], -a[2]]
}

fn along(a: Cell, axis: Cell) -> i32 {
    a[0] * axis[0].abs() + a[1] * axis[1].abs() + a[2] * axis[2].abs()
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    a.map(|v| v / l)
}

fn mix(a: V3, b: V3, t: f64) -> V3 {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

/// One exposed unit face of a voxel.
#[derive(Clone, Copy, Debug)]
struct UnitFace {
    cell: Cell,
    direction: Direction,
    /// Its corners at rest at (u, v) = (0, 0), (1, 0), (1, 1) and (0, 1).
    corners: [V3; 4],
    /// Whether each edge is a step: where u is 0, where u is 1, where v is
    /// 0 and where v is 1, as [`QuadCorner::steps`] orders them.
    steps: [bool; 4],
}

/// Every exposed unit face of `cells`, with its step edges: an edge is
/// flush where the face across it lies in the same plane and faces the
/// same way, and a step everywhere else.
fn unit_faces(cells: &HashSet<Cell>) -> Vec<UnitFace> {
    let mut sorted: Vec<Cell> = cells.iter().copied().collect();
    sorted.sort();
    let mut out = Vec::new();
    for direction in Direction::ALL {
        let (n, u, v) = axes(direction);
        for &cell in &sorted {
            if cells.contains(&plus(cell, n)) {
                continue;
            }
            let flush = |e: Cell| {
                cells.contains(&plus(cell, e)) && !cells.contains(&plus(plus(cell, e), n))
            };
            let steps = [minus(u), u, minus(v), v].map(|e| !flush(e));
            let low = [0, 1, 2].map(|k| f64::from(cell[k] + n[k].max(0)));
            let corner =
                |a: i32, b: i32| [0, 1, 2].map(|k| low[k] + f64::from(a * u[k] + b * v[k]));
            out.push(UnitFace {
                cell,
                direction,
                corners: [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)],
                steps,
            });
        }
    }
    out
}

/// The faces as one mesh with the pixel finish's data. Each row of faces
/// along u is merged into one quad for as long as the faces lie in one
/// plane, their v edges keep the same steps and they keep the same
/// textured-front tag, as greedy meshing merges them, so a border whose
/// step status changes along a row is split there. Also returns each
/// quad's extent along u.
fn merged_mesh(faces: &[UnitFace], tagged: impl Fn(&UnitFace) -> bool) -> (Mesh, Vec<u32>) {
    let key = |f: &UnitFace| {
        let (n, u, v) = axes(f.direction);
        (
            f.direction.index(),
            along(f.cell, n),
            along(f.cell, v),
            along(f.cell, u),
        )
    };
    let mut order: Vec<usize> = (0..faces.len()).collect();
    order.sort_by_key(|&i| key(&faces[i]));
    let mut runs: Vec<Vec<usize>> = Vec::new();
    for i in order {
        let face = &faces[i];
        if let Some(run) = runs.last_mut() {
            let last = &faces[*run.last().expect("runs are never empty")];
            let (a, b) = (key(last), key(face));
            if (a.0, a.1, a.2) == (b.0, b.1, b.2)
                && b.3 == a.3 + 1
                && last.steps[2..] == face.steps[2..]
                && tagged(last) == tagged(face)
            {
                run.push(i);
                continue;
            }
        }
        runs.push(vec![i]);
    }
    let mut mesh = Mesh {
        positions: Vec::new(),
        normals: Vec::new(),
        projection: Vec::new(),
        triangles: Vec::new(),
        textured_front: Vec::new(),
        pixel_finish: Some(Vec::new()),
        knit: None,
    };
    let mut extents = Vec::new();
    for run in runs {
        let (first, last) = (&faces[run[0]], &faces[run[run.len() - 1]]);
        let length = run.len() as u32;
        let corners = [
            first.corners[0],
            last.corners[1],
            last.corners[2],
            first.corners[3],
        ];
        let steps = [
            first.steps[0],
            last.steps[1],
            first.steps[2],
            first.steps[3],
        ];
        let at = [[0, 0], [length, 0], [length, 1], [0, 1]];
        let base = mesh.positions.len() as u32;
        for (p, at) in corners.into_iter().zip(at) {
            mesh.positions.push(p);
            mesh.normals.push(first.direction.normal());
            mesh.projection.push([p[0], p[1]]);
            mesh.pixel_finish
                .as_mut()
                .expect("set above")
                .push(QuadCorner {
                    direction: first.direction,
                    at,
                    extent: [length, 1],
                    steps,
                });
        }
        // u × v points along the normal for some directions and against
        // it for the others; either way the triangles face out.
        let (n, u, v) = axes(first.direction);
        let cross = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let outward = cross[0] * n[0] + cross[1] * n[1] + cross[2] * n[2] > 0;
        let triangles = if outward {
            [[0, 1, 2], [0, 2, 3]]
        } else {
            [[0, 2, 1], [0, 3, 2]]
        };
        for t in triangles {
            mesh.triangles.push(t.map(|i| base + i));
            mesh.textured_front.push(tagged(first));
        }
        extents.push(length);
    }
    (mesh, extents)
}

/// A unit face where the pose puts it, and what it should show.
struct Seen {
    part: usize,
    face: UnitFace,
    /// Its corners and outward normal as posed.
    corners: [V3; 4],
    normal: V3,
    /// The colour its inside shows: its rest direction's, or the face
    /// texture's where that is opaque.
    colour: Rgb,
    outline: Rgb,
}

/// The test's creature, pose and what each face should show.
struct Fixture {
    model: Model,
    pose: avatar_3d::motion::Pose,
    seen: Vec<Seen>,
    /// Every voxel as posed, as its lowest and highest corners.
    solids: Vec<[V3; 2]>,
    /// The colours of the static part and of the turned voxel.
    sets: [DirectionColours; 2],
    /// The extents along u of the static part's merged quads facing the
    /// front in the L's bottom row.
    l_bottom_row: Vec<u32>,
}

/// The centre of the turned voxel, its bone's joint.
fn turn_joint() -> V3 {
    [f64::from(TURNED[0]) + 0.5, 0.5, 0.5]
}

/// A rest point or direction of the turned voxel as posed: turned 90
/// degrees about y round the joint, which takes +z to +x and −x to +z.
fn turned(p: V3, about: V3) -> V3 {
    let d = sub(p, about);
    [about[0] + d[2], about[1] + d[1], about[2] - d[0]]
}

fn fixture() -> Fixture {
    let block_cells = blocks();
    let turned_cells: HashSet<Cell> = [TURNED].into_iter().collect();
    let block_faces = unit_faces(&block_cells);
    let turned_faces = unit_faces(&turned_cells);
    let (block_mesh, extents) = merged_mesh(&block_faces, textured);
    let (turned_mesh, _) = merged_mesh(&turned_faces, |_| false);
    // The quads facing the front in the L's bottom row, in mesh order:
    // their first corner lies at y = 0 and x from 6 on.
    let corners = block_mesh.pixel_finish.as_ref().expect("built with it");
    let l_bottom_row = (0..extents.len())
        .filter(|q| {
            let p = block_mesh.positions[4 * q];
            corners[4 * q].direction == Direction::Front && p[1] == 0.0 && p[0] >= 6.0
        })
        .map(|q| extents[q])
        .collect();

    let sets = [
        DirectionColours::stepped(rgb(0xe8c050), rgb(0x5aa05a), rgb(0x1e3320)),
        DirectionColours::stepped(rgb(0xf0e0c8), rgb(0xff2020), rgb(0x3a0a10)),
    ];
    let finish = Finish::new("vinyl", 0.0).expect("a preset finish");
    let material = |name, set: DirectionColours| {
        Material::new(name, set.colour(Direction::Front), finish, Emission::None)
            .with_directions(set)
    };
    let materials = vec![material("blocks", sets[0]), material("turned", sets[1])];
    let joint = turn_joint();
    let bones = vec![
        Bone::new("root", None, [0.0; 3]),
        Bone::new("turn", Some(0), joint),
    ];
    let parts = vec![
        Part::new("blocks", 0, block_mesh, Skin::Rigid { bone: 0 }).with_face_slot(FACE),
        Part::new("turned", 1, turned_mesh, Skin::Rigid { bone: 1 }),
    ];
    let px = TEXTURE_PX_MIN;
    let per_cell = px / CANVAS;
    let pixels = (0..px * px)
        .flat_map(|i| {
            let (column, row) = (i % px, i / px);
            if opaque_cell(column / per_cell, row / per_cell) {
                [TEXEL.r, TEXEL.g, TEXEL.b, 255]
            } else {
                [0; 4]
            }
        })
        .collect();
    let binding = TextureBinding::new(
        0,
        TextureContent::Face {
            mood: Mood::Neutral,
            blinking: false,
        },
        TextureSurface::TexturedFront,
        [0.0, 0.0],
        CANVAS,
    );
    let textures = vec![Texture::new(binding, px, Some(pixels))];

    // Any model's motion serves, as the test sets the pose's bones itself.
    let robot = avatar_3d::robot::build_with(&[7; GENOME_LEN], BuildOptions::untextured());
    let mut pose = Actor::new(&robot, Mood::Neutral)
        .without_idle()
        .evaluate(0.0);
    let model = Model::new(
        parts,
        materials,
        bones,
        Vec::new(),
        Vec::new(),
        textures,
        robot.motion.clone(),
    );
    // The root rests; the turning bone's joint matrix is the translation
    // to its joint times a quarter turn about y, column-major.
    #[rustfmt::skip]
    let quarter_turn = [
        0.0, 0.0, -1.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        1.0, 0.0, 0.0, 0.0,
        joint[0], joint[1], joint[2], 1.0,
    ];
    pose.bones = vec![model.bones[0].rest, quarter_turn];
    pose.face = Mood::Neutral;
    pose.blink = 0.0;
    pose.speech = 0.0;

    let mut seen = Vec::new();
    for face in block_faces {
        let opaque = textured(&face) && opaque_cell(face.cell[0] as u32, face.cell[1] as u32);
        seen.push(Seen {
            part: 0,
            face,
            corners: face.corners,
            normal: face.direction.normal(),
            colour: if opaque {
                TEXEL
            } else {
                sets[0].colour(face.direction)
            },
            outline: sets[0].outline,
        });
    }
    for face in turned_faces {
        seen.push(Seen {
            part: 1,
            face,
            corners: face.corners.map(|p| turned(p, joint)),
            normal: turned(face.direction.normal(), [0.0; 3]),
            colour: sets[1].colour(face.direction),
            outline: sets[1].outline,
        });
    }
    // A cube turned a quarter turn about its own centre fills the same
    // box, so every voxel is posed where it rests.
    let solids = block_cells
        .iter()
        .chain(&turned_cells)
        .map(|c| {
            let lo = c.map(f64::from);
            [lo, lo.map(|v| v + 1.0)]
        })
        .collect();
    Fixture {
        model,
        pose,
        seen,
        solids,
        sets,
        l_bottom_row,
    }
}

/// A camera looking at `target` from far along `from`, with a field of
/// view of one degree, so the frame is nearly a parallel projection, at
/// `per_voxel` pixels per voxel at the target.
fn view(target: V3, from: V3, width: u32, height: u32, per_voxel: f64) -> View {
    let tan_half = avatar_svg::wild::math::tan(0.5_f64.to_radians());
    let distance = f64::from(height) / per_voxel / (2.0 * tan_half);
    let d = unit(from);
    View {
        eye: [0, 1, 2].map(|k| target[k] + d[k] * distance),
        target,
        up: [0.0, 1.0, 0.0],
        fov_y_degrees: 1.0,
        aspect: f64::from(width) / f64::from(height),
        shift: [0.0, 0.0],
    }
}

fn draw(renderer: &Renderer, f: &Fixture, gpu: &GpuRobot, view: View, size: [u32; 2]) -> Image {
    let scene = Scene {
        view,
        width: size[0],
        height: size[1],
        background: Background::Opaque(BACKGROUND),
        shadows: false,
        items: &[Item {
            robot: &f.model,
            gpu,
            pose: &f.pose,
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

/// The pixel at `x`, `y` of an image, or `None` off it.
fn pixel(image: &Image, x: f64, y: f64) -> Option<[u8; 3]> {
    if x < 0.0 || y < 0.0 || x >= f64::from(image.width) || y >= f64::from(image.height) {
        return None;
    }
    let at = 4 * (y as usize * image.width as usize + x as usize);
    Some([image.pixels[at], image.pixels[at + 1], image.pixels[at + 2]])
}

fn bytes(c: Rgb) -> [u8; 3] {
    [c.r, c.g, c.b]
}

/// Whether a solid other than the one `q` lies on hides `q` from `eye`:
/// whether the segment from `eye` to just short of `q` passes through any
/// voxel.
fn hidden(eye: V3, q: V3, solids: &[[V3; 2]]) -> bool {
    let d = sub(q, eye);
    solids.iter().any(|[lo, hi]| {
        let (mut t0, mut t1) = (0.0_f64, 1.0_f64 - 1e-6);
        for k in 0..3 {
            if d[k] == 0.0 {
                if eye[k] <= lo[k] || eye[k] >= hi[k] {
                    return false;
                }
            } else {
                let (a, b) = ((lo[k] - eye[k]) / d[k], (hi[k] - eye[k]) / d[k]);
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
            }
        }
        t0 < t1
    })
}

fn centre(s: &Seen) -> V3 {
    mix(s.corners[0], s.corners[2], 0.5)
}

/// Checks the pixels under points inside every face the view sees
/// squarely and unhidden, 0.3 of a voxel or more from its edges, so clear
/// of any step line: each is the face's colour exactly. Counts the pixels
/// checked by part and rest direction.
fn check_interiors(
    label: &str,
    image: &Image,
    view: &View,
    f: &Fixture,
    counts: &mut HashMap<(String, usize, Direction), usize>,
    failures: &mut Vec<String>,
) {
    for s in &f.seen {
        if dot(s.normal, unit(sub(view.eye, centre(s)))) < 0.3 {
            continue;
        }
        let du = sub(s.corners[1], s.corners[0]).map(|v| 0.15 * v);
        let dv = sub(s.corners[3], s.corners[0]).map(|v| 0.15 * v);
        for a in [0.3, 0.5, 0.7] {
            for b in [0.3, 0.5, 0.7] {
                let p = mix(
                    mix(s.corners[0], s.corners[1], a),
                    mix(s.corners[3], s.corners[2], a),
                    b,
                );
                let probes = [
                    p,
                    [0, 1, 2].map(|k| p[k] + du[k]),
                    [0, 1, 2].map(|k| p[k] - du[k]),
                    [0, 1, 2].map(|k| p[k] + dv[k]),
                    [0, 1, 2].map(|k| p[k] - dv[k]),
                ];
                if probes.iter().any(|q| hidden(view.eye, *q, &f.solids)) {
                    continue;
                }
                let [x, y] = view
                    .to_screen(p, image.width, image.height)
                    .expect("in front of the camera");
                let got = pixel(image, x, y);
                if got != Some(bytes(s.colour)) {
                    failures.push(format!(
                        "{label}: part {} {:?} face of {:?} at ({a}, {b}), pixel ({x:.1}, {y:.1}): {got:?}, not {:?}",
                        s.part,
                        s.face.direction,
                        s.face.cell,
                        bytes(s.colour)
                    ));
                }
                *counts
                    .entry((label.to_owned(), s.part, s.face.direction))
                    .or_default() += 1;
            }
        }
    }
}

/// What the scans across edges found.
#[derive(Debug, Default)]
struct Edges {
    /// Step edges scanned, and how many line pixels they showed.
    steps: usize,
    line_pixels: usize,
    /// Step edges whose scan showed no line pixel.
    steps_without_line: usize,
    /// Flush edges scanned, and the pixels checked on them.
    flush: usize,
    flush_pixels: usize,
}

/// In a view straight at the front, scans every face that faces the
/// front, unhidden, from its centre to the middle of each edge. Along a
/// step edge, pixels whose centre lies within [`STEP_LINE`] of the edge are
/// the outline colour (to [`LINE_TOLERANCE`]) and those beyond it the
/// face's colour; along a flush edge every pixel is the face's colour, up
/// to and over the edge when the face across it shows the same colour.
/// Pixels whose centre lies within a quarter pixel of the line's inner
/// border are not judged, nor, at a step, the pixel the edge crosses.
fn check_lines(image: &Image, view: &View, f: &Fixture, failures: &mut Vec<String>) -> Edges {
    let colour_at: HashMap<(usize, Cell, usize), Rgb> = f
        .seen
        .iter()
        .map(|s| ((s.part, s.face.cell, s.face.direction.index()), s.colour))
        .collect();
    let mut edges = Edges::default();
    let screen = |p: V3| {
        view.to_screen(p, image.width, image.height)
            .expect("in front of the camera")
    };
    for s in &f.seen {
        if s.normal[2] < 0.99 || hidden(view.eye, centre(s), &f.solids) {
            continue;
        }
        let c = s.corners;
        let middles = [
            mix(c[0], c[3], 0.5),
            mix(c[1], c[2], 0.5),
            mix(c[0], c[1], 0.5),
            mix(c[3], c[2], 0.5),
        ];
        let (_, u, v) = axes(s.face.direction);
        let across = [minus(u), u, minus(v), v];
        let sc = screen(centre(s));
        for k in 0..4 {
            let step = s.face.steps[k];
            // Flush across a face of the same colour: no pixel may differ,
            // the one on the edge included.
            let same_beyond = !step
                && s.part == 0
                && colour_at.get(&(
                    s.part,
                    plus(s.face.cell, across[k]),
                    s.face.direction.index(),
                )) == Some(&s.colour);
            let se = screen(middles[k]);
            let i = usize::from((se[1] - sc[1]).abs() > (se[0] - sc[0]).abs());
            let per_voxel = (se[i] - sc[i]).abs() / 0.5;
            let toward = (se[i] - sc[i]).signum();
            let fixed = sc[1 - i].floor() + 0.5;
            let (from, to) = (sc[i].floor() as i64, se[i].floor() as i64);
            let mut line_pixels = 0;
            let mut index = from;
            loop {
                let centre_at = index as f64 + 0.5;
                // The pixel centre's distance from the edge, into the face,
                // in voxels.
                let d = (se[i] - centre_at) * toward / per_voxel;
                let [x, y] = if i == 0 {
                    [centre_at, fixed]
                } else {
                    [fixed, centre_at]
                };
                let got = pixel(image, x, y);
                let quarter = 0.25 / per_voxel;
                let want_line = step && d < STEP_LINE - quarter;
                let judged = if step {
                    d >= 1.0 / per_voxel && (d < STEP_LINE - quarter || d > STEP_LINE + quarter)
                } else {
                    same_beyond || d >= 1.0 / per_voxel
                };
                if judged {
                    let ok = match got {
                        Some(p) if want_line => p
                            .iter()
                            .zip(bytes(s.outline))
                            .all(|(a, b)| a.abs_diff(b) <= LINE_TOLERANCE),
                        Some(p) => p == bytes(s.colour),
                        None => false,
                    };
                    if !ok {
                        failures.push(format!(
                            "front: part {} face of {:?}, edge {k} ({}), {d:.3} voxels in at ({x}, {y}): {got:?}, wanted {}",
                            s.part,
                            s.face.cell,
                            if step { "step" } else { "flush" },
                            if want_line { "the outline" } else { "the face colour" },
                        ));
                    }
                    if want_line {
                        line_pixels += 1;
                    } else if !step {
                        edges.flush_pixels += 1;
                    }
                }
                if index == to {
                    break;
                }
                index += toward as i64;
            }
            if step {
                edges.steps += 1;
                edges.line_pixels += line_pixels;
                if line_pixels == 0 {
                    edges.steps_without_line += 1;
                }
            } else {
                edges.flush += 1;
            }
        }
    }
    edges
}

/// Scans the block's textured front across its cell boundaries, along
/// rows and columns through the cells' middles: every pixel whose centre
/// lies more than a hundredth of a voxel from a cell boundary, and clear
/// of the step lines round the block, shows exactly the colour of the cell
/// it lies in, the texel's where the texture is opaque and the front's
/// elsewhere, so the texels' edges fall on the cells' edges with nothing
/// blended across them. Returns the pixels checked of each colour.
fn check_texels(image: &Image, view: &View, f: &Fixture, failures: &mut Vec<String>) -> [usize; 2] {
    let front = f.sets[0].colour(Direction::Front);
    let mut checked = [0; 2];
    let screen = |p: V3| {
        view.to_screen(p, image.width, image.height)
            .expect("in front of the camera")
    };
    // Rows through y = 0.5 and 1.5 across x from 0 to 3, then columns
    // through x = 0.5, 1.5 and 2.5 across y from 0 to 2.
    let scans: Vec<(usize, V3, V3, f64)> = [0.5, 1.5]
        .map(|y| (0, [0.0, y, 1.0], [3.0, y, 1.0], 3.0))
        .into_iter()
        .chain([0.5, 1.5, 2.5].map(|x| (1, [x, 0.0, 1.0], [x, 2.0, 1.0], 2.0)))
        .collect();
    for (i, start, end, length) in scans {
        let (s0, s1) = (screen(start), screen(end));
        let per_voxel = (s1[i] - s0[i]) / length;
        let margin = STEP_LINE + 2.0 / per_voxel.abs();
        let fixed = s0[1 - i].floor() + 0.5;
        let (lo, hi) = (
            s0[i].min(s1[i]).floor() as i64,
            s0[i].max(s1[i]).floor() as i64,
        );
        for index in lo..=hi {
            let centre_at = index as f64 + 0.5;
            // The pixel centre's place along the scan, in voxels from its
            // start.
            let t = (centre_at - s0[i]) / per_voxel;
            let fraction = t - t.floor();
            if t < margin || t > length - margin || !(0.01..=0.99).contains(&fraction) {
                continue;
            }
            let point = mix(start, end, t / length);
            let opaque = opaque_cell(point[0] as u32, point[1] as u32);
            let want = if opaque { TEXEL } else { front };
            let [x, y] = if i == 0 {
                [centre_at, fixed]
            } else {
                [fixed, centre_at]
            };
            let got = pixel(image, x, y);
            if got != Some(bytes(want)) {
                failures.push(format!(
                    "front: textured block at ({:.3}, {:.3}), pixel ({x}, {y}): {got:?}, not {:?}",
                    point[0],
                    point[1],
                    bytes(want)
                ));
            }
            checked[usize::from(!opaque)] += 1;
        }
    }
    checked
}

/// The pixel finish on a GPU, on a 3 × 2 × 1 block beside a one-voxel
/// step, an L whose bottom row's top border is a step over part of its
/// length and flush over the rest, and a voxel whose bone turns it 90
/// degrees about y. Seen from the front, from above right, from below
/// left behind and from the right:
///
/// - the inside of every face shows exactly its material's colour for the
///   direction it faced at rest: the front colour, or the side colours
///   stepped from the surface colour; and the block's textured cells the
///   texel;
/// - from the front, every step edge has a line [`STEP_LINE`] voxels wide
///   in the outline colour, to [`LINE_TOLERANCE`], and no flush edge
///   between coplanar voxels has one, merged or not;
/// - the face texture, read nearest-neighbour, changes colour exactly at
///   the cells' boundaries;
/// - the turned voxel's rest front, which faces +x as posed, shows its
///   front colour from the right, and its rest left, facing the front, its
///   left colour from the front, not the colours of where they face.
#[test]
#[ignore = "needs a GPU adapter"]
fn the_pixel_finish_shows_rest_colours_crisp_texels_and_lines_only_at_steps() {
    let f = fixture();
    let mut colours: Vec<[u8; 3]> = f
        .sets
        .iter()
        .flat_map(|s| s.colours.iter().chain([&s.outline]).map(|c| bytes(*c)))
        .chain([bytes(TEXEL), bytes(BACKGROUND)])
        .collect();
    let shown = colours.len();
    colours.sort();
    colours.dedup();
    assert_eq!(
        colours.len(),
        shown,
        "the fixture's colours are all distinct"
    );
    // The L's bottom row is split where its top border turns from flush
    // to a step: a quad two voxels long, then one.
    assert_eq!(f.l_bottom_row, [2, 1]);

    let renderer = Renderer::new().expect("a GPU adapter and device");
    println!(
        "adapter: {} ({:?})",
        renderer.adapter().name,
        renderer.adapter().backend
    );
    let gpu = renderer.upload(&f.model);
    let mut counts = HashMap::new();
    let mut failures = Vec::new();
    let target = [6.0, 1.0, 1.0];

    let front = view(target, [0.0, 0.0, 1.0], 448, 128, 32.0);
    let image = draw(&renderer, &f, &gpu, front, [448, 128]);
    check_interiors("front", &image, &front, &f, &mut counts, &mut failures);
    let edges = check_lines(&image, &front, &f, &mut failures);
    let texels = check_texels(&image, &front, &f, &mut failures);
    for (label, from) in [
        ("above right", [1.0, 0.8, 1.0]),
        ("below left behind", [-1.0, -0.8, -1.0]),
    ] {
        let v = view(target, from, 384, 320, 24.0);
        let image = draw(&renderer, &f, &gpu, v, [384, 320]);
        check_interiors(label, &image, &v, &f, &mut counts, &mut failures);
    }
    let right = view([12.0, 0.5, 0.5], [1.0, 0.0, 0.0], 128, 128, 32.0);
    let image = draw(&renderer, &f, &gpu, right, [128, 128]);
    check_interiors("right", &image, &right, &f, &mut counts, &mut failures);
    renderer.retire(gpu);

    assert!(
        failures.is_empty(),
        "{} pixels are wrong; the first:\n{}",
        failures.len(),
        failures[..failures.len().min(25)].join("\n")
    );
    let count = |label: &str, part: usize, d: Direction| {
        counts
            .get(&(label.to_owned(), part, d))
            .copied()
            .unwrap_or(0)
    };
    for d in Direction::ALL {
        let all: usize = ["front", "above right", "below left behind", "right"]
            .iter()
            .map(|l| count(l, 0, d))
            .sum();
        assert!(all > 0, "no face of the blocks facing {d:?} was checked");
    }
    assert!(
        count("right", 1, Direction::Front) > 0,
        "the turned voxel's rest front was not seen from the right"
    );
    assert!(
        count("front", 1, Direction::Left) > 0,
        "the turned voxel's rest left was not seen from the front"
    );
    assert_eq!(edges.steps_without_line, 0, "{edges:?}");
    assert!(edges.steps > 0 && edges.flush > 0, "{edges:?}");
    assert!(texels[0] > 0 && texels[1] > 0, "{texels:?}");
    println!(
        "edges: {edges:?}; texture pixels, texel and front: {texels:?}; interiors: {counts:?}"
    );
}
