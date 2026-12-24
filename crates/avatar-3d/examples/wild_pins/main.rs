//! Prints the labelled SHA-256 digests of the Wild creatures' 3D meshes,
//! models and poses.
//!
//! ```text
//! cargo run -p cortexkit-avatar-3d --example wild_pins [-- --write | --check | --times]
//! ```
//!
//! Standard output is the pins files' content without their comments: the
//! meshes file, its grid cell first and then one `label<TAB>sha256` line
//! per inflated body and limb tube (see `meshes.rs`), then the models file,
//! one line per Wild model with its mesh digest, rig digest and triangle
//! count (see `models.rs`), then the poses file, one line per corpus
//! genome, mood, motion script and pinned time (see `poses.rs`), then what
//! the models take from their drawings besides their shapes (see
//! `../shared/drawn.rs`). Each mesh's triangle count goes to standard
//! error. `--write` writes the pins to `vectors/wild-3d/meshes.tsv`,
//! `models.tsv`, `poses.tsv` and `drawn.tsv`, the only way those files are
//! written.
//! `--check` exits non-zero unless the output equals the committed pins.
//! `--times` instead times each model's full build (every texture of its
//! first mood at the default edge, then its stage camera), cold, as the
//! median of five runs, and prints the times; build it with `--release`.

#[path = "../shared/drawn.rs"]
mod drawn;
mod meshes;
mod models;
mod poses;

/// The mesh module under the path the shared files name it by, which in
/// the library's own tests is `crate::mesh`.
mod mesh {
    pub use avatar_3d::mesh::*;
}

use std::process::ExitCode;
use std::time::Instant;
use std::{env, fs};

use avatar_3d::model::{BuildOptions, MoodSet};
use avatar_3d::wild;
use avatar_svg::wild::Generation;
use avatar_svg::Mood;

/// Times each model's full build and prints the times, sorted, with their
/// median and largest.
fn times() {
    let mut all = Vec::new();
    for (label, genome) in models::genomes() {
        let mut runs: Vec<f64> = (0..5)
            .map(|_| {
                let start = Instant::now();
                let options = BuildOptions::default().with_moods(MoodSet::NONE.with(Mood::Neutral));
                let model = wild::build_with(&genome, Generation::V3, options)
                    .expect("the pinned genomes build");
                let _ = model.camera();
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        runs.sort_by(f64::total_cmp);
        println!("{label}\t{:.2} ms", runs[2]);
        all.push(runs[2]);
    }
    all.sort_by(f64::total_cmp);
    println!(
        "median {:.2} ms, largest {:.2} ms over {} models",
        all[all.len() / 2],
        all[all.len() - 1],
        all.len()
    );
}

/// What `--help` prints: the usage and every option, one per line.
const HELP: &str = "\
usage: wild_pins [--write | --check | --times]

With no option, prints the pins of the Wild creatures' 3D meshes, models and poses.

options:
  --write     also write the pins to vectors/wild-3d/meshes.tsv, models.tsv, poses.tsv and drawn.tsv
  --check     exit non-zero unless the pins equal the committed files
  --times     time each model's full build instead, as the median of five cold runs
  -h, --help  print this help and exit
";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    // Help wins wherever it appears.
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }
    if let Some(extra) = args.get(1) {
        eprintln!("wild_pins: unexpected argument {extra:?}; give at most one of --write, --check or --times");
        return ExitCode::FAILURE;
    }
    let mode = args.first().cloned().unwrap_or_default();
    if !matches!(mode.as_str(), "" | "--write" | "--check" | "--times") {
        eprintln!("wild_pins: unknown argument {mode:?}; use --write, --check or --times");
        return ExitCode::FAILURE;
    }
    if mode == "--times" {
        times();
        return ExitCode::SUCCESS;
    }
    let lines = meshes::pin_lines();
    let model_lines = models::model_lines();
    let pose_lines = poses::pose_lines();
    let drawn_models = models::drawn_models();
    let drawn_lines = drawn::lines(drawn_models.iter().map(|(label, m)| (label.as_str(), m)));
    for line in lines
        .iter()
        .chain(&model_lines)
        .chain(&pose_lines)
        .chain(&drawn_lines)
    {
        println!("{line}");
    }
    for (label, layout) in meshes::layouts() {
        let body = meshes::body(&layout).expect("the pinned bodies build");
        let tubes: usize = meshes::tubes(&layout)
            .into_iter()
            .map(|(_, pair)| {
                pair.expect("the pinned tubes build")
                    .iter()
                    .map(|t| t.mesh.triangles.len())
                    .sum::<usize>()
            })
            .sum();
        eprintln!(
            "{label}\tbody triangles {}\ttube triangles {tubes}",
            body.mesh.triangles.len()
        );
    }
    match mode.as_str() {
        "--write" => {
            let drawn_header = drawn::header(models::DRAWN, "wild_pins");
            for (file, header, lines) in [
                (meshes::MESH_PINS, meshes::MESH_HEADER, &lines),
                (models::MODEL_PINS, models::MODEL_HEADER, &model_lines),
                (poses::POSE_PINS, poses::POSE_HEADER, &pose_lines),
                (models::DRAWN_PINS, &drawn_header, &drawn_lines),
            ] {
                let path = meshes::vectors().join(file);
                fs::create_dir_all(path.parent().expect("the pins file has a directory"))
                    .expect("create vectors/wild-3d");
                let text = format!("{header}\n{}\n", lines.join("\n"));
                // A file whose pins are unchanged is left alone.
                if fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()) {
                    continue;
                }
                fs::write(&path, text).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
                eprintln!("wild_pins: wrote {}", path.display());
            }
        }
        "--check"
            if lines != meshes::committed()
                || model_lines != models::committed_models()
                || pose_lines != poses::committed_poses()
                || drawn_lines != models::committed_file(models::DRAWN_PINS) =>
        {
            eprintln!("wild_pins: the digests differ from the committed pins");
            return ExitCode::FAILURE;
        }
        _ => {}
    }
    ExitCode::SUCCESS
}
