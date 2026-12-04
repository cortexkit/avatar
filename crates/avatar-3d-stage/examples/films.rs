//! Films of the stage drawing Wild creatures, rendered offscreen and encoded
//! to H.264 MP4 with the `ffmpeg` found on `PATH`. It opens no window.
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d-stage --example films -- DIR [--probe N]
//! ```
//!
//! It writes into `DIR`:
//!
//! - `mixed-plaza.mp4`, 1600 × 1000 at scale 1, [`LENGTH`] seconds: the
//!   mixed cast of 42, Wild creatures (`creature.wild` version 3) of probe
//!   genomes 0 to 20 and small robots of probe genomes 100 to 120,
//!   alternating, in the plaza; all neutral, creature `i` playing a
//!   reaction at 0.5 + 0.12 `i` + 4 `k` seconds, the `k`-th after its own
//!   place in [`REACTIONS`], as the `numbers` example's plazas do.
//! - `wild-reacting.mp4`, 576 px square at scale 2 (the stage's 288-point
//!   view of one creature alone), [`LENGTH`] seconds: the Wild creature of
//!   probe genome [`SOLO_PROBE`] (or `--probe N`) at version 3, neutral,
//!   playing each reaction of [`REACTIONS`] in turn, the first after
//!   [`SOLO_FIRST`] seconds and each next [`SOLO_GAP`] seconds later.
//!
//! Beside each video, a TSV of the same name lists when each reaction was
//! sent, in seconds from the film's start.
//!
//! Each film is drawn by a stage of its own over an opaque background,
//! reading frames back and building inline, so every run draws the same
//! frames on one device. Frames are 1/[`FPS`] s of stage time apart. The
//! film starts with the first frame on which every creature has been
//! drawn; the frames before it are not filmed. Each frame read back goes to
//! ffmpeg as raw RGBA, whose sRGB colours it converts with the BT.709
//! matrix, tagging the stream BT.709 so players decode the colours the
//! frames hold.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};

use avatar_3d::motion::REACTIONS;
use avatar_3d_stage::{
    Alpha, Background, BuildMode, CreatureSpec, Event, Stage, StageOptions, StageView, WgpuRenderer,
};
use avatar_small_robots::Rgb;
use avatar_svg::wild::probe_genome;

/// The mixed cast of Wild creatures and small robots.
#[path = "shared/cast.rs"]
mod cast;

/// How to run it.
const USAGE: &str = "usage: films DIR [--probe N]";
/// What `--help` prints after the usage: every argument and option, one per
/// line.
const OPTIONS: &str = "\
arguments:
  DIR         where to write the two films and their reaction timings
options:
  --probe N   the probe genome of the Wild creature filmed alone (default 1)
  -h, --help  print this help and exit";

/// Frames a second, of the video and of stage time.
const FPS: u32 = 30;
/// Each film's length in seconds.
const LENGTH: f64 = 20.0;
/// The plaza's frame, in device pixels, at scale 1.
const PLAZA_SIZE: (u32, u32) = (1600, 1000);
/// The single creature's frame: points square, and device pixels per point.
const SOLO_POINTS: u32 = 288;
const SOLO_SCALE: f64 = 2.0;
/// The Wild creature filmed alone unless `--probe` says otherwise: probe
/// genome 1, whose welded side arms give it hands to react with.
const SOLO_PROBE: u64 = 1;
/// Seconds of the single creature's film before its first reaction, and
/// between the starts of its reactions.
const SOLO_FIRST: f64 = 1.0;
const SOLO_GAP: f64 = 3.8;
/// Behind every frame, as in the `live` and `workload` examples.
const BACKGROUND: Rgb = Rgb {
    r: 0xf2,
    g: 0xf3,
    b: 0xf5,
};
/// Render calls the creatures may take to be drawn.
const MAX_READY_CALLS: u32 = 2000;

/// A reaction a film sends, for its TSV.
struct Cue {
    /// Seconds from the film's start.
    time: f64,
    key: String,
    reaction: &'static str,
}

/// One film: what it shows, how it is framed, and when each creature
/// reacts.
struct Film {
    name: &'static str,
    specs: Vec<CreatureSpec>,
    view: StageView,
    /// The frame in device pixels, and device pixels per point.
    width: u32,
    height: u32,
    scale: f64,
    /// For each creature in cast order, the seconds from the film's start
    /// at which it plays each reaction, in order.
    reactions: Vec<Vec<(f64, usize)>>,
}

/// The mixed plaza's film.
fn mixed_plaza() -> Film {
    let specs = cast::mixed_cast();
    let reactions = (0..specs.len())
        .map(|i| {
            (0_u32..)
                .map(|k| (0.5 + 0.12 * i as f64 + 4.0 * f64::from(k), i + k as usize))
                .take_while(|(t, _)| *t < LENGTH)
                .collect()
        })
        .collect();
    let (width, height) = PLAZA_SIZE;
    Film {
        name: "mixed-plaza",
        specs,
        view: StageView::Plaza,
        width,
        height,
        scale: 1.0,
        reactions,
    }
}

/// The film of the Wild creature of probe genome `probe` alone.
fn wild_reacting(probe: u64) -> Film {
    let key = format!("w{probe}");
    let spec = CreatureSpec::wild(
        key.clone(),
        probe_genome(probe).to_vec(),
        cast::WILD_VERSION,
    );
    let reactions = (0..REACTIONS.len())
        .map(|k| (SOLO_FIRST + SOLO_GAP * k as f64, k))
        .collect();
    let px = (f64::from(SOLO_POINTS) * SOLO_SCALE).round() as u32;
    Film {
        name: "wild-reacting",
        specs: vec![spec],
        view: StageView::Stage { key },
        width: px,
        height: px,
        scale: SOLO_SCALE,
        reactions: vec![reactions],
    }
}

/// An ffmpeg encoding raw RGBA frames of `width` × `height` from its
/// standard input to `video`.
fn encoder(width: u32, height: u32, video: &Path) -> Result<Child, String> {
    Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
        .arg(format!("{width}x{height}"))
        .arg("-framerate")
        .arg(FPS.to_string())
        .args(["-i", "-"])
        .args([
            "-vf",
            "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-crf",
            "18",
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-movflags",
            "+faststart",
        ])
        .arg(video)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("films needs ffmpeg with libx264 on PATH: {e}"))
}

/// Draws `film` and writes its video and TSV into `out`.
fn record(film: &Film, out: &Path) -> Result<(), String> {
    let renderer = WgpuRenderer::offscreen(Background::Opaque(BACKGROUND), Alpha::Straight)
        .map_err(|e| e.to_string())?;
    let adapter = renderer.adapter().clone();
    let options = StageOptions {
        build: BuildMode::Inline,
        build_threads: 1,
    };
    let stage = Stage::new(renderer, film.width, film.height, film.scale, options)
        .map_err(|e| e.to_string())?;
    stage.set_view(film.view.clone());
    stage.set_creatures(&film.specs);

    let step = 1.0 / f64::from(FPS);
    let mut t = 0.0;
    let mut waiting: Vec<&str> = film.specs.iter().map(|s| s.key.as_str()).collect();
    let mut calls = 0;
    while !waiting.is_empty() {
        calls += 1;
        if calls > MAX_READY_CALLS {
            return Err(format!("{}: {waiting:?} not drawn", film.name));
        }
        t += step;
        stage.render_to_image(t).map_err(|e| e.to_string())?;
        for event in stage.events() {
            match event {
                Event::Ready { key, .. } => waiting.retain(|k| *k != key),
                Event::Skipped { key, reason, .. } => {
                    return Err(format!("{key} was skipped: {reason:?}"))
                }
                _ => {}
            }
        }
    }

    let video = out.join(format!("{}.mp4", film.name));
    let mut ffmpeg = encoder(film.width, film.height, &video)?;
    let mut input = ffmpeg.stdin.take().ok_or("ffmpeg's standard input")?;
    let mut cues = Vec::new();
    let mut next = vec![0; film.specs.len()];
    let frames = (LENGTH * f64::from(FPS)).round() as u32;
    for frame in 0..frames {
        // The film's own time of this frame; its first frame is the one
        // after every creature was drawn.
        let at = f64::from(frame) * step;
        for (i, spec) in film.specs.iter().enumerate() {
            while let Some(&(due, r)) = film.reactions[i].get(next[i]) {
                if due > at {
                    break;
                }
                let reaction = REACTIONS[r % REACTIONS.len()];
                stage.play(&spec.key, reaction);
                cues.push(Cue {
                    time: at,
                    key: spec.key.clone(),
                    reaction: reaction.name(),
                });
                next[i] += 1;
            }
        }
        t += step;
        let image = stage
            .render_to_image(t)
            .map_err(|e| format!("{} frame {frame}: {e}", film.name))?;
        input
            .write_all(&image.pixels)
            .map_err(|e| format!("write to ffmpeg: {e}"))?;
    }
    drop(input);
    let status = ffmpeg.wait().map_err(|e| format!("ffmpeg: {e}"))?;
    if !status.success() {
        return Err(format!(
            "ffmpeg could not encode {} ({status})",
            video.display()
        ));
    }

    let mut tsv = String::from("time_s\tkey\treaction\n");
    for c in &cues {
        tsv.push_str(&format!("{:.3}\t{}\t{}\n", c.time, c.key, c.reaction));
    }
    let path = out.join(format!("{}.tsv", film.name));
    fs::write(&path, tsv).map_err(|e| format!("{}: {e}", path.display()))?;
    println!(
        "films: wrote {} ({frames} frames, {LENGTH} s, {} creatures, {} reactions) on {} ({:?})",
        video.display(),
        film.specs.len(),
        cues.len(),
        adapter.name,
        adapter.backend
    );
    Ok(())
}

/// The output folder and the probe genome to film alone.
fn parse(mut args: impl Iterator<Item = String>) -> Result<(PathBuf, u64), String> {
    let out = args.next().ok_or("no output folder")?;
    // An option where the folder belongs is refused, not made a folder.
    if out.starts_with('-') {
        return Err(format!("unknown argument {out}"));
    }
    let out = PathBuf::from(out);
    let mut probe = SOLO_PROBE;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--probe" => {
                let n = args.next().ok_or("--probe needs a seed")?;
                probe = n.parse().map_err(|_| format!("--probe {n}: not a seed"))?;
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok((out, probe))
}

fn main() -> ExitCode {
    // Help wins wherever it appears, even where a flag expects its value.
    if std::env::args()
        .skip(1)
        .any(|arg| arg == "--help" || arg == "-h")
    {
        println!("{USAGE}\n\n{OPTIONS}");
        return ExitCode::SUCCESS;
    }
    let (out, probe) = match parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(e) => {
            eprintln!("films: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = fs::create_dir_all(&out)
        .map_err(|e| format!("{}: {e}", out.display()))
        .and_then(|()| record(&mixed_plaza(), &out))
        .and_then(|()| record(&wild_reacting(probe), &out));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("films: {e}");
            ExitCode::from(1)
        }
    }
}
