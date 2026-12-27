//! Dump the planes before the renderer snaps them to canvas coordinates.
//!
//! `cargo run -p cortexkit-avatar-folded-paper --example planes -- GENOME.hex ...`

mod support;

use std::{
    env,
    io::{self, Write},
    path::Path,
};

use avatar_folded_paper::{colour::Palette, scene::scene, tone::Scale, MOODS};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths: Vec<_> = env::args_os().skip(1).collect();
    if paths.is_empty() {
        return Err("usage: planes GENOME.hex ...".into());
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(out, "[")?;
    for (i, path) in paths.iter().enumerate() {
        let path = Path::new(path);
        let genome = support::genome(path)?;
        let palette = Palette::of_genome(&genome);
        if i > 0 {
            writeln!(out, ",")?;
        }
        let file = serde_json::to_string(&path.to_string_lossy())?;
        write!(out, "  {{\"file\":{file},\"moods\":{{")?;
        for (j, (name, mood)) in MOODS.into_iter().enumerate() {
            if j > 0 {
                write!(out, ",")?;
            }
            write!(out, "\n    \"{name}\":[")?;
            for (k, plane) in scene(&genome, mood, &palette).iter().enumerate() {
                if k > 0 {
                    write!(out, ",")?;
                }
                let scale = match plane.tone.scale {
                    Scale::Fur => "f",
                    Scale::Mark => "m",
                    Scale::Pale => "p",
                    Scale::Beak => "b",
                    Scale::Ink => "k",
                    Scale::Light => "w",
                    Scale::Blush => "t",
                };
                write!(
                    out,
                    "{{\"scale\":\"{scale}\",\"step\":{},\"points\":[",
                    plane.tone.step
                )?;
                for (n, [x, y]) in plane.points.iter().enumerate() {
                    if n > 0 {
                        write!(out, ",")?;
                    }
                    write!(out, "[{x:.6},{y:.6}]")?;
                }
                write!(out, "]}}")?;
            }
            write!(out, "]")?;
        }
        write!(out, "\n  }}}}")?;
    }
    writeln!(out, "\n]")?;
    out.flush()?;
    Ok(())
}
