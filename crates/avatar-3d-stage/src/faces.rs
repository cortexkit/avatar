//! Faces on the GPU: which face sets each robot keeps resident, the edge
//! its texture layers are drawn at, a Knitted toy's knit detail size and
//! tier, and the mood its face shows.
//!
//! A robot is built with one mood's face set. Every other set is
//! rasterized from the genome on a worker when it is first needed, and
//! released once unused for [`RELEASE_AFTER`] seconds of stage time. Its
//! face changes only to a resident set, and only under a blink, so a frame
//! never shows a missing face, two faces, or lights from another mood.
//!
//! What a creature's layers are rasterized at is its [`Raster`]: the edge
//! they share and, for a Knitted toy, the knit detail size its faces are
//! drawn at. A face set, talking faces or layers made at one raster land
//! only on layers of that raster, so a result asked for before the edge or
//! the toy's detail tier changed is never shown after.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use avatar_3d::model::camera::Bounds;
use avatar_3d::model::{
    talk_binding, texture_slots, Model, MoodSet, TextureContent, TEXTURE_PX_MAX, TEXTURE_PX_MIN,
};
use avatar_3d::motion::math::{cos, sin};
use avatar_3d::motion::{mood_index, Pose};
use avatar_3d::robot::UNIT;
use avatar_3d_wgpu::view::View;
use avatar_small_robots::{Mood, MOODS};

use crate::renderer::LayerChange;

/// The edge in pixels a robot is built at before any frame has worked out
/// the edge it is drawn at.
pub const FIRST_EDGE: u32 = 128;

/// The knit detail size in pixels a Knitted toy is built at before any
/// frame has worked out the size it is drawn at: the first size of the
/// tier whose rows show as grooves. Its first frame then chooses its tier
/// from its own size ([`Faces::aim`]).
pub const FIRST_KNIT_DETAIL: u32 = 56;

/// The knit detail sizes in pixels at which a Knitted toy's 2D drawing
/// changes tier, each the first size of the tier above it: below 40 its
/// eyes are drawn at their smallest size, below 56 its knitting is plain
/// yarn and its embroidery thicker, below 100 its rows show as grooves,
/// and from 100 its stitches as well. The renderer's knit follows the last
/// two ([`avatar_3d::model::GROOVES_FROM`] and
/// [`avatar_3d::model::STITCHES_FROM`]).
pub const KNIT_TIERS: [u32; 3] = [40, 56, 100];

/// How far in pixels a Knitted toy's knit detail size must pass a tier
/// boundary ([`KNIT_TIERS`]) before its tier changes: above the boundary
/// plus this going up, below the boundary less this going down. A toy
/// whose size wavers about a boundary keeps its tier, and asks for nothing.
pub const KNIT_HYSTERESIS: f64 = 2.0;

/// What a creature's layers are rasterized at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Raster {
    /// The edge in pixels every layer shares.
    pub edge: u32,
    /// The knit detail size in pixels a Knitted toy's faces are drawn at;
    /// 0 for every other type.
    pub detail: u32,
}

/// The tier of knit detail size `px`: 0 below the first of [`KNIT_TIERS`],
/// up to 3 from the last.
pub(crate) fn knit_tier(px: f64) -> usize {
    KNIT_TIERS.iter().filter(|b| px >= f64::from(**b)).count()
}

/// The knit detail sizes of tier `tier` ([`knit_tier`]) in whole pixels,
/// its lowest and its highest: from its first size to the last before the
/// next tier's first.
pub(crate) fn knit_tier_range(tier: usize) -> (f64, f64) {
    let lo = tier
        .checked_sub(1)
        .map_or(0.0, |i| f64::from(KNIT_TIERS[i]));
    let hi = KNIT_TIERS
        .get(tier)
        .map_or(f64::INFINITY, |b| f64::from(*b - 1));
    (lo, hi)
}

/// Whether a Knitted toy whose active tier is that of the knit detail size
/// `active` leaves it at size `px`: when `px` is above the tier's upper
/// boundary by more than [`KNIT_HYSTERESIS`], or below its lower one by
/// more.
pub(crate) fn leaves_tier(active: u32, px: f64) -> bool {
    let tier = knit_tier(f64::from(active));
    let above = KNIT_TIERS
        .get(tier)
        .is_some_and(|b| px > f64::from(*b) + KNIT_HYSTERESIS);
    let below = tier
        .checked_sub(1)
        .is_some_and(|i| px < f64::from(KNIT_TIERS[i]) - KNIT_HYSTERESIS);
    above || below
}

/// The whole knit detail size a Knitted toy's faces are drawn at for size
/// `px`: rounded to the nearest pixel and at least 1, as the 2D takes whole
/// sizes and reads 0 as no size at all.
pub(crate) fn knit_detail_px(px: f64) -> u32 {
    // The cast saturates, so a vast size stays a vast size.
    (px.round() as u32).max(1)
}

/// Seconds of stage time a face set stays resident after it was last drawn
/// or needed. The drawn mood's set is never released.
pub const RELEASE_AFTER: f64 = 10.0;

/// Seconds of stage time after which a face set that is resident and asked
/// for switches in without a blink.
pub const LATE_AFTER: f64 = 1.0;

/// Seconds of stage time a held command waits for its face set at most.
pub const HOLD_AT_MOST: f64 = 0.5;

/// Seconds of stage time a robot's edge target must stay at or below half
/// its edge before its layers are drawn again smaller.
pub const SHRINK_AFTER: f64 = 2.0;

/// The blink at and above which the blinking textures show, and a face may
/// switch.
pub const SHUT: f64 = 0.5;

/// Which canvas sets the edge a creature's layers share
/// ([`edge_target`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EdgeCanvas {
    /// The face's canvas: the largest canvas of the face bindings (the
    /// faces and stalk eyes), or of every binding for a creature without a
    /// face. The plaza sizes by it: its face is drawn as finely as the
    /// screen shows it, and its marks, hide, chest and front surface, whose
    /// canvases may be larger, with the face's pixel count over their own
    /// canvas. That keeps the plaza's many creatures small, where a Wild
    /// creature's whole-canvas marks would otherwise set every layer's
    /// edge.
    Face,
    /// The largest canvas of every binding. The single-creature stage
    /// sizes by it, so every layer of the one creature it holds, marks and
    /// hide included, is drawn as finely as the screen shows it.
    Largest,
}

/// The texture edge a robot drawn through `view` with its model origin at
/// `offset` needs, on a frame `height_px` device pixels high, while it
/// moves within `bounds`, sized by `canvas`. The stage aims each robot it
/// draws at it: a robot shown alone through the stage camera, orbited and
/// zoomed, at the origin, within its reach box ([`Model::reach`]), sized by
/// its largest canvas ([`EdgeCanvas::Largest`]); a robot in the plaza
/// through the plaza's camera, at its place in the plaza layout, within the
/// box that holds its reach ([`Model::bound`]), which is never smaller and
/// needs no posing, sized by its face's canvas ([`EdgeCanvas::Face`]).
///
/// It is the smallest power of two from 64 to 512 at least as large as
/// that canvas, projected: its edge in the part's projection units, times
/// the model units per projection unit ([`UNIT`] for a small robot,
/// [`avatar_3d::wild::SCALE`] for a Wild creature,
/// [`avatar_3d::wild_plus::SCALE`] for a Wild++ creature,
/// [`avatar_3d::sprouts::SCALE`] for a Sprout and
/// [`avatar_3d::knitted_toys::SCALE`] for a Knitted toy, whose canvases are
/// their 2D drawings', and [`avatar_3d::pixel_critters::VOXEL`] for a
/// Pixel critter, whose face canvas is
/// [`avatar_3d::pixel_critters::CANVAS_CELLS`] sprite cells across) times
/// the view's device pixels per model unit at the depth of the nearest
/// corner of `bounds` placed at `offset`. Every layer of the robot shares
/// that edge. A box reaching behind the camera needs the largest edge.
pub fn edge_target(
    robot: &Model,
    canvas: EdgeCanvas,
    bounds: Bounds,
    view: &View,
    offset: [f64; 3],
    height_px: u32,
) -> u32 {
    let projector = view.projector();
    let depth = (0..8)
        .map(|i| {
            let corner: [f64; 3] = std::array::from_fn(|k| {
                offset[k]
                    + if i >> k & 1 == 0 {
                        bounds.lo[k]
                    } else {
                        bounds.hi[k]
                    }
            });
            // Behind the camera, or on its plane: no depth.
            projector.project(corner).map_or(f64::NAN, |p| p[2])
        })
        .fold(f64::INFINITY, |a, b| {
            if a.is_nan() || b.is_nan() {
                f64::NAN
            } else {
                a.min(b)
            }
        });
    let extent = canvas_extent(robot, canvas);
    if extent == 0 {
        return TEXTURE_PX_MIN;
    }
    if depth.is_nan() || depth <= 0.0 {
        return TEXTURE_PX_MAX;
    }
    let per_unit = px_per_unit(view, depth, height_px);
    edge_for(f64::from(extent) * projection_unit(robot) * per_unit)
}

/// The knit detail size in pixels of a Knitted toy drawn through `view`
/// with its model origin at `offset`, on a frame `height_px` device pixels
/// high, while it moves within `bounds` (the same box [`edge_target`] is
/// given): the size its 2D drawing's whole frame would be shown at for the
/// toy to look as large as it is drawn, which picks the drawing's detail
/// tier. `None` for a creature with no knitted parts, or whose box's
/// centre is not in front of the camera.
///
/// The 2D's knit detail size is the toy's height on screen times the
/// frame's height ([`avatar_knitted_toys::CANVAS`], 200 units) over the
/// toy's height in the frame
/// ([`avatar_knitted_toys::layout::Fit::detail_px`]). The 3D toy is built
/// from that frame at [`avatar_3d::knitted_toys::SCALE`] model units per
/// frame unit, so its height on screen is its frame height times that
/// scale times the view's device pixels per model unit, and the toy's
/// height cancels: the size is the frame's 200 units, scaled to model
/// units, times the view's device pixels per model unit at the depth of
/// the centre of `bounds` placed at `offset`, where the toy stands.
pub fn knit_detail_target(
    robot: &Model,
    bounds: Bounds,
    view: &View,
    offset: [f64; 3],
    height_px: u32,
) -> Option<f64> {
    robot.knitted_toys.as_ref()?;
    let centre: [f64; 3] = std::array::from_fn(|k| offset[k] + 0.5 * (bounds.lo[k] + bounds.hi[k]));
    let depth = view.projector().project(centre)?[2];
    if depth.is_nan() || depth <= 0.0 {
        return None;
    }
    let frame = f64::from(avatar_knitted_toys::CANVAS) * avatar_3d::knitted_toys::SCALE;
    Some(frame * px_per_unit(view, depth, height_px))
}

/// The device pixels one model unit covers through `view` at `depth` in
/// front of the camera, on a frame `height_px` device pixels high.
fn px_per_unit(view: &View, depth: f64, height_px: u32) -> f64 {
    let half = 0.5 * view.fov_y_degrees.to_radians();
    f64::from(height_px) * cos(half) / (2.0 * depth * sin(half))
}

/// The edge of the canvas `canvas` names on a model, in projection units;
/// 0 without textures.
fn canvas_extent(model: &Model, canvas: EdgeCanvas) -> u32 {
    let largest = |face_only: bool| {
        model
            .textures
            .iter()
            .filter(|t| !face_only || t.binding.content.is_face())
            .map(|t| t.binding.extent)
            .max()
    };
    match canvas {
        EdgeCanvas::Face => largest(true).or_else(|| largest(false)),
        EdgeCanvas::Largest => largest(false),
    }
    .unwrap_or(0)
}

/// Model units per projection unit of a model's parts: [`UNIT`] on a small
/// robot, [`avatar_3d::wild::SCALE`] on a Wild creature,
/// [`avatar_3d::wild_plus::SCALE`] on a Wild++ creature,
/// [`avatar_3d::pixel_critters::VOXEL`], one sprite cell, on a Pixel
/// critter, [`avatar_3d::sprouts::SCALE`] on a Sprout and
/// [`avatar_3d::knitted_toys::SCALE`] on a Knitted toy.
fn projection_unit(model: &Model) -> f64 {
    if model.wild.is_some() {
        avatar_3d::wild::SCALE
    } else if model.wild_plus.is_some() {
        avatar_3d::wild_plus::SCALE
    } else if model.pixel_critters.is_some() {
        avatar_3d::pixel_critters::VOXEL
    } else if model.sprouts.is_some() {
        avatar_3d::sprouts::SCALE
    } else if model.knitted_toys.is_some() {
        avatar_3d::knitted_toys::SCALE
    } else {
        UNIT
    }
}

/// Whether `model` has talking faces to show while it speaks: it has a
/// face, and that face draws a mouth. A model without them never asks for
/// them, and speaks with the nod alone.
pub(crate) fn talks(model: &Model) -> bool {
    talk_binding(model).is_some() && model.motion.talks
}

/// The smallest power of two from 64 to 512 at least `projected`.
fn edge_for(projected: f64) -> u32 {
    let mut edge = TEXTURE_PX_MIN;
    while edge < TEXTURE_PX_MAX && f64::from(edge) < projected {
        edge *= 2;
    }
    edge
}

/// The mood whose face set a texture belongs to: a face, a stalk eye or a
/// Wild++ creature's or a Sprout's front surface
/// ([`TextureContent::Surface`]), which is resident, released and drawn
/// again at a new edge with its mood's faces; `None` for marks, chests and
/// hides, which every mood shares.
fn mood_of(content: TextureContent) -> Option<Mood> {
    content.mood()
}

/// The moods of a set of seven flags in `MOODS` order.
type Moods = [bool; 7];

fn moods_of(set: &Moods) -> impl Iterator<Item = Mood> + '_ {
    MOODS
        .iter()
        .zip(set)
        .filter(|(_, on)| **on)
        .map(|(m, _)| *m)
}

/// Every binding resident when the face sets of `moods` are: the marks,
/// the chest, the hide and those sets', a Wild++ creature's or a Sprout's
/// front surfaces in those moods included, in binding order.
fn resident_bindings(robot: &Model, moods: &Moods) -> Vec<usize> {
    robot
        .textures
        .iter()
        .enumerate()
        .filter(|(_, t)| match mood_of(t.binding.content) {
            Some(m) => moods[mood_index(m)],
            None => true,
        })
        .map(|(i, _)| i)
        .collect()
}

/// Work on a robot's textures that a frame asks a worker for, each at the
/// raster it lands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ask {
    /// One mood's face set.
    Faces { mood: Mood, raster: Raster },
    /// The marks, chest and these face sets at a new raster.
    Layers { moods: MoodSet, raster: Raster },
    /// One mood's talking faces.
    Talk { mood: Mood, raster: Raster },
}

/// Pixels of some bindings.
type Pixels = Vec<(usize, Vec<u8>)>;

/// A move to a new raster, a new edge or a Knitted toy's new knit detail
/// size: the layers rasterized at it so far.
struct EdgeChange {
    raster: Raster,
    /// The marks, chest and the face sets of `moods`, once they land.
    base: Option<Pixels>,
    moods: Moods,
    /// Face sets rasterized at `raster` since, by mood.
    extra: Vec<(Mood, Pixels)>,
}

impl EdgeChange {
    /// Whether this change holds `mood`'s set, or has asked for it.
    fn covers(&self, mood: Mood) -> bool {
        self.moods[mood_index(mood)] || self.extra.iter().any(|(m, _)| *m == mood)
    }
}

/// The layer change a frame makes, until the renderer has made it.
pub(crate) struct Plan {
    change: LayerChange,
    kept: Kept,
}

/// What a [`Plan`] leaves resident, for [`Faces::commit`].
pub(crate) struct Kept {
    resident: Moods,
    raster: Raster,
    talk: Option<Mood>,
}

impl Plan {
    /// The change for the renderer, and what to commit once it is made.
    pub fn split(self) -> (LayerChange, Kept) {
        (self.change, self.kept)
    }
}

/// One robot's face sets and layers.
pub(crate) struct Faces {
    /// What every resident layer is rasterized at.
    raster: Raster,
    /// The moods whose face sets are resident.
    resident: Moods,
    /// When each resident set became drawable, in stage time.
    drawable_at: [f64; 7],
    /// When each mood was last drawn or needed, in stage time.
    last_used: [f64; 7],
    /// Face sets asked of a worker and not landed yet, with their raster.
    in_flight: Vec<(Mood, Raster)>,
    /// Face sets landed at the current raster, installed at the next
    /// frame's start.
    landed: Vec<(Mood, Pixels)>,
    /// The mood whose face set the head and stalk eyes show.
    drawn: Mood,
    /// The face the pose asked for on the latest drawn frame, and since
    /// when it has.
    requested: Mood,
    requested_at: f64,
    /// The edge the robot's layers should have.
    want: u32,
    /// Since when the edge target has stayed at or below half the edge.
    low_since: Option<f64>,
    /// Whether the robot is a Knitted toy, whose faces are drawn at a knit
    /// detail size.
    knits: bool,
    /// A Knitted toy's active knit detail size: the size its faces are
    /// drawn at, set by the request that chose its active tier and kept
    /// until the tier changes. Its layers should have it. 0 for every other
    /// type.
    detail: u32,
    /// Whether a frame has chosen the active tier from the toy's own size,
    /// as its first frame does; until then `detail` is the size it was
    /// built at.
    detail_chosen: bool,
    /// The knit detail size the renderer draws the knitting at this frame:
    /// its size, kept within the tier of the faces its layers hold
    /// ([`Faces::knit_px`]). 0 for every other type.
    knit_px: f64,
    /// The one move to a new raster in progress.
    change: Option<EdgeChange>,
    /// The mood whose talking faces the robot's talking slots hold.
    talk: Option<Mood>,
    /// When talking faces were last needed, in stage time.
    talk_used: f64,
    /// Talking faces asked of a worker and not landed yet, with their
    /// raster.
    talk_in_flight: Option<(Mood, Raster)>,
    /// The raster at which talking faces last came back empty, as they do
    /// for a face that draws no mouth, in any mood: no more are asked for
    /// until the layers move to another raster. This robot is one build,
    /// so a new build of its key starts without it.
    talk_empty_at: Option<Raster>,
    /// Talking faces landed at the current raster, installed at the next
    /// frame's start. They are ordered by [`avatar_3d::talk_index`]: one per
    /// mouth opening, each with the eyes open and blinking.
    talk_landed: Option<(Mood, Pixels)>,
    /// Cancels the robot's work still queued once it is retired.
    pub cancel: Arc<AtomicBool>,
}

impl Faces {
    /// The faces of a robot just uploaded at `t`, built in `mood` at
    /// `raster`, whose resident sets are those of its textures that had
    /// pixels.
    pub fn new(robot: &Model, raster: Raster, mood: Mood, t: f64) -> Self {
        let mut resident = [true; 7];
        for texture in &robot.textures {
            if let Some(m) = mood_of(texture.binding.content) {
                resident[mood_index(m)] &= texture.pixels.is_some();
            }
        }
        let knits = robot.knitted_toys.is_some();
        Self {
            raster,
            resident,
            drawable_at: [t; 7],
            last_used: [t; 7],
            in_flight: Vec::new(),
            landed: Vec::new(),
            drawn: mood,
            requested: mood,
            requested_at: t,
            want: raster.edge,
            low_since: None,
            knits,
            detail: raster.detail,
            detail_chosen: false,
            knit_px: if knits { f64::from(raster.detail) } else { 0.0 },
            change: None,
            talk: None,
            talk_used: t,
            talk_in_flight: None,
            talk_empty_at: None,
            talk_landed: None,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    /// The edge every layer has.
    pub fn edge(&self) -> u32 {
        self.raster.edge
    }

    /// The knit detail size the renderer draws a Knitted toy's knitting at
    /// this frame: its size, kept within the detail tier of the faces its
    /// layers hold ([`knit_tier_range`]). That is its active tier, but for
    /// the frames a move to a new tier's faces is on its way, when it is
    /// still the old tier, so a toy never shows a face drawn for one tier
    /// over knitting drawn for another: the two change tier on the same
    /// frame. 0 for every other type.
    pub fn knit_px(&self) -> f64 {
        self.knit_px
    }

    /// What the layers should be rasterized at.
    fn wanted(&self) -> Raster {
        Raster {
            edge: self.want,
            detail: self.detail,
        }
    }

    /// Whether a result made at `raster` may land on the resident layers:
    /// it is their raster, and the toy's active knit detail size has not
    /// moved off it since, so a face set asked for before the tier changed
    /// is never shown after.
    fn lands_now(&self, raster: Raster) -> bool {
        raster == self.raster && raster.detail == self.detail
    }

    /// Whether a face set or talking faces asked for now at the resident
    /// raster could land: not while a Knitted toy waits for its new tier's
    /// layers, which ask for the sets they must hold themselves.
    fn asks_now(&self) -> bool {
        self.raster.detail == self.detail
    }

    /// The bytes of the pixels landed and not uploaded yet: face sets at
    /// the current raster, and the layers of a move to a new one.
    pub fn cpu_bytes(&self) -> u64 {
        fn bytes(pixels: &Pixels) -> u64 {
            pixels.iter().map(|(_, p)| p.len() as u64).sum()
        }
        let landed: u64 = self.landed.iter().map(|(_, p)| bytes(p)).sum();
        let talk = self.talk_landed.as_ref().map_or(0, |(_, p)| bytes(p));
        let change = self.change.as_ref().map_or(0, |c| {
            c.base.as_ref().map_or(0, bytes) + c.extra.iter().map(|(_, p)| bytes(p)).sum::<u64>()
        });
        landed + talk + change
    }

    /// The mood the head and stalk eyes show.
    pub fn drawn(&self) -> Mood {
        self.drawn
    }

    /// Whether `mood`'s face set is resident, and so drawable.
    pub fn drawable(&self, mood: Mood) -> bool {
        self.resident[mood_index(mood)]
    }

    /// Whether `mood`'s talking faces are resident, and so drawable.
    pub fn talk_drawable(&self, mood: Mood) -> bool {
        self.talk == Some(mood)
    }

    /// Takes talking faces a worker rasterized at `raster`: kept when they
    /// are the ones last asked for and may land on the resident layers
    /// ([`Faces::lands_now`]). Empty ones, which a face that draws no mouth
    /// gets, are remembered instead, so no more are asked for at this
    /// raster.
    pub fn land_talk(&mut self, mood: Mood, raster: Raster, pixels: Pixels) {
        if self.talk_in_flight == Some((mood, raster)) {
            self.talk_in_flight = None;
            if !self.lands_now(raster) {
                return;
            }
            if pixels.is_empty() {
                self.talk_empty_at = Some(raster);
            } else {
                self.talk_landed = Some((mood, pixels));
            }
        }
    }

    /// Starts drawing the robot at `t`, in `mood`, whose set is resident.
    pub fn show(&mut self, mood: Mood, t: f64) {
        self.drawn = mood;
        self.requested = mood;
        self.requested_at = t;
    }

    /// Takes a face set a worker rasterized at `raster`: for the resident
    /// layers when it may land on them ([`Faces::lands_now`]), else for the
    /// move to `raster` in progress, if any.
    pub fn land_faces(&mut self, mood: Mood, raster: Raster, pixels: Pixels) {
        if let Some(i) = self.in_flight.iter().position(|a| *a == (mood, raster)) {
            self.in_flight.swap_remove(i);
        }
        if self.lands_now(raster) {
            if !self.drawable(mood) && self.landed.iter().all(|(m, _)| *m != mood) {
                self.landed.push((mood, pixels));
            }
        } else if let Some(change) = self.change.as_mut().filter(|c| c.raster == raster) {
            if !change.covers(mood) {
                change.extra.push((mood, pixels));
            }
        }
    }

    /// Takes the layers a worker rasterized at a new raster. A change whose
    /// raster is no longer the one wanted is dropped, so a slow change never
    /// replaces a later one.
    pub fn land_layers(&mut self, raster: Raster, pixels: Pixels) {
        let wanted = self.wanted();
        let Some(change) = self
            .change
            .as_mut()
            .filter(|c| c.raster == raster && c.base.is_none())
        else {
            return;
        };
        if raster == wanted {
            change.base = Some(pixels);
        } else {
            self.change = None;
        }
    }

    /// The layer change to make at the start of the frame at `t`, if any:
    /// a move to a new raster once every set kept is rasterized at it, or
    /// else the sets landed since and the release of each set neither drawn
    /// nor needed for [`RELEASE_AFTER`] s. Talking faces landed since
    /// replace those resident, and those resident are released once not
    /// needed for [`RELEASE_AFTER`] s; a move to a new raster leaves them
    /// behind, to be asked for again at the new raster while needed.
    pub fn plan(&mut self, robot: &Model, t: f64) -> Option<Plan> {
        let kept: Moods = std::array::from_fn(|i| {
            self.resident[i] && (MOODS[i] == self.drawn || t - self.last_used[i] < RELEASE_AFTER)
        });
        let wanted = self.wanted();
        if let Some(change) = self.change.as_mut() {
            if change.base.is_some() && change.raster != wanted {
                self.change = None;
            } else if change.base.is_some() && moods_of(&kept).all(|m| change.covers(m)) {
                let change = self.change.take().expect("checked above");
                // Sets needed lately that the new raster already holds come
                // along, though not resident at the old one yet.
                let resident: Moods = std::array::from_fn(|i| {
                    kept[i] || (change.covers(MOODS[i]) && t - self.last_used[i] < RELEASE_AFTER)
                });
                return Some(Self::move_to(robot, change, resident));
            }
        }
        let mut resident = kept;
        for (mood, _) in &self.landed {
            resident[mood_index(*mood)] = true;
        }
        let talk = match &self.talk_landed {
            Some((mood, _)) => Some(*mood),
            None => self.talk.filter(|_| t - self.talk_used < RELEASE_AFTER),
        };
        if resident == self.resident && talk == self.talk {
            return None;
        }
        let mut fresh: Pixels = self.landed.drain(..).flat_map(|(_, p)| p).collect();
        // A talking face's slot follows the robot's textures.
        let first = robot.textures.len();
        if let Some((_, pixels)) = self.talk_landed.take() {
            fresh.extend(pixels.into_iter().map(|(k, p)| (first + k, p)));
        }
        fresh.sort_by_key(|(i, _)| *i);
        let mut bindings = resident_bindings(robot, &resident);
        if talk.is_some() {
            bindings.extend(first..texture_slots(robot));
        }
        Some(Plan {
            change: LayerChange {
                edge: self.raster.edge,
                knit_detail_px: self.raster.detail,
                resident: bindings,
                fresh,
            },
            kept: Kept {
                resident,
                raster: self.raster,
                talk,
            },
        })
    }

    /// The change that moves the layers of the marks, the chest and the
    /// face sets of `resident` to a new raster.
    fn move_to(robot: &Model, change: EdgeChange, resident: Moods) -> Plan {
        let bindings = resident_bindings(robot, &resident);
        let mut fresh: Pixels = change
            .base
            .into_iter()
            .flatten()
            .chain(change.extra.into_iter().flat_map(|(_, p)| p))
            .filter(|(i, _)| bindings.binary_search(i).is_ok())
            .collect();
        fresh.sort_by_key(|(i, _)| *i);
        fresh.dedup_by_key(|(i, _)| *i);
        Plan {
            change: LayerChange {
                edge: change.raster.edge,
                knit_detail_px: change.raster.detail,
                resident: bindings,
                fresh,
            },
            kept: Kept {
                resident,
                raster: change.raster,
                talk: None,
            },
        }
    }

    /// Records that the renderer made a plan's change at the frame at `t`.
    pub fn commit(&mut self, kept: Kept, t: f64) {
        for (i, on) in kept.resident.iter().enumerate() {
            if *on && !self.resident[i] {
                self.drawable_at[i] = t;
                self.last_used[i] = t;
            }
        }
        self.resident = kept.resident;
        self.talk = kept.talk;
        if kept.raster != self.raster {
            self.raster = kept.raster;
            self.landed.clear();
            self.talk_landed = None;
            // A builder that drew no talking faces at the old raster is
            // asked once more at the new one.
            self.talk_empty_at = None;
        }
    }

    /// Forgets the sets landed for a change the renderer refused; they are
    /// asked for again while needed.
    pub fn refused(&mut self) {
        self.landed.clear();
        self.talk_landed = None;
    }

    /// Applies the drawn-mood rule on a drawn frame at `t` whose pose is
    /// `pose`: the drawn mood becomes the pose's face once its set is
    /// resident, on a frame whose blink is at least [`SHUT`], or
    /// [`LATE_AFTER`] s after the later of the pose asking for it and its
    /// set becoming drawable. Returns whether it switched late, off a
    /// blink.
    pub fn choose(&mut self, pose: &Pose, t: f64) -> bool {
        if pose.face != self.requested {
            self.requested = pose.face;
            self.requested_at = t;
        }
        if pose.face == self.drawn || !self.drawable(pose.face) {
            return false;
        }
        if pose.blink >= SHUT {
            self.drawn = pose.face;
            return false;
        }
        let since = self
            .requested_at
            .max(self.drawable_at[mood_index(pose.face)]);
        if t - since >= LATE_AFTER {
            self.drawn = pose.face;
            return true;
        }
        false
    }

    /// Applies the drawn-mood rule of a robot resting after an instant
    /// settle, which shows no blink to hide a switch under: the drawn mood
    /// becomes the pose's face as soon as its set is resident.
    pub fn snap(&mut self, pose: &Pose, t: f64) {
        if pose.face != self.requested {
            self.requested = pose.face;
            self.requested_at = t;
        }
        if self.drawable(pose.face) {
            self.drawn = pose.face;
        }
    }

    /// Whether the robot's layers stay as they are: no move to a new raster
    /// is wanted or under way. A target that waits out [`SHRINK_AFTER`] to
    /// draw them smaller does not count: the smaller layers draw the robot
    /// no differently at its size, and while everything in view rests,
    /// stage time, and so that wait, stands still. A robot that holds
    /// still is drawn the same only once this holds.
    pub fn steady(&self) -> bool {
        self.change.is_none() && self.wanted() == self.raster
    }

    /// Updates what the layers should be rasterized at from this frame's
    /// targets at `t`: the edge `target` and, for a Knitted toy, the knit
    /// detail size `knit` ([`knit_detail_target`]). `None` for a robot not
    /// drawn, or drawn where no target is worked out, which keeps what it
    /// has.
    ///
    /// A larger edge is wanted at once, and an edge at or below half the
    /// edge once it has stayed there for [`SHRINK_AFTER`] s.
    ///
    /// A Knitted toy's first frame chooses its active tier from its own
    /// size, and its faces are wanted at that size, rounded to a whole
    /// pixel ([`knit_detail_px`]). From then on the tier changes only when
    /// the size leaves it by more than [`KNIT_HYSTERESIS`]
    /// ([`leaves_tier`]), and the faces are then wanted at the new size;
    /// within the tier they keep the size that chose it. Face sets and
    /// talking faces landed for the old size are dropped, as are those
    /// still to land. The knitting is drawn at the size kept within the
    /// tier of the faces the layers hold ([`Faces::knit_px`]).
    pub fn aim(&mut self, target: Option<u32>, knit: Option<f64>, t: f64) {
        let edge = self.raster.edge;
        match target {
            Some(target) if target > edge => {
                self.want = target;
                self.low_since = None;
            }
            Some(target) if 2 * target <= edge => {
                let since = *self.low_since.get_or_insert(t);
                self.want = if t - since >= SHRINK_AFTER {
                    target
                } else {
                    edge
                };
            }
            _ => {
                self.want = edge;
                self.low_since = None;
            }
        }
        let Some(px) = knit.filter(|_| self.knits) else {
            return;
        };
        let choose = !self.detail_chosen || leaves_tier(self.detail, px);
        self.detail_chosen = true;
        let detail = knit_detail_px(px);
        if choose && detail != self.detail {
            self.detail = detail;
            self.landed.clear();
            self.talk_landed = None;
        }
        let (lo, hi) = knit_tier_range(knit_tier(f64::from(self.raster.detail)));
        self.knit_px = px.clamp(lo, hi);
    }

    /// Marks `needed` as used at `t`, and returns the work to ask for: each
    /// needed set not resident or on its way; the talking faces of
    /// `talking`, the mood drawn while the robot talks, unless resident, on
    /// their way, or come back empty at this raster before; and, while the
    /// wanted raster differs from the resident one, the move to it, one at
    /// a time, with each set it must keep. While a Knitted toy waits for
    /// its new tier's layers, nothing is asked for at the old size: the move
    /// asks for every set it must hold, and talking faces wait for it.
    pub fn asks(&mut self, needed: &[Mood], talking: Option<Mood>, t: f64) -> Vec<Ask> {
        let mut asks = Vec::new();
        let raster = self.raster;
        let now = self.asks_now();
        if let Some(mood) = talking {
            self.talk_used = t;
            let coming = self.talk_landed.as_ref().is_some_and(|(m, _)| *m == mood)
                || self.talk_in_flight == Some((mood, raster));
            let empty = self.talk_empty_at == Some(raster);
            if now && self.talk != Some(mood) && !coming && !empty {
                self.talk_in_flight = Some((mood, raster));
                asks.push(Ask::Talk { mood, raster });
            }
        }
        for &mood in needed {
            let i = mood_index(mood);
            self.last_used[i] = t;
            let coming = self.landed.iter().any(|(m, _)| *m == mood)
                || self.in_flight.contains(&(mood, raster));
            if now && !self.resident[i] && !coming {
                self.in_flight.push((mood, raster));
                asks.push(Ask::Faces { mood, raster });
            }
        }
        // The sets a new raster must hold: those kept resident, and those
        // needed now.
        let wanted: Moods = std::array::from_fn(|i| {
            let kept = self.resident[i]
                && (MOODS[i] == self.drawn || t - self.last_used[i] < RELEASE_AFTER);
            kept || needed.iter().any(|m| mood_index(*m) == i)
        });
        let want = self.wanted();
        if self.change.is_none() && want != raster {
            let moods = wanted;
            self.change = Some(EdgeChange {
                raster: want,
                base: None,
                moods,
                extra: Vec::new(),
            });
            asks.push(Ask::Layers {
                moods: moods_of(&moods).collect(),
                raster: want,
            });
        }
        if let Some(change) = &self.change {
            for mood in moods_of(&wanted) {
                let raster = change.raster;
                if !change.covers(mood) && !self.in_flight.contains(&(mood, raster)) {
                    self.in_flight.push((mood, raster));
                    asks.push(Ask::Faces { mood, raster });
                }
            }
        }
        asks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_are_powers_of_two_from_64_to_512() {
        assert_eq!(edge_for(0.0), 64);
        assert_eq!(edge_for(64.0), 64);
        assert_eq!(edge_for(64.5), 128);
        assert_eq!(edge_for(300.0), 512);
        assert_eq!(edge_for(5000.0), 512);
        assert_eq!(edge_for(f64::NAN), 64);
    }

    #[test]
    fn the_knit_tiers_start_where_the_renderers_knit_changes() {
        assert_eq!(
            f64::from(KNIT_TIERS[1]),
            avatar_3d::model::GROOVES_FROM,
            "grooves"
        );
        assert_eq!(
            f64::from(KNIT_TIERS[2]),
            avatar_3d::model::STITCHES_FROM,
            "stitches"
        );
        for (px, tier) in [
            (0.0, 0),
            (39.9, 0),
            (40.0, 1),
            (55.9, 1),
            (56.0, 2),
            (99.9, 2),
            (100.0, 3),
            (4000.0, 3),
        ] {
            assert_eq!(knit_tier(px), tier, "{px}");
        }
        assert_eq!(knit_tier_range(0), (0.0, 39.0));
        assert_eq!(knit_tier_range(1), (40.0, 55.0));
        assert_eq!(knit_tier_range(2), (56.0, 99.0));
        assert_eq!(knit_tier_range(3), (100.0, f64::INFINITY));
        assert_eq!(knit_detail_px(55.49), 55);
        assert_eq!(knit_detail_px(55.5), 56);
        assert_eq!(knit_detail_px(0.2), 1);
    }

    #[test]
    fn a_knit_tier_is_left_only_more_than_two_pixels_past_its_boundary() {
        for b in KNIT_TIERS {
            let at = f64::from(b);
            // Going up from the size just below the boundary.
            for (px, leaves) in [(at, false), (at + 2.0, false), (at + 2.5, true)] {
                assert_eq!(leaves_tier(b - 1, px), leaves, "{} to {px}", b - 1);
            }
            // Going down from the boundary itself.
            for (px, leaves) in [(at - 1.0, false), (at - 2.0, false), (at - 2.5, true)] {
                assert_eq!(leaves_tier(b, px), leaves, "{b} to {px}");
            }
        }
        assert!(!leaves_tier(1, 0.0), "no tier below the first");
        assert!(!leaves_tier(100, 1e6), "no tier above the last");
        assert!(leaves_tier(30, 200.0), "past several boundaries at once");
    }
}
