//! Films of the stage drawing its creatures, rendered offscreen and encoded
//! to H.264 MP4 with the `ffmpeg` found on `PATH`. It opens no window.
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d-stage --example films -- DIR [--only NAMES]
//! ```
//!
//! It writes into `DIR`:
//!
//! - `mixed-plaza.mp4`, 1600 × 1000 at scale 1, [`LENGTH`] seconds: the
//!   mixed cast of 42 of all six types (seven each of Sprouts, Knitted
//!   toys, Wild++ creatures, Pixel critters, Wild creatures and small
//!   robots; see `shared/cast.rs`) in the plaza; all neutral, creature `i`
//!   playing a reaction at 0.5 + 0.12 `i` + 4 `k` seconds, the `k`-th after
//!   its own place in [`REACTIONS`], as the `numbers` example's plazas do.
//! - one film of one creature of each type alone, 576 px square at scale 2
//!   (the stage's 288-point view of one creature alone), [`LENGTH`]
//!   seconds, neutral, playing each reaction of [`REACTIONS`] in turn, the
//!   first after [`SOLO_FIRST`] seconds and each next [`SOLO_GAP`] seconds
//!   later: `sprouts-reacting.mp4`, the Sprout of probe genome
//!   [`SOLO_SPROUT`] at version 1; `knitted-toys-reacting.mp4`, the Knitted
//!   toy of probe genome [`SOLO_KNITTED_TOY`] at version 1;
//!   `wild-plus-reacting.mp4`, the Wild++ creature of probe genome
//!   [`SOLO_WILD_PLUS`] at version 1; `pixel-critters-reacting.mp4`, the
//!   Pixel critter of probe genome [`SOLO_PIXEL_CRITTER`] at version 1;
//!   `wild-reacting.mp4`, the Wild creature of probe genome [`SOLO_WILD`] at
//!   version 3; and `robot-reacting.mp4`, the small robot of probe genome
//!   [`SOLO_ROBOT`]. Options pick other probe genomes.
//!
//! `--only` films only the named films, given as a comma-separated list of
//! their names without `.mp4`.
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

/// The mixed cast of all six creature types.
#[path = "shared/cast.rs"]
mod cast;

/// How to run it.
const USAGE: &str = "usage: films DIR [--only NAMES] [--probe N] [--sprout N] [--knitted-toy N] \
     [--wild-plus N] [--pixel-critter N] [--robot N]";
/// What `--help` prints after the usage: every argument and option, one per
/// line.
const OPTIONS: &str = "\
arguments:
  DIR                where to write the films and their reaction timings
options:
  --only NAMES       film only these, a comma-separated list of mixed-plaza,
                     sprouts-reacting, knitted-toys-reacting,
                     wild-plus-reacting, pixel-critters-reacting,
                     wild-reacting and robot-reacting (default all)
  --probe N          the probe genome of the Wild creature filmed alone (default 1)
  --sprout N         the probe genome of the Sprout filmed alone (default 0)
  --knitted-toy N    the probe genome of the Knitted toy filmed alone (default 2)
  --wild-plus N      the probe genome of the Wild++ creature filmed alone (default 0)
  --pixel-critter N  the probe genome of the Pixel critter filmed alone (default 1)
  --robot N          the probe genome of the small robot filmed alone (default 100)
  -h, --help         print this help and exit";

/// Frames a second, of the video and of stage time.
const FPS: u32 = 30;
/// Each film's length in seconds.
const LENGTH: f64 = 20.0;
/// The plaza's frame, in device pixels, at scale 1.
const PLAZA_SIZE: (u32, u32) = (1600, 1000);
/// The single creature's frame: points square, and device pixels per point.
const SOLO_POINTS: u32 = 288;
const SOLO_SCALE: f64 = 2.0;
/// The creatures filmed alone unless an option says otherwise, each a probe
/// genome's seed. The Wild creature of probe genome 1 has welded side arms
/// to react with; the Wild++ creature of probe genome 0 a side limb and the
/// Pixel critter of probe genome 1 an arm, on the side facing the camera,
/// the first hand each type's priority picks. The Sprout of probe genome 0
/// and the Knitted toy of probe genome 2, the first probe genomes whose
/// creature has an arm on each side, gesture with the arm on the side
/// facing the camera. The small robot of probe genome 100 is the mixed
/// cast's first robot.
const SOLO_WILD: u64 = 1;
const SOLO_SPROUT: u64 = 0;
const SOLO_KNITTED_TOY: u64 = 2;
const SOLO_WILD_PLUS: u64 = 0;
const SOLO_PIXEL_CRITTER: u64 = 1;
const SOLO_ROBOT: u64 = 100;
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

/// The film, named `name`, of the creature of `spec` alone.
fn reacting(name: &'static str, spec: CreatureSpec) -> Film {
    let key = spec.key.clone();
    let reactions = (0..REACTIONS.len())
        .map(|k| (SOLO_FIRST + SOLO_GAP * k as f64, k))
        .collect();
    let px = (f64::from(SOLO_POINTS) * SOLO_SCALE).round() as u32;
    Film {
        name,
        specs: vec![spec],
        view: StageView::Stage { key },
        width: px,
        height: px,
        scale: SOLO_SCALE,
        reactions: vec![reactions],
    }
}

/// Every film, in the order they are filmed, with the creatures `args`
/// names filmed alone.
fn films(args: &Args) -> Vec<Film> {
    let probe = |seed: u64| probe_genome(seed).to_vec();
    vec![
        mixed_plaza(),
        reacting(
            "sprouts-reacting",
            CreatureSpec::sprout(format!("s{}", args.sprout), probe(args.sprout), 1),
        ),
        reacting(
            "knitted-toys-reacting",
            CreatureSpec::knitted_toy(format!("t{}", args.knitted_toy), probe(args.knitted_toy), 1),
        ),
        reacting(
            "wild-plus-reacting",
            CreatureSpec::wild_plus(format!("p{}", args.wild_plus), probe(args.wild_plus), 1),
        ),
        reacting(
            "pixel-critters-reacting",
            CreatureSpec::pixel_critter(
                format!("c{}", args.pixel_critter),
                probe(args.pixel_critter),
                1,
            ),
        ),
        reacting(
            "wild-reacting",
            CreatureSpec::wild(
                format!("w{}", args.wild),
                probe(args.wild),
                cast::WILD_VERSION,
            ),
        ),
        reacting(
            "robot-reacting",
            CreatureSpec::small_robot(format!("r{}", args.robot), probe(args.robot)),
        ),
    ]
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

/// What the command line asks for.
struct Args {
    /// Where to write the films.
    out: PathBuf,
    /// The names of the films to film; `None` for every film.
    only: Option<Vec<String>>,
    /// The probe genomes of the creatures filmed alone.
    wild: u64,
    sprout: u64,
    knitted_toy: u64,
    wild_plus: u64,
    pixel_critter: u64,
    robot: u64,
}

/// The command line's output folder, films and probe genomes.
fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let out = args.next().ok_or("no output folder")?;
    // An option where the folder belongs is refused, not made a folder.
    if out.starts_with('-') {
        return Err(format!("unknown argument {out}"));
    }
    let mut parsed = Args {
        out: PathBuf::from(out),
        only: None,
        wild: SOLO_WILD,
        sprout: SOLO_SPROUT,
        knitted_toy: SOLO_KNITTED_TOY,
        wild_plus: SOLO_WILD_PLUS,
        pixel_critter: SOLO_PIXEL_CRITTER,
        robot: SOLO_ROBOT,
    };
    while let Some(arg) = args.next() {
        let seed = match arg.as_str() {
            "--only" => {
                let names = args.next().ok_or("--only needs film names")?;
                parsed.only = Some(names.split(',').map(str::to_owned).collect());
                continue;
            }
            "--probe" => &mut parsed.wild,
            "--sprout" => &mut parsed.sprout,
            "--knitted-toy" => &mut parsed.knitted_toy,
            "--wild-plus" => &mut parsed.wild_plus,
            "--pixel-critter" => &mut parsed.pixel_critter,
            "--robot" => &mut parsed.robot,
            other => return Err(format!("unknown argument {other}")),
        };
        let n = args.next().ok_or(format!("{arg} needs a seed"))?;
        *seed = n.parse().map_err(|_| format!("{arg} {n}: not a seed"))?;
    }
    Ok(parsed)
}

/// The films `args` asks for, in order; an error naming any film asked for
/// that does not exist.
fn chosen(args: &Args) -> Result<Vec<Film>, String> {
    let all = films(args);
    let Some(only) = &args.only else {
        return Ok(all);
    };
    if let Some(unknown) = only
        .iter()
        .find(|n| all.iter().all(|f| f.name != n.as_str()))
    {
        return Err(format!("--only {unknown}: no such film"));
    }
    Ok(all
        .into_iter()
        .filter(|f| only.iter().any(|n| n == f.name))
        .collect())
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
    let (args, films) = match parse(std::env::args().skip(1))
        .and_then(|args| chosen(&args).map(|films| (args, films)))
    {
        Ok(chosen) => chosen,
        Err(e) => {
            eprintln!("films: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let out = &args.out;
    let result = fs::create_dir_all(out)
        .map_err(|e| format!("{}: {e}", out.display()))
        .and_then(|()| films.iter().try_for_each(|film| record(film, out)));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("films: {e}");
            ExitCode::from(1)
        }
    }
}
