//! The budget workload of the grown 3D Sprouts, measured on this machine:
//! version 4, whose parts grow from the genome, beside version 3 over the
//! same genomes.
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d --example sprouts_4_budget
//! ```
//!
//! The genomes are [`COUNT`] probe genomes, `avatar_svg::wild::probe_genome`
//! of the seeds from 0. A build is what the stage does when a creature first
//! comes to the plaza, with nothing kept from an earlier build, on this one
//! thread: [`sprouts::build_with`] with the options the stage's builder passes
//! for a plaza row (the textures of its first mood, neutral, at the stage's
//! first edge, [`PLAZA_EDGE`]), then the box that holds its reach
//! ([`Model::bound`]). A creature's time is the median of
//! [`RUNS`] builds, the two versions of a genome built in turn, so that
//! other work on the machine slows both. Build it with `--release`.
//!
//! It prints for each version the median and the greatest triangles, parts
//! (each one draw call), textures and build time, the creatures with the
//! greatest, and how version 4 compares. Last it says whether the budgets
//! hold, and exits with status 1 when one does not: a median of at most 1.5
//! times version 3's triangles, at most 12,000 triangles and
//! [`sprouts::MAX_BONES`] bones for any creature, no more parts in the
//! median, and a median of at most 1.5 times and a slowest of at most twice
//! its build time.

use std::process::ExitCode;
use std::time::Instant;

use avatar_3d::model::{BuildOptions, Model, MoodSet};
use avatar_3d::sprouts;
use avatar_sprouts::layout::Version;
use avatar_svg::wild::{probe_genome, GENOME_LEN};
use avatar_svg::Mood;

/// How many genomes are built.
const COUNT: u64 = 400;
/// Timed builds of each creature.
const RUNS: usize = 5;
/// The texture edge the stage asks a plaza row's first build for, in
/// pixels: `avatar_3d_stage::FIRST_EDGE`.
const PLAZA_EDGE: u32 = 128;
/// The most triangles a creature may have.
const TRIANGLE_LIMIT: f64 = 12_000.0;

/// What is measured of each creature.
const MEASURES: [&str; 5] = ["triangles", "parts", "bones", "textures", "build ms"];

fn build(genome: &[u8; GENOME_LEN], version: Version) -> Model {
    let options = BuildOptions::default()
        .with_texture_px(PLAZA_EDGE)
        .with_moods(MoodSet::NONE.with(Mood::Neutral));
    let model = sprouts::build_with(genome, version, options).expect("the version builds");
    let _ = model.bound();
    model
}

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    0.5 * (sorted[(n - 1) / 2] + sorted[n / 2])
}

/// The greatest value and the seed it belongs to.
fn most(values: &[f64]) -> (f64, usize) {
    let mut best = (0.0, 0);
    for (i, v) in values.iter().enumerate() {
        if *v > best.0 {
            best = (*v, i);
        }
    }
    best
}

fn main() -> ExitCode {
    if cfg!(debug_assertions) {
        eprintln!("sprouts_4_budget: a debug build; run it with --release to measure");
    }
    let mut measured = [const { [const { Vec::new() }; 5] }; 2];
    for seed in 0..COUNT {
        let genome = Box::new(probe_genome(seed));
        let mut times = [Vec::new(), Vec::new()];
        let mut models = [None, None];
        for _ in 0..RUNS {
            for (k, version) in [Version::V3, Version::V4].into_iter().enumerate() {
                let start = Instant::now();
                let model = build(&genome, version);
                times[k].push(1000.0 * start.elapsed().as_secs_f64());
                models[k] = Some(model);
            }
        }
        for (k, model) in models.into_iter().flatten().enumerate() {
            let values = [
                model.triangle_count() as f64,
                model.parts.len() as f64,
                model.bones.len() as f64,
                model.textures.len() as f64,
                median(&times[k]),
            ];
            for (all, v) in measured[k].iter_mut().zip(values) {
                all.push(v);
            }
        }
    }
    println!(
        "{COUNT} probe genomes, {RUNS} runs each, textures {PLAZA_EDGE} px, one mood's faces\n"
    );
    println!("measure\tversion 3 median\tversion 4 median\tratio\tversion 3 most (seed)\tversion 4 most (seed)\tratio");
    let [before, after] = &measured;
    let mut ratios = Vec::new();
    for ((name, a), b) in MEASURES.iter().zip(before).zip(after) {
        let ((most_a, at_a), (most_b, at_b)) = (most(a), most(b));
        let ratio = median(b) / median(a);
        println!(
            "{name}\t{:.2}\t{:.2}\t{ratio:.2}\t{most_a:.2} ({at_a})\t{most_b:.2} ({at_b})\t{:.2}",
            median(a),
            median(b),
            most_b / most_a
        );
        ratios.push((ratio, most_b / most_a));
    }
    let more_parts = before[1]
        .iter()
        .zip(&after[1])
        .filter(|(a, b)| b > a)
        .count();
    println!(
        "\n{more_parts} creatures have more parts: a flower lifted clear of the ground on a stalk"
    );
    let checks = [
        ("median triangles at most 1.5 times", ratios[0].0 <= 1.5),
        (
            "no creature over 12,000 triangles",
            most(&after[0]).0 <= TRIANGLE_LIMIT,
        ),
        ("median parts no more", ratios[1].0 <= 1.0),
        (
            "no creature over the bones there are",
            most(&after[2]).0 <= sprouts::MAX_BONES as f64,
        ),
        ("median build at most 1.5 times", ratios[4].0 <= 1.5),
        ("slowest build at most twice", ratios[4].1 <= 2.0),
    ];
    println!();
    for (what, holds) in checks {
        println!("{what}: {}", if holds { "holds" } else { "BROKEN" });
    }
    if checks.iter().all(|c| c.1) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
