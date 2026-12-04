//! The budgets one Wild creature is held to, measured on this machine: how
//! long the stage's own build of it takes for the plaza, and how many
//! triangles it has; and, beside them, how long its build takes when it is
//! shown alone.
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d-stage --example wild_budget
//! ```
//!
//! The creatures are the Wild corpus genomes, those `vectors/wild/corpus.tsv`
//! names on rows at versions 1 to 3, each once, and probe genomes 0 to 63,
//! all drawn at version 3. Each is listed alone on a stage of its own, which
//! draws on the GPU-free fake renderer and builds inline, twice: once in
//! the plaza, the build every creature of a cast pays, and once shown alone
//! from the start ([`StageView::Stage`]), the build of a creature entering
//! the stage. The one build each stage asks for goes to a builder that
//! calls [`CreatureBuilder::build`] [`RUNS`] times over with the stage's
//! request and times each call. A call is the whole build, cold: the genome
//! to its model, the textures of its first mood at the edge the stage asks
//! for (its first edge, [`FIRST_EDGE`]), the box that holds its reach
//! ([`Model::bound`]), and for the creature shown alone its reach box and
//! stage camera, each call from the genome again. A creature's time is the
//! median of its calls.
//!
//! It prints each creature's plaza build time, its stage entry build time,
//! its triangles at rest over every part, and the bytes of the textures the
//! plaza build drew, then the median and the largest of each time over all
//! of them and the most triangles. It passes when the plaza build's median
//! is at most 25 ms, its largest at most 100 ms and no creature has more
//! than 12,000 triangles, and exits with status 1 otherwise; the stage
//! entry's times are reported, not held to a budget. Build it with
//! `--release`. The budgets are on wall-clock time, which other work on a
//! busy machine lengthens, so beside it it prints the CPU time the building
//! thread itself spent, the median of the same calls, which such work
//! changes less.
//!
//! It also splits each build in parts, with [`RUNS`] more calls made the
//! way [`CreatureBuilder::build`] makes its one: [`avatar_3d::wild::build_with`]
//! (the genome to its model, with the face set), then [`Model::bound`],
//! then for the creature shown alone [`Model::camera`] (the reach box and
//! stage camera), each the median of its calls, and prints the median and
//! the largest of each part over all the creatures.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use avatar_3d::model::{BuildOptions, Model, MoodSet};
use avatar_3d_stage::fake::FakeRenderer;
use avatar_3d_stage::{
    BuildMode, BuildRequest, Builder, CreatureBuilder, CreatureSpec, Event, Stage, StageOptions,
    StageView, Target, FIRST_EDGE,
};
use avatar_svg::wild::{probe_genome, Generation, GENOME_LEN};

/// CPU time in seconds: the whole process's and the calling thread's.
#[path = "shared/cpu_time.rs"]
mod cpu_time;

/// Timed calls per creature.
const RUNS: usize = 5;
/// How many probe genomes, from seed 0, are measured beside the corpus.
const PROBES: u64 = 64;
/// The Wild version every creature is drawn at, and its generation.
const VERSION: u32 = 3;
const GENERATION: Generation = Generation::V3;
/// The budgets: the median and the largest build time over the creatures,
/// in seconds, and the most triangles one creature may have.
const MEDIAN_LIMIT: f64 = 0.025;
const LARGEST_LIMIT: f64 = 0.100;
const TRIANGLE_LIMIT: usize = 12_000;
/// The edge of the square frame each creature is shown alone in, in pixels.
const FRAME_PX: u32 = 288;
/// Render calls a creature may take to be drawn.
const MAX_CALLS: u32 = 600;

/// One creature's build, as the timing builder saw it.
struct Record {
    /// The edge the stage asked for, in pixels.
    texture_px: u32,
    /// The median of its timed calls' wall-clock times, in seconds.
    time: f64,
    /// The median of the building thread's CPU time in those calls, in
    /// seconds; `None` without a thread CPU clock.
    cpu: Option<f64>,
    /// The medians, in seconds, of the split calls' parts: the genome to
    /// its model with the face set, the box that holds its reach, and for a
    /// creature shown alone its reach box and stage camera (0 otherwise).
    model: f64,
    bound: f64,
    camera: f64,
    /// Triangles at rest over every part.
    triangles: usize,
    /// Bytes of the textures the build drew.
    drawn_bytes: usize,
}

/// The median of `times`, which holds [`RUNS`] of them.
fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    times[RUNS / 2]
}

/// The stage's builder, each build called [`RUNS`] times over and timed,
/// then made [`RUNS`] times more in timed parts.
#[derive(Default)]
struct Timed {
    records: Mutex<Vec<Record>>,
}

impl Builder for Timed {
    fn build(&self, request: &BuildRequest<'_>) -> Model {
        let mut times = Vec::with_capacity(RUNS);
        let mut cpus = Vec::with_capacity(RUNS);
        let mut model = None;
        for _ in 0..RUNS {
            let cpu = cpu_time::thread();
            let start = Instant::now();
            let built = CreatureBuilder.build(request);
            times.push(start.elapsed().as_secs_f64());
            cpus.extend(cpu.zip(cpu_time::thread()).map(|(a, b)| b - a));
            // The previous call's model is dropped here, after that call
            // was timed.
            model = Some(built);
        }
        let model = model.expect("at least one call");
        // The same build in parts, as `CreatureBuilder::build` makes a Wild
        // creature: the model with the request's mood's textures at its
        // edge, the box that holds its reach, then, shown alone, its reach
        // box and stage camera.
        let mut models = Vec::with_capacity(RUNS);
        let mut bounds = Vec::with_capacity(RUNS);
        let mut cameras = Vec::with_capacity(RUNS);
        for _ in 0..RUNS {
            let options = BuildOptions::default()
                .with_texture_px(request.texture_px)
                .with_moods(MoodSet::NONE.with(request.mood));
            let start = Instant::now();
            let built = avatar_3d::wild::build_with(request.genome, GENERATION, options)
                .expect("the Wild creature builds");
            let made = start.elapsed().as_secs_f64();
            let _ = built.bound();
            let bounded = start.elapsed().as_secs_f64();
            if request.staged {
                let _ = built.camera();
            }
            cameras.push(start.elapsed().as_secs_f64() - bounded);
            bounds.push(bounded - made);
            models.push(made);
        }
        let drawn_bytes = model
            .textures
            .iter()
            .filter_map(|t| t.pixels.as_ref())
            .map(Vec::len)
            .sum();
        self.records
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Record {
                texture_px: request.texture_px,
                time: median(times),
                cpu: (cpus.len() == RUNS).then(|| median(cpus)),
                model: median(models),
                bound: median(bounds),
                camera: median(cameras),
                triangles: model.triangle_count(),
                drawn_bytes,
            });
        model
    }
}

/// The repository's `vectors/wild/` directory.
fn wild_vectors() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/wild")
}

/// The corpus genomes of the rows at versions 1 to 3, each once in
/// `corpus.tsv` order, labelled with their ids.
fn corpus() -> Result<Vec<(String, Vec<u8>)>, String> {
    let list = wild_vectors().join("corpus.tsv");
    let text = fs::read_to_string(&list).map_err(|e| format!("{}: {e}", list.display()))?;
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let mut columns = line.split('\t');
        let id = columns.next().unwrap_or_default();
        let version: u32 = columns
            .nth(1)
            .and_then(|v| v.trim().parse().ok())
            .ok_or_else(|| format!("{}: a row without a version: {line}", list.display()))?;
        if version > VERSION || out.iter().any(|(seen, _)| *seen == format!("corpus/{id}")) {
            continue;
        }
        let path = wild_vectors().join(format!("{id}.hex"));
        let hex = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let hex = hex.trim();
        let genome: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("??"), 16))
            .collect::<Result<_, _>>()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if genome.len() != GENOME_LEN {
            return Err(format!("{}: not one genome", path.display()));
        }
        out.push((format!("corpus/{id}"), genome));
    }
    Ok(out)
}

/// Lists the creature of `genome` alone on a stage of its own, in the plaza
/// or, when `staged`, shown alone from the start, and returns its build's
/// record.
fn measure(label: &str, genome: Vec<u8>, staged: bool) -> Result<Record, String> {
    let (renderer, _control) = FakeRenderer::new(Target::Image, false);
    let timed = Arc::new(Timed::default());
    let options = StageOptions {
        build: BuildMode::Inline,
        build_threads: 1,
    };
    let builder = Arc::clone(&timed) as Arc<dyn Builder>;
    let stage = Stage::with_builder(renderer, FRAME_PX, FRAME_PX, 1.0, options, builder)
        .map_err(|e| e.to_string())?;
    stage.set_creatures(&[CreatureSpec::wild(label, genome, VERSION)]);
    if staged {
        stage.set_view(StageView::Stage {
            key: label.to_owned(),
        });
    }
    let mut t = 0.0;
    let mut ready = false;
    for _ in 0..MAX_CALLS {
        t += 1.0 / 60.0;
        stage
            .render_to_image(t)
            .map_err(|e| format!("{label}: the frame: {e:?}"))?;
        for event in stage.events() {
            match event {
                Event::Ready { key, .. } if key == label => ready = true,
                Event::Skipped { key, reason, .. } => {
                    return Err(format!("{key} was skipped: {reason:?}"))
                }
                _ => {}
            }
        }
        if ready {
            break;
        }
    }
    if !ready {
        return Err(format!("{label} not drawn within {MAX_CALLS} render calls"));
    }
    let mut records = timed.records.lock().unwrap_or_else(PoisonError::into_inner);
    match (records.pop(), records.is_empty()) {
        (Some(record), true) => Ok(record),
        _ => Err(format!("{label}: not built exactly once")),
    }
}

/// Milliseconds, or `-` for no time.
fn ms(seconds: Option<f64>) -> String {
    seconds.map_or_else(|| "-".to_owned(), |s| format!("{:.2} ms", 1e3 * s))
}

/// The median and the largest of `times`, which is not empty.
fn median_and_largest(mut times: Vec<f64>) -> (f64, f64) {
    times.sort_by(f64::total_cmp);
    (times[times.len() / 2], times[times.len() - 1])
}

/// Measures and prints every creature; whether the budgets hold.
fn run() -> Result<bool, String> {
    let creatures: Vec<(String, Vec<u8>)> = corpus()?
        .into_iter()
        .chain((0..PROBES).map(|s| (format!("probe/{s}"), probe_genome(s).to_vec())))
        .collect();
    let mut measured = Vec::new();
    println!(
        "creature\tplaza wall\tthread CPU\tmodel\tbound\tstage entry wall\treach and camera\ttriangles\ttexture bytes drawn\tedge"
    );
    for (label, genome) in creatures {
        let record = measure(&label, genome.clone(), false)?;
        let staged = measure(&label, genome, true)?;
        println!(
            "{label}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{} px",
            ms(Some(record.time)),
            ms(record.cpu),
            ms(Some(record.model)),
            ms(Some(record.bound)),
            ms(Some(staged.time)),
            ms(Some(staged.camera)),
            record.triangles,
            record.drawn_bytes,
            record.texture_px
        );
        measured.push((label, record, staged));
    }
    if measured.is_empty() {
        return Err("no creatures".to_owned());
    }
    let (middle, _) = median_and_largest(measured.iter().map(|(_, r, _)| r.time).collect());
    let cpus: Option<Vec<f64>> = measured.iter().map(|(_, r, _)| r.cpu).collect();
    let cpu = cpus.map(median_and_largest);
    let models = median_and_largest(measured.iter().map(|(_, r, _)| r.model).collect());
    let bounds = median_and_largest(measured.iter().map(|(_, r, _)| r.bound).collect());
    let entries = median_and_largest(measured.iter().map(|(_, _, s)| s.time).collect());
    let cameras = median_and_largest(measured.iter().map(|(_, _, s)| s.camera).collect());
    let (slowest, slowest_record, _) = measured
        .iter()
        .max_by(|a, b| a.1.time.total_cmp(&b.1.time))
        .ok_or("no creatures")?;
    let (largest, largest_record, _) = measured
        .iter()
        .max_by_key(|(_, r, _)| r.triangles)
        .ok_or("no creatures")?;
    let edges: Vec<u32> = measured.iter().map(|(_, r, _)| r.texture_px).collect();
    let pass = |ok: bool| if ok { "pass" } else { "FAIL" };
    let median_pass = middle <= MEDIAN_LIMIT;
    let largest_pass = slowest_record.time <= LARGEST_LIMIT;
    let triangles_pass = largest_record.triangles <= TRIANGLE_LIMIT;
    println!();
    println!(
        "{} Wild creatures at version {VERSION}, each the median of {RUNS} cold builds; texture edges asked for: {}",
        measured.len(),
        if edges.iter().all(|&e| e == FIRST_EDGE) {
            format!("all {FIRST_EDGE} px, the stage's first edge")
        } else {
            format!("{edges:?}")
        }
    );
    println!(
        "  plaza build time median {} <= {:.0} ms: {}",
        ms(Some(middle)),
        1e3 * MEDIAN_LIMIT,
        pass(median_pass)
    );
    println!(
        "  plaza build time largest {} ({slowest}) <= {:.0} ms: {}",
        ms(Some(slowest_record.time)),
        1e3 * LARGEST_LIMIT,
        pass(largest_pass)
    );
    println!(
        "  building thread's CPU time: median {}, largest {}",
        ms(cpu.map(|c| c.0)),
        ms(cpu.map(|c| c.1))
    );
    println!(
        "  in parts: the model with its face set median {}, largest {}; the bound median {}, largest {}",
        ms(Some(models.0)),
        ms(Some(models.1)),
        ms(Some(bounds.0)),
        ms(Some(bounds.1))
    );
    println!(
        "  stage entry build time (not held to a budget) median {}, largest {}; of it the reach and camera median {}, largest {}",
        ms(Some(entries.0)),
        ms(Some(entries.1)),
        ms(Some(cameras.0)),
        ms(Some(cameras.1))
    );
    println!(
        "  triangles most {} ({largest}) <= {TRIANGLE_LIMIT}: {}",
        largest_record.triangles,
        pass(triangles_pass)
    );
    Ok(median_pass && largest_pass && triangles_pass)
}

/// What `--help` prints. This example takes no other arguments.
const USAGE: &str = "\
usage: wild_budget [-h | --help]

Times the stage's build of every Wild corpus genome and of probe genomes 0 to
63, in the plaza and shown alone, on the GPU-free fake renderer, and counts
their triangles. It exits 1 when the plaza build's median time is over 25 ms,
its largest over 100 ms, or a creature has more than 12,000 triangles. Build it
with --release. It takes no options; -h or --help prints this help and exits.
";

fn main() -> ExitCode {
    // Help wins wherever it appears; any other argument is refused by name,
    // since this example takes none.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if let Some(arg) = args.first() {
        eprint!("wild_budget: unknown argument {arg:?}\n\n{USAGE}");
        return ExitCode::from(2);
    }
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("wild_budget: {e}");
            ExitCode::from(2)
        }
    }
}
