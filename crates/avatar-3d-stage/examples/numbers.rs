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
//! From [`Stage::memory_report`] it prints, at the run's peak and at rest:
//! robot layer storage on the GPU (array textures with every mip level,
//! counted from allocation until freed, so a robot's old and new layers
//! both count while they are packed anew), the resident layers alone, and
//! the texture pixels held on the CPU (by robots, by the stage, and in
//! finished builds not taken yet). It passes when the peak layer storage
//! is under 40 MB and the CPU bytes at rest under 5 MB, and exits with
//! status 1 otherwise. The frame targets, the mesh buffers and the whole
//! plaza are reported against the 150 MB budget, with no gate.
//!
//! The stage: the stated robot (seed 501, genome 14) alone in a 288 px
//! square frame, its memory; and its draw and read-back times at 288 and
//! 576 points square at scale 2, as a desktop host reads frames back.
//!
//! Run with `cargo run --release -p cortexkit-avatar-3d-stage --example
//! numbers`. MB are 10^6 bytes; times are medians and 99th percentiles by
//! nearest rank over the last frames.

use std::process::ExitCode;
use std::time::Instant;

use avatar_3d::motion::REACTIONS;
use avatar_3d_stage::{
    Alpha, Background, CreatureSpec, Event, Gauge, MemoryReport, Series, Stage, StageError,
    StageOptions, StageView, WgpuRenderer,
};
use avatar_small_robots::GENOME_LEN;

/// The plaza's seed and its robots: genomes 0 to 32.
const PLAZA_SEED: u64 = 503;
const PLAZA_ROBOTS: u64 = 33;
/// The plaza's frame.
const PLAZA_SIZE: (u32, u32) = (1600, 1000);
/// The stated robot, shown alone on the stage: a seed and a genome index.
const STATED: (u64, u64) = (501, 14);
/// Stage time between frames.
const STEP: f64 = 1.0 / 30.0;
/// The measured run, and the rest after it, in seconds of stage time.
const RUN: f64 = 10.0;
const REST: f64 = 10.0;
/// The gates: peak robot layer storage, and CPU texture pixels at rest.
const LAYERS_LIMIT: u64 = 40_000_000;
const CPU_REST_LIMIT: u64 = 5_000_000;
/// The whole plaza's budget, reported against.
const PLAZA_BUDGET: u64 = 150_000_000;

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

/// Measures and prints the plaza; whether its gates pass.
fn plaza() -> Result<bool, StageError> {
    let (width, height) = PLAZA_SIZE;
    let stage = stage(width, height, 1.0)?;
    let keys: Vec<String> = (0..PLAZA_ROBOTS).map(|i| format!("robot-{i}")).collect();
    let specs: Vec<CreatureSpec> = keys
        .iter()
        .zip(0..)
        .map(|(key, i)| CreatureSpec::small_robot(key.clone(), genome(PLAZA_SEED, i)))
        .collect();
    stage.set_creatures(&specs);
    let mut t = 0.0;
    eprintln!("numbers: building the plaza");
    until_ready(&stage, &keys, &mut t);

    eprintln!("numbers: the measured run");
    stage.reset_memory_peaks();
    let start = t;
    // Robot i plays at 0.5 + 0.12 i + 4 k seconds into the run, the k-th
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
        stage.render_to_image(t).expect("the frame draws");
    }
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
        "[plaza] genomes 0 to {} of seed {PLAZA_SEED}, {width} x {height} px at scale 1; neutral, a reaction every 4 s each, out of step; {RUN} s measured, then {REST} s at rest",
        PLAZA_ROBOTS - 1
    );
    println!(
        "  frames: draw {}; read-back {}",
        ms(&stats.cpu),
        ms(&stats.readback)
    );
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
        "  gate: peak robot layer storage {} < {}: {}",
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
    Ok(layers_pass && cpu_pass)
}

fn print_memory(run: &MemoryReport, rest: &MemoryReport) {
    gauge_line("robot layer storage", &run.layers, &rest.layers);
    gauge_line(
        "  resident layers alone",
        &run.resident_layers,
        &rest.resident_layers,
    );
    gauge_line("frame and read-back targets", &run.targets, &rest.targets);
    gauge_line("mesh buffers", &run.meshes, &rest.meshes);
    gauge_line("CPU texture pixels", &run.cpu_pixels, &rest.cpu_pixels);
    gauge_line(
        "  held by robots",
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

/// The stated robot alone in a `points` square frame at `scale`, after
/// `seconds` of frames: its memory and frame statistics.
fn staged(points: u32, scale: f64, seconds: f64) -> Result<Stage<WgpuRenderer>, StageError> {
    let px = (f64::from(points) * scale).round() as u32;
    let stage = stage(px, px, scale)?;
    let key = "stated".to_owned();
    stage.set_creatures(&[CreatureSpec::small_robot(
        key.clone(),
        genome(STATED.0, STATED.1),
    )]);
    stage.set_view(StageView::Stage { key: key.clone() });
    let mut t = 0.0;
    until_ready(&stage, &[key], &mut t);
    let end = t + seconds;
    while t < end {
        t += STEP;
        stage.render_to_image(t).expect("the frame draws");
    }
    Ok(stage)
}

/// Measures and prints the stage.
fn single() -> Result<(), StageError> {
    eprintln!("numbers: the stage");
    let alone = staged(288, 1.0, 5.0)?;
    let memory = alone.memory_report();
    println!();
    println!(
        "[stage] seed {} genome {} alone, 288 px square at scale 1",
        STATED.0, STATED.1
    );
    print_memory(&memory, &memory);
    println!(
        "  {:<34} {:>9}   (budget 50.0 MB for a drawable up to 1000 px)",
        "whole stage on the GPU",
        mb(memory.gpu_total())
    );
    for points in [288, 576] {
        let stage = staged(points, 2.0, 5.0)?;
        let stats = stage.frame_stats();
        println!(
            "  {points} points at scale 2: draw {}; read-back {}",
            ms(&stats.cpu),
            ms(&stats.readback)
        );
    }
    Ok(())
}

fn main() -> ExitCode {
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
    let passed = match plaza().and_then(|passed| single().map(|()| passed)) {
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
