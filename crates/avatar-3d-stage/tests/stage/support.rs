//! The harness: genomes, a builder tests can hold, and a stage over the
//! fake renderer with a frame clock.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use avatar_3d::model::{texture_slots, BuildOptions, Model, MoodSet, TextureContent};
use avatar_3d::motion::{ActorState, Pose};
use avatar_3d::robot::{build_at, build_with, Version};
use avatar_3d_stage::fake::{FakeControl, FakeFrame, FakeItem, FakeRenderer};
use avatar_3d_stage::{
    BuildMode, BuildRequest, Builder, CreatureBuilder, CreatureSpec, Event, FaceRequest, Footprint,
    JobInfo, LayersRequest, LayoutRequest, Plaza, RenderStatus, Stage, StageOptions, Target, Work,
    KNITTED_TOYS, PIXEL_CRITTERS, SMALL_ROBOTS, SMALL_ROBOTS_VERSION, SPROUTS, WILD, WILD_PLUS,
};
use avatar_small_robots::{Mood, GENOME_LEN};
use avatar_svg::wild::Generation;

/// How long a test waits for a build or a frame before it fails.
pub const WAIT: Duration = Duration::from_secs(60);

/// One frame at 60 Hz.
pub const TICK: f64 = 1.0 / 60.0;

/// The most frames [`Harness::until`] renders before it fails. Every job
/// lands in the frame after it is asked for, so waits end in a few frames.
pub const UNTIL_FRAMES: usize = 1000;

/// A genome from a seed, by xorshift.
pub fn genome(seed: u32) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9).wrapping_add(0x7F4A_7C15) | 1;
    (0..GENOME_LEN)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x >> 24) as u8
        })
        .collect()
}

/// The first bytes of a genome, which tell the tests' genomes apart.
pub fn tag(genome: &[u8]) -> [u8; 8] {
    genome[..8]
        .try_into()
        .expect("a genome is longer than 8 bytes")
}

/// A small robot with the genome of `seed`.
pub fn spec(key: &str, seed: u32) -> CreatureSpec {
    CreatureSpec::small_robot(key, genome(seed))
}

/// The untextured robot a genome builds, built once per genome.
pub fn robot(genome: &[u8]) -> Model {
    model(SMALL_ROBOTS, SMALL_ROBOTS_VERSION, genome)
}

/// The untextured creature a genome builds as `avatar_type` at
/// `avatar_version`, built once per type, version and genome: a small
/// robot, a Wild++ creature, a Pixel critter or a Sprout at version 1 to 4, a
/// Wild creature at version 3 to 6, or a Knitted toy at version 1 to 3.
pub fn model(avatar_type: &str, avatar_version: u32, genome: &[u8]) -> Model {
    (*cached(avatar_type, avatar_version, genome)).clone()
}

fn cached(avatar_type: &str, avatar_version: u32, genome: &[u8]) -> Arc<Model> {
    type Cache = HashMap<(String, u32, Vec<u8>), Arc<Model>>;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let lock = || cache.lock().unwrap_or_else(PoisonError::into_inner);
    let id = (avatar_type.to_owned(), avatar_version, genome.to_vec());
    if let Some(model) = lock().get(&id) {
        return Arc::clone(model);
    }
    let genome_array: &[u8; GENOME_LEN] = genome.try_into().expect("a full genome");
    let model = Arc::new(fresh(avatar_type, avatar_version, genome_array));
    Arc::clone(lock().entry(id).or_insert(model))
}

/// The untextured creature a genome builds as `avatar_type` at
/// `avatar_version`, built afresh, so no other test's call has worked out
/// its reach box.
pub fn fresh(avatar_type: &str, avatar_version: u32, genome: &[u8]) -> Model {
    let genome: &[u8; GENOME_LEN] = genome.try_into().expect("a full genome");
    let untextured = BuildOptions::untextured();
    match (avatar_type, avatar_version) {
        (SMALL_ROBOTS, SMALL_ROBOTS_VERSION) => build_with(genome, untextured),
        (SMALL_ROBOTS, 2) => build_at(genome, Version::V2, untextured),
        (SMALL_ROBOTS, 3) => build_at(genome, Version::V3, untextured),
        (SMALL_ROBOTS, 4) => build_at(genome, Version::V4, untextured),
        (WILD, 3..=6) => {
            let generation = match avatar_version {
                3 => Generation::V3,
                4 => Generation::V4,
                5 => Generation::V5,
                _ => Generation::V6,
            };
            avatar_3d::wild::build_with(genome, generation, untextured)
                .expect("the Wild creature builds")
        }
        (WILD_PLUS, 1..=4) => {
            let version = match avatar_version {
                1 => avatar_wild_plus::Version::V1,
                2 => avatar_wild_plus::Version::V2,
                3 => avatar_wild_plus::Version::V3,
                _ => avatar_wild_plus::Version::V4,
            };
            avatar_3d::wild_plus::build_with(genome, version, untextured)
                .expect("the Wild++ creature builds")
        }
        (PIXEL_CRITTERS, 1..=4) => {
            let version = match avatar_version {
                1 => avatar_3d::pixel_critters::Version::V1,
                2 => avatar_3d::pixel_critters::Version::V2,
                3 => avatar_3d::pixel_critters::Version::V3,
                _ => avatar_3d::pixel_critters::Version::V4,
            };
            avatar_3d::pixel_critters::build_with(genome, version, untextured)
        }
        (SPROUTS, 1..=4) => {
            let version = match avatar_version {
                1 => avatar_sprouts::Version::V1,
                2 => avatar_sprouts::Version::V2,
                3 => avatar_sprouts::Version::V3,
                _ => avatar_sprouts::Version::V4,
            };
            avatar_3d::sprouts::build_with(genome, version, untextured).expect("the Sprout builds")
        }
        (KNITTED_TOYS, 1..=3) => {
            let version = match avatar_version {
                1 => avatar_knitted_toys::layout::Version::V1,
                2 => avatar_knitted_toys::layout::Version::V2,
                _ => avatar_knitted_toys::layout::Version::V3,
            };
            avatar_3d::knitted_toys::build_with(genome, version, untextured)
                .expect("the Knitted toy builds")
        }
        other => panic!("the tests build no {other:?} creature"),
    }
}

/// Works out the reach box of the robot `genome` builds once, so the
/// robots the test builder makes from it carry it, as the stage's own
/// builder's robots do, and the frame thread never works it out.
pub fn warm_reach(genome: &[u8]) {
    let _ = cached(SMALL_ROBOTS, SMALL_ROBOTS_VERSION, genome).reach();
}

/// Works out the reach box of the creature of this type, version and
/// genome once, as [`warm_reach`] does a robot's.
pub fn warm_reach_of(avatar_type: &str, avatar_version: u32, genome: &[u8]) {
    let _ = cached(avatar_type, avatar_version, genome).reach();
}

/// The mood whose face set a binding belongs to, as the stage keeps it: a
/// face's, a stalk eye's or a Wild++ front surface's; `None` for marks,
/// chests and hides.
pub fn binding_mood(content: TextureContent) -> Option<Mood> {
    content.mood()
}

/// Stand-in pixels, `px` × `px` RGBA8 of zeros, for each binding of
/// `robot` that is a mark, a chest, a hide, or a head face, stalk eye or
/// front surface of one of `moods`.
pub fn stand_in_pixels(robot: &Model, moods: MoodSet, px: u32) -> Vec<(usize, Vec<u8>)> {
    robot
        .textures
        .iter()
        .enumerate()
        .filter(|(_, t)| binding_mood(t.binding.content).is_none_or(|m| moods.contains(m)))
        .map(|(i, _)| (i, vec![0; 4 * px as usize * px as usize]))
        .collect()
}

/// `model` with stand-in pixels at `px` for its shaded layers and the face
/// sets of `moods`, as a build rasterizing those moods at that edge has:
/// on a robot its marks, its chest and the head face and stalk eyes of
/// those moods.
pub fn textured_model(mut model: Model, moods: MoodSet, px: u32) -> Model {
    let pixels = stand_in_pixels(&model, moods, px);
    for texture in &mut model.textures {
        texture.px = px;
    }
    for (i, p) in pixels {
        model.textures[i].pixels = Some(p);
    }
    model
}

/// `model` as a build at knit detail size `detail` makes it: a Knitted
/// toy's says its faces are drawn at that size, as the stage's own
/// builder's do; any other model is unchanged.
pub fn drawn_at(mut model: Model, detail: u32) -> Model {
    if let Some(toy) = model.knitted_toys.as_mut() {
        toy.detail_px = detail;
    }
    model
}

/// The pose a fresh actor in `mood`, with `status_loop` started at `t0`,
/// has at `t`, as the stage starts a robot that appears at `t0`.
pub fn fresh_pose(
    seed: u32,
    mood: Mood,
    status_loop: Option<avatar_3d::motion::StatusLoop>,
    t0: f64,
    t: f64,
) -> Pose {
    let robot = robot(&genome(seed));
    let mut actor = ActorState::new(&robot, mood);
    if status_loop.is_some() {
        actor.set_loop(t0, status_loop);
    }
    actor.evaluate(&robot, t)
}

/// One call of the test builder.
#[derive(Clone, Debug, PartialEq)]
pub struct BuildCall {
    pub key: String,
    pub generation: u64,
    /// The creature type and version the request named.
    pub kind: (String, u32),
    pub tag: [u8; 8],
    pub mood: Mood,
    pub px: u32,
    /// The knit detail size the request named.
    pub detail: u32,
    /// Whether its robot waits in the stage's queue, or was taken.
    pub finished: bool,
}

/// What a texture call of the test builder rasterized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureWork {
    /// One mood's face set.
    Faces(Mood),
    /// The marks, chest and these face sets at a new edge.
    Layers(MoodSet),
    /// One mood's talking faces.
    Talk(Mood),
}

/// One texture call of the test builder: a face set or a new edge.
#[derive(Clone, Debug, PartialEq)]
pub struct TextureCall {
    pub key: String,
    pub generation: u64,
    /// The creature type and version the request named.
    pub kind: (String, u32),
    pub work: TextureWork,
    pub px: u32,
    /// The knit detail size the request named.
    pub detail: u32,
    /// Whether its pixels wait in the stage's queue, or were taken.
    pub finished: bool,
}

/// One plaza layout of the test builder.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutCall {
    pub job: u64,
    /// The robots placed, by key and generation, in order.
    pub robots: Vec<(String, u64)>,
    pub prints: Vec<Footprint>,
    pub width_px: u32,
    pub height_px: u32,
    /// The placement made, once made.
    pub placed: Option<Plaza>,
    /// Whether it waits in the stage's queue, or was taken.
    pub finished: bool,
}

impl LayoutCall {
    /// Where the layout placed the robot of `key` and `generation`.
    pub fn place(&self, key: &str, generation: u64) -> Option<[f64; 3]> {
        let i = self
            .robots
            .iter()
            .position(|(k, g)| k == key && *g == generation)?;
        Some(self.placed.as_ref()?.offsets[i])
    }
}

/// What a job waits behind.
enum Hold {
    /// The hold on one key's builds.
    Build(String),
    /// The hold on every face set and new edge.
    Textures,
    /// The hold on plaza layouts.
    Layouts,
    /// The hold on framing jobs.
    Frames,
    /// The hold on layers jobs alone, the moves to a new edge or knit
    /// detail size, behind the hold on every texture job.
    Layers,
}

/// A builder whose builds of a key, and whose texture work, can be held,
/// and which logs each call. Its robots carry stand-in pixels.
///
/// It also counts, through the builder hooks, the jobs the stage asked for
/// that have not ended, and those of them waiting behind a hold, so a test
/// can wait until every other job has landed ([`TestBuilder::settle`])
/// and its frames do not depend on how threads are scheduled.
#[derive(Default)]
pub struct TestBuilder {
    state: Mutex<BuilderState>,
    changed: Condvar,
}

#[derive(Default)]
struct BuilderState {
    held: HashSet<String>,
    calls: Vec<BuildCall>,
    textures_held: bool,
    texture_calls: Vec<TextureCall>,
    /// Whether layers jobs are held ([`TestBuilder::hold_layers`]), and
    /// how many wait behind that hold.
    layers_held: bool,
    blocked_layers: usize,
    layouts_held: bool,
    layout_calls: Vec<LayoutCall>,
    /// Places by key that replace the layout's own, when set.
    places: Option<HashMap<String, [f64; 3]>>,
    /// Layout jobs asked for and not ended, and the most there ever were.
    layouts_in_flight: usize,
    most_layouts_in_flight: usize,
    /// Layout jobs asked for so far.
    layouts_asked: usize,
    /// Jobs asked for that have neither landed nor been dropped.
    pending: usize,
    /// Builds waiting behind a hold, by key, and texture and layout jobs
    /// waiting behind theirs. A job counts as blocked only while its hold
    /// stands: the moment a hold is released its jobs count as running,
    /// before their threads wake.
    blocked_builds: HashMap<String, usize>,
    blocked_textures: usize,
    blocked_layouts: usize,
    /// Whether builds leave the reach box and stage camera unknown unless
    /// the request is staged, as the stage's own builder does, instead of
    /// working them out for every build.
    framed_only_staged: bool,
    /// Framing jobs asked for, by key and generation; how many have landed;
    /// whether they are held, and how many wait behind that hold.
    frames_asked: Vec<(String, u64)>,
    frames_landed: usize,
    frames_held: bool,
    blocked_frames: usize,
    /// Each build's request: its key, generation and whether it was staged.
    staged: Vec<(String, u64, bool)>,
    /// Whether builds, face sets, talking faces and layers are made by the
    /// stage's own builder, [`CreatureBuilder`], instead of with stand-in
    /// pixels ([`TestBuilder::use_creature_builder`]).
    real: bool,
    /// What each texture call made while `real`, by its index among the
    /// texture calls.
    results: HashMap<usize, Arc<Pixels>>,
    /// Whether every later build has its talking cleared and makes no
    /// talking faces ([`TestBuilder::clear_talking`]).
    talk_cleared: bool,
    /// Whether every later talking-face job comes back empty
    /// ([`TestBuilder::empty_talking`]).
    talk_empty: bool,
}

/// Pixels of some bindings or talking faces, each with its index.
pub type Pixels = Vec<(usize, Vec<u8>)>;

impl BuilderState {
    /// The jobs still held.
    fn blocked(&self) -> usize {
        let builds: usize = self
            .blocked_builds
            .iter()
            .filter(|(key, _)| self.held.contains(*key))
            .map(|(_, n)| n)
            .sum();
        let textures = if self.textures_held {
            self.blocked_textures
        } else {
            0
        };
        let layouts = if self.layouts_held {
            self.blocked_layouts
        } else {
            0
        };
        let frames = if self.frames_held {
            self.blocked_frames
        } else {
            0
        };
        let layers = if self.layers_held {
            self.blocked_layers
        } else {
            0
        };
        builds + textures + layouts + frames + layers
    }

    /// Marks the call that made `job` finished: its result is in the
    /// stage's queue.
    fn finish(&mut self, job: &JobInfo<'_>) {
        if job.work == Work::Frame {
            self.frames_landed += 1;
            return;
        }
        let texture = match job.work {
            Work::Faces { mood } => Some(TextureWork::Faces(mood)),
            Work::Layers { moods } => Some(TextureWork::Layers(moods)),
            Work::Talk { mood } => Some(TextureWork::Talk(mood)),
            _ => None,
        };
        let finished = match (job.work, texture) {
            (Work::Layout, _) => self
                .layout_calls
                .iter_mut()
                .find(|c| c.job == job.generation)
                .map(|c| &mut c.finished),
            (_, None) => self
                .calls
                .iter_mut()
                .find(|c| !c.finished && c.key == job.key && c.generation == job.generation)
                .map(|c| &mut c.finished),
            (_, Some(work)) => self
                .texture_calls
                .iter_mut()
                .find(|c| {
                    !c.finished
                        && c.key == job.key
                        && c.generation == job.generation
                        && c.work == work
                        && c.px == job.texture_px
                        && c.detail == job.knit_detail_px
                })
                .map(|c| &mut c.finished),
        };
        *finished.expect("a job that landed was logged when it ran") = true;
    }
}

impl Builder for TestBuilder {
    fn build(&self, request: &BuildRequest<'_>) -> Model {
        {
            let mut state = self.lock();
            state.calls.push(BuildCall {
                key: request.key.to_owned(),
                generation: request.generation,
                kind: (request.avatar_type.to_owned(), request.avatar_version),
                tag: tag(request.genome),
                mood: request.mood,
                px: request.texture_px,
                detail: request.knit_detail_px,
                finished: false,
            });
            self.changed.notify_all();
            let key = request.key.to_owned();
            state
                .staged
                .push((key.clone(), request.generation, request.staged));
            self.wait_while(state, Hold::Build(key));
        }
        let (avatar_type, avatar_version) = (request.avatar_type, request.avatar_version);
        if self.lock().real {
            let mut model = CreatureBuilder.build(request);
            model.motion.talks &= !self.lock().talk_cleared;
            return model;
        }
        if self.lock().framed_only_staged {
            // As the stage's own builder does: a model of its own, framed
            // only when its key is staged.
            let model = drawn_at(
                textured_model(
                    fresh(avatar_type, avatar_version, request.genome),
                    MoodSet::NONE.with(request.mood),
                    request.texture_px,
                ),
                request.knit_detail_px,
            );
            let _ = model.bound();
            if request.staged {
                let _ = model.camera();
            }
            return model;
        }
        // So no frame works the reach box out.
        warm_reach_of(avatar_type, avatar_version, request.genome);
        drawn_at(
            textured_model(
                model(avatar_type, avatar_version, request.genome),
                MoodSet::NONE.with(request.mood),
                request.texture_px,
            ),
            request.knit_detail_px,
        )
    }

    fn layout(&self, request: &LayoutRequest<'_>) -> Plaza {
        {
            let mut state = self.lock();
            state.layout_calls.push(LayoutCall {
                job: request.job,
                robots: request.robots.to_vec(),
                prints: request.prints.to_vec(),
                width_px: request.width_px,
                height_px: request.height_px,
                placed: None,
                finished: false,
            });
            self.changed.notify_all();
            self.wait_while(state, Hold::Layouts);
        }
        let mut placed = request.lay_out();
        let mut state = self.lock();
        if let Some(places) = &state.places {
            for (i, (key, _)) in request.robots.iter().enumerate() {
                if let Some(place) = places.get(key) {
                    placed.offsets[i] = *place;
                }
            }
        }
        let call = state
            .layout_calls
            .iter_mut()
            .find(|c| c.job == request.job)
            .expect("logged above");
        call.placed = Some(placed.clone());
        placed
    }

    fn face_set(&self, request: &FaceRequest<'_>) -> Vec<(usize, Vec<u8>)> {
        let work = TextureWork::Faces(request.mood);
        self.texture_work(
            request.key,
            request.generation,
            (request.avatar_type, request.avatar_version),
            work,
            (request.texture_px, request.knit_detail_px),
            |real| {
                if real {
                    return CreatureBuilder.face_set(request);
                }
                let robot = model(request.avatar_type, request.avatar_version, request.genome);
                stand_in_pixels(&robot, MoodSet::NONE.with(request.mood), request.texture_px)
                    .into_iter()
                    .filter(|(i, _)| binding_mood(robot.textures[*i].binding.content).is_some())
                    .collect()
            },
        )
    }

    fn layers(&self, request: &LayersRequest<'_>) -> Vec<(usize, Vec<u8>)> {
        let work = TextureWork::Layers(request.moods);
        self.texture_work(
            request.key,
            request.generation,
            (request.avatar_type, request.avatar_version),
            work,
            (request.texture_px, request.knit_detail_px),
            |real| {
                if real {
                    return CreatureBuilder.layers(request);
                }
                let robot = model(request.avatar_type, request.avatar_version, request.genome);
                stand_in_pixels(&robot, request.moods, request.texture_px)
            },
        )
    }

    fn talking_faces(&self, request: &FaceRequest<'_>) -> Vec<(usize, Vec<u8>)> {
        let work = TextureWork::Talk(request.mood);
        let px = request.texture_px as usize;
        let empty = {
            let state = self.lock();
            state.talk_cleared || state.talk_empty
        };
        self.texture_work(
            request.key,
            request.generation,
            (request.avatar_type, request.avatar_version),
            work,
            (request.texture_px, request.knit_detail_px),
            |real| {
                if empty {
                    return Vec::new();
                }
                if real {
                    return CreatureBuilder.talking_faces(request);
                }
                let robot = model(request.avatar_type, request.avatar_version, request.genome);
                // As the stage's own builder, none for a face without a
                // mouth.
                let count = if robot.motion.talks {
                    texture_slots(&robot) - robot.textures.len()
                } else {
                    0
                };
                (0..count).map(|k| (k, vec![0; 4 * px * px])).collect()
            },
        )
    }

    fn frame(&self, model: &Model) {
        let state = self.lock();
        self.wait_while(state, Hold::Frames);
        let _ = model.camera();
    }

    fn asked(&self, job: &JobInfo<'_>) {
        let mut state = self.lock();
        state.pending += 1;
        if job.work == Work::Frame {
            state
                .frames_asked
                .push((job.key.to_owned(), job.generation));
        }
        if job.work == Work::Layout {
            state.layouts_asked += 1;
            state.layouts_in_flight += 1;
            state.most_layouts_in_flight =
                state.most_layouts_in_flight.max(state.layouts_in_flight);
        }
        drop(state);
        self.changed.notify_all();
    }

    fn landed(&self, job: &JobInfo<'_>) {
        let mut state = self.lock();
        state.finish(job);
        state.pending -= 1;
        if job.work == Work::Layout {
            state.layouts_in_flight -= 1;
        }
        drop(state);
        self.changed.notify_all();
    }

    fn dropped(&self, job: &JobInfo<'_>) {
        let mut state = self.lock();
        state.pending -= 1;
        if job.work == Work::Layout {
            state.layouts_in_flight -= 1;
        }
        drop(state);
        self.changed.notify_all();
    }
}

impl TestBuilder {
    /// Places each listed key at its place in every later layout, instead
    /// of where the layout puts it; the layout's camera stays.
    pub fn place(&self, places: &[(&str, [f64; 3])]) {
        self.lock().places = Some(
            places
                .iter()
                .map(|(key, place)| ((*key).to_owned(), *place))
                .collect(),
        );
    }

    /// The most layout jobs ever asked for and not ended at once.
    pub fn most_layouts_in_flight(&self) -> usize {
        self.lock().most_layouts_in_flight
    }

    /// How many layout jobs the stage has asked for. The stage asks on the
    /// frame thread, so after a render call this counts the jobs that call
    /// started.
    pub fn layouts_asked(&self) -> usize {
        self.lock().layouts_asked
    }

    fn lock(&self) -> MutexGuard<'_, BuilderState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits, counted as blocked, while `hold` stands.
    fn wait_while(&self, mut state: MutexGuard<'_, BuilderState>, hold: Hold) {
        let held = |s: &BuilderState| match &hold {
            Hold::Build(key) => s.held.contains(key),
            Hold::Textures => s.textures_held,
            Hold::Layouts => s.layouts_held,
            Hold::Frames => s.frames_held,
            Hold::Layers => s.layers_held,
        };
        if !held(&state) {
            return;
        }
        match &hold {
            Hold::Build(key) => *state.blocked_builds.entry(key.clone()).or_default() += 1,
            Hold::Textures => state.blocked_textures += 1,
            Hold::Layouts => state.blocked_layouts += 1,
            Hold::Frames => state.blocked_frames += 1,
            Hold::Layers => state.blocked_layers += 1,
        }
        self.changed.notify_all();
        while held(&state) {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        match &hold {
            Hold::Build(key) => {
                *state
                    .blocked_builds
                    .get_mut(key)
                    .expect("counted when it began to wait") -= 1;
            }
            Hold::Textures => state.blocked_textures -= 1,
            Hold::Layouts => state.blocked_layouts -= 1,
            Hold::Frames => state.blocked_frames -= 1,
            Hold::Layers => state.blocked_layers -= 1,
        }
    }

    /// Waits until every job the stage asked for has landed or been
    /// dropped, but those waiting behind a hold that still stands. The
    /// next render call then takes every result there is to take.
    pub fn settle(&self) {
        let deadline = Instant::now() + WAIT;
        let mut state = self.lock();
        while state.pending > state.blocked() {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero(),
                "timed out waiting for {} jobs to land",
                state.pending - state.blocked()
            );
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Holds every build of `key` until [`TestBuilder::release`].
    pub fn hold(&self, key: &str) {
        self.lock().held.insert(key.to_owned());
    }

    pub fn release(&self, key: &str) {
        self.lock().held.remove(key);
        self.changed.notify_all();
    }

    /// Lets every held build go on.
    pub fn release_all(&self) {
        let mut state = self.lock();
        state.held.clear();
        state.textures_held = false;
        state.layouts_held = false;
        state.frames_held = false;
        state.layers_held = false;
        drop(state);
        self.changed.notify_all();
    }

    /// Holds every plaza layout until [`TestBuilder::release_layouts`].
    pub fn hold_layouts(&self) {
        self.lock().layouts_held = true;
    }

    /// Builds every later model as the stage's own builder does: framed
    /// only when its key is staged, from a model of its own.
    pub fn frame_only_staged(&self) {
        self.lock().framed_only_staged = true;
    }

    /// Holds every framing job until [`TestBuilder::release_frames`].
    pub fn hold_frames(&self) {
        self.lock().frames_held = true;
    }

    pub fn release_frames(&self) {
        self.lock().frames_held = false;
        self.changed.notify_all();
    }

    /// The framing jobs asked for so far, by key and generation, and how
    /// many of them have landed.
    pub fn frames(&self) -> (Vec<(String, u64)>, usize) {
        let state = self.lock();
        (state.frames_asked.clone(), state.frames_landed)
    }

    /// Each build's key, generation and whether it was asked for while its
    /// key was staged.
    pub fn staged_builds(&self) -> Vec<(String, u64, bool)> {
        self.lock().staged.clone()
    }

    pub fn release_layouts(&self) {
        self.lock().layouts_held = false;
        self.changed.notify_all();
    }

    /// Every layout call so far.
    pub fn layout_calls(&self) -> Vec<LayoutCall> {
        self.lock().layout_calls.clone()
    }

    /// The layout call of job `job`.
    pub fn layout_call(&self, job: u64) -> LayoutCall {
        self.layout_calls()
            .into_iter()
            .find(|c| c.job == job)
            .unwrap_or_else(|| panic!("layout job {job} ran"))
    }

    /// Waits until the layout calls satisfy `done`.
    pub fn wait_for_layouts(&self, what: &str, done: impl Fn(&[LayoutCall]) -> bool) {
        let deadline = Instant::now() + WAIT;
        let mut state = self.lock();
        while !done(&state.layout_calls) {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "timed out waiting for {what}");
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Holds every face set and new edge until
    /// [`TestBuilder::release_textures`].
    pub fn hold_textures(&self) {
        self.lock().textures_held = true;
    }

    pub fn release_textures(&self) {
        self.lock().textures_held = false;
        self.changed.notify_all();
    }

    /// Holds every layers job, a move to a new edge or knit detail size,
    /// until [`TestBuilder::release_layers`], whether or not every texture
    /// job is held too: face sets and talking faces then land without it.
    pub fn hold_layers(&self) {
        self.lock().layers_held = true;
    }

    pub fn release_layers(&self) {
        self.lock().layers_held = false;
        self.changed.notify_all();
    }

    /// Every texture call so far.
    pub fn texture_calls(&self) -> Vec<TextureCall> {
        self.lock().texture_calls.clone()
    }

    /// Waits until the texture calls satisfy `done`.
    pub fn wait_for_textures(&self, what: &str, done: impl Fn(&[TextureCall]) -> bool) {
        let deadline = Instant::now() + WAIT;
        let mut state = self.lock();
        while !done(&state.texture_calls) {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "timed out waiting for {what}");
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Logs a texture call at edge and knit detail size `(px, detail)`,
    /// waits while texture work is held, then makes its pixels with `make`,
    /// told whether to make them with the stage's own builder; those it
    /// keeps, for [`TestBuilder::texture_results`].
    fn texture_work(
        &self,
        key: &str,
        generation: u64,
        kind: (&str, u32),
        work: TextureWork,
        (px, detail): (u32, u32),
        make: impl FnOnce(bool) -> Pixels,
    ) -> Pixels {
        let (index, real) = {
            let mut state = self.lock();
            let index = state.texture_calls.len();
            state.texture_calls.push(TextureCall {
                key: key.to_owned(),
                generation,
                kind: (kind.0.to_owned(), kind.1),
                work,
                px,
                detail,
                finished: false,
            });
            self.changed.notify_all();
            let real = state.real;
            self.wait_while(state, Hold::Textures);
            if matches!(work, TextureWork::Layers(_)) {
                self.wait_while(self.lock(), Hold::Layers);
            }
            (index, real)
        };
        let pixels = make(real);
        if real {
            self.lock().results.insert(index, Arc::new(pixels.clone()));
        }
        pixels
    }

    /// Makes every later build, face set, talking face and layer with the
    /// stage's own builder, [`CreatureBuilder`], and keeps what each
    /// texture call made, so a test checks the pixels the stage was given
    /// against each type's own builder.
    pub fn use_creature_builder(&self) {
        self.lock().real = true;
    }

    /// Builds every later creature made with the stage's own builder
    /// ([`TestBuilder::use_creature_builder`]) as one whose face draws no
    /// mouth: its model says it does not talk, and its talking faces come
    /// back empty.
    pub fn clear_talking(&self) {
        self.lock().talk_cleared = true;
    }

    /// Makes every later talking-face job come back empty, as for a face
    /// that draws no mouth, whatever the creature's model says.
    pub fn empty_talking(&self) {
        self.lock().talk_empty = true;
    }

    /// Every texture call made with the stage's own builder
    /// ([`TestBuilder::use_creature_builder`]) that has made its pixels,
    /// with those pixels, in the order the calls were made.
    pub fn texture_results(&self) -> Vec<(TextureCall, Arc<Pixels>)> {
        let state = self.lock();
        let mut out: Vec<_> = state
            .results
            .iter()
            .map(|(i, pixels)| (*i, state.texture_calls[*i].clone(), Arc::clone(pixels)))
            .collect();
        out.sort_by_key(|(i, _, _)| *i);
        out.into_iter().map(|(_, call, p)| (call, p)).collect()
    }

    /// Every call so far.
    pub fn calls(&self) -> Vec<BuildCall> {
        self.lock().calls.clone()
    }

    /// The calls for `key`.
    pub fn calls_for(&self, key: &str) -> Vec<BuildCall> {
        self.calls().into_iter().filter(|c| c.key == key).collect()
    }

    /// Waits until the calls satisfy `done`.
    pub fn wait_for(&self, what: &str, done: impl Fn(&[BuildCall]) -> bool) {
        let deadline = Instant::now() + WAIT;
        let mut state = self.lock();
        while !done(&state.calls) {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "timed out waiting for {what}");
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

/// A stage over the fake renderer, the builder it uses, and the host's
/// clock.
pub struct Harness {
    pub stage: Stage<FakeRenderer>,
    pub fake: FakeControl,
    pub builder: Arc<TestBuilder>,
    pub target: Target,
    /// The `target_time` of the latest call.
    pub t: f64,
    /// Every event drained by [`Harness::frame`] so far.
    pub events: Vec<Event>,
}

/// The frame size every harness starts with.
pub const WIDTH: u32 = 64;
pub const HEIGHT: u32 = 48;

/// A harness over `build`. Under [`BuildMode::Workers`] it starts four
/// workers, so a job waiting behind a hold never keeps another job from
/// starting, which [`TestBuilder::settle`] relies on.
pub fn harness(target: Target, build: BuildMode) -> Harness {
    harness_with(target, build, 4, true)
}

pub fn harness_with(target: Target, build: BuildMode, threads: usize, timestamps: bool) -> Harness {
    let (renderer, fake) = FakeRenderer::new(target, timestamps);
    let builder = Arc::new(TestBuilder::default());
    let options = StageOptions {
        build,
        build_threads: threads,
    };
    let stage = Stage::with_builder(
        renderer,
        WIDTH,
        HEIGHT,
        1.0,
        options,
        Arc::clone(&builder) as Arc<dyn Builder>,
    )
    .expect("a valid scale");
    Harness {
        stage,
        fake,
        builder,
        target,
        t: 100.0,
        events: Vec::new(),
    }
}

impl Drop for Harness {
    /// Lets held builds and frames go, so a failed test's stage can be
    /// dropped instead of waiting for them forever.
    fn drop(&mut self) {
        self.builder.release_all();
        self.fake.release_finish();
    }
}

/// Lets frames held at their finish go when dropped, so a failed
/// assertion inside a thread scope does not leave the scope waiting for a
/// held render call.
pub struct Unblock<'a>(pub &'a FakeControl);

impl Drop for Unblock<'_> {
    fn drop(&mut self) {
        self.0.release_finish();
    }
}

impl Harness {
    /// A render call at `t` to the harness's target, and the events it
    /// left. It first waits until every job asked for has landed, but those
    /// held, so what the call draws never depends on how the workers were
    /// scheduled: a job lands in the first call after it was asked for or
    /// released.
    pub fn render_at(&mut self, t: f64) -> Result<(), RenderStatus> {
        self.builder.settle();
        self.t = t;
        let result = match self.target {
            Target::Surface => self.stage.render_to_surface(t),
            Target::Image => self.stage.render_to_image(t).map(|_| ()),
            Target::Texture => unreachable!("only a wgpu stage draws into a host's texture"),
        };
        self.events.extend(self.stage.events());
        result
    }

    /// A render call one 60 Hz tick after the last.
    pub fn frame(&mut self) -> Result<(), RenderStatus> {
        self.render_at(self.t + TICK)
    }

    /// A render call `dt` seconds after the last, which must draw.
    pub fn step(&mut self, dt: f64) {
        let t = self.t + dt;
        self.render_at(t).expect("the frame draws");
    }

    /// The item drawn for `key` in the latest frame.
    pub fn item(&self, key: &str) -> FakeItem {
        self.last()
            .and_then(|f| f.item(key).cloned())
            .unwrap_or_else(|| panic!("{key} is drawn"))
    }

    /// Lets held texture work go; the next render call takes what it made.
    pub fn land_textures(&self) {
        self.builder.release_textures();
    }

    /// Renders frames until `done` holds, at most [`UNTIL_FRAMES`].
    pub fn until(&mut self, what: &str, done: impl Fn(&Harness) -> bool) {
        for _ in 0..UNTIL_FRAMES {
            self.frame().expect("the frame draws");
            if done(self) {
                return;
            }
        }
        panic!("{what} not within {UNTIL_FRAMES} frames");
    }

    /// Renders until the latest frame draws every one of `keys`.
    pub fn until_drawn(&mut self, keys: &[&str]) {
        self.until(&format!("{keys:?} drawn"), |h| {
            h.last()
                .is_some_and(|f| keys.iter().all(|k| f.item(k).is_some()))
        });
    }

    /// Renders until the latest frame draws the latest build asked for
    /// `key`; in the plaza, that waits for a layout placing it.
    pub fn until_latest_drawn(&mut self, key: &str) {
        self.until(&format!("the latest build of {key} drawn"), |h| {
            let latest = h.builder.calls_for(key).last().map(|c| c.generation);
            latest.is_some() && h.drawn_generation(key) == latest
        });
    }

    /// The latest frame submitted.
    pub fn last(&self) -> Option<FakeFrame> {
        self.fake.last_frame()
    }

    /// The generation drawn for `key` in the latest frame.
    pub fn drawn_generation(&self, key: &str) -> Option<u64> {
        self.last()?.item(key).map(|i| i.generation)
    }

    /// The `Ready` events so far, by key.
    pub fn readies(&self, key: &str) -> usize {
        self.events
            .iter()
            .filter(|e| matches!(e, Event::Ready { key: k, .. } if k == key))
            .count()
    }
}
