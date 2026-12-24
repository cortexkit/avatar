//! Prints the labelled SHA-256 digests of the Pixel critters' 3D rest
//! meshes and models, and of their poses in the motion scripts.
//!
//! ```text
//! cargo run -p cortexkit-avatar-3d --example pixel_critters_pins [-- --write | --check]
//! ```
//!
//! Standard output is the pins files' content without their comments: the
//! meshes file, one line per part of each pinned model, then the models
//! file, one line per pinned model (see `pins.rs` for the cases and what
//! each line holds), then the poses file, one line per corpus row at
//! version 1, mood, motion script and pinned time (see
//! `../shared/scripts.rs`), then what each pinned model takes from its
//! drawing besides its shape (see `../shared/drawn.rs`). Each model's
//! triangle and part counts go to standard error. `--write` writes the pins to
//! `vectors/pixel-critters-3d/meshes.tsv`, `models.tsv`, `poses.tsv` and `drawn.tsv`, the only
//! way those files are written. `--check` exits non-zero unless the output
//! equals the committed pins.

#[path = "../shared/drawn.rs"]
mod drawn;
mod pins;
#[path = "../shared/scripts.rs"]
mod scripts;

use std::process::ExitCode;
use std::{env, fs};

/// What `--help` prints: the usage and every option, one per line.
const HELP: &str = "\
usage: pixel_critters_pins [--write | --check]

With no option, prints the pins of the Pixel critters' 3D rest meshes, models and poses.

options:
  --write     also write the pins to vectors/pixel-critters-3d/meshes.tsv, models.tsv, poses.tsv and drawn.tsv
  --check     exit non-zero unless the pins equal the committed files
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
        eprintln!(
            "pixel_critters_pins: unexpected argument {extra:?}; give at most one of --write or --check"
        );
        return ExitCode::FAILURE;
    }
    let mode = args.first().cloned().unwrap_or_default();
    if !matches!(mode.as_str(), "" | "--write" | "--check") {
        eprintln!("pixel_critters_pins: unknown argument {mode:?}; use --write or --check");
        return ExitCode::FAILURE;
    }
    let cases = pins::cases();
    let models = pins::models(&cases);
    let built = || {
        cases
            .iter()
            .zip(&models)
            .map(|((label, _, _), model)| (label.as_str(), model))
    };
    let mesh_lines = pins::mesh_lines(built());
    let model_lines = pins::model_lines(built());
    let pose_lines = scripts::pose_pins(
        &built().collect::<Vec<_>>(),
        pins::posed,
        pins::blocked_posed,
    );
    let drawn_lines = drawn::lines(built());
    for line in mesh_lines
        .iter()
        .chain(&model_lines)
        .chain(&pose_lines)
        .chain(&drawn_lines)
    {
        println!("{line}");
    }
    for (label, model) in built() {
        eprintln!(
            "{label}\ttriangles {}\tparts {}",
            model.triangle_count(),
            model.parts.len()
        );
    }
    match mode.as_str() {
        "--write" => {
            let drawn_header = drawn::header(pins::DRAWN, "pixel_critters_pins");
            for (file, header, lines) in [
                (pins::MESH_PINS, pins::MESH_HEADER, &mesh_lines),
                (pins::MODEL_PINS, pins::MODEL_HEADER, &model_lines),
                (pins::POSE_PINS, pins::POSE_HEADER, &pose_lines),
                (pins::DRAWN_PINS, &drawn_header, &drawn_lines),
            ] {
                let path = pins::vectors().join(file);
                fs::create_dir_all(path.parent().expect("the pins file has a directory"))
                    .expect("create vectors/pixel-critters-3d");
                let text = format!("{header}\n{}\n", lines.join("\n"));
                // A file whose pins are unchanged is left alone.
                if fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()) {
                    continue;
                }
                fs::write(&path, text).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
                eprintln!("pixel_critters_pins: wrote {}", path.display());
            }
        }
        "--check"
            if mesh_lines != pins::committed(pins::MESH_PINS)
                || model_lines != pins::committed(pins::MODEL_PINS)
                || pose_lines != pins::committed(pins::POSE_PINS)
                || drawn_lines != pins::committed(pins::DRAWN_PINS) =>
        {
            eprintln!("pixel_critters_pins: the digests differ from the committed pins");
            return ExitCode::FAILURE;
        }
        _ => {}
    }
    ExitCode::SUCCESS
}
