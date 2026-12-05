//! The review sheets of the 3D Sprouts, drawn with `--sprouts DIR`.
//!
//! Each sheet is a PNG with a TSV of the same name listing every cell's
//! creature, version, colour scheme, mood and view. Probe creatures are
//! probe genomes (`probe/<seed>`, `avatar_svg::wild::probe_genome`), each
//! built at version 2 in the colours its own genome picks; corpus creatures
//! are the Sprouts corpus genomes (`vectors/sprouts/corpus.tsv`) at
//! version 1. Every frame is posed at rest with the idle layer off, at
//! [`SMALL`] px, from the views Wild's sheets use, the stage's solo
//! three-quarter view among them.
//!
//! - `sprouts-random-a` and `sprouts-random-b`: probe genomes 0 to 7 and 8
//!   to 15, one row each, at the solo view, the side and the back;
//! - `sprouts-corpus`: the corpus genomes at the solo view;
//! - `sprouts-moods`: the first probe creature with a coat, in the seven
//!   moods (the faces change; the posture keeps its rest);
//! - `sprouts-coat`: that creature's coat ring from the front, the solo
//!   view, the side and the back;
//! - `sprouts-rosette`, `sprouts-taproot` and `sprouts-pod`: the first
//!   probe creature with that body, from the front, the solo view, the
//!   side and the back: the rosette's lobes and the curls at a taproot's
//!   and a pod's tips.

use std::fs;
use std::path::Path;

use avatar_3d::model::{BuildOptions, Model, MoodSet};
use avatar_3d::motion::{Actor, Pose};
use avatar_3d::sprouts;
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Item, Renderer, Scene};
use avatar_small_robots::{mood_name, Mood, MOODS};
use avatar_sprouts::layout::{Layout, Version};
use avatar_sprouts::GENOME_LEN;
use avatar_svg::wild::probe_genome;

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

/// The byte whose bit 0 picks the colours version 2 draws in.
const SCHEME_BYTE: usize = 16_002;

/// A Sprout built with one mood's textures and uploaded.
struct Creature {
    label: String,
    genome: Box<[u8; GENOME_LEN]>,
    version: Version,
    mood: Mood,
    model: Model,
    gpu: GpuRobot,
}

impl Creature {
    /// `genome` at `version` with the textures of `mood`, keeping only that
    /// mood's front surface.
    fn new(
        renderer: &Renderer,
        label: String,
        genome: Box<[u8; GENOME_LEN]>,
        version: Version,
        mood: Mood,
    ) -> Self {
        let options = BuildOptions::default().with_moods(MoodSet::NONE.with(mood));
        let mut model = sprouts::build_with(&genome, version, options)
            .unwrap_or_else(|e| panic!("build {label}: {e}"));
        model.textures.retain(|t| {
            let content = t.binding.content;
            content.is_face() || content.mood().is_none_or(|m| m == mood)
        });
        let gpu = renderer.upload(&model);
        Self {
            label,
            genome,
            version,
            mood,
            model,
            gpu,
        }
    }

    /// Probe genome `seed` at version 2.
    fn probe(renderer: &Renderer, seed: u64, mood: Mood) -> Self {
        let genome = Box::new(probe_genome(seed));
        Self::new(renderer, format!("probe/{seed}"), genome, Version::V2, mood)
    }

    /// The colour scheme its genome picks at its version.
    fn scheme(&self) -> &'static str {
        if self.version == Version::V2 && self.genome[SCHEME_BYTE] & 1 == 1 {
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
                    pose: &self.pose(),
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
            "{i:02}\t{}\t{}\t{}\t{}\t{}\n",
            creature.label,
            if creature.version == Version::V1 {
                1
            } else {
                2
            },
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
        .find(|s| keep(&Layout::from_genome(&probe_genome(*s), Version::V2)))
        .expect("some probe genome qualifies")
}

/// The corpus genomes at version 1, each once, with their ids.
fn corpus() -> Vec<(String, Box<[u8; GENOME_LEN]>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors");
    let list = fs::read_to_string(root.join("sprouts/corpus.tsv")).expect("the Sprouts corpus");
    let mut out: Vec<(String, Box<[u8; GENOME_LEN]>)> = Vec::new();
    for line in list
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let columns: Vec<&str> = line.split('\t').collect();
        if columns[2].trim() != "1" || out.iter().any(|(id, _)| id == columns[0]) {
            continue;
        }
        let hex = fs::read_to_string(root.join(format!("wild/{}.hex", columns[0])))
            .expect("a corpus genome");
        let hex = hex.trim();
        let mut genome = Box::new([0_u8; GENOME_LEN]);
        for (i, byte) in genome.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex");
        }
        out.push((columns[0].to_owned(), genome));
    }
    out
}

/// Draws every Sprouts sheet into `dir`.
pub fn run(dir: &Path, wanted: &dyn Fn(&str) -> bool) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let renderer = Renderer::new().map_err(|e| e.to_string())?;
    eprintln!(
        "review_sheets: {} on {:?}",
        renderer.adapter().name,
        renderer.adapter().backend
    );
    let mut out: Vec<(String, (Sheet, String))> = Vec::new();
    for (name, seeds) in [("sprouts-random-a", 0..8), ("sprouts-random-b", 8..16)] {
        if wanted(name) {
            let creatures: Vec<Creature> = seeds
                .map(|s| Creature::probe(&renderer, s, Mood::Neutral))
                .collect();
            let cells: Vec<_> = creatures
                .iter()
                .flat_map(|c| [SOLO, SIDE, BACK].map(|v| (c, v)))
                .collect();
            out.push((name.into(), sheet(&renderer, &cells, 3)));
        }
    }
    if wanted("sprouts-corpus") {
        let creatures: Vec<Creature> = corpus()
            .into_iter()
            .map(|(id, genome)| {
                Creature::new(
                    &renderer,
                    format!("corpus/{id}"),
                    genome,
                    Version::V1,
                    Mood::Neutral,
                )
            })
            .collect();
        let cells: Vec<_> = creatures.iter().map(|c| (c, SOLO)).collect();
        out.push(("sprouts-corpus".into(), sheet(&renderer, &cells, 4)));
    }
    let coated = first_probe(|l| l.coat(avatar_svg::Mood::Neutral).is_some());
    if wanted("sprouts-moods") {
        let creatures: Vec<Creature> = MOODS
            .iter()
            .map(|&m| Creature::probe(&renderer, coated, m))
            .collect();
        let cells: Vec<_> = creatures.iter().map(|c| (c, SOLO)).collect();
        out.push(("sprouts-moods".into(), sheet(&renderer, &cells, 7)));
    }
    let mut bodies = vec![("sprouts-coat", coated)];
    for kind in ["rosette", "taproot", "pod"] {
        bodies.push((
            match kind {
                "rosette" => "sprouts-rosette",
                "taproot" => "sprouts-taproot",
                _ => "sprouts-pod",
            },
            first_probe(|l| l.body().kind == kind),
        ));
    }
    for (name, seed) in bodies {
        if wanted(name) {
            let creature = Creature::probe(&renderer, seed, Mood::Neutral);
            let cells: Vec<_> = [FRONT, SOLO, SIDE, BACK].map(|v| (&creature, v)).to_vec();
            out.push((name.into(), sheet(&renderer, &cells, 4)));
        }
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
