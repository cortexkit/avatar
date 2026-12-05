//! The stage's memory and frame numbers, measured through [`Stage`] on this
//! machine's GPU.
//!
//! The plaza: genomes 0 to 32 of seed 503 in genome order, in a 1600 × 1000
//! px frame at scale 1, neutral, each playing a reaction every 4 s out of
//! step with the others: the workload avatar-3d-wgpu's `review_sheets`
//! example measures with `--numbers`, drawn here through the stage. Frames
//! are drawn 1/30 s of stage time apart, as fast as the GPU allows, and
//! each reaction is sent with [`Stage::play`] on the frame it is due. The
//! measured run starts once all 33 robots are ready (and so laid out),
//! with [`Stage::reset_memory_peaks`]; it lasts 10 s, then 10 s follow
//! with no command at all.
//!
//! The mixed plaza: the mixed cast of 42 of all four types the stage draws,
//! 11 Wild++ creatures, 11 Pixel critters, 10 Wild creatures and 10 small
//! robots, as the stage's four-type plaza test casts them (see
//! `shared/cast.rs`), in the same frame and run the same way, after the
//! robots-only plaza.
//!
//! From [`Stage::memory_report`] it prints for each plaza, at the run's
//! peak and at rest: layer storage on the GPU (array textures with every
//! mip level, counted from allocation until freed, so a creature's old and
//! new layers both count while they are packed anew), the resident layers
//! alone, and the texture pixels held on the CPU (by creatures, by the
//! stage, and in finished builds not taken yet). A plaza passes when the
//! peak layer storage is under 40 MB and the CPU bytes at rest under 5 MB.
//! The frame targets, the mesh buffers and the whole plaza are reported
//! against the 150 MB budget, with no gate.
//!
//! For each plaza it also prints the frames' CPU and read-back times, the
//! GPU time of each frame's scene pass from timestamp queries, or that the
//! device has none, and the render thread's own CPU time over the measured
//! run, per frame and per creature; that time includes encoding the draw
//! call of every part of every creature. The mixed plaza's CPU per creature
//! is printed beside the robots-only plaza's, measured at the same size
//! with the same reactions, and is held to at most 1.5 times it. The
//! example exits with status 1 unless both plazas pass their memory gates
//! and the mixed plaza holds that ratio.
//!
//! The stage: the stated robot (seed 501, genome 14) alone in a 288 px
//! square frame, its memory; and its draw, GPU and read-back times at 288
//! and 576 points square at scale 2, as a desktop host reads frames back.
//! Then the same for one creature of each other type alone: a Wild creature
//! (probe genome 0 at version 3), a Wild++ creature and a Pixel critter
//! (probe genomes [`STATED_WILD_PLUS`] and [`STATED_PIXEL_CRITTER`] at
//! version 1).
//!
//! Run with `cargo run --release -p cortexkit-avatar-3d-stage --example
//! numbers`. MB are 10^6 bytes; times are medians and 99th percentiles by
//! nearest rank over the last frames.

use std::process::ExitCode;
use std::time::Instant;

use avatar_3d::motion::REACTIONS;
use avatar_3d_stage::{
    Alpha, Background, CreatureSpec, Event, FrameStats, Gauge, MemoryReport, Series, Stage,
    StageError, StageOptions, StageView, WgpuRenderer,
};
use avatar_small_robots::GENOME_LEN;
use avatar_svg::wild::probe_genome;

/// The mixed cast of all four creature types.
#[path = "shared/cast.rs"]
mod cast;

/// CPU time in seconds: the whole process's and the calling thread's.
#[path = "shared/cpu_time.rs"]
mod cpu_time;

/// The plaza's seed and its robots: genomes 0 to 32.
const PLAZA_SEED: u64 = 503;
const PLAZA_ROBOTS: u64 = 33;
/// The plaza's frame.
const PLAZA_SIZE: (u32, u32) = (1600, 1000);
/// The stated robot, shown alone on the stage: a seed and a genome index.
const STATED: (u64, u64) = (501, 14);
/// The Wild creature shown alone on the stage: a probe genome's seed.
const STATED_WILD: u64 = 0;
/// The Wild++ creature and the Pixel critter shown alone on the stage, each
/// at version 1: probe genomes' seeds, the creatures the `films` example
/// films reacting. Each gestures with a side limb or an arm on the side
/// facing the camera, the first hand its type's priority picks.
const STATED_WILD_PLUS: u64 = 0;
const STATED_PIXEL_CRITTER: u64 = 1;
/// Stage time between frames.
const STEP: f64 = 1.0 / 30.0;
/// The measured run, and the rest after it, in seconds of stage time.
const RUN: f64 = 10.0;
const REST: f64 = 10.0;
/// The gates: peak layer storage, and CPU texture pixels at rest.
const LAYERS_LIMIT: u64 = 40_000_000;
const CPU_REST_LIMIT: u64 = 5_000_000;
/// The whole plaza's budget, reported against.
const PLAZA_BUDGET: u64 = 150_000_000;
/// The most the mixed plaza's render-thread CPU per creature may be, as a
/// multiple of the robots-only plaza's.
const MIXED_LIMIT: f64 = 1.5;

/// Genome `index` of the sheet drawn with `seed`, as the review sheets
/// derive their robots': the BLAKE3 extendable output of the text `avatar
/// random_sheet genome`, keyed by the seed and the index as little-endian
/// u64 values followed by 16 zero bytes.
fn genome(seed: u64, index: u64) -> Vec<u8> {
    let mut key = [0_u8; 32];
    key[..8].copy_from_slice(&seed.to_le_bytes());
    key[8..16].copy_from_slice(&index.to_le_bytes());
    let mut hasher = blake3::Hasher::new_keyed(&key);
    hasher.update(b"avatar random_sheet genome");
    let mut genome = vec![0_u8; GENOME_LEN];
    hasher.finalize_xof().fill(&mut genome);
    genome
}

fn mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

fn ms(series: &Series) -> String {
    match series.times {
        Some(t) => format!(
            "p50 {:.2} ms, p99 {:.2} ms ({} frames)",
            1e3 * t.p50,
            1e3 * t.p99,
            series.count
        ),
        None => "no samples".to_owned(),
    }
}

/// A stage reading frames back over a transparent background in straight
/// alpha, as a desktop host takes them, building on worker threads.
fn stage(width: u32, height: u32, scale: f64) -> Result<Stage<WgpuRenderer>, StageError> {
    let renderer = WgpuRenderer::offscreen(Background::Transparent, Alpha::Straight)?;
    Stage::new(renderer, width, height, scale, StageOptions::default())
}

/// Renders frames [`STEP`] apart from `*t` until every key of `keys` has
/// been reported ready.
fn until_ready(stage: &Stage<WgpuRenderer>, keys: &[String], t: &mut f64) {
    let mut waiting: Vec<&str> = keys.iter().map(String::as_str).collect();
    let started = Instant::now();
    while !waiting.is_empty() {
        *t += STEP;
        stage.render_to_image(*t).expect("the frame draws");
        for event in stage.events() {
            if let Event::Ready { key, .. } = event {
                waiting.retain(|k| *k != key);
            }
        }
        assert!(
            started.elapsed().as_secs() < 300,
            "{waiting:?} not ready after five minutes"
        );
    }
}

fn gauge_line(name: &str, peak: &Gauge, rest: &Gauge) {
    println!(
        "  {name:<34} peak {:>9}   at rest {:>9}",
        mb(peak.peak),
        mb(rest.current)
    );
}

/// A plaza to measure.
struct Cast {
    /// What its report is headed with.
    name: &'static str,
    /// What its report's first line says of it.
    about: String,
    /// Its rows, in cast order.
    specs: Vec<CreatureSpec>,
}

/// The robots-only plaza: genomes 0 to 32 of seed 503, keyed `robot-0` to
/// `robot-32`.
fn robots_plaza() -> Cast {
    Cast {
        name: "plaza",
        about: format!("genomes 0 to {} of seed {PLAZA_SEED}", PLAZA_ROBOTS - 1),
        specs: (0..PLAZA_ROBOTS)
            .map(|i| CreatureSpec::small_robot(format!("robot-{i}"), genome(PLAZA_SEED, i)))
            .collect(),
    }
}

/// The mixed plaza: the mixed cast of 42.
fn mixed_plaza() -> Cast {
    Cast {
        name: "mixed plaza",
        about: cast::ABOUT.to_owned(),
        specs: cast::mixed_cast(),
    }
}

/// What a measured plaza gives beside its report.
struct Measured {
    /// Whether its gates pass.
    passed: bool,
    /// The render thread's CPU time per creature per frame over the
    /// measured run, in seconds; `None` without a thread CPU clock.
    per_creature: Option<f64>,
}

/// The GPU times of the frames' scene passes, or why there are none.
fn gpu_times(stats: &FrameStats) -> String {
    if stats.gpu_timestamps {
        ms(&stats.gpu)
    } else {
        "unavailable: the device has no timestamp queries".to_owned()
    }
}

/// Measures and prints a plaza of `cast`.
fn plaza(cast: &Cast) -> Result<Measured, StageError> {
    let (width, height) = PLAZA_SIZE;
    let stage = stage(width, height, 1.0)?;
    let keys: Vec<String> = cast.specs.iter().map(|s| s.key.clone()).collect();
    stage.set_creatures(&cast.specs);
    let mut t = 0.0;
    eprintln!("numbers: building the {}", cast.name);
    until_ready(&stage, &keys, &mut t);

    eprintln!("numbers: the {}'s measured run", cast.name);
    stage.reset_memory_peaks();
    let start = t;
    // The render thread's CPU in its render calls, and the frames drawn.
    let mut thread_cpu = Some(0.0);
    let mut frames = 0_u32;
    let process_start = cpu_time::process();
    // Creature i plays at 0.5 + 0.12 i + 4 k seconds into the run, the k-th
    // reaction after its own place in the list.
    let mut next: Vec<u32> = vec![0; keys.len()];
    while t - start < RUN {
        t += STEP;
        for (i, key) in keys.iter().enumerate() {
            let due = 0.5 + 0.12 * i as f64 + 4.0 * f64::from(next[i]);
            if t - start >= due {
                let k = next[i] as usize;
                stage.play(key, REACTIONS[(i + k) % REACTIONS.len()]);
                next[i] += 1;
            }
        }
        let before = cpu_time::thread();
        stage.render_to_image(t).expect("the frame draws");
        let call = before.zip(cpu_time::thread()).map(|(a, b)| b - a);
        thread_cpu = thread_cpu.zip(call).map(|(sum, c)| sum + c);
        frames += 1;
    }
    let process_cpu = process_start.zip(cpu_time::process()).map(|(a, b)| b - a);
    let run = stage.memory_report();
    let stats = stage.frame_stats();

    eprintln!("numbers: at rest");
    while t - start < RUN + REST {
        t += STEP;
        stage.render_to_image(t).expect("the frame draws");
    }
    let rest = stage.memory_report();

    println!();
    println!(
        "[{}] {}, {width} x {height} px at scale 1; neutral, a reaction every 4 s each, out of step; {RUN} s measured, then {REST} s at rest",
        cast.name, cast.about
    );
    println!(
        "  frames: draw {}; read-back {}",
        ms(&stats.cpu),
        ms(&stats.readback)
    );
    println!("  frames: GPU, scene pass {}", gpu_times(&stats));
    let creatures = cast.specs.len();
    let per_frame = thread_cpu.map(|cpu| cpu / f64::from(frames.max(1)));
    let per_creature = per_frame.map(|cpu| cpu / creatures.max(1) as f64);
    match per_frame.zip(per_creature) {
        Some((frame, creature)) => println!(
            "  render thread CPU: {:.2} ms per frame, {:.2} us per creature per frame ({frames} frames, {creatures} creatures)",
            1e3 * frame,
            1e6 * creature
        ),
        None => println!("  render thread CPU: no clock"),
    }
    match process_cpu {
        Some(cpu) => println!(
            "  process CPU, all threads: {:.2} ms per frame ({frames} frames)",
            1e3 * cpu / f64::from(frames.max(1))
        ),
        None => println!("  process CPU: no clock"),
    }
    print_memory(&run, &rest);
    let plaza_peak = run.layers.peak + run.targets.peak + run.meshes.peak;
    println!(
        "  {:<34} peak {:>9}   at rest {:>9}   (sum of the peaks; budget {})",
        "whole plaza on the GPU",
        mb(plaza_peak),
        mb(rest.gpu_total()),
        mb(PLAZA_BUDGET)
    );

    let layers_pass = run.layers.peak < LAYERS_LIMIT;
    let cpu_pass = rest.cpu_pixels.current < CPU_REST_LIMIT;
    println!(
        "  gate: peak layer storage {} < {}: {}",
        mb(run.layers.peak),
        mb(LAYERS_LIMIT),
        if layers_pass { "pass" } else { "FAIL" }
    );
    println!(
        "  gate: CPU texture pixels at rest {} < {}: {}",
        mb(rest.cpu_pixels.current),
        mb(CPU_REST_LIMIT),
        if cpu_pass { "pass" } else { "FAIL" }
    );
    Ok(Measured {
        passed: layers_pass && cpu_pass,
        per_creature,
    })
}

/// Prints the mixed plaza's render-thread CPU per creature beside the
/// robots-only plaza's; whether it is at most [`MIXED_LIMIT`] times it.
fn compare(robots: &Measured, mixed: &Measured) -> bool {
    println!();
    match robots.per_creature.zip(mixed.per_creature) {
        Some((robots, mixed)) => {
            let ratio = mixed / robots;
            let held = ratio <= MIXED_LIMIT;
            println!(
                "[mixed against plaza] render thread CPU per creature per frame: mixed {:.2} us, robots only {:.2} us: {ratio:.2} times the robots-only plaza's",
                1e6 * mixed,
                1e6 * robots,
            );
            println!(
                "  gate: mixed plaza's CPU per creature {ratio:.2} <= {MIXED_LIMIT} times the robots-only plaza's: {}",
                if held { "pass" } else { "FAIL" }
            );
            held
        }
        None => {
            println!("[mixed against plaza] no thread CPU clock, so the ratio is not measured");
            false
        }
    }
}

fn print_memory(run: &MemoryReport, rest: &MemoryReport) {
    gauge_line("layer storage (textures)", &run.layers, &rest.layers);
    gauge_line(
        "  resident layers alone",
        &run.resident_layers,
        &rest.resident_layers,
    );
    gauge_line("frame and read-back targets", &run.targets, &rest.targets);
    gauge_line("mesh buffers", &run.meshes, &rest.meshes);
    gauge_line("CPU texture pixels", &run.cpu_pixels, &rest.cpu_pixels);
    gauge_line(
        "  held by creatures",
        &run.cpu_robot_pixels,
        &rest.cpu_robot_pixels,
    );
    gauge_line(
        "  held by the stage",
        &run.cpu_stage_pixels,
        &rest.cpu_stage_pixels,
    );
    gauge_line(
        "  in builds not taken yet",
        &run.cpu_worker_pixels,
        &rest.cpu_worker_pixels,
    );
}

/// The creature of `spec` alone in a `points` square frame at `scale`,
/// after `seconds` of frames: its memory and frame statistics.
fn staged(
    spec: &CreatureSpec,
    points: u32,
    scale: f64,
    seconds: f64,
) -> Result<Stage<WgpuRenderer>, StageError> {
    let px = (f64::from(points) * scale).round() as u32;
    let stage = stage(px, px, scale)?;
    stage.set_creatures(std::slice::from_ref(spec));
    stage.set_view(StageView::Stage {
        key: spec.key.clone(),
    });
    let mut t = 0.0;
    until_ready(&stage, std::slice::from_ref(&spec.key), &mut t);
    let end = t + seconds;
    while t < end {
        t += STEP;
        stage.render_to_image(t).expect("the frame draws");
    }
    Ok(stage)
}

/// Measures and prints the creature of `spec` alone on the stage, under
/// the report's `heading`.
fn single(heading: &str, spec: &CreatureSpec) -> Result<(), StageError> {
    eprintln!("numbers: {heading}");
    let alone = staged(spec, 288, 1.0, 5.0)?;
    let memory = alone.memory_report();
    println!();
    println!("{heading}, 288 px square at scale 1");
    print_memory(&memory, &memory);
    println!(
        "  {:<34} {:>9}   (budget 50.0 MB for a drawable up to 1000 px)",
        "whole stage on the GPU",
        mb(memory.gpu_total())
    );
    for points in [288, 576] {
        let stage = staged(spec, points, 2.0, 5.0)?;
        let stats = stage.frame_stats();
        println!(
            "  {points} points at scale 2: draw {}; GPU, scene pass {}; read-back {}",
            ms(&stats.cpu),
            gpu_times(&stats),
            ms(&stats.readback)
        );
    }
    Ok(())
}

/// Measures and prints both plazas and one creature of each type alone;
/// whether every plaza's gates pass.
fn measure() -> Result<bool, StageError> {
    let robots = plaza(&robots_plaza())?;
    let mixed = plaza(&mixed_plaza())?;
    let held = compare(&robots, &mixed);
    let robot = CreatureSpec::small_robot("stated", genome(STATED.0, STATED.1));
    single(
        &format!("[stage] seed {} genome {} alone", STATED.0, STATED.1),
        &robot,
    )?;
    let wild = CreatureSpec::wild(
        "stated-wild",
        probe_genome(STATED_WILD).to_vec(),
        cast::WILD_VERSION,
    );
    single(
        &format!(
            "[wild stage] Wild probe genome {STATED_WILD} (creature.wild {}) alone",
            cast::WILD_VERSION
        ),
        &wild,
    )?;
    let wild_plus = CreatureSpec::wild_plus(
        "stated-wild-plus",
        probe_genome(STATED_WILD_PLUS).to_vec(),
        1,
    );
    single(
        &format!(
            "[wild-plus stage] Wild++ probe genome {STATED_WILD_PLUS} (creature.wild-plus 1) alone"
        ),
        &wild_plus,
    )?;
    let critter = CreatureSpec::pixel_critter(
        "stated-pixel-critter",
        probe_genome(STATED_PIXEL_CRITTER).to_vec(),
        1,
    );
    single(
        &format!(
            "[pixel-critters stage] Pixel critters probe genome {STATED_PIXEL_CRITTER} (creature.pixel-critters 1) alone"
        ),
        &critter,
    )?;
    Ok(robots.passed && mixed.passed && held)
}

/// What `--help` prints. This example takes no other arguments.
const USAGE: &str = "\
usage: numbers [-h | --help]

Measures the 3D stage's memory and frame times through Stage on this machine's
GPU: the robots' plaza and the mixed plaza of all four types, each for 10 s
and then 10 s at rest, then one creature of each type shown alone. It exits 1
unless both plazas stay under their memory limits and the mixed plaza's render
thread CPU per creature is at most 1.5 times the robots' plaza's. It takes no
options; -h or --help prints this help and exits.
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
        eprint!("numbers: unknown argument {arg:?}\n\n{USAGE}");
        return ExitCode::from(2);
    }
    let adapter = match WgpuRenderer::offscreen(Background::Transparent, Alpha::Straight) {
        Ok(renderer) => renderer.adapter().clone(),
        Err(e) => {
            eprintln!("numbers: {e}");
            return ExitCode::from(2);
        }
    };
    println!(
        "numbers: {} on {:?}; MB are 10^6 bytes",
        adapter.name, adapter.backend
    );
    let passed = match measure() {
        Ok(passed) => passed,
        Err(e) => {
            eprintln!("numbers: {e}");
            return ExitCode::from(2);
        }
    };
    if passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
