//! The review sheets of version 4 of the Wild++ creatures, whose parts grow
//! from the genome and some of whom are lopsided, drawn with
//! `--wild-plus-4 DIR`.
//!
//! - `random-three-quarter`, `random-side` and `random-back`: creatures 0 to
//!   27 of the seed, neutral at rest, each filling its cell;
//! - `lopsided`, `lopsided-side` and `lopsided-back`: creatures 28 to 55, as
//!   lopsided as their genome can make them;
//! - `moods`: the creatures of [`MOVING`] in every mood, a row each;
//! - `reactions`: the first two of them in each reaction, a film strip each,
//!   and in the strongest pose of each from the side;
//! - `beside-2d-and-3`: fourteen creatures, each as its 2D drawing, as
//!   version 3 in 3D and as version 4 in 3D, the 3D ones fitted to their own
//!   pictures so that all three are as large, and `beside-lopsided` the same
//!   for the most lopsided ones;
//! - `close-N`, `close-lopsided-N`, `close-probe-N` and
//!   `close-probe-lopsided-N`: creature N, or the creature of the tests'
//!   probe genome N, alone and as large as on a phone: its 2D drawing and
//!   version 4 in 3D fitted to it, then from three quarters, the side, the
//!   back and above; only drawn when `--only` names it.
//!
//! `--seed S` draws the same sheets of another seed's creatures. A TSV of
//! each sheet's name lists its cells.

use std::fs;
use std::path::Path;

use avatar_3d::model::camera::frame_box;
use avatar_3d::model::fit::Square;
use avatar_3d::model::{BuildOptions, Model, MoodSet};
use avatar_3d::motion::{Actor, Pose, REACTIONS};
use avatar_3d::wild_plus;
use avatar_3d_wgpu::frame::rest_bounds;
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Image, Item, Renderer, Scene};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::{mood_name, Mood, MOODS};
use avatar_svg::wild::{probe_genome, GENOME_LEN};
use avatar_wild_plus::{render_tree_v4, Layout, Version};

use crate::picture_fit::fit;
use crate::robots::{genome, BACKGROUND};
use crate::sheet::Sheet;

/// The edge of a cell, and of one in a close-up: about what a creature
/// alone on a phone's screen has.
const EDGE: u32 = 320;
const CLOSE: u32 = 864;
/// The creatures in every mood; the first two also in every reaction.
const MOVING: [u64; 6] = [0, 1, 2, 3, 4, 5];
/// The views: azimuth and elevation in degrees.
const THREE_QUARTER: [f64; 2] = [32.0, 14.0];
const SIDE: [f64; 2] = [90.0, 6.0];
const BACK: [f64; 2] = [208.0, 14.0];
const ABOVE: [f64; 2] = [20.0, 55.0];
/// The two bytes of the genome that say how lopsided a creature is.
const LOPSIDED_BYTES: [usize; 2] = [3072, 3073];

struct Creature {
    index: u64,
    genome: Box<[u8; GENOME_LEN]>,
    version: Version,
    model: Model,
    gpu: GpuRobot,
}

/// Creature `index` of `seed`, as its genome says or as lopsided as it gets.
fn creature_genome(seed: u64, index: u64, crooked: bool) -> Box<[u8; GENOME_LEN]> {
    let mut genome = genome(seed, index);
    if crooked {
        for at in LOPSIDED_BYTES {
            genome[at] = 255;
        }
    }
    genome
}

impl Creature {
    fn new(
        renderer: &Renderer,
        index: u64,
        genome: Box<[u8; GENOME_LEN]>,
        version: Version,
    ) -> Self {
        Self::in_mood(renderer, index, genome, version, Mood::Neutral)
    }

    /// The creature with every mood's faces and the front surface of `mood`
    /// alone: the renderer shows the first front surface a model lists,
    /// whatever the pose's face set.
    fn in_mood(
        renderer: &Renderer,
        index: u64,
        genome: Box<[u8; GENOME_LEN]>,
        version: Version,
        mood: Mood,
    ) -> Self {
        let options = BuildOptions::default().with_moods(MoodSet::ALL);
        let mut model = wild_plus::build_with(&genome, version, options)
            .unwrap_or_else(|e| panic!("build creature {index}: {e}"));
        model.textures.retain(|t| {
            let content = t.binding.content;
            content.is_face() || content.mood().is_none_or(|m| m == mood)
        });
        let gpu = renderer.upload(&model);
        Self {
            index,
            genome,
            version,
            model,
            gpu,
        }
    }

    fn rest(&self) -> Pose {
        Actor::new(&self.model, Mood::Neutral)
            .without_idle()
            .evaluate(0.0)
    }

    /// The creature at rest filling the frame, seen from `az` and `el`.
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
            .unwrap_or_else(|e| panic!("render creature {}: {e}", self.index))
    }

    /// The creature fitted to its own 2D picture, the picture's square the
    /// whole frame.
    fn fitted(&self, renderer: &Renderer, px: u32) -> Image {
        let edge = f64::from(px);
        let square = Square {
            x: 0.0,
            y: 0.0,
            edge,
        };
        let fitted = fit(&self.model)
            .fit(edge, edge, square, Some(px))
            .expect("fits");
        self.render(renderer, &self.rest(), View::from(&fitted.camera()), px)
    }

    /// The 2D drawing over the sheets' background.
    fn picture(&self, px: u32) -> Image {
        let tree = render_tree_v4(&self.genome, Mood::Neutral, None);
        let raster = rasterize_tree(&tree, px, &ImageOptions::default())
            .unwrap_or_else(|e| panic!("draw creature {} in 2D: {e:?}", self.index));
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
            width: px,
            height: px,
            pixels,
        }
    }

    fn line(&self, cell: usize, seed: u64, what: &str) -> String {
        let layout = Layout::from_genome(&self.genome, self.version);
        let parts: Vec<String> = layout
            .parts()
            .iter()
            .map(|p| format!("{}/{}", p.name, p.kind))
            .collect();
        format!(
            "{cell:02}\t{seed}\t{}\t{}\t{what}\t{}\t{}\t{}\n",
            self.index,
            self.genome[LOPSIDED_BYTES[0]],
            layout.plan(),
            parts.join(" "),
            self.model.triangle_count(),
        )
    }
}

const TSV_HEADER: &str = "cell\tseed\tgenome\tlopsided\tshown\tplan\tparts\ttriangles\n";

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

fn still(renderer: &Renderer, creatures: &[Creature], seed: u64, view: [f64; 2]) -> Drawn {
    let images: Vec<Image> = creatures
        .iter()
        .map(|c| c.render(renderer, &c.rest(), c.close_view(view), EDGE))
        .collect();
    let mut tsv = TSV_HEADER.to_owned();
    for (i, c) in creatures.iter().enumerate() {
        tsv.push_str(&c.line(i, seed, &format!("azimuth {}", view[0])));
    }
    (sheet(&images, 7, EDGE), tsv)
}

fn moods(renderer: &Renderer, creatures: &[Creature], seed: u64) -> Drawn {
    let mut images = Vec::new();
    let mut tsv = TSV_HEADER.to_owned();
    for c in creatures {
        let stage = View::from(&c.model.camera()).orbit(THREE_QUARTER[0], THREE_QUARTER[1]);
        for mood in MOODS {
            let c = Creature::in_mood(renderer, c.index, c.genome.clone(), c.version, mood);
            let pose = Actor::new(&c.model, mood).without_idle().evaluate(0.0);
            tsv.push_str(&c.line(images.len(), seed, mood_name(mood)));
            images.push(c.render(renderer, &pose, stage, EDGE));
        }
    }
    (sheet(&images, MOODS.len() as u32, EDGE), tsv)
}

fn reactions(renderer: &Renderer, creatures: &[Creature], seed: u64) -> Drawn {
    let mut images = Vec::new();
    let mut tsv = TSV_HEADER.to_owned();
    for c in creatures {
        let stage = View::from(&c.model.camera());
        for reaction in REACTIONS {
            let clip = c.model.motion.reaction(reaction);
            let peak = clip.peak.unwrap_or(0.5 * clip.duration);
            let mut actor = Actor::new(&c.model, Mood::Neutral).without_idle();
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
                tsv.push_str(&c.line(images.len(), seed, &what));
                let view = stage.orbit(view[0], view[1]);
                images.push(c.render(renderer, &actor.evaluate(t), view, EDGE));
            }
        }
    }
    (sheet(&images, 7, EDGE), tsv)
}

fn beside(renderer: &Renderer, creatures: &[Creature], seed: u64) -> Drawn {
    let mut images = Vec::new();
    let mut tsv = TSV_HEADER.to_owned();
    for c in creatures {
        let before = Creature::new(renderer, c.index, c.genome.clone(), Version::V3);
        for (what, creature, image) in [
            ("version 4 in 2D", c, c.picture(EDGE)),
            ("version 3 in 3D", &before, before.fitted(renderer, EDGE)),
            ("version 4 in 3D", c, c.fitted(renderer, EDGE)),
        ] {
            tsv.push_str(&creature.line(images.len(), seed, what));
            images.push(image);
        }
    }
    (sheet(&images, 6, EDGE), tsv)
}

fn close(renderer: &Renderer, creature: &Creature, seed: u64) -> Drawn {
    let mut images = vec![creature.picture(CLOSE), creature.fitted(renderer, CLOSE)];
    images.extend(
        [THREE_QUARTER, SIDE, BACK, ABOVE].map(|view| {
            creature.render(renderer, &creature.rest(), creature.close_view(view), CLOSE)
        }),
    );
    let mut tsv = TSV_HEADER.to_owned();
    tsv.push_str(&creature.line(0, seed, "2D, fitted, three quarters, side, back, above"));
    (sheet(&images, 3, CLOSE), tsv)
}

/// Draws the wanted sheets of the creatures of `seed` into `dir`; `only`
/// lists the names `--only` gives.
pub fn run(dir: &Path, seed: u64, only: Option<&[String]>) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let wanted = |name: &str| only.is_none_or(|o| o.iter().any(|s| s == name));
    let renderer = Renderer::new().map_err(|e| e.to_string())?;
    let make = |indices: &mut dyn Iterator<Item = u64>, crooked: bool| -> Vec<Creature> {
        indices
            .map(|i| {
                let genome = creature_genome(seed, i, crooked);
                Creature::new(&renderer, i, genome, Version::V4)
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
    let views = |crooked: bool| {
        let names = if crooked {
            ["lopsided", "lopsided-side", "lopsided-back"]
        } else {
            ["random-three-quarter", "random-side", "random-back"]
        };
        names.into_iter().zip([THREE_QUARTER, SIDE, BACK])
    };
    for (crooked, indices) in [(false, 0..28), (true, 28..56)] {
        if views(crooked).any(|(name, _)| wanted(name)) {
            let creatures = make(&mut indices.clone(), crooked);
            for (name, view) in views(crooked) {
                if wanted(name) {
                    write(name, still(&renderer, &creatures, seed, view))?;
                }
            }
        }
    }
    if wanted("moods") {
        let creatures = make(&mut MOVING.into_iter(), false);
        write("moods", moods(&renderer, &creatures, seed))?;
    }
    if wanted("reactions") {
        let creatures = make(&mut MOVING.into_iter().take(2), false);
        write("reactions", reactions(&renderer, &creatures, seed))?;
    }
    for (name, crooked) in [("beside-2d-and-3", false), ("beside-lopsided", true)] {
        if wanted(name) {
            let creatures = make(&mut (0..14), crooked);
            write(name, beside(&renderer, &creatures, seed))?;
        }
    }
    for name in only.into_iter().flatten() {
        let Some(rest) = name.strip_prefix("close-") else {
            continue;
        };
        let number = |s: &str| s.parse::<u64>().map_err(|e| format!("{name}: {e}"));
        let (probe, rest) = match rest.strip_prefix("probe-") {
            Some(rest) => (true, rest),
            None => (false, rest),
        };
        let (crooked, rest) = match rest.strip_prefix("lopsided-") {
            Some(rest) => (true, rest),
            None => (false, rest),
        };
        let index = number(rest)?;
        let mut genome = if probe {
            Box::new(probe_genome(index))
        } else {
            genome(seed, index)
        };
        if crooked {
            LOPSIDED_BYTES.iter().for_each(|&at| genome[at] = 255);
        }
        let creature = Creature::new(&renderer, index, genome, Version::V4);
        write(name, close(&renderer, &creature, seed))?;
    }
    Ok(())
}
