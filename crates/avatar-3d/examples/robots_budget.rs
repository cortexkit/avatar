//! The budget workload of the 3D small robots, measured on this machine:
//! version 4, whose parts grow from the genome, beside version 3 over the
//! same genomes.
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d --example robots_budget
//! ```
//!
//! The genomes are [`COUNT`] probe genomes, `avatar_svg::wild::probe_genome`
//! of the seeds from 0. A build is what the stage does for a robot in the
//! plaza, cold, on this one thread: [`robot::build_at`] with the options the
//! stage's builder passes for a plaza row (the textures of its first mood,
//! neutral, at the stage's first edge, [`PLAZA_EDGE`]), then the box that
//! holds its reach ([`Model::bound`]). A robot's time is the median of
//! [`RUNS`] builds, the two versions of a genome built in turn, so that
//! other work on the machine slows both. Build it with `--release`.
//!
//! It prints for each version the median and the greatest triangles, parts
//! (each one draw call), textures and build time, the robots with the
//! greatest, and how version 4 compares. Last it says whether the budgets
//! hold, and exits with status 1 when one does not: a median of at most 1.6
//! times version 3's triangles, at most 12,000 triangles for any robot, a
//! median of at most 1.15 times its parts, and a median of at most 1.5 times
//! and a greatest of at most 2 times its build time.

use std::process::ExitCode;
use std::time::Instant;

use avatar_3d::model::{BuildOptions, Model, MoodSet};
use avatar_3d::robot::{self, Version};
use avatar_small_robots::{Mood, GENOME_LEN};
use avatar_svg::wild::probe_genome;

/// How many genomes are built.
const COUNT: u64 = 600;
/// Timed builds of each robot.
const RUNS: usize = 5;
/// The texture edge the stage asks a plaza row's first build for, in
/// pixels: `avatar_3d_stage::FIRST_EDGE`.
const PLAZA_EDGE: u32 = 128;
/// The most triangles a robot may have.
const TRIANGLE_LIMIT: f64 = 12_000.0;

/// One measure of every robot at a version, by genome.
struct Measure {
    name: &'static str,
    values: Vec<f64>,
}

impl Measure {
    fn median(&self) -> f64 {
        let mut sorted = self.values.clone();
        sorted.sort_by(f64::total_cmp);
        let n = sorted.len();
        0.5 * (sorted[(n - 1) / 2] + sorted[n / 2])
    }

    /// The greatest value and the seed it belongs to.
    fn most(&self) -> (f64, usize) {
        self.values.iter().enumerate().fold(
            (0.0, 0),
            |best, (i, v)| {
                if *v > best.0 {
                    (*v, i)
                } else {
                    best
                }
            },
        )
    }
}

fn build(genome: &[u8; GENOME_LEN], version: Version) -> Model {
    let options = BuildOptions::default()
        .with_texture_px(PLAZA_EDGE)
        .with_moods(MoodSet::NONE.with(Mood::Neutral));
    let model = robot::build_at(genome, version, options);
    let _ = model.bound();
    model
}

fn main() -> ExitCode {
    if cfg!(debug_assertions) {
        eprintln!("robots_budget: a debug build; run it with --release to measure");
    }
    let versions = [Version::V3, Version::V4];
    let names = ["triangles", "parts", "textures", "build ms"];
    let mut measures = versions.map(|_| {
        names.map(|name| Measure {
            name,
            values: Vec::new(),
        })
    });
    for seed in 0..COUNT {
        let genome = Box::new(probe_genome(seed));
        let mut times = [Vec::new(), Vec::new()];
        let mut models = [None, None];
        for _ in 0..RUNS {
            for (k, version) in versions.into_iter().enumerate() {
                let start = Instant::now();
                let model = build(&genome, version);
                times[k].push(1000.0 * start.elapsed().as_secs_f64());
                models[k] = Some(model);
            }
        }
        for (k, model) in models.into_iter().enumerate() {
            let model = model.expect("each version is built");
            times[k].sort_by(f64::total_cmp);
            let values = [
                model.triangle_count() as f64,
                model.parts.len() as f64,
                model.textures.len() as f64,
                times[k][RUNS / 2],
            ];
            for (m, v) in measures[k].iter_mut().zip(values) {
                m.values.push(v);
            }
        }
    }
    println!(
        "{COUNT} probe genomes, {RUNS} runs each, textures {PLAZA_EDGE} px, one mood's faces\n"
    );
    println!("measure\tversion 3 median\tversion 4 median\tratio\tversion 3 most (seed)\tversion 4 most (seed)\tratio");
    let [before, after] = &measures;
    let mut ratios = Vec::new();
    for (a, b) in before.iter().zip(after) {
        let ((most_a, at_a), (most_b, at_b)) = (a.most(), b.most());
        let ratio = [b.median() / a.median(), most_b / most_a];
        println!(
            "{}\t{:.2}\t{:.2}\t{:.2}\t{most_a:.2} ({at_a})\t{most_b:.2} ({at_b})\t{:.2}",
            a.name,
            a.median(),
            b.median(),
            ratio[0],
            ratio[1]
        );
        ratios.push(ratio);
    }
    let checks = [
        ("median triangles at most 1.6 times", ratios[0][0] <= 1.6),
        (
            "no robot over 12,000 triangles",
            after[0].most().0 <= TRIANGLE_LIMIT,
        ),
        ("median parts at most 1.15 times", ratios[1][0] <= 1.15),
        ("median build at most 1.5 times", ratios[3][0] <= 1.5),
        ("longest build at most 2 times", ratios[3][1] <= 2.0),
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
