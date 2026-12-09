//! The stage: commands and reads from any thread, render calls from one
//! frame thread at a time.

use std::fmt;
use std::sync::atomic::{fence, AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, TryLockError};
use std::time::Instant;

use avatar_3d::motion::{Reaction, Rest, StatusLoop};
use avatar_small_robots::Mood;

use crate::build::{Builder, Builds, CreatureBuilder, StageOptions};
use crate::camera::{PictureMargins, PictureSquare, MAX_TURN_IN};
use crate::events::Event;
use crate::memory::MemoryReport;
use crate::renderer::{Image, LayerSettings, RenderError, Renderer, Target};
use crate::scene::{Command, Core, Lifecycle, SceneCommand, Shared};
use crate::screen::ScreenAnchor;
use crate::spec::{self, CreatureSpec};
use crate::stats::FrameStats;

/// What a stage view shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum StageView {
    /// One creature alone. A key that is absent or not built yet draws the
    /// background only. A creature already drawn in the plaza is built
    /// without its stage camera, so switching to it has a worker work the
    /// camera out, and until that lands, a few frames later, the frames keep
    /// drawing the view drawn before.
    Stage {
        /// The creature's key.
        key: String,
    },
    /// Every creature of the cast. The default.
    #[default]
    Plaza,
}

/// Why a render call drew nothing, or did not finish its frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderStatus {
    /// Too soon after the last frame for the fps cap, or the frame has no
    /// area. Nothing was drawn or advanced, and no frame counts as dropped.
    NotDue,
    /// The stage is paused. Nothing was drawn.
    Paused,
    /// Another render call is running on another thread. Nothing changed.
    Busy,
    /// `target_time` is not finite. Nothing changed and no command was
    /// taken.
    InvalidArgument,
    /// The surface was lost or out of date and has been reconfigured, or
    /// gave no texture to draw on this time (a timeout, a hidden window, or
    /// a layer with no device or drawable size set yet). If the frame had
    /// committed, its commands and time stand.
    SurfaceLost,
    /// The drawable the stage's `CAMetalLayer` gave does not match
    /// [`Stage::layer_settings`]: its device or pixel format is another,
    /// because the host has not set the settings on the layer yet, or the
    /// stage made a new device after a lost one. Nothing was drawn or
    /// committed. The host reads [`Stage::layer_settings`] again, sets them
    /// on the layer on the main thread, and renders again at its next
    /// frame.
    LayerSettings,
    /// The GPU device was lost. If the frame had committed, its commands
    /// and time stand. The next call that is not `Busy`, `Paused` or
    /// `NotDue` makes a new device and rebuilds every creature from its
    /// spec in its latest mood and status loop.
    DeviceLost,
    /// A call for another target than the stage's (a surface call on a
    /// stage that renders images, say), or a texture the stage cannot draw
    /// into. Nothing changed.
    WrongTarget,
    /// The renderer failed otherwise.
    Render(RenderError),
}

impl fmt::Display for RenderStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotDue => f.write_str("no frame is due"),
            Self::Paused => f.write_str("the stage is paused"),
            Self::Busy => f.write_str("another render call is running"),
            Self::InvalidArgument => f.write_str("the target time is not finite"),
            Self::SurfaceLost => f.write_str("the surface was lost"),
            Self::LayerSettings => {
                f.write_str("the layer's drawable does not match the stage's layer settings")
            }
            Self::DeviceLost => f.write_str("the GPU device was lost"),
            Self::WrongTarget => f.write_str("the stage renders to the other target"),
            Self::Render(e) => write!(f, "rendering failed: {e}"),
        }
    }
}

impl std::error::Error for RenderStatus {}

/// A command's argument was refused; nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidArgument;

impl fmt::Display for InvalidArgument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid argument")
    }
}

impl std::error::Error for InvalidArgument {}

/// Why a stage could not be made.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StageError {
    /// The scale is not finite and above 0.
    InvalidArgument,
    /// No GPU adapter was found, or none would give a device: wgpu's
    /// reason, naming the adapter or the device. The crate builds and runs
    /// without one; only drawing needs it.
    NoGraphicsDevice(String),
    /// The device refused the renderer's shaders or pipelines: wgpu's
    /// reason.
    Pipeline(String),
    /// The window's or layer's surface could not be made or set up, or the
    /// adapter cannot present to it.
    Surface(String),
    /// A texture format the stage cannot draw into, named.
    UnsupportedFormat(String),
}

impl fmt::Display for StageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidArgument => f.write_str("invalid argument"),
            Self::NoGraphicsDevice(m) => write!(f, "no graphics device: {m}"),
            Self::Pipeline(m) => write!(f, "the GPU pipelines could not be made: {m}"),
            Self::Surface(m) => write!(f, "the surface: {m}"),
            Self::UnsupportedFormat(m) => write!(f, "unsupported texture format: {m}"),
        }
    }
}

impl std::error::Error for StageError {}

/// A scene of creatures keyed by the caller, their motion and a clock,
/// drawn through a [`Renderer`].
///
/// # Threads
///
/// `Stage` is `Send + Sync`. Commands ([`Stage::set_creatures`],
/// [`Stage::set_state`], [`Stage::play`], [`Stage::settle`],
/// [`Stage::settle_instantly`], [`Stage::set_view`],
/// [`Stage::orbit`], [`Stage::zoom`], [`Stage::set_picture`],
/// [`Stage::turn_in`], [`Stage::resize`],
/// [`Stage::set_max_fps`], [`Stage::tap`], [`Stage::pause`],
/// [`Stage::resume`]) and reads ([`Stage::anchors`], [`Stage::events`],
/// [`Stage::frame_stats`], [`Stage::layer_settings`]) may come from any
/// thread at any time, also while a render call runs on another. They
/// return at once: a command goes into a lock-free queue, a read loads data
/// a frame published, and none of them waits on a frame, the GPU, a build,
/// a layout or a lock a frame, build or layout thread holds.
///
/// Render calls ([`Stage::render_to_surface`], [`Stage::render_to_image`],
/// and `Stage::render_to_texture` with the `gpu` feature)
/// run on one thread at a time, the host's frame thread; a call made while
/// another runs returns [`RenderStatus::Busy`] at once. They may block, for
/// a drawable, a read-back, a device recovery or an inline build, so they
/// belong off the main thread.
///
/// # Time
///
/// A render call's `target_time` is in seconds on any host clock that
/// never goes back, such as a display link's target timestamp; it is the
/// stage's only time base. The first frame after creation or resume sets
/// the origin. Each frame after it advances stage time by its
/// `target_time` minus the previous committed frame's, clamped to
/// 0..max(0.25, 1.5 / max fps) s, or 0..0.25 s uncapped, so motion keeps
/// step with presentation and a long gap does not jump. A time earlier
/// than the previous frame's advances nothing, and so does the frame after
/// one that found everything in view at rest (see Rest).
///
/// A command takes effect at the first frame drawn after it: scene
/// commands at that frame's stage time, each exactly once (a held face
/// command when it reaches the actor, below), and
/// [`Stage::pause`], [`Stage::resume`], [`Stage::resize`] and
/// [`Stage::set_max_fps`] at the start of the next render call, drawn or
/// not. Events carry that frame's `target_time`.
///
/// # A render call, in order
///
/// 1. Another call running: [`RenderStatus::Busy`]. The wrong target:
///    [`RenderStatus::WrongTarget`]. A non-finite `target_time`:
///    [`RenderStatus::InvalidArgument`]. A host's texture the stage cannot
///    draw into: [`RenderStatus::WrongTarget`]. None of these takes a
///    command.
/// 2. Pause, resume, resize and fps commands apply. A paused stage frees
///    its GPU resources if it still holds any and returns
///    [`RenderStatus::Paused`].
/// 3. A frame with no area, or a call less than a period less 2 ms after
///    the previous frame when capped: [`RenderStatus::NotDue`], with
///    nothing drawn or advanced.
/// 4. After a lost device, a new device; every creature is rebuilt.
/// 5. The frame begins: a surface frame acquires its drawable, and a
///    layer's drawable that does not match [`Stage::layer_settings`]
///    returns [`RenderStatus::LayerSettings`]. A failure here commits
///    nothing.
/// 6. The commit point: the queued scene commands, stage time, actor
///    states and clock reference change together and are never replayed,
///    even if the rest of the frame fails, so retrying the same
///    `target_time` advances nothing.
/// 7. Builds are asked for; landed builds are uploaded; face sets and new
///    edges that landed, and sets released, change each robot's layers;
///    a plaza layout that landed is installed, and the next one started if
///    due; robots whose face is drawable (and, in the plaza, whose place
///    is laid out) take over; held commands that are due reach their
///    actors; each drawn robot's mood is chosen; and the frame is drawn,
///    submitted, then presented or read back.
/// 8. Only a presented or read-back frame publishes its statistics, its
///    anchors and tap outlines, and the [`Event::Ready`] of each robot it
///    showed for the first time.
///
/// # Creatures
///
/// Each build of a key is a new generation. A robot appears in the first
/// frame after its build lands with the face set of the key's latest mood
/// drawable and, in the plaza, a place for its generation in the installed
/// layout; a changed spec keeps the old robot drawn, at its own place,
/// until the new one takes over, in the key's latest mood and status loop.
/// A build whose spec has since changed, or whose key was removed, is
/// discarded unseen. Robots build on worker threads, or inside the render
/// call that first needs them ([`crate::BuildMode::Inline`]).
///
/// # The plaza
///
/// [`StageView::Plaza`], the default view, shows the whole cast, placed by
/// [`crate::Plaza`] layouts ([`avatar_3d_wgpu::plaza::layout`]) and seen
/// straight ahead through each layout's camera. A layout job places the
/// robots eligible for the plaza, in cast order: each key's robot shown,
/// and a newly built robot whose face set is drawable, each from its
/// footprint in its neutral rest pose without the idle layer
/// ([`crate::rest_footprint`]). One job runs at a time, on a thread of its
/// own or inline, and one starts when the frame's aspect or the eligible
/// robots differ from the last job's, at most once every
/// [`crate::LAYOUT_INTERVAL`] seconds of stage time. A finished job whose
/// aspect is still the frame's replaces the installed layout, even if the
/// robots changed meanwhile, and places those of its robots that are
/// still eligible; a job for another aspect is discarded. Either way the
/// next starts if the input still differs.
///
/// A robot is drawn in the plaza, and its [`Event::Ready`] sent, only once
/// the installed layout places its generation, so robots appear as layouts
/// land, and a replaced robot keeps its old place until a layout places
/// the new one: a new footprint never borrows an old place. A removed
/// robot vanishes at once and leaves its place empty until the next
/// layout. Robots jump to their new places. A resize that keeps the
/// aspect keeps the installed layout and its framing.
///
/// # The stage camera
///
/// [`StageView::Stage`] shows one creature through the stage camera,
/// which frames the box the creature reaches
/// ([`avatar_3d::model::Model::reach`]) with
/// [`avatar_3d::model::camera::frame_box`] from [`Stage::orbit`]'s yaw
/// and pitch on the frame's aspect, at [`Stage::zoom`]'s zoom. Until the
/// host first orbits, each creature is seen from its own type's yaw: a
/// robot, a Wild++ creature, a Pixel critter, a Sprout or a Knitted toy
/// from
/// [`avatar_3d::model::camera::AZIMUTH`], where on a square frame at the
/// default pitch and zoom a robot's camera is the robot's own
/// ([`avatar_3d::model::Model::camera`]), and a Wild creature from
/// [`crate::WILD_AZIMUTH`]. At every allowed orbit and zoom the whole box
/// stays within [`avatar_3d::model::camera::FILL`] of the frame.
///
/// While the host shows the creature's 2D picture in a square of the view
/// ([`Stage::set_picture`]), the stage camera is instead fitted to that
/// picture ([`crate::picture_view`]), with a lens shift placing the square,
/// and the orbit and zoom wait until the square is cleared.
/// [`Stage::picture_margins`] tells the host how large to make the view
/// round the square; in a smaller view a creature is drawn a little
/// smaller than its picture rather than leaving the view
/// ([`Stage::set_picture`]). [`Stage::turn_in`] turns the fitted creature
/// from straight on, as its picture faces, to its own type's yaw, each
/// frame of the turn fitted to the picture at that frame's yaw.
///
/// The box and camera take tens of milliseconds to work out, which only a
/// creature shown alone needs, so a creature is built with them, and with
/// its fit to its picture, only when its key is staged, or its margins were
/// asked for, as the build is asked for
/// ([`crate::BuildRequest::staged`]). Staging a creature already built
/// without them has a worker work them out ([`crate::Builder::frame`]);
/// until that job lands the frames keep drawing the view drawn before, the
/// plaza or the creature staged before, with their anchors and taps, so no
/// frame shows the creature through any camera but its own, and a build of
/// the staged key takes over only once framed. No render call works them
/// out.
///
/// # On screen
///
/// Each presented or read-back frame publishes, for reads, each drawn
/// creature's anchors ([`Stage::anchors`]) and the outlines of its parts
/// that [`Stage::tap`] hits, in view points through that frame's camera
/// and size. Both name exactly the creatures the frame drew.
///
/// # Faces
///
/// A robot is built with the face set (the head face and each stalk eye,
/// open and blinking, and on a Wild++ creature or a Sprout its front
/// surface in that mood) of the key's latest mood. Each other set is
/// rasterized from the genome on a worker when first needed and uploaded
/// at the start of a frame; none stays on the CPU after upload. A Wild++
/// creature's or a Sprout's front surface is resident, released and drawn
/// again at a new edge with the rest of its mood's set, and the surface
/// shown is always the drawn mood's.
///
/// - **Drawn mood.** Each robot has a drawn mood: the mood whose set its
///   head and stalk eyes show, and whose status lights, LEDs, bulb and
///   beacon the robot shows, so lights and face never disagree. When the
///   pose asks for another face and that set is resident, the drawn mood
///   becomes it on the first frame whose blink is at least [`crate::SHUT`],
///   or [`crate::LATE_AFTER`] seconds of stage time after the later of the
///   pose asking for it and the set becoming drawable, whichever comes
///   first. A frame step that skips a blink (at 1 fps, say) defers the
///   switch rather than showing it with open eyes. A request superseded
///   before its set lands never switches in. [`FrameStats`] counts each
///   switch made off a blink.
/// - **Held commands.** A [`Stage::set_state`] that changes the mood, or a
///   [`Stage::play`] whose reaction shows a face, whose face set is not
///   drawable is held instead of reaching the actor, and the set is
///   rasterized at once. Once a key has a held command, its later
///   `set_state` and `play` calls wait behind it in the host's order; a
///   later `set_state` replaces a waiting one (mood and status loop
///   together), and a later `play` a waiting one, joining the tail: held
///   `set_state(A)`, `play(R)`, `set_state(B)` deliver R, then B, and never
///   A. The head of the queue reaches the actor at the start of the first
///   frame its set is drawable, or the first frame at least
///   [`crate::HOLD_AT_MOST`] seconds of stage time after the frame that
///   took it; the commands behind it follow in the same frame while each
///   one's set is drawable or its own time is up. [`FrameStats`] counts
///   held commands.
/// - **Resident sets.** A robot keeps resident its drawn mood's set (never
///   released), its pose's set, the sets of the face changes its actor has
///   coming, those its held commands need, and while it rests asleep the
///   set of the face it wakes into. Any other set is released
///   once no frame has drawn or needed it for [`crate::RELEASE_AFTER`]
///   seconds of stage time.
/// - **Texture edge.** All of a robot's layers share one edge, a power of
///   two from 64 to 512 px ([`crate::edge_target`]). Each drawn robot aims
///   at the edge one of its canvases needs on the frame, worked out on
///   every drawn frame through the frame's camera at the robot's place: for
///   a robot shown alone, its largest canvas through the stage camera,
///   within its reach box; in the plaza, its face's canvas through the
///   plaza layout's camera, within the box that holds its reach
///   ([`avatar_3d::model::Model::bound`]), so the plaza's many creatures
///   keep small layers ([`crate::EdgeCanvas`]). A larger edge is
///   rasterized at once, a smaller one once the
///   target has stayed at or below half the edge for
///   [`crate::SHRINK_AFTER`] seconds. The old layers keep showing, scaled,
///   until the whole new set is uploaded, a robot has at most one new edge
///   on its way, and one that is no longer wanted when it lands is
///   dropped. Robots not drawn keep their edge. A key first listed is
///   built at the largest edge the latest plaza frame aimed its robots at,
///   or [`crate::FIRST_EDGE`] before any plaza frame drew a robot.
/// - **Knit detail.** A Knitted toy's faces are drawn at a knit detail
///   size ([`crate::knit_detail_target`]): the size its 2D drawing's
///   whole frame would be shown at for the toy to look as large as it is
///   drawn, worked out on every drawn frame with its edge. Its first frame
///   chooses its active detail tier ([`crate::KNIT_TIERS`]) from that size
///   and wants its faces drawn at it, rounded to a whole pixel; from then
///   on the tier changes only when the size passes a tier boundary by more
///   than [`crate::KNIT_HYSTERESIS`], which wants the faces drawn at the
///   new size, and within a tier they keep the size that chose it. The
///   size travels with the edge in every request, and a face set, talking
///   faces or layers land only on layers of the same edge and size: one
///   asked for before the tier changed is never shown after. The move to
///   the new size is made as a move to a new edge is, the old layers
///   showing until it lands. The toy's knitting is drawn each frame at its
///   size kept within the tier of the faces its layers hold
///   ([`crate::DrawItem::knit_detail_px`]), so knitting and faces change
///   tier on the same frame.
///   A toy first listed is built at the largest size the latest plaza
///   frame drew a toy at, or [`crate::FIRST_KNIT_DETAIL`] before any did.
///
/// # Rest
///
/// [`Stage::settle`] and [`Stage::settle_instantly`] bring a creature to
/// rest ([`avatar_3d::motion::rest`]), and [`Event::Settled`] reports the
/// first frame its robot holds still: its pose no longer changes, its
/// drawn face is the one the pose asks for, its layers are steady (a
/// coming move to smaller layers, which draws it no differently, does not
/// count), it has no held command or new build on its way, and no turn
/// into its fitted view ([`Stage::turn_in`]) is running. A robot
/// resting after an
/// instant settle switches its drawn mood as soon as the set is drawable,
/// without waiting for a blink. Any later [`Stage::set_state`] or
/// [`Stage::play`] of the key wakes it, easing back from the still pose,
/// and so does a [`Stage::set_speaking`] level above silence; a settle
/// given while the creature talks waits until it has been quiet for
/// [`avatar_3d::motion::SPEECH_HUSH`] seconds.
///
/// When a drawn frame finds everything in view holding still (each key of
/// the cast in the plaza, with no plaza layout due; the staged key
/// alone), the host may stop calling render until it gives a command: the
/// next frame, after any gap, advances no stage time and counts no
/// dropped frames, so no time passes at rest. A robot that appears for a
/// key at rest, built for the first time or again, shows its rest at once.
///
/// # Pause
///
/// [`Stage::pause`] stops stage time and frees every GPU resource but the
/// surface (robots, faces, frame and readback targets) as soon as no
/// render call is running: at once, or at the end of the running one. The
/// host makes no further call for it. Until [`Stage::resume`], render
/// calls return [`RenderStatus::Paused`] without drawing, builds and
/// layouts that land are discarded, [`Stage::anchors`] is empty,
/// [`Stage::tap`] hits nothing, and commands queue. Each key keeps its
/// spec, mood and status loop, and the view, orbit, zoom, size and fps cap
/// stay. After resume the next frames rebuild what the scene needs: each
/// creature reappears once rebuilt (and, in the plaza, laid out), in its
/// latest mood with its status loop started at that frame and no reaction
/// playing.
///
/// # Destroy
///
/// Dropping the stage cancels queued builds and waits only for the builds
/// and the plaza layout already running, so it blocks for at most about
/// one build or layout. Drop it once, after the host's last other call.
pub struct Stage<R: Renderer> {
    shared: Shared,
    core: Mutex<Core<R>>,
    target: Target,
    /// The frame size of the latest [`Stage::resize`] (or creation), width
    /// in the high 32 bits: what a texture handed to a render call must
    /// match, checked before the call takes any command.
    size: AtomicU64,
    /// Set while a render call runs, so a second one returns `Busy`.
    rendering: AtomicBool,
    /// Whether the latest accepted [`Stage::set_picture`] set a square, so
    /// [`Stage::turn_in`] can refuse a turn with nothing to fit.
    picture_set: AtomicBool,
    /// Set by `pause` until the thread that next holds the frame lock has
    /// taken the pause and freed the GPU resources.
    pause_waiting: AtomicBool,
}

/// A render call's turn: clears the running flag when the call ends,
/// however it ends.
struct Turn<'a>(&'a AtomicBool);

impl<'a> Turn<'a> {
    fn take(flag: &'a AtomicBool) -> Option<Self> {
        // A refused call makes no turn: dropping one would clear the
        // running call's flag.
        if flag.swap(true, Ordering::Acquire) {
            None
        } else {
            Some(Self(flag))
        }
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl<R: Renderer> Stage<R> {
    /// A stage drawing through `renderer` into a frame of
    /// `width_px` × `height_px` device pixels at `scale` device pixels per
    /// point, building creatures with [`CreatureBuilder`].
    pub fn new(
        renderer: R,
        width_px: u32,
        height_px: u32,
        scale: f64,
        options: StageOptions,
    ) -> Result<Self, StageError> {
        Self::with_builder(
            renderer,
            width_px,
            height_px,
            scale,
            options,
            Arc::new(CreatureBuilder),
        )
    }

    /// A stage as [`Stage::new`] makes, building robots with `builder`.
    pub fn with_builder(
        renderer: R,
        width_px: u32,
        height_px: u32,
        scale: f64,
        options: StageOptions,
        builder: Arc<dyn Builder>,
    ) -> Result<Self, StageError> {
        if !valid_scale(scale) {
            return Err(StageError::InvalidArgument);
        }
        let target = renderer.target();
        let shared = Shared::new();
        shared.layer.store(renderer.layer_settings().map(Arc::new));
        let builds = Builds::new(options, builder, Arc::clone(&shared.memory));
        let memory = Arc::clone(&shared.memory);
        Ok(Self {
            shared,
            core: Mutex::new(Core::new(
                renderer, width_px, height_px, scale, builds, memory,
            )),
            target,
            size: AtomicU64::new(pack(width_px, height_px)),
            rendering: AtomicBool::new(false),
            picture_set: AtomicBool::new(false),
            pause_waiting: AtomicBool::new(false),
        })
    }

    /// Where this stage's frames go.
    pub fn target(&self) -> Target {
        self.target
    }

    /// Replaces the cast. Rows are checked in order for their type, then
    /// version, then genome length; a row failing one is skipped with that
    /// reason, and a valid row whose key already has a valid row earlier in
    /// the batch is skipped as a duplicate. The new cast is the first valid
    /// row of each key, in batch order; a key with no valid row is removed
    /// and vanishes from the next frame. Each skipped row is reported once
    /// as an [`Event::Skipped`] and never drawn as a default.
    pub fn set_creatures(&self, specs: &[CreatureSpec]) {
        let cast = spec::check(specs);
        self.scene(SceneCommand::SetCreatures(cast));
    }

    /// Sets a creature's mood and status loop. A mood change whose face set
    /// is not drawable yet is held until it is, for at most
    /// [`crate::HOLD_AT_MOST`] seconds of stage time (see the type's
    /// Faces section). For a key in the cast whose robot is not built yet,
    /// the latest call is kept and the robot starts in it. For a key not in
    /// the cast, the call is dropped and reported as an
    /// [`Event::CommandDropped`].
    pub fn set_state(&self, key: &str, mood: Mood, status_loop: Option<StatusLoop>) {
        self.scene(SceneCommand::SetState {
            key: key.to_owned(),
            mood,
            status_loop,
        });
    }

    /// Plays a reaction. A reaction showing a face whose set is not
    /// drawable yet is held until it is, for at most
    /// [`crate::HOLD_AT_MOST`] seconds of stage time, as is any call behind
    /// a held one (see the type's Faces section). For a key whose robot is
    /// not built yet, or not in the cast, the call is dropped and reported
    /// as an [`Event::CommandDropped`].
    pub fn play(&self, key: &str, reaction: Reaction) {
        self.scene(SceneCommand::Play {
            key: key.to_owned(),
            reaction,
        });
    }

    /// Settles a creature into `rest`, so it comes to hold a pose that no
    /// later frame changes and the host can stop rendering (see the type's
    /// Rest section). A reaction playing finishes first; then the status
    /// loop and the idle layer fade out, and the robot eases into its rest:
    /// [`Rest::Awake`] holds the mood's posture with the eyes open,
    /// [`Rest::Asleep`] shuts the eyes on the neutral face
    /// ([`avatar_3d::motion::ASLEEP_FACE`]), drops the head and dims the
    /// lights.
    /// [`Event::Settled`] reports when the pose is still. A later
    /// [`Stage::set_state`] or [`Stage::play`] wakes it. Held behind any
    /// held command of the key; for a key whose robot is not built yet, the
    /// robot starts in the rest; for a key not in the cast, the call is
    /// dropped and reported as an [`Event::CommandDropped`].
    pub fn settle(&self, key: &str, rest: Rest) {
        self.scene(SceneCommand::Settle {
            key: key.to_owned(),
            rest,
            instant: false,
        });
    }

    /// Settles a creature into `rest` at once, for hosts under the
    /// system's reduced-motion setting: the next frame that applies it
    /// draws the still pose of the creature's latest mood without a status
    /// loop, with no posture blend, no fade and the face switched without
    /// a blink, and [`Event::Settled`] follows that frame. A typical call
    /// follows `set_state(key, mood, None)`. When the face it rests with
    /// (the latest mood's awake, the neutral face asleep) is not drawable
    /// yet, the settle is held until it is, for at most
    /// [`crate::HOLD_AT_MOST`] seconds of stage time, as face commands are.
    /// Otherwise as [`Stage::settle`].
    pub fn settle_instantly(&self, key: &str, rest: Rest) {
        self.scene(SceneCommand::Settle {
            key: key.to_owned(),
            rest,
            instant: true,
        });
    }

    /// Gives the level of the voice a creature speaks with: its linear
    /// amplitude from 0 to 1, where 1 is full scale (0 dBov, decibels relative to full scale), the scale
    /// WebRTC's `audioLevel` uses; without WebRTC, the root mean square of
    /// the samples in −1 to 1. A host gives it about every 0.1 s while the
    /// creature speaks, and 0 when the speech stops. The level is clamped
    /// to 0 to 1, and NaN counts as 0.
    ///
    /// Each level is an event at the frame that takes it
    /// ([`avatar_3d::motion::speech`]): the stage reads it on a loudness
    /// scale (from [`avatar_3d::motion::SPEECH_QUIET_DB`] to
    /// [`avatar_3d::motion::SPEECH_LOUD_DB`]), smooths it, and from the
    /// smoothed level opens the mouth, nods and tilts the head a little and
    /// pulses the status lights, over the idle layer, any status loop and
    /// under any reaction. The mouth shows the opening nearest the smoothed
    /// level among the mood's own mouth, half open and fully open
    /// ([`avatar_3d::model::TALK_OPENINGS`]): the drawn mood's talking
    /// faces are rasterized when the creature first talks, at the edge its
    /// layers have, and until they are on the GPU only the head and the
    /// lights move. A level above silence wakes a creature at rest; a
    /// settle waits until the speech has been 0 for
    /// [`avatar_3d::motion::SPEECH_HUSH`] seconds. A level for a key whose
    /// robot is not shown yet, or not in the cast, is dropped without an
    /// event.
    pub fn set_speaking(&self, key: &str, level: f32) {
        let level = if level.is_nan() {
            0.0
        } else {
            f64::from(level.clamp(0.0, 1.0))
        };
        self.scene(SceneCommand::Speak {
            key: key.to_owned(),
            level,
        });
    }

    /// Shows one creature alone, or the whole cast. The stage camera's
    /// orbit and zoom are kept across views.
    pub fn set_view(&self, view: StageView) {
        self.scene(SceneCommand::SetView(view));
    }

    /// Turns the stage camera round a creature shown alone
    /// ([`StageView::Stage`]) to `yaw_deg` degrees round from its front
    /// (+z) toward +x, the viewer's right, as [`crate::View::orbit`] turns,
    /// and `pitch_deg` degrees above the floor. Both are absolute and hold
    /// for every creature shown alone from then on; the pitch is clamped to
    /// [`crate::MIN_PITCH`]..[`crate::MAX_PITCH`]. Until the first call
    /// each creature is seen from its own type's yaw,
    /// [`avatar_3d::model::camera::AZIMUTH`] for a robot, a Wild++
    /// creature, a Pixel critter, a Sprout or a Knitted toy and
    /// [`crate::WILD_AZIMUTH`] for a Wild creature,
    /// and from
    /// [`avatar_3d::model::camera::ELEVATION`]. The plaza is always seen
    /// straight ahead. While a picture square is set
    /// ([`Stage::set_picture`]) the camera does not move: the fit holds only
    /// at the drawing's own view, so the orbit is kept and takes effect once
    /// the square is cleared. A non-finite angle is refused and changes
    /// nothing.
    pub fn orbit(&self, yaw_deg: f64, pitch_deg: f64) -> Result<(), InvalidArgument> {
        if !yaw_deg.is_finite() || !pitch_deg.is_finite() {
            return Err(InvalidArgument);
        }
        self.scene(SceneCommand::Orbit {
            yaw: yaw_deg,
            pitch: pitch_deg,
        });
        Ok(())
    }

    /// Sets the stage camera's distance from a creature shown alone, as a
    /// multiple of the distance that frames it, clamped to
    /// [`crate::MIN_ZOOM`]..[`crate::MAX_ZOOM`]; 1 is the default.
    /// Absolute, and for the stage view only. While a picture square is set
    /// ([`Stage::set_picture`]) the camera does not move: the zoom is kept
    /// and takes effect once the square is cleared. A non-finite zoom is
    /// refused and changes nothing.
    pub fn zoom(&self, zoom: f64) -> Result<(), InvalidArgument> {
        if !zoom.is_finite() {
            return Err(InvalidArgument);
        }
        self.scene(SceneCommand::Zoom(zoom));
        Ok(())
    }

    /// Fits the creature shown alone ([`StageView::Stage`]) to its own 2D
    /// picture, which the host shows in `square` of the view, or with
    /// `None` frames it as before, through the orbit and zoom, exactly as a
    /// stage that was never given a square does.
    ///
    /// The square is in view points, as [`Stage::tap`] and
    /// [`Stage::anchors`] take them: the x and y of its top-left corner and
    /// its edge. The picture is the square `avatar::render_image` draws for
    /// the creature's row in the neutral mood, taken as drawn at the
    /// square's edge in device pixels, rounded. With a square, the camera
    /// stands on the ray from the middle of the creature's rest pose at its
    /// own type's yaw ([`crate::WILD_AZIMUTH`] for a Wild creature,
    /// [`avatar_3d::model::camera::AZIMUTH`] for the other types) and
    /// [`avatar_3d::model::camera::ELEVATION`], looking back along it,
    /// keeps the field of view, and stands at the distance where the
    /// creature's neutral rest pose, its vertices with no shadow, takes the
    /// height of its drawing's ink box (everything the neutral drawing
    /// paints but its ground shadow) mapped into the square; a lens shift
    /// ([`crate::View::shift`]) then moves the image so the rest pose takes
    /// the box's bottom and horizontal centre ([`crate::picture_view`]). So
    /// the creature looks the same wherever the square sits in the view.
    /// Its width follows the 3D view, a few percent off the drawing's, as
    /// the camera looks from the side and above. While the square is set,
    /// [`Stage::orbit`] and [`Stage::zoom`] do not move the camera; they
    /// are kept for when it is cleared. Anchors and taps follow the fitted
    /// camera, its shift included; the plaza is unaffected.
    ///
    /// A host may size its view smaller than some creature's margins
    /// ([`Stage::picture_margins`]), such as to fixed margins chosen before
    /// the first frame. That creature then draws a little smaller than its
    /// picture rather than leaving the view: when its margins need more
    /// room on some side than the view leaves round the square, the camera
    /// backs off along the same ray, at the same yaw and pitch and placed by
    /// the same lens shift, by the least that keeps its whole reach (every
    /// pose its reach box samples and its ground shadow) inside the view,
    /// and its rest pose still stands on the picture's ground line, centred
    /// on the ink box ([`avatar_3d::model::fit::PictureFit::fit_within`]).
    /// This holds while the picture's feet point, the ink box's bottom at
    /// its horizontal centre, lies inside the view; with that point on or
    /// outside the view's edge, as with the square partly outside the view,
    /// no shrink helps and the creature keeps its unshrunk fit. A creature
    /// whose margins fit the view keeps its fit exactly. Only in a view
    /// shorter than the square can a creature fail to fit at all; it is
    /// then framed as without a square.
    ///
    /// The square holds for every creature shown alone from the next drawn
    /// frame on, until it is changed or cleared. A square with a value
    /// that is not finite, or an edge of 0 or less, is refused and changes
    /// nothing.
    pub fn set_picture(&self, square: Option<PictureSquare>) -> Result<(), InvalidArgument> {
        if square.is_some_and(|s| !s.valid()) {
            return Err(InvalidArgument);
        }
        // Stored before the command is queued, so a turn asked for after
        // this call on the same thread queues after it.
        self.picture_set.store(square.is_some(), Ordering::SeqCst);
        self.scene(SceneCommand::SetPicture(square));
        Ok(())
    }

    /// Turns the creature fitted to its picture ([`Stage::set_picture`])
    /// in from straight on, as its 2D picture faces, to its fitted view, so
    /// a host crossfading from the picture to the stage shows no jump in
    /// the creature's angle. The next drawn frame shows the creature shown
    /// alone fitted to its picture from yaw 0 at its type's own pitch
    /// ([`avatar_3d::model::camera::ELEVATION`]); from that frame on the yaw
    /// eases to its type's own ([`crate::WILD_AZIMUTH`] for a Wild
    /// creature, [`avatar_3d::model::camera::AZIMUTH`] for the other types)
    /// over `seconds` of stage time, by 3s² − 2s³ of the share s of
    /// `seconds` gone. Each frame of the turn is a whole fit at its yaw
    /// ([`avatar_3d::model::fit::PictureFit::turned`]), placed in the
    /// square by the same rules as the fit at rest (lens shift, shrink into
    /// a small view, the picture's ground point, and framing as without a
    /// square where it cannot fit), so the creature keeps its picture's
    /// size and place as it turns; from the first frame at or after the
    /// end, the view is the fitted view itself, bit for bit. Anchors and
    /// taps follow each frame's camera.
    ///
    /// The turn counts as motion: no frame of it holds still, so stage time
    /// runs through it even for a creature at rest, and no
    /// [`Event::Settled`] goes out until it has ended. A creature at rest
    /// whose `Settled` went out before reports it again on the first frame
    /// after the turn that holds still. Once the turn has ended, frames
    /// cost what they did before it.
    ///
    /// A later call starts the turn again from straight on. Clearing the
    /// square, or setting another, ends a running turn at once; setting the
    /// same square again does not. The plaza ignores the turn, as it
    /// ignores the square, and the turn's time runs on there.
    ///
    /// Refused, changing nothing, unless the latest square set is a square
    /// (not `None`) and `seconds` is finite, above 0 and at most
    /// [`crate::MAX_TURN_IN`]. Never waits.
    pub fn turn_in(&self, seconds: f64) -> Result<(), InvalidArgument> {
        let valid = seconds.is_finite() && seconds > 0.0 && seconds <= MAX_TURN_IN;
        if !valid || !self.picture_set.load(Ordering::SeqCst) {
            return Err(InvalidArgument);
        }
        self.scene(SceneCommand::TurnIn(seconds));
        Ok(())
    }

    /// How far the creature of `key` reaches beyond its picture's square
    /// when it is fitted to it ([`Stage::set_picture`]): above, left, right
    /// and below, each a share of the square's edge, 0 or more
    /// ([`crate::picture_fit`]). A host sizes the stage's view to hold the
    /// square grown by them.
    ///
    /// They hold every pose the creature's reach box samples
    /// ([`avatar_3d::model::Model::reach`]), the reach box's corners
    /// standing in for its vertices, and its ground shadow, in every view
    /// that holds the square grown by them, wherever the square sits and
    /// however wide the view is: the fitted camera places the square by its
    /// lens shift, so neither changes the creature's image. Only the view's
    /// height against the square's edge does, a little, as a taller view
    /// moves the camera back, so the margins are the most each side needs
    /// over views from the grown square's height to
    /// [`avatar_3d::model::fit::LARGEST_VIEW`] times it and in the far
    /// limit ([`avatar_3d::model::fit::margins`]).
    ///
    /// Never waits. It returns `None` until the creature built for the
    /// key's latest row is fitted, which takes about as long as working out
    /// its stage camera; the first call for a key asks a worker to do that
    /// work, as showing the creature alone does, from the next drawn frame.
    /// The result arrives in a later render call, so a host waiting for it
    /// keeps drawing frames even while every creature is settled. Asking
    /// again before then asks nothing more. A key not in the cast, and
    /// every key while the stage is paused, gets `None`; a key that is
    /// dropped from the cast forgets the request.
    pub fn picture_margins(&self, key: &str) -> Option<PictureMargins> {
        if let Some(margins) = self.shared.margins.load().get(key) {
            return Some(*margins);
        }
        self.scene(SceneCommand::WantMargins(key.to_owned()));
        None
    }

    /// Sets the frame's size in device pixels and the device pixels per
    /// point. The next render call reconfigures the surface or targets, so
    /// no frame is drawn at another size than the last resize. A size of 0
    /// draws nothing until resized. A scale that is not finite and above 0
    /// is refused and changes nothing. A stage drawing into a host's
    /// texture takes, from its next render call, only a texture of this
    /// size. A stage on a `CAMetalLayer` sets nothing on the layer: the
    /// host sets its drawable size itself, on the main thread, and the
    /// stage takes the size for its camera, anchors and taps from here and
    /// draws each frame at its drawable's own size.
    pub fn resize(&self, width_px: u32, height_px: u32, scale: f64) -> Result<(), InvalidArgument> {
        if !valid_scale(scale) {
            return Err(InvalidArgument);
        }
        self.size.store(pack(width_px, height_px), Ordering::SeqCst);
        self.lifecycle(Lifecycle::Resize {
            width_px,
            height_px,
            scale,
        });
        Ok(())
    }

    /// Caps the frame rate: a render call less than 1 / `fps` s, less
    /// 2 ms, after the previous frame returns [`RenderStatus::NotDue`]. 0
    /// means uncapped, the default.
    pub fn set_max_fps(&self, fps: u32) {
        self.lifecycle(Lifecycle::SetMaxFps(fps));
    }

    /// Pauses the stage and frees its GPU resources as soon as no render
    /// call runs: here, unless one is running, which frees them when it
    /// ends. Never waits. From this call until [`Stage::resume`],
    /// [`Stage::anchors`] is empty and [`Stage::tap`] hits nothing.
    pub fn pause(&self) {
        self.shared.paused.store(true, Ordering::SeqCst);
        self.lifecycle(Lifecycle::Pause);
        self.pause_waiting.store(true, Ordering::SeqCst);
        // Pairs with the fence after a render call lets go of the frame
        // lock: either this thread sees the lock free, or that call sees
        // the pause waiting, so the release is never missed.
        fence(Ordering::SeqCst);
        self.serve_pause();
    }

    /// Resumes a paused stage. The next frame sets the clock's origin and
    /// the following frames rebuild the creatures.
    pub fn resume(&self) {
        self.shared.paused.store(false, Ordering::SeqCst);
        self.lifecycle(Lifecycle::Resume);
    }

    /// Each drawn creature's `headTop`, `face` and `ground` anchors
    /// ([`crate::ANCHOR_NAMES`]) in the latest presented or read-back
    /// frame: at that frame's pose and place, projected through its camera,
    /// in view points (device pixels over the scale, origin top-left, y
    /// down). The stage view lists only the creature shown. Empty before
    /// the first frame and while paused.
    pub fn anchors(&self) -> Vec<ScreenAnchor> {
        if self.shared.paused.load(Ordering::SeqCst) {
            return Vec::new();
        }
        self.shared.snapshot.load().screen.anchors.clone()
    }

    /// The key of the creature at `(x, y)` in view points (origin top-left,
    /// y down) in the latest presented or read-back frame, and a
    /// [`Reaction::Poke`] queued for it, as [`Stage::play`] queues one.
    ///
    /// Each part of a drawn robot is hit within the convex outline, in
    /// that frame, of the corners of its rest bounding box moved by each
    /// bone it follows. A Wild creature's skinned parts are split, once
    /// per build, into groups of triangles by the bone their vertices'
    /// weights favour most, and each group is hit within the outline of
    /// the box round its vertices as that frame poses them, so every
    /// triangle drawn lies inside some outline and a turning limb moves
    /// only its own. Where outlines overlap, the part nearest the camera
    /// wins. The ground shadow is never hit. The frame's own size and
    /// camera are used, so a resize made since does not change the answer.
    /// `None` on a miss, before the first frame and while paused.
    pub fn tap(&self, x: f64, y: f64) -> Option<String> {
        if self.shared.paused.load(Ordering::SeqCst) {
            return None;
        }
        let key = self.shared.snapshot.load().screen.tap(x, y)?.to_owned();
        self.play(&key, Reaction::Poke);
        Some(key)
    }

    /// The key [`Stage::tap`] would return at `(x, y)`, without queueing a
    /// poke. For tests, which tap whole frames pixel by pixel without
    /// moving the creatures they tap.
    #[doc(hidden)]
    pub fn hit(&self, x: f64, y: f64) -> Option<String> {
        if self.shared.paused.load(Ordering::SeqCst) {
            return None;
        }
        Some(self.shared.snapshot.load().screen.tap(x, y)?.to_owned())
    }

    /// The keys of the creatures [`Stage::tap`] can hit in the latest
    /// presented or read-back frame, in draw order: those with a part
    /// outline on screen. For tests, which check that it names the
    /// creatures the frame drew.
    #[doc(hidden)]
    pub fn hit_keys(&self) -> Vec<String> {
        if self.shared.paused.load(Ordering::SeqCst) {
            return Vec::new();
        }
        self.shared.snapshot.load().screen.hit_keys()
    }

    /// Takes every event waiting. Each event goes to exactly one caller,
    /// whichever threads call. At most [`crate::EVENT_CAPACITY`] wait; when
    /// more come, the oldest are dropped and their number is reported first
    /// in an [`Event::Overflow`].
    pub fn events(&self) -> Vec<Event> {
        self.shared.events.drain()
    }

    /// The statistics the latest presented or read-back frame published.
    pub fn frame_stats(&self) -> FrameStats {
        self.shared.snapshot.load().stats
    }

    /// The properties the host sets on the `CAMetalLayer` of a stage made
    /// on one (`Stage::with_layer`, on Apple platforms with the `gpu`
    /// feature), on the main thread: before the first render call, and
    /// again whenever a render call returns [`RenderStatus::LayerSettings`],
    /// as after a lost device, when the stage draws with a new device.
    /// `None` for a stage of any other target. Like the other reads, it
    /// never waits, so the host can read it on the main thread just before
    /// setting it.
    pub fn layer_settings(&self) -> Option<LayerSettings> {
        self.shared.layer.load().as_deref().copied()
    }

    /// What the stage holds in memory now, and the most it has held since
    /// it was made or [`Stage::reset_memory_peaks`] was last called: GPU
    /// memory by kind, as the renderer counts it, and the texture pixels
    /// held on the CPU. A diagnostic for measurements; like the other
    /// reads, it never waits.
    pub fn memory_report(&self) -> MemoryReport {
        self.shared.memory.report()
    }

    /// Starts a new window for [`Stage::memory_report`]'s peaks: each peak
    /// becomes its figure now, so a peak reached before this call is not
    /// reported after it. Never waits.
    pub fn reset_memory_peaks(&self) {
        self.shared.memory.reset_peaks();
    }

    /// Draws a frame at `target_time` and presents it on the surface.
    pub fn render_to_surface(&self, target_time: f64) -> Result<(), RenderStatus> {
        self.render(target_time, Target::Surface).map(|_| ())
    }

    /// Draws a frame at `target_time` and reads it back.
    pub fn render_to_image(&self, target_time: f64) -> Result<Image, RenderStatus> {
        self.render(target_time, Target::Image)
            .map(|image| image.expect("an image stage reads every frame back"))
    }

    fn render(&self, target_time: f64, target: Target) -> Result<Option<Image>, RenderStatus> {
        self.render_into(target_time, target, |_, _| true, |_| {})
    }

    /// A render call for `target`. With the frame lock held and before
    /// anything else changes, `hand` gives the renderer what this call
    /// draws into, checked against the size of the latest resize, or
    /// returns false to refuse it with [`RenderStatus::WrongTarget`];
    /// `let_go` runs once the call is done with it, drawn or not, so the
    /// renderer keeps nothing of it between calls.
    pub(crate) fn render_into(
        &self,
        target_time: f64,
        target: Target,
        hand: impl FnOnce(&mut R, (u32, u32)) -> bool,
        let_go: impl FnOnce(&mut R),
    ) -> Result<Option<Image>, RenderStatus> {
        let entry = Instant::now();
        let Some(turn) = Turn::take(&self.rendering) else {
            return Err(RenderStatus::Busy);
        };
        if target != self.target {
            return Err(RenderStatus::WrongTarget);
        }
        if !target_time.is_finite() {
            return Err(RenderStatus::InvalidArgument);
        }
        let result = {
            let mut core = self.core.lock().unwrap_or_else(PoisonError::into_inner);
            let size = unpack(self.size.load(Ordering::SeqCst));
            if hand(core.renderer_mut(), size) {
                let result = core.render(&self.shared, target_time, entry);
                let_go(core.renderer_mut());
                result
            } else {
                let_go(core.renderer_mut());
                Err(RenderStatus::WrongTarget)
            }
        };
        drop(turn);
        // Pairs with the fence in `pause`.
        fence(Ordering::SeqCst);
        self.serve_pause();
        result
    }

    /// Takes a waiting pause if the frame lock is free; never waits for it.
    fn serve_pause(&self) {
        while self.pause_waiting.load(Ordering::SeqCst) {
            let mut core = match self.core.try_lock() {
                Ok(core) => core,
                Err(TryLockError::Poisoned(e)) => e.into_inner(),
                Err(TryLockError::WouldBlock) => return,
            };
            self.pause_waiting.store(false, Ordering::SeqCst);
            core.take_commands(&self.shared);
        }
    }

    fn scene(&self, command: SceneCommand) {
        self.shared.commands.push(Command::Scene(command));
    }

    fn lifecycle(&self, command: Lifecycle) {
        self.shared.commands.push(Command::Lifecycle(command));
    }
}

fn valid_scale(scale: f64) -> bool {
    scale.is_finite() && scale > 0.0
}

/// A frame size as one atomic word: width high, height low.
fn pack(width_px: u32, height_px: u32) -> u64 {
    (u64::from(width_px) << 32) | u64::from(height_px)
}

/// The size [`pack`] made the word of.
fn unpack(size: u64) -> (u32, u32) {
    ((size >> 32) as u32, size as u32)
}
