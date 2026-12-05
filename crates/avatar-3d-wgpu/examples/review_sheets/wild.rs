//! The review sheets of the 3D Wild creatures, drawn with `--wild DIR`.
//!
//! Each sheet is a PNG with a TSV of the same name listing every cell's
//! creature, mood, view, talking opening and blink. Creatures are the Wild
//! corpus genomes (`corpus/<id>`) and probe genomes (`probe/<seed>`,
//! `avatar_svg::wild::probe_genome`), all built at version 3. Every frame
//! is posed at rest with the idle layer off.
//!
//! - `wild-random-a` and `wild-random-b`: probe genomes 0 to 7 and 8 to
//!   15, one row each, at the solo view, the side and the back;
//! - `wild-dark`: the six corpus creatures with the darkest bodies, as
//!   above;
//! - `wild-moods`: corpus creature [`MOODS_CREATURE`] in the seven moods;
//! - `wild-faces-<creature>`: [`FACE_CREATURES`] in the seven moods, then
//!   neutral blinking, at [`BIG`] px;
//! - `wild-talking`: the first three probe creatures with a talking mouth,
//!   with the mouth closed, half and fully open (the 2D face layer's
//!   talking steps 2 and 3; step 1 is too small to read at stage size),
//!   at [`BIG`] px;
//! - `wild-forehead`: [`FOREHEAD_CREATURES`] from the side and the
//!   three-quarter view, at [`BIG`] px;
//! - `wild-hide`: the first two probe creatures with a hide pattern, from
//!   the front and the back;
//! - `wild-exceptions-<n>`: every creature on a Wild test's exception
//!   list ([`EXCEPTIONS`]), from the front, the three-quarter view and the
//!   side, at [`BIG`] px, six to a sheet;
//! - `wild-strips-<creature>`: [`STRIP_CREATURES`] in motion, in the
//!   neutral mood, six frames a row (see [`strips`]): each reaction, then
//!   hello and done from the side, each status loop, a settle awake and a
//!   settle asleep, and talking. These frames are posed by the actor, idle
//!   included where noted, not at rest.
//! - `wild-depth-floor`: a TSV only, no sheet: for every corpus genome and
//!   probe genomes 0 to 63, the body's front depth without a floor and
//!   with each of [`DEPTH_FLOORS`] (see `avatar_3d::wild::Shape`), to see
//!   which bodies a floor of that share of the trunk's half-width thickens.
//! - `wild-thickened-<n>`: [`THICKENED_CREATURES`] from the front, the
//!   three-quarter view and the side, at [`BIG`] px, six to a sheet.

use std::fs;
use std::path::Path;

use avatar_3d::model::{texture_slots, BuildOptions, Model, MoodSet};
use avatar_3d::motion::{Actor, Pose, Rest, LOOP_BLEND, REACTIONS, STATUS_LOOPS};
use avatar_3d::wild;
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Item, Renderer, Scene};
use avatar_small_robots::{mood_name, Mood, MOODS};
use avatar_svg::wild::{probe_genome, Generation, Layout, GENOME_LEN};

use crate::robots::BACKGROUND;
use crate::sheet::Sheet;

/// The edge of a frame on the sheets of all creatures.
const SMALL: u32 = 288;
/// The edge of a frame on the close sheets.
const BIG: u32 = 512;

/// The views: name, azimuth and elevation in degrees. The solo view is the
/// stage's own for a Wild creature alone.
const SOLO: (&str, f64, f64) = ("solo", 28.0, 12.0);
const FRONT: (&str, f64, f64) = ("front", 0.0, 4.0);
const SIDE: (&str, f64, f64) = ("side", 90.0, 8.0);
const BACK: (&str, f64, f64) = ("back", 180.0, 12.0);

/// The creature whose seven moods `wild-moods` shows.
const MOODS_CREATURE: &str = "corpus/wild-port-0005";
/// The creatures whose every face `wild-faces-*` shows.
const FACE_CREATURES: [&str; 3] = ["probe/21", "probe/62", "corpus/wild-port-0009"];

/// The creatures whose foreheads `wild-forehead` shows.
const FOREHEAD_CREATURES: [&str; 2] = ["corpus/wild-port-0022", "probe/62"];

/// Every creature on an exception list of the Wild tests in
/// `crates/avatar-3d/tests/wild`: the silhouette, face ink and body
/// smoothness lists.
const EXCEPTIONS: [&str; 23] = [
    "probe/18",
    "corpus/wild-port-0009",
    "corpus/wild-port-0002",
    "probe/31",
    "probe/32",
    "probe/55",
    "probe/59",
    "probe/62",
    "corpus/wild-port-0031",
    "corpus/wild-port-0077",
    "corpus/wild-port-0007",
    "corpus/wild-port-0869",
    "probe/1",
    "probe/4",
    "probe/5",
    "probe/21",
    "probe/25",
    "probe/26",
    "probe/27",
    "probe/28",
    "probe/30",
    "probe/42",
    "probe/52",
];

/// The creatures `wild-strips-*` shows: ears for hands, welded side arms,
/// lobe arms, and no hand at all (probe genomes 0, 1, 2 and 4).
const STRIP_CREATURES: [&str; 4] = ["probe/0", "probe/1", "probe/2", "probe/4"];

/// The creatures `wild-thickened-*` shows: probe/5, the one body whose
/// rough triangles at the shoulders the depth floor raised past the count
/// the soundness test allowed it before, the bodies the floor thickens
/// most, and those whose face it moved nearest the face test's least ink
/// share.
const THICKENED_CREATURES: [&str; 11] = [
    "probe/5",
    "probe/18",
    "corpus/wild-port-0077",
    "probe/28",
    "corpus/wild-port-0031",
    "probe/9",
    "probe/4",
    "corpus/wild-port-0009",
    "probe/45",
    "probe/47",
    "probe/50",
];

/// The front depth floors `wild-depth-floor` compares, as shares of half
/// the trunk's widest row.
const DEPTH_FLOORS: [f64; 2] = [0.30, 0.40];

/// How many probe genomes, from seed 0, `wild-depth-floor` lists beside
/// the corpus: as many as the Wild tests check.
const DEPTH_FLOOR_PROBES: u64 = 64;

/// The voice levels the talking strip speaks with, one every 0.1 s from
/// 0.1 s, then silence.
const STRIP_LEVELS: [f64; 14] = [
    0.2, 0.6, 0.9, 0.4, 0.8, 1.0, 0.3, 0.7, 0.5, 0.9, 0.6, 0.2, 0.8, 0.4,
];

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

/// One creature's motion strips; see the module documentation. Reactions
/// and loops are posed with the idle layer off; the settles, whose idle
/// fades out, and talking with it on. A loop's frames are a sixth of its
/// period apart once it has faded in; the settles start at 0.5 s over the
/// working loop; talking speaks [`STRIP_LEVELS`].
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
            let image = creature.render(renderer, &pose, *view, SMALL);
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

/// The corpus genomes of the rows at versions 1 to 3, each once, with
/// their ids, read from `vectors/wild/corpus.tsv`.
fn corpus() -> Vec<(String, Box<[u8; GENOME_LEN]>)> {
    let vectors = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors");
    let text = fs::read_to_string(vectors.join("wild/corpus.tsv")).expect("read the Wild corpus");
    let mut out: Vec<(String, Box<[u8; GENOME_LEN]>)> = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let mut columns = line.split('\t');
        let id = columns.next().expect("a corpus row starts with its id");
        let version: u32 = columns
            .nth(1)
            .and_then(|v| v.trim().parse().ok())
            .expect("a corpus row's third column is its version");
        if version > 3 || out.iter().any(|(seen, _)| seen == id) {
            continue;
        }
        let hex =
            fs::read_to_string(vectors.join(format!("wild/{id}.hex"))).expect("read a genome");
        let hex = hex.trim();
        let mut genome = Box::new([0_u8; GENOME_LEN]);
        for (i, byte) in genome.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("genome files are hex");
        }
        out.push((id.to_owned(), genome));
    }
    out
}

/// The genome a creature label names.
fn genome(label: &str, corpus: &[(String, Box<[u8; GENOME_LEN]>)]) -> Box<[u8; GENOME_LEN]> {
    if let Some(seed) = label.strip_prefix("probe/") {
        return Box::new(probe_genome(seed.parse().expect("a probe seed")));
    }
    let id = label
        .strip_prefix("corpus/")
        .expect("a corpus or probe label");
    corpus
        .iter()
        .find(|(i, _)| i == id)
        .map(|(_, g)| g.clone())
        .unwrap_or_else(|| panic!("no corpus genome {id}"))
}

/// A Wild creature built with every mood's faces and uploaded.
struct Creature {
    label: String,
    genome: Box<[u8; GENOME_LEN]>,
    model: Model,
    gpu: GpuRobot,
}

impl Creature {
    fn new(renderer: &Renderer, label: &str, corpus: &[(String, Box<[u8; GENOME_LEN]>)]) -> Self {
        let genome = genome(label, corpus);
        let options = BuildOptions::default().with_moods(MoodSet::ALL);
        let model = wild::build_with(&genome, Generation::V3, options)
            .unwrap_or_else(|e| panic!("build {label}: {e}"));
        let gpu = renderer.upload(&model);
        Self {
            label: label.to_owned(),
            genome,
            model,
            gpu,
        }
    }

    /// The pose at rest in `mood`, eyes open or shut, mouth at `speech`.
    fn pose(&self, mood: Mood, blink: bool, speech: f64) -> Pose {
        let mut pose = Actor::new(&self.model, mood).without_idle().evaluate(0.0);
        pose.face = mood;
        pose.blink = if blink { 1.0 } else { 0.0 };
        pose.speech = speech;
        pose
    }

    /// Makes `mood`'s talking faces resident in the talking slots.
    fn talk(&mut self, renderer: &Renderer, mood: Mood) {
        let px = avatar_3d::model::TEXTURE_PX;
        let faces = wild::talking_faces(&self.genome, Generation::V3, mood, px).expect("v3");
        let base = self.model.textures.len();
        let keep: Vec<usize> = (0..base)
            .filter(|i| self.model.textures[*i].pixels.is_some())
            .collect();
        let fresh: Vec<(usize, Vec<u8>)> = faces.into_iter().map(|(i, p)| (base + i, p)).collect();
        assert!(fresh
            .iter()
            .all(|(slot, _)| *slot < texture_slots(&self.model)));
        renderer.restock(&mut self.gpu, px, &keep, fresh);
    }

    fn render(
        &self,
        renderer: &Renderer,
        pose: &Pose,
        view: (&str, f64, f64),
        edge: u32,
    ) -> avatar_3d_wgpu::Image {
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
                    pose,
                    offset: [0.0; 3],
                    knit_detail_px: 0.0,
                }],
            })
            .unwrap_or_else(|e| panic!("render {}: {e}", self.label))
    }
}

/// One cell of a sheet.
struct Cell<'a> {
    creature: &'a Creature,
    mood: Mood,
    view: (&'static str, f64, f64),
    blink: bool,
    /// The talking opening: 0 closed, 1 half, 2 full.
    opening: usize,
}

/// Draws `cells` in rows of `columns` at `edge` px, labelled by index.
fn sheet(renderer: &Renderer, cells: &[Cell<'_>], columns: u32, edge: u32) -> (Sheet, String) {
    let rows = (cells.len() as u32).div_ceil(columns);
    let mut sheet = Sheet::grid(columns, rows, edge, edge);
    let mut tsv = String::from("cell\tcreature\tmood\tview\topening\tblink\n");
    for (i, c) in cells.iter().enumerate() {
        let speech = avatar_3d::model::TALK_OPENINGS[c.opening];
        let image = c.creature.render(
            renderer,
            &c.creature.pose(c.mood, c.blink, speech),
            c.view,
            edge,
        );
        let (column, row) = (i as u32 % columns, i as u32 / columns);
        let (x, y) = Sheet::cell_origin(column, row, edge, edge);
        sheet.blit(&image, x, y);
        sheet.label(&format!("{i:02}"), i64::from(x) + 2, i64::from(y) + 2, 2);
        tsv.push_str(&format!(
            "{i:02}\t{}\t{}\t{}\t{}\t{}\n",
            c.creature.label,
            mood_name(c.mood),
            c.view.0,
            ["closed", "half", "full"][c.opening],
            c.blink
        ));
    }
    (sheet, tsv)
}

fn at_rest<'a>(creature: &'a Creature, view: (&'static str, f64, f64)) -> Cell<'a> {
    Cell {
        creature,
        mood: Mood::Neutral,
        view,
        blink: false,
        opening: 0,
    }
}

/// How light a creature's body colour is: its sRGB channels weighted by
/// the luminance weights, which ranks colours closely enough to pick the
/// darkest.
fn lightness(model: &Model) -> f64 {
    let base = model.materials[model.parts[0].material].base;
    0.2126 * f64::from(base.r) + 0.7152 * f64::from(base.g) + 0.0722 * f64::from(base.b)
}

/// The first `n` probe genomes from seed 0 whose version 3 layout `keep`
/// accepts, as labels.
fn first_probes(n: usize, keep: impl Fn(&Layout) -> bool) -> Vec<String> {
    (0..)
        .filter(|s| keep(&Layout::from_genome(&probe_genome(*s), Generation::V3).expect("v3")))
        .take(n)
        .map(|s| format!("probe/{s}"))
        .collect()
}

/// The `wild-depth-floor` table: one row per corpus genome and probe
/// genome, with the front depth the depth byte and the trunk's largest disc
/// give, and the front depth and its growth under each of
/// [`DEPTH_FLOORS`]; comment lines first count the bodies each floor
/// thickens. `built_front` is the front depth the body was built with,
/// under the floor compiled into `avatar-3d`.
fn depth_floor(corpus: &[(String, Box<[u8; GENOME_LEN]>)]) -> String {
    let labels: Vec<String> = corpus
        .iter()
        .map(|(id, _)| format!("corpus/{id}"))
        .chain((0..DEPTH_FLOOR_PROBES).map(|s| format!("probe/{s}")))
        .collect();
    let mut rows = String::new();
    let mut thickened = [0_usize; DEPTH_FLOORS.len()];
    for label in &labels {
        let genome = genome(label, corpus);
        let layout = Layout::from_genome(&genome, Generation::V3).expect("v3");
        let depth = wild::Depth::new(&genome);
        let shape = wild::shape(&layout, &depth).unwrap_or_else(|e| panic!("{label}: {e}"));
        let today = depth.front * shape.thickness;
        rows.push_str(&format!(
            "{label}\t{:.4}\t{:.3}\t{:.3}\t{:.3}\t{today:.3}\t{:.3}",
            depth.front,
            shape.thickness,
            shape.half_width,
            shape.half_width / shape.thickness,
            shape.spec.front
        ));
        for (k, floor) in DEPTH_FLOORS.iter().enumerate() {
            let front = today.max(floor * shape.half_width);
            if front > today {
                thickened[k] += 1;
            }
            rows.push_str(&format!("\t{front:.3}\t{:.3}", front / today));
        }
        rows.push('\n');
    }
    let mut text = String::new();
    for (k, floor) in DEPTH_FLOORS.iter().enumerate() {
        text.push_str(&format!(
            "# floor {floor:.2}: {} of {} bodies thickened\n",
            thickened[k],
            labels.len()
        ));
    }
    text.push_str(
        "creature\tdepth_front\tthickness\thalf_width\thalf_width_over_thickness\tfront\tbuilt_front",
    );
    for floor in DEPTH_FLOORS {
        text.push_str(&format!("\tfront_{floor:.2}\tgrowth_{floor:.2}"));
    }
    text.push('\n');
    text.push_str(&rows);
    text
}

/// Draws every Wild sheet into `dir`.
pub fn run(dir: &Path, wanted: &dyn Fn(&str) -> bool) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let renderer = Renderer::new().map_err(|e| e.to_string())?;
    eprintln!(
        "review_sheets: {} on {:?}",
        renderer.adapter().name,
        renderer.adapter().backend
    );
    let corpus = corpus();
    if wanted("wild-depth-floor") {
        let path = dir.join("wild-depth-floor.tsv");
        fs::write(&path, depth_floor(&corpus))
            .map_err(|e| format!("write {}: {e}", path.display()))?;
        eprintln!("review_sheets: wrote {}", path.display());
    }
    let make = |label: &str| Creature::new(&renderer, label, &corpus);
    let mut out: Vec<(String, (Sheet, String))> = Vec::new();
    let three_views = |creatures: &[Creature], edge: u32, views: &[(&'static str, f64, f64)]| {
        let cells: Vec<Cell> = creatures
            .iter()
            .flat_map(|c| views.iter().map(move |v| at_rest(c, *v)))
            .collect();
        sheet(&renderer, &cells, views.len() as u32, edge)
    };
    for (name, seeds) in [("wild-random-a", 0..8), ("wild-random-b", 8..16)] {
        if wanted(name) {
            let creatures: Vec<Creature> = seeds.map(|s| make(&format!("probe/{s}"))).collect();
            out.push((
                name.into(),
                three_views(&creatures, SMALL, &[SOLO, SIDE, BACK]),
            ));
        }
    }
    if wanted("wild-dark") {
        let mut all: Vec<Creature> = corpus
            .iter()
            .map(|(id, _)| make(&format!("corpus/{id}")))
            .collect();
        all.sort_by(|a, b| lightness(&a.model).total_cmp(&lightness(&b.model)));
        all.truncate(6);
        out.push((
            "wild-dark".into(),
            three_views(&all, SMALL, &[SOLO, SIDE, BACK]),
        ));
    }
    if wanted("wild-moods") {
        let c = make(MOODS_CREATURE);
        let cells: Vec<Cell> = MOODS
            .iter()
            .map(|m| Cell {
                mood: *m,
                ..at_rest(&c, SOLO)
            })
            .collect();
        out.push(("wild-moods".into(), sheet(&renderer, &cells, 7, SMALL)));
    }
    for label in FACE_CREATURES {
        let name = format!("wild-faces-{}", label.replace('/', "-"));
        if wanted("wild-faces") {
            let c = make(label);
            let mut cells: Vec<Cell> = MOODS
                .iter()
                .map(|m| Cell {
                    mood: *m,
                    ..at_rest(&c, SOLO)
                })
                .collect();
            cells.push(Cell {
                blink: true,
                ..at_rest(&c, SOLO)
            });
            out.push((name, sheet(&renderer, &cells, 4, BIG)));
        }
    }
    if wanted("wild-talking") {
        let labels = first_probes(3, |l| l.talking_steps() > 0);
        let mut creatures: Vec<Creature> = labels.iter().map(|l| make(l)).collect();
        for c in &mut creatures {
            c.talk(&renderer, Mood::Neutral);
        }
        let cells: Vec<Cell> = creatures
            .iter()
            .flat_map(|c| {
                (0..3).map(move |opening| Cell {
                    opening,
                    ..at_rest(c, SOLO)
                })
            })
            .collect();
        out.push(("wild-talking".into(), sheet(&renderer, &cells, 3, BIG)));
    }
    if wanted("wild-forehead") {
        let creatures: Vec<Creature> = FOREHEAD_CREATURES.iter().map(|l| make(l)).collect();
        out.push((
            "wild-forehead".into(),
            three_views(&creatures, BIG, &[SIDE, SOLO]),
        ));
    }
    if wanted("wild-hide") {
        let labels = first_probes(2, |l| !l.hide().is_empty());
        let creatures: Vec<Creature> = labels.iter().map(|l| make(l)).collect();
        out.push((
            "wild-hide".into(),
            three_views(&creatures, SMALL, &[FRONT, BACK]),
        ));
    }
    if wanted("wild-exceptions") {
        for (n, chunk) in EXCEPTIONS.chunks(6).enumerate() {
            let creatures: Vec<Creature> = chunk.iter().map(|l| make(l)).collect();
            out.push((
                format!("wild-exceptions-{}", n + 1),
                three_views(&creatures, BIG, &[FRONT, SOLO, SIDE]),
            ));
        }
    }
    if wanted("wild-thickened") {
        for (n, chunk) in THICKENED_CREATURES.chunks(6).enumerate() {
            let creatures: Vec<Creature> = chunk.iter().map(|l| make(l)).collect();
            out.push((
                format!("wild-thickened-{}", n + 1),
                three_views(&creatures, BIG, &[FRONT, SOLO, SIDE]),
            ));
        }
    }
    if wanted("wild-strips") {
        for label in STRIP_CREATURES {
            let mut c = make(label);
            let name = format!("wild-strips-{}", label.replace('/', "-"));
            out.push((name, strips(&renderer, &mut c)));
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
