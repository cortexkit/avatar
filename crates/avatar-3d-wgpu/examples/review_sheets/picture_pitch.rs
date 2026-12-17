//! The picture-pitch review sheets, drawn with `--picture-pitch DIR`: each
//! 3D type fitted to its own 2D picture as a phone shows it, seen from
//! straight in front at several camera pitches, beside the picture.
//!
//! For each type, at the version each writes today (Wild 4, the others
//! 2), the first four corpus genomes of `vectors/wild/` (their own ids,
//! not the flipped twins) are drawn in the Neutral and the Working mood,
//! each settled (the mood's pose from the start, idle off), in a phone's
//! view: a 288 pt square at 3 device pixels a point (864 px), in a view
//! grown round it by the type's margins measured facing front
//! ([`Kind::margins`]). Each mood has one sheet per type,
//! `picture-pitch-<type>-<mood>.png`, one row per genome, its columns:
//!
//! 1. the 2D picture at 864 px, drawn as `render_image` draws it, in the
//!    square;
//! 2. to 5. the 3D creature fitted to that picture, as the stage fits it
//!    ([`fit_at`]), at the pitches of [`PITCHES`] in order;
//! 6. and 7. the 2D picture and the 3D frame at the first and at the last
//!    pitch at 50% each.
//!
//! Each cell is the view drawn at 864 px a square and shrunk to a third,
//! so a square is 288 px, with the square outlined in grey, the 2D face's
//! height (the face anchor's place in the drawing) as a dashed red line
//! and the 3D face anchor's place as a blue cross.
//!
//! `picture-pitch.tsv` lists every cell's measures (see [`Measure`]) and
//! `picture-pitch-summary.tsv` their means, least and most over the
//! genomes for each type, mood and pitch, with the share of the face's
//! drop that the Working posture adds, and the heights of the 3D ground
//! shadow's disc and of the 2D picture's ground shadow.
//!
//! `before-after.png` shows, for each type, the genome whose face drop at
//! the first pitch is nearest the type's mean, in the Neutral mood: the 2D
//! picture, the 3D frame at the first pitch (the stage's picture fit
//! before it was made level) and at the last (level, as it fits now), with
//! the 2D face's height dashed; `before-after.tsv` names each row's
//! genome and its face's drop at both pitches.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use avatar_3d::model::camera::posed;
use avatar_3d::model::fit::{Margins, PictureFit, Square};
use avatar_3d::model::{BuildOptions, Model, MoodSet};
use avatar_3d::motion::{Actor, Pose};
use avatar_3d_wgpu::frame::{anchor, shadow};
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, Image, Item, Renderer, Scene};
use avatar_raster::{rasterize_tree, GroundShadow, ImageOptions};
use avatar_small_robots::{mood_name, Mood, GENOME_LEN};
use avatar_svg::wild::Generation;
use avatar_svg::RenderTree;

use crate::picture_fit::{blend, fit_at};
use crate::robots::BACKGROUND;
use crate::sheet::Sheet;

/// The picture's square edge in points, as the phone app's page for one
/// agent shows it.
const SQUARE_PT: f64 = 288.0;

/// Device pixels per point.
const DEVICE_SCALE: f64 = 3.0;

/// The picture's square edge in device pixels.
const EDGE_PX: u32 = 864;

/// How many times smaller a sheet cell is than the frame drawn.
const SHRINK: u32 = 3;

/// The pitches compared, in degrees above the floor: the stage camera's
/// today first.
const PITCHES: [f64; 4] = [12.0, 8.0, 4.0, 0.0];

/// The moods drawn.
const MOODS: [Mood; 2] = [Mood::Neutral, Mood::Working];

/// How many corpus genomes each type shows.
const GENOMES: usize = 4;

/// The face texture size the creatures are built with.
const TEXTURE_PX: u32 = 512;

/// The least upward share of a surface's normal (its y over its length)
/// for the surface to count as a top: within about 45 degrees of facing
/// straight up.
const UP: f64 = 0.7;

/// A type as these sheets draw it.
struct Kind {
    name: &'static str,
    version: u32,
    /// The view's room round the square, as shares of its edge: the
    /// type's set measured facing front at 12 degrees, with left equal to
    /// right, which lets at most 2 of 2,000 genomes be drawn smaller than
    /// their picture, in
    /// `.cortexkit/internal-docs/research/picture-margins/`.
    margins: Margins,
    build: fn(&[u8; GENOME_LEN]) -> Model,
    tree: fn(&[u8; GENOME_LEN], Mood) -> RenderTree,
    knitted: bool,
}

const fn margins(top: f64, side: f64, bottom: f64) -> Margins {
    Margins {
        top,
        left: side,
        right: side,
        bottom,
    }
}

fn options() -> BuildOptions {
    BuildOptions::default()
        .with_texture_px(TEXTURE_PX)
        .with_moods(MoodSet::NONE.with(Mood::Neutral).with(Mood::Working))
}

fn robot(g: &[u8; GENOME_LEN]) -> Model {
    avatar_3d::robot::build_at(g, avatar_3d::robot::Version::V2, options())
}

fn wild(g: &[u8; GENOME_LEN]) -> Model {
    avatar_3d::wild::build_with(g, Generation::V4, options()).expect("a corpus genome builds")
}

fn wild_plus(g: &[u8; GENOME_LEN]) -> Model {
    avatar_3d::wild_plus::build_with(g, avatar_wild_plus::Version::V2, options())
        .expect("a corpus genome builds")
}

fn pixel_critters(g: &[u8; GENOME_LEN]) -> Model {
    avatar_3d::pixel_critters::build_with(g, avatar_3d::pixel_critters::Version::V2, options())
}

fn sprouts(g: &[u8; GENOME_LEN]) -> Model {
    avatar_3d::sprouts::build_with(g, avatar_sprouts::Version::V2, options())
        .expect("a corpus genome builds")
}

fn knitted_toys(g: &[u8; GENOME_LEN]) -> Model {
    avatar_3d::knitted_toys::build_detail(
        g,
        avatar_knitted_toys::layout::Version::V2,
        options(),
        EDGE_PX,
    )
    .expect("a corpus genome builds")
}

fn robot_tree(g: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    avatar_small_robots::render_tree_v2(g, mood, Some(EDGE_PX))
}

fn wild_tree(g: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    avatar_svg::wild::render_tree(g, mood, Generation::V4)
}

fn wild_plus_tree(g: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    avatar_wild_plus::render_tree_v2(g, mood, Some(EDGE_PX))
}

fn pixel_critters_tree(g: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    avatar_pixel_critters::render_tree_v2(g, mood)
}

fn sprouts_tree(g: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    avatar_sprouts::render_tree_v2(g, mood)
}

fn knitted_toys_tree(g: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    avatar_knitted_toys::render_tree_v2(g, mood, Some(EDGE_PX))
}

const KINDS: [Kind; 6] = [
    Kind {
        name: "small-robots",
        version: 2,
        margins: margins(0.32, 0.27, 0.18),
        build: robot,
        tree: robot_tree,
        knitted: false,
    },
    Kind {
        name: "wild",
        version: 4,
        margins: margins(0.45, 0.21, 0.14),
        build: wild,
        tree: wild_tree,
        knitted: false,
    },
    Kind {
        name: "wild-plus",
        version: 2,
        margins: margins(0.45, 0.22, 0.10),
        build: wild_plus,
        tree: wild_plus_tree,
        knitted: false,
    },
    Kind {
        name: "pixel-critters",
        version: 2,
        margins: margins(0.58, 0.45, 0.30),
        build: pixel_critters,
        tree: pixel_critters_tree,
        knitted: false,
    },
    Kind {
        name: "sprouts",
        version: 2,
        margins: margins(0.46, 0.22, 0.10),
        build: sprouts,
        tree: sprouts_tree,
        knitted: false,
    },
    Kind {
        name: "knitted-toys",
        version: 2,
        margins: margins(0.40, 0.36, 0.15),
        build: knitted_toys,
        tree: knitted_toys_tree,
        knitted: true,
    },
];

/// A phone's view of a type's creature: its size in device pixels and
/// where the picture's square sits in it.
#[derive(Clone, Copy)]
struct Phone {
    width: u32,
    height: u32,
    square: Square,
}

impl Phone {
    /// The square grown by `m`, sized in points as an app sizes it and
    /// then multiplied out to device pixels.
    fn of(m: Margins) -> Self {
        let size = |share: f64| (SQUARE_PT * share * DEVICE_SCALE).round() as u32;
        let edge = SQUARE_PT * DEVICE_SCALE;
        Self {
            width: size(1.0 + m.left + m.right),
            height: size(1.0 + m.top + m.bottom),
            square: Square {
                x: m.left * edge,
                y: m.top * edge,
                edge,
            },
        }
    }

    /// A sheet cell's width and height: the view shrunk [`SHRINK`] times.
    fn cell(&self) -> (u32, u32) {
        (self.width / SHRINK, self.height / SHRINK)
    }
}

/// What one 3D frame measures against its picture. Positions are in the
/// frame's device pixels, y down; shares are of the ink box's height in
/// the frame, positive downward.
struct Measure {
    kind: &'static str,
    version: u32,
    genome: String,
    mood: Mood,
    pitch: f64,
    /// The fitted camera's [`avatar_3d::model::fit::Fitted::scale`]: 1
    /// unless the view was too small for the creature's margins.
    scale: f64,
    /// The neutral picture's ink box: left, top, right, bottom.
    ink: [f64; 4],
    /// The face anchor's place in the 2D drawing.
    face_2d: [f64; 2],
    /// The face anchor's place in the 3D frame, in the mood's pose.
    face_3d: [f64; 2],
    /// The posed 3D vertices' box: left, top, right, bottom.
    silhouette: [f64; 4],
    /// The share of the creature's drawn pixels that show a top surface
    /// (a normal within about 45 degrees of straight up, [`UP`]) above the
    /// 3D face.
    top_share: f64,
    /// That top surface's mean height over the pixel columns it shows in.
    top_band: f64,
    /// The 3D ground shadow's height in the frame: its disc's front and
    /// back edge projected, in device pixels.
    shadow_3d: f64,
    /// The 2D picture's ground shadow's height: the rows the picture
    /// drawn with and without it differ in, in device pixels.
    shadow_2d: f64,
}

impl Measure {
    fn ink_height(&self) -> f64 {
        self.ink[3] - self.ink[1]
    }

    /// How far below its place in the drawing the 3D face is drawn.
    fn drop(&self) -> f64 {
        (self.face_3d[1] - self.face_2d[1]) / self.ink_height()
    }

    /// How far below the ink box's top, bottom and horizontal centre the
    /// 3D silhouette's top, bottom and centre are drawn (right for the
    /// centre).
    fn errors(&self) -> [f64; 3] {
        let (s, i, h) = (self.silhouette, self.ink, self.ink_height());
        [
            (s[1] - i[1]) / h,
            (s[3] - i[3]) / h,
            (0.5 * (s[0] + s[2]) - 0.5 * (i[0] + i[2])) / h,
        ]
    }
}

const TSV_HEADER: &str = "type\tversion\tgenome\tmood\tpitch\tscale\tink_left\tink_top\tink_right\tink_bottom\tface2d_x\tface2d_y\tface3d_x\tface3d_y\tface_drop\tsil_top_err\tsil_bottom_err\tsil_centre_err\ttop_share\ttop_band\tshadow3d\tshadow2d\n";

impl Measure {
    fn tsv(&self) -> String {
        let [t, b, c] = self.errors();
        format!(
            "{}\t{}\t{}\t{}\t{}\t{:.6}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\n",
            self.kind,
            self.version,
            self.genome,
            mood_name(self.mood),
            self.pitch,
            self.scale,
            self.ink[0],
            self.ink[1],
            self.ink[2],
            self.ink[3],
            self.face_2d[0],
            self.face_2d[1],
            self.face_3d[0],
            self.face_3d[1],
            self.drop(),
            t,
            b,
            c,
            self.top_share,
            self.top_band,
            self.shadow_3d / self.ink_height(),
            self.shadow_2d / self.ink_height(),
        )
    }
}

/// A genome with its corpus id.
type Named = (String, Box<[u8; GENOME_LEN]>);

/// The first `GENOMES` corpus genomes, without the flipped twins.
fn corpus() -> Result<Vec<Named>, String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/wild");
    let mut names: Vec<String> = fs::read_dir(&dir)
        .map_err(|e| format!("read {}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".hex") && !n.ends_with("-flip.hex"))
        .collect();
    names.sort();
    names
        .into_iter()
        .take(GENOMES)
        .map(|name| {
            let hex = fs::read_to_string(dir.join(&name)).map_err(|e| format!("{name}: {e}"))?;
            let hex = hex.trim();
            let mut genome = Box::new([0_u8; GENOME_LEN]);
            for (i, byte) in genome.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)
                    .map_err(|e| format!("{name}: {e}"))?;
            }
            Ok((name.trim_end_matches(".hex").to_owned(), genome))
        })
        .collect()
}

/// An anchor's place in the model as built, before any pose: where the
/// builder put it from the 2D layout.
fn built_anchor(model: &Model, name: &str) -> Option<[f64; 3]> {
    let a = model.anchor(name)?;
    Some(match a.bone {
        Some(b) => {
            let joint = model.bones[b].joint;
            [0, 1, 2].map(|k| joint[k] + a.offset[k])
        }
        None => a.offset,
    })
}

/// Where a model point's x and y fall in the 2D picture drawn in the
/// phone's square, by the builder's map from drawing units to the model
/// ([`avatar_3d::model::Picture::to_model`]) undone.
fn in_picture(fit: &PictureFit, phone: &Phone, p: [f64; 3]) -> [f64; 2] {
    let pic = &fit.picture;
    let drawing = [
        p[0] / pic.scale + pic.origin[0],
        pic.origin[1] - p[1] / pic.scale,
    ];
    let s = phone.square;
    [
        s.x + drawing[0] / pic.canvas * s.edge,
        s.y + drawing[1] / pic.canvas * s.edge,
    ]
}

/// The height in pixels of the ground shadow `tree` draws at [`EDGE_PX`]:
/// the rows that differ between the picture drawn with and without it, 0
/// when it draws none.
fn picture_shadow(tree: &RenderTree) -> Result<f64, String> {
    let draw = |ground_shadow| {
        let options = ImageOptions {
            ground_shadow,
            ..ImageOptions::default()
        };
        rasterize_tree(tree, EDGE_PX, &options).map_err(|e| format!("draw in 2D: {e:?}"))
    };
    let (with, without) = (draw(GroundShadow::Keep)?, draw(GroundShadow::Drop)?);
    let row = (EDGE_PX * 4) as usize;
    let rows: Vec<usize> = (0..EDGE_PX as usize)
        .filter(|&y| with.pixels[y * row..][..row] != without.pixels[y * row..][..row])
        .collect();
    Ok(match (rows.first(), rows.last()) {
        (Some(a), Some(b)) => (b - a + 1) as f64,
        _ => 0.0,
    })
}

/// The 2D picture of `tree` at [`EDGE_PX`] in the phone's square, over the
/// sheets' background.
fn picture_frame(tree: &RenderTree, phone: &Phone) -> Result<Image, String> {
    let raster = rasterize_tree(tree, EDGE_PX, &ImageOptions::default())
        .map_err(|e| format!("draw in 2D: {e:?}"))?;
    let back = [BACKGROUND.r, BACKGROUND.g, BACKGROUND.b, 255];
    let mut pixels = Vec::with_capacity((phone.width * phone.height * 4) as usize);
    for _ in 0..phone.width * phone.height {
        pixels.extend_from_slice(&back);
    }
    let (x0, y0) = (phone.square.x.round() as u32, phone.square.y.round() as u32);
    for (i, px) in raster.pixels.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (x0 + i as u32 % EDGE_PX, y0 + i as u32 / EDGE_PX);
        if x >= phone.width || y >= phone.height {
            continue;
        }
        // The raster is premultiplied: lay it over the background.
        let uncovered = 255 - u32::from(px[3]);
        let at = ((y * phone.width + x) * 4) as usize;
        for k in 0..3 {
            let over = u32::from(px[k]) + (u32::from(back[k]) * uncovered + 127) / 255;
            pixels[at + k] = over.min(255) as u8;
        }
    }
    Ok(Image {
        width: phone.width,
        height: phone.height,
        pixels,
    })
}

/// `image` shrunk [`SHRINK`] times, each pixel the mean of the block it
/// covers.
fn shrink(image: &Image) -> Image {
    let (w, h) = (image.width / SHRINK, image.height / SHRINK);
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0_u32; 4];
            for dy in 0..SHRINK {
                for dx in 0..SHRINK {
                    let at = (((y * SHRINK + dy) * image.width + x * SHRINK + dx) * 4) as usize;
                    for k in 0..4 {
                        sum[k] += u32::from(image.pixels[at + k]);
                    }
                }
            }
            let n = SHRINK * SHRINK;
            pixels.extend(sum.map(|s| ((s + n / 2) / n) as u8));
        }
    }
    Image {
        width: w,
        height: h,
        pixels,
    }
}

fn put(image: &mut Image, x: i64, y: i64, rgb: [u8; 3]) {
    if x >= 0 && y >= 0 && (x as u32) < image.width && (y as u32) < image.height {
        let at = ((y as u32 * image.width + x as u32) * 4) as usize;
        image.pixels[at..at + 3].copy_from_slice(&rgb);
    }
}

const GREY: [u8; 3] = [150, 150, 150];
const RED: [u8; 3] = [225, 30, 30];
const BLUE: [u8; 3] = [20, 80, 235];

/// Draws the marks on a cell: the square's outline, the 2D face's height
/// as a dashed line, and the 3D face's place as a cross when given. Every
/// place is in the full frame's pixels.
fn mark(cell: &mut Image, square: Square, face_2d: [f64; 2], face_3d: Option<[f64; 2]>) {
    let k = f64::from(SHRINK);
    let (x0, y0) = ((square.x / k).round() as i64, (square.y / k).round() as i64);
    let e = (square.edge / k).round() as i64;
    for i in 0..e {
        put(cell, x0 + i, y0, GREY);
        put(cell, x0 + i, y0 + e - 1, GREY);
        put(cell, x0, y0 + i, GREY);
        put(cell, x0 + e - 1, y0 + i, GREY);
    }
    dashed(cell, face_2d[1]);
    if let Some([fx, fy]) = face_3d {
        let (cx, cy) = ((fx / k).round() as i64, (fy / k).round() as i64);
        for d in -14..=14 {
            put(cell, cx + d, cy, BLUE);
            put(cell, cx + d, cy + 1, BLUE);
        }
        for d in -6..=6 {
            put(cell, cx, cy + d, BLUE);
            put(cell, cx + 1, cy + d, BLUE);
        }
    }
}

/// Draws the 2D face's height, `y` in the full frame's pixels, as a dashed
/// line across `cell`.
fn dashed(cell: &mut Image, y: f64) {
    let y = (y / f64::from(SHRINK)).round() as i64;
    for x in 0..i64::from(cell.width) {
        if x % 10 < 6 {
            put(cell, x, y, RED);
        }
    }
}

/// Writes `before-after.png`, one row per type, its genome in `chosen`
/// in the Neutral mood: the 2D picture, then the 3D frame at the first and
/// at the last pitch, each cropped to the box round what the row's three
/// frames draw (the dashed line aside) and centred in a cell as large as
/// the largest such box, with the 2D face's height dashed; and
/// `before-after.tsv`, naming each row's type and genome and its face's
/// drop at both pitches.
fn before_after(dir: &Path, chosen: &[(&str, String, [Image; 3], f64, f64)]) -> Result<(), String> {
    const PAD: u32 = 16;
    let back = [BACKGROUND.r, BACKGROUND.g, BACKGROUND.b, 255];
    // Each row's crop: left, top, right and bottom, exclusive at the end.
    let crops: Vec<[u32; 4]> = chosen
        .iter()
        .map(|(_, _, frames, _, _)| {
            let mut b = [u32::MAX, u32::MAX, 0, 0];
            for frame in frames {
                for (i, px) in frame.pixels.as_chunks::<4>().0.iter().enumerate() {
                    if px[..3] == back[..3] || px[..3] == RED {
                        continue;
                    }
                    let (x, y) = (i as u32 % frame.width, i as u32 / frame.width);
                    b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
                }
            }
            let (w, h) = (frames[0].width, frames[0].height);
            [
                b[0].saturating_sub(PAD),
                b[1].saturating_sub(PAD),
                (b[2] + PAD).min(w),
                (b[3] + PAD).min(h),
            ]
        })
        .collect();
    let cw = crops.iter().map(|c| c[2] - c[0]).max().unwrap_or(1);
    let ch = crops.iter().map(|c| c[3] - c[1]).max().unwrap_or(1);
    let mut sheet = Sheet::grid(3, chosen.len() as u32, cw, ch);
    let mut tsv = String::from("row\ttype\tgenome\tdrop_before\tdrop_after\n");
    for (row, ((kind, id, frames, before, after), crop)) in chosen.iter().zip(&crops).enumerate() {
        let (w, h) = (crop[2] - crop[0], crop[3] - crop[1]);
        let (x0, y0) = ((cw - w) / 2, (ch - h) / 2);
        for (column, frame) in frames.iter().enumerate() {
            let mut cell = Image {
                width: cw,
                height: ch,
                pixels: back.repeat((cw * ch) as usize),
            };
            for y in 0..h {
                let from = (((crop[1] + y) * frame.width + crop[0]) * 4) as usize;
                let to = (((y0 + y) * cw + x0) * 4) as usize;
                let n = (w * 4) as usize;
                cell.pixels[to..to + n].copy_from_slice(&frame.pixels[from..from + n]);
            }
            let (x, y) = Sheet::cell_origin(column as u32, row as u32, cw, ch);
            sheet.blit(&cell, x, y);
        }
        let _ = writeln!(tsv, "{row:02}\t{kind}\t{id}\t{before:.4}\t{after:.4}");
    }
    sheet.write_png(&dir.join("before-after.png"))?;
    fs::write(dir.join("before-after.tsv"), tsv).map_err(|e| e.to_string())
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The posed vertices' box through `view` in a frame `width` by `height`:
/// left, top, right, bottom.
fn silhouette(model: &Model, pose: &Pose, view: &View, width: u32, height: u32) -> [f64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for part in &model.parts {
        for i in 0..part.mesh.positions.len() {
            if let Some([x, y]) = view.to_screen(posed(model, part, i, pose), width, height) {
                b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            }
        }
    }
    b
}

/// How much top surface shows above `eye_line` (a height in a frame
/// `width` by `height`): by a depth test on the CPU at each pixel's
/// centre, the share of the drawn pixels whose nearest triangle faces up
/// ([`UP`]) and lie above the line, and those pixels' mean height in
/// pixels over the columns they show in.
fn top_surface(
    model: &Model,
    pose: &Pose,
    view: &View,
    width: u32,
    height: u32,
    eye_line: f64,
) -> (f64, f64) {
    let projector = view.projector();
    let n = (width * height) as usize;
    let mut nearest = vec![0.0_f64; n];
    let mut top: Vec<Option<bool>> = vec![None; n];
    for part in &model.parts {
        let points: Vec<[f64; 3]> = (0..part.mesh.positions.len())
            .map(|i| posed(model, part, i, pose))
            .collect();
        let screen: Vec<Option<[f64; 3]>> = points
            .iter()
            .map(|&p| {
                projector.project(p).map(|[x, y, d]| {
                    [
                        (x + 1.0) * 0.5 * f64::from(width),
                        (1.0 - y) * 0.5 * f64::from(height),
                        1.0 / d,
                    ]
                })
            })
            .collect();
        for tri in &part.mesh.triangles {
            let [Some(a), Some(b), Some(c)] = tri.map(|v| screen[v as usize]) else {
                continue;
            };
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area == 0.0 {
                continue;
            }
            // The triangle's normal, turned toward the eye.
            let [pa, pb, pc] = tri.map(|v| points[v as usize]);
            let mut normal = cross(sub(pb, pa), sub(pc, pa));
            if dot(normal, sub(view.eye, pa)) < 0.0 {
                normal = normal.map(|v| -v);
            }
            let length = dot(normal, normal).sqrt();
            let up = length > 0.0 && normal[1] / length >= UP;
            let xs = (a[0].min(b[0]).min(c[0]).floor().max(0.0) as u32)
                ..=(a[0].max(b[0]).max(c[0]).ceil().min(f64::from(width - 1)) as u32);
            let ys = (a[1].min(b[1]).min(c[1]).floor().max(0.0) as u32)
                ..=(a[1].max(b[1]).max(c[1]).ceil().min(f64::from(height - 1)) as u32);
            for y in ys {
                for x in xs.clone() {
                    let (px, py) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                    let w0 = ((b[0] - px) * (c[1] - py) - (b[1] - py) * (c[0] - px)) / area;
                    let w1 = ((c[0] - px) * (a[1] - py) - (c[1] - py) * (a[0] - px)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    // 1 / depth is linear across the screen: larger is nearer.
                    let near = w0 * a[2] + w1 * b[2] + w2 * c[2];
                    let at = (y * width + x) as usize;
                    if near > nearest[at] {
                        nearest[at] = near;
                        top[at] = Some(up && py < eye_line);
                    }
                }
            }
        }
    }
    let drawn = top.iter().filter(|t| t.is_some()).count();
    let tops = top.iter().filter(|t| **t == Some(true)).count();
    let columns = (0..width)
        .filter(|&x| (0..height).any(|y| top[(y * width + x) as usize] == Some(true)))
        .count();
    let share = tops as f64 / drawn.max(1) as f64;
    let band = tops as f64 / columns.max(1) as f64;
    (share, band)
}

/// One genome of one type built, uploaded and fitted at every pitch.
struct Creature {
    id: String,
    model: Model,
    gpu: avatar_3d_wgpu::GpuRobot,
    fits: Vec<PictureFit>,
}

/// One genome and mood's cells: the frames in sheet column order, marked,
/// the measure of each 3D frame, and the 2D picture and the 3D frames at
/// the first and the last pitch unmarked, with the 2D face's height.
struct Cells {
    frames: Vec<Image>,
    measures: Vec<Measure>,
    clean: [Image; 3],
    face_2d: [f64; 2],
}

/// One type's cells and measures for one genome and mood.
fn cells(
    renderer: &Renderer,
    kind: &Kind,
    phone: &Phone,
    genome: &[u8; GENOME_LEN],
    c: &Creature,
    mood: Mood,
) -> Result<Cells, String> {
    let (w, h) = (phone.width, phone.height);
    let (cw, ch) = phone.cell();
    let pose = Actor::new(&c.model, mood).without_idle().evaluate(0.0);
    let face = built_anchor(&c.model, "face").ok_or("no face anchor")?;
    let face_2d = in_picture(&c.fits[0], phone, face);
    let tree = (kind.tree)(genome, mood);
    let picture =
        picture_frame(&tree, phone).map_err(|e| format!("{} {}: {e}", kind.name, c.id))?;
    let shadow_2d = picture_shadow(&tree)?;
    let disc = shadow(&c.model, &pose);
    let small_picture = shrink(&picture);
    let mut frames = vec![small_picture.clone()];
    let mut measures = Vec::new();
    for (fit, pitch) in c.fits.iter().zip(PITCHES) {
        let fitted = fit
            .fit_within(f64::from(w), f64::from(h), phone.square, Some(EDGE_PX))
            .ok_or_else(|| format!("{} {} does not fit at {pitch}", kind.name, c.id))?;
        let view = View::from(&fitted.camera());
        let image = renderer
            .render(&Scene {
                view,
                width: w,
                height: h,
                background: Background::Opaque(BACKGROUND),
                shadows: true,
                items: &[Item {
                    robot: &c.model,
                    gpu: &c.gpu,
                    pose: &pose,
                    offset: [0.0; 3],
                    knit_detail_px: if kind.knitted {
                        f64::from(EDGE_PX)
                    } else {
                        0.0
                    },
                }],
            })
            .map_err(|e| format!("render {} {}: {e}", kind.name, c.id))?;
        let face_3d = view
            .to_screen(anchor(&c.model, &pose, "face").ok_or("no face")?, w, h)
            .ok_or("the face is behind the eye")?;
        let edge = |dz: f64| {
            let [x, y, z] = disc.centre;
            view.to_screen([x, y, z + dz], w, h).map_or(0.0, |p| p[1])
        };
        let shadow_3d = (edge(disc.radii[1]) - edge(-disc.radii[1])).abs();
        let ink_share = fit.picture.ink_in_square(Some(EDGE_PX));
        let s = phone.square;
        let ink = [
            s.x + ink_share[0] * s.edge,
            s.y + ink_share[1] * s.edge,
            s.x + ink_share[2] * s.edge,
            s.y + ink_share[3] * s.edge,
        ];
        let (top_share, band) = top_surface(
            &c.model,
            &pose,
            &view,
            cw,
            ch,
            face_3d[1] * f64::from(ch) / f64::from(h),
        );
        measures.push(Measure {
            kind: kind.name,
            version: kind.version,
            genome: c.id.clone(),
            mood,
            pitch,
            scale: fitted.scale(),
            ink,
            face_2d,
            face_3d,
            silhouette: silhouette(&c.model, &pose, &view, w, h),
            top_share,
            // The band was counted in cell pixels: back to frame pixels.
            top_band: band * f64::from(h) / f64::from(ch) / (ink[3] - ink[1]),
            shadow_3d,
            shadow_2d,
        });
        frames.push(shrink(&image));
    }
    let first = blend(&small_picture, &frames[1]);
    let last = blend(&small_picture, &frames[PITCHES.len()]);
    let clean = [
        small_picture.clone(),
        frames[1].clone(),
        frames[PITCHES.len()].clone(),
    ];
    frames.push(first);
    frames.push(last);
    for (i, frame) in frames.iter_mut().enumerate() {
        let face_3d = match i {
            0 => None,
            i if i <= PITCHES.len() => Some(measures[i - 1].face_3d),
            i if i == PITCHES.len() + 1 => Some(measures[0].face_3d),
            _ => Some(measures[PITCHES.len() - 1].face_3d),
        };
        mark(frame, phone.square, face_2d, face_3d);
    }
    Ok(Cells {
        frames,
        measures,
        clean,
        face_2d,
    })
}

/// The summary lines of one type: for each mood and pitch the face's
/// drop (mean, least, most), the silhouette's largest fit errors, the top
/// surface's mean share and band, and, for Working, the drop its posture
/// adds over Neutral at the same pitch and that as a share of Working's
/// whole drop.
fn summary(measures: &[Measure]) -> String {
    let mut out = String::new();
    for mood in MOODS {
        for pitch in PITCHES {
            let these: Vec<&Measure> = measures
                .iter()
                .filter(|m| m.mood == mood && m.pitch == pitch)
                .collect();
            if these.is_empty() {
                continue;
            }
            let n = these.len() as f64;
            let drops: Vec<f64> = these.iter().map(|m| m.drop()).collect();
            let mean = drops.iter().sum::<f64>() / n;
            let least = drops.iter().copied().fold(f64::INFINITY, f64::min);
            let most = drops.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let worst = |k: usize| {
                these
                    .iter()
                    .map(|m| m.errors()[k].abs())
                    .fold(0.0, f64::max)
            };
            let share = these.iter().map(|m| m.top_share).sum::<f64>() / n;
            let shadow_3d = these
                .iter()
                .map(|m| m.shadow_3d / m.ink_height())
                .sum::<f64>()
                / n;
            let shadow_2d = these
                .iter()
                .map(|m| m.shadow_2d / m.ink_height())
                .sum::<f64>()
                / n;
            let band = these.iter().map(|m| m.top_band).sum::<f64>() / n;
            let least_scale = these.iter().map(|m| m.scale).fold(1.0, f64::min);
            // The posture's part: Working's face against Neutral's, same
            // genome and pitch.
            let posture: Vec<f64> = these
                .iter()
                .filter_map(|m| {
                    let neutral = measures.iter().find(|o| {
                        o.mood == Mood::Neutral && o.pitch == m.pitch && o.genome == m.genome
                    })?;
                    Some((m.face_3d[1] - neutral.face_3d[1]) / m.ink_height())
                })
                .collect();
            let posture_mean = posture.iter().sum::<f64>() / posture.len().max(1) as f64;
            let posture_share = if mean.abs() > 1e-9 {
                posture_mean / mean
            } else {
                f64::NAN
            };
            let kind = these[0].kind;
            let _ = writeln!(
                out,
                "{kind}\t{}\t{pitch}\t{mean:.4}\t{least:.4}\t{most:.4}\t{:.4}\t{:.4}\t{:.4}\t{share:.4}\t{band:.4}\t{posture_mean:.4}\t{posture_share:.3}\t{least_scale:.4}\t{shadow_3d:.4}\t{shadow_2d:.4}",
                mood_name(mood),
                worst(0),
                worst(1),
                worst(2),
            );
        }
    }
    out
}

const SUMMARY_HEADER: &str = "type\tmood\tpitch\tdrop_mean\tdrop_least\tdrop_most\tsil_top_err_max\tsil_bottom_err_max\tsil_centre_err_max\ttop_share_mean\ttop_band_mean\tposture_drop_mean\tposture_share_of_drop\tleast_scale\tshadow3d_mean\tshadow2d_mean\n";

/// Draws every type's sheets and the measures into `dir`.
pub fn run(dir: &Path, wanted: &dyn Fn(&str) -> bool) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let renderer = Renderer::new().map_err(|e| e.to_string())?;
    eprintln!(
        "review_sheets: {} on {:?}",
        renderer.adapter().name,
        renderer.adapter().backend
    );
    let genomes = corpus()?;
    let mut tsv = String::from(TSV_HEADER);
    let mut summary_tsv = String::from(SUMMARY_HEADER);
    let mut chosen: Vec<(&str, String, [Image; 3], f64, f64)> = Vec::new();
    for kind in &KINDS {
        let name = format!("picture-pitch-{}", kind.name);
        if !wanted(&name) {
            continue;
        }
        let phone = Phone::of(kind.margins);
        let (cw, ch) = phone.cell();
        let columns = 1 + PITCHES.len() as u32 + 2;
        let mut sheets: Vec<Sheet> = MOODS
            .iter()
            .map(|_| Sheet::grid(columns, GENOMES as u32, cw, ch))
            .collect();
        let mut measures = Vec::new();
        // Each genome's neutral drop at the first pitch and its unmarked
        // frames, for the before-and-after sheet.
        let mut neutral: Vec<(f64, f64, [Image; 3], f64, String)> = Vec::new();
        for (row, (id, genome)) in genomes.iter().enumerate() {
            let model = (kind.build)(genome);
            let gpu = renderer.upload(&model);
            let fits = PITCHES.iter().map(|&p| fit_at(&model, p)).collect();
            let creature = Creature {
                id: id.clone(),
                model,
                gpu,
                fits,
            };
            for (sheet, mood) in sheets.iter_mut().zip(MOODS) {
                let Cells {
                    frames,
                    measures: these,
                    clean,
                    face_2d,
                } = cells(&renderer, kind, &phone, genome, &creature, mood)?;
                for (column, frame) in frames.iter().enumerate() {
                    let (x, y) = Sheet::cell_origin(column as u32, row as u32, cw, ch);
                    sheet.blit(frame, x, y);
                    let label = match column {
                        0 => format!("{row:02}"),
                        c if c <= PITCHES.len() => format!("{:02}", PITCHES[c - 1] as u32),
                        c if c == PITCHES.len() + 1 => format!("{:02}", PITCHES[0] as u32),
                        _ => format!("{:02}", PITCHES[PITCHES.len() - 1] as u32),
                    };
                    sheet.label(&label, i64::from(x) + 2, i64::from(y) + 2, 2);
                }
                if mood == Mood::Neutral {
                    let last = these[PITCHES.len() - 1].drop();
                    neutral.push((these[0].drop(), last, clean, face_2d[1], id.clone()));
                }
                measures.extend(these);
            }
            eprintln!("review_sheets: {} {id} done", kind.name);
        }
        for (sheet, mood) in sheets.iter().zip(MOODS) {
            let path = dir.join(format!("{name}-{}.png", mood_name(mood)));
            sheet.write_png(&path)?;
            eprintln!("review_sheets: wrote {}", path.display());
        }
        for m in &measures {
            tsv.push_str(&m.tsv());
        }
        let lines = summary(&measures);
        eprint!("{lines}");
        summary_tsv.push_str(&lines);
        // The genome whose drop at the first pitch is nearest the type's
        // mean stands for the type on the before-and-after sheet.
        let mean = neutral.iter().map(|n| n.0).sum::<f64>() / neutral.len().max(1) as f64;
        if let Some(i) = (0..neutral.len()).min_by(|&a, &b| {
            (neutral[a].0 - mean)
                .abs()
                .total_cmp(&(neutral[b].0 - mean).abs())
        }) {
            let (before, after, mut clean, face_2d, id) = neutral.swap_remove(i);
            for frame in &mut clean {
                dashed(frame, face_2d);
            }
            chosen.push((kind.name, id, clean, before, after));
        }
    }
    if !chosen.is_empty() {
        before_after(dir, &chosen)?;
    }
    fs::write(dir.join("picture-pitch.tsv"), tsv).map_err(|e| e.to_string())?;
    fs::write(dir.join("picture-pitch-summary.tsv"), summary_tsv).map_err(|e| e.to_string())?;
    Ok(())
}
