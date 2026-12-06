//! The review sheets of each 3D type fitted to its own 2D picture, drawn
//! with `--picture-fit DIR`.
//!
//! For each type the stage draws, at its current version, the first six
//! corpus genomes of `vectors/wild/` (their own ids, not the flipped
//! twins), one column each, on one sheet, `picture-fit-<type>.png`:
//!
//! 1. the 2D picture, 288 px, drawn as `avatar::render_image` draws it (the
//!    tree at the detail for 288 px, ground shadow kept) over the sheets'
//!    background;
//! 2. the fitted 3D first frame at rest in the same 288 px square: the
//!    neutral rest pose, idle off, through the camera the stage fits to the
//!    picture (`avatar_3d_stage::picture_fit`, mirrored here, as this crate
//!    cannot depend on the stage);
//! 3. the two at 50% each;
//! 4. the creature's tallest reaction frame (the sampled reaction pose
//!    whose vertices span the most height) in the view its margins size
//!    round a square drawn as a grey outline, the square at most 120 px.
//!
//! A TSV of the same name lists each column's genome, its margins and the
//! reaction shown. For the small robots, `picture-fit-robot-colours.tsv`
//! compares the 2D body paint (the hull's unshaded fill) with the mean
//! colour of the 3D body paint's pixels that face the camera at rest in
//! that fitted frame, leaving out pixels a texture covers and the
//! outermost pixel of each patch.

use std::fs;
use std::path::Path;

use avatar_3d::model::camera::{posed, AZIMUTH, ELEVATION};
use avatar_3d::model::fit::{Margins, PictureFit, Square};
use avatar_3d::model::{BuildOptions, Model, MoodSet, NO_FACE};
use avatar_3d::motion::{Actor, Pose, REACTIONS};
use avatar_3d_wgpu::colour::{linear_to_srgb, srgb_to_linear};
use avatar_3d_wgpu::frame::{rest_bounds, shadow};
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Image, Item, Renderer, Scene};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::Mood;
use avatar_svg::wild::Generation;
use avatar_svg::RenderTree;

use crate::robots::BACKGROUND;
use crate::sheet::Sheet;

/// The genome's length in bytes.
const GENOME_LEN: usize = 16_384;

/// The picture's and the fitted frame's edge.
const EDGE: u32 = 288;

/// The largest square edge in the margins row.
const MARGIN_EDGE: f64 = 120.0;

/// How many creatures of each type.
const COLUMNS: usize = 6;

/// The yaw in degrees a Wild creature shown alone is seen from,
/// `avatar_3d_stage::WILD_AZIMUTH`.
const WILD_AZIMUTH: f64 = 28.0;

/// The knit detail size a Knitted toy is drawn at here: its 2D picture's.
const KNIT_DETAIL: u32 = EDGE;

/// The types, by sheet name, at the version each is written at today.
const TYPES: [&str; 6] = [
    "small-robots",
    "wild",
    "wild-plus",
    "pixel-critters",
    "sprouts",
    "knitted-toys",
];

/// A creature built with its neutral textures and uploaded.
struct Creature {
    id: String,
    kind: &'static str,
    genome: Box<[u8; GENOME_LEN]>,
    model: Model,
    gpu: GpuRobot,
    fit: PictureFit,
}

/// The model of `genome` as `kind`, with the neutral face set.
fn build(kind: &str, genome: &[u8; GENOME_LEN]) -> Model {
    let options = BuildOptions::default()
        .with_texture_px(256)
        .with_moods(MoodSet::NONE.with(Mood::Neutral));
    match kind {
        "small-robots" => {
            avatar_3d::robot::build_at(genome, avatar_3d::robot::Version::V1, options)
        }
        "wild" => avatar_3d::wild::build_with(genome, Generation::V3, options).expect("builds"),
        "wild-plus" => {
            avatar_3d::wild_plus::build_with(genome, avatar_wild_plus::Version::V1, options)
                .expect("builds")
        }
        "pixel-critters" => avatar_3d::pixel_critters::build_with(
            genome,
            avatar_3d::pixel_critters::Version::V1,
            options,
        ),
        "sprouts" => {
            avatar_3d::sprouts::build_with(genome, avatar_sprouts::layout::Version::V1, options)
                .expect("builds")
        }
        "knitted-toys" => avatar_3d::knitted_toys::build_detail(
            genome,
            avatar_knitted_toys::layout::Version::V1,
            options,
            KNIT_DETAIL,
        )
        .expect("builds"),
        other => unreachable!("no type {other}"),
    }
}

/// The neutral 2D tree of `genome` as `kind`, at the detail for `size` px.
fn tree(kind: &str, genome: &[u8; GENOME_LEN], size: u32) -> RenderTree {
    match kind {
        "small-robots" => avatar_small_robots::render_tree(genome, Mood::Neutral, Some(size)),
        "wild" => avatar_svg::wild::render_tree(genome, Mood::Neutral, Generation::V3),
        "wild-plus" => avatar_wild_plus::render_tree(genome, Mood::Neutral, Some(size)),
        "pixel-critters" => avatar_pixel_critters::render_tree(genome, Mood::Neutral),
        "sprouts" => avatar_sprouts::render_tree(genome, Mood::Neutral),
        "knitted-toys" => avatar_knitted_toys::render_tree(genome, Mood::Neutral, Some(size)),
        other => unreachable!("no type {other}"),
    }
}

/// The creature's fit to its picture as the stage works it out
/// (`avatar_3d_stage::picture_fit`): from its own type's yaw and the
/// default pitch, its reach the reach box's corners and the box its
/// ground shadow may cover.
fn fit(model: &Model) -> PictureFit {
    let pose = Actor::new(model, Mood::Neutral)
        .without_idle()
        .evaluate(0.0);
    let disc = shadow(model, &pose);
    let [lo, hi] = rest_bounds(model);
    let reach = model.reach();
    let span = |k: usize, radius: f64| {
        [
            disc.centre[k] - radius + (reach.lo[k] - lo[k]).min(0.0),
            disc.centre[k] + radius + (reach.hi[k] - hi[k]).max(0.0),
        ]
    };
    let (x, z) = (span(0, disc.radii[0]), span(2, disc.radii[1]));
    let corners = [
        [x[0], 0.0, z[0]],
        [x[1], 0.0, z[0]],
        [x[0], 0.0, z[1]],
        [x[1], 0.0, z[1]],
    ];
    let yaw = if model.wild.is_some() {
        WILD_AZIMUTH
    } else {
        AZIMUTH
    };
    PictureFit::new(model, yaw, ELEVATION, &corners).expect("every type has a picture")
}

/// The first `COLUMNS` corpus genomes, without the flipped twins.
fn corpus() -> Vec<(String, Box<[u8; GENOME_LEN]>)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/wild");
    let mut names: Vec<String> = fs::read_dir(&dir)
        .expect("the corpus")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|n| n.ends_with(".hex") && !n.ends_with("-flip.hex"))
        .collect();
    names.sort();
    names
        .into_iter()
        .take(COLUMNS)
        .map(|name| {
            let hex = fs::read_to_string(dir.join(&name)).expect("a corpus genome");
            let hex = hex.trim();
            let mut genome = Box::new([0_u8; GENOME_LEN]);
            for (i, byte) in genome.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex");
            }
            (name.trim_end_matches(".hex").to_owned(), genome)
        })
        .collect()
}

impl Creature {
    fn new(
        renderer: &Renderer,
        kind: &'static str,
        id: String,
        genome: Box<[u8; GENOME_LEN]>,
    ) -> Self {
        let model = build(kind, &genome);
        let gpu = renderer.upload(&model);
        let fit = fit(&model);
        Self {
            id,
            kind,
            genome,
            model,
            gpu,
            fit,
        }
    }

    fn margins(&self) -> Margins {
        self.fit.margins.expect("fitted in every view")
    }

    /// The fitted camera for a frame `width` by `height` with the picture
    /// in `square`.
    fn view(&self, width: u32, height: u32, square: Square, picture_px: u32) -> View {
        let fitted = self
            .fit
            .fit(
                f64::from(width),
                f64::from(height),
                square,
                Some(picture_px),
            )
            .expect("fits");
        View::from(&fitted.camera())
    }

    fn render(
        &self,
        renderer: &Renderer,
        view: View,
        width: u32,
        height: u32,
        pose: &Pose,
    ) -> Image {
        renderer
            .render(&Scene {
                view,
                width,
                height,
                background: Background::Opaque(BACKGROUND),
                shadows: true,
                items: &[Item {
                    robot: &self.model,
                    gpu: &self.gpu,
                    pose,
                    offset: [0.0; 3],
                    knit_detail_px: f64::from(KNIT_DETAIL),
                }],
            })
            .unwrap_or_else(|e| panic!("render {} {}: {e}", self.kind, self.id))
    }

    fn rest(&self) -> Pose {
        Actor::new(&self.model, Mood::Neutral)
            .without_idle()
            .evaluate(0.0)
    }

    /// The 2D picture at `EDGE` px over the sheets' background.
    fn picture(&self) -> Image {
        let raster = rasterize_tree(
            &tree(self.kind, &self.genome, EDGE),
            EDGE,
            &ImageOptions::default(),
        )
        .unwrap_or_else(|e| panic!("draw {} {} in 2D: {e:?}", self.kind, self.id));
        let back = [BACKGROUND.r, BACKGROUND.g, BACKGROUND.b];
        let mut pixels = Vec::with_capacity(raster.pixels.len());
        for px in raster.pixels.as_chunks::<4>().0 {
            let uncovered = 255 - u32::from(px[3]);
            for (c, b) in px[..3].iter().zip(back) {
                let over = u32::from(*c) + (u32::from(b) * uncovered + 127) / 255;
                pixels.push(over.min(255) as u8);
            }
            pixels.push(255);
        }
        Image {
            width: EDGE,
            height: EDGE,
            pixels,
        }
    }

    /// The fitted first frame at rest, the picture's square the whole
    /// frame.
    fn fitted(&self, renderer: &Renderer) -> (Image, View) {
        let square = Square {
            x: 0.0,
            y: 0.0,
            edge: f64::from(EDGE),
        };
        let view = self.view(EDGE, EDGE, square, EDGE);
        (self.render(renderer, view, EDGE, EDGE, &self.rest()), view)
    }

    /// The tallest sampled reaction pose in the view the margins size,
    /// with the square outlined, and the reaction and time shown.
    fn tallest(&self, renderer: &Renderer) -> (Image, String) {
        let m = self.margins();
        let edge = MARGIN_EDGE
            .min(f64::from(EDGE) / (1.0 + m.left + m.right))
            .min(f64::from(EDGE) / (1.0 + m.top + m.bottom))
            .floor();
        let width = (edge * (1.0 + m.left + m.right)).ceil() as u32;
        let height = (edge * (1.0 + m.top + m.bottom)).ceil() as u32;
        let square = Square {
            x: m.left * edge,
            y: m.top * edge,
            edge,
        };
        let view = self.view(width, height, square, edge as u32);
        let projector = view.projector();
        let mut best: Option<(f64, Pose, String)> = None;
        for reaction in REACTIONS {
            let mut actor = Actor::new(&self.model, Mood::Neutral).without_idle();
            actor.play(0.0, reaction);
            let duration = self.model.motion.reaction(reaction).duration;
            let steps = (duration * 30.0).floor() as u32;
            for k in 0..=steps {
                let t = f64::from(k) / 30.0;
                let pose = actor.evaluate(t);
                let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
                for part in &self.model.parts {
                    for i in 0..part.mesh.positions.len() {
                        let p = posed(&self.model, part, i, &pose);
                        if let Some([_, y, _]) = projector.project(p) {
                            top = top.min(y);
                            bottom = bottom.max(y);
                        }
                    }
                }
                let span = bottom - top;
                if best.as_ref().is_none_or(|b| span > b.0) {
                    best = Some((span, pose, format!("{}@{t:.2}s", reaction.name())));
                }
            }
        }
        let (_, pose, label) = best.expect("a reaction is sampled");
        let mut image = self.render(renderer, view, width, height, &pose);
        outline(&mut image, square);
        (image, label)
    }
}

/// Draws a one-pixel grey outline round `square`.
fn outline(image: &mut Image, square: Square) {
    let (x0, y0) = (square.x.round() as i64, square.y.round() as i64);
    let x1 = (square.x + square.edge).round() as i64 - 1;
    let y1 = (square.y + square.edge).round() as i64 - 1;
    let mut set = |x: i64, y: i64| {
        if x >= 0 && y >= 0 && (x as u32) < image.width && (y as u32) < image.height {
            let at = ((y as u32 * image.width + x as u32) * 4) as usize;
            image.pixels[at..at + 4].copy_from_slice(&[128, 128, 128, 255]);
        }
    };
    for x in x0..=x1 {
        set(x, y0);
        set(x, y1);
    }
    for y in y0..=y1 {
        set(x0, y);
        set(x1, y);
    }
}

/// Each of two same-sized images at 50%.
fn blend(a: &Image, b: &Image) -> Image {
    Image {
        width: a.width,
        height: a.height,
        pixels: a
            .pixels
            .iter()
            .zip(&b.pixels)
            .map(|(x, y)| (u16::from(*x) + u16::from(*y)).div_ceil(2) as u8)
            .collect(),
    }
}

/// The frontmost part and triangle at each pixel's centre of `model` posed
/// at `pose` through `view`, `width` by `height`, by a depth test on the
/// CPU: `None` where nothing is drawn.
fn coverage(
    model: &Model,
    pose: &Pose,
    view: &View,
    width: u32,
    height: u32,
) -> Vec<Option<(usize, usize)>> {
    let projector = view.projector();
    let mut nearest = vec![0.0_f64; (width * height) as usize];
    let mut owner = vec![None; (width * height) as usize];
    for (pi, part) in model.parts.iter().enumerate() {
        let screen: Vec<Option<[f64; 3]>> = (0..part.mesh.positions.len())
            .map(|i| {
                projector
                    .project(posed(model, part, i, pose))
                    .map(|[x, y, d]| {
                        [
                            (x + 1.0) * 0.5 * f64::from(width),
                            (1.0 - y) * 0.5 * f64::from(height),
                            1.0 / d,
                        ]
                    })
            })
            .collect();
        for (ti, tri) in part.mesh.triangles.iter().enumerate() {
            let [Some(a), Some(b), Some(c)] = tri.map(|v| screen[v as usize]) else {
                continue;
            };
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area == 0.0 {
                continue;
            }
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
                        owner[at] = Some((pi, ti));
                    }
                }
            }
        }
    }
    owner
}

/// The small robots' body paint, 2D against 3D: the TSV's lines.
fn robot_colours(creatures: &[Creature], renderer: &Renderer) -> String {
    let mut out =
        String::from("robot\t2d_paint\t3d_mean\tpixels\t2d_hsl_s\t3d_hsl_s\t2d_hsl_l\t3d_hsl_l\n");
    for c in creatures {
        let (image, view) = c.fitted(renderer);
        let pose = c.rest();
        let owner = coverage(&c.model, &pose, &view, EDGE, EDGE);
        let paint_part = |o: Option<(usize, usize)>| {
            o.filter(|&(p, t)| {
                let part = &c.model.parts[p];
                c.model.materials[part.material].name == "paint"
                    && c.model.shaded_layer(p, t).is_none()
                    && !(part.face_slot != NO_FACE && part.mesh.textured_front[t])
            })
            .map(|(p, _)| p)
        };
        let (mut sum, mut count) = ([0.0; 3], 0_u32);
        for y in 1..EDGE - 1 {
            for x in 1..EDGE - 1 {
                let at = |x: u32, y: u32| paint_part(owner[(y * EDGE + x) as usize]);
                let Some(part) = at(x, y) else { continue };
                // Inside a patch: its four neighbours show the same part.
                if [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                    .iter()
                    .any(|&(nx, ny)| at(nx, ny) != Some(part))
                {
                    continue;
                }
                let px = &image.pixels[((y * EDGE + x) * 4) as usize..][..3];
                for k in 0..3 {
                    sum[k] += srgb_to_linear(f64::from(px[k]) / 255.0);
                }
                count += 1;
            }
        }
        let mean = sum.map(|s| (255.0 * linear_to_srgb(s / f64::from(count.max(1)))).round() as u8);
        let paint = c
            .model
            .materials
            .iter()
            .find(|m| m.name == "paint")
            .expect("a robot has body paint")
            .base;
        let hex = |rgb: [u8; 3]| format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
        let (s2, l2) = hsl([paint.r, paint.g, paint.b]);
        let (s3, l3) = hsl(mean);
        out.push_str(&format!(
            "{}\t{}\t{}\t{count}\t{s2:.3}\t{s3:.3}\t{l2:.3}\t{l3:.3}\n",
            c.id,
            hex([paint.r, paint.g, paint.b]),
            hex(mean),
        ));
    }
    out
}

/// An sRGB colour's HSL saturation and lightness, each 0 to 1.
fn hsl(rgb: [u8; 3]) -> (f64, f64) {
    let [r, g, b] = rgb.map(|v| f64::from(v) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = 0.5 * (max + min);
    let s = if max == min {
        0.0
    } else {
        (max - min) / (1.0 - (2.0 * l - 1.0).abs())
    };
    (s, l)
}

/// Draws every type's sheet into `dir`.
pub fn run(dir: &Path, wanted: &dyn Fn(&str) -> bool) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let renderer = Renderer::new().map_err(|e| e.to_string())?;
    eprintln!(
        "review_sheets: {} on {:?}",
        renderer.adapter().name,
        renderer.adapter().backend
    );
    for kind in TYPES {
        let name = format!("picture-fit-{kind}");
        if !wanted(&name) {
            continue;
        }
        let creatures: Vec<Creature> = corpus()
            .into_iter()
            .map(|(id, genome)| Creature::new(&renderer, kind, id, genome))
            .collect();
        let mut sheet = Sheet::grid(COLUMNS as u32, 4, EDGE, EDGE);
        let mut tsv = String::from("column\tgenome\tmargin_top\tmargin_left\tmargin_right\tmargin_bottom\ttallest_reaction\n");
        for (i, c) in creatures.iter().enumerate() {
            let column = i as u32;
            let picture = c.picture();
            let (fitted, _) = c.fitted(&renderer);
            let overlay = blend(&picture, &fitted);
            let (tallest, label) = c.tallest(&renderer);
            for (row, image) in [&picture, &fitted, &overlay, &tallest]
                .into_iter()
                .enumerate()
            {
                let (x, y) = Sheet::cell_origin(column, row as u32, EDGE, EDGE);
                sheet.blit(image, x, y);
            }
            let (x, y) = Sheet::cell_origin(column, 0, EDGE, EDGE);
            sheet.label(&format!("{i:02}"), i64::from(x) + 2, i64::from(y) + 2, 2);
            let m = c.margins();
            tsv.push_str(&format!(
                "{i:02}\t{}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{label}\n",
                c.id, m.top, m.left, m.right, m.bottom
            ));
        }
        sheet.write_png(&dir.join(format!("{name}.png")))?;
        fs::write(dir.join(format!("{name}.tsv")), tsv).map_err(|e| e.to_string())?;
        if kind == "small-robots" && wanted("picture-fit-robot-colours") {
            let colours = robot_colours(&creatures, &renderer);
            fs::write(dir.join("picture-fit-robot-colours.tsv"), &colours)
                .map_err(|e| e.to_string())?;
            eprint!("{colours}");
        }
        eprintln!("review_sheets: wrote {name}");
    }
    Ok(())
}
