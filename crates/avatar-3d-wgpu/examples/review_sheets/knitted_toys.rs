//! The review sheets of the 3D Knitted toys, drawn with
//! `--knitted-toys DIR`.
//!
//! Each sheet is a PNG with a TSV of the same name listing every cell's
//! toy, version, colour scheme, mood, view and face state. Probe toys are
//! probe genomes (`probe/<seed>`, `avatar_svg::wild::probe_genome`), each
//! built at version 2 in the colours its own genome picks; corpus toys are
//! the Knitted toys corpus genomes (`vectors/knitted-toys/corpus.tsv`) at
//! version 1. Every frame is posed at rest with the idle layer off, at
//! [`SMALL`] px, from the views Wild's sheets use, the stage's solo
//! three-quarter view among them, the knit drawn at [`KNIT_DETAIL`]
//! pixels.
//!
//! - `knitted-random-a` and `knitted-random-b`: probe genomes 0 to 7 and 8
//!   to 15, one row each, at the solo view, the side and the back;
//! - `knitted-corpus`: the corpus genomes at the solo view;
//! - `knitted-2d`: the first eight corpus genomes, one row each: the 2D
//!   toy, then the 3D from the front and the solo view;
//! - `knitted-moods`: the first probe toy in the seven moods, each held in
//!   its posture;
//! - `knitted-faces`: the first probe toys with stalk eyes, with eye bumps
//!   and with a muzzle, one row each: from the front, the solo view, the
//!   solo view talking with the mouth fully open, and blinking;
//! - `knitted-stacked`: the first probe toy with a head stacked on its
//!   body from the front, the solo view, the side and the back;
//! - `knitted-close`: the first corpus toy at [`LARGE`] px from the front
//!   and the solo view, so the stitches can be judged against the face;
//! - `knitted-probe-3`: probe 3 at [`LARGE`] px: its 2D drawing, then the
//!   3D from the front and the solo view, so its felt belly, which lies on
//!   a strongly curved body, can be checked for the body showing through;
//! - `knitted-strips-probe-<seed>`: probes [`STRIP_SEEDS`] at version 1 in
//!   motion (see `strips.rs`): an arm, an ear and no hand at all serving
//!   as the camera-side hand.

use std::fs;
use std::path::Path;

use avatar_3d::knitted_toys;
use avatar_3d::model::{texture_slots, BuildOptions, Model, MoodSet};
use avatar_3d::motion::{Actor, Pose};
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Image, Item, Renderer, Scene};
use avatar_knitted_toys::layout::{EyeMount, Layout, PartKind, Plan, SnoutKind, Version};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::{mood_name, Mood, MOODS};
use avatar_svg::wild::probe_genome;

use crate::robots::BACKGROUND;
use crate::sheet::Sheet;
use crate::strips;

/// The genome's length in bytes.
const GENOME_LEN: usize = 16_384;

/// The edge of a frame.
const SMALL: u32 = 288;

/// The edge of a close-up frame.
const LARGE: u32 = 576;

/// The knit detail size every frame is drawn at: full stitches.
const KNIT_DETAIL: f64 = 256.0;

/// The edge of every texture.
const TEXTURE_PX: u32 = 256;

/// The views: name, azimuth and elevation in degrees, as Wild's sheets
/// take them. The solo view is the stage's own for a creature alone.
const SOLO: (&str, f64, f64) = ("solo", 28.0, 12.0);
const FRONT: (&str, f64, f64) = ("front", 0.0, 4.0);
const SIDE: (&str, f64, f64) = ("side", 90.0, 8.0);
const BACK: (&str, f64, f64) = ("back", 180.0, 12.0);

/// Not a view: a cell showing the toy's 2D drawing in its mood.
const DRAWING: (&str, f64, f64) = ("2d", 0.0, 0.0);

/// The byte whose bit 0 picks the colours version 2 draws in.
const SCHEME_BYTE: usize = 16_002;

/// The probe genomes the motion strips show, at version 1, by the hand on
/// the camera side: an arm, an ear, and none (the body gesture).
const STRIP_SEEDS: [(&str, u64); 3] = [("arm", 2), ("ear", 26), ("none", 1)];

/// What a cell shows of the face.
#[derive(Clone, Copy, PartialEq)]
enum FaceState {
    Rest,
    Talking,
    Blinking,
}

impl FaceState {
    fn name(self) -> &'static str {
        match self {
            Self::Rest => "rest",
            Self::Talking => "talking",
            Self::Blinking => "blinking",
        }
    }
}

/// A toy built with one mood's textures and uploaded.
struct Toy {
    label: String,
    genome: Box<[u8; GENOME_LEN]>,
    version: Version,
    mood: Mood,
    model: Model,
    gpu: GpuRobot,
}

impl Toy {
    fn new(
        renderer: &Renderer,
        label: String,
        genome: Box<[u8; GENOME_LEN]>,
        version: Version,
        mood: Mood,
    ) -> Self {
        let options = BuildOptions::default()
            .with_texture_px(TEXTURE_PX)
            .with_moods(MoodSet::NONE.with(mood));
        let model = knitted_toys::build_with(&genome, version, options)
            .unwrap_or_else(|e| panic!("build {label}: {e}"));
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

    /// Makes the mood's talking faces resident in the talking slots.
    fn talk(&mut self, renderer: &Renderer) {
        let faces = knitted_toys::talking_faces(
            &self.genome,
            self.version,
            self.mood,
            TEXTURE_PX,
            KNIT_DETAIL as u32,
        );
        let base = self.model.textures.len();
        let keep: Vec<usize> = (0..base)
            .filter(|i| self.model.textures[*i].pixels.is_some())
            .collect();
        let fresh: Vec<(usize, Vec<u8>)> = faces.into_iter().map(|(i, p)| (base + i, p)).collect();
        assert!(fresh
            .iter()
            .all(|(slot, _)| *slot < texture_slots(&self.model)));
        renderer.restock(&mut self.gpu, TEXTURE_PX, &keep, fresh);
    }

    /// The colour scheme its genome picks at its version.
    fn scheme(&self) -> &'static str {
        if self.version == Version::V2 && self.genome[SCHEME_BYTE] & 1 == 1 {
            "tog"
        } else {
            "today"
        }
    }

    /// The pose at rest in its mood, the face in `state`.
    fn pose(&self, state: FaceState) -> Pose {
        let mut pose = Actor::new(&self.model, self.mood)
            .without_idle()
            .evaluate(0.0);
        pose.face = self.mood;
        pose.blink = if state == FaceState::Blinking {
            1.0
        } else {
            0.0
        };
        pose.speech = if state == FaceState::Talking {
            1.0
        } else {
            0.0
        };
        pose
    }

    /// A frame `edge` px square from `view`, or its 2D drawing for
    /// [`DRAWING`].
    fn image(
        &self,
        renderer: &Renderer,
        view: (&str, f64, f64),
        state: FaceState,
        edge: u32,
    ) -> Image {
        if view.0 == DRAWING.0 {
            return self.drawing(edge);
        }
        let stage = View::from(&self.model.camera());
        renderer
            .render(&Scene {
                view: stage.orbit(view.1, view.2),
                width: edge,
                height: edge,
                background: Background::Opaque(BACKGROUND),
                shadows: true,
                items: &[Item {
                    robot: &self.model,
                    gpu: &self.gpu,
                    pose: &self.pose(state),
                    offset: [0.0; 3],
                    knit_detail_px: KNIT_DETAIL,
                }],
            })
            .unwrap_or_else(|e| panic!("render {}: {e}", self.label))
    }

    /// Its 2D drawing in its mood at its version, `edge` px square, over
    /// the sheets' background.
    fn drawing(&self, edge: u32) -> Image {
        let tree = match self.version {
            Version::V1 => avatar_knitted_toys::render_tree(&self.genome, self.mood, None),
            Version::V2 => avatar_knitted_toys::render_tree_v2(&self.genome, self.mood, None),
            Version::V3 => avatar_knitted_toys::render_tree_v3(&self.genome, self.mood, None),
            Version::V4 => avatar_knitted_toys::render_tree_v4(&self.genome, self.mood, None),
        };
        let raster = rasterize_tree(&tree, edge, &ImageOptions::default())
            .unwrap_or_else(|e| panic!("draw {} in 2D: {e:?}", self.label));
        // The raster is premultiplied: each channel plus the background's
        // share left by the pixel's coverage.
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
            width: edge,
            height: edge,
            pixels,
        }
    }
}

/// One cell: a toy, a view and its face state.
type Cell<'a> = (&'a Toy, (&'static str, f64, f64), FaceState);

/// Draws `cells` in rows of `columns`, each `edge` px square, labelled by
/// index, with its TSV.
fn sheet(renderer: &Renderer, cells: &[Cell], columns: u32, edge: u32) -> (Sheet, String) {
    let rows = (cells.len() as u32).div_ceil(columns);
    let mut sheet = Sheet::grid(columns, rows, edge, edge);
    let mut tsv = String::from("cell\ttoy\tversion\tscheme\tmood\tview\tface\n");
    for (i, (toy, view, state)) in cells.iter().enumerate() {
        let image = toy.image(renderer, *view, *state, edge);
        let (column, row) = (i as u32 % columns, i as u32 / columns);
        let (x, y) = Sheet::cell_origin(column, row, edge, edge);
        sheet.blit(&image, x, y);
        sheet.label(&format!("{i:02}"), i64::from(x) + 2, i64::from(y) + 2, 2);
        tsv.push_str(&format!(
            "{i:02}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            toy.label,
            if toy.version == Version::V1 { 1 } else { 2 },
            toy.scheme(),
            mood_name(toy.mood),
            view.0,
            state.name(),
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
    let list =
        fs::read_to_string(root.join("knitted-toys/corpus.tsv")).expect("the Knitted toys corpus");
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

/// Draws every Knitted toys sheet into `dir`.
pub fn run(dir: &Path, wanted: &dyn Fn(&str) -> bool) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let renderer = Renderer::new().map_err(|e| e.to_string())?;
    eprintln!(
        "review_sheets: {} on {:?}",
        renderer.adapter().name,
        renderer.adapter().backend
    );
    let rest = FaceState::Rest;
    let mut out: Vec<(String, (Sheet, String))> = Vec::new();
    for (name, seeds) in [("knitted-random-a", 0..8), ("knitted-random-b", 8..16)] {
        if wanted(name) {
            let toys: Vec<Toy> = seeds
                .map(|s| Toy::probe(&renderer, s, Mood::Neutral))
                .collect();
            let cells: Vec<Cell> = toys
                .iter()
                .flat_map(|t| [SOLO, SIDE, BACK].map(|v| (t, v, rest)))
                .collect();
            out.push((name.into(), sheet(&renderer, &cells, 3, SMALL)));
        }
    }
    let corpus_toy = |id: &str, genome: Box<[u8; GENOME_LEN]>| {
        Toy::new(
            &renderer,
            format!("corpus/{id}"),
            genome,
            Version::V1,
            Mood::Neutral,
        )
    };
    if wanted("knitted-corpus") {
        let toys: Vec<Toy> = corpus()
            .into_iter()
            .map(|(id, g)| corpus_toy(&id, g))
            .collect();
        let cells: Vec<Cell> = toys.iter().map(|t| (t, SOLO, rest)).collect();
        out.push(("knitted-corpus".into(), sheet(&renderer, &cells, 4, SMALL)));
    }
    if wanted("knitted-2d") {
        let toys: Vec<Toy> = corpus()
            .into_iter()
            .take(8)
            .map(|(id, g)| corpus_toy(&id, g))
            .collect();
        let cells: Vec<Cell> = toys
            .iter()
            .flat_map(|t| [DRAWING, FRONT, SOLO].map(|v| (t, v, rest)))
            .collect();
        out.push(("knitted-2d".into(), sheet(&renderer, &cells, 3, SMALL)));
    }
    if wanted("knitted-moods") {
        let toys: Vec<Toy> = MOODS.iter().map(|&m| Toy::probe(&renderer, 0, m)).collect();
        let cells: Vec<Cell> = toys.iter().map(|t| (t, SOLO, rest)).collect();
        out.push(("knitted-moods".into(), sheet(&renderer, &cells, 7, SMALL)));
    }
    if wanted("knitted-faces") {
        let seeds = [
            first_probe(|l| l.eye_mount() == EyeMount::Stalks),
            first_probe(|l| l.eye_mount() == EyeMount::Bumps),
            first_probe(|l| {
                l.parts()
                    .iter()
                    .any(|p| p.kind == PartKind::Snout(SnoutKind::Muzzle))
            }),
        ];
        let mut toys: Vec<Toy> = seeds
            .iter()
            .map(|&s| Toy::probe(&renderer, s, Mood::Neutral))
            .collect();
        for toy in &mut toys {
            toy.talk(&renderer);
        }
        let cells: Vec<Cell> = toys
            .iter()
            .flat_map(|t| {
                [
                    (t, FRONT, rest),
                    (t, SOLO, rest),
                    (t, SOLO, FaceState::Talking),
                    (t, SOLO, FaceState::Blinking),
                ]
            })
            .collect();
        out.push(("knitted-faces".into(), sheet(&renderer, &cells, 4, SMALL)));
    }
    if wanted("knitted-stacked") {
        let seed = first_probe(|l| l.plan() == Plan::Stacked);
        let toy = Toy::probe(&renderer, seed, Mood::Neutral);
        let cells: Vec<Cell> = [FRONT, SOLO, SIDE, BACK].map(|v| (&toy, v, rest)).to_vec();
        out.push(("knitted-stacked".into(), sheet(&renderer, &cells, 4, SMALL)));
    }
    if wanted("knitted-close") {
        let (id, genome) = corpus().into_iter().next().expect("a corpus genome");
        let toy = corpus_toy(&id, genome);
        let cells: Vec<Cell> = [FRONT, SOLO].map(|v| (&toy, v, rest)).to_vec();
        out.push(("knitted-close".into(), sheet(&renderer, &cells, 2, LARGE)));
    }
    if wanted("knitted-probe-3") {
        let toy = Toy::probe(&renderer, 3, Mood::Neutral);
        let cells: Vec<Cell> = [DRAWING, FRONT, SOLO].map(|v| (&toy, v, rest)).to_vec();
        out.push(("knitted-probe-3".into(), sheet(&renderer, &cells, 3, LARGE)));
    }
    if wanted("knitted-strips") {
        for (hand, seed) in STRIP_SEEDS {
            let genome = probe_genome(seed);
            let options = BuildOptions::default().with_texture_px(TEXTURE_PX);
            let model = knitted_toys::build_with(&genome, Version::V1, options)
                .unwrap_or_else(|e| panic!("build probe/{seed}: {e}"));
            let mut gpu = renderer.upload(&model);
            let faces = knitted_toys::talking_faces(
                &genome,
                Version::V1,
                Mood::Neutral,
                TEXTURE_PX,
                KNIT_DETAIL as u32,
            );
            let base = model.textures.len();
            let keep: Vec<usize> = (0..base)
                .filter(|i| model.textures[*i].pixels.is_some())
                .collect();
            let fresh = faces.into_iter().map(|(i, p)| (base + i, p)).collect();
            renderer.restock(&mut gpu, TEXTURE_PX, &keep, fresh);
            let subject = strips::Subject {
                label: format!("probe/{seed}/V1 ({hand} hand)"),
                model: &model,
                gpu: &gpu,
                knit_detail_px: KNIT_DETAIL,
            };
            out.push((
                format!("knitted-strips-probe-{seed}"),
                strips::strips(&renderer, &subject),
            ));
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
