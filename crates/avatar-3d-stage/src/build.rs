//! Building creatures and rasterizing their textures: on worker threads off
//! the frame thread, or inside the render call that first needs them.

use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use avatar_3d::model::fit::PictureFit;
use avatar_3d::model::{BuildOptions, Model, MoodSet};
use avatar_3d_wgpu::plaza::{Footprint, Plaza};
use avatar_small_robots::{Mood, GENOME_LEN};

use crate::camera::picture_fit;
use crate::layout::{rest_footprint, LaidOut, LayoutJob, LayoutRequest};
use crate::memory::Memory;
use crate::spec::{kind, Kind};

/// Where creatures are built.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BuildMode {
    /// On worker threads. A creature appears in the first frame after its
    /// build lands, which depends on wall-clock time.
    #[default]
    Workers,
    /// Inside the first render call that needs the creature, on the frame
    /// thread, so a script driving the stage with a virtual clock gets the
    /// same frames every run. That call takes as long as its builds.
    Inline,
}

/// How a stage is run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageOptions {
    /// Where robots are built, and the plaza laid out: under
    /// [`BuildMode::Workers`] the plaza has a thread of its own.
    pub build: BuildMode,
    /// How many worker threads build robots under [`BuildMode::Workers`];
    /// at least one is started, besides the plaza's layout thread. By default one less than the machine's
    /// cores, from one to four.
    pub build_threads: usize,
}

impl Default for StageOptions {
    fn default() -> Self {
        let cores = thread::available_parallelism().map_or(1, |n| n.get());
        Self {
            build: BuildMode::Workers,
            build_threads: cores.saturating_sub(1).clamp(1, 4),
        }
    }
}

/// One creature to build.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct BuildRequest<'a> {
    /// The creature's key.
    pub key: &'a str,
    /// The build's generation: a number no other build of the stage has.
    pub generation: u64,
    /// The creature type of the key's latest row, such as
    /// [`crate::SMALL_ROBOTS`], which picks how it is built.
    pub avatar_type: &'a str,
    /// The version of that type the row is drawn at.
    pub avatar_version: u32,
    /// The genome.
    pub genome: &'a [u8; GENOME_LEN],
    /// The key's latest mood when the build was asked for. Its face set is
    /// the only one the build rasterizes, and the creature is first drawn
    /// with it.
    pub mood: Mood,
    /// The edge in pixels every texture of the creature is rasterized at:
    /// a power of two from 64 to 512.
    pub texture_px: u32,
    /// The knit detail size in pixels a Knitted toy's faces are drawn at
    /// ([`avatar_3d::knitted_toys::build_detail`]); 0 for every other type,
    /// whose drawings do not depend on it.
    pub knit_detail_px: u32,
    /// Whether the key was shown alone on the stage
    /// ([`crate::StageView::Stage`]), or its picture's margins were asked
    /// for ([`crate::Stage::picture_margins`]), when the build was asked
    /// for, so the build works out the creature's reach box and stage
    /// camera ([`Model::camera`]) too; the stage then works out its fit to
    /// its picture on the same worker. A creature built for the plaza is
    /// framed only once the host stages it or asks for its margins, by
    /// [`Builder::frame`].
    pub staged: bool,
}

/// One mood's face set to rasterize for a creature already built: on a
/// robot the head face and each stalk eye, on a Wild creature or a Pixel
/// critter its face, on a Wild++ creature its face, each stalk eye and its
/// front surface in that mood, on a Sprout its face and its front surface
/// in that mood, on a Knitted toy its face and each mounted eye, the faces
/// as drawn and blinking; or that mood's talking faces
/// ([`Builder::talking_faces`]).
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct FaceRequest<'a> {
    /// The creature's key.
    pub key: &'a str,
    /// The generation of the creature the set is for.
    pub generation: u64,
    /// The creature type that creature was built as, which picks how its
    /// faces are drawn.
    pub avatar_type: &'a str,
    /// The version of that type it was built at.
    pub avatar_version: u32,
    /// The creature's genome.
    pub genome: &'a [u8; GENOME_LEN],
    /// The mood whose face set to rasterize.
    pub mood: Mood,
    /// The edge in pixels: a power of two from 64 to 512.
    pub texture_px: u32,
    /// The knit detail size in pixels a Knitted toy's faces are drawn at;
    /// 0 for every other type ([`BuildRequest::knit_detail_px`]).
    pub knit_detail_px: u32,
}

/// Every layer a creature keeps on the GPU, rasterized again at a new edge
/// or, for a Knitted toy, a new knit detail size: its shaded layers (a
/// robot's marks and chest drawing, a Wild creature's front marks and the
/// hide on its back, a Wild++ creature's or a Sprout's hide on its back)
/// and the face sets of some moods, a Wild++ creature's or a Sprout's
/// front surface in each of those moods included.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct LayersRequest<'a> {
    /// The creature's key.
    pub key: &'a str,
    /// The generation of the creature the layers are for.
    pub generation: u64,
    /// The creature type that creature was built as, which picks how its
    /// layers are drawn.
    pub avatar_type: &'a str,
    /// The version of that type it was built at.
    pub avatar_version: u32,
    /// The creature's genome.
    pub genome: &'a [u8; GENOME_LEN],
    /// The moods whose face sets to rasterize with the shaded layers.
    pub moods: MoodSet,
    /// The new edge in pixels: a power of two from 64 to 512.
    pub texture_px: u32,
    /// The knit detail size in pixels a Knitted toy's faces are drawn at;
    /// 0 for every other type ([`BuildRequest::knit_detail_px`]).
    pub knit_detail_px: u32,
}

/// Builds creatures for a stage, and rasterizes their textures again when
/// a face set or a new edge is needed. [`CreatureBuilder`] is the one hosts
/// use; tests put another in front of it to hold or count the work.
///
/// Every request names the creature type and version it is for: a build
/// the key's latest row's, and a face set, talking faces or layers the
/// ones the creature they land on was built as. The provided methods draw
/// each type's textures as its own builder in `avatar_3d` does, a small
/// robot's ([`avatar_3d::robot`]), a Wild creature's
/// ([`avatar_3d::wild`]), a Wild++ creature's ([`avatar_3d::wild_plus`]),
/// a Pixel critter's ([`avatar_3d::pixel_critters`]), a Sprout's
/// ([`avatar_3d::sprouts`]) or a Knitted toy's
/// ([`avatar_3d::knitted_toys`], at the request's knit detail size), and
/// nothing for a type or version the stage does not draw.
///
/// Every call may block; each runs on a worker thread unless the stage
/// builds inline. Textures come as `(binding index, pixels)` pairs: the
/// index into [`Model::textures`] and `px` × `px` RGBA8 pixels, as
/// [`avatar_3d::model::Texture::pixels`] holds them.
pub trait Builder: Send + Sync + 'static {
    /// Builds one creature, with the textures of [`BuildRequest::mood`] at
    /// [`BuildRequest::texture_px`].
    fn build(&self, request: &BuildRequest<'_>) -> Model;

    /// Rasterizes one mood's face set: as [`avatar_3d::robot::face_set_at`],
    /// [`avatar_3d::wild::face_set`], [`avatar_3d::wild_plus::face_set`],
    /// [`avatar_3d::pixel_critters::face_set`],
    /// [`avatar_3d::sprouts::face_set`] or
    /// [`avatar_3d::knitted_toys::face_set`] does, by the request's type
    /// and version.
    fn face_set(&self, request: &FaceRequest<'_>) -> Vec<(usize, Vec<u8>)> {
        let (genome, mood, px) = (request.genome, request.mood, request.texture_px);
        match kind(request.avatar_type, request.avatar_version) {
            Some(Kind::SmallRobot(version)) => {
                avatar_3d::robot::face_set_at(genome, version, mood, px)
            }
            Some(Kind::Wild(generation)) => {
                avatar_3d::wild::face_set(genome, generation, mood, px).unwrap_or_default()
            }
            Some(Kind::WildPlus(version)) => {
                avatar_3d::wild_plus::face_set(genome, version, mood, px).unwrap_or_default()
            }
            Some(Kind::PixelCritters(version)) => {
                avatar_3d::pixel_critters::face_set(genome, version, mood, px)
            }
            Some(Kind::Sprouts(version)) => avatar_3d::sprouts::face_set(genome, version, mood, px),
            Some(Kind::KnittedToys(version)) => {
                avatar_3d::knitted_toys::face_set(genome, version, mood, px, request.knit_detail_px)
            }
            None => Vec::new(),
        }
    }

    /// Rasterizes one mood's talking faces: as
    /// [`avatar_3d::robot::talking_faces_at`],
    /// [`avatar_3d::wild::talking_faces`],
    /// [`avatar_3d::wild_plus::talking_faces`],
    /// [`avatar_3d::pixel_critters::talking_faces`],
    /// [`avatar_3d::sprouts::talking_faces`] or
    /// [`avatar_3d::knitted_toys::talking_faces`] does, by the request's
    /// type and version; none for a Wild, Wild++ or Sprouts creature whose
    /// face draws no mouth. Each comes with its talk index
    /// ([`avatar_3d::model::talk_index`]) in place of a binding index.
    fn talking_faces(&self, request: &FaceRequest<'_>) -> Vec<(usize, Vec<u8>)> {
        let (genome, mood, px) = (request.genome, request.mood, request.texture_px);
        match kind(request.avatar_type, request.avatar_version) {
            Some(Kind::SmallRobot(version)) => {
                avatar_3d::robot::talking_faces_at(genome, version, mood, px)
            }
            Some(Kind::Wild(generation)) => {
                avatar_3d::wild::talking_faces(genome, generation, mood, px).unwrap_or_default()
            }
            Some(Kind::WildPlus(version)) => {
                avatar_3d::wild_plus::talking_faces(genome, version, mood, px).unwrap_or_default()
            }
            Some(Kind::PixelCritters(version)) => {
                avatar_3d::pixel_critters::talking_faces(genome, version, mood, px)
            }
            Some(Kind::Sprouts(version)) => {
                avatar_3d::sprouts::talking_faces(genome, version, mood, px)
            }
            Some(Kind::KnittedToys(version)) => avatar_3d::knitted_toys::talking_faces(
                genome,
                version,
                mood,
                px,
                request.knit_detail_px,
            ),
            None => Vec::new(),
        }
    }

    /// Rasterizes the shaded layers and the face sets of
    /// [`LayersRequest::moods`] at a new edge or knit detail size, by
    /// building the creature again with those textures: for a small robot
    /// its marks, chest drawing and those face sets, for a Wild creature its
    /// front marks, its hide on the back and those face sets, for a Wild++
    /// creature or a Sprout its hide on the back and those face sets with
    /// their front surfaces, for a Pixel critter those face sets, and for a
    /// Knitted toy those face sets drawn at the request's knit detail size.
    fn layers(&self, request: &LayersRequest<'_>) -> Vec<(usize, Vec<u8>)> {
        let options = BuildOptions::default()
            .with_texture_px(request.texture_px)
            .with_moods(request.moods);
        let model = match kind(request.avatar_type, request.avatar_version) {
            Some(Kind::SmallRobot(version)) => {
                avatar_3d::robot::build_at(request.genome, version, options)
            }
            Some(Kind::Wild(generation)) => {
                match avatar_3d::wild::build_with(request.genome, generation, options) {
                    Ok(model) => model,
                    Err(_) => return Vec::new(),
                }
            }
            Some(Kind::WildPlus(version)) => {
                match avatar_3d::wild_plus::build_with(request.genome, version, options) {
                    Ok(model) => model,
                    Err(_) => return Vec::new(),
                }
            }
            Some(Kind::PixelCritters(version)) => {
                avatar_3d::pixel_critters::build_with(request.genome, version, options)
            }
            Some(Kind::Sprouts(version)) => {
                match avatar_3d::sprouts::build_with(request.genome, version, options) {
                    Ok(model) => model,
                    Err(_) => return Vec::new(),
                }
            }
            Some(Kind::KnittedToys(version)) => match avatar_3d::knitted_toys::build_detail(
                request.genome,
                version,
                options,
                request.knit_detail_px,
            ) {
                Ok(model) => model,
                Err(_) => return Vec::new(),
            },
            None => return Vec::new(),
        };
        model
            .textures
            .into_iter()
            .enumerate()
            .filter_map(|(i, texture)| texture.pixels.map(|pixels| (i, pixels)))
            .collect()
    }

    /// Places the robots of the plaza, as [`LayoutRequest::lay_out`] does.
    /// A placement must give one place for each robot of the request;
    /// another is discarded.
    fn layout(&self, request: &LayoutRequest<'_>) -> Plaza {
        request.lay_out()
    }

    /// Works out the reach box and stage camera of `model`, a creature
    /// built before without them ([`BuildRequest::staged`]), which the
    /// host has just shown alone on the stage, or whose picture margins it
    /// asked for: [`Model::camera`]. They are kept in the model, which the
    /// frame thread shares, so a frame never works them out itself. The
    /// stage then works out the creature's fit to its picture on the same
    /// worker.
    fn frame(&self, model: &Model) {
        let _ = model.camera();
    }

    /// Told on the frame thread when the stage asks for a job, before any
    /// worker can start it. Does nothing by default.
    ///
    /// With [`Builder::landed`] and [`Builder::dropped`] it lets a test
    /// know when every job asked for has ended, so the next render call
    /// takes each result and the frames do not depend on how threads are
    /// scheduled.
    fn asked(&self, job: &JobInfo<'_>) {
        let _ = job;
    }

    /// Told once a job's result waits in the stage's queue, so the next
    /// render call that gets past its early returns takes it. Does nothing
    /// by default.
    fn landed(&self, job: &JobInfo<'_>) {
        let _ = job;
    }

    /// Told when a job ends without a result: skipped by a worker because
    /// it was no longer wanted or the stage was closing, or panicked. Does
    /// nothing by default.
    fn dropped(&self, job: &JobInfo<'_>) {
        let _ = job;
    }
}

/// The stage's own builder. It builds each creature by its type and
/// version, a small robot with [`avatar_3d::robot`], a Wild creature with
/// [`avatar_3d::wild`], a Wild++ creature with [`avatar_3d::wild_plus`], a
/// Pixel critter with [`avatar_3d::pixel_critters`], a Sprout with
/// [`avatar_3d::sprouts`] and a Knitted toy with
/// [`avatar_3d::knitted_toys`], with the face set of its mood drawn at the
/// edge, and a Knitted toy's at the knit detail size, asked for. On the
/// same thread it works out
/// what frames read of the creature's motion, so no render call, command
/// or read ever waits for it: for a creature built for the plaza the cheap
/// box that holds its reach ([`Model::bound`]), and for one built while its
/// key is staged ([`BuildRequest::staged`]) its reach box and stage camera
/// as well. Other face sets, new edges and a staged creature's framing are
/// made as [`Builder`]'s provided methods make them.
///
/// The stage never asks it to build a row of a type or version it does
/// not draw, which its row check skips; asked anyway, or given a genome
/// whose Wild, Wild++, Sprouts or Knitted toys mesh cannot be built, the
/// build panics, which the stage contains as a build that made nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct CreatureBuilder;

impl Builder for CreatureBuilder {
    fn build(&self, request: &BuildRequest<'_>) -> Model {
        let options = BuildOptions::default()
            .with_texture_px(request.texture_px)
            .with_moods(MoodSet::NONE.with(request.mood));
        let model = match kind(request.avatar_type, request.avatar_version) {
            Some(Kind::SmallRobot(version)) => {
                avatar_3d::robot::build_at(request.genome, version, options)
            }
            Some(Kind::Wild(generation)) => {
                avatar_3d::wild::build_with(request.genome, generation, options).unwrap_or_else(
                    |e| panic!("the Wild creature of {} is not built: {e}", request.key),
                )
            }
            Some(Kind::WildPlus(version)) => {
                avatar_3d::wild_plus::build_with(request.genome, version, options).unwrap_or_else(
                    |e| panic!("the Wild++ creature of {} is not built: {e}", request.key),
                )
            }
            Some(Kind::PixelCritters(version)) => {
                avatar_3d::pixel_critters::build_with(request.genome, version, options)
            }
            Some(Kind::Sprouts(version)) => {
                avatar_3d::sprouts::build_with(request.genome, version, options)
                    .unwrap_or_else(|e| panic!("the Sprout of {} is not built: {e}", request.key))
            }
            Some(Kind::KnittedToys(version)) => avatar_3d::knitted_toys::build_detail(
                request.genome,
                version,
                options,
                request.knit_detail_px,
            )
            .unwrap_or_else(|e| panic!("the Knitted toy of {} is not built: {e}", request.key)),
            None => panic!(
                "the stage builds no {} version {} creature",
                request.avatar_type, request.avatar_version
            ),
        };
        // Each kept in the model, so the frame thread reads them at once:
        // the bound the plaza sizes the layers by, and for a creature shown
        // alone, the stage camera, which samples every reaction and loop.
        let _ = model.bound();
        if request.staged {
            let _ = model.camera();
        }
        model
    }
}

/// What a job makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Work {
    /// A creature, with this mood's face set: [`Builder::build`].
    Build {
        /// The mood whose face set the build rasterizes.
        mood: Mood,
    },
    /// One mood's face set for a robot built before: [`Builder::face_set`].
    Faces {
        /// The mood.
        mood: Mood,
    },
    /// The marks, chest and these face sets at a new edge or, for a
    /// Knitted toy, a new knit detail size: [`Builder::layers`].
    Layers {
        /// The moods whose face sets come along.
        moods: MoodSet,
    },
    /// One mood's talking faces for a robot built before:
    /// [`Builder::talking_faces`].
    Talk {
        /// The mood.
        mood: Mood,
    },
    /// A plaza layout: [`Builder::layout`]. Its [`JobInfo`] has an empty
    /// key, the layout job's number for a generation and a `texture_px` and
    /// `knit_detail_px` of 0.
    Layout,
    /// The reach box and stage camera of a creature built before, now
    /// shown alone or asked for its picture's margins: [`Builder::frame`],
    /// then its fit to its picture ([`crate::picture_fit`]). Its
    /// [`JobInfo`] has a `texture_px` and `knit_detail_px` of 0.
    Frame,
}

/// A job the stage asked its [`Builder`] for, as the builder's hooks see
/// it.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct JobInfo<'a> {
    /// The creature's key.
    pub key: &'a str,
    /// The generation of the robot the job builds, or makes textures for.
    pub generation: u64,
    /// What the job makes.
    pub work: Work,
    /// The edge in pixels its textures are rasterized at.
    pub texture_px: u32,
    /// The knit detail size in pixels a Knitted toy's faces are drawn at;
    /// 0 for every other type's jobs and for a layout or framing job.
    pub knit_detail_px: u32,
}

/// Work waiting for a worker.
pub(crate) struct Job {
    pub key: String,
    pub generation: u64,
    /// The creature type and version the work is for: for a build the
    /// key's latest row's, for textures those of the creature they land on.
    pub avatar_type: &'static str,
    pub avatar_version: u32,
    pub genome: Arc<[u8; GENOME_LEN]>,
    /// The edge the textures are rasterized at.
    pub texture_px: u32,
    /// The knit detail size a Knitted toy's faces are drawn at; 0 for
    /// every other type.
    pub knit_detail_px: u32,
    pub task: Work,
    /// For a build, whether its key is staged ([`BuildRequest::staged`]).
    pub staged: bool,
    /// For [`Work::Frame`], the creature to frame, which the frame thread
    /// shares.
    pub model: Option<Arc<Model>>,
    /// Set when the work is no longer wanted, so a worker skips it if it
    /// has not started.
    pub cancelled: Arc<AtomicBool>,
}

impl Job {
    fn info(&self) -> JobInfo<'_> {
        JobInfo {
            key: &self.key,
            generation: self.generation,
            work: self.task,
            texture_px: self.texture_px,
            knit_detail_px: self.knit_detail_px,
        }
    }
}

/// What a finished job made.
pub(crate) enum Output {
    /// Boxed, as a model is much larger than a set of pixel buffers. For a
    /// build of a staged key, its fit to its picture too, worked out on
    /// the worker.
    Model(Box<Model>, Option<Fitting>),
    Faces {
        mood: Mood,
        pixels: Vec<(usize, Vec<u8>)>,
    },
    Layers {
        pixels: Vec<(usize, Vec<u8>)>,
    },
    /// By talk index.
    Talk {
        mood: Mood,
        pixels: Vec<(usize, Vec<u8>)>,
    },
    /// The creature's reach box and stage camera are worked out, and its
    /// fit to its picture.
    Framed(Fitting),
}

/// A creature's fit to its 2D picture as a worker works it out
/// ([`crate::picture_fit`]): `None` for a creature with no picture.
pub(crate) type Fitting = Option<Arc<PictureFit>>;

/// A finished job.
pub(crate) struct Built {
    pub key: String,
    pub generation: u64,
    pub texture_px: u32,
    /// The knit detail size its faces were drawn at, which a result must
    /// match to land, as its edge must.
    pub knit_detail_px: u32,
    pub output: Output,
}

impl Built {
    /// The bytes of texture pixels it carries.
    fn pixel_bytes(&self) -> u64 {
        let sum = |pixels: &[(usize, Vec<u8>)]| pixels.iter().map(|(_, p)| p.len() as u64).sum();
        match &self.output {
            Output::Model(robot, _) => robot
                .textures
                .iter()
                .filter_map(|t| t.pixels.as_ref())
                .map(|p| p.len() as u64)
                .sum(),
            Output::Faces { pixels, .. }
            | Output::Layers { pixels }
            | Output::Talk { pixels, .. } => sum(pixels),
            Output::Framed(_) => 0,
        }
    }
}

/// Where finished jobs go, counting the pixels they carry until the frame
/// thread takes them.
#[derive(Clone)]
struct Finished {
    sender: mpsc::Sender<Built>,
    memory: Arc<Memory>,
}

impl Finished {
    /// Hands `built` to the frame thread; gives it back when the stage is
    /// gone.
    fn send(&self, built: Built) -> Result<(), Built> {
        let bytes = built.pixel_bytes();
        // Counted before the frame thread can take it, so the count never
        // goes below zero.
        self.memory.worker_sent(bytes);
        self.sender.send(built).map_err(|mpsc::SendError(built)| {
            self.memory.worker_taken(bytes);
            built
        })
    }
}

/// The builds of one stage: the workers, the queue they take jobs from and
/// the queue finished jobs land in; and the layout thread, with its own
/// two queues, so a plaza layout never waits behind robots being built.
pub(crate) struct Builds {
    builder: Arc<dyn Builder>,
    /// Where jobs go; `None` when building inline or once shut down.
    jobs: Option<mpsc::Sender<Job>>,
    finished: Finished,
    landed: mpsc::Receiver<Built>,
    /// Where layout jobs go; `None` when laying out inline or once shut
    /// down.
    layouts: Option<mpsc::Sender<LayoutJob>>,
    laid_out: mpsc::Sender<LaidOut>,
    layouts_landed: mpsc::Receiver<LaidOut>,
    /// The build workers and the layout thread.
    workers: Vec<JoinHandle<()>>,
    /// Set when the stage is destroyed: workers start no further job.
    closing: Arc<AtomicBool>,
}

impl Builds {
    /// Builds for a stage run with `options`, counting the pixels of
    /// finished jobs in `memory`.
    pub fn new(options: StageOptions, builder: Arc<dyn Builder>, memory: Arc<Memory>) -> Self {
        let (sender, landed) = mpsc::channel();
        let finished = Finished { sender, memory };
        let (laid_out, layouts_landed) = mpsc::channel();
        let closing = Arc::new(AtomicBool::new(false));
        let mut builds = Self {
            builder,
            jobs: None,
            finished,
            landed,
            layouts: None,
            laid_out,
            layouts_landed,
            workers: Vec::new(),
            closing,
        };
        if options.build == BuildMode::Workers {
            let (jobs, queue) = mpsc::channel::<Job>();
            let queue = Arc::new(Mutex::new(queue));
            for i in 0..options.build_threads.max(1) {
                let builder = Arc::clone(&builds.builder);
                let queue = Arc::clone(&queue);
                let finished = builds.finished.clone();
                let closing = Arc::clone(&builds.closing);
                let worker = thread::Builder::new()
                    .name(format!("avatar-stage-build-{i}"))
                    .spawn(move || work(&*builder, &queue, &finished, &closing))
                    .expect("the system starts a build thread");
                builds.workers.push(worker);
            }
            builds.jobs = Some(jobs);

            let (layouts, queue) = mpsc::channel::<LayoutJob>();
            let builder = Arc::clone(&builds.builder);
            let laid_out = builds.laid_out.clone();
            let closing = Arc::clone(&builds.closing);
            let worker = thread::Builder::new()
                .name("avatar-stage-layout".to_owned())
                .spawn(move || lay_out_all(&*builder, &queue, &laid_out, &closing))
                .expect("the system starts a layout thread");
            builds.workers.push(worker);
            builds.layouts = Some(layouts);
        }
        builds
    }

    /// Starts a job: queues it for a worker, or runs it now when building
    /// inline. Either way what it makes lands in [`Builds::landed`].
    pub fn request(&self, job: Job) {
        self.builder.asked(&job.info());
        match &self.jobs {
            Some(jobs) => {
                // The workers outlive the sender, so this fails only once
                // shut down, when no build is wanted.
                if let Err(mpsc::SendError(job)) = jobs.send(job) {
                    self.builder.dropped(&job.info());
                }
            }
            None => match run(&*self.builder, &job) {
                Some(built) => {
                    let _ = self.finished.send(built);
                    self.builder.landed(&job.info());
                }
                None => self.builder.dropped(&job.info()),
            },
        }
    }

    /// The next finished job, if one has landed.
    pub fn next_landed(&self) -> Option<Built> {
        let built = self.landed.try_recv().ok()?;
        self.finished.memory.worker_taken(built.pixel_bytes());
        Some(built)
    }

    /// Drops every finished job that has landed.
    pub fn discard_landed(&self) {
        while self.next_landed().is_some() {}
    }

    /// Starts a layout job: queues it for the layout thread, or runs it now
    /// when building inline. Either way its result lands in
    /// [`Builds::next_laid_out`].
    pub fn request_layout(&self, job: LayoutJob) {
        self.builder.asked(&layout_info(job.job));
        match &self.layouts {
            Some(layouts) => {
                // As for builds, this fails only once shut down.
                if let Err(mpsc::SendError(job)) = layouts.send(job) {
                    self.builder.dropped(&layout_info(job.job));
                }
            }
            None => {
                let done = lay_out(&*self.builder, job);
                let (number, placed) = (done.job, done.plaza.is_some());
                let _ = self.laid_out.send(done);
                tell(&*self.builder, number, placed);
            }
        }
    }

    /// The next finished layout job, if one has landed.
    pub fn next_laid_out(&self) -> Option<LaidOut> {
        self.layouts_landed.try_recv().ok()
    }

    /// Cancels every queued job and waits for the running ones to end.
    pub fn shut_down(&mut self) {
        self.closing.store(true, Ordering::Release);
        self.jobs = None;
        self.layouts = None;
        for worker in self.workers.drain(..) {
            // A build that panicked was already contained in `run`.
            let _ = worker.join();
        }
    }
}

impl Drop for Builds {
    fn drop(&mut self) {
        self.shut_down();
    }
}

/// A worker's loop: take a job, skip it if cancelled or closing, run it,
/// and tell the builder how each ended.
fn work(
    builder: &dyn Builder,
    queue: &Mutex<mpsc::Receiver<Job>>,
    finished: &Finished,
    closing: &AtomicBool,
) {
    loop {
        let job = queue.lock().unwrap_or_else(PoisonError::into_inner).recv();
        let Ok(job) = job else {
            return;
        };
        if closing.load(Ordering::Acquire) || job.cancelled.load(Ordering::Acquire) {
            builder.dropped(&job.info());
            continue;
        }
        match run(builder, &job) {
            Some(built) => {
                if finished.send(built).is_err() {
                    builder.dropped(&job.info());
                    return;
                }
                builder.landed(&job.info());
            }
            None => builder.dropped(&job.info()),
        }
    }
}

/// Runs one job. A job that panics yields nothing, rather than the panic
/// taking the thread down: its creature stays unbuilt, or the face set or
/// new edge it was making never lands and is not asked for again.
fn run(builder: &dyn Builder, job: &Job) -> Option<Built> {
    let (key, generation, genome, px) = (&job.key, job.generation, &*job.genome, job.texture_px);
    let (avatar_type, avatar_version) = (job.avatar_type, job.avatar_version);
    let knit_detail_px = job.knit_detail_px;
    let output = panic::catch_unwind(AssertUnwindSafe(|| match job.task {
        Work::Build { mood } => {
            let model = builder.build(&BuildRequest {
                key,
                generation,
                avatar_type,
                avatar_version,
                genome,
                mood,
                texture_px: px,
                knit_detail_px,
                staged: job.staged,
            });
            // A staged creature is shown alone as soon as it lands, so its
            // fit to its picture is worked out here, never on the frame
            // thread.
            let fitting = job.staged.then(|| picture_fit(&model).map(Arc::new));
            Some(Output::Model(Box::new(model), fitting))
        }
        Work::Faces { mood } => Some(Output::Faces {
            mood,
            pixels: builder.face_set(&FaceRequest {
                key,
                generation,
                avatar_type,
                avatar_version,
                genome,
                mood,
                texture_px: px,
                knit_detail_px,
            }),
        }),
        Work::Layers { moods } => Some(Output::Layers {
            pixels: builder.layers(&LayersRequest {
                key,
                generation,
                avatar_type,
                avatar_version,
                genome,
                moods,
                texture_px: px,
                knit_detail_px,
            }),
        }),
        Work::Talk { mood } => Some(Output::Talk {
            mood,
            pixels: builder.talking_faces(&FaceRequest {
                key,
                generation,
                avatar_type,
                avatar_version,
                genome,
                mood,
                texture_px: px,
                knit_detail_px,
            }),
        }),
        // Layouts run on their own queue, never as a job.
        Work::Layout => None,
        Work::Frame => job.model.as_deref().map(|model| {
            builder.frame(model);
            Output::Framed(picture_fit(model).map(Arc::new))
        }),
    }))
    .ok()??;
    Some(Built {
        key: job.key.clone(),
        generation: job.generation,
        texture_px: job.texture_px,
        knit_detail_px: job.knit_detail_px,
        output,
    })
}

/// What the builder's hooks are told of layout job `job`.
fn layout_info(job: u64) -> JobInfo<'static> {
    JobInfo {
        key: "",
        generation: job,
        work: Work::Layout,
        texture_px: 0,
        knit_detail_px: 0,
    }
}

/// Tells the builder how layout job `job` ended once its result waits in
/// the stage's queue: landed when it made a placement, dropped when not.
fn tell(builder: &dyn Builder, job: u64, placed: bool) {
    if placed {
        builder.landed(&layout_info(job));
    } else {
        builder.dropped(&layout_info(job));
    }
}

/// The layout thread's loop: take a job, skip it if closing, lay it out,
/// and tell the builder how each ended. Only one job is ever waiting or
/// running, as the stage starts the next once the last has landed.
fn lay_out_all(
    builder: &dyn Builder,
    queue: &mpsc::Receiver<LayoutJob>,
    laid_out: &mpsc::Sender<LaidOut>,
    closing: &AtomicBool,
) {
    while let Ok(job) = queue.recv() {
        if closing.load(Ordering::Acquire) {
            builder.dropped(&layout_info(job.job));
            continue;
        }
        let done = lay_out(builder, job);
        let (number, placed) = (done.job, done.plaza.is_some());
        if laid_out.send(done).is_err() {
            builder.dropped(&layout_info(number));
            return;
        }
        tell(builder, number, placed);
    }
}

/// Lays out one job: each robot's footprint, then [`Builder::layout`]. A
/// layout that panics, or gives another number of places than robots,
/// yields no placement, and the stage keeps the layout it has.
fn lay_out(builder: &dyn Builder, job: LayoutJob) -> LaidOut {
    let placed = panic::catch_unwind(AssertUnwindSafe(|| {
        let prints: Vec<Footprint> = job.bodies.iter().map(|r| rest_footprint(r)).collect();
        builder.layout(&LayoutRequest {
            job: job.job,
            robots: &job.robots,
            prints: &prints,
            width_px: job.width_px,
            height_px: job.height_px,
        })
    }))
    .ok()
    .filter(|placed| placed.offsets.len() == job.robots.len());
    LaidOut {
        job: job.job,
        aspect: job.aspect,
        robots: job.robots,
        plaza: placed,
    }
}
