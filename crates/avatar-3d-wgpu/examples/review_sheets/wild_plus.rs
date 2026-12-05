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
//!   the solo view, the side and the back;
//! - `wild-plus-strips-<creature>`: [`STRIP_SEEDS`] and the first probe
//!   creature with eyes on stalks in motion, in the neutral mood, six
//!   frames a row (see [`strips`]): each reaction, then hello and done
//!   from the side, each status loop, a settle awake and a settle asleep,
//!   and talking. These frames are posed by the actor, idle included where
//!   noted, not at rest, and their creatures keep every mood's faces, so a
//!   reaction's face shows, but only the neutral front surface.
//!
//! The renderer shows the first front surface a model lists
//! (`avatar_3d::model::TextureContent::Surface`), whatever the pose's
//! face set, so each frame is drawn from a model that keeps only its own
//! mood's front surface: the face set the stage shows in that mood.

use std::fs;
use std::path::Path;

use avatar_3d::model::{texture_slots, BuildOptions, Model, MoodSet, TEXTURE_PX};
use avatar_3d::motion::{Actor, Pose, Rest, LOOP_BLEND, REACTIONS, STATUS_LOOPS};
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

/// The probe creatures `wild-plus-strips-*` shows beside the first one with
/// stalk eyes: a side limb for a hand, an ear-like part for a hand, and no
/// hand at all (the motion tests' hand fixtures).
const STRIP_SEEDS: [u64; 3] = [0, 4, 2];

/// The voice levels the talking strip speaks with, one every 0.1 s from
/// 0.1 s, then silence.
const STRIP_LEVELS: [f64; 14] = [
    0.2, 0.6, 0.9, 0.4, 0.8, 1.0, 0.3, 0.7, 0.5, 0.9, 0.6, 0.2, 0.8, 0.4,
];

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

    /// Probe genome `seed` at [`VERSION`] with every mood's faces, for the
    /// strips, and the neutral front surface alone, which the renderer
    /// shows whatever the face set.
    fn moving(renderer: &Renderer, seed: u64) -> Self {
        let genome = Box::new(probe_genome(seed));
        let options = BuildOptions::default().with_moods(MoodSet::ALL);
        let mut model = wild_plus::build_with(&genome, VERSION, options)
            .unwrap_or_else(|e| panic!("build probe {seed}: {e}"));
        model.textures.retain(|t| {
            let content = t.binding.content;
            content.is_face() || content.mood().is_none_or(|m| m == Mood::Neutral)
        });
        let gpu = renderer.upload(&model);
        Self {
            label: format!("probe/{seed}"),
            genome,
            mood: Mood::Neutral,
            model,
            gpu,
        }
    }

    /// Makes `mood`'s talking faces resident in the talking slots.
    fn talk(&mut self, renderer: &Renderer, mood: Mood) {
        let faces = wild_plus::talking_faces(&self.genome, VERSION, mood, TEXTURE_PX)
            .unwrap_or_else(|e| panic!("talking faces of {}: {e}", self.label));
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
        self.render_pose(renderer, &self.pose(), view)
    }

    fn render_pose(
        &self,
        renderer: &Renderer,
        pose: &Pose,
        view: (&str, f64, f64),
    ) -> avatar_3d_wgpu::Image {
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
                    pose,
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

/// A reaction's strip times: a quarter, a half and all of the way to the
/// peak, then a quarter, a half and three quarters of the way on to the
/// end.
fn strip_times(peak: f64, end: f64) -> Vec<f64> {
    vec![
        0.25 * peak,
        0.5 * peak,
        peak,
        peak + 0.25 * (end - peak),
        peak + 0.5 * (end - peak),
        peak + 0.75 * (end - peak),
    ]
}

/// One strip: its name, view, actor and frame times.
type StripRow<'a> = (String, (&'static str, f64, f64), Actor<'a>, Vec<f64>);

/// One creature's motion strips, as Wild's are drawn; see the module
/// documentation. Reactions and loops are posed with the idle layer off;
/// the settles, whose idle fades out, and talking with it on. A loop's
/// frames are a sixth of its period apart once it has faded in; the
/// settles start at 0.5 s over the working loop; talking speaks
/// [`STRIP_LEVELS`].
fn strips(renderer: &Renderer, creature: &mut Creature) -> (Sheet, String) {
    creature.talk(renderer, Mood::Neutral);
    let model = &creature.model;
    let still = || Actor::new(model, Mood::Neutral).without_idle();
    let mut rows: Vec<StripRow> = Vec::new();
    for r in REACTIONS {
        let clip = model.motion.reaction(r);
        let mut actor = still();
        actor.play(0.0, r);
        let times = strip_times(clip.peak.expect("a peak"), clip.duration);
        rows.push((r.name().into(), SOLO, actor, times));
    }
    for r in [REACTIONS[0], REACTIONS[2]] {
        let clip = model.motion.reaction(r);
        let mut actor = still();
        actor.play(0.0, r);
        let times = strip_times(clip.peak.expect("a peak"), clip.duration);
        rows.push((r.name().into(), SIDE, actor, times));
    }
    for l in STATUS_LOOPS {
        let period = model.motion.status_loop(l).duration;
        let mut actor = still();
        actor.set_loop(0.0, Some(l));
        let times = (0..6)
            .map(|k| LOOP_BLEND + period * f64::from(k) / 6.0)
            .collect();
        rows.push((format!("loop.{}", l.name()), SOLO, actor, times));
    }
    for rest in [Rest::Awake, Rest::Asleep] {
        let mut actor = Actor::new(model, Mood::Neutral);
        actor.set_loop(0.0, Some(STATUS_LOOPS[0]));
        actor.settle(0.5, rest);
        let times = vec![0.25, 0.75, 1.25, 1.75, 2.5, 4.0];
        rows.push((format!("settle.{}", rest.name()), SOLO, actor, times));
    }
    let mut talking = Actor::new(model, Mood::Neutral);
    for (i, level) in STRIP_LEVELS.iter().enumerate() {
        talking.speak(0.1 * (i + 1) as f64, *level);
    }
    talking.speak(0.1 * (STRIP_LEVELS.len() + 1) as f64, 0.0);
    let times = vec![0.3, 0.55, 0.8, 1.05, 1.3, 2.4];
    rows.push(("talking".into(), SOLO, talking, times));

    let mut sheet = Sheet::grid(6, rows.len() as u32, SMALL, SMALL);
    let mut tsv = String::from("cell\tcreature\tstrip\tview\ttime\tface\tblink\tspeech\n");
    for (row, (name, view, actor, times)) in rows.iter().enumerate() {
        for (column, &t) in times.iter().enumerate() {
            let pose = actor.evaluate(t);
            let image = creature.render_pose(renderer, &pose, *view);
            let (x, y) = Sheet::cell_origin(column as u32, row as u32, SMALL, SMALL);
            sheet.blit(&image, x, y);
            let cell = row * 6 + column;
            sheet.label(&format!("{cell:02}"), i64::from(x) + 2, i64::from(y) + 2, 2);
            tsv.push_str(&format!(
                "{cell:02}\t{}\t{name}\t{}\t{t:.3}\t{}\t{:.2}\t{:.2}\n",
                creature.label,
                view.0,
                mood_name(pose.face),
                pose.blink,
                pose.speech
            ));
        }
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
    if wanted("wild-plus-strips") {
        let mut seeds = STRIP_SEEDS.to_vec();
        seeds.push(first_probe(|l| !l.stalk_eyes().is_empty()));
        for seed in seeds {
            let mut creature = Creature::moving(&renderer, seed);
            let name = format!("wild-plus-strips-probe-{seed}");
            out.push((name, strips(&renderer, &mut creature)));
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
