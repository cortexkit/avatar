//! Prints the labelled SHA-256 digests of the 3D small robots' rest meshes
//! and of their poses in the motion scripts, and the exact bits of their
//! stage cameras.
//!
//! ```text
//! cargo run -p cortexkit-avatar-3d --example robot_pins [-- --write | --check]
//! ```
//!
//! Standard output is the six pins files' content without their comments:
//! the coverage seed and prefix and one `label<TAB>sha256` line per rest
//! mesh (see `cases.rs`), then one line per pinned pose (see `scripts.rs`),
//! then one line per robot's stage camera (see `cases.rs`), then one line
//! per pinned rest pose and settle time (see `rests.rs`), then one line per
//! pinned speaking pose and settle time (see `speech.rs`), then one line
//! per model with what it takes from its drawing besides its shape (see
//! `../shared/drawn.rs`).
//! Each robot's triangle count and texture bytes go to standard error.
//! `--write` runs the coverage search and writes the pins to
//! `vectors/robots-3d/digests.tsv`, `vectors/robots-3d/poses.tsv`,
//! `vectors/robots-3d/cameras.tsv`, `vectors/robots-3d/rests.tsv`,
//! `vectors/robots-3d/speech.tsv` and `vectors/robots-3d/drawn.tsv`, the
//! only way those files are written.
//! `--check` exits non-zero unless the output equals the committed pins.

mod cases;
#[path = "../shared/drawn.rs"]
mod drawn;
mod rests;
mod scripts;
mod speech;

use std::process::ExitCode;
use std::{env, fs};

use avatar_3d::model::BuildOptions;
use avatar_3d::robot::build_with;

/// What `--help` prints: the usage and every option, one per line.
const HELP: &str = "\
usage: robot_pins [--write | --check]

With no option, prints the pins of the 3D small robots' rest meshes, poses and stage cameras.

options:
  --write     run the coverage search and write the pins to the files under vectors/robots-3d/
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
            "robot_pins: unexpected argument {extra:?}; give at most one of --write or --check"
        );
        return ExitCode::FAILURE;
    }
    let mode = args.first().cloned().unwrap_or_default();
    let count = match mode.as_str() {
        "--write" => match cases::coverage_search(cases::COVERAGE_SEED, cases::COVERAGE_LIMIT) {
            Ok(count) => count,
            Err(message) => {
                eprintln!("robot_pins: {message}");
                return ExitCode::FAILURE;
            }
        },
        "" | "--check" => cases::committed_prefix(),
        other => {
            eprintln!("robot_pins: unknown argument {other:?}; use --write or --check");
            return ExitCode::FAILURE;
        }
    };
    let lines = cases::pin_lines(count);
    let poses = scripts::pose_lines();
    let cameras = cases::camera_lines(count);
    let rest_pins = rests::rest_lines();
    let speech_pins = speech::speech_lines();
    let drawn_models = cases::drawn_models(count);
    let drawn_lines = drawn::lines(drawn_models.iter().map(|(label, m)| (label.as_str(), m)));
    for line in lines
        .iter()
        .chain(&poses)
        .chain(&cameras)
        .chain(&rest_pins)
        .chain(&speech_pins)
        .chain(&drawn_lines)
    {
        println!("{line}");
    }
    for (label, genome) in cases::cases(count) {
        let robot = build_with(&genome, BuildOptions::untextured());
        eprintln!(
            "{label}\ttriangles {}\ttextures {}\ttexture bytes {}",
            robot.triangle_count(),
            robot.textures.len(),
            robot.texture_bytes()
        );
    }
    match mode.as_str() {
        "--write" => {
            let drawn_header = drawn::header(cases::DRAWN, "robot_pins");
            for (file, header, lines) in [
                (cases::PINS, cases::HEADER, &lines),
                (scripts::POSE_PINS, scripts::POSE_HEADER, &poses),
                (cases::CAMERA_PINS, cases::CAMERA_HEADER, &cameras),
                (rests::REST_PINS, rests::REST_HEADER, &rest_pins),
                (speech::SPEECH_PINS, speech::SPEECH_HEADER, &speech_pins),
                (cases::DRAWN_PINS, &drawn_header, &drawn_lines),
            ] {
                let path = cases::vectors().join(file);
                fs::create_dir_all(path.parent().expect("the pins file has a directory"))
                    .expect("create vectors/robots-3d");
                let text = format!("{header}\n{}\n", lines.join("\n"));
                fs::write(&path, text).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
                eprintln!("robot_pins: wrote {}", path.display());
            }
        }
        "--check"
            if lines != cases::committed()
                || poses != scripts::committed_poses()
                || cameras != cases::committed_cameras()
                || rest_pins != rests::committed_rests()
                || speech_pins != speech::committed_speech()
                || drawn_lines != cases::committed_drawn() =>
        {
            eprintln!("robot_pins: the digests differ from the committed pins");
            return ExitCode::FAILURE;
        }
        _ => {}
    }
    ExitCode::SUCCESS
}
