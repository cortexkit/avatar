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
//!   moods, each held in its posture;
//! - `sprouts-coat`: that creature's coat ring from the front, the solo
//!   view, the side and the back;
//! - `sprouts-rosette`, `sprouts-taproot` and `sprouts-pod`: the first
//!   probe creature with that body, from the front, the solo view, the
//!   side and the back: the rosette's lobes and the curls at a taproot's
//!   and a pod's tips;
//! - `sprouts-rosette-moods`: the first probe creature with a rosette in
//!   the seven moods, one row each: its 2D drawing in that mood, then the
//!   3D from the front and the solo view, so the lobes the 2D lengthens,
//!   narrows and droops by mood can be set against the 3D's, which keep
//!   their rest shape;
//! - `sprouts-blooms`: probe [`LATE_PAIR`] at version 1, whose flower pair
//!   blooms on one side while the other is still a bud in some moods, in
//!   the seven moods: its 2D drawings in one row, then the 3D from the
//!   front, each held in its posture, so the blooms opening and closing,
//!   the blades folding and the body's shift and tilt can be set against
//!   the 2D's;
//! - `sprouts-strips-probe-<seed>`: probes [`STRIP_SEEDS`] at version 1 in
//!   motion (see `strips.rs`): a welded arm, a leaf and no hand at all
//!   serving as the camera-side hand;
//! - `sprouts-organ-shapes`: the corpus genomes [`ORGAN_GENOMES`] at
//!   version 1, one row each, in the moods [`ORGAN_MOODS`]: for each mood
//!   its 2D drawing, then the 3D from the front, so the leaves' and
//!   flowers' outlines, bends and folds can be set against the 2D's, at
//!   [`LARGE`] px;
//! - `sprouts-round-sides`: probe [`ROUND_FIRST`] and then the first
//!   probe creatures at version 2 whose body outline is about as wide as
//!   it is tall ([`ROUND_ASPECT`]), [`ROUND`] in all, two to a row, each
//!   from the front and the side, to judge how deep a round body looks.
//!
//! The close-ups are drawn at [`LARGE`] px, the creatures at version 1:
//!
//! - `sprouts-close-probe-3`: probe 3 from the front and the side, to
//!   judge how deep a round body looks;
//! - `sprouts-close-probe-44`: probe 44, whose welded arm lies along the
//!   body so a leaf serves as that hand, from the front and the solo view;
//! - `sprouts-close-worst`: the constructed worst-case genome built within
//!   the bone cap its budget test forces, so it is reduced as a creature
//!   over the cap is, in its bristling mood with every coat site's bone
//!   scaled by the mood's bristle, then in its bud mood with every petal
//!   hinge closed, as the budget test poses it, each from the front, the
//!   solo view, the side and the back, so the coat's and the flowers'
//!   contact with their hosts can be seen.

use std::fs;
use std::path::Path;

use avatar_3d::model::{BuildOptions, Model, MoodSet};
use avatar_3d::motion::math::{compose, m_mul, q_from_axis_angle, IDENTITY, M4};
use avatar_3d::motion::{Actor, Pose};
use avatar_3d::sprouts;
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Image, Item, Renderer, Scene};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::{mood_name, Mood, MOODS};
use avatar_sprouts::layout::{Layout, Version};
use avatar_sprouts::GENOME_LEN;
use avatar_svg::wild::probe_genome;

use crate::robots::BACKGROUND;
use crate::sheet::Sheet;
use crate::strips;

/// The constructed worst-case genome and the poses its budget test checks
/// it in, shared with the 3D Sprouts tests.
#[path = "../../../avatar-3d/tests/sprouts/worst.rs"]
mod worst;

/// The edge of a frame.
const SMALL: u32 = 288;

/// The edge of a close-up frame.
const LARGE: u32 = 576;

/// The views: name, azimuth and elevation in degrees, as Wild's sheets
/// take them. The solo view is the stage's own for a creature alone.
const SOLO: (&str, f64, f64) = ("solo", 28.0, 12.0);
const FRONT: (&str, f64, f64) = ("front", 0.0, 4.0);
const SIDE: (&str, f64, f64) = ("side", 90.0, 8.0);
const BACK: (&str, f64, f64) = ("back", 180.0, 12.0);

/// Not a view: a cell showing the creature's 2D drawing in its mood, on
/// the whole 2D canvas.
const DRAWING: (&str, f64, f64) = ("2d", 0.0, 0.0);

/// The byte whose bit 0 picks the colours version 2 draws in.
const SCHEME_BYTE: usize = 16_002;

/// The probe genome whose flower pair blooms late on one side.
const LATE_PAIR: u64 = 35;

/// The probe genomes the motion strips show, at version 1, by the hand on
/// the camera side: a welded arm, a leaf, and none (the body gesture).
const STRIP_SEEDS: [(&str, u64); 3] = [("arm", 0), ("leaf", 39), ("none", 2)];

/// The corpus genomes whose leaves and flowers the organ-shapes sheet sets
/// against the 2D's, and the moods it shows them in.
const ORGAN_GENOMES: [&str; 3] = ["wild-port-0007", "wild-port-0000", "wild-port-0001"];
const ORGAN_MOODS: [Mood; 3] = [Mood::Neutral, Mood::Sad, Mood::Sleepy];

/// How many round bodies the round-sides sheet shows, the first of them
/// probe [`ROUND_FIRST`].
const ROUND: usize = 8;

/// The probe genome the round-sides sheet shows first: a lettuce-like
/// rosette, round from the front, whose lobes leave its largest inside
/// disc small for its width.
const ROUND_FIRST: u64 = 1;

/// The least and greatest width over height of a body outline the
/// round-sides sheet counts as round.
const ROUND_ASPECT: (f64, f64) = (0.85, 1.18);

/// A Sprout built with one mood's textures and uploaded.
struct Creature {
    label: String,
    genome: Box<[u8; GENOME_LEN]>,
    version: Version,
    mood: Mood,
    model: Model,
    gpu: GpuRobot,
    /// Bone matrices that replace the rest pose's, for a creature posed by
    /// hand; `None` for the rest pose.
    bones: Option<Vec<M4>>,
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
        let model = sprouts::build_with(&genome, version, options)
            .unwrap_or_else(|e| panic!("build {label}: {e}"));
        Self::upload(renderer, label, genome, version, mood, model)
    }

    /// As [`Self::new`], but built within `bones` bones, reduced as a
    /// creature over the bone cap is.
    fn within(
        renderer: &Renderer,
        label: String,
        genome: Box<[u8; GENOME_LEN]>,
        version: Version,
        mood: Mood,
        bones: usize,
    ) -> Self {
        let options = BuildOptions::default().with_moods(MoodSet::NONE.with(mood));
        let model = sprouts::build_within(&genome, version, options, bones)
            .unwrap_or_else(|e| panic!("build {label}: {e}"));
        Self::upload(renderer, label, genome, version, mood, model)
    }

    /// Keeps only `mood`'s front surface of `model` and uploads it.
    fn upload(
        renderer: &Renderer,
        label: String,
        genome: Box<[u8; GENOME_LEN]>,
        version: Version,
        mood: Mood,
        mut model: Model,
    ) -> Self {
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
            bones: None,
        }
    }

    /// Probe genome `seed` at version 2.
    fn probe(renderer: &Renderer, seed: u64, mood: Mood) -> Self {
        Self::probe_at(renderer, seed, Version::V2, mood)
    }

    /// Probe genome `seed` at `version`.
    fn probe_at(renderer: &Renderer, seed: u64, version: Version, mood: Mood) -> Self {
        let genome = Box::new(probe_genome(seed));
        Self::new(renderer, format!("probe/{seed}"), genome, version, mood)
    }

    /// The colour scheme its genome picks at its version.
    fn scheme(&self) -> &'static str {
        if self.version == Version::V2 && self.genome[SCHEME_BYTE] & 1 == 1 {
            "tog"
        } else {
            "today"
        }
    }

    /// The pose at rest in its mood, eyes open, mouth as the mood draws it,
    /// with the bones posed by hand where it has them.
    fn pose(&self) -> Pose {
        let mut pose = Actor::new(&self.model, self.mood)
            .without_idle()
            .evaluate(0.0);
        pose.face = self.mood;
        pose.blink = 0.0;
        pose.speech = 0.0;
        if let Some(bones) = &self.bones {
            pose.bones.clone_from(bones);
        }
        pose
    }

    /// A frame `edge` px square from `view`, or its 2D drawing for
    /// [`DRAWING`].
    fn image(&self, renderer: &Renderer, view: (&str, f64, f64), edge: u32) -> Image {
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
                    pose: &self.pose(),
                    offset: [0.0; 3],
                    knit_detail_px: 0.0,
                }],
            })
            .unwrap_or_else(|e| panic!("render {}: {e}", self.label))
    }

    /// Its 2D drawing in its mood at its version, `edge` px square, over
    /// the sheets' background.
    fn drawing(&self, edge: u32) -> Image {
        let tree = match self.version {
            Version::V1 => avatar_sprouts::render_tree(&self.genome, self.mood),
            Version::V2 => avatar_sprouts::render_tree_v2(&self.genome, self.mood),
            Version::V3 => avatar_sprouts::render_tree_v3(&self.genome, self.mood),
            Version::V4 => avatar_sprouts::render_tree_v4(&self.genome, self.mood),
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

/// The bone matrices of `model` at rest but for `turns`: each a bone, the
/// unit model-space axis it turns about, the angle in radians and a
/// uniform scale about its joint. A turned bone's parents must be at rest,
/// so that its axis is the same in its parent's frame as in model space.
fn posed_bones(model: &Model, turns: &[(usize, [f64; 3], f64, f64)]) -> Vec<M4> {
    let mut world: Vec<M4> = Vec::with_capacity(model.bones.len());
    for (j, bone) in model.bones.iter().enumerate() {
        let parent = bone.parent.map_or([0.0; 3], |p| model.bones[p].joint);
        let offset = [0, 1, 2].map(|k| bone.joint[k] - parent[k]);
        let (q, s) = turns
            .iter()
            .find(|t| t.0 == j)
            .map_or((IDENTITY, 1.0), |&(_, axis, angle, scale)| {
                (q_from_axis_angle(axis, angle), scale)
            });
        let local = compose(offset, q, [s; 3]);
        world.push(match bone.parent {
            Some(p) => m_mul(&world[p], &local),
            None => local,
        });
    }
    world
}

/// Draws `cells`, each a creature and a view, in rows of `columns`, each
/// `edge` px square, labelled by index, with its TSV.
fn sheet(
    renderer: &Renderer,
    cells: &[(&Creature, (&'static str, f64, f64))],
    columns: u32,
    edge: u32,
) -> (Sheet, String) {
    let rows = (cells.len() as u32).div_ceil(columns);
    let mut sheet = Sheet::grid(columns, rows, edge, edge);
    let mut tsv = String::from("cell\tcreature\tversion\tscheme\tmood\tview\n");
    for (i, (creature, view)) in cells.iter().enumerate() {
        let image = creature.image(renderer, *view, edge);
        let (column, row) = (i as u32 % columns, i as u32 / columns);
        let (x, y) = Sheet::cell_origin(column, row, edge, edge);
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
            out.push((name.into(), sheet(&renderer, &cells, 3, SMALL)));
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
        out.push(("sprouts-corpus".into(), sheet(&renderer, &cells, 4, SMALL)));
    }
    let coated = first_probe(|l| l.coat(avatar_svg::Mood::Neutral).is_some());
    if wanted("sprouts-moods") {
        let creatures: Vec<Creature> = MOODS
            .iter()
            .map(|&m| Creature::probe(&renderer, coated, m))
            .collect();
        let cells: Vec<_> = creatures.iter().map(|c| (c, SOLO)).collect();
        out.push(("sprouts-moods".into(), sheet(&renderer, &cells, 7, SMALL)));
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
            out.push((name.into(), sheet(&renderer, &cells, 4, SMALL)));
        }
    }
    if wanted("sprouts-rosette-moods") {
        let rosette = first_probe(|l| l.body().kind == "rosette");
        let creatures: Vec<Creature> = MOODS
            .iter()
            .map(|&m| Creature::probe(&renderer, rosette, m))
            .collect();
        let cells: Vec<_> = creatures
            .iter()
            .flat_map(|c| [DRAWING, FRONT, SOLO].map(|v| (c, v)))
            .collect();
        out.push((
            "sprouts-rosette-moods".into(),
            sheet(&renderer, &cells, 3, SMALL),
        ));
    }
    if wanted("sprouts-blooms") {
        let creatures: Vec<Creature> = MOODS
            .iter()
            .map(|&m| Creature::probe_at(&renderer, LATE_PAIR, Version::V1, m))
            .collect();
        let cells: Vec<_> = [DRAWING, FRONT]
            .into_iter()
            .flat_map(|v| creatures.iter().map(move |c| (c, v)))
            .collect();
        out.push(("sprouts-blooms".into(), sheet(&renderer, &cells, 7, SMALL)));
    }
    if wanted("sprouts-strips") {
        for (hand, seed) in STRIP_SEEDS {
            let genome = probe_genome(seed);
            let model = sprouts::build_with(&genome, Version::V1, BuildOptions::default())
                .unwrap_or_else(|e| panic!("build probe/{seed}: {e}"));
            let mut gpu = renderer.upload(&model);
            let px = BuildOptions::default().texture_px;
            let faces = sprouts::talking_faces(&genome, Version::V1, Mood::Neutral, px);
            let base = model.textures.len();
            let keep: Vec<usize> = (0..base)
                .filter(|i| model.textures[*i].pixels.is_some())
                .collect();
            let fresh = faces.into_iter().map(|(i, p)| (base + i, p)).collect();
            renderer.restock(&mut gpu, px, &keep, fresh);
            let subject = strips::Subject {
                label: format!("probe/{seed}/V1 ({hand} hand)"),
                model: &model,
                gpu: &gpu,
                knit_detail_px: 0.0,
            };
            out.push((
                format!("sprouts-strips-probe-{seed}"),
                strips::strips(&renderer, &subject),
            ));
        }
    }
    for (name, seed, views) in [
        ("sprouts-close-probe-3", 3, [FRONT, SIDE]),
        ("sprouts-close-probe-44", 44, [FRONT, SOLO]),
    ] {
        if wanted(name) {
            let creature = Creature::probe_at(&renderer, seed, Version::V1, Mood::Neutral);
            let cells: Vec<_> = views.map(|v| (&creature, v)).to_vec();
            out.push((name.into(), sheet(&renderer, &cells, 2, LARGE)));
        }
    }
    if wanted("sprouts-close-worst") {
        let genome = worst::worst();
        let layout = Layout::from_genome(&genome, Version::V1);
        let worst_at = |pose: &str, mood: Mood| {
            Creature::within(
                &renderer,
                format!("worst/cap-{}/{pose}", worst::FORCED_CAP),
                genome.clone(),
                Version::V1,
                mood,
                worst::FORCED_CAP,
            )
        };
        let bristling = worst::mood_by(&layout, |l, m| l.pose(m).bristle, false);
        let mut bristled = worst_at("bristling", bristling);
        let scale = worst::bristle(&layout, bristling);
        let turns: Vec<_> = sprouts::extension(&bristled.model)
            .coat
            .iter()
            .filter_map(|site| site.bone)
            .map(|bone| (bone, [0.0, 0.0, 1.0], 0.0, scale))
            .collect();
        bristled.bones = Some(posed_bones(&bristled.model, &turns));
        let bud = worst::mood_by(&layout, |l, m| l.pose(m).bloom, true);
        let mut budded = worst_at("bud", bud);
        let turns: Vec<_> = worst::closing(&budded.model, &layout)
            .into_iter()
            .map(|(bone, axis, angle)| (bone, axis, angle, 1.0))
            .collect();
        budded.bones = Some(posed_bones(&budded.model, &turns));
        let cells: Vec<_> = [&bristled, &budded]
            .into_iter()
            .flat_map(|c| [FRONT, SOLO, SIDE, BACK].map(|v| (c, v)))
            .collect();
        out.push((
            "sprouts-close-worst".into(),
            sheet(&renderer, &cells, 4, LARGE),
        ));
    }
    if wanted("sprouts-organ-shapes") {
        let genomes = corpus();
        let mut creatures: Vec<Creature> = Vec::new();
        for id in ORGAN_GENOMES {
            let (_, genome) = genomes
                .iter()
                .find(|(g, _)| g == id)
                .ok_or_else(|| format!("{id} is a corpus genome"))?;
            for mood in ORGAN_MOODS {
                creatures.push(Creature::new(
                    &renderer,
                    format!("corpus/{id}"),
                    genome.clone(),
                    Version::V1,
                    mood,
                ));
            }
        }
        let cells: Vec<_> = creatures
            .iter()
            .flat_map(|c| [DRAWING, FRONT].map(|v| (c, v)))
            .collect();
        out.push((
            "sprouts-organ-shapes".into(),
            sheet(&renderer, &cells, 2 * ORGAN_MOODS.len() as u32, LARGE),
        ));
    }
    if wanted("sprouts-round-sides") {
        let round = |l: &Layout| {
            let ps = l.body().outline.polygon(4);
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for p in &ps {
                lo = [lo[0].min(p.0), lo[1].min(p.1)];
                hi = [hi[0].max(p.0), hi[1].max(p.1)];
            }
            let aspect = (hi[0] - lo[0]) / (hi[1] - lo[1]).max(1e-9);
            (ROUND_ASPECT.0..=ROUND_ASPECT.1).contains(&aspect)
        };
        // Probe 1, a lettuce-like rosette, then the first round bodies.
        let seeds: Vec<u64> = std::iter::once(ROUND_FIRST)
            .chain(
                (0..)
                    .filter(|s| {
                        *s != ROUND_FIRST
                            && round(&Layout::from_genome(&probe_genome(*s), Version::V2))
                    })
                    .take(ROUND - 1),
            )
            .collect();
        let creatures: Vec<Creature> = seeds
            .into_iter()
            .map(|s| Creature::probe(&renderer, s, Mood::Neutral))
            .collect();
        let cells: Vec<_> = creatures
            .iter()
            .flat_map(|c| [FRONT, SIDE].map(|v| (c, v)))
            .collect();
        out.push((
            "sprouts-round-sides".into(),
            sheet(&renderer, &cells, 4, SMALL),
        ));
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
