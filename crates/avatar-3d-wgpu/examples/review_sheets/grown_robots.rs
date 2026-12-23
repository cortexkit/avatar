//! The review sheets of version 4 of the Small robots, whose parts grow
//! from the genome, drawn with `--small-robots-4 DIR`.
//!
//! - `random-three-quarter`, `random-side` and `random-back`: robots 0 to
//!   27 of [`SEED`], neutral at rest, each filling its cell;
//! - `lopsided` and `lopsided-side`: 28 robots whose genomes ask for a
//!   strong lean or swelling to one side ([`lopsided`]), from three quarters
//!   and from the side;
//! - `moods`: robots of [`MOVING`] in every mood, a row each;
//! - `reactions`: the first of them in each reaction, a film strip each,
//!   and in the strongest pose of each from the side;
//! - `beside-2d-and-3`: sixteen robots, each as its 2D drawing, as version 3
//!   in 3D and as version 4 in 3D, the 3D ones fitted to their own pictures
//!   so that all three are as large;
//! - `close-N`: robot N alone, large, from the front, three quarters, the
//!   side and the back; only drawn when `--only` names it.
//!
//! `--seed S` draws the same sheets of another seed's robots. A TSV of each
//! sheet's name lists its cells' seed, genome, plan, limbs and gear.

use std::fs;
use std::path::Path;

use avatar_3d::model::camera::frame_box;
use avatar_3d::model::fit::Square;
use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::motion::{Actor, Pose, REACTIONS};
use avatar_3d::robot::{build_at, Version};
use avatar_3d_wgpu::frame::rest_bounds;
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Image, Item, Renderer, Scene};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::{decode_v4, Creature, Mood, GENOME_LEN, MOODS};

use crate::picture_fit::fit;
use crate::robots::{genome, BACKGROUND};
use crate::sheet::Sheet;

/// The seed of the robots drawn unless `--seed` names another.
pub const SEED: u64 = 611;
/// The edge of a cell, and of one in a close-up.
const EDGE: u32 = 320;
const CLOSE: u32 = 640;
/// The robots in every mood; the first also in every reaction.
const MOVING: [u64; 6] = [22, 0, 5, 9, 14, 16];
/// The views: azimuth and elevation in degrees.
const FRONT: [f64; 2] = [0.0, 2.0];
const THREE_QUARTER: [f64; 2] = [32.0, 14.0];
const SIDE: [f64; 2] = [90.0, 6.0];
const BACK: [f64; 2] = [208.0, 14.0];
/// The byte of the genome that says how lopsided a robot is.
const LOPSIDED_BYTE: usize = 2560;

struct Robot {
    index: u64,
    genome: Box<[u8; GENOME_LEN]>,
    creature: Creature,
    model: Model,
    gpu: GpuRobot,
}

/// Robot `index` of `seed` with a strongly lopsided body: its own genome
/// but for the strength, which runs from about two thirds to all there is.
fn lopsided(seed: u64, index: u64) -> Box<[u8; GENOME_LEN]> {
    let mut genome = genome(seed, index);
    genome[LOPSIDED_BYTE] = 215 + (index * 13 % 41) as u8;
    genome
}

impl Robot {
    fn new(renderer: &Renderer, index: u64, genome: Box<[u8; GENOME_LEN]>, v: Version) -> Self {
        let model = build_at(&genome, v, BuildOptions::default());
        let gpu = renderer.upload(&model);
        let creature = decode_v4(&genome);
        Self {
            index,
            genome,
            creature,
            model,
            gpu,
        }
    }

    fn rest(&self) -> Pose {
        Actor::new(&self.model, Mood::Neutral)
            .without_idle()
            .evaluate(0.0)
    }

    /// The robot at rest filling the frame, seen from `az` and `el`.
    fn close_view(&self, [az, el]: [f64; 2]) -> View {
        let [lo, hi] = rest_bounds(&self.model);
        View::from(&frame_box(lo, hi, az, el, 1.0, 1.0))
    }

    fn render(&self, renderer: &Renderer, pose: &Pose, view: View, edge: u32) -> Image {
        renderer
            .render(&Scene {
                view,
                width: edge,
                height: edge,
                background: Background::Opaque(BACKGROUND),
                shadows: true,
                items: &[Item {
                    robot: &self.model,
                    gpu: &self.gpu,
                    pose,
                    offset: [0.0; 3],
                    knit_detail_px: 0.0,
                }],
            })
            .unwrap_or_else(|e| panic!("render robot {}: {e}", self.index))
    }

    /// The robot fitted to its own 2D picture, the picture's square the
    /// whole frame.
    fn fitted(&self, renderer: &Renderer) -> Image {
        let edge = f64::from(EDGE);
        let square = Square {
            x: 0.0,
            y: 0.0,
            edge,
        };
        let fitted = fit(&self.model)
            .fit(edge, edge, square, Some(EDGE))
            .expect("fits");
        self.render(renderer, &self.rest(), View::from(&fitted.camera()), EDGE)
    }

    /// The 2D drawing over the sheets' background.
    fn picture(&self) -> Image {
        let tree = self.creature.render_tree(Mood::Neutral, Some(EDGE));
        let raster = rasterize_tree(&tree, EDGE, &ImageOptions::default())
            .unwrap_or_else(|e| panic!("draw robot {} in 2D: {e:?}", self.index));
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

    fn line(&self, cell: usize, seed: u64, what: &str) -> String {
        let c = &self.creature;
        format!(
            "{cell:02}\t{seed}\t{}\t{}\t{what}\t{}\t{}\t{:?}\t{:?}\t{}\t{}\t{}\t{}/{}\t{}\t{}\t{}\n",
            self.index,
            self.genome[LOPSIDED_BYTE],
            c.plan,
            c.hull,
            c.chassis,
            c.neck,
            c.face.name(),
            c.top,
            c.side,
            c.hand_left,
            c.hand,
            c.arms,
            c.gear,
            c.back,
        )
    }
}

const TSV_HEADER: &str =
    "cell\tseed\tgenome\tlopsided\tshown\tplan\thead\tchassis\tneck\tface\ttop\tside\thands\tarms\tgear\tback\n";

type Drawn = (Sheet, String);

/// A sheet of images laid out in rows of `columns`, each labelled with its
/// cell's number.
fn sheet(images: &[Image], columns: u32, edge: u32) -> Sheet {
    let rows = (images.len() as u32).div_ceil(columns);
    let mut sheet = Sheet::grid(columns, rows, edge, edge);
    for (i, image) in images.iter().enumerate() {
        let (x, y) = Sheet::cell_origin(i as u32 % columns, i as u32 / columns, edge, edge);
        sheet.blit(image, x, y);
        sheet.label(&format!("{i:02}"), i64::from(x) + 2, i64::from(y) + 2, 2);
    }
    sheet
}

fn still(renderer: &Renderer, robots: &[Robot], seed: u64, view: [f64; 2]) -> Drawn {
    let images: Vec<Image> = robots
        .iter()
        .map(|r| r.render(renderer, &r.rest(), r.close_view(view), EDGE))
        .collect();
    let mut tsv = TSV_HEADER.to_owned();
    for (i, r) in robots.iter().enumerate() {
        tsv.push_str(&r.line(i, seed, &format!("azimuth {}", view[0])));
    }
    (sheet(&images, 7, EDGE), tsv)
}

fn moods(renderer: &Renderer, robots: &[Robot], seed: u64) -> Drawn {
    let mut images = Vec::new();
    let mut tsv = TSV_HEADER.to_owned();
    for r in robots {
        let stage = View::from(&r.model.camera()).orbit(THREE_QUARTER[0], THREE_QUARTER[1]);
        for mood in MOODS {
            let pose = Actor::new(&r.model, mood).without_idle().evaluate(0.0);
            tsv.push_str(&r.line(images.len(), seed, avatar_small_robots::mood_name(mood)));
            images.push(r.render(renderer, &pose, stage, EDGE));
        }
    }
    (sheet(&images, MOODS.len() as u32, EDGE), tsv)
}

fn reactions(renderer: &Renderer, robots: &[Robot], seed: u64) -> Drawn {
    let mut images = Vec::new();
    let mut tsv = TSV_HEADER.to_owned();
    for r in robots {
        let stage = View::from(&r.model.camera());
        for reaction in REACTIONS {
            let clip = r.model.motion.reaction(reaction);
            let peak = clip.peak.unwrap_or(0.5 * clip.duration);
            let mut actor = Actor::new(&r.model, Mood::Neutral).without_idle();
            actor.play(0.0, reaction);
            let after = |k: f64| peak + k * (clip.duration - peak);
            let shots = [
                (0.3 * peak, THREE_QUARTER),
                (0.65 * peak, THREE_QUARTER),
                (peak, THREE_QUARTER),
                (peak, SIDE),
                (after(0.25), THREE_QUARTER),
                (after(0.5), THREE_QUARTER),
                (after(0.75), THREE_QUARTER),
            ];
            for (t, view) in shots {
                let what = format!("{}@{t:.2}s azimuth {}", reaction.name(), view[0]);
                tsv.push_str(&r.line(images.len(), seed, &what));
                let view = stage.orbit(view[0], view[1]);
                images.push(r.render(renderer, &actor.evaluate(t), view, EDGE));
            }
        }
    }
    (sheet(&images, 7, EDGE), tsv)
}

fn beside(renderer: &Renderer, robots: &[Robot], seed: u64) -> Drawn {
    let mut images = Vec::new();
    let mut tsv = TSV_HEADER.to_owned();
    for r in robots {
        let before = Robot::new(renderer, r.index, r.genome.clone(), Version::V3);
        for (what, image) in [
            ("version 4 in 2D", r.picture()),
            ("version 3 in 3D", before.fitted(renderer)),
            ("version 4 in 3D", r.fitted(renderer)),
        ] {
            tsv.push_str(&r.line(images.len(), seed, what));
            images.push(image);
        }
    }
    (sheet(&images, 6, EDGE), tsv)
}

fn close(renderer: &Renderer, robot: &Robot, seed: u64) -> Drawn {
    let images: Vec<Image> = [FRONT, THREE_QUARTER, SIDE, BACK]
        .into_iter()
        .map(|view| robot.render(renderer, &robot.rest(), robot.close_view(view), CLOSE))
        .collect();
    let mut tsv = TSV_HEADER.to_owned();
    tsv.push_str(&robot.line(0, seed, "front, three quarters, side, back"));
    (sheet(&images, 2, CLOSE), tsv)
}

/// Draws the wanted sheets of the robots of `seed` into `dir`; `only` lists
/// the names `--only` gives.
pub fn run(dir: &Path, seed: u64, only: Option<&[String]>) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let wanted = |name: &str| only.is_none_or(|o| o.iter().any(|s| s == name));
    let renderer = Renderer::new().map_err(|e| e.to_string())?;
    let make = |indices: &mut dyn Iterator<Item = u64>, crooked: bool| -> Vec<Robot> {
        indices
            .map(|i| {
                let genome = if crooked {
                    lopsided(seed, i)
                } else {
                    genome(seed, i)
                };
                Robot::new(&renderer, i, genome, Version::V4)
            })
            .collect()
    };
    let write = |name: &str, (sheet, tsv): Drawn| -> Result<(), String> {
        sheet.write_png(&dir.join(format!("{name}.png")))?;
        let path = dir.join(format!("{name}.tsv"));
        fs::write(&path, tsv).map_err(|e| format!("write {}: {e}", path.display()))?;
        eprintln!(
            "review_sheets: wrote {name} ({}x{})",
            sheet.width, sheet.height
        );
        Ok(())
    };
    let random = [
        ("random-three-quarter", THREE_QUARTER),
        ("random-side", SIDE),
        ("random-back", BACK),
    ];
    if random.iter().any(|(name, _)| wanted(name)) {
        let robots = make(&mut (0..28), false);
        for (name, view) in random {
            if wanted(name) {
                write(name, still(&renderer, &robots, seed, view))?;
            }
        }
    }
    let crooked = [("lopsided", THREE_QUARTER), ("lopsided-side", SIDE)];
    if crooked.iter().any(|(name, _)| wanted(name)) {
        let robots = make(&mut (28..56), true);
        for (name, view) in crooked {
            if wanted(name) {
                write(name, still(&renderer, &robots, seed, view))?;
            }
        }
    }
    if wanted("moods") {
        let robots = make(&mut MOVING.into_iter(), false);
        write("moods", moods(&renderer, &robots, seed))?;
    }
    if wanted("reactions") {
        let robots = make(&mut MOVING.into_iter().take(2), false);
        write("reactions", reactions(&renderer, &robots, seed))?;
    }
    if wanted("beside-2d-and-3") {
        let robots = make(&mut (0..16), false);
        write("beside-2d-and-3", beside(&renderer, &robots, seed))?;
    }
    for name in only.into_iter().flatten() {
        let (index, crooked) = match name.strip_prefix("close-") {
            Some(rest) => match rest.strip_prefix("lopsided-") {
                Some(rest) => (rest.parse::<u64>(), true),
                None => (rest.parse::<u64>(), false),
            },
            None => continue,
        };
        let index = index.map_err(|e| format!("{name}: {e}"))?;
        let robots = make(&mut std::iter::once(index), crooked);
        write(name, close(&renderer, &robots[0], seed))?;
    }
    Ok(())
}
