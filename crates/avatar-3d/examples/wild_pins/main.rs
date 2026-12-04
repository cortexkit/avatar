//! Prints the labelled SHA-256 digests of the Wild creatures' 3D meshes.
//!
//! ```text
//! cargo run -p cortexkit-avatar-3d --example wild_pins [-- --write | --check]
//! ```
//!
//! Standard output is the pins files' content without their comments: for
//! now the meshes file, its grid cell first and then one `label<TAB>sha256`
//! line per inflated body and limb tube (see `meshes.rs`). Each mesh's
//! triangle count goes to standard error. `--write` writes the pins to
//! `vectors/wild-3d/meshes.tsv`, the only way that file is written.
//! `--check` exits non-zero unless the output equals the committed pins.

mod meshes;

/// The mesh module under the path the shared files name it by, which in
/// the library's own tests is `crate::mesh`.
mod mesh {
    pub use avatar_3d::mesh::*;
}

use std::process::ExitCode;
use std::{env, fs};

fn main() -> ExitCode {
    let mode = env::args().nth(1).unwrap_or_default();
    if !matches!(mode.as_str(), "" | "--write" | "--check") {
        eprintln!("wild_pins: unknown argument {mode:?}; use --write or --check");
        return ExitCode::FAILURE;
    }
    let lines = meshes::pin_lines();
    for line in &lines {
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
            let path = meshes::vectors().join(meshes::MESH_PINS);
            fs::create_dir_all(path.parent().expect("the pins file has a directory"))
                .expect("create vectors/wild-3d");
            let text = format!("{}\n{}\n", meshes::MESH_HEADER, lines.join("\n"));
            fs::write(&path, text).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
            eprintln!("wild_pins: wrote {}", path.display());
        }
        "--check" if lines != meshes::committed() => {
            eprintln!("wild_pins: the digests differ from the committed pins");
            return ExitCode::FAILURE;
        }
        _ => {}
    }
    ExitCode::SUCCESS
}
