//! The review sheets of version 4 of the Pixel critters, whose parts grow
//! from the genome, drawn with `--pixel-critters-4 DIR`.
//!
//! - `random-front`, `random-three-quarter`, `random-side` and
//!   `random-back`: critters 0 to 27 of the seed, neutral at rest, each
//!   filling its cell;
//! - `lopsided-front`, `lopsided-three-quarter`, `lopsided-side` and
//!   `lopsided-back`: critters 28 to 55 with the genome's two bytes for how
//!   lopsided a creature is at their most ([`lopsided`]);
//! - `moods`: the critters of [`MOVING`] in every mood, a row each;
//! - `mood-strips`: the first two of them entering each mood from neutral, a
//!   film strip each;
//! - `reactions`: the same two in each reaction, a film strip each, and in
//!   the strongest pose of each from the side;
//! - `beside-2d-and-3`: fourteen critters, each as its 2D drawing, as version
//!   3 in 3D and as version 4 in 3D, the 3D ones fitted to their own pictures
//!   so that all three are as large;
//! - `close-N` and `close-lopsided-N`: critter N alone, large, from the front,
//!   three quarters, the side and the back, at version 3 above and at version
//!   4 below; only drawn when `--only` names it.
//!
//! `--seed S` draws the same sheets of another seed's critters. A TSV of each
//! sheet's name lists its cells' seed, genome, plan and parts.

use std::fs;
use std::path::Path;

use avatar_3d::model::camera::frame_box;
use avatar_3d::model::fit::Square;
use avatar_3d::model::{BuildOptions, Model, MoodSet};
use avatar_3d::motion::{Actor, Pose, REACTIONS};
use avatar_3d::pixel_critters::{build_with, extension, Version};
use avatar_3d_wgpu::frame::rest_bounds;
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Image, Item, Renderer, Scene};
use avatar_pixel_critters::{decode_v4, Creature, GENOME_LEN};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::{mood_name, Mood, MOODS};

use crate::picture_fit::fit;
use crate::robots::{genome, BACKGROUND};
use crate::sheet::Sheet;

/// The edge of a cell, and of one in a close-up.
const EDGE: u32 = 320;
const CLOSE: u32 = 640;
/// The critters in every mood; the first two also in motion.
const MOVING: [u64; 6] = [9, 16, 22, 14, 21, 0];
/// The views: azimuth and elevation in degrees.
const FRONT: [f64; 2] = [0.0, 2.0];
const THREE_QUARTER: [f64; 2] = [32.0, 14.0];
const SIDE: [f64; 2] = [90.0, 6.0];
const BACK: [f64; 2] = [208.0, 14.0];
/// The bytes of the genome that say how lopsided a critter is.
const LOPSIDED_BYTES: [usize; 2] = [2048, 2051];
/// The room left round a critter in a mood or in motion, as shares of its
/// width at either side and of its height above it.
const ROOM: [f64; 2] = [0.12, 0.3];
/// When the frames of a mood's film strip are taken, in seconds from the
/// change of mood.
const MOOD_TIMES: [f64; 7] = [0.0, 0.1, 0.2, 0.3, 0.45, 0.7, 1.2];

struct Critter {
    index: u64,
    genome: Box<[u8; GENOME_LEN]>,
    creature: Creature,
    model: Model,
    gpu: GpuRobot,
}

/// Critter `index` of `seed`, as lopsided as the type allows.
fn lopsided(seed: u64, index: u64) -> Box<[u8; GENOME_LEN]> {
    let mut genome = genome(seed, index);
    for byte in LOPSIDED_BYTES {
        genome[byte] = 255;
    }
    genome
}

impl Critter {
    /// The critter with the faces of every mood, or of the neutral one alone.
    fn new(
        renderer: &Renderer,
        index: u64,
        genome: Box<[u8; GENOME_LEN]>,
        version: Version,
        every_mood: bool,
    ) -> Self {
        let moods = if every_mood {
            MoodSet::ALL
        } else {
            MoodSet::NONE.with(Mood::Neutral)
        };
        let model = build_with(&genome, version, BuildOptions::default().with_moods(moods));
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

    /// The critter at rest filling the frame, seen from `az` and `el`.
    fn close_view(&self, [az, el]: [f64; 2]) -> View {
        let [lo, hi] = rest_bounds(&self.model);
        View::from(&frame_box(lo, hi, az, el, 1.0, 1.0))
    }

    /// The critter seen from `az` and `el` with room to move.
    fn roomy_view(&self, [az, el]: [f64; 2]) -> View {
        let [mut lo, mut hi] = rest_bounds(&self.model);
        let [aside, above] = [ROOM[0] * (hi[0] - lo[0]), ROOM[1] * (hi[1] - lo[1])];
        lo[0] -= aside;
        hi[0] += aside;
        hi[1] += above;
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
            .unwrap_or_else(|e| panic!("render critter {}: {e}", self.index))
    }

    /// The critter fitted to its own 2D picture, the picture's square the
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
        let tree = self.creature.render_tree(Mood::Neutral);
        let raster = rasterize_tree(&tree, EDGE, &ImageOptions::default())
            .unwrap_or_else(|e| panic!("draw critter {} in 2D: {e:?}", self.index));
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
        let g = &self.creature.genes;
        let ext = extension(&self.model);
        let names = |list: &[usize]| {
            let names: Vec<&str> = list.iter().map(|&i| ext.anatomy[i].name.as_str()).collect();
            names.join(" ")
        };
        format!(
            "{cell:02}\t{seed}\t{}\t{}\t{what}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\n",
            self.index,
            LOPSIDED_BYTES.map(|b| self.genome[b].to_string()).join(","),
            g.body.plan.name(),
            g.top.kind.name(),
            g.side.wing.map_or(g.side.kind.name(), |w| w.name()),
            g.legs.kind.name(),
            g.tail.kind.name(),
            g.coat.kind.name(),
            g.pattern.marks.name(),
            g.face.plan.name(),
            names(&ext.caps_omitted),
            names(&ext.detached),
            ext.bridges,
        )
    }
}

const TSV_HEADER: &str = "cell\tseed\tgenome\tlopsided\tshown\tplan\ttop\tside\tlegs\ttail\tcoat\tmarks\teyes\twithout a cap\tapart\tbridges\n";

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

fn still(renderer: &Renderer, critters: &[Critter], seed: u64, view: [f64; 2]) -> Drawn {
    let images: Vec<Image> = critters
        .iter()
        .map(|c| c.render(renderer, &c.rest(), c.close_view(view), EDGE))
        .collect();
    let mut tsv = TSV_HEADER.to_owned();
    for (i, c) in critters.iter().enumerate() {
        tsv.push_str(&c.line(i, seed, &format!("azimuth {}", view[0])));
    }
    (sheet(&images, 7, EDGE), tsv)
}

fn moods(renderer: &Renderer, critters: &[Critter], seed: u64) -> Drawn {
    let mut images = Vec::new();
    let mut tsv = TSV_HEADER.to_owned();
    for c in critters {
        let stage = c.roomy_view(THREE_QUARTER);
        for mood in MOODS {
            let pose = Actor::new(&c.model, mood).without_idle().evaluate(0.0);
            tsv.push_str(&c.line(images.len(), seed, mood_name(mood)));
            images.push(c.render(renderer, &pose, stage, EDGE));
        }
    }
    (sheet(&images, MOODS.len() as u32, EDGE), tsv)
}

fn mood_strips(renderer: &Renderer, critters: &[Critter], seed: u64) -> Drawn {
    let mut images = Vec::new();
    let mut tsv = TSV_HEADER.to_owned();
    for c in critters {
        let stage = c.roomy_view(THREE_QUARTER);
        for mood in MOODS.into_iter().filter(|&m| m != Mood::Neutral) {
            let mut actor = Actor::new(&c.model, Mood::Neutral).without_idle();
            actor.set_mood(0.0, mood);
            for t in MOOD_TIMES {
                let what = format!("{}@{t:.2}s", mood_name(mood));
                tsv.push_str(&c.line(images.len(), seed, &what));
                images.push(c.render(renderer, &actor.evaluate(t), stage, EDGE));
            }
        }
    }
    (sheet(&images, MOOD_TIMES.len() as u32, EDGE), tsv)
}

fn reactions(renderer: &Renderer, critters: &[Critter], seed: u64) -> Drawn {
    let mut images = Vec::new();
    let mut tsv = TSV_HEADER.to_owned();
    for c in critters {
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
                images.push(c.render(renderer, &actor.evaluate(t), c.roomy_view(view), EDGE));
            }
        }
    }
    (sheet(&images, 7, EDGE), tsv)
}

fn beside(renderer: &Renderer, critters: &[Critter], seed: u64) -> Drawn {
    let mut images = Vec::new();
    let mut tsv = TSV_HEADER.to_owned();
    for c in critters {
        let before = Critter::new(renderer, c.index, c.genome.clone(), Version::V3, false);
        for (what, image) in [
            ("version 4 in 2D", c.picture()),
            ("version 3 in 3D", before.fitted(renderer)),
            ("version 4 in 3D", c.fitted(renderer)),
        ] {
            tsv.push_str(&c.line(images.len(), seed, what));
            images.push(image);
        }
    }
    (sheet(&images, 6, EDGE), tsv)
}

fn close(renderer: &Renderer, critter: &Critter, seed: u64) -> Drawn {
    let genome = critter.genome.clone();
    let before = Critter::new(renderer, critter.index, genome, Version::V3, false);
    let mut images = Vec::new();
    let mut tsv = TSV_HEADER.to_owned();
    for (c, what) in [(&before, "version 3"), (critter, "version 4")] {
        for view in [FRONT, THREE_QUARTER, SIDE, BACK] {
            let what = format!("{what} azimuth {}", view[0]);
            tsv.push_str(&c.line(images.len(), seed, &what));
            images.push(c.render(renderer, &c.rest(), c.close_view(view), CLOSE));
        }
    }
    (sheet(&images, 4, CLOSE), tsv)
}

/// Draws the wanted sheets of the critters of `seed` into `dir`; `only`
/// lists the names `--only` gives.
pub fn run(dir: &Path, seed: u64, only: Option<&[String]>) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let wanted = |name: &str| only.is_none_or(|o| o.iter().any(|s| s == name));
    let renderer = Renderer::new().map_err(|e| e.to_string())?;
    let make = |indices: &mut dyn Iterator<Item = u64>, crooked: bool, moods: bool| {
        indices
            .map(|i| {
                let genome = if crooked {
                    lopsided(seed, i)
                } else {
                    genome(seed, i)
                };
                Critter::new(&renderer, i, genome, Version::V4, moods)
            })
            .collect::<Vec<Critter>>()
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
    let views = [
        ("front", FRONT),
        ("three-quarter", THREE_QUARTER),
        ("side", SIDE),
        ("back", BACK),
    ];
    for (set, indices, crooked) in [("random", 0..28, false), ("lopsided", 28..56, true)] {
        let named = views.map(|(name, view)| (format!("{set}-{name}"), view));
        if named.iter().any(|(name, _)| wanted(name)) {
            let critters = make(&mut indices.into_iter(), crooked, false);
            for (name, view) in named {
                if wanted(&name) {
                    write(&name, still(&renderer, &critters, seed, view))?;
                }
            }
        }
    }
    if wanted("moods") {
        let critters = make(&mut MOVING.into_iter(), false, true);
        write("moods", moods(&renderer, &critters, seed))?;
    }
    if wanted("mood-strips") {
        let critters = make(&mut MOVING.into_iter().take(2), false, true);
        write("mood-strips", mood_strips(&renderer, &critters, seed))?;
    }
    if wanted("reactions") {
        let critters = make(&mut MOVING.into_iter().take(2), false, true);
        write("reactions", reactions(&renderer, &critters, seed))?;
    }
    if wanted("beside-2d-and-3") {
        let critters = make(&mut (0..14), false, false);
        write("beside-2d-and-3", beside(&renderer, &critters, seed))?;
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
        let critters = make(&mut std::iter::once(index), crooked, false);
        write(name, close(&renderer, &critters[0], seed))?;
    }
    Ok(())
}
