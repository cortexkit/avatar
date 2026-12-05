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
//! The mixed plaza: the mixed cast of 42 of all six types the stage draws,
//! seven each of Sprouts, Knitted toys, Wild++ creatures, Pixel critters,
//! Wild creatures and small robots, as the stage's six-type plaza test
//! casts them (see `shared/cast.rs`), in the same frame and run the same
//! way, after the robots-only plaza. The knitted plaza: 42 Knitted toys of
//! probe genomes 0 to 41 at versions 1 and 2 in turn, run the same way
//! after the mixed plaza.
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
//! call of every part of every creature. It prints, by creature type, how
//! long the stage's builds took on its worker threads (wall-clock time
//! while the other builds and the render thread run, so longer than one
//! cold build on an idle thread, which the `avatar-3d` budget examples
//! measure) and the most triangles and bones a creature of the type had.
//!
//! Then the mixed and the knitted plaza are each measured against a plaza
//! of 42 robots, genomes 0 to 41 of seed 503, as many creatures as either
//! holds: the render thread's CPU per creature, and the median GPU time of
//! a frame's scene pass for the whole plaza. The GPU's clocks change with
//! its load, so a plaza measured after another may be timed at other
//! clocks; the two plazas are therefore built on two stages and drawn in
//! turn, a frame of each, for 10 s of stage time each, with the same
//! reactions as above. Each of the two is held to at most 1.5 times the
//! robots'. The example exits with status 1 unless every plaza passes its
//! memory gates and both plazas hold both ratios.
//!
//! The stage: the stated robot (seed 501, genome 14) alone in a 288 px
//! square frame, its build (with its reach box and stage camera), its
//! memory; and its draw, GPU and read-back times at 288 and 576 points
//! square at scale 2, as a desktop host reads frames back. Then the same
//! for one creature of each other type alone: a Wild creature (probe
//! genome 0 at version 3), a Wild++ creature, a Pixel critter, a Sprout and
//! a Knitted toy (probe genomes [`STATED_WILD_PLUS`],
//! [`STATED_PIXEL_CRITTER`], [`STATED_SPROUT`] and [`STATED_KNITTED_TOY`]
//! at version 1).
//!
//! Run with `cargo run --release -p cortexkit-avatar-3d-stage --example
//! numbers`. MB are 10^6 bytes; times are medians and 99th percentiles by
//! nearest rank over the last frames.

use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use avatar_3d::model::Model;
use avatar_3d::motion::REACTIONS;
use avatar_3d_stage::{
    Alpha, Background, BuildRequest, Builder, CreatureBuilder, CreatureSpec, Event, FrameStats,
    Gauge, MemoryReport, Series, Stage, StageError, StageOptions, StageView, WgpuRenderer,
};
use avatar_small_robots::GENOME_LEN;
use avatar_svg::wild::probe_genome;

/// The mixed cast of all six creature types, and the knitted cast.
#[path = "shared/cast.rs"]
mod cast;

/// CPU time in seconds: the whole process's and the calling thread's.
#[path = "shared/cpu_time.rs"]
mod cpu_time;

/// The plaza's seed and its robots: genomes 0 to 32.
const PLAZA_SEED: u64 = 503;
const PLAZA_ROBOTS: u64 = 33;
/// The robots the mixed and the knitted plaza are measured against:
/// genomes 0 to 41 of the plaza's seed, as many as either plaza holds.
const ROBOTS_42: u64 = 42;
/// The plaza's frame.
const PLAZA_SIZE: (u32, u32) = (1600, 1000);
/// The stated robot, shown alone on the stage: a seed and a genome index.
const STATED: (u64, u64) = (501, 14);
/// The Wild creature shown alone on the stage: a probe genome's seed.
const STATED_WILD: u64 = 0;
/// The Wild++ creature, the Pixel critter, the Sprout and the Knitted toy
/// shown alone on the stage, each at version 1: probe genomes' seeds, the
/// creatures the `films` example films reacting. Each gestures with a side
/// limb or an arm on the side facing the camera, the first hand its type's
/// priority picks; the Sprout and the toy are the first probe genomes whose
/// creature has an arm on each side.
const STATED_WILD_PLUS: u64 = 0;
const STATED_PIXEL_CRITTER: u64 = 1;
const STATED_SPROUT: u64 = 0;
const STATED_KNITTED_TOY: u64 = 2;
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
/// The most the mixed and the knitted plaza's render-thread CPU per
/// creature and GPU time of a frame's scene pass may be, each as a multiple
/// of the plaza of 42 robots'.
const ROBOTS_LIMIT: f64 = 1.5;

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

/// One build a stage made: the creature's type, whether it was built shown
/// alone (so its build worked out its reach box and stage camera too), the
/// wall-clock time the build took on its worker thread, and the model's
/// triangles and bones.
struct BuildTime {
    avatar_type: String,
    staged: bool,
    seconds: f64,
    triangles: usize,
    bones: usize,
}

/// The stage's own builder, recording each build's time, triangles and
/// bones.
#[derive(Default)]
struct Timed {
    builds: Mutex<Vec<BuildTime>>,
}

impl Builder for Timed {
    fn build(&self, request: &BuildRequest<'_>) -> Model {
        let start = Instant::now();
        let model = CreatureBuilder.build(request);
        let seconds = start.elapsed().as_secs_f64();
        self.builds
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(BuildTime {
                avatar_type: request.avatar_type.to_owned(),
                staged: request.staged,
                seconds,
                triangles: model.triangle_count(),
                bones: model.bones.len(),
            });
        model
    }
}

impl Timed {
    /// Prints, for each creature type built, how many builds there were,
    /// their median (by nearest rank) and largest time, and the most
    /// triangles and bones one creature of the type had; builds of a
    /// creature shown alone apart from those for the plaza.
    fn print(&self) {
        let builds = self.builds.lock().unwrap_or_else(PoisonError::into_inner);
        for staged in [false, true] {
            for (avatar_type, name) in cast::TYPES {
                let of: Vec<&BuildTime> = builds
                    .iter()
                    .filter(|b| b.avatar_type == avatar_type && b.staged == staged)
                    .collect();
                let Some(triangles) = of.iter().map(|b| b.triangles).max() else {
                    continue;
                };
                let bones = of.iter().map(|b| b.bones).max().unwrap_or(0);
                let mut times: Vec<f64> = of.iter().map(|b| b.seconds).collect();
                times.sort_by(f64::total_cmp);
                let median = times[times.len().div_ceil(2) - 1];
                let largest = times[times.len() - 1];
                let kind = if staged {
                    "builds shown alone, with the reach box and stage camera"
                } else {
                    "builds for the plaza"
                };
                println!(
                    "  {kind}, {name}: {} on worker threads, median {:.2} ms, largest {:.2} ms; at most {triangles} triangles and {bones} bones",
                    times.len(),
                    1e3 * median,
                    1e3 * largest
                );
            }
        }
    }
}

/// A stage reading frames back over a transparent background in straight
/// alpha, as a desktop host takes them, building on worker threads with
/// the stage's own builder; and that builder's record of its builds.
fn stage(
    width: u32,
    height: u32,
    scale: f64,
) -> Result<(Stage<WgpuRenderer>, Arc<Timed>), StageError> {
    let renderer = WgpuRenderer::offscreen(Background::Transparent, Alpha::Straight)?;
    let timed = Arc::new(Timed::default());
    let builder = Arc::clone(&timed) as Arc<dyn Builder>;
    let stage = Stage::with_builder(
        renderer,
        width,
        height,
        scale,
        StageOptions::default(),
        builder,
    )?;
    Ok((stage, timed))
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

/// A plaza of `count` robots, genomes 0 to `count - 1` of seed 503, keyed
/// `robot-0` and on, headed `name`.
fn robots_plaza(name: &'static str, count: u64) -> Cast {
    Cast {
        name,
        about: format!("genomes 0 to {} of seed {PLAZA_SEED}", count - 1),
        specs: (0..count)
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

/// The knitted plaza: the knitted cast of 42.
fn knitted_plaza() -> Cast {
    Cast {
        name: "knitted plaza",
        about: cast::KNITTED_ABOUT.to_owned(),
        specs: cast::knitted_cast(),
    }
}

/// Sends each creature of `keys` the reactions due `elapsed` seconds into
/// a run: creature i plays at 0.5 + 0.12 i + 4 k seconds, the k-th
/// reaction after its own place in the list. `next` counts each one's
/// reactions sent so far.
fn react(stage: &Stage<WgpuRenderer>, keys: &[String], next: &mut [u32], elapsed: f64) {
    for (i, key) in keys.iter().enumerate() {
        let due = 0.5 + 0.12 * i as f64 + 4.0 * f64::from(next[i]);
        if elapsed >= due {
            let k = next[i] as usize;
            stage.play(key, REACTIONS[(i + k) % REACTIONS.len()]);
            next[i] += 1;
        }
    }
}

/// The GPU times of the frames' scene passes, or why there are none.
fn gpu_times(stats: &FrameStats) -> String {
    if stats.gpu_timestamps {
        ms(&stats.gpu)
    } else {
        "unavailable: the device has no timestamp queries".to_owned()
    }
}

/// Measures and prints a plaza of `cast`; whether it passes its memory
/// gates.
fn plaza(cast: &Cast) -> Result<bool, StageError> {
    let (width, height) = PLAZA_SIZE;
    let (stage, timed) = stage(width, height, 1.0)?;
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
    let mut next: Vec<u32> = vec![0; keys.len()];
    while t - start < RUN {
        t += STEP;
        react(&stage, &keys, &mut next, t - start);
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
    timed.print();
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
    Ok(layers_pass && cpu_pass)
}

/// A plaza built on a stage of its own and drawn in turn with another by
/// [`against_robots`]: its stage, keys, stage time, reactions sent and the
/// render thread's CPU time in its render calls.
struct Turn {
    stage: Stage<WgpuRenderer>,
    keys: Vec<String>,
    start: f64,
    t: f64,
    next: Vec<u32>,
    cpu: Option<f64>,
}

impl Turn {
    /// Builds `cast` on a stage of its own, until every creature is ready.
    fn new(cast: &Cast) -> Result<Self, StageError> {
        let (width, height) = PLAZA_SIZE;
        let (stage, _) = stage(width, height, 1.0)?;
        let keys: Vec<String> = cast.specs.iter().map(|s| s.key.clone()).collect();
        stage.set_creatures(&cast.specs);
        let mut t = 0.0;
        until_ready(&stage, &keys, &mut t);
        Ok(Self {
            stage,
            next: vec![0; keys.len()],
            keys,
            start: t,
            t,
            cpu: Some(0.0),
        })
    }

    /// Draws the plaza's next frame, sending the reactions due first.
    fn frame(&mut self) {
        self.t += STEP;
        react(&self.stage, &self.keys, &mut self.next, self.t - self.start);
        let before = cpu_time::thread();
        self.stage.render_to_image(self.t).expect("the frame draws");
        let call = before.zip(cpu_time::thread()).map(|(a, b)| b - a);
        self.cpu = self.cpu.zip(call).map(|(sum, c)| sum + c);
    }

    /// The median GPU time of a frame's scene pass over the last frames, in
    /// seconds; `None` without timestamp queries.
    fn gpu(&self) -> Option<f64> {
        let stats = self.stage.frame_stats();
        stats
            .gpu_timestamps
            .then_some(stats.gpu.times)
            .flatten()
            .map(|t| t.p50)
    }
}

/// Measures the plaza of `other` against the robots-only plaza of `robots`,
/// and prints the render thread's CPU per creature and the median GPU time
/// of a frame's scene pass of each; whether each of `other`'s is at most
/// [`ROBOTS_LIMIT`] times the robots'. The GPU time is compared for the
/// whole frame.
///
/// The GPU's clocks change with its load, so two plazas measured one after
/// the other can be timed at different clocks. Both are therefore built,
/// each on a stage of its own, and drawn in turn, a frame of each and the
/// other first on every other frame, for [`RUN`] seconds of each one's
/// stage time, so a change in the clocks or in the machine's other work
/// falls on both alike.
fn against_robots(robots: &Cast, other: &Cast) -> Result<bool, StageError> {
    eprintln!("numbers: the {} against the {}", other.name, robots.name);
    let mut turns = [Turn::new(robots)?, Turn::new(other)?];
    let mut frames = 0_u32;
    while turns[0].t - turns[0].start < RUN {
        for j in 0..2 {
            turns[(j + frames as usize) % 2].frame();
        }
        frames += 1;
    }
    let name = other.name;
    let verdict = |held: bool| if held { "pass" } else { "FAIL" };
    println!();
    println!(
        "[{name} against the {}] {} creatures against {}, drawn in turn, a frame of each, {frames} frames each over {RUN} s, each reacting as above",
        robots.name,
        other.specs.len(),
        robots.specs.len()
    );
    let per_creature = |turn: &Turn| {
        turn.cpu
            .map(|cpu| cpu / f64::from(frames.max(1)) / turn.keys.len().max(1) as f64)
    };
    let cpu_held = match per_creature(&turns[0]).zip(per_creature(&turns[1])) {
        Some((robots_cpu, cpu)) => {
            let ratio = cpu / robots_cpu;
            let held = ratio <= ROBOTS_LIMIT;
            println!(
                "  render thread CPU per creature per frame: {name} {:.2} us, robots {:.2} us: {ratio:.2} times the robots'",
                1e6 * cpu,
                1e6 * robots_cpu,
            );
            println!(
                "  gate: {name}'s CPU per creature {ratio:.2} <= {ROBOTS_LIMIT} times the robots': {}",
                verdict(held)
            );
            held
        }
        None => {
            println!("  no thread CPU clock, so the CPU ratio is not measured: FAIL");
            false
        }
    };
    let gpu_held = match turns[0].gpu().zip(turns[1].gpu()) {
        Some((robots_gpu, gpu)) => {
            let ratio = gpu / robots_gpu;
            let held = ratio <= ROBOTS_LIMIT;
            println!(
                "  GPU, scene pass, median: {name} {:.3} ms, robots {:.3} ms: {ratio:.2} times the robots'",
                1e3 * gpu,
                1e3 * robots_gpu,
            );
            println!(
                "  gate: {name}'s GPU frame time {ratio:.2} <= {ROBOTS_LIMIT} times the robots': {}",
                verdict(held)
            );
            held
        }
        None => {
            println!("  no GPU timestamps, so the GPU ratio is not measured: FAIL");
            false
        }
    };
    Ok(cpu_held && gpu_held)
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
/// after `seconds` of frames: its stage, with its memory and frame
/// statistics, and the stage's record of its builds.
fn staged(
    spec: &CreatureSpec,
    points: u32,
    scale: f64,
    seconds: f64,
) -> Result<(Stage<WgpuRenderer>, Arc<Timed>), StageError> {
    let px = (f64::from(points) * scale).round() as u32;
    let (stage, timed) = stage(px, px, scale)?;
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
    Ok((stage, timed))
}

/// Measures and prints the creature of `spec` alone on the stage, under
/// the report's `heading`.
fn single(heading: &str, spec: &CreatureSpec) -> Result<(), StageError> {
    eprintln!("numbers: {heading}");
    let (alone, timed) = staged(spec, 288, 1.0, 5.0)?;
    let memory = alone.memory_report();
    println!();
    println!("{heading}, 288 px square at scale 1");
    timed.print();
    print_memory(&memory, &memory);
    println!(
        "  {:<34} {:>9}   (budget 50.0 MB for a drawable up to 1000 px)",
        "whole stage on the GPU",
        mb(memory.gpu_total())
    );
    for points in [288, 576] {
        let (stage, _) = staged(spec, points, 2.0, 5.0)?;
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

/// Measures and prints the three plazas, the mixed and the knitted plaza
/// each against the plaza of 42 robots, and one creature of each type
/// alone; whether every plaza's memory gates pass and the mixed and the
/// knitted plaza hold their ratios to the robots'.
fn measure() -> Result<bool, StageError> {
    let robots = plaza(&robots_plaza("plaza", PLAZA_ROBOTS))?;
    let mixed = plaza(&mixed_plaza())?;
    let knitted = plaza(&knitted_plaza())?;
    let robots_42 = robots_plaza("plaza of 42 robots", ROBOTS_42);
    let mixed_held = against_robots(&robots_42, &mixed_plaza())?;
    let knitted_held = against_robots(&robots_42, &knitted_plaza())?;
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
    let sprout = CreatureSpec::sprout("stated-sprout", probe_genome(STATED_SPROUT).to_vec(), 1);
    single(
        &format!("[sprouts stage] Sprouts probe genome {STATED_SPROUT} (creature.sprouts 1) alone"),
        &sprout,
    )?;
    let toy = CreatureSpec::knitted_toy(
        "stated-knitted-toy",
        probe_genome(STATED_KNITTED_TOY).to_vec(),
        1,
    );
    single(
        &format!(
            "[knitted-toys stage] Knitted toys probe genome {STATED_KNITTED_TOY} (creature.knitted-toys 1) alone"
        ),
        &toy,
    )?;
    Ok(robots && mixed && knitted && mixed_held && knitted_held)
}

/// What `--help` prints. This example takes no other arguments.
const USAGE: &str = "\
usage: numbers [-h | --help]

Measures the 3D stage's memory, builds and frame times through Stage on this
machine's GPU: the robots' plaza, the mixed plaza of all six types and a plaza
of 42 Knitted toys, each for 10 s and then 10 s at rest; then the mixed and the
knitted plaza each drawn in turn with a plaza of 42 robots; then one creature
of each type shown alone. It exits 1 unless every plaza stays under its memory
limits and the mixed and the knitted plaza's render thread CPU per creature and
GPU frame time are each at most 1.5 times the 42 robots'. It takes no options;
-h or --help prints this help and exits.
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
