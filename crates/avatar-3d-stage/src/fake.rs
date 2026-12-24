//! A renderer without a GPU, for tests of the scene core: it records what
//! the stage uploads, retires and draws, and which texture layers each
//! robot holds; it refuses, by panicking, a layer change that leaves a
//! newly resident layer without pixels; it can fail at any step on
//! request, can make a surface frame wait for its drawable, and can hold a
//! frame at its present or read-back.

use std::collections::{HashMap, VecDeque};
use std::mem;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use avatar_3d::model::{GroundShadow, Model, TextureContent};
use avatar_3d::motion::Pose;
use avatar_3d_wgpu::view::View;
use avatar_small_robots::Mood;

use crate::faces::SHUT;
use crate::renderer::{
    Failure, Frame, GpuMemory, Image, LayerChange, LayerSettings, Renderer, Target,
};

/// The bytes the fake counts for each uploaded robot, besides its texture
/// layers.
pub const FAKE_ROBOT_BYTES: u64 = 1 << 20;

/// The GPU time the fake gives a frame when no times are scripted, in
/// seconds.
pub const FAKE_GPU_SECONDS: f64 = 0.001;

/// A step of a frame at which the fake can be told to fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    /// [`Renderer::begin`], before the frame commits.
    Begin,
    /// [`Renderer::upload`].
    Upload,
    /// [`Renderer::submit`].
    Submit,
    /// [`Renderer::present`] or [`Renderer::read_back`], after submit.
    Finish,
    /// [`Renderer::recover`].
    Recover,
}

/// A robot as the fake holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct FakeRobot {
    /// The creature's key.
    pub key: String,
    /// The build's generation.
    pub generation: u64,
    /// The ground shadow the stage last had it drawn with
    /// ([`Renderer::set_ground_shadow`]).
    pub ground_shadow: Option<GroundShadow>,
}

/// One robot of a submitted frame.
#[derive(Clone, Debug, PartialEq)]
pub struct FakeItem {
    /// The creature's key.
    pub key: String,
    /// The build drawn.
    pub generation: u64,
    /// Its pose as drawn: `face` is the drawn mood.
    pub pose: Pose,
    /// The face set the actor's pose asked for.
    pub posed_face: Mood,
    /// Where the robot stands.
    pub offset: [f64; 3],
    /// The edge of its layers when drawn.
    pub edge: u32,
    /// The face bindings it showed: the head face and each stalk eye in the
    /// drawn mood, blinking when the pose's blink is at least 0.5.
    pub faces: Vec<usize>,
    /// The front surface it showed with those faces: a Wild++ creature's
    /// or a Sprout's [`TextureContent::Surface`] in the drawn mood, which
    /// belongs to that mood's face set; `None` for a creature without one.
    pub surface: Option<usize>,
    /// The talking-face slot it showed over the head face, at the opening
    /// nearest its pose's speech level
    /// ([`avatar_3d_wgpu::frame::talking_face`]); `None` at the mood's own
    /// mouth.
    pub talking: Option<usize>,
    /// Those of [`FakeItem::faces`], [`FakeItem::surface`] and
    /// [`FakeItem::talking`] that had no resident layer.
    pub missing: Vec<usize>,
    /// Whether the drawn model's reach box and stage camera had been
    /// worked out when the frame was submitted ([`Model::framed`]).
    ///
    /// [`Model::framed`]: avatar_3d::model::Model::framed
    pub framed: bool,
    /// The knit detail size its knitting was drawn at
    /// ([`crate::DrawItem::knit_detail_px`]); 0 for a creature that is not
    /// a Knitted toy.
    pub knit_detail_px: f64,
    /// The knit detail size a Knitted toy's faces in its layers were drawn
    /// at when drawn ([`FakeLayers::detail`]); 0 for every other type.
    pub detail: u32,
    /// The ground shadow it was drawn with.
    pub ground_shadow: Option<GroundShadow>,
}

/// The layers of one robot the fake holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FakeLayers {
    /// Their edge in pixels.
    pub edge: u32,
    /// The knit detail size a Knitted toy's faces in them are drawn at:
    /// the one its build was drawn at
    /// ([`avatar_3d::knitted_toys::KnittedToysExtension::detail_px`]) until
    /// a change names another ([`LayerChange::knit_detail_px`]). 0 for
    /// every other type.
    pub detail: u32,
    /// The resident bindings, in binding order.
    pub resident: Vec<usize>,
}

impl FakeLayers {
    /// The bytes they take, without mip levels.
    pub fn bytes(&self) -> u64 {
        self.resident.len() as u64 * 4 * u64::from(self.edge) * u64::from(self.edge)
    }
}

/// A change the stage made to a robot's layers.
#[derive(Clone, Debug, PartialEq)]
pub struct FakeLayerChange {
    /// The robot.
    pub robot: FakeRobot,
    /// Its layers after the change.
    pub layers: FakeLayers,
    /// The bindings given pixels.
    pub fresh: Vec<usize>,
}

/// A frame the stage submitted.
#[derive(Clone, Debug, PartialEq)]
pub struct FakeFrame {
    /// The host's time for it.
    pub target_time: f64,
    /// Stage time.
    pub stage_time: f64,
    /// Its size in device pixels.
    pub width_px: u32,
    /// Its size in device pixels.
    pub height_px: u32,
    /// Device pixels per point.
    pub scale: f64,
    /// Its camera.
    pub view: Option<View>,
    /// The robots drawn, in the stage's order.
    pub items: Vec<FakeItem>,
    /// Whether it was then presented or read back.
    pub finished: bool,
}

impl FakeFrame {
    /// The keys drawn, in order.
    pub fn keys(&self) -> Vec<&str> {
        self.items.iter().map(|i| i.key.as_str()).collect()
    }

    /// The item drawn for `key`.
    pub fn item(&self, key: &str) -> Option<&FakeItem> {
        self.items.iter().find(|i| i.key == key)
    }
}

/// The pixels of one robot's resident layers, by binding or talking-face
/// slot.
type LayerPixels = HashMap<usize, Vec<u8>>;

#[derive(Default)]
struct Log {
    frames: Vec<FakeFrame>,
    uploads: Vec<FakeRobot>,
    retired: Vec<FakeRobot>,
    resident: Vec<FakeRobot>,
    /// The layers of each resident robot, by key and generation.
    layers: HashMap<(String, u64), FakeLayers>,
    /// With [`FakeControl::keep_pixels`], the pixels of each resident
    /// layer, by key and generation, then binding.
    pixels: Option<HashMap<(String, u64), LayerPixels>>,
    layer_changes: Vec<FakeLayerChange>,
    /// The frame targets' size, from the first frame after a release.
    targets: Option<(u32, u32)>,
    /// The bytes of layers replaced or given back since the latest frame
    /// began, which a GPU could still be reading: the fake frees them when
    /// the next frame begins.
    retired_bytes: u64,
    releases: usize,
    recoveries: usize,
    faults: Vec<(Step, Failure)>,
    gpu_script: VecDeque<f64>,
    /// The GPU time of the latest finished frame, reported with the next.
    gpu_pending: Option<f64>,
    gpu_ready: Vec<f64>,
    /// How long the next surface frames' begins block for their drawable.
    acquire_script: VecDeque<Duration>,
    /// What the fake reports as the settings of the layer it draws on.
    layer_settings: Option<LayerSettings>,
}

impl Log {
    /// What the fake counts: per resident robot [`FAKE_ROBOT_BYTES`] of
    /// meshes and its layers' bytes, layers replaced or given back since
    /// the latest frame began, and 8 bytes per pixel of the frame targets.
    fn memory(&self) -> GpuMemory {
        let resident_layers = self.layer_bytes();
        GpuMemory {
            layers: resident_layers + self.retired_bytes,
            resident_layers,
            targets: self
                .targets
                .map_or(0, |(w, h)| 8 * u64::from(w) * u64::from(h)),
            meshes: self.resident.len() as u64 * FAKE_ROBOT_BYTES,
        }
    }

    fn memory_bytes(&self) -> u64 {
        self.memory().total()
    }

    fn layer_bytes(&self) -> u64 {
        self.layers.values().map(FakeLayers::bytes).sum()
    }

    /// Forgets every layer's pixels, when they are kept.
    fn forget_pixels(&mut self) {
        if let Some(pixels) = &mut self.pixels {
            pixels.clear();
        }
    }

    /// Takes the failure set for `step`, if any.
    fn fault(&mut self, step: Step) -> Result<(), Failure> {
        match self.faults.iter().position(|(s, _)| *s == step) {
            Some(i) => Err(self.faults.remove(i).1),
            None => Ok(()),
        }
    }
}

/// Holds frames at their present or read-back while held.
#[derive(Default)]
struct Gate {
    state: Mutex<GateState>,
    changed: Condvar,
}

#[derive(Default)]
struct GateState {
    held: bool,
    waiting: usize,
}

impl Gate {
    fn lock(&self) -> MutexGuard<'_, GateState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn pass(&self) {
        let mut state = self.lock();
        state.waiting += 1;
        self.changed.notify_all();
        while state.held {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        state.waiting -= 1;
        self.changed.notify_all();
    }
}

struct FakeShared {
    log: Mutex<Log>,
    finish: Gate,
}

impl FakeShared {
    fn log(&self) -> MutexGuard<'_, Log> {
        self.log.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The bytes of one RGBA8 layer `edge` pixels a side.
fn layer_len(edge: u32) -> usize {
    4 * edge as usize * edge as usize
}

/// The bindings of `robot`'s head face and stalk eyes in `mood`, blinking
/// or not, in binding order.
pub fn face_bindings(robot: &Model, mood: Mood, blinking: bool) -> Vec<usize> {
    robot
        .textures
        .iter()
        .enumerate()
        .filter(|(_, t)| match t.binding.content {
            TextureContent::Face {
                mood: m,
                blinking: b,
            }
            | TextureContent::StalkEye {
                mood: m,
                blinking: b,
                ..
            } => m == mood && b == blinking,
            _ => false,
        })
        .map(|(i, _)| i)
        .collect()
}

/// The binding of `robot`'s front surface in `mood`, if it has one: a
/// Wild++ creature's or a Sprout's [`TextureContent::Surface`], which a
/// renderer shows with that mood's faces.
pub fn surface_binding(robot: &Model, mood: Mood) -> Option<usize> {
    robot
        .textures
        .iter()
        .position(|t| t.binding.content == TextureContent::Surface { mood })
}

/// A [`Renderer`] that records instead of drawing.
pub struct FakeRenderer {
    target: Target,
    timestamps: bool,
    shared: Arc<FakeShared>,
}

/// The test's handle on a [`FakeRenderer`] the stage owns.
#[derive(Clone)]
pub struct FakeControl {
    shared: Arc<FakeShared>,
}

impl FakeRenderer {
    /// A fake drawing to `target`, with or without timestamp queries, and
    /// the handle to watch and steer it.
    pub fn new(target: Target, timestamps: bool) -> (Self, FakeControl) {
        let shared = Arc::new(FakeShared {
            log: Mutex::new(Log::default()),
            finish: Gate::default(),
        });
        let control = FakeControl {
            shared: Arc::clone(&shared),
        };
        (
            Self {
                target,
                timestamps,
                shared,
            },
            control,
        )
    }

    fn finish(&mut self) -> Result<(), Failure> {
        self.shared.finish.pass();
        let mut log = self.shared.log();
        log.fault(Step::Finish)?;
        if let Some(frame) = log.frames.last_mut() {
            frame.finished = true;
        }
        let seconds = log.gpu_script.pop_front().unwrap_or(FAKE_GPU_SECONDS);
        if let Some(earlier) = log.gpu_pending.replace(seconds) {
            log.gpu_ready.push(earlier);
        }
        Ok(())
    }
}

impl Renderer for FakeRenderer {
    type Model = FakeRobot;

    fn target(&self) -> Target {
        self.target
    }

    fn timestamps(&self) -> bool {
        self.timestamps
    }

    fn begin(&mut self, width_px: u32, height_px: u32, _scale: f64) -> Result<Duration, Failure> {
        let wait = {
            let mut log = self.shared.log();
            log.fault(Step::Begin)?;
            log.targets = Some((width_px, height_px));
            // The frames that could read the layers retired so far are done.
            log.retired_bytes = 0;
            match self.target {
                Target::Surface => log.acquire_script.pop_front(),
                Target::Image | Target::Texture => None,
            }
        };
        let Some(wait) = wait else {
            return Ok(Duration::ZERO);
        };
        // Blocks, without the log locked, as a surface's acquire blocks
        // while no drawable is free, and reports the time it blocked.
        let start = Instant::now();
        thread::sleep(wait);
        Ok(start.elapsed())
    }

    fn upload(
        &mut self,
        key: &str,
        generation: u64,
        robot: &mut Model,
    ) -> Result<FakeRobot, Failure> {
        let mut log = self.shared.log();
        log.fault(Step::Upload)?;
        let edge = robot.textures.first().map_or(0, |t| t.px);
        let detail = robot.knitted_toys.as_ref().map_or(0, |toy| toy.detail_px);
        let mut resident = Vec::new();
        let mut kept = HashMap::new();
        // Take the pixels, as a renderer that frees them on upload does.
        for (i, texture) in robot.textures.iter_mut().enumerate() {
            assert_eq!(texture.px, edge, "every texture of a robot shares one edge");
            if let Some(pixels) = texture.pixels.take() {
                assert_eq!(pixels.len(), layer_len(edge), "binding {i} at {edge} px");
                resident.push(i);
                kept.insert(i, pixels);
            }
        }
        let gpu = FakeRobot {
            key: key.to_owned(),
            generation,
            ground_shadow: robot.ground_shadow,
        };
        log.uploads.push(gpu.clone());
        log.resident.push(gpu.clone());
        log.layers.insert(
            (key.to_owned(), generation),
            FakeLayers {
                edge,
                detail,
                resident,
            },
        );
        if let Some(pixels) = &mut log.pixels {
            pixels.insert((key.to_owned(), generation), kept);
        }
        Ok(gpu)
    }

    fn set_layers(&mut self, robot: &mut FakeRobot, change: LayerChange) -> Result<(), Failure> {
        let mut log = self.shared.log();
        let id = (robot.key.clone(), robot.generation);
        let before = log
            .layers
            .get(&id)
            .cloned()
            .expect("set_layers on a robot the fake holds");
        assert!(
            change.resident.windows(2).all(|w| w[0] < w[1]),
            "resident bindings in binding order"
        );
        for (i, pixels) in &change.fresh {
            assert!(
                change.resident.contains(i),
                "pixels for binding {i}, which is not resident"
            );
            assert_eq!(pixels.len(), layer_len(change.edge), "binding {i}");
        }
        for i in &change.resident {
            let kept = change.edge == before.edge && before.resident.contains(i);
            assert!(
                kept || change.fresh.iter().any(|(j, _)| j == i),
                "binding {i} newly resident at {} px without pixels",
                change.edge
            );
        }
        let layers = FakeLayers {
            edge: change.edge,
            detail: change.knit_detail_px,
            resident: change.resident,
        };
        log.layer_changes.push(FakeLayerChange {
            robot: robot.clone(),
            layers: layers.clone(),
            fresh: change.fresh.iter().map(|(i, _)| *i).collect(),
        });
        if let Some(pixels) = &mut log.pixels {
            let kept = pixels.entry(id.clone()).or_default();
            kept.retain(|i, _| layers.resident.contains(i));
            kept.extend(change.fresh);
        }
        // The layers are packed anew, and the old ones wait for the frames
        // that may still read them.
        log.retired_bytes += before.bytes();
        log.layers.insert(id, layers);
        Ok(())
    }

    fn retire(&mut self, robot: FakeRobot) {
        let mut log = self.shared.log();
        let id = (robot.key.clone(), robot.generation);
        log.resident
            .retain(|r| (&r.key, r.generation) != (&id.0, id.1));
        if let Some(layers) = log.layers.remove(&id) {
            log.retired_bytes += layers.bytes();
        }
        if let Some(pixels) = &mut log.pixels {
            pixels.remove(&id);
        }
        log.retired.push(robot);
    }

    fn set_ground_shadow(&mut self, robot: &mut FakeRobot, shadow: Option<GroundShadow>) {
        robot.ground_shadow = shadow;
    }

    fn submit(&mut self, frame: &Frame<'_, FakeRobot>) -> Result<(), Failure> {
        let mut log = self.shared.log();
        log.fault(Step::Submit)?;
        let items = frame
            .items
            .iter()
            .map(|item| {
                let layers = log
                    .layers
                    .get(&(item.key.to_owned(), item.generation))
                    .cloned()
                    .expect("a drawn robot is resident");
                let faces = face_bindings(item.robot, item.pose.face, item.pose.blink >= SHUT);
                let surface = surface_binding(item.robot, item.pose.face);
                let talking = avatar_3d_wgpu::frame::talking_face(item.robot, item.pose);
                let missing = faces
                    .iter()
                    .copied()
                    .chain(surface)
                    .chain(talking)
                    .filter(|i| !layers.resident.contains(i))
                    .collect();
                FakeItem {
                    key: item.key.to_owned(),
                    generation: item.generation,
                    pose: item.pose.clone(),
                    posed_face: item.posed_face,
                    offset: item.offset,
                    edge: layers.edge,
                    faces,
                    surface,
                    talking,
                    missing,
                    framed: item.robot.framed(),
                    knit_detail_px: item.knit_detail_px,
                    detail: layers.detail,
                    ground_shadow: item.gpu.ground_shadow,
                }
            })
            .collect();
        log.frames.push(FakeFrame {
            target_time: frame.target_time,
            stage_time: frame.stage_time,
            width_px: frame.width_px,
            height_px: frame.height_px,
            scale: frame.scale,
            view: frame.view,
            items,
            finished: false,
        });
        Ok(())
    }

    fn present(&mut self) -> Result<(), Failure> {
        self.finish()
    }

    fn read_back(&mut self) -> Result<Image, Failure> {
        self.finish()?;
        let (width, height) = self.shared.log().targets.unwrap_or((0, 0));
        Ok(Image {
            width,
            height,
            pixels: vec![0; 4 * width as usize * height as usize],
        })
    }

    fn take_gpu_times(&mut self) -> Vec<f64> {
        let ready = mem::take(&mut self.shared.log().gpu_ready);
        if self.timestamps {
            ready
        } else {
            Vec::new()
        }
    }

    fn release(&mut self) {
        let mut log = self.shared.log();
        log.resident.clear();
        log.layers.clear();
        log.forget_pixels();
        log.targets = None;
        log.retired_bytes = 0;
        log.releases += 1;
    }

    fn recover(&mut self) -> Result<(), Failure> {
        let mut log = self.shared.log();
        log.fault(Step::Recover)?;
        log.resident.clear();
        log.layers.clear();
        log.forget_pixels();
        log.targets = None;
        log.retired_bytes = 0;
        log.gpu_pending = None;
        log.recoveries += 1;
        Ok(())
    }

    fn memory(&self) -> GpuMemory {
        self.shared.log().memory()
    }

    fn layer_settings(&self) -> Option<LayerSettings> {
        self.shared.log().layer_settings
    }
}

impl FakeControl {
    /// Every frame submitted, in order.
    pub fn frames(&self) -> Vec<FakeFrame> {
        self.shared.log().frames.clone()
    }

    /// The latest frame submitted.
    pub fn last_frame(&self) -> Option<FakeFrame> {
        self.shared.log().frames.last().cloned()
    }

    /// How many frames were submitted.
    pub fn frame_count(&self) -> usize {
        self.shared.log().frames.len()
    }

    /// Every upload, in order.
    pub fn uploads(&self) -> Vec<FakeRobot> {
        self.shared.log().uploads.clone()
    }

    /// Every robot retired, in order.
    pub fn retired(&self) -> Vec<FakeRobot> {
        self.shared.log().retired.clone()
    }

    /// The robots uploaded and neither retired nor released since.
    pub fn resident(&self) -> Vec<FakeRobot> {
        self.shared.log().resident.clone()
    }

    /// The layers the fake holds for the robot of `key` and `generation`.
    pub fn layers(&self, key: &str, generation: u64) -> Option<FakeLayers> {
        self.shared
            .log()
            .layers
            .get(&(key.to_owned(), generation))
            .cloned()
    }

    /// Keeps, from now on, the pixels of every layer uploaded or given
    /// pixels, while it stays resident, for [`FakeControl::pixels`]. Off by
    /// default, as most tests give the stage stand-in pixels and look only
    /// at which layers are resident.
    pub fn keep_pixels(&self) {
        self.shared.log().pixels.get_or_insert_with(HashMap::new);
    }

    /// The pixels the robot of `key` and `generation` holds for binding or
    /// talking-face slot `slot` ([`avatar_3d::model::texture_slots`]), if
    /// it is resident and they were kept ([`FakeControl::keep_pixels`]).
    pub fn pixels(&self, key: &str, generation: u64, slot: usize) -> Option<Vec<u8>> {
        self.shared
            .log()
            .pixels
            .as_ref()?
            .get(&(key.to_owned(), generation))?
            .get(&slot)
            .cloned()
    }

    /// Every change to a robot's layers, in order.
    pub fn layer_changes(&self) -> Vec<FakeLayerChange> {
        self.shared.log().layer_changes.clone()
    }

    /// The bytes of every resident layer, without mip levels.
    pub fn layer_bytes(&self) -> u64 {
        self.shared.log().layer_bytes()
    }

    /// How many times the stage released everything.
    pub fn releases(&self) -> usize {
        self.shared.log().releases
    }

    /// How many times the stage recovered the device.
    pub fn recoveries(&self) -> usize {
        self.shared.log().recoveries
    }

    /// The memory the fake counts: per resident robot [`FAKE_ROBOT_BYTES`]
    /// and its layers' bytes, the layers replaced or given back since the
    /// latest frame began, and 8 bytes per pixel of the frame targets.
    pub fn memory_bytes(&self) -> u64 {
        self.shared.log().memory_bytes()
    }

    /// The memory the fake counts, by kind.
    pub fn memory(&self) -> GpuMemory {
        self.shared.log().memory()
    }

    /// Makes the next call at `step` fail with `failure`, once.
    pub fn fail(&self, step: Step, failure: Failure) {
        self.shared.log().faults.push((step, failure));
    }

    /// Has the fake report `settings` as the settings of the layer it
    /// draws on ([`Renderer::layer_settings`]) from now on; `None`, the
    /// default, for no layer. The stage reads them when it is made and
    /// after each recovery, as it reads a real renderer's.
    pub fn set_layer_settings(&self, settings: Option<LayerSettings>) {
        self.shared.log().layer_settings = settings;
    }

    /// The GPU times the next finished frames take, in order; after them,
    /// [`FAKE_GPU_SECONDS`]. Each is reported with the frame after.
    pub fn script_gpu_times(&self, seconds: &[f64]) {
        self.shared.log().gpu_script.extend(seconds);
    }

    /// How long the next frames' [`Renderer::begin`] block, in order, as a
    /// surface's acquire blocks while no drawable is free; each begin
    /// returns the time it blocked. After them, a begin does not block. A
    /// fake drawing images has no drawable to wait for and never blocks.
    pub fn script_acquire_waits(&self, waits: &[Duration]) {
        self.shared.log().acquire_script.extend(waits);
    }

    /// Holds every frame at its present or read-back until
    /// [`FakeControl::release_finish`].
    pub fn hold_finish(&self) {
        self.shared.finish.lock().held = true;
    }

    /// Lets held frames go on.
    pub fn release_finish(&self) {
        self.shared.finish.lock().held = false;
        self.shared.finish.changed.notify_all();
    }

    /// Waits until a frame is held at its present or read-back, for at most
    /// `timeout`; whether one is.
    pub fn wait_held(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut state = self.shared.finish.lock();
        while state.waiting == 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            state = self
                .shared
                .finish
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }
}
