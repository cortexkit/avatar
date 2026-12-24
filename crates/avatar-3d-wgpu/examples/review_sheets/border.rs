//! The review sheets of the border and the ground shadow, drawn with
//! `--border DIR`: how each type looks with the dark line and the flat
//! shadow of its 2D drawing.
//!
//! For each of the six types, at the latest version the 3D draws, one row
//! per creature: those of the pictures the look was chosen from first, then
//! unpicked ones in seed order.
//!
//! - `<type>-views`: the 2D drawing; the 3D creature fitted to it; the 3D
//!   creature turned, from the side and from behind, seen a little from
//!   above; and waving, turned;
//! - `<type>-moods`: three of the creatures in the seven moods in `MOODS`
//!   order, fitted to their drawings;
//! - `<type>-close`: two of the creatures, straight on, turned and from
//!   behind, as large as a phone's page shows them, 864 px to the drawing's
//!   square;
//! - `dark`: one creature of each type on a dark page: the drawing, the
//!   fitted creature, turned, from behind and waving;
//! - `plaza` and `plaza-dark`: 42 creatures of all six types on one floor;
//! - `small`: each type at 48 px, the drawing beside the fitted creature,
//!   as it is and four times as large, every pixel a square.
//!
//! `creatures.tsv` lists which creature stands in which row.

use std::fs;
use std::path::Path;

use avatar_3d::model::fit::{PictureFit, Square};
use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::motion::{Actor, Pose, Reaction};
use avatar_3d_wgpu::plaza;
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Image, Item, Renderer, Scene};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::{Mood, Rgb, MOODS};
use avatar_svg::wild::{probe_genome, Generation};
use avatar_svg::RenderTree;

use crate::robots::{self, BACKGROUND};
use crate::sheet::Sheet;

/// The genome's length in bytes.
const GENOME_LEN: usize = 16_384;

/// The square a drawing fills in a cell of the view sheets, and the
/// room left round it, in pixels.
const EDGE: u32 = 288;
const ROOM: u32 = 36;

/// The edge the drawing's square has on a phone's page, in pixels.
const PHONE: u32 = 864;

/// A dark page.
const DARK: Rgb = Rgb {
    r: 0x17,
    g: 0x18,
    b: 0x1c,
};

/// Where the turned creatures are seen from, in degrees round and up.
const TURNED: (f64, f64) = (28.0, 12.0);
const SIDE: (f64, f64) = (90.0, 12.0);
const BEHIND: (f64, f64) = (205.0, 12.0);

/// How many rows a view sheet has.
const ROWS: usize = 8;

/// The plaza: how many creatures, and its frame.
const PLAZA: u64 = 42;
const PLAZA_SIZE: (u32, u32) = (1600, 1000);

/// The types, with the creatures their sheets start with.
const TYPES: [(&str, &[&str]); 6] = [
    ("small-robots", &["seed/4", "seed/1", "seed/11", "seed/16"]),
    ("wild", &["corpus/wild-port-0005", "corpus/wild-port-0077"]),
    ("wild-plus", &["corpus/wild-port-0022"]),
    ("sprouts", &["corpus/wild-port-0021"]),
    ("knitted-toys", &["corpus/wild-port-0005"]),
    ("pixel-critters", &["corpus/wild-port-0005"]),
];

/// The seed of the robots.
const ROBOT_SEED: u64 = 611;

/// The genome a creature's label names.
fn genome(label: &str) -> Result<Box<[u8; GENOME_LEN]>, String> {
    if let Some(index) = label.strip_prefix("seed/") {
        return Ok(robots::genome(ROBOT_SEED, index.parse().expect("a number")));
    }
    if let Some(seed) = label.strip_prefix("probe/") {
        return Ok(Box::new(probe_genome(seed.parse().expect("a number"))));
    }
    let id = label.strip_prefix("corpus/").expect("a corpus label");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../vectors/wild/{id}.hex"));
    let hex = fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let hex = hex.trim();
    let mut genome = Box::new([0_u8; GENOME_LEN]);
    for (i, byte) in genome.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(genome)
}

/// The model of `genome` as `kind`, its textures `px` pixels a side.
fn build(kind: &str, genome: &[u8; GENOME_LEN], px: u32) -> Model {
    let options = BuildOptions::default().with_texture_px(px);
    match kind {
        "small-robots" => {
            avatar_3d::robot::build_at(genome, avatar_3d::robot::Version::V4, options)
        }
        "wild" => avatar_3d::wild::build_with(genome, Generation::V5, options).expect("builds"),
        "wild-plus" => {
            avatar_3d::wild_plus::build_with(genome, avatar_wild_plus::Version::V3, options)
                .expect("builds")
        }
        "sprouts" => {
            avatar_3d::sprouts::build_with(genome, avatar_sprouts::layout::Version::V3, options)
                .expect("builds")
        }
        "knitted-toys" => avatar_3d::knitted_toys::build_detail(
            genome,
            avatar_knitted_toys::layout::Version::V3,
            options,
            EDGE,
        )
        .expect("builds"),
        _ => avatar_3d::pixel_critters::build_with(
            genome,
            avatar_3d::pixel_critters::Version::V3,
            options,
        ),
    }
}

/// The 2D drawing of `genome` as `kind` in `mood`, at the detail for `size`
/// pixels.
fn tree(kind: &str, genome: &[u8; GENOME_LEN], mood: Mood, size: u32) -> RenderTree {
    match kind {
        "small-robots" => avatar_small_robots::render_tree_v4(genome, mood, Some(size)),
        "wild" => avatar_svg::wild::render_tree(genome, mood, Generation::V5),
        "wild-plus" => avatar_wild_plus::render_tree_v3(genome, mood, Some(size)),
        "sprouts" => avatar_sprouts::render_tree_v3(genome, mood),
        "knitted-toys" => avatar_knitted_toys::render_tree_v3(genome, mood, Some(size)),
        _ => avatar_pixel_critters::render_tree_v3(genome, mood),
    }
}

/// A creature built and uploaded.
struct Creature {
    label: String,
    kind: &'static str,
    genome: Box<[u8; GENOME_LEN]>,
    model: Model,
    gpu: GpuRobot,
}

/// A frame's size and page.
#[derive(Clone, Copy)]
struct Frame {
    width: u32,
    height: u32,
    square: Square,
    page: Rgb,
}

impl Frame {
    /// A cell of the view sheets on `page`.
    fn cell(page: Rgb) -> Self {
        Self::around(EDGE, ROOM, page)
    }

    /// A square frame that leaves `room` pixels round a drawing `edge`
    /// pixels across.
    fn around(edge: u32, room: u32, page: Rgb) -> Self {
        Self {
            width: edge + 2 * room,
            height: edge + 2 * room,
            square: Square {
                x: f64::from(room),
                y: f64::from(room),
                edge: f64::from(edge),
            },
            page,
        }
    }
}

impl Creature {
    fn new(renderer: &Renderer, kind: &'static str, label: &str, px: u32) -> Result<Self, String> {
        let genome = genome(label)?;
        let model = build(kind, &genome, px);
        let gpu = renderer.upload(&model);
        Ok(Self {
            label: label.to_owned(),
            kind,
            genome,
            model,
            gpu,
        })
    }

    /// The neutral rest pose, or `mood`'s.
    fn rest(&self, mood: Mood) -> Pose {
        Actor::new(&self.model, mood).without_idle().evaluate(0.0)
    }

    /// The hello wave at its peak.
    fn waving(&self) -> Pose {
        let clip = self.model.motion.reaction(Reaction::Hello);
        let mut actor = Actor::new(&self.model, Mood::Neutral).without_idle();
        actor.play(0.0, Reaction::Hello);
        actor.evaluate(clip.peak.unwrap_or(0.5 * clip.duration))
    }

    /// The creature in `pose`, fitted to its drawing's height and seen from
    /// `(yaw, pitch)`; straight on, its shadow lies where the drawing's
    /// does.
    fn fitted(
        &mut self,
        renderer: &Renderer,
        frame: Frame,
        pose: &Pose,
        (yaw, pitch): (f64, f64),
    ) -> Image {
        let fit = PictureFit::new(&self.model, yaw, pitch, &[]).expect("a picture");
        let picture_px = frame.square.edge as u32;
        let fitted = fit
            .fit(
                f64::from(frame.width),
                f64::from(frame.height),
                frame.square,
                Some(picture_px),
            )
            .expect("fits");
        self.gpu.ground_shadow = self
            .model
            .ground_shadow
            .and_then(|s| fit.ground_shadow(s, &fitted, frame.square))
            .or(self.model.ground_shadow);
        render(
            renderer,
            View::from(&fitted.camera()),
            (frame.width, frame.height),
            frame.page,
            &[self.item(pose, [0.0; 3], f64::from(picture_px))],
        )
    }

    fn item<'a>(&'a self, pose: &'a Pose, offset: [f64; 3], knit_detail_px: f64) -> Item<'a> {
        Item {
            robot: &self.model,
            gpu: &self.gpu,
            pose,
            offset,
            knit_detail_px,
        }
    }

    /// The 2D drawing in `mood` over the frame's page.
    fn drawing(&self, frame: Frame, mood: Mood) -> Image {
        let edge = frame.square.edge as u32;
        let tree = tree(self.kind, &self.genome, mood, edge);
        let raster = rasterize_tree(&tree, edge, &ImageOptions::default())
            .unwrap_or_else(|e| panic!("draw {} {} in 2D: {e:?}", self.kind, self.label));
        let page = [frame.page.r, frame.page.g, frame.page.b];
        let mut pixels =
            [page[0], page[1], page[2], 255].repeat((frame.width * frame.height) as usize);
        let (x0, y0) = (frame.square.x as u32, frame.square.y as u32);
        for y in 0..edge {
            for x in 0..edge {
                let px = &raster.pixels[((y * edge + x) * 4) as usize..][..4];
                let at = (((y0 + y) * frame.width + x0 + x) * 4) as usize;
                let uncovered = 255 - u32::from(px[3]);
                for k in 0..3 {
                    let over = u32::from(px[k]) + (u32::from(page[k]) * uncovered + 127) / 255;
                    pixels[at + k] = over.min(255) as u8;
                }
            }
        }
        Image {
            width: frame.width,
            height: frame.height,
            pixels,
        }
    }
}

fn render(
    renderer: &Renderer,
    view: View,
    (width, height): (u32, u32),
    page: Rgb,
    items: &[Item<'_>],
) -> Image {
    renderer
        .render(&Scene {
            view,
            width,
            height,
            background: Background::Opaque(page),
            shadows: true,
            items,
        })
        .unwrap_or_else(|e| panic!("render: {e}"))
}

/// The labels of a type's rows.
fn labels(kind: &str, first: &[&str]) -> Vec<String> {
    let more = (0..).map(|i| {
        if kind == "small-robots" {
            format!("seed/{}", 20 + i)
        } else {
            format!("probe/{i}")
        }
    });
    first
        .iter()
        .map(|s| (*s).to_owned())
        .chain(more)
        .take(ROWS)
        .collect()
}

/// One row of a view sheet: the drawing, the creature fitted to it, then
/// turned, from the side, from behind and waving.
fn views(renderer: &Renderer, c: &mut Creature, page: Rgb) -> Vec<Image> {
    let frame = Frame::cell(page);
    let (rest, waving) = (c.rest(Mood::Neutral), c.waving());
    vec![
        c.drawing(frame, Mood::Neutral),
        c.fitted(renderer, frame, &rest, (0.0, 0.0)),
        c.fitted(renderer, frame, &rest, TURNED),
        c.fitted(renderer, frame, &rest, SIDE),
        c.fitted(renderer, frame, &rest, BEHIND),
        c.fitted(renderer, frame, &waving, TURNED),
    ]
}

/// Lays `rows` of equal cells out on a sheet, each row numbered from 1.
fn sheet(rows: &[Vec<Image>]) -> Sheet {
    let cell = &rows[0][0];
    let (w, h) = (cell.width, cell.height);
    let mut sheet = Sheet::grid(rows[0].len() as u32, rows.len() as u32, w, h);
    for (row, images) in rows.iter().enumerate() {
        for (column, image) in images.iter().enumerate() {
            let (x, y) = Sheet::cell_origin(column as u32, row as u32, w, h);
            sheet.blit(image, x, y);
        }
        let (x, y) = Sheet::cell_origin(0, row as u32, w, h);
        sheet.label(
            &(row + 1).to_string(),
            i64::from(x) + 4,
            i64::from(y) + 4,
            3,
        );
    }
    sheet
}

/// `image` with every pixel a square of `k` by `k`.
fn enlarged(image: &Image, k: u32) -> Image {
    let (width, height) = (image.width * k, image.height * k);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let at = ((y / k * image.width + x / k) * 4) as usize;
            pixels.extend_from_slice(&image.pixels[at..at + 4]);
        }
    }
    Image {
        width,
        height,
        pixels,
    }
}

/// Forty-two creatures of the six types in turn on one floor.
fn plaza(renderer: &Renderer, page: Rgb) -> Result<Image, String> {
    let mut built = Vec::new();
    for i in 0..PLAZA {
        let (kind, _) = TYPES[(i % 6) as usize];
        let label = if kind == "small-robots" {
            format!("seed/{}", 100 + i)
        } else {
            format!("probe/{}", 100 + i)
        };
        built.push(Creature::new(renderer, kind, &label, 128)?);
    }
    let poses: Vec<Pose> = built.iter().map(|c| c.rest(Mood::Neutral)).collect();
    let prints: Vec<_> = built
        .iter()
        .zip(&poses)
        .map(|(c, pose)| plaza::footprint(&c.model, pose))
        .collect();
    let (width, height) = PLAZA_SIZE;
    let placed = plaza::layout(&prints, width, height);
    let items: Vec<Item<'_>> = built
        .iter()
        .zip(&poses)
        .zip(&placed.offsets)
        .map(|((c, pose), &offset)| c.item(pose, offset, 90.0))
        .collect();
    Ok(render(renderer, placed.view, (width, height), page, &items))
}

/// Draws the sheets named in `wanted` into `dir`.
pub fn run(dir: &Path, wanted: &dyn Fn(&str) -> bool) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let renderer = Renderer::new().map_err(|e| e.to_string())?;
    eprintln!("review_sheets: {}", renderer.adapter().name);
    let write = |name: &str, sheet: &Sheet| {
        eprintln!("review_sheets: {name}");
        sheet.write_png(&dir.join(format!("{name}.png")))
    };
    let mut list = String::from("sheet\trow\tcreature\n");
    for (kind, first) in TYPES {
        let labels = labels(kind, first);
        for (row, label) in labels.iter().enumerate() {
            list.push_str(&format!("{kind}-views\t{}\t{label}\n", row + 1));
        }
        let name = |what: &str| format!("{kind}-{what}");
        let (views_name, moods_name, close_name) = (name("views"), name("moods"), name("close"));
        if wanted(&close_name) {
            let mut rows = Vec::new();
            for label in [&labels[0], &labels[ROWS - 1]] {
                let mut c = Creature::new(&renderer, kind, label, 512)?;
                let frame = Frame::around(PHONE, 40, BACKGROUND);
                let rest = c.rest(Mood::Neutral);
                rows.push(vec![
                    c.fitted(&renderer, frame, &rest, (0.0, 0.0)),
                    c.fitted(&renderer, frame, &rest, TURNED),
                    c.fitted(&renderer, frame, &rest, BEHIND),
                ]);
            }
            write(&close_name, &sheet(&rows))?;
        }
        if wanted(&views_name) {
            let mut rows = Vec::new();
            for label in &labels {
                let mut c = Creature::new(&renderer, kind, label, 256)?;
                rows.push(views(&renderer, &mut c, BACKGROUND));
            }
            write(&views_name, &sheet(&rows))?;
        }
        if wanted(&moods_name) {
            let mut rows = Vec::new();
            for label in labels.iter().take(3) {
                let mut c = Creature::new(&renderer, kind, label, 256)?;
                let frame = Frame::cell(BACKGROUND);
                rows.push(
                    MOODS
                        .iter()
                        .map(|&mood| {
                            let pose = c.rest(mood);
                            c.fitted(&renderer, frame, &pose, (0.0, 0.0))
                        })
                        .collect(),
                );
            }
            write(&moods_name, &sheet(&rows))?;
        }
    }
    fs::write(dir.join("creatures.tsv"), list).map_err(|e| e.to_string())?;
    if wanted("dark") {
        let mut rows = Vec::new();
        for (kind, first) in TYPES {
            let mut c = Creature::new(&renderer, kind, first[0], 256)?;
            rows.push(views(&renderer, &mut c, DARK));
        }
        write("dark", &sheet(&rows))?;
    }
    for (name, page) in [("plaza", BACKGROUND), ("plaza-dark", DARK)] {
        if wanted(name) {
            write(name, &Sheet::of(&plaza(&renderer, page)?))?;
        }
    }
    if wanted("small") {
        let mut rows = Vec::new();
        for (kind, first) in TYPES {
            let mut c = Creature::new(&renderer, kind, first[0], 64)?;
            let mut row = Vec::new();
            for page in [BACKGROUND, DARK] {
                let frame = Frame::around(48, 6, page);
                let rest = c.rest(Mood::Neutral);
                row.push(enlarged(&c.drawing(frame, Mood::Neutral), 4));
                row.push(enlarged(&c.fitted(&renderer, frame, &rest, (0.0, 0.0)), 4));
                row.push(enlarged(&c.fitted(&renderer, frame, &rest, TURNED), 4));
            }
            rows.push(row);
        }
        write("small", &sheet(&rows))?;
    }
    Ok(())
}
