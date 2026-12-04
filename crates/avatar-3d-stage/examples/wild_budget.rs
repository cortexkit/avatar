//! The budgets one Wild creature is held to, measured on this machine: how
//! long the stage's own build of it takes, and how many triangles it has.
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d-stage --example wild_budget
//! ```
//!
//! The creatures are the Wild corpus genomes, those `vectors/wild/corpus.tsv`
//! names on rows at versions 1 to 3, each once, and probe genomes 0 to 63,
//! all drawn at version 3. Each is listed alone on a stage of its own, which
//! draws on the GPU-free fake renderer, builds inline and shows it alone.
//! The one build the stage asks for goes to a builder that calls
//! [`CreatureBuilder::build`] [`RUNS`] times over with the stage's request
//! and times each call. A call is the whole build, cold: the genome to its
//! model, the textures of its first mood at the edge the stage asks for
//! (its first edge, [`FIRST_EDGE`]), and its reach box and stage camera
//! worked out ahead, each call from the genome again. A creature's time is
//! the median of its calls.
//!
//! It prints each creature's time, its triangles at rest over every part,
//! and the bytes of the textures that build drew, then the median and the
//! largest time over all of them and the most triangles. It passes when the
//! median is at most 25 ms, the largest at most 100 ms and no creature has
//! more than 12,000 triangles, and exits with status 1 otherwise. Build it
//! with `--release`; times are wall-clock milliseconds.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use avatar_3d::model::Model;
use avatar_3d_stage::fake::FakeRenderer;
use avatar_3d_stage::{
    BuildMode, BuildRequest, Builder, CreatureBuilder, CreatureSpec, Event, Stage, StageOptions,
    StageView, Target, FIRST_EDGE,
};
use avatar_svg::wild::{probe_genome, GENOME_LEN};

/// Timed calls per creature.
const RUNS: usize = 5;
/// How many probe genomes, from seed 0, are measured beside the corpus.
const PROBES: u64 = 64;
/// The Wild version every creature is drawn at.
const VERSION: u32 = 3;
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
    /// The median of its timed calls, in seconds.
    time: f64,
    /// Triangles at rest over every part.
    triangles: usize,
    /// Bytes of the textures the build drew.
    drawn_bytes: usize,
}

/// The stage's builder, each build called [`RUNS`] times over and timed.
#[derive(Default)]
struct Timed {
    records: Mutex<Vec<Record>>,
}

impl Builder for Timed {
    fn build(&self, request: &BuildRequest<'_>) -> Model {
        let mut times = Vec::with_capacity(RUNS);
        let mut model = None;
        for _ in 0..RUNS {
            let start = Instant::now();
            let built = CreatureBuilder.build(request);
            times.push(start.elapsed().as_secs_f64());
            // The previous call's model is dropped here, after that call
            // was timed.
            model = Some(built);
        }
        let model = model.expect("at least one call");
        times.sort_by(f64::total_cmp);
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
                time: times[RUNS / 2],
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
        if version > VERSION || out.iter().any(|(seen, _)| seen == id) {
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

/// Shows the creature of `genome` alone on a stage of its own and returns
/// its build's record.
fn measure(label: &str, genome: Vec<u8>) -> Result<Record, String> {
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
    stage.set_view(StageView::Stage {
        key: label.to_owned(),
    });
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

/// Measures and prints every creature; whether the budgets hold.
fn run() -> Result<bool, String> {
    let creatures: Vec<(String, Vec<u8>)> = corpus()?
        .into_iter()
        .chain((0..PROBES).map(|s| (format!("probe/{s}"), probe_genome(s).to_vec())))
        .collect();
    let mut measured = Vec::new();
    for (label, genome) in creatures {
        let record = measure(&label, genome)?;
        println!(
            "{label}\t{:.2} ms\t{} triangles\t{} texture bytes drawn at {} px",
            1e3 * record.time,
            record.triangles,
            record.drawn_bytes,
            record.texture_px
        );
        measured.push((label, record));
    }
    let mut times: Vec<f64> = measured.iter().map(|(_, r)| r.time).collect();
    times.sort_by(f64::total_cmp);
    let median = times[times.len() / 2];
    let (slowest, slowest_record) = measured
        .iter()
        .max_by(|a, b| a.1.time.total_cmp(&b.1.time))
        .ok_or("no creatures")?;
    let (largest, largest_record) = measured
        .iter()
        .max_by_key(|(_, r)| r.triangles)
        .ok_or("no creatures")?;
    let edges: Vec<u32> = measured.iter().map(|(_, r)| r.texture_px).collect();
    let pass = |ok: bool| if ok { "pass" } else { "FAIL" };
    let median_pass = median <= MEDIAN_LIMIT;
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
        "  build time median {:.2} ms <= {:.0} ms: {}",
        1e3 * median,
        1e3 * MEDIAN_LIMIT,
        pass(median_pass)
    );
    println!(
        "  build time largest {:.2} ms ({slowest}) <= {:.0} ms: {}",
        1e3 * slowest_record.time,
        1e3 * LARGEST_LIMIT,
        pass(largest_pass)
    );
    println!(
        "  triangles most {} ({largest}) <= {TRIANGLE_LIMIT}: {}",
        largest_record.triangles,
        pass(triangles_pass)
    );
    Ok(median_pass && largest_pass && triangles_pass)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("wild_budget: {e}");
            ExitCode::from(2)
        }
    }
}
