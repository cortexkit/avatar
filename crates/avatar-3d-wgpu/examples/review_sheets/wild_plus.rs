//! The review sheets of the 3D Wild++ creatures, drawn with
//! `--wild-plus DIR`.
//!
//! Each sheet is a PNG with a TSV of the same name listing every cell's
//! creature, version, colour scheme, mood and view. Creatures are probe
//! genomes (`probe/<seed>`, `avatar_svg::wild::probe_genome`), each built
//! at version 2 in the colours its own genome picks: bit 0 of byte 16,002
//! clear draws today's colours, set the curated-palette colours. Every
//! frame is posed at rest with the idle layer off, at [`SMALL`] px, from
//! the views Wild's sheets use, the stage's solo three-quarter view among
//! them.
//!
//! - `wild-plus-random-a` and `wild-plus-random-b`: probe genomes 0 to 7
//!   and 8 to 15, one row each, at the solo view, the side and the back;
//! - `wild-plus-moods`: the first probe creature with eyes on stalks, in
//!   the seven moods;
//! - `wild-plus-shifted`: the first probe creature whose 2D drawing is
//!   shifted sideways (`avatar_wild_plus::Layout::shift`), from the front,
//!   the solo view, the side and the back.
//!
//! The renderer shows the first front surface a model lists
//! (`avatar_3d::model::TextureContent::Surface`), whatever the pose's
//! face set, so each frame is drawn from a model that keeps only its own
//! mood's front surface: the face set the stage shows in that mood.

use std::fs;
use std::path::Path;

use avatar_3d::model::{BuildOptions, Model, MoodSet};
use avatar_3d::motion::{Actor, Pose};
use avatar_3d::wild_plus;
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Item, Renderer, Scene};
use avatar_small_robots::{mood_name, Mood, MOODS};
use avatar_svg::wild::{probe_genome, GENOME_LEN};
use avatar_wild_plus::{Layout, Version};

use crate::robots::BACKGROUND;
use crate::sheet::Sheet;

/// The edge of a frame.
const SMALL: u32 = 288;

/// The views: name, azimuth and elevation in degrees, as Wild's sheets
/// take them. The solo view is the stage's own for a creature alone.
const SOLO: (&str, f64, f64) = ("solo", 28.0, 12.0);
const FRONT: (&str, f64, f64) = ("front", 0.0, 4.0);
const SIDE: (&str, f64, f64) = ("side", 90.0, 8.0);
const BACK: (&str, f64, f64) = ("back", 180.0, 12.0);

/// The version every creature is built at.
const VERSION: Version = Version::V2;
/// The byte whose bit 0 picks the colours version 2 draws in.
const SCHEME_BYTE: usize = 16_002;

/// A Wild++ creature built with one mood's textures and uploaded.
struct Creature {
    label: String,
    genome: Box<[u8; GENOME_LEN]>,
    mood: Mood,
    model: Model,
    gpu: GpuRobot,
}

impl Creature {
    /// Probe genome `seed` at [`VERSION`] with the textures of `mood`,
    /// keeping only that mood's front surface.
    fn new(renderer: &Renderer, seed: u64, mood: Mood) -> Self {
        let genome = Box::new(probe_genome(seed));
        let options = BuildOptions::default().with_moods(MoodSet::NONE.with(mood));
        let mut model = wild_plus::build_with(&genome, VERSION, options)
            .unwrap_or_else(|e| panic!("build probe {seed}: {e}"));
        model.textures.retain(|t| {
            let content = t.binding.content;
            content.is_face() || content.mood().is_none_or(|m| m == mood)
        });
        let gpu = renderer.upload(&model);
        Self {
            label: format!("probe/{seed}"),
            genome,
            mood,
            model,
            gpu,
        }
    }

    /// The colour scheme its genome picks.
    fn scheme(&self) -> &'static str {
        if self.genome[SCHEME_BYTE] & 1 == 1 {
            "tog"
        } else {
            "today"
        }
    }

    /// The pose at rest in its mood, eyes open, mouth as the mood draws it.
    fn pose(&self) -> Pose {
        let mut pose = Actor::new(&self.model, self.mood)
            .without_idle()
            .evaluate(0.0);
        pose.face = self.mood;
        pose.blink = 0.0;
        pose.speech = 0.0;
        pose
    }

    fn render(&self, renderer: &Renderer, view: (&str, f64, f64)) -> avatar_3d_wgpu::Image {
        let stage = View::from(&self.model.camera());
        let pose = self.pose();
        renderer
            .render(&Scene {
                view: stage.orbit(view.1, view.2),
                width: SMALL,
                height: SMALL,
                background: Background::Opaque(BACKGROUND),
                shadows: true,
                items: &[Item {
                    robot: &self.model,
                    gpu: &self.gpu,
                    pose: &pose,
                    offset: [0.0; 3],
                    knit_detail_px: 0.0,
                }],
            })
            .unwrap_or_else(|e| panic!("render {}: {e}", self.label))
    }
}

/// Draws `cells`, each a creature and a view, in rows of `columns`,
/// labelled by index, with its TSV.
fn sheet(
    renderer: &Renderer,
    cells: &[(&Creature, (&'static str, f64, f64))],
    columns: u32,
) -> (Sheet, String) {
    let rows = (cells.len() as u32).div_ceil(columns);
    let mut sheet = Sheet::grid(columns, rows, SMALL, SMALL);
    let mut tsv = String::from("cell\tcreature\tversion\tscheme\tmood\tview\n");
    for (i, (creature, view)) in cells.iter().enumerate() {
        let image = creature.render(renderer, *view);
        let (column, row) = (i as u32 % columns, i as u32 / columns);
        let (x, y) = Sheet::cell_origin(column, row, SMALL, SMALL);
        sheet.blit(&image, x, y);
        sheet.label(&format!("{i:02}"), i64::from(x) + 2, i64::from(y) + 2, 2);
        tsv.push_str(&format!(
            "{i:02}\t{}\t2\t{}\t{}\t{}\n",
            creature.label,
            creature.scheme(),
            mood_name(creature.mood),
            view.0
        ));
    }
    (sheet, tsv)
}

/// The first probe seed from 0 whose version 2 layout `keep` accepts.
fn first_probe(keep: impl Fn(&Layout) -> bool) -> u64 {
    (0..)
        .find(|s| keep(&Layout::from_genome(&probe_genome(*s), VERSION)))
        .expect("some probe genome qualifies")
}

/// Draws every Wild++ sheet into `dir`.
pub fn run(dir: &Path, wanted: &dyn Fn(&str) -> bool) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let renderer = Renderer::new().map_err(|e| e.to_string())?;
    eprintln!(
        "review_sheets: {} on {:?}",
        renderer.adapter().name,
        renderer.adapter().backend
    );
    let mut out: Vec<(String, (Sheet, String))> = Vec::new();
    for (name, seeds) in [("wild-plus-random-a", 0..8), ("wild-plus-random-b", 8..16)] {
        if wanted(name) {
            let creatures: Vec<Creature> = seeds
                .map(|s| Creature::new(&renderer, s, Mood::Neutral))
                .collect();
            let cells: Vec<_> = creatures
                .iter()
                .flat_map(|c| [SOLO, SIDE, BACK].map(|v| (c, v)))
                .collect();
            out.push((name.into(), sheet(&renderer, &cells, 3)));
        }
    }
    if wanted("wild-plus-moods") {
        let seed = first_probe(|l| !l.stalk_eyes().is_empty());
        let creatures: Vec<Creature> = MOODS
            .iter()
            .map(|&m| Creature::new(&renderer, seed, m))
            .collect();
        let cells: Vec<_> = creatures.iter().map(|c| (c, SOLO)).collect();
        out.push(("wild-plus-moods".into(), sheet(&renderer, &cells, 7)));
    }
    if wanted("wild-plus-shifted") {
        let seed = first_probe(|l| l.shift() != 0.0);
        let creature = Creature::new(&renderer, seed, Mood::Neutral);
        let cells: Vec<_> = [FRONT, SOLO, SIDE, BACK].map(|v| (&creature, v)).to_vec();
        out.push(("wild-plus-shifted".into(), sheet(&renderer, &cells, 4)));
    }
    for (name, (sheet, tsv)) in &out {
        let png = dir.join(format!("{name}.png"));
        sheet.write_png(&png).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{name}.tsv"));
        fs::write(&path, tsv).map_err(|e| format!("write {}: {e}", path.display()))?;
        eprintln!(
            "review_sheets: wrote {} ({}x{})",
            png.display(),
            sheet.width,
            sheet.height
        );
    }
    Ok(())
}
