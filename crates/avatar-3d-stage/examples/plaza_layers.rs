//! Which texture layers the mixed plaza keeps resident, by creature type and
//! by what each layer shows, worked out on the GPU-free fake renderer, and
//! whether every creature's shown layers stay resident.
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d-stage --example plaza_layers
//! ```
//!
//! It replays the `numbers` example's mixed plaza: the mixed cast of 42 of
//! all six types (seven each of Sprouts, Knitted toys, Wild++ creatures,
//! Pixel critters, Wild creatures and small robots; see `shared/cast.rs`),
//! in a 1600 × 1000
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
//! what each texture of each build shows: faces and stalk eyes (a Knitted
//! toy's mounted eyes among them); a Wild++ creature's or a Sprout's front
//! surfaces (one per mood, drawn with that mood's faces); front marks (a
//! Wild creature's belly, blush and hide on the front, a robot's hull
//! marks); hide or skin on the back; and a robot's chest drawing.
//!
//! It also checks, on every frame from the start of the measured run to the
//! end of the rest, that every creature of the cast is drawn and that every
//! face, front surface and talking face the frame shows of it is resident
//! (the fake renderer's [`FakeItem::missing`] is empty).
//!
//! It prints the layers by type and kind, the edges each type's creatures
//! are drawn at and how many of each type hold resident layers, at the
//! frame of the measured run whose resident layers took the most bytes and
//! at the end of the rest, then the frames on which a creature was not
//! drawn or showed a layer that was not resident. It exits with status 1
//! when there was such a frame. MB are 10^6 bytes.
//!
//! [`FakeItem::missing`]: avatar_3d_stage::fake::FakeItem::missing

use std::collections::{BTreeMap, HashMap};
use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError};

use avatar_3d::model::{Model, TextureContent, TextureSurface};
use avatar_3d::motion::REACTIONS;
use avatar_3d_stage::fake::{FakeControl, FakeRenderer};
use avatar_3d_stage::{
    BuildMode, BuildRequest, Builder, CreatureBuilder, Event, Stage, StageOptions, Target,
    SMALL_ROBOTS,
};
use avatar_3d_wgpu::upload::mip_levels;

/// The mixed cast of all six creature types.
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

/// What a texture layer shows: its creature type's place in
/// [`cast::TYPES`] (the number of types for any other type), then what of
/// that creature it shows.
type Kind = (usize, &'static str);

/// The place of `avatar_type` in [`cast::TYPES`], or the number of types
/// for any other type.
fn type_index(avatar_type: &str) -> usize {
    cast::TYPES
        .iter()
        .position(|(t, _)| *t == avatar_type)
        .unwrap_or(cast::TYPES.len())
}

/// The name of the type at `index` in [`cast::TYPES`].
fn type_label(index: usize) -> &'static str {
    cast::TYPES
        .get(index)
        .map_or("another type", |(_, name)| name)
}

/// What a texture of a creature of `avatar_type` shows.
fn kind_of(avatar_type: &str, content: TextureContent, surface: TextureSurface) -> Kind {
    let shows = match content {
        TextureContent::Face { .. } => "faces",
        TextureContent::StalkEye { .. } => "stalk eyes",
        TextureContent::Surface { .. } => "front surfaces",
        TextureContent::Marks if surface == TextureSurface::FacingBack => {
            "hide or skin on the back"
        }
        TextureContent::Marks if avatar_type == SMALL_ROBOTS => "hull marks",
        TextureContent::Marks => "front marks",
        TextureContent::Chest => "chest drawings",
        _ => "other",
    };
    (type_index(avatar_type), shows)
}

/// What each texture of each build shows, keyed by the creature's key and
/// the build's generation, with the creature's place in [`cast::TYPES`].
type Kinds = HashMap<(String, u64), (usize, Vec<Kind>)>;

/// The stage's builder, recording what each build's textures show.
#[derive(Default)]
struct Recording {
    kinds: Mutex<Kinds>,
}

impl Builder for Recording {
    fn build(&self, request: &BuildRequest<'_>) -> Model {
        let model = CreatureBuilder.build(request);
        let kinds = model
            .textures
            .iter()
            .map(|t| kind_of(request.avatar_type, t.binding.content, t.binding.surface))
            .collect();
        self.kinds
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                (request.key.to_owned(), request.generation),
                (type_index(request.avatar_type), kinds),
            );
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
    /// For each type, by its place in [`cast::TYPES`], how many of its
    /// creatures hold their layers at each edge.
    edges: BTreeMap<usize, BTreeMap<u32, u32>>,
    /// For each type, how many of its creatures hold at least one resident
    /// layer.
    holding: BTreeMap<usize, u32>,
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
            let (index, kinds) = kinds
                .get(&(robot.key.clone(), robot.generation))
                .ok_or_else(|| {
                    format!("{} generation {}: no build", robot.key, robot.generation)
                })?;
            *held
                .edges
                .entry(*index)
                .or_default()
                .entry(layers.edge)
                .or_default() += 1;
            if !layers.resident.is_empty() {
                *held.holding.entry(*index).or_default() += 1;
            }
            for b in &layers.resident {
                let kind = kinds.get(*b).copied().unwrap_or((*index, "other"));
                let entry = held.by_kind.entry(kind).or_default();
                entry.0 += 1;
                entry.1 += layer_bytes(layers.edge);
            }
        }
        Ok(held)
    }

    fn print(&self, heading: &str, cast_counts: &BTreeMap<usize, u32>) {
        println!(
            "{heading}: resident layers {:.1} MB",
            self.bytes() as f64 / 1e6
        );
        for ((index, shows), (layers, bytes)) in &self.by_kind {
            println!(
                "  {:<32} {layers:>4} layers  {:>6.1} MB",
                format!("{} {shows}", type_label(*index)),
                *bytes as f64 / 1e6
            );
        }
        for (index, count) in cast_counts {
            let edges = self
                .edges
                .get(index)
                .map(|counts| {
                    counts
                        .iter()
                        .map(|(edge, n)| format!("{n} at {edge} px"))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            println!(
                "  {}: {} of {count} hold resident layers; edges: {edges}",
                type_label(*index),
                self.holding.get(index).copied().unwrap_or(0)
            );
        }
    }
}

/// What the latest frame showed against the cast: the keys of the cast it
/// did not draw, and the keys it drew showing a layer that was not
/// resident.
fn shortfalls(control: &FakeControl, keys: &[String]) -> (Vec<String>, Vec<String>) {
    let Some(frame) = control.last_frame() else {
        return (keys.to_vec(), Vec::new());
    };
    let undrawn = keys
        .iter()
        .filter(|k| frame.item(k).is_none())
        .cloned()
        .collect();
    let missing = frame
        .items
        .iter()
        .filter(|i| !i.missing.is_empty())
        .map(|i| i.key.clone())
        .collect();
    (undrawn, missing)
}

/// Replays the mixed plaza and prints its layers; whether every frame from
/// the measured run on drew every creature with its shown layers resident.
fn run() -> Result<bool, String> {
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
    let mut cast_counts: BTreeMap<usize, u32> = BTreeMap::new();
    for spec in &specs {
        *cast_counts
            .entry(type_index(&spec.avatar_type))
            .or_default() += 1;
    }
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
            match event {
                Event::Ready { key, .. } => waiting.retain(|k| *k != key),
                Event::Skipped { key, reason, .. } => {
                    return Err(format!("{key} was skipped: {reason:?}"))
                }
                _ => {}
            }
        }
    }

    let start = t;
    let mut peak = (0.0, Held::default());
    let mut next: Vec<u32> = vec![0; keys.len()];
    // The frames, from the measured run on, that left a creature undrawn or
    // showed a layer that was not resident, with the keys of each.
    let mut short: Vec<(f64, Vec<String>, Vec<String>)> = Vec::new();
    let mut frames = 0_u32;
    while t - start < RUN + REST {
        t += STEP;
        let measured = t - start < RUN;
        if measured {
            for (i, key) in keys.iter().enumerate() {
                let due = 0.5 + 0.12 * i as f64 + 4.0 * f64::from(next[i]);
                if t - start >= due {
                    let k = next[i] as usize;
                    stage.play(key, REACTIONS[(i + k) % REACTIONS.len()]);
                    next[i] += 1;
                }
            }
        }
        stage
            .render_to_image(t)
            .map_err(|e| format!("the frame: {e:?}"))?;
        frames += 1;
        let (undrawn, missing) = shortfalls(&control, &keys);
        if !undrawn.is_empty() || !missing.is_empty() {
            short.push((t - start, undrawn, missing));
        }
        if measured {
            let held = Held::now(&control, &recording)?;
            if held.bytes() > peak.1.bytes() {
                peak = (t - start, held);
            }
        }
    }
    let rest = Held::now(&control, &recording)?;

    println!(
        "[mixed plaza layers] the mixed cast of {}: {}; {width} x {height} px at scale 1, replayed on the fake renderer with builds inline",
        keys.len(),
        cast::ABOUT
    );
    peak.1.print(
        &format!("at the measured run's peak, {:.2} s into the run", peak.0),
        &cast_counts,
    );
    rest.print(&format!("at the end of the {REST} s at rest"), &cast_counts);
    println!(
        "every creature drawn with every shown layer resident: {} of {frames} frames from the measured run's start to the end of the rest",
        frames as usize - short.len()
    );
    for (at, undrawn, missing) in &short {
        println!("  {at:.2} s: not drawn {undrawn:?}; a shown layer not resident {missing:?}");
    }
    Ok(short.is_empty())
}

/// What `--help` prints. This example takes no other arguments.
const USAGE: &str = "\
usage: plaza_layers [-h | --help]

Replays the numbers example's mixed plaza of all six creature types on the
GPU-free fake renderer and prints which texture layers stay resident, by
creature type and by what each layer shows, at the measured run's busiest frame
and at the end of the rest. It exits 1 if a frame left a creature undrawn or
showed a layer that was not resident. It takes no options; -h or --help prints
this help and exits.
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
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("plaza_layers: {e}");
            ExitCode::from(2)
        }
    }
}
