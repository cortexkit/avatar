//! The budget workload of the 3D Sprouts, measured on this machine: how
//! long one build of a creature for a plaza row takes, and how many
//! triangles, parts and bones the creature has.
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d --example sprouts_budget
//! ```
//!
//! The genomes are the Sprouts corpus genomes (`vectors/sprouts/corpus.tsv`,
//! each once with bit 0 of byte 16,002 cleared, so a row and its `-flip`
//! twin are one genome) and [`RANDOM`] random genomes: the probe genomes
//! `avatar_svg::wild::probe_genome(seed)` for the seeds [`SEEDS`] names.
//! Each genome is built at version 1, and at version 2 with the bit clear
//! and set.
//!
//! A build is what the stage does for a creature in the plaza, cold, on
//! this one thread: [`sprouts::build_with`] with the options the stage's
//! builder passes for a plaza row (the textures of its first mood,
//! neutral, at the stage's first edge, [`PLAZA_EDGE`]), then the box that
//! holds its reach ([`Model::bound`]). A creature's time is the median of
//! [`RUNS`] builds. Build it with `--release`; the times are wall-clock
//! times, which other work on a busy machine lengthens.
//!
//! It prints one line per creature and build (its time in milliseconds,
//! its triangles, parts and bones, the bones it would have unreduced, and
//! the reductions made), then for each build and over all builds the
//! totals and extremes. Last it says whether the budgets hold: a median
//! time of at most 25 ms, a largest of at most 100 ms, at most 12,000
//! triangles and at most 256 bones per creature; it exits with status 1
//! when one does not.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use avatar_3d::model::{BuildOptions, Model, MoodSet};
use avatar_3d::sprouts;
use avatar_sprouts::layout::Version;
use avatar_svg::wild::{probe_genome, GENOME_LEN};
use avatar_svg::Mood;

/// How many random genomes are built beside the corpus.
const RANDOM: u64 = 64;
/// The seeds of the random genomes, passed to
/// `avatar_svg::wild::probe_genome`.
const SEEDS: std::ops::Range<u64> = 0..RANDOM;
/// Timed builds per creature.
const RUNS: usize = 5;
/// The texture edge the stage asks a plaza row's first build for, in
/// pixels: `avatar_3d_stage::FIRST_EDGE`.
const PLAZA_EDGE: u32 = 128;
/// The byte whose bit 0 picks the colours version 2 draws in.
const SCHEME_BYTE: usize = 16_002;
/// The budgets: the median and the largest build time, in seconds, the
/// most triangles and the most bones one creature may have.
const MEDIAN_LIMIT: f64 = 0.025;
const LARGEST_LIMIT: f64 = 0.100;
const TRIANGLE_LIMIT: usize = 12_000;
const BONE_LIMIT: usize = sprouts::MAX_BONES;

/// The versions and schemes each genome is built at, with their labels.
const BUILDS: [(Version, bool, &str); 3] = [
    (Version::V1, false, "V1"),
    (Version::V2, false, "V2/clear"),
    (Version::V2, true, "V2/set"),
];

/// One creature's build, measured.
struct Record {
    build: usize,
    time: f64,
    triangles: usize,
    parts: usize,
    bones: usize,
}

fn plaza_options() -> BuildOptions {
    BuildOptions::default()
        .with_texture_px(PLAZA_EDGE)
        .with_moods(MoodSet::NONE.with(Mood::Neutral))
}

fn build(genome: &[u8; GENOME_LEN], version: Version) -> Model {
    let model = sprouts::build_with(genome, version, plaza_options())
        .unwrap_or_else(|e| panic!("a workload genome builds: {e}"));
    let _ = model.bound();
    model
}

/// The genome stored as `vectors/wild/<id>.hex`.
fn read_genome(id: &str) -> Box<[u8; GENOME_LEN]> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../vectors/wild/{id}.hex"));
    let hex = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let hex = hex.trim();
    let mut genome = Box::new([0_u8; GENOME_LEN]);
    for (i, byte) in genome.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("genome files are hex");
    }
    genome
}

/// The genomes, labelled, with the scheme bit cleared: the corpus genomes,
/// each once, then the random ones.
fn genomes() -> Vec<(String, Box<[u8; GENOME_LEN]>)> {
    let list = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/sprouts/corpus.tsv");
    let text = fs::read_to_string(&list).unwrap_or_else(|e| panic!("read {}: {e}", list.display()));
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let id = line.split('\t').next().expect("a row names its genome");
        let mut genome = read_genome(id);
        genome[SCHEME_BYTE] &= !1;
        if seen.insert(genome.to_vec()) {
            out.push((format!("corpus/{}", id.trim_end_matches("-flip")), genome));
        }
    }
    for seed in SEEDS {
        let mut genome = Box::new(probe_genome(seed));
        genome[SCHEME_BYTE] &= !1;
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

fn summary(name: &str, records: &[&Record]) {
    let times: Vec<f64> = records.iter().map(|r| r.time).collect();
    let tris: Vec<f64> = records.iter().map(|r| r.triangles as f64).collect();
    println!(
        "{name}\tbuilds {}\ttime median {:.2} ms, largest {:.2} ms\t\
         triangles median {}, largest {}\tparts largest {}\tbones largest {}",
        records.len(),
        1000.0 * median(times.clone()),
        1000.0 * times.iter().copied().fold(0.0, f64::max),
        median(tris),
        records.iter().map(|r| r.triangles).max().unwrap_or(0),
        records.iter().map(|r| r.parts).max().unwrap_or(0),
        records.iter().map(|r| r.bones).max().unwrap_or(0),
    );
}

fn main() -> ExitCode {
    if cfg!(debug_assertions) {
        eprintln!("sprouts_budget: a debug build; run it with --release to measure");
    }
    let genomes = genomes();
    let mut records = Vec::new();
    println!("creature\tbuild\ttime_ms\ttriangles\tparts\tbones\twanted\treductions");
    for (label, genome) in &genomes {
        for (k, &(version, set, name)) in BUILDS.iter().enumerate() {
            let mut genome = genome.clone();
            genome[SCHEME_BYTE] |= u8::from(set);
            let mut times = Vec::with_capacity(RUNS);
            let mut last = None;
            for _ in 0..RUNS {
                let start = Instant::now();
                let model = build(&genome, version);
                times.push(start.elapsed().as_secs_f64());
                last = Some(model);
            }
            let model = last.expect("at least one run");
            let ext = sprouts::extension(&model);
            let record = Record {
                build: k,
                time: median(times),
                triangles: model.triangle_count(),
                parts: model.parts.len(),
                bones: model.bones.len(),
            };
            println!(
                "{label}\t{name}\t{:.2}\t{}\t{}\t{}\t{}\t{:?}",
                1000.0 * record.time,
                record.triangles,
                record.parts,
                record.bones,
                ext.bones_wanted,
                ext.reductions,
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
    let bones = records.iter().map(|r| r.bones).max().unwrap_or(0);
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
        (
            bones <= BONE_LIMIT,
            format!("most bones {bones} (limit {BONE_LIMIT})"),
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
    status
}
