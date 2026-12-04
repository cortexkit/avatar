//! Which texture layers the mixed plaza keeps resident, by creature type and
//! by what each layer shows, worked out on the GPU-free fake renderer.
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d-stage --example plaza_layers
//! ```
//!
//! It replays the `numbers` example's mixed plaza: the mixed cast of 42,
//! Wild creatures (`creature.wild` version 3) of probe genomes 0 to 20 and
//! small robots of probe genomes 100 to 120, alternating, in a 1600 × 1000
//! frame at scale 1, all neutral, creature `i` playing its `k`-th reaction
//! (counting from 0) at 0.5 + 0.12 `i` + 4 `k` seconds into the run, each
//! the next of [`REACTIONS`] from the `i`-th on; frames 1/30 s of stage time
//! apart, 10 s measured, then 10 s at rest. The stage builds inline here,
//! where `numbers` builds on worker threads, so every run keeps the same
//! layers, and their jobs land sooner than they do there.
//!
//! After every frame it reads which textures each creature holds resident
//! and at which edge, as the stage last told the renderer, and prices each
//! as the wgpu renderer counts its resident layers: one RGBA8 layer with
//! its whole mip chain. A builder in front of the stage's own one records
//! what each texture of each build shows: a Wild creature's faces, its front
//! marks (belly, blush and hide on the front) and its hide on the back; a
//! robot's head faces, stalk eyes, hull marks and chest drawing.
//!
//! It prints the layers by type and kind, and the edges each type's
//! creatures are drawn at, at the frame of the measured run whose resident
//! layers took the most bytes and at the end of the rest. MB are 10^6
//! bytes.

use std::collections::{BTreeMap, HashMap};
use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError};

use avatar_3d::model::{Model, TextureContent, TextureSurface};
use avatar_3d::motion::REACTIONS;
use avatar_3d_stage::fake::{FakeControl, FakeRenderer};
use avatar_3d_stage::{
    BuildMode, BuildRequest, Builder, CreatureBuilder, Event, Stage, StageOptions, Target, WILD,
};
use avatar_3d_wgpu::upload::mip_levels;

/// The mixed cast of Wild creatures and small robots.
#[path = "shared/cast.rs"]
mod cast;

/// The plaza's frame.
const PLAZA_SIZE: (u32, u32) = (1600, 1000);
/// Stage time between frames.
const STEP: f64 = 1.0 / 30.0;
/// The measured run, and the rest after it, in seconds of stage time.
const RUN: f64 = 10.0;
const REST: f64 = 10.0;
/// Render calls the cast may take to be drawn.
const MAX_READY_CALLS: u32 = 600;

/// What a texture layer shows, by creature type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    WildFace,
    WildMarks,
    WildHide,
    RobotFace,
    RobotStalkEye,
    RobotMarks,
    RobotChest,
    Other,
}

impl Kind {
    fn of(wild: bool, content: TextureContent, surface: TextureSurface) -> Self {
        match (wild, content) {
            (true, TextureContent::Face { .. }) => Self::WildFace,
            (true, TextureContent::Marks) if surface == TextureSurface::FacingBack => {
                Self::WildHide
            }
            (true, TextureContent::Marks) => Self::WildMarks,
            (false, TextureContent::Face { .. }) => Self::RobotFace,
            (false, TextureContent::StalkEye { .. }) => Self::RobotStalkEye,
            (false, TextureContent::Marks) => Self::RobotMarks,
            (false, TextureContent::Chest) => Self::RobotChest,
            _ => Self::Other,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::WildFace => "Wild faces",
            Self::WildMarks => "Wild front marks",
            Self::WildHide => "Wild hide on the back",
            Self::RobotFace => "robot head faces",
            Self::RobotStalkEye => "robot stalk eyes",
            Self::RobotMarks => "robot hull marks",
            Self::RobotChest => "robot chest drawings",
            Self::Other => "other",
        }
    }
}

/// What each texture of each build shows, keyed by the creature's key and
/// the build's generation, and whether the creature is a Wild creature.
type Kinds = HashMap<(String, u64), (bool, Vec<Kind>)>;

/// The stage's builder, recording what each build's textures show.
#[derive(Default)]
struct Recording {
    kinds: Mutex<Kinds>,
}

impl Builder for Recording {
    fn build(&self, request: &BuildRequest<'_>) -> Model {
        let model = CreatureBuilder.build(request);
        let wild = request.avatar_type == WILD;
        let kinds = model
            .textures
            .iter()
            .map(|t| Kind::of(wild, t.binding.content, t.binding.surface))
            .collect();
        self.kinds
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((request.key.to_owned(), request.generation), (wild, kinds));
        model
    }
}

/// The bytes of one RGBA8 layer `px` pixels a side with its mip chain, as
/// the wgpu renderer counts a resident layer.
fn layer_bytes(px: u32) -> u64 {
    (0..mip_levels(px))
        .map(|level| {
            let edge = u64::from((px >> level).max(1));
            4 * edge * edge
        })
        .sum()
}

/// The resident layers at one frame.
#[derive(Clone, Default)]
struct Held {
    /// Layers and bytes by kind.
    by_kind: BTreeMap<Kind, (u64, u64)>,
    /// How many Wild creatures and how many robots hold their layers at
    /// each edge.
    wild_edges: BTreeMap<u32, u32>,
    robot_edges: BTreeMap<u32, u32>,
}

impl Held {
    fn bytes(&self) -> u64 {
        self.by_kind.values().map(|(_, bytes)| bytes).sum()
    }

    /// What the resident creatures hold now.
    fn now(control: &FakeControl, recording: &Recording) -> Result<Self, String> {
        let kinds = recording
            .kinds
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut held = Self::default();
        for robot in control.resident() {
            let Some(layers) = control.layers(&robot.key, robot.generation) else {
                continue;
            };
            let (wild, kinds) = kinds
                .get(&(robot.key.clone(), robot.generation))
                .ok_or_else(|| {
                    format!("{} generation {}: no build", robot.key, robot.generation)
                })?;
            let edges = if *wild {
                &mut held.wild_edges
            } else {
                &mut held.robot_edges
            };
            *edges.entry(layers.edge).or_default() += 1;
            for b in &layers.resident {
                let kind = kinds.get(*b).copied().unwrap_or(Kind::Other);
                let entry = held.by_kind.entry(kind).or_default();
                entry.0 += 1;
                entry.1 += layer_bytes(layers.edge);
            }
        }
        Ok(held)
    }

    fn print(&self, heading: &str) {
        println!(
            "{heading}: resident layers {:.1} MB",
            self.bytes() as f64 / 1e6
        );
        for (kind, (layers, bytes)) in &self.by_kind {
            println!(
                "  {:<24} {layers:>4} layers  {:>6.1} MB",
                kind.name(),
                *bytes as f64 / 1e6
            );
        }
        let edges = |counts: &BTreeMap<u32, u32>| {
            counts
                .iter()
                .map(|(edge, n)| format!("{n} at {edge} px"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        println!("  Wild creatures' edges: {}", edges(&self.wild_edges));
        println!("  robots' edges: {}", edges(&self.robot_edges));
    }
}

/// Replays the mixed plaza and prints its layers.
fn run() -> Result<(), String> {
    let (renderer, control) = FakeRenderer::new(Target::Image, false);
    let recording = Arc::new(Recording::default());
    let options = StageOptions {
        build: BuildMode::Inline,
        build_threads: 1,
    };
    let builder = Arc::clone(&recording) as Arc<dyn Builder>;
    let (width, height) = PLAZA_SIZE;
    let stage = Stage::with_builder(renderer, width, height, 1.0, options, builder)
        .map_err(|e| e.to_string())?;
    let specs = cast::mixed_cast();
    let keys: Vec<String> = specs.iter().map(|s| s.key.clone()).collect();
    stage.set_creatures(&specs);

    let mut t = 0.0;
    let mut waiting = keys.clone();
    let mut calls = 0;
    while !waiting.is_empty() {
        calls += 1;
        if calls > MAX_READY_CALLS {
            return Err(format!("{waiting:?} not drawn"));
        }
        t += STEP;
        stage
            .render_to_image(t)
            .map_err(|e| format!("the frame: {e:?}"))?;
        for event in stage.events() {
            if let Event::Ready { key, .. } = event {
                waiting.retain(|k| *k != key);
            }
        }
    }

    let start = t;
    let mut peak = (0.0, Held::default());
    let mut next: Vec<u32> = vec![0; keys.len()];
    while t - start < RUN {
        t += STEP;
        for (i, key) in keys.iter().enumerate() {
            let due = 0.5 + 0.12 * i as f64 + 4.0 * f64::from(next[i]);
            if t - start >= due {
                let k = next[i] as usize;
                stage.play(key, REACTIONS[(i + k) % REACTIONS.len()]);
                next[i] += 1;
            }
        }
        stage
            .render_to_image(t)
            .map_err(|e| format!("the frame: {e:?}"))?;
        let held = Held::now(&control, &recording)?;
        if held.bytes() > peak.1.bytes() {
            peak = (t - start, held);
        }
    }
    while t - start < RUN + REST {
        t += STEP;
        stage
            .render_to_image(t)
            .map_err(|e| format!("the frame: {e:?}"))?;
    }
    let rest = Held::now(&control, &recording)?;

    println!(
        "[mixed plaza layers] the mixed cast of {}, {width} x {height} px at scale 1, replayed on the fake renderer with builds inline",
        keys.len()
    );
    peak.1.print(&format!(
        "at the measured run's peak, {:.2} s into the run",
        peak.0
    ));
    rest.print(&format!("at the end of the {REST} s at rest"));
    Ok(())
}

/// What `--help` prints. This example takes no other arguments.
const USAGE: &str = "\
usage: plaza_layers [-h | --help]

Replays the numbers example's mixed plaza of Wild creatures and robots on the
GPU-free fake renderer and prints which texture layers stay resident, by
creature type and by what each layer shows, at the measured run's busiest frame
and at the end of the rest. It takes no options; -h or --help prints this help
and exits.
";

fn main() -> ExitCode {
    // Help wins wherever it appears; any other argument is refused by name,
    // since this example takes none.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if let Some(arg) = args.first() {
        eprint!("plaza_layers: unknown argument {arg:?}\n\n{USAGE}");
        return ExitCode::from(2);
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("plaza_layers: {e}");
            ExitCode::from(1)
        }
    }
}
