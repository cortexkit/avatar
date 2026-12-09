//! The scene core: the cast and its robots, the order of steps in a render
//! call, and what a successful frame publishes. Everything here runs on
//! the thread holding the stage's frame lock: a render call, or a command
//! thread serving a pause while no render call runs.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use arc_swap::{ArcSwap, ArcSwapOption};
use avatar_3d::model::Model;
use avatar_3d::motion::{loudness, ActorState, Pose, Reaction, Rest, StatusLoop, ASLEEP_FACE};
use avatar_3d_wgpu::view::View;
use avatar_small_robots::{Mood, GENOME_LEN};
use crossbeam_queue::SegQueue;

use crate::build::{Builds, Fitting, Job, Output, Work};
use crate::camera::{own_yaw, picture_view, Orbit, PictureMargins, PictureSquare, TurnIn};
use crate::clock::{Clock, Tick};
use crate::events::{CommandKind, Event, EventQueue};
use crate::faces::{
    edge_target, knit_detail_px, knit_detail_target, talks, Ask, EdgeCanvas, Faces, Raster,
    FIRST_EDGE, FIRST_KNIT_DETAIL,
};
use crate::held::{FaceCommand, Held};
use crate::layout::Layouts;
use crate::memory::Memory;
use crate::renderer::{DrawItem, Failure, Frame, Image, LayerSettings, Renderer, Target};
use crate::screen::{Drawn, HitShape, Projection, Screen};
use crate::spec::{Accepted, Cast, KNITTED_TOYS};
use crate::stats::{FrameStats, Window};
use crate::{RenderStatus, StageView};

/// How long an actor keeps the events whose effects are over, in seconds
/// of stage time, before they are forgotten.
const ACTOR_MEMORY: f64 = 10.0;

/// A command as the host gave it, waiting in the command queue.
pub(crate) enum Command {
    /// Applied at the start of every render call, drawn or not.
    Lifecycle(Lifecycle),
    /// Applied when the next drawn frame commits.
    Scene(SceneCommand),
}

pub(crate) enum Lifecycle {
    Pause,
    Resume,
    Resize {
        width_px: u32,
        height_px: u32,
        scale: f64,
    },
    SetMaxFps(u32),
}

pub(crate) enum SceneCommand {
    SetCreatures(Cast),
    SetState {
        key: String,
        mood: Mood,
        status_loop: Option<StatusLoop>,
    },
    Play {
        key: String,
        reaction: Reaction,
    },
    Settle {
        key: String,
        rest: Rest,
        instant: bool,
    },
    /// A speaking level, clamped to 0 to 1.
    Speak {
        key: String,
        level: f64,
    },
    SetView(StageView),
    /// Finite angles in degrees.
    Orbit {
        yaw: f64,
        pitch: f64,
    },
    /// A finite zoom.
    Zoom(f64),
    /// The square the host shows the picture in, in view points, or none.
    SetPicture(Option<PictureSquare>),
    /// A turn from straight on to the fitted view, over this many seconds:
    /// above 0 and at most [`crate::MAX_TURN_IN`].
    TurnIn(f64),
    /// The host asked for this key's picture margins and has none yet.
    WantMargins(String),
}

/// What the latest successful frame published, which reads load without a
/// lock: its statistics, and its creatures' anchors and the outlines a tap
/// is tested against.
#[derive(Debug, Default)]
pub(crate) struct Snapshot {
    pub stats: FrameStats,
    pub screen: Arc<Screen>,
}

/// What command and read threads share with the frame thread, none of it
/// behind a lock.
pub(crate) struct Shared {
    pub commands: SegQueue<Command>,
    pub events: EventQueue,
    pub snapshot: ArcSwap<Snapshot>,
    /// Set by [`crate::Stage::pause`] and cleared by
    /// [`crate::Stage::resume`] when called, so reads show no creature
    /// from the moment the host pauses.
    pub paused: AtomicBool,
    /// What the stage holds in memory, for [`crate::Stage::memory_report`].
    pub memory: Arc<Memory>,
    /// Each key's picture margins, for
    /// [`crate::Stage::picture_margins`]: those of the creature drawn for
    /// the key, or else the one waiting to take over, once a worker has
    /// fitted it to its picture.
    pub margins: ArcSwap<HashMap<String, PictureMargins>>,
    /// What the host sets on the layer the renderer draws on, for
    /// [`crate::Stage::layer_settings`]: published when the stage is made
    /// and after each new device; `None` for a renderer on no layer.
    pub layer: ArcSwapOption<LayerSettings>,
}

impl Shared {
    pub fn new() -> Self {
        Self {
            commands: SegQueue::new(),
            events: EventQueue::new(),
            snapshot: ArcSwap::from_pointee(Snapshot::default()),
            paused: AtomicBool::new(false),
            memory: Arc::default(),
            margins: ArcSwap::from_pointee(HashMap::new()),
            layer: ArcSwapOption::empty(),
        }
    }
}

/// One key of the cast.
struct Creature<G> {
    /// The type and version of the key's latest accepted spec, which its
    /// next build is made as.
    avatar_type: &'static str,
    avatar_version: u32,
    /// The genome of the key's latest accepted spec.
    genome: Arc<[u8; GENOME_LEN]>,
    /// The latest mood and status loop asked for, which a robot that
    /// appears starts in.
    mood: Mood,
    status_loop: Option<StatusLoop>,
    /// The latest rest asked for since the latest `set_state` or `play`
    /// taken, with whether it was instant. A robot that appears starts in
    /// it at once.
    rest: Option<(Rest, bool)>,
    /// The generation of the latest build asked for the current spec, or
    /// `None` when a build is still to be asked for.
    wanted: Option<u64>,
    /// Cancels that build while it waits for a worker.
    cancel: Option<Arc<AtomicBool>>,
    /// The edge the key's next build is rasterized at: the latest edge of
    /// its robot, or [`FIRST_EDGE`] before it had one.
    edge: u32,
    /// The knit detail size a Knitted toy's next build draws its faces at:
    /// the size its robot was last drawn at, or a first guess before it
    /// was drawn. Only a Knitted toy's build reads it.
    detail: u32,
    /// Face commands waiting for their face sets, in the host's order.
    held: Held,
    /// That build once uploaded, until it takes over.
    landed: Option<Body<G>>,
    /// The robot frames draw for the key.
    shown: Option<Shown<G>>,
}

impl<G> Creature<G> {
    /// The face set a robot that appears for the key first shows: its
    /// latest mood's, or [`ASLEEP_FACE`] while the key rests asleep.
    fn face(&self) -> Mood {
        match self.rest {
            Some((Rest::Asleep, _)) => ASLEEP_FACE,
            _ => self.mood,
        }
    }

    /// A key first listed as `row`, whose first build is rasterized at
    /// `edge` and, if it is a Knitted toy, draws its faces at knit detail
    /// size `detail`.
    fn new(row: Accepted, edge: u32, detail: u32) -> Self {
        Self {
            avatar_type: row.avatar_type,
            avatar_version: row.avatar_version,
            genome: row.genome,
            mood: Mood::Neutral,
            status_loop: None,
            rest: None,
            wanted: None,
            cancel: None,
            edge,
            detail,
            held: Held::default(),
            landed: None,
            shown: None,
        }
    }

    /// Stops wanting the outstanding build: a worker that has not started
    /// it skips it, and a result that lands anyway is discarded.
    fn cancel_build(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Release);
        }
        self.wanted = None;
    }

    /// The uploaded robot of `generation`, shown or waiting to take over.
    fn body(&mut self, generation: u64) -> Option<&mut Body<G>> {
        let shown = self.shown.as_mut().map(|s| &mut s.body);
        shown
            .into_iter()
            .chain(self.landed.as_mut())
            .find(|b| b.generation == generation)
    }
}

/// A robot uploaded for a key.
struct Body<G> {
    generation: u64,
    robot: Arc<Model>,
    /// The type and version it was built as, and the genome it was built
    /// from: its other face sets and new edges are rasterized from these,
    /// whatever the key's latest spec is.
    avatar_type: &'static str,
    avatar_version: u32,
    genome: Arc<[u8; GENOME_LEN]>,
    /// Its parts as a tap sees them.
    shape: Arc<HitShape>,
    gpu: G,
    faces: Faces,
    /// Whether its reach box and stage camera are worked out, and its fit
    /// to its picture, so it can be shown alone: built so, or framed by a
    /// job since that landed.
    framed: bool,
    /// Its fit to its picture, once framed; `None` for a creature with no
    /// picture.
    fitting: Fitting,
    /// Whether a job framing it has been asked for.
    framing_asked: bool,
}

impl<G> Body<G> {
    /// Asks the workers for the texture work `asks` names.
    fn ask(&self, builds: &Builds, key: &str, asks: Vec<Ask>) {
        for ask in asks {
            let (raster, task) = match ask {
                Ask::Faces { mood, raster } => (raster, Work::Faces { mood }),
                Ask::Layers { moods, raster } => (raster, Work::Layers { moods }),
                Ask::Talk { mood, raster } => (raster, Work::Talk { mood }),
            };
            builds.request(Job {
                key: key.to_owned(),
                generation: self.generation,
                avatar_type: self.avatar_type,
                avatar_version: self.avatar_version,
                genome: Arc::clone(&self.genome),
                texture_px: raster.edge,
                knit_detail_px: raster.detail,
                task,
                staged: false,
                model: None,
                cancelled: Arc::clone(&self.faces.cancel),
            });
        }
    }

    /// Asks a worker to work out its reach box and stage camera, unless it
    /// has them or they were asked for.
    fn frame(&mut self, builds: &Builds, key: &str) {
        if self.framed || self.framing_asked {
            return;
        }
        self.framing_asked = true;
        builds.request(Job {
            key: key.to_owned(),
            generation: self.generation,
            avatar_type: self.avatar_type,
            avatar_version: self.avatar_version,
            genome: Arc::clone(&self.genome),
            texture_px: 0,
            knit_detail_px: 0,
            task: Work::Frame,
            staged: true,
            model: Some(Arc::clone(&self.robot)),
            cancelled: Arc::clone(&self.faces.cancel),
        });
    }
}

struct Shown<G> {
    body: Body<G>,
    actor: ActorState,
    /// Whether a successful frame has shown this generation, and so its
    /// `Ready` event has gone out.
    announced: bool,
    /// How many settles the actor has taken, and how many of them a
    /// `Settled` event has gone out for: at most the latest, once its pose
    /// holds still. A turn into the fitted view that moves the creature at
    /// rest after its `Settled` went out counts as one more, so the rest is
    /// reported again once the turn has ended.
    settles: u64,
    settles_announced: u64,
}

impl<G> Shown<G> {
    /// Gives `command` to the actor at `t`, counting a settle.
    fn give(&mut self, command: FaceCommand, t: f64) {
        command.apply(&self.body.robot, &mut self.actor, t);
        if matches!(command, FaceCommand::Settle { .. }) {
            self.settles += 1;
        }
    }
}

/// Gives a robot back to the renderer and cancels its queued work.
fn retire<R: Renderer>(renderer: &mut R, body: Body<R::Model>) {
    body.faces.cancel.store(true, Ordering::Release);
    renderer.retire(body.gpu);
}

/// `pose` as drawn in `drawn`: the face shows that mood's set, and the
/// status lights, LEDs, `lit` and `rays` are that mood's own. Its speech
/// level opens the mouth only once `faces` holds the drawn mood's talking
/// faces; until then the mouth is the face set's own, and only the head
/// and the lights, already in the pose, move with the speech.
fn as_drawn(robot: &Model, mut pose: Pose, drawn: Mood, faces: &Faces) -> Pose {
    let lights = robot.motion.mood(drawn);
    pose.face = drawn;
    pose.status = lights.status;
    pose.leds = lights.leds;
    pose.lit = lights.lit;
    pose.rays = lights.rays;
    if !faces.talk_drawable(drawn) {
        pose.speech = 0.0;
    }
    pose
}

/// The wall-clock times of a frame that was presented or read back, in
/// seconds, for its statistics.
struct Timings {
    /// From the render call's entry to its submit, less the drawable wait.
    cpu: f64,
    /// The wait for a surface's drawable; `None` for a frame read back.
    acquire: Option<f64>,
    /// The wait for the frame's pixels; `None` for a frame presented.
    readback: Option<f64>,
}

/// The frame thread's state.
pub(crate) struct Core<R: Renderer> {
    renderer: R,
    clock: Clock,
    width_px: u32,
    height_px: u32,
    scale: f64,
    /// The view the host asked for last.
    view: StageView,
    /// The view frames draw: the host's, but while the creature it stages
    /// is shown and not framed yet, the view drawn before, so no frame
    /// shows it through any camera but its own.
    drawn_view: StageView,
    /// The stage camera's orbit and zoom, kept across views.
    orbit: Orbit,
    /// The square the host shows the staged creature's picture in, in view
    /// points; while it is set the stage camera is fitted to the picture
    /// and the orbit and zoom wait.
    picture: Option<PictureSquare>,
    /// The turn into the picture's fitted view, from the frame that took it
    /// until the first frame at or after its end, which drops it.
    turn: Option<TurnIn>,
    /// The keys of the cast whose picture margins the host asked for:
    /// each is built with its fit, or framed, as a staged key is.
    margins_wanted: HashSet<String>,
    /// The plaza's layouts.
    layouts: Layouts,
    /// The largest edge the robots of the latest plaza frame were aimed
    /// at, which a key first listed is built at; `None` before any plaza
    /// frame drew a robot.
    plaza_edge: Option<u32>,
    /// The largest knit detail size the Knitted toys of the latest plaza
    /// frame were drawn at, which a toy first listed is built at; `None`
    /// before any plaza frame drew a toy.
    plaza_detail: Option<u32>,
    /// What the latest successful frame published for reads.
    screen: Arc<Screen>,
    paused: bool,
    /// Whether the renderer holds nothing since the last release: set by a
    /// release, cleared when a frame begins.
    released: bool,
    /// Set when the renderer reported a lost device; the next render call
    /// that gets past the early returns recovers it.
    device_lost: bool,
    next_generation: u64,
    /// The cast's keys in the order the host listed them.
    order: Vec<String>,
    creatures: HashMap<String, Creature<R::Model>>,
    /// Scene commands taken from the queue, waiting for a drawn frame.
    pending: VecDeque<SceneCommand>,
    cpu: Window,
    acquire: Window,
    gpu: Window,
    readback: Window,
    frames_dropped: u64,
    /// Face commands held since creation.
    held_face_commands: u64,
    /// Drawn moods switched off a blink since creation.
    late_face_switches: u64,
    /// Where each change to what the renderer holds is recorded.
    memory: Arc<Memory>,
    /// Dropped last, so destroying the stage waits for running builds
    /// after everything else is gone.
    builds: Builds,
}

impl<R: Renderer> Core<R> {
    pub fn new(
        renderer: R,
        width_px: u32,
        height_px: u32,
        scale: f64,
        builds: Builds,
        memory: Arc<Memory>,
    ) -> Self {
        Self {
            renderer,
            clock: Clock::default(),
            width_px,
            height_px,
            scale,
            view: StageView::Plaza,
            drawn_view: StageView::Plaza,
            orbit: Orbit::default(),
            picture: None,
            turn: None,
            margins_wanted: HashSet::new(),
            layouts: Layouts::default(),
            plaza_edge: None,
            plaza_detail: None,
            screen: Arc::default(),
            paused: false,
            released: false,
            device_lost: false,
            next_generation: 0,
            order: Vec::new(),
            creatures: HashMap::new(),
            pending: VecDeque::new(),
            cpu: Window::default(),
            acquire: Window::default(),
            gpu: Window::default(),
            readback: Window::default(),
            frames_dropped: 0,
            held_face_commands: 0,
            late_face_switches: 0,
            memory,
            builds,
        }
    }

    /// The renderer, for a render call to hand it what the call draws into
    /// before [`Core::render`].
    pub fn renderer_mut(&mut self) -> &mut R {
        &mut self.renderer
    }

    /// One render call past the checks that consume nothing (busy, target,
    /// a non-finite time), in the documented order.
    pub fn render(
        &mut self,
        shared: &Shared,
        target_time: f64,
        entry: Instant,
    ) -> Result<Option<Image>, RenderStatus> {
        self.take_commands(shared);
        if self.paused {
            if !self.released {
                self.release(shared);
            }
            // Builds and layouts that land while paused are discarded.
            self.builds.discard_landed();
            while self.builds.next_laid_out().is_some() {}
            return Err(RenderStatus::Paused);
        }
        if self.width_px == 0 || self.height_px == 0 || !self.clock.due(target_time) {
            return Err(RenderStatus::NotDue);
        }
        if self.device_lost {
            self.renderer.recover().map_err(|f| self.failed(f))?;
            self.device_lost = false;
            // A new device can ask for new layer settings: the host reads
            // them once this frame's drawable check reports the layer's as
            // stale.
            shared
                .layer
                .store(self.renderer.layer_settings().map(Arc::new));
            self.drop_robots(false);
            self.sample_memory();
        }
        let waited = self
            .renderer
            .begin(self.width_px, self.height_px, self.scale)
            .map_err(|f| self.failed(f))?;
        // Only a surface frame waits for a drawable. That wait is kept out
        // of the frame's CPU time, and an image frame's CPU time is the
        // whole call up to its submit.
        let acquire = match self.renderer.target() {
            Target::Surface => Some(waited),
            Target::Image | Target::Texture => None,
        };
        self.released = false;
        self.sample_memory();

        // The commit point: from here the frame's commands, stage time,
        // actor states and clock reference stand, whatever happens to the
        // frame on the GPU, so a retry at the same time advances nothing.
        let tick = self.clock.commit(target_time);
        let t = self.clock.time();
        self.apply_commands(shared, t, target_time);
        self.request_builds();
        self.request_framing();
        self.land(t)?;
        // A robot waiting to take over needs the face set of the key's
        // latest mood first; built inline, it lands at once.
        self.ask_for_landed(t);
        self.request_framing();
        self.land(t)?;
        self.change_layers(t)?;
        self.lay_out(t);
        self.take_over(t);
        self.choose_view();
        self.publish_margins(shared);
        self.serve_held(t);
        for creature in self.creatures.values_mut() {
            if let Some(shown) = &mut creature.shown {
                shown
                    .actor
                    .forget_before(&shown.body.robot, t - ACTOR_MEMORY);
            }
        }

        // How far round a turn into the fitted view is on this frame; a turn
        // whose time is up is dropped, so the frames after it cost nothing
        // more and draw the fitted view itself.
        let turn = self.turn.and_then(|turn| turn.eased(t));
        if turn.is_none() {
            self.turn = None;
        }
        // A turn moves only the creature shown alone; the plaza ignores it.
        let turning = turn.is_some() && matches!(self.drawn_view, StageView::Stage { .. });

        let (drawn, offsets): (Vec<String>, Vec<[f64; 3]>) = self.drawn().into_iter().unzip();
        let view = self.frame_view(turn);
        let mut poses = Vec::with_capacity(drawn.len());
        // Whether each robot drawn talks this frame.
        let mut talking = Vec::with_capacity(drawn.len());
        for key in &drawn {
            let shown = self
                .creatures
                .get_mut(key)
                .and_then(|c| c.shown.as_mut())
                .expect("drawn keys are shown");
            if turning && shown.actor.rest().is_some() && shown.settles == shown.settles_announced {
                // A creature at rest whose settle was reported moves while
                // the view turns round it, so its rest is reported again
                // once the turn has ended.
                shown.settles += 1;
            }
            let robot = &shown.body.robot;
            let pose = shown.actor.evaluate(robot, t);
            if shown.actor.instant_at(t) {
                // Resting after an instant settle: no blink comes to hide
                // a face switch under, so it shows at once.
                shown.body.faces.snap(&pose, t);
            } else if shown.body.faces.choose(&pose, t) {
                self.late_face_switches += 1;
            }
            let posed_face = pose.face;
            talking.push(pose.speech > 0.0);
            let faces = &shown.body.faces;
            poses.push((as_drawn(robot, pose, faces.drawn(), faces), posed_face));
        }
        self.look_after(&drawn, &offsets, &poses, &talking, view.as_ref(), t);
        let (settled, at_rest) = self.holding_still(&drawn, &poses, turning, t);
        if at_rest {
            self.clock.rest();
        }

        let bodies: Vec<&Body<R::Model>> = drawn
            .iter()
            .map(|key| {
                &self.creatures[key]
                    .shown
                    .as_ref()
                    .expect("drawn keys are shown")
                    .body
            })
            .collect();
        // Worked out now, published only if the frame is shown.
        let screen = Arc::new(match view {
            Some(view) => {
                let projection = Projection {
                    view,
                    width_px: self.width_px,
                    height_px: self.height_px,
                    scale: self.scale,
                };
                let items: Vec<Drawn<'_>> = drawn
                    .iter()
                    .zip(&bodies)
                    .zip(poses.iter().zip(&offsets))
                    .map(|((key, body), ((pose, _), offset))| Drawn {
                        key,
                        robot: &body.robot,
                        shape: &body.shape,
                        pose,
                        offset: *offset,
                    })
                    .collect();
                Screen::of(&projection, &items)
            }
            None => Screen::default(),
        });
        let items: Vec<DrawItem<'_, R::Model>> = drawn
            .iter()
            .zip(&bodies)
            .zip(poses.iter().zip(&offsets))
            .map(|((key, body), ((pose, posed_face), offset))| DrawItem {
                key,
                generation: body.generation,
                robot: &body.robot,
                gpu: &body.gpu,
                pose,
                posed_face: *posed_face,
                offset: *offset,
                knit_detail_px: body.faces.knit_px(),
            })
            .collect();
        let frame = Frame {
            width_px: self.width_px,
            height_px: self.height_px,
            scale: self.scale,
            target_time,
            stage_time: t,
            view,
            items: &items,
        };
        let submitted = self.renderer.submit(&frame);
        drop(items);
        drop(bodies);
        self.sample_memory();
        submitted.map_err(|f| self.failed(f))?;
        let cpu = entry
            .elapsed()
            .saturating_sub(acquire.unwrap_or_default())
            .as_secs_f64();

        let (image, readback) = match self.renderer.target() {
            // A host's texture holds the frame once submitted, as a
            // surface does: nothing is read back.
            Target::Surface | Target::Texture => {
                self.renderer.present().map_err(|f| self.failed(f))?;
                (None, None)
            }
            Target::Image => {
                let start = Instant::now();
                let image = self.renderer.read_back().map_err(|f| self.failed(f))?;
                (Some(image), Some(start.elapsed().as_secs_f64()))
            }
        };
        self.screen = screen;
        let timings = Timings {
            cpu,
            acquire: acquire.map(|wait| wait.as_secs_f64()),
            readback,
        };
        self.succeeded(shared, &drawn, &settled, tick, timings, target_time);
        Ok(image)
    }

    /// Takes every queued command: lifecycle commands are applied now,
    /// scene commands wait for the next drawn frame.
    pub fn take_commands(&mut self, shared: &Shared) {
        while let Some(command) = shared.commands.pop() {
            match command {
                Command::Scene(command) => self.pending.push_back(command),
                Command::Lifecycle(Lifecycle::Pause) => {
                    self.paused = true;
                    if !self.released {
                        self.release(shared);
                    }
                }
                Command::Lifecycle(Lifecycle::Resume) => {
                    if self.paused {
                        self.paused = false;
                        self.clock.restart();
                    }
                }
                Command::Lifecycle(Lifecycle::Resize {
                    width_px,
                    height_px,
                    scale,
                }) => {
                    self.width_px = width_px;
                    self.height_px = height_px;
                    self.scale = scale;
                }
                Command::Lifecycle(Lifecycle::SetMaxFps(fps)) => self.clock.set_max_fps(fps),
            }
        }
    }

    /// Records what a renderer failure means for the stage and maps it to
    /// the call's status.
    fn failed(&mut self, failure: Failure) -> RenderStatus {
        match failure {
            Failure::SurfaceLost => RenderStatus::SurfaceLost,
            Failure::LayerSettings => RenderStatus::LayerSettings,
            Failure::DeviceLost => {
                self.device_lost = true;
                RenderStatus::DeviceLost
            }
            Failure::Render(e) => RenderStatus::Render(e),
        }
    }

    /// Frees every GPU resource but the surface. Each creature keeps its
    /// spec, mood and status loop, and is rebuilt after resume. Reads show
    /// no creature until a frame draws one.
    fn release(&mut self, shared: &Shared) {
        self.drop_robots(true);
        self.builds.discard_landed();
        self.layouts.release();
        while self.builds.next_laid_out().is_some() {}
        self.renderer.release();
        self.released = true;
        self.screen = Arc::default();
        self.sample_memory();
        self.publish(shared);
        self.publish_margins(shared);
    }

    /// Drops every robot and cancels every build, so each creature is built
    /// again: retired through the renderer, or, after a lost device, simply
    /// dropped. Each key keeps its held commands and its edge.
    fn drop_robots(&mut self, retire_them: bool) {
        for creature in self.creatures.values_mut() {
            creature.cancel_build();
            let landed = creature.landed.take();
            let shown = creature.shown.take().map(|s| s.body);
            for body in landed.into_iter().chain(shown) {
                if retire_them {
                    retire(&mut self.renderer, body);
                } else {
                    body.faces.cancel.store(true, Ordering::Release);
                }
            }
        }
    }

    /// Applies the scene commands in the host's order at stage time `t`.
    fn apply_commands(&mut self, shared: &Shared, t: f64, target_time: f64) {
        while let Some(command) = self.pending.pop_front() {
            match command {
                SceneCommand::SetCreatures(cast) => self.set_cast(shared, cast, target_time),
                SceneCommand::SetState {
                    key,
                    mood,
                    status_loop,
                } => {
                    let command = FaceCommand::SetState { mood, status_loop };
                    self.face_command(shared, key, command, t, target_time);
                }
                SceneCommand::Play { key, reaction } => {
                    let command = FaceCommand::Play(reaction);
                    self.face_command(shared, key, command, t, target_time);
                }
                SceneCommand::Settle { key, rest, instant } => {
                    // The mood is the key's latest, filled in below.
                    let command = FaceCommand::Settle {
                        rest,
                        instant,
                        mood: Mood::Neutral,
                    };
                    self.face_command(shared, key, command, t, target_time);
                }
                SceneCommand::SetView(view) => self.view = view,
                SceneCommand::Speak { key, level } => self.speak(&key, level, t),
                SceneCommand::Orbit { yaw, pitch } => self.orbit.turn(yaw, pitch),
                SceneCommand::Zoom(zoom) => self.orbit.zoom(zoom),
                SceneCommand::SetPicture(square) => {
                    // Clearing the square or moving it ends a turn; the
                    // same square again leaves it running.
                    if square != self.picture {
                        self.turn = None;
                    }
                    self.picture = square;
                }
                SceneCommand::TurnIn(seconds) => {
                    // The call was refused without a square; one cleared
                    // since, earlier in the queue, leaves nothing to turn.
                    if self.picture.is_some() {
                        self.turn = Some(TurnIn { start: t, seconds });
                    }
                }
                SceneCommand::WantMargins(key) => {
                    if self.creatures.contains_key(&key) {
                        self.margins_wanted.insert(key);
                    }
                }
            }
        }
    }

    /// Gives the speaking level `level` to the key's actor at `t`. A level
    /// above silence ([`loudness`]) wakes a robot resting at `t` first, as
    /// a `set_state` or `play` does, but leaves a settle that waits for
    /// the speech to end waiting; a robot that appears for the key later
    /// starts awake. Levels are not held behind the key's held
    /// commands, as they carry no face. A key not in the cast, or whose
    /// robot is not shown yet, drops the level without an event: the host
    /// gives the next one within about 0.1 s.
    fn speak(&mut self, key: &str, level: f64, t: f64) {
        let Some(creature) = self.creatures.get_mut(key) else {
            return;
        };
        let talking = loudness(level) > 0.0;
        let Some(shown) = &mut creature.shown else {
            if talking {
                creature.rest = None;
            }
            return;
        };
        if talking && shown.actor.rests_at(t) {
            creature.rest = None;
            shown.actor.wake(t);
        }
        shown.actor.speak(t, level);
    }

    /// Gives a `set_state`, `play` or settle to the key's actor at `t`, or
    /// holds it while the face set it needs is not drawable or an earlier
    /// command of the key waits; a held command's set is asked for at once.
    ///
    /// A key not shown yet keeps a `set_state` and a settle for the robot
    /// that appears and drops a `play`, unless commands of the key wait
    /// from before a pause or a lost device, which it then waits behind. A
    /// key not in the cast drops all three. Dropped commands are reported.
    fn face_command(
        &mut self,
        shared: &Shared,
        key: String,
        command: FaceCommand,
        t: f64,
        target_time: f64,
    ) {
        let kind = match command {
            FaceCommand::SetState { .. } => CommandKind::SetState,
            FaceCommand::Play(_) => CommandKind::Play,
            FaceCommand::Settle { .. } => CommandKind::Settle,
        };
        let Some(creature) = self.creatures.get_mut(&key) else {
            shared.events.push(Event::CommandDropped {
                key,
                command: kind,
                time: target_time,
            });
            return;
        };
        // The robot that appears next starts in the latest state and rest.
        let command = match command {
            FaceCommand::SetState { mood, status_loop } => {
                creature.mood = mood;
                creature.status_loop = status_loop;
                creature.rest = None;
                command
            }
            FaceCommand::Settle { rest, instant, .. } => {
                creature.rest = Some((rest, instant));
                // An instant settle draws the face of the latest mood the
                // host asked for before it.
                FaceCommand::Settle {
                    rest,
                    instant,
                    mood: creature.mood,
                }
            }
            FaceCommand::Play(_) => command,
        };
        let Some(shown) = &mut creature.shown else {
            if !creature.held.is_empty() {
                if matches!(command, FaceCommand::Play(_)) {
                    creature.rest = None;
                }
                creature.held.hold(command, t);
                self.held_face_commands += 1;
            } else if matches!(command, FaceCommand::Play(_)) {
                shared.events.push(Event::CommandDropped {
                    key,
                    command: kind,
                    time: target_time,
                });
            }
            return;
        };
        if matches!(command, FaceCommand::Play(_)) {
            creature.rest = None;
        }
        let needs = command.needs(&shown.body.robot, &shown.actor);
        let drawable = match needs {
            Some(mood) => shown.body.faces.drawable(mood),
            None => true,
        };
        if creature.held.is_empty() && drawable {
            shown.give(command, t);
            return;
        }
        creature.held.hold(command, t);
        self.held_face_commands += 1;
        if let Some(mood) = needs {
            let asks = shown.body.faces.asks(&[mood], None, t);
            shown.body.ask(&self.builds, &key, asks);
        }
    }

    /// Replaces the cast: reports skipped rows, removes keys no longer
    /// listed, and asks for a build of each new key or changed spec. A key
    /// whose spec is unchanged keeps its robot and actor.
    fn set_cast(&mut self, shared: &Shared, cast: Cast, target_time: f64) {
        for (key, reason) in cast.skipped {
            shared.events.push(Event::Skipped {
                key,
                reason,
                time: target_time,
            });
        }
        let listed: HashSet<&str> = cast.rows.iter().map(|r| r.key.as_str()).collect();
        for key in &self.order {
            if listed.contains(key.as_str()) {
                continue;
            }
            if let Some(mut creature) = self.creatures.remove(key) {
                creature.cancel_build();
                let shown = creature.shown.map(|s| s.body);
                for body in creature.landed.into_iter().chain(shown) {
                    retire(&mut self.renderer, body);
                }
            }
        }
        self.order.clear();
        for row in cast.rows {
            let key = row.key.clone();
            match self.creatures.get_mut(&key) {
                Some(creature) => {
                    let same = creature.avatar_type == row.avatar_type
                        && creature.avatar_version == row.avatar_version
                        && creature.genome == row.genome;
                    if !same {
                        // The shown robot stays until the new build can
                        // take over; a build of an older spec never does.
                        creature.avatar_type = row.avatar_type;
                        creature.avatar_version = row.avatar_version;
                        creature.genome = row.genome;
                        creature.cancel_build();
                        if let Some(landed) = creature.landed.take() {
                            retire(&mut self.renderer, landed);
                        }
                    }
                }
                None => {
                    // A key first listed is built at the edge the plaza's
                    // robots were last aimed at, the size it is likely to
                    // be drawn at, and a Knitted toy at the knit detail
                    // size the plaza's toys were last drawn at.
                    let edge = self.plaza_edge.unwrap_or(FIRST_EDGE);
                    let detail = self.plaza_detail.unwrap_or(FIRST_KNIT_DETAIL);
                    self.creatures
                        .insert(key.clone(), Creature::new(row, edge, detail));
                }
            }
            self.order.push(key);
        }
        // Margins asked for a key no longer listed are forgotten.
        let creatures = &self.creatures;
        self.margins_wanted
            .retain(|key| creatures.contains_key(key));
    }

    /// Asks for a build of every key that needs one, in cast order, in the
    /// key's latest mood and at its edge, and a Knitted toy at its knit
    /// detail size.
    fn request_builds(&mut self) {
        for key in &self.order {
            let creature = self
                .creatures
                .get_mut(key)
                .expect("every listed key has a creature");
            if creature.wanted.is_some() {
                continue;
            }
            self.next_generation += 1;
            let generation = self.next_generation;
            let cancel = Arc::new(AtomicBool::new(false));
            creature.wanted = Some(generation);
            creature.cancel = Some(Arc::clone(&cancel));
            let staged = matches!(&self.view, StageView::Stage { key: k } if k == key)
                || self.margins_wanted.contains(key);
            self.builds.request(Job {
                key: key.clone(),
                generation,
                avatar_type: creature.avatar_type,
                avatar_version: creature.avatar_version,
                genome: Arc::clone(&creature.genome),
                texture_px: creature.edge,
                knit_detail_px: if creature.avatar_type == KNITTED_TOYS {
                    creature.detail
                } else {
                    0
                },
                task: Work::Build {
                    mood: creature.face(),
                },
                staged,
                model: None,
                cancelled: cancel,
            });
        }
    }

    /// Asks a worker to work out the reach box, stage camera and fit to its
    /// picture of the staged key's robots, and of each robot of a key whose
    /// margins the host asked for, shown or waiting to take over, that were
    /// built for the plaza without them.
    fn request_framing(&mut self) {
        let staged = match &self.view {
            StageView::Stage { key } => Some(key),
            StageView::Plaza => None,
        };
        for key in staged.into_iter().chain(&self.margins_wanted) {
            let Some(creature) = self.creatures.get_mut(key) else {
                continue;
            };
            let shown = creature.shown.as_mut().map(|s| &mut s.body);
            for body in shown.into_iter().chain(creature.landed.as_mut()) {
                body.frame(&self.builds, key);
            }
        }
    }

    /// Publishes each key's picture margins, if they changed: those of the
    /// robot built for the key's latest spec, shown or waiting to take
    /// over, once a worker has fitted it.
    fn publish_margins(&self, shared: &Shared) {
        let margins: HashMap<String, PictureMargins> = self
            .creatures
            .iter()
            .filter_map(|(key, creature)| {
                let latest = creature.wanted?;
                let shown = creature.shown.as_ref().map(|s| &s.body);
                let body = shown
                    .into_iter()
                    .chain(creature.landed.as_ref())
                    .find(|b| b.generation == latest && b.framed)?;
                Some((key.clone(), body.fitting.as_ref()?.margins?))
            })
            .collect();
        if **shared.margins.load() != margins {
            shared.margins.store(Arc::new(margins));
        }
    }

    /// Takes every job that landed: uploads each build still wanted, and
    /// hands each face set or new edge to the robot it was made for. The
    /// rest are discarded unseen.
    fn land(&mut self, t: f64) -> Result<(), RenderStatus> {
        while let Some(built) = self.builds.next_landed() {
            let Some(creature) = self.creatures.get_mut(&built.key) else {
                continue;
            };
            let raster = Raster {
                edge: built.texture_px,
                detail: built.knit_detail_px,
            };
            let (mut robot, fitting) = match built.output {
                Output::Model(robot, fitting) => (*robot, fitting),
                Output::Faces { mood, pixels } => {
                    if let Some(body) = creature.body(built.generation) {
                        body.faces.land_faces(mood, raster, pixels);
                    }
                    continue;
                }
                Output::Layers { pixels } => {
                    if let Some(body) = creature.body(built.generation) {
                        body.faces.land_layers(raster, pixels);
                    }
                    continue;
                }
                Output::Talk { mood, pixels } => {
                    if let Some(body) = creature.body(built.generation) {
                        body.faces.land_talk(mood, raster, pixels);
                    }
                    continue;
                }
                Output::Framed(fitting) => {
                    if let Some(body) = creature.body(built.generation) {
                        body.framed = true;
                        body.fitting = fitting;
                    }
                    continue;
                }
            };
            if creature.wanted != Some(built.generation) {
                continue;
            }
            creature.cancel = None;
            // Read before the upload takes the pixels.
            let edge = robot.textures.first().map_or(built.texture_px, |t| t.px);
            let raster = Raster { edge, ..raster };
            let faces = Faces::new(&robot, raster, creature.face(), t);
            match self
                .renderer
                .upload(&built.key, built.generation, &mut robot)
            {
                Ok(gpu) => {
                    // Shown alone only with its fit worked out too, which a
                    // staged build carries.
                    let framed = robot.framed() && fitting.is_some();
                    let landed = Body {
                        generation: built.generation,
                        shape: HitShape::of(&robot),
                        robot: Arc::new(robot),
                        avatar_type: creature.avatar_type,
                        avatar_version: creature.avatar_version,
                        genome: Arc::clone(&creature.genome),
                        gpu,
                        faces,
                        framed,
                        fitting: fitting.flatten(),
                        framing_asked: false,
                    };
                    if let Some(old) = creature.landed.replace(landed) {
                        retire(&mut self.renderer, old);
                    }
                    self.sample_memory();
                }
                Err(failure) => {
                    // Asked for again by the next drawn frame.
                    creature.wanted = None;
                    self.sample_memory();
                    return Err(self.failed(failure));
                }
            }
        }
        Ok(())
    }

    /// Asks for the face set of its key's latest mood for each robot
    /// waiting to take over, unless it has it or it is on its way.
    fn ask_for_landed(&mut self, t: f64) {
        for (key, creature) in &mut self.creatures {
            let face = creature.face();
            if let Some(landed) = &mut creature.landed {
                let asks = landed.faces.asks(&[face], None, t);
                landed.ask(&self.builds, key, asks);
            }
        }
    }

    /// Makes, at the start of the frame at `t`, each robot's change to its
    /// resident layers: face sets landed since the last frame, sets
    /// released, or a move to a new edge.
    fn change_layers(&mut self, t: f64) -> Result<(), RenderStatus> {
        let mut failure = None;
        'creatures: for creature in self.creatures.values_mut() {
            let shown = creature.shown.as_mut().map(|s| &mut s.body);
            for body in shown.into_iter().chain(creature.landed.as_mut()) {
                let Some(plan) = body.faces.plan(&body.robot, t) else {
                    continue;
                };
                let (change, kept) = plan.split();
                let changed = self.renderer.set_layers(&mut body.gpu, change);
                // Sampled after each change, as the old layers of one robot
                // may be freed while the next is changed.
                self.memory.sample_gpu(self.renderer.memory());
                match changed {
                    Ok(()) => body.faces.commit(kept, t),
                    Err(f) => {
                        body.faces.refused();
                        failure = Some(f);
                        break 'creatures;
                    }
                }
            }
        }
        self.sample_memory();
        match failure {
            Some(f) => Err(self.failed(f)),
            None => Ok(()),
        }
    }

    /// Lets each landed robot take over its key once the face set of the
    /// key's latest mood is drawable, with an actor in that mood and the
    /// key's status loop, or at once in the key's latest rest, so it first
    /// draws the latest mood's face. While the plaza is asked for or drawn
    /// it also waits for the installed layout to place it, so the robot it
    /// replaces keeps drawing at its own place until then; the staged key's
    /// robot waits instead for its reach box and stage camera, so the robot
    /// it replaces stays on the stage until then.
    fn take_over(&mut self, t: f64) {
        let plaza = self.view == StageView::Plaza || self.drawn_view == StageView::Plaza;
        // The keys staged by the host's view and by the view drawn: a
        // robot of either takes over only once framed, so the stage camera
        // is never worked out on this thread.
        let staged = |key: &str| {
            [&self.view, &self.drawn_view]
                .iter()
                .any(|v| matches!(v, StageView::Stage { key: k } if k == key))
        };
        for key in &self.order {
            let creature = self
                .creatures
                .get_mut(key)
                .expect("every listed key has a creature");
            let ready = |l: &Body<R::Model>| {
                if staged(key) {
                    l.framed
                } else {
                    !plaza || self.layouts.place(key, l.generation).is_some()
                }
            };
            if !creature
                .landed
                .as_ref()
                .is_some_and(|l| l.faces.drawable(creature.face()) && ready(l))
            {
                continue;
            }
            let mut body = creature.landed.take().expect("checked above");
            let mut actor = ActorState::new(&body.robot, creature.mood);
            let mut settles = 0;
            match creature.rest {
                // A robot rebuilt at rest, or listed after a settle, shows
                // the rest at once.
                Some((rest, _)) => {
                    actor.settle_instantly(t, rest);
                    settles = 1;
                }
                None if creature.status_loop.is_some() => {
                    actor.set_loop(t, creature.status_loop);
                }
                None => {}
            }
            body.faces.show(creature.face(), t);
            let shown = Shown {
                body,
                actor,
                announced: false,
                settles,
                settles_announced: 0,
            };
            if let Some(old) = creature.shown.replace(shown) {
                retire(&mut self.renderer, old.body);
            }
        }
        self.sample_memory();
    }

    /// Gives each key's held commands that are due on the frame at `t` to
    /// its actor, in order.
    fn serve_held(&mut self, t: f64) {
        for creature in self.creatures.values_mut() {
            let Some(shown) = &mut creature.shown else {
                continue;
            };
            let (robot, faces) = (&shown.body.robot, &shown.body.faces);
            let actor = &shown.actor;
            let due = creature
                .held
                .due(t, |command| match command.needs(robot, actor) {
                    Some(mood) => faces.drawable(mood),
                    None => true,
                });
            for command in due {
                shown.give(command, t);
            }
        }
    }

    /// After the drawn frame at `t` has chosen its faces: keeps resident,
    /// and asks for, each robot's drawn set, its pose's set, the sets its
    /// coming face changes show and those its held commands need, and the
    /// drawn mood's talking faces while it talks; and
    /// aims the edge of each robot drawn, and a Knitted toy's knit detail
    /// size, at the size it is drawn at,
    /// through the frame's `view` at its offset. `drawn` are the keys
    /// drawn, `offsets` where each stands, `poses` their poses with the
    /// face each pose asks for, and `talking` whether each talks.
    fn look_after(
        &mut self,
        drawn: &[String],
        offsets: &[[f64; 3]],
        poses: &[(Pose, Mood)],
        talking: &[bool],
        view: Option<&View>,
        t: f64,
    ) {
        let height_px = self.height_px;
        let plaza = self.drawn_view == StageView::Plaza;
        let mut largest = None;
        let mut largest_detail = None;
        for (key, creature) in &mut self.creatures {
            let Some(shown) = &mut creature.shown else {
                continue;
            };
            let robot = &shown.body.robot;
            let drawn_at = drawn.iter().position(|k| k == key);
            let face = match drawn_at {
                Some(i) => poses[i].1,
                None => shown.actor.face(robot, t),
            };
            let mut needed = vec![shown.body.faces.drawn(), face];
            if shown.actor.rest() == Some(Rest::Asleep) {
                // The face it wakes into stays ready while it sleeps, so
                // the wake can swap it in while the eyes are still shut.
                needed.push(shown.actor.face_awake(robot, t));
            }
            needed.extend(
                shown
                    .actor
                    .face_moments(robot, t)
                    .into_iter()
                    .map(|(_, m)| m),
            );
            needed.extend(
                creature
                    .held
                    .commands()
                    .filter_map(|c| c.needs(robot, &shown.actor)),
            );
            // A robot not drawn keeps its edge. In the plaza the edge is
            // sized by the face's canvas within the box that holds the
            // robot's reach; on the stage by its largest canvas within the
            // reach box itself, worked out before it is shown there.
            let (canvas, bounds) = if plaza || !shown.body.framed {
                (EdgeCanvas::Face, robot.bound())
            } else {
                (EdgeCanvas::Largest, robot.reach())
            };
            let target = drawn_at
                .zip(view)
                .map(|(i, view)| edge_target(robot, canvas, bounds, view, offsets[i], height_px));
            largest = largest.max(target);
            // A Knitted toy's knit detail size, at the same place in the
            // same box.
            let knit = drawn_at.zip(view).and_then(|(i, view)| {
                knit_detail_target(robot, bounds, view, offsets[i], height_px)
            });
            shown.body.faces.aim(target, knit, t);
            // A creature whose face draws a mouth needs its drawn mood's
            // talking faces while it talks, at the edge its layers have; one
            // without never asks for them, so nothing is asked again and
            // again for faces it does not have.
            let talk = drawn_at
                .filter(|&i| talking[i] && talks(robot))
                .map(|_| shown.body.faces.drawn());
            let asks = shown.body.faces.asks(&needed, talk, t);
            shown.body.ask(&self.builds, key, asks);
            creature.edge = shown.body.faces.edge();
            if let Some(px) = knit {
                let detail = knit_detail_px(px);
                creature.detail = detail;
                largest_detail = largest_detail.max(Some(detail));
            }
        }
        if plaza && largest.is_some() {
            self.plaza_edge = largest;
        }
        if plaza && largest_detail.is_some() {
            self.plaza_detail = largest_detail;
        }
    }

    /// Chooses the view this frame draws: the host's, unless it stages a
    /// creature that is shown but not framed yet, when the view drawn
    /// before stays until a worker has framed it. A staged key with no
    /// robot shown is drawn as before: an empty stage until its robot, built
    /// framed or framed before it takes over, appears.
    fn choose_view(&mut self) {
        let waits = match &self.view {
            StageView::Stage { key } => self
                .creatures
                .get(key)
                .and_then(|c| c.shown.as_ref())
                .is_some_and(|s| !s.body.framed),
            StageView::Plaza => false,
        };
        if !waits {
            self.drawn_view = self.view.clone();
        }
    }

    /// The keys this frame draws, with where each stands: in the plaza,
    /// each shown robot the installed layout places, in cast order, at its
    /// place; otherwise the staged key's robot alone, at the origin.
    fn drawn(&self) -> Vec<(String, [f64; 3])> {
        match &self.drawn_view {
            StageView::Plaza => self
                .order
                .iter()
                .filter_map(|key| {
                    let shown = self.creatures[key].shown.as_ref()?;
                    let place = self.layouts.place(key, shown.body.generation)?;
                    Some((key.clone(), place))
                })
                .collect(),
            StageView::Stage { key } => self
                .creatures
                .get(key)
                .filter(|c| c.shown.is_some())
                .map(|_| (key.clone(), [0.0; 3]))
                .into_iter()
                .collect(),
        }
    }

    /// The frame's camera: the installed plaza layout's, or the stage
    /// camera framing the staged robot; `None` before there is one. The
    /// staged robot is framed by the time it is drawn on the stage (see
    /// [`Core::choose_view`] and [`Core::take_over`]); were it not, the
    /// frame would have no camera rather than work one out here. `turn` is
    /// how far round a turn into the fitted view the frame is
    /// ([`TurnIn::eased`]), or `None` with no turn running.
    fn frame_view(&self, turn: Option<f64>) -> Option<View> {
        let aspect = f64::from(self.width_px) / f64::from(self.height_px);
        match &self.drawn_view {
            StageView::Plaza => self.layouts.view(aspect),
            StageView::Stage { key } => {
                let shown = self.creatures.get(key)?.shown.as_ref()?;
                if !shown.body.framed {
                    return None;
                }
                let robot = &shown.body.robot;
                // Fitted to the picture while the host shows one; a creature
                // that cannot be fitted there is framed as before. Mid-turn,
                // the fit is worked out afresh at the frame's yaw, from
                // straight on toward the creature's own.
                let fitted =
                    self.picture
                        .zip(shown.body.fitting.as_deref())
                        .and_then(|(square, fit)| {
                            let (w, h, scale) = (self.width_px, self.height_px, self.scale);
                            match turn {
                                Some(share) => {
                                    let turned = fit.turned(robot, share * own_yaw(robot));
                                    picture_view(&turned, w, h, scale, square)
                                }
                                None => picture_view(fit, w, h, scale, square),
                            }
                        });
                Some(fitted.unwrap_or_else(|| self.orbit.view(robot, aspect)))
            }
        }
    }

    /// The robots eligible for the plaza, in cast order: each key's shown
    /// robot, and its newly built robot once the face set of the key's
    /// latest mood is drawable.
    fn eligible(&self) -> Vec<(String, u64, Arc<Model>)> {
        let mut out = Vec::new();
        for key in &self.order {
            let creature = &self.creatures[key];
            let shown = creature.shown.as_ref().map(|s| &s.body);
            let landed = creature
                .landed
                .as_ref()
                .filter(|l| l.faces.drawable(creature.face()));
            for body in shown.into_iter().chain(landed) {
                out.push((key.clone(), body.generation, Arc::clone(&body.robot)));
            }
        }
        out
    }

    /// Installs the plaza layouts that landed, then starts the next job if
    /// one is due; laid out inline, it is installed at once.
    fn lay_out(&mut self, t: f64) {
        self.land_layouts();
        let job = self
            .layouts
            .next_job(t, self.width_px, self.height_px, self.eligible());
        if let Some(job) = job {
            self.builds.request_layout(job);
            self.land_layouts();
        }
    }

    /// Takes every finished layout job: installed when its aspect is the
    /// frame's, placing those of its robots still eligible.
    fn land_layouts(&mut self) {
        let aspect = f64::from(self.width_px) / f64::from(self.height_px);
        while let Some(done) = self.builds.next_laid_out() {
            let eligible: Vec<(String, u64)> = self
                .eligible()
                .into_iter()
                .map(|(key, generation, _)| (key, generation))
                .collect();
            self.layouts.land(done, aspect, &eligible);
        }
    }

    /// Publishes a frame that was presented or read back: its timings and
    /// dropped frames, the snapshot, `Ready` for each robot it showed for
    /// the first time, then `Settled` for each robot `settled` names (its
    /// key, rest and settle count) whose latest settle it first drew still.
    fn succeeded(
        &mut self,
        shared: &Shared,
        drawn: &[String],
        settled: &[(String, Rest, u64)],
        tick: Tick,
        timings: Timings,
        target_time: f64,
    ) {
        self.cpu.push(timings.cpu);
        if let Some(seconds) = timings.acquire {
            self.acquire.push(seconds);
        }
        if let Some(seconds) = timings.readback {
            self.readback.push(seconds);
        }
        for seconds in self.renderer.take_gpu_times() {
            self.gpu.push(seconds);
        }
        self.frames_dropped += tick.dropped;
        self.publish(shared);
        for key in drawn {
            let shown = self
                .creatures
                .get_mut(key)
                .and_then(|c| c.shown.as_mut())
                .expect("drawn keys are shown");
            if !shown.announced {
                shown.announced = true;
                shared.events.push(Event::Ready {
                    key: key.clone(),
                    time: target_time,
                });
            }
        }
        for (key, rest, settles) in settled {
            let shown = self
                .creatures
                .get_mut(key)
                .and_then(|c| c.shown.as_mut())
                .expect("settled keys are shown");
            shown.settles_announced = *settles;
            shared.events.push(Event::Settled {
                key: key.clone(),
                rest: *rest,
                time: target_time,
            });
        }
    }

    /// After the drawn frame at `t` has chosen its faces and aimed its
    /// edges: the robots of `drawn` (with their `poses` and the faces the
    /// poses ask for) whose latest settle this frame first draws still,
    /// with the rest and settle count to announce if the frame is shown,
    /// and whether everything in view holds still, so no time passes until
    /// the next frame.
    ///
    /// A robot holds still when its actor's pose no longer changes at `t`,
    /// its drawn face is the one the pose asks for, its layers are steady,
    /// it has no held command, no new build of its key is on its way or
    /// waiting to take over, and the view is not `turning` round it into
    /// its fitted view. Everything in view holds still when the frame
    /// draws at least one robot, every key the view shows (each key of the
    /// cast in the plaza, the staged key alone otherwise) is drawn and holds
    /// still, and in the plaza no layout job runs or is due. A view with
    /// nothing in it never counts as at rest, so its time runs as before.
    fn holding_still(
        &self,
        drawn: &[String],
        poses: &[(Pose, Mood)],
        turning: bool,
        t: f64,
    ) -> (Vec<(String, Rest, u64)>, bool) {
        let mut settled = Vec::new();
        let mut all = true;
        for (key, (_, posed_face)) in drawn.iter().zip(poses) {
            let creature = &self.creatures[key];
            let shown = creature.shown.as_ref().expect("drawn keys are shown");
            let still = !turning
                && shown
                    .actor
                    .settled_at(&shown.body.robot)
                    .is_some_and(|at| at <= t)
                && shown.body.faces.drawn() == *posed_face
                && shown.body.faces.steady()
                && creature.held.is_empty()
                && creature.landed.is_none()
                && creature.wanted == Some(shown.body.generation);
            if !still {
                all = false;
            } else if shown.settles != shown.settles_announced {
                let rest = shown.actor.rest().expect("a settled actor rests");
                settled.push((key.clone(), rest, shown.settles));
            }
        }
        let in_view = self.drawn_view == self.view
            && match &self.drawn_view {
                StageView::Plaza => {
                    let eligible: Vec<(String, u64)> = self
                        .eligible()
                        .into_iter()
                        .map(|(key, generation, _)| (key, generation))
                        .collect();
                    drawn.len() == self.order.len()
                        && self
                            .layouts
                            .steady(self.width_px, self.height_px, &eligible)
                }
                StageView::Stage { key } => drawn.iter().any(|k| k == key),
            };
        (settled, all && in_view && !drawn.is_empty())
    }

    /// Records what the renderer holds now, and the texture pixels the
    /// stage's robots and their landed face sets hold on the CPU.
    fn sample_memory(&self) {
        let mut robot_pixels = 0;
        let mut stage_pixels = 0;
        for creature in self.creatures.values() {
            let shown = creature.shown.as_ref().map(|s| &s.body);
            for body in shown.into_iter().chain(creature.landed.as_ref()) {
                robot_pixels += body
                    .robot
                    .textures
                    .iter()
                    .filter_map(|t| t.pixels.as_ref())
                    .map(|p| p.len() as u64)
                    .sum::<u64>();
                stage_pixels += body.faces.cpu_bytes();
            }
        }
        self.memory
            .sample(self.renderer.memory(), robot_pixels, stage_pixels);
    }

    fn publish(&self, shared: &Shared) {
        shared.snapshot.store(Arc::new(Snapshot {
            stats: FrameStats {
                cpu: self.cpu.series(),
                acquire: self.acquire.series(),
                gpu: self.gpu.series(),
                gpu_timestamps: self.renderer.timestamps(),
                readback: self.readback.series(),
                frames_dropped: self.frames_dropped,
                held_face_commands: self.held_face_commands,
                late_face_switches: self.late_face_switches,
                gpu_memory_bytes: self.renderer.memory_bytes(),
            },
            screen: Arc::clone(&self.screen),
        }));
    }
}

#[cfg(test)]
mod tests {
    use avatar_3d::model::{BuildOptions, TextureContent};
    use avatar_3d::robot::build_with;

    use super::*;
    use crate::build::{BuildMode, BuildRequest, Builder, FaceRequest, StageOptions};
    use crate::fake::FakeRenderer;
    use crate::spec::{self, CreatureSpec};

    /// Builds robots untextured, with zeroed pixels standing in for the
    /// textures a build or a face set would rasterize.
    struct StandIn;

    fn stand_in(robot: &Model, mood: Mood, px: u32, marks: bool) -> Vec<(usize, Vec<u8>)> {
        robot
            .textures
            .iter()
            .enumerate()
            .filter(|(_, t)| match t.binding.content {
                TextureContent::Face { mood: m, .. } | TextureContent::StalkEye { mood: m, .. } => {
                    m == mood
                }
                _ => marks,
            })
            .map(|(i, _)| (i, vec![0; 4 * px as usize * px as usize]))
            .collect()
    }

    impl Builder for StandIn {
        fn build(&self, request: &BuildRequest<'_>) -> Model {
            let mut robot = build_with(request.genome, BuildOptions::untextured());
            let px = request.texture_px;
            for (i, pixels) in stand_in(&robot, request.mood, px, true) {
                robot.textures[i].pixels = Some(pixels);
            }
            for texture in &mut robot.textures {
                texture.px = px;
            }
            robot
        }

        fn face_set(&self, request: &FaceRequest<'_>) -> Vec<(usize, Vec<u8>)> {
            let robot = build_with(request.genome, BuildOptions::untextured());
            stand_in(&robot, request.mood, request.texture_px, false)
        }
    }

    #[test]
    fn each_frame_forgets_what_ended_ten_seconds_of_stage_time_before() {
        let options = StageOptions {
            build: BuildMode::Inline,
            build_threads: 1,
        };
        let shared = Shared::new();
        let builds = Builds::new(options, Arc::new(StandIn), Arc::clone(&shared.memory));
        let (renderer, _) = FakeRenderer::new(Target::Image, false);
        let mut core = Core::new(renderer, 64, 48, 1.0, builds, Arc::clone(&shared.memory));
        let cast = spec::check(&[CreatureSpec::small_robot("a", vec![7; GENOME_LEN])]);
        shared
            .commands
            .push(Command::Scene(SceneCommand::SetCreatures(cast)));
        let set_state = |mood| {
            shared.commands.push(Command::Scene(SceneCommand::SetState {
                key: "a".into(),
                mood,
                status_loop: None,
            }));
        };
        let mut at = Vec::new();
        // Frames 0.1 s apart; frame n is at about n / 10 s of stage time.
        for n in 0..=200 {
            match n {
                10 => set_state(Mood::Happy),
                95 => set_state(Mood::Sad),
                102 => set_state(Mood::Blocked),
                _ => {}
            }
            core.render(&shared, 100.0 + 0.1 * f64::from(n), Instant::now())
                .expect("the frame draws");
            if [10, 95, 102].contains(&n) {
                at.push(core.clock.time());
            }
            let actor = &core.creatures["a"].shown.as_ref().expect("shown").actor;
            let changes: Vec<Mood> = actor.mood_changes().iter().map(|c| c.1).collect();
            match n {
                // At 12 s the cutoff is 2 s: happy, settled by 1.5 s, is the
                // base now.
                120 => {
                    assert_eq!(actor.base(), Mood::Happy);
                    assert_eq!(changes, [Mood::Sad, Mood::Blocked]);
                }
                // At 20 s the cutoff is 10 s: sad, from 9.5 s, settled by
                // then and is the base; blocked, from 10.2 s, had not.
                200 => {
                    assert_eq!(actor.base(), Mood::Sad);
                    assert_eq!(actor.mood_changes(), [(at[2], Mood::Blocked)]);
                }
                _ => {}
            }
        }
    }
}
