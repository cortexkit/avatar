//! The budget workload of the 3D Pixel critters, measured on this machine:
//! how long one build of a critter for a plaza row takes, and how many
//! triangles and parts (`Part`s, each one draw call) the critter has.
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d --example pixel_critters_budget
//! ```
//!
//! The genomes are the Pixel critters corpus genomes
//! (`vectors/pixel-critters/corpus.tsv`, each once with bit 0 of byte
//! 16,002 cleared, so a row and its `-flip` twin are one genome) and
//! [`RANDOM`] random genomes: the probe genomes
//! `avatar_svg::wild::probe_genome(seed)` for the seeds [`SEEDS`] names.
//! Each genome is built at versions 1 and 2, each with the bit clear and
//! set: version 1 ignores the bit, so its two builds draw one critter;
//! version 2 draws today's colours with the bit clear and the TOG colours
//! with it set.
//!
//! A build is what the stage does for a critter in the plaza, cold, on
//! this one thread: [`pixel_critters::build_with`] with the options the
//! stage's builder passes for a plaza row (the textures of its first mood,
//! neutral, at the stage's first edge, [`PLAZA_EDGE`]), then the box that
//! holds its reach ([`Model::bound`]). A critter's time is the median of
//! [`RUNS`] builds. Build it with `--release`; the times are wall-clock
//! times, which other work on a busy machine lengthens.
//!
//! It prints one line per critter and build (its time in milliseconds,
//! its triangles at rest over every part and its parts), then for each
//! version and scheme and over all builds the totals and extremes: builds,
//! summed, median and largest time, summed and largest triangles, and
//! summed, median and largest parts. Last it says whether the budgets hold:
//! a median time of at most 25 ms, a largest of at most 100 ms, and at most
//! 12,000 triangles per critter; it exits with status 1 when one does not.
//!
//! Then it compares version 4, whose parts grow from the genome, with
//! version 3 over [`COMPARED`] probe genomes, each genome's two builds in
//! turn, so that other work on the machine slows both: the median and the
//! largest triangles, parts and build time of each version. Version 4 may
//! take at most 1.5 times version 3's triangles and build time and no more
//! than 1.05 times its parts in the median, and at most 12,000 triangles
//! for any critter; the example exits with status 1 when it takes more.

#[path = "pixel_critters_pins/pins.rs"]
mod pins;

use std::collections::BTreeSet;
use std::process::ExitCode;
use std::time::Instant;

use avatar_3d::model::{BuildOptions, Model, MoodSet};
use avatar_3d::pixel_critters::{self, Version};
use avatar_pixel_critters::GENOME_LEN;
use avatar_svg::wild::probe_genome;
use avatar_svg::Mood;

/// How many random genomes are built beside the corpus.
const RANDOM: u64 = 64;
/// The seeds of the random genomes, passed to
/// `avatar_svg::wild::probe_genome`: 0 to 63, the probe genomes the Pixel
/// critters pins also build.
const SEEDS: std::ops::Range<u64> = 0..RANDOM;
/// Timed builds per critter.
const RUNS: usize = 5;
/// The texture edge the stage asks a plaza row's first build for, in
/// pixels: `avatar_3d_stage::FIRST_EDGE`.
const PLAZA_EDGE: u32 = 128;
/// The budgets: the median and the largest build time over the critters,
/// in seconds, and the most triangles one critter may have.
const MEDIAN_LIMIT: f64 = 0.025;
const LARGEST_LIMIT: f64 = 0.100;
const TRIANGLE_LIMIT: usize = 12_000;

/// How many probe genomes, from seed 0, versions 3 and 4 are compared over.
const COMPARED: u64 = 600;
/// The most version 4 may take of what version 3 takes, in the median: of
/// triangles and build time, and of parts.
const GROWN_LIMIT: f64 = 1.5;
const GROWN_PARTS_LIMIT: f64 = 1.05;

/// The versions and schemes each genome is built at, with their labels.
const BUILDS: [(Version, bool, &str); 4] = [
    (Version::V1, false, "V1/clear"),
    (Version::V1, true, "V1/set"),
    (Version::V2, false, "V2/clear"),
    (Version::V2, true, "V2/set"),
];

/// One critter's build, measured.
struct Record {
    /// Which of [`BUILDS`] it is.
    build: usize,
    /// The median of its builds' wall-clock times, in seconds.
    time: f64,
    triangles: usize,
    parts: usize,
}

/// The options the stage's builder passes for a plaza row's first build.
fn plaza_options() -> BuildOptions {
    BuildOptions::default()
        .with_texture_px(PLAZA_EDGE)
        .with_moods(MoodSet::NONE.with(Mood::Neutral))
}

/// One cold plaza build: the model and the box that holds its reach.
fn build(genome: &[u8; GENOME_LEN], version: Version) -> Model {
    let model = pixel_critters::build_with(genome, version, plaza_options());
    let _ = model.bound();
    model
}

/// The genomes, labelled, with the scheme bit cleared: the corpus genomes,
/// each once, then the random ones.
fn genomes() -> Vec<(String, Box<[u8; GENOME_LEN]>)> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (label, mut genome, _) in pins::cases() {
        if !label.starts_with("corpus/") {
            continue;
        }
        genome[pins::SCHEME_BYTE] &= !1;
        if seen.insert(genome.to_vec()) {
            let id = label
                .split('/')
                .nth(1)
                .expect("a corpus label names its id");
            out.push((format!("corpus/{id}"), genome));
        }
    }
    for seed in SEEDS {
        let mut genome = Box::new(probe_genome(seed));
        genome[pins::SCHEME_BYTE] &= !1;
        out.push((format!("random/{seed}"), genome));
    }
    out
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    if n % 2 == 1 {
        values[n / 2]
    } else {
        0.5 * (values[n / 2 - 1] + values[n / 2])
    }
}

/// Prints the totals and extremes of `records`, under `name`.
fn summary(name: &str, records: &[&Record]) {
    let times: Vec<f64> = records.iter().map(|r| r.time).collect();
    let parts: Vec<f64> = records.iter().map(|r| r.parts as f64).collect();
    println!(
        "{name}\tbuilds {}\ttime total {:.1} ms, median {:.2} ms, largest {:.2} ms\t\
         triangles total {}, largest {}\tparts total {}, median {}, largest {}",
        records.len(),
        1000.0 * times.iter().sum::<f64>(),
        1000.0 * median(times.clone()),
        1000.0 * times.iter().copied().fold(0.0, f64::max),
        records.iter().map(|r| r.triangles).sum::<usize>(),
        records.iter().map(|r| r.triangles).max().unwrap_or(0),
        records.iter().map(|r| r.parts).sum::<usize>(),
        median(parts),
        records.iter().map(|r| r.parts).max().unwrap_or(0),
    );
}

/// Prints how version 4 compares with version 3; whether it keeps its
/// budgets.
fn compare() -> bool {
    let versions = [Version::V3, Version::V4];
    let mut measures = [(); 2].map(|_| [(); 3].map(|_| Vec::new()));
    for seed in 0..COMPARED {
        let genome = Box::new(probe_genome(seed));
        let mut times = [(); 2].map(|_| Vec::with_capacity(RUNS));
        for run in 0..RUNS {
            for (k, version) in versions.into_iter().enumerate() {
                let start = Instant::now();
                let model = build(&genome, version);
                times[k].push(1000.0 * start.elapsed().as_secs_f64());
                if run == 0 {
                    measures[k][0].push(model.triangle_count() as f64);
                    measures[k][1].push(model.parts.len() as f64);
                }
            }
        }
        for (measure, times) in measures.iter_mut().zip(times) {
            measure[2].push(median(times));
        }
    }
    println!("\nversion 4 against version 3 over {COMPARED} probe genomes, {RUNS} runs each");
    println!("measure\tversion 3 median\tversion 4 median\tratio\tversion 3 most\tversion 4 most");
    let most = |values: &[f64]| values.iter().copied().fold(0.0, f64::max);
    let mut held = true;
    let [before, after] = &measures;
    let limits = [GROWN_LIMIT, GROWN_PARTS_LIMIT, GROWN_LIMIT];
    for ((name, limit), (a, b)) in ["triangles", "parts", "build ms"]
        .into_iter()
        .zip(limits)
        .zip(before.iter().zip(after))
    {
        let (was, is) = (median(a.clone()), median(b.clone()));
        println!(
            "{name}\t{was:.2}\t{is:.2}\t{:.3} (limit {limit})\t{:.2}\t{:.2}",
            is / was,
            most(a),
            most(b)
        );
        held &= is <= limit * was;
    }
    held &= most(&after[0]) <= TRIANGLE_LIMIT as f64;
    println!(
        "version 4: {}",
        if held { "within budget" } else { "OVER BUDGET" }
    );
    held
}

fn main() -> ExitCode {
    if cfg!(debug_assertions) {
        eprintln!("pixel_critters_budget: a debug build; run it with --release to measure");
    }
    let genomes = genomes();
    let mut records = Vec::new();
    println!("critter\tbuild\ttime_ms\ttriangles\tparts");
    for (label, genome) in &genomes {
        for (k, &(version, set, name)) in BUILDS.iter().enumerate() {
            let mut genome = genome.clone();
            genome[pins::SCHEME_BYTE] |= u8::from(set);
            let mut times = Vec::with_capacity(RUNS);
            let mut last = None;
            for _ in 0..RUNS {
                let start = Instant::now();
                let model = build(&genome, version);
                times.push(start.elapsed().as_secs_f64());
                last = Some(model);
            }
            let model = last.expect("at least one run");
            let record = Record {
                build: k,
                time: median(times),
                triangles: model.triangle_count(),
                parts: model.parts.len(),
            };
            println!(
                "{label}\t{name}\t{:.2}\t{}\t{}",
                1000.0 * record.time,
                record.triangles,
                record.parts
            );
            records.push(record);
        }
    }
    println!(
        "genomes: {} corpus and {RANDOM} random (probe_genome seeds {}..{}), {RUNS} runs each, \
         texture edge {PLAZA_EDGE} px",
        genomes.len() as u64 - RANDOM,
        SEEDS.start,
        SEEDS.end
    );
    for (k, &(_, _, name)) in BUILDS.iter().enumerate() {
        let some: Vec<&Record> = records.iter().filter(|r| r.build == k).collect();
        summary(name, &some);
    }
    let all: Vec<&Record> = records.iter().collect();
    summary("all", &all);
    let times: Vec<f64> = records.iter().map(|r| r.time).collect();
    let (middle, largest) = (
        median(times.clone()),
        times.iter().copied().fold(0.0, f64::max),
    );
    let most = records.iter().map(|r| r.triangles).max().unwrap_or(0);
    let held = [
        (
            middle <= MEDIAN_LIMIT,
            format!(
                "median build {:.2} ms (limit {:.0} ms)",
                1000.0 * middle,
                1000.0 * MEDIAN_LIMIT
            ),
        ),
        (
            largest <= LARGEST_LIMIT,
            format!(
                "largest build {:.2} ms (limit {:.0} ms)",
                1000.0 * largest,
                1000.0 * LARGEST_LIMIT
            ),
        ),
        (
            most <= TRIANGLE_LIMIT,
            format!("most triangles {most} (limit {TRIANGLE_LIMIT})"),
        ),
    ];
    let mut status = ExitCode::SUCCESS;
    for (ok, what) in held {
        println!(
            "{}: {what}",
            if ok { "within budget" } else { "OVER BUDGET" }
        );
        if !ok {
            status = ExitCode::FAILURE;
        }
    }
    if !compare() {
        status = ExitCode::FAILURE;
    }
    status
}
