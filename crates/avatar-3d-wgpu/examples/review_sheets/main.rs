//! Draws the review sheets of the 3D small robots to PNG, each with a TSV
//! of the same name that lists every cell's seed, genome, mood, view,
//! reaction and time.
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --out DIR [--only random,random-509,moods,reactions,views,plaza]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --small-robots-4 DIR [--seed S] [--only random-three-quarter,random-side,
//!                                             random-back,lopsided,lopsided-side,
//!                                             moods,reactions,beside-2d-and-3,
//!                                             close-N,close-lopsided-N]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --pixel-critters-4 DIR [--seed S] [--only random-front,random-three-quarter,
//!                                               random-side,random-back,lopsided-front,
//!                                               lopsided-three-quarter,lopsided-side,
//!                                               lopsided-back,moods,mood-strips,reactions,
//!                                               beside-2d-and-3,close-N,close-lopsided-N]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --wild-6 DIR [--seed S] [--only random-three-quarter,random-side,random-back,
//!                                     lopsided,lopsided-side,lopsided-back,moods,
//!                                     reactions,beside-2d-and-5,beside-lopsided,
//!                                     close-N,close-lopsided-N,close-probe-N]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --wild-plus-4 DIR [--seed S] [--only random-three-quarter,random-side,random-back,
//!                                          lopsided,lopsided-side,lopsided-back,moods,
//!                                          reactions,beside-2d-and-3,beside-lopsided,
//!                                          close-N,close-lopsided-N,close-probe-N,
//!                                          close-probe-lopsided-N]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --sprouts-4 DIR [--seed S] [--only random-three-quarter,random-side,random-back,
//!                                        lopsided,lopsided-side,lopsided-back,moods,
//!                                        reactions,beside-2d-and-3,beside-lopsided,
//!                                        close-N,close-lopsided-N,close-probe-N]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --knitted-toys-4 DIR [--seed S] [--only random-three-quarter,random-side,
//!                                             random-back,lopsided,lopsided-side,
//!                                             lopsided-back,moods,reactions,
//!                                             beside-2d-and-3,beside-lopsided,close-N,
//!                                             close-lopsided-N,close-probe-N]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- --numbers
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- --knit-plaza
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --film DIR [--only stage,variety,plaza]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --desk DIR [--only side,three-quarter,film]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --wild DIR [--only wild-random-a,wild-random-b,wild-dark,wild-moods,wild-faces,
//!                        wild-talking,wild-forehead,wild-hide,wild-exceptions,
//!                        wild-strips,wild-depth-floor,wild-thickened]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --wild-plus DIR [--only wild-plus-random-a,wild-plus-random-b,wild-plus-moods,
//!                             wild-plus-shifted,wild-plus-strips]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --pixel-critters DIR [--only pixel-critters-random-a,pixel-critters-random-b,
//!                                  pixel-critters-moods,pixel-critters-fixtures,
//!                                  pixel-critters-caps,pixel-critters-close-up,
//!                                  pixel-critters-anatomy,pixel-critters-strips]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --sprouts DIR [--only sprouts-random-a,sprouts-random-b,sprouts-corpus,
//!                           sprouts-moods,sprouts-coat,sprouts-rosette,
//!                           sprouts-taproot,sprouts-pod,sprouts-rosette-moods,
//!                           sprouts-blooms,sprouts-strips,sprouts-close-probe-3,
//!                           sprouts-close-probe-44,sprouts-close-worst]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --knitted-toys DIR [--only knitted-random-a,knitted-random-b,knitted-corpus,
//!                                knitted-2d,knitted-moods,knitted-faces,
//!                                knitted-stacked,knitted-close,knitted-probe-3,
//!                                knitted-strips]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --blocked DIR [--only blocked-small-robots,blocked-wild,blocked-wild-plus,
//!                           blocked-pixel-critters,blocked-sprouts,blocked-knitted-toys,
//!                           blocked-sprouts-daisies]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --picture-fit DIR [--only picture-fit-small-robots,picture-fit-wild,
//!                               picture-fit-wild-plus,picture-fit-pixel-critters,
//!                               picture-fit-sprouts,picture-fit-knitted-toys,
//!                               picture-fit-robot-colours]
//! cargo run --release -p cortexkit-avatar-3d-wgpu --example review_sheets -- \
//!     --picture-pitch DIR [--only picture-pitch-small-robots,picture-pitch-wild,
//!                                 picture-pitch-wild-plus,picture-pitch-pixel-critters,
//!                                 picture-pitch-sprouts,picture-pitch-knitted-toys]
//! ```
//!
//! With `--numbers` it draws no sheet and prints the first numbers of the
//! stage and the plaza instead: frame times, build and upload times and
//! memory (see the `numbers` module). With `--knit-plaza` it draws no
//! sheet and prints the GPU frame time of a plaza of 42 robots and of the
//! same plaza with the robots knitted, the knit finish's cost (see the
//! `knit_plaza` module). With `--film` it draws no sheet and
//! films the robots moving instead, to MP4 videos encoded with the
//! `ffmpeg` found on `PATH` (see the `film` module). With `--desk` it
//! draws the robots typing at workstations fitted to them in two sheets,
//! one seen from the side and one from a three-quarter view, and a film
//! (see the `desk` module). With `--small-robots-4` it draws version 4 of
//! the robots, whose parts grow from the genome, on their own and beside
//! their 2D drawings and version 3 (see the `grown_robots` module); the
//! other robots' sheets show version 1, and with `--wild-6` it does the
//! same for version 6 of the Wild creatures and version 5 (see the
//! `grown_wild` module). With `--wild` it draws the 3D Wild creatures'
//! sheets instead (see the `wild` module), with `--wild-plus` the 3D
//! Wild++ creatures' (see the `wild_plus` module), with `--wild-plus-4`
//! version 4 of them, whose parts grow from the genome (see the
//! `grown_wild_plus` module), with
//! `--pixel-critters` the 3D Pixel critters' (see the `pixel_critters`
//! module) and with `--pixel-critters-4` version 4 of them, whose parts
//! grow from the genome (see the `grown_critters` module), with `--sprouts`
//! the 3D Sprouts' (see the `sprouts` module), with `--sprouts-4` version 4
//! of them (see the `grown_sprouts` module), with `--knitted-toys` the 3D
//! Knitted toys' (see the `knitted_toys` module), with `--knitted-toys-4`
//! version 4 of them (see the `grown_toys` module), with `--blocked` each
//! type in the Blocked mood before and
//! after the version that draws it as worried waiting rather than anger
//! (see the `blocked` module), and with `--picture-fit` each type fitted to
//! its own 2D picture, as the stage fits a creature shown alone to the
//! square its picture sits in (see the `picture_fit` module), and with
//! `--picture-pitch` each type fitted to its picture in a phone's view at
//! several camera pitches, showing where its face lands against the
//! drawing's face (see the `picture_pitch` module), and with `--border`
//! each type with the border and the ground shadow of its drawing (see the
//! `border` module).
//!
//! The sheets:
//!
//! - `random` and `random-509`: sixteen robots each, genomes 0 to 15 of
//!   the two [`RANDOM_SEEDS`], neutral,
//!   from the stage's three-quarter view;
//! - `moods`: the stated robot, genome [`STATED`] of its seed, in the seven
//!   moods in `MOODS` order;
//! - `reactions`: a film strip per reaction, one row each in `REACTIONS`
//!   order, the stated robot neutral, with frames at a quarter, a half and
//!   all of the way to the reaction's peak, then a quarter, a half and
//!   three quarters of the way from the peak to the end;
//! - `views`: the stated robot neutral from the three-quarter, front, side
//!   and back views, all at the stage camera's distance;
//! - `plaza`: 33 robots, genomes 0 to 32 of [`PLAZA_SEED`], neutral,
//!   placed by `avatar_3d_wgpu::plaza::layout` in staggered rows so no robot
//!   covers another's face and no label touches another label or robot,
//!   labelled "01" to "33" at their `headTop` anchors.
//!
//! Genome `g` of seed `s` is derived as the `random_sheet` example derives
//! it. Every frame is posed with the idle layer off, so a still shows the
//! posture and the face exactly, never a passing blink or glance.
//! Single-robot frames are 288 px square.

mod blocked;
mod border;
mod desk;
mod film;
mod grown_critters;
mod grown_robots;
mod grown_sprouts;
mod grown_toys;
mod grown_wild;
mod grown_wild_plus;
mod knit_plaza;
mod knitted_toys;
mod numbers;
mod picture_fit;
mod picture_pitch;
mod pixel_critters;
#[path = "../shared/robots.rs"]
mod robots;
mod sheet;
mod sprouts;
mod strips;
mod wild;
mod wild_plus;

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use avatar_3d::model::Model;
use avatar_3d::motion::{Actor, Pose, REACTIONS};
use avatar_3d::robot::build;
use avatar_3d_wgpu::plaza::Plaza;
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Image, Item, Renderer, Scene};
use avatar_small_robots::{mood_name, Mood, MOODS};
use robots::{genome, place_plaza, BACKGROUND, PLAZA_ROBOTS, PLAZA_SEED, PLAZA_SIZE, STATED};
use sheet::Sheet;

/// The seeds of the sixteen random robots: the main sheet and a second
/// one, so a fix is seen on robots it was not tuned on.
const RANDOM_SEEDS: [u64; 2] = [501, 509];
/// The edge of a single-robot frame.
const FRAME: u32 = 288;
/// How to run it.
const USAGE: &str = "\
usage: review_sheets --out DIR [--only random,random-509,moods,reactions,views,plaza]
       review_sheets --small-robots-4 DIR [--seed S] [--only random-three-quarter,...]
       review_sheets --wild-6 DIR [--seed S] [--only random-three-quarter,...]
       review_sheets --wild-plus-4 DIR [--seed S] [--only random-three-quarter,...]
       review_sheets --numbers
       review_sheets --knit-plaza
       review_sheets --film DIR [--only stage,variety,plaza]
       review_sheets --desk DIR [--only side,three-quarter,film]
       review_sheets --wild DIR [--only wild-random-a,...]
       review_sheets --wild-plus DIR [--only wild-plus-random-a,...]
       review_sheets --pixel-critters DIR [--only pixel-critters-random-a,...]
       review_sheets --pixel-critters-4 DIR [--seed S] [--only random-front,...]
       review_sheets --sprouts DIR [--only sprouts-random-a,...]
       review_sheets --sprouts-4 DIR [--seed S] [--only random-three-quarter,...]
       review_sheets --knitted-toys DIR [--only knitted-random-a,...]
       review_sheets --knitted-toys-4 DIR [--seed S] [--only random-three-quarter,...]
       review_sheets --blocked DIR [--only blocked-wild,...]
       review_sheets --picture-fit DIR [--only picture-fit-small-robots,...]
       review_sheets --picture-pitch DIR [--only picture-pitch-small-robots,...]";
/// What `--help` prints after the usage: every option, one per line.
const OPTIONS: &str = "\
options:
  --out DIR     draw the small robots' review sheets into DIR
  --small-robots-4 DIR
                draw version 4 of the small robots, alone and beside their 2D drawings, into DIR
  --wild-6 DIR  draw version 6 of the Wild creatures, alone and beside their 2D drawings, into DIR
  --wild-plus-4 DIR
                draw version 4 of the Wild++ creatures, alone and beside their 2D drawings, into DIR
  --seed S      draw the creatures of seed S instead (with --small-robots-4, --pixel-critters-4, --sprouts-4,
                --knitted-toys-4, --wild-6 or --wild-plus-4)
  --numbers     draw no sheet; print the first numbers of the stage and the plaza
  --knit-plaza  draw no sheet; print the GPU frame time of 42 robots, plain and knitted
  --film DIR    draw no sheet; film the robots moving into DIR as MP4 videos, encoded with the ffmpeg found on PATH
  --desk DIR    draw the robots typing at workstations into DIR: two sheets and a film
  --wild DIR    draw the 3D Wild creatures' sheets into DIR
  --wild-plus DIR
                draw the 3D Wild++ creatures' sheets into DIR
  --pixel-critters DIR
                draw the 3D Pixel critters' sheets into DIR
  --pixel-critters-4 DIR
                draw version 4 of the 3D Pixel critters, alone and beside their 2D drawings, into DIR
  --sprouts DIR draw the 3D Sprouts' sheets into DIR
  --sprouts-4 DIR
                draw version 4 of the 3D Sprouts, alone and beside their 2D drawings, into DIR
  --knitted-toys DIR
                draw the 3D Knitted toys' sheets into DIR
  --knitted-toys-4 DIR
                draw version 4 of the 3D Knitted toys, alone and beside their 2D drawings, into DIR
  --blocked DIR draw each type in the Blocked mood before and after it waits rather than glares, into DIR
  --picture-fit DIR
                draw each type fitted to its 2D picture, and the robots' paint colours, into DIR
  --picture-pitch DIR
                draw each type fitted to its 2D picture in a phone's view at several pitches, and where its face lands, into DIR
  --only NAMES  draw only the named sheets or films, separated by commas
  -h, --help    print this help and exit";

/// A robot built and uploaded.
struct Built {
    seed: u64,
    index: u64,
    robot: Model,
    gpu: GpuRobot,
}

impl Built {
    fn new(renderer: &Renderer, seed: u64, index: u64) -> Self {
        let robot = build(&genome(seed, index));
        let gpu = renderer.upload(&robot);
        Self {
            seed,
            index,
            robot,
            gpu,
        }
    }

    fn render(&self, renderer: &Renderer, pose: &Pose, view: View) -> Image {
        renderer
            .render(&Scene {
                view,
                width: FRAME,
                height: FRAME,
                background: Background::Opaque(BACKGROUND),
                shadows: true,
                items: &[Item {
                    robot: &self.robot,
                    gpu: &self.gpu,
                    pose,
                    offset: [0.0; 3],
                    knit_detail_px: 0.0,
                }],
            })
            .unwrap_or_else(|e| panic!("render seed {} genome {}: {e}", self.seed, self.index))
    }
}

/// One row of a sheet's TSV.
struct Row {
    cell: String,
    seed: u64,
    index: u64,
    mood: Mood,
    view: &'static str,
    reaction: &'static str,
    time: f64,
}

const TSV_HEADER: &str = "cell\tseed\tgenome\tmood\tview\treaction\ttime_s\tidle";

fn tsv(rows: &[Row]) -> String {
    let mut text = format!("{TSV_HEADER}\n");
    for r in rows {
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{:.4}\toff\n",
            r.cell,
            r.seed,
            r.index,
            mood_name(r.mood),
            r.view,
            r.reaction,
            r.time
        ));
    }
    text
}

/// The stage views: name, azimuth and elevation in degrees.
const VIEWS: [(&str, f64, f64); 4] = [
    ("three-quarter", 11.0, 12.0),
    ("front", 0.0, 4.0),
    ("side", 90.0, 8.0),
    ("back", 180.0, 12.0),
];

fn label(sheet: &mut Sheet, cell: usize, column: u32, row: u32) {
    let (x, y) = Sheet::cell_origin(column, row, FRAME, FRAME);
    sheet.label(&format!("{cell:02}"), i64::from(x) + 2, i64::from(y) + 2, 2);
}

fn random_sheet(renderer: &Renderer, seed: u64) -> (Sheet, Vec<Row>) {
    let mut sheet = Sheet::grid(4, 4, FRAME, FRAME);
    let mut rows = Vec::new();
    for i in 0..16_u32 {
        let b = Built::new(renderer, seed, u64::from(i));
        let pose = Actor::new(&b.robot, Mood::Neutral)
            .without_idle()
            .evaluate(0.0);
        let image = b.render(renderer, &pose, View::from(&b.robot.camera()));
        let (x, y) = Sheet::cell_origin(i % 4, i / 4, FRAME, FRAME);
        sheet.blit(&image, x, y);
        label(&mut sheet, i as usize, i % 4, i / 4);
        rows.push(Row {
            cell: format!("{i:02}"),
            seed: b.seed,
            index: b.index,
            mood: Mood::Neutral,
            view: "three-quarter",
            reaction: "-",
            time: 0.0,
        });
    }
    (sheet, rows)
}

fn moods_sheet(renderer: &Renderer, b: &Built) -> (Sheet, Vec<Row>) {
    let mut sheet = Sheet::grid(MOODS.len() as u32, 1, FRAME, FRAME);
    let mut rows = Vec::new();
    for (i, mood) in MOODS.into_iter().enumerate() {
        let pose = Actor::new(&b.robot, mood).without_idle().evaluate(0.0);
        let image = b.render(renderer, &pose, View::from(&b.robot.camera()));
        let (x, y) = Sheet::cell_origin(i as u32, 0, FRAME, FRAME);
        sheet.blit(&image, x, y);
        label(&mut sheet, i, i as u32, 0);
        rows.push(Row {
            cell: format!("{i:02}"),
            seed: b.seed,
            index: b.index,
            mood,
            view: "three-quarter",
            reaction: "-",
            time: 0.0,
        });
    }
    (sheet, rows)
}

/// A reaction's film-strip times: a quarter, a half and all of the way to
/// the peak, then a quarter, a half and three quarters of the way on to
/// the end.
fn strip_times(peak: f64, end: f64) -> [f64; 6] {
    [
        0.25 * peak,
        0.5 * peak,
        peak,
        peak + 0.25 * (end - peak),
        peak + 0.5 * (end - peak),
        peak + 0.75 * (end - peak),
    ]
}

fn reactions_sheet(renderer: &Renderer, b: &Built) -> (Sheet, Vec<Row>) {
    let mut sheet = Sheet::grid(6, REACTIONS.len() as u32, FRAME, FRAME);
    let mut rows = Vec::new();
    for (r, reaction) in REACTIONS.into_iter().enumerate() {
        let clip = b.robot.motion.reaction(reaction);
        let peak = clip.peak.unwrap_or(0.5 * clip.duration);
        let mut actor = Actor::new(&b.robot, Mood::Neutral).without_idle();
        actor.play(0.0, reaction);
        for (f, t) in strip_times(peak, clip.duration).into_iter().enumerate() {
            let pose = actor.evaluate(t);
            let image = b.render(renderer, &pose, View::from(&b.robot.camera()));
            let (x, y) = Sheet::cell_origin(f as u32, r as u32, FRAME, FRAME);
            sheet.blit(&image, x, y);
            let cell = r * 6 + f;
            label(&mut sheet, cell, f as u32, r as u32);
            rows.push(Row {
                cell: format!("{cell:02}"),
                seed: b.seed,
                index: b.index,
                mood: Mood::Neutral,
                view: "three-quarter",
                reaction: reaction.name(),
                time: t,
            });
        }
    }
    (sheet, rows)
}

fn views_sheet(renderer: &Renderer, b: &Built) -> (Sheet, Vec<Row>) {
    let mut sheet = Sheet::grid(VIEWS.len() as u32, 1, FRAME, FRAME);
    let mut rows = Vec::new();
    let pose = Actor::new(&b.robot, Mood::Neutral)
        .without_idle()
        .evaluate(0.0);
    let stage = View::from(&b.robot.camera());
    for (i, (name, azimuth, elevation)) in VIEWS.into_iter().enumerate() {
        let image = b.render(renderer, &pose, stage.orbit(azimuth, elevation));
        let (x, y) = Sheet::cell_origin(i as u32, 0, FRAME, FRAME);
        sheet.blit(&image, x, y);
        label(&mut sheet, i, i as u32, 0);
        rows.push(Row {
            cell: format!("{i:02}"),
            seed: b.seed,
            index: b.index,
            mood: Mood::Neutral,
            view: name,
            reaction: "-",
            time: 0.0,
        });
    }
    (sheet, rows)
}

/// Labels plaza robot `i` ("01" for the first) centred above `top`, a
/// point in the robot's model space, at the plaza's label size.
fn plaza_label(sheet: &mut Sheet, placed: &Plaza, i: usize, top: [f64; 3]) {
    let text = format!("{:02}", i + 1);
    let o = placed.offsets[i];
    let [x, y] = placed
        .view
        .to_screen(
            [top[0] + o[0], top[1] + o[1], top[2] + o[2]],
            placed.width,
            placed.height,
        )
        .expect("every anchor is in front of the camera");
    let scale = placed.label_scale;
    let (w, h) = Sheet::label_size(&text, scale);
    sheet.label(
        &text,
        x.round() as i64 - i64::from(w / 2),
        y.round() as i64 - i64::from(h),
        scale,
    );
}

fn plaza_sheet(renderer: &Renderer) -> (Sheet, Vec<Row>) {
    let built: Vec<Built> = (0..PLAZA_ROBOTS)
        .map(|i| Built::new(renderer, PLAZA_SEED, i))
        .collect();
    let (prints, placed) = place_plaza(built.iter().map(|b| &b.robot));
    let poses: Vec<Pose> = built
        .iter()
        .map(|b| {
            Actor::new(&b.robot, Mood::Neutral)
                .without_idle()
                .evaluate(0.0)
        })
        .collect();
    let (width, height) = PLAZA_SIZE;
    let items: Vec<Item> = built
        .iter()
        .zip(&poses)
        .zip(&placed.offsets)
        .map(|((b, pose), o)| Item {
            robot: &b.robot,
            gpu: &b.gpu,
            pose,
            offset: *o,
            knit_detail_px: 0.0,
        })
        .collect();
    let image = renderer
        .render(&Scene {
            view: placed.view,
            width,
            height,
            background: Background::Opaque(BACKGROUND),
            shadows: true,
            items: &items,
        })
        .unwrap_or_else(|e| panic!("render the plaza: {e}"));
    let mut sheet = Sheet::of(&image);
    let mut rows = Vec::new();
    for (i, b) in built.iter().enumerate() {
        plaza_label(&mut sheet, &placed, i, prints[i].head_top);
        rows.push(Row {
            cell: format!("{:02}", i + 1),
            seed: b.seed,
            index: b.index,
            mood: Mood::Neutral,
            view: "plaza",
            reaction: "-",
            time: 0.0,
        });
    }
    (sheet, rows)
}

fn main() -> ExitCode {
    let mut out: Option<PathBuf> = None;
    let mut film: Option<PathBuf> = None;
    let mut desk: Option<PathBuf> = None;
    let mut wild_dir: Option<PathBuf> = None;
    let mut wild_plus_dir: Option<PathBuf> = None;
    let mut pixel_critters_dir: Option<PathBuf> = None;
    let mut sprouts_dir: Option<PathBuf> = None;
    let mut knitted_dir: Option<PathBuf> = None;
    let mut picture_fit_dir: Option<PathBuf> = None;
    let mut picture_pitch_dir: Option<PathBuf> = None;
    let mut blocked_dir: Option<PathBuf> = None;
    let mut border_dir: Option<PathBuf> = None;
    let mut grown_dir: Option<PathBuf> = None;
    let mut grown_critters_dir: Option<PathBuf> = None;
    let mut grown_wild_dir: Option<PathBuf> = None;
    let mut grown_wild_plus_dir: Option<PathBuf> = None;
    let mut grown_sprouts_dir: Option<PathBuf> = None;
    let mut grown_toys_dir: Option<PathBuf> = None;
    let mut seed = grown_robots::SEED;
    let mut only: Option<Vec<String>> = None;
    let mut numbers = false;
    let mut knit_numbers = false;
    // Help wins wherever it appears, even where a flag expects its value.
    if std::env::args()
        .skip(1)
        .any(|arg| arg == "--help" || arg == "-h")
    {
        println!("{USAGE}\n\n{OPTIONS}");
        return ExitCode::SUCCESS;
    }
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => out = args.next().map(PathBuf::from),
            "--film" => film = args.next().map(PathBuf::from),
            "--desk" => desk = args.next().map(PathBuf::from),
            "--wild" => wild_dir = args.next().map(PathBuf::from),
            "--wild-plus" => wild_plus_dir = args.next().map(PathBuf::from),
            "--pixel-critters" => pixel_critters_dir = args.next().map(PathBuf::from),
            "--sprouts" => sprouts_dir = args.next().map(PathBuf::from),
            "--knitted-toys" => knitted_dir = args.next().map(PathBuf::from),
            "--picture-fit" => picture_fit_dir = args.next().map(PathBuf::from),
            "--picture-pitch" => picture_pitch_dir = args.next().map(PathBuf::from),
            "--blocked" => blocked_dir = args.next().map(PathBuf::from),
            "--border" => border_dir = args.next().map(PathBuf::from),
            "--small-robots-4" => grown_dir = args.next().map(PathBuf::from),
            "--pixel-critters-4" => grown_critters_dir = args.next().map(PathBuf::from),
            "--wild-6" => grown_wild_dir = args.next().map(PathBuf::from),
            "--wild-plus-4" => grown_wild_plus_dir = args.next().map(PathBuf::from),
            "--sprouts-4" => grown_sprouts_dir = args.next().map(PathBuf::from),
            "--knitted-toys-4" => grown_toys_dir = args.next().map(PathBuf::from),
            "--seed" => match args.next().and_then(|s| s.parse().ok()) {
                Some(s) => seed = s,
                None => {
                    eprintln!("review_sheets: --seed takes a whole number");
                    return ExitCode::FAILURE;
                }
            },
            "--only" => {
                only = args
                    .next()
                    .map(|s| s.split(',').map(str::to_owned).collect())
            }
            "--numbers" => numbers = true,
            "--knit-plaza" => knit_numbers = true,
            other => {
                eprintln!("review_sheets: unknown argument {other:?}");
                return ExitCode::FAILURE;
            }
        }
    }
    if numbers || knit_numbers {
        let result = Renderer::new().and_then(|renderer| {
            if knit_numbers {
                knit_plaza::run(&renderer)
            } else {
                numbers::run(&renderer)
            }
        });
        return match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let wanted = |name: &str| only.as_ref().is_none_or(|o| o.iter().any(|s| s == name));
    if let Some(dir) = grown_dir {
        return match grown_robots::run(&dir, seed, only.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = grown_critters_dir {
        return match grown_critters::run(&dir, seed, only.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = grown_wild_dir {
        return match grown_wild::run(&dir, seed, only.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = grown_wild_plus_dir {
        return match grown_wild_plus::run(&dir, seed, only.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = grown_sprouts_dir {
        return match grown_sprouts::run(&dir, seed, only.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = grown_toys_dir {
        return match grown_toys::run(&dir, seed, only.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = film {
        return match film::run(&dir, &wanted) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = border_dir {
        return match border::run(&dir, &wanted) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = blocked_dir {
        return match blocked::run(&dir, &wanted) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = wild_dir {
        return match wild::run(&dir, &wanted) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = wild_plus_dir {
        return match wild_plus::run(&dir, &wanted) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = pixel_critters_dir {
        return match pixel_critters::run(&dir, &wanted) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = sprouts_dir {
        return match sprouts::run(&dir, &wanted) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = picture_fit_dir {
        return match picture_fit::run(&dir, &wanted) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = picture_pitch_dir {
        return match picture_pitch::run(&dir, &wanted) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = knitted_dir {
        return match knitted_toys::run(&dir, &wanted) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = desk {
        return match desk::run(&dir, &wanted) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("review_sheets: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let Some(out) = out else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    if let Err(e) = fs::create_dir_all(&out) {
        eprintln!("review_sheets: create {}: {e}", out.display());
        return ExitCode::FAILURE;
    }
    let renderer = match Renderer::new() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("review_sheets: {e}");
            return ExitCode::FAILURE;
        }
    };
    eprintln!(
        "review_sheets: {} on {:?}",
        renderer.adapter().name,
        renderer.adapter().backend
    );
    let stated = (wanted("moods") || wanted("reactions") || wanted("views"))
        .then(|| Built::new(&renderer, STATED.0, STATED.1));
    let mut sheets: Vec<(&str, (Sheet, Vec<Row>))> = Vec::new();
    if wanted("random") {
        sheets.push(("random", random_sheet(&renderer, RANDOM_SEEDS[0])));
    }
    if wanted("random-509") {
        sheets.push(("random-509", random_sheet(&renderer, RANDOM_SEEDS[1])));
    }
    if let Some(b) = &stated {
        if wanted("moods") {
            sheets.push(("moods", moods_sheet(&renderer, b)));
        }
        if wanted("reactions") {
            sheets.push(("reactions", reactions_sheet(&renderer, b)));
        }
        if wanted("views") {
            sheets.push(("views", views_sheet(&renderer, b)));
        }
    }
    if wanted("plaza") {
        sheets.push(("plaza", plaza_sheet(&renderer)));
    }
    for (name, (sheet, rows)) in &sheets {
        let png = out.join(format!("{name}.png"));
        if let Err(e) = sheet.write_png(&png) {
            eprintln!("review_sheets: {e}");
            return ExitCode::FAILURE;
        }
        let path = out.join(format!("{name}.tsv"));
        if let Err(e) = fs::write(&path, tsv(rows)) {
            eprintln!("review_sheets: write {}: {e}", path.display());
            return ExitCode::FAILURE;
        }
        eprintln!(
            "review_sheets: wrote {} ({}x{})",
            png.display(),
            sheet.width,
            sheet.height
        );
    }
    ExitCode::SUCCESS
}
