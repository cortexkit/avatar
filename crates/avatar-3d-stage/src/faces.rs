//! Faces on the GPU: which face sets each robot keeps resident, the edge
//! its texture layers are drawn at, and the mood its face shows.
//!
//! A robot is built with one mood's face set. Every other set is
//! rasterized from the genome on a worker when it is first needed, and
//! released once unused for [`RELEASE_AFTER`] seconds of stage time. Its
//! face changes only to a resident set, and only under a blink, so a frame
//! never shows a missing face, two faces, or lights from another mood.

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
/// [`avatar_3d::wild::SCALE`] for a Wild creature and
/// [`avatar_3d::wild_plus::SCALE`] for a Wild++ creature, whose canvases
/// are their 2D drawings', and [`avatar_3d::pixel_critters::VOXEL`] for a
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
    let half = 0.5 * view.fov_y_degrees.to_radians();
    let per_unit = f64::from(height_px) * cos(half) / (2.0 * depth * sin(half));
    edge_for(f64::from(extent) * projection_unit(robot) * per_unit)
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
/// [`avatar_3d::wild_plus::SCALE`] on a Wild++ creature and
/// [`avatar_3d::pixel_critters::VOXEL`], one sprite cell, on a Pixel
/// critter.
fn projection_unit(model: &Model) -> f64 {
    if model.wild.is_some() {
        avatar_3d::wild::SCALE
    } else if model.wild_plus.is_some() {
        avatar_3d::wild_plus::SCALE
    } else if model.pixel_critters.is_some() {
        avatar_3d::pixel_critters::VOXEL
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
/// Wild++ creature's front surface ([`TextureContent::Surface`]), which is
/// resident, released and drawn again at a new edge with its mood's faces;
/// `None` for marks, chests and hides, which every mood shares.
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
/// the chest, the hide and those sets', a Wild++ creature's front surfaces
/// in those moods included, in binding order.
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

/// Work on a robot's textures that a frame asks a worker for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ask {
    /// One mood's face set at an edge.
    Faces { mood: Mood, edge: u32 },
    /// The marks, chest and these face sets at a new edge.
    Layers { moods: MoodSet, edge: u32 },
    /// One mood's talking faces at an edge.
    Talk { mood: Mood, edge: u32 },
}

/// Pixels of some bindings.
type Pixels = Vec<(usize, Vec<u8>)>;

/// A move to a new edge: the layers rasterized at it so far.
struct EdgeChange {
    edge: u32,
    /// The marks, chest and the face sets of `moods`, once they land.
    base: Option<Pixels>,
    moods: Moods,
    /// Face sets rasterized at `edge` since, by mood.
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
    edge: u32,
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
    /// The edge every layer has.
    edge: u32,
    /// The moods whose face sets are resident.
    resident: Moods,
    /// When each resident set became drawable, in stage time.
    drawable_at: [f64; 7],
    /// When each mood was last drawn or needed, in stage time.
    last_used: [f64; 7],
    /// Face sets asked of a worker and not landed yet, with their edge.
    in_flight: Vec<(Mood, u32)>,
    /// Face sets landed at the current edge, installed at the next frame's
    /// start.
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
    /// The one move to a new edge in progress.
    change: Option<EdgeChange>,
    /// The mood whose talking faces the robot's talking slots hold.
    talk: Option<Mood>,
    /// When talking faces were last needed, in stage time.
    talk_used: f64,
    /// Talking faces asked of a worker and not landed yet, with their edge.
    talk_in_flight: Option<(Mood, u32)>,
    /// The edge at which talking faces last came back empty, as they do for
    /// a face that draws no mouth, in any mood: no more are asked for until
    /// the layers move to another edge. This robot is one build, so a new
    /// build of its key starts without it.
    talk_empty_at: Option<u32>,
    /// Talking faces landed at the current edge, installed at the next
    /// frame's start. They are ordered by [`avatar_3d::talk_index`]: one per
    /// mouth opening, each with the eyes open and blinking.
    talk_landed: Option<(Mood, Pixels)>,
    /// Cancels the robot's work still queued once it is retired.
    pub cancel: Arc<AtomicBool>,
}

impl Faces {
    /// The faces of a robot just uploaded at `t`, built in `mood` at `edge`,
    /// whose resident sets are those of its textures that had pixels.
    pub fn new(robot: &Model, edge: u32, mood: Mood, t: f64) -> Self {
        let mut resident = [true; 7];
        for texture in &robot.textures {
            if let Some(m) = mood_of(texture.binding.content) {
                resident[mood_index(m)] &= texture.pixels.is_some();
            }
        }
        Self {
            edge,
            resident,
            drawable_at: [t; 7],
            last_used: [t; 7],
            in_flight: Vec::new(),
            landed: Vec::new(),
            drawn: mood,
            requested: mood,
            requested_at: t,
            want: edge,
            low_since: None,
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
        self.edge
    }

    /// The bytes of the pixels landed and not uploaded yet: face sets at
    /// the current edge, and the layers of a move to a new edge.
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

    /// Takes talking faces a worker rasterized: kept when they are the
    /// ones last asked for at the current edge. Empty ones, which a face
    /// that draws no mouth gets, are remembered instead, so no more are
    /// asked for at this edge.
    pub fn land_talk(&mut self, mood: Mood, edge: u32, pixels: Pixels) {
        if self.talk_in_flight == Some((mood, edge)) {
            self.talk_in_flight = None;
            if edge != self.edge {
                return;
            }
            if pixels.is_empty() {
                self.talk_empty_at = Some(edge);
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

    /// Takes a face set a worker rasterized.
    pub fn land_faces(&mut self, mood: Mood, edge: u32, pixels: Pixels) {
        if let Some(i) = self.in_flight.iter().position(|a| *a == (mood, edge)) {
            self.in_flight.swap_remove(i);
        }
        if edge == self.edge {
            if !self.drawable(mood) && self.landed.iter().all(|(m, _)| *m != mood) {
                self.landed.push((mood, pixels));
            }
        } else if let Some(change) = self.change.as_mut().filter(|c| c.edge == edge) {
            if !change.covers(mood) {
                change.extra.push((mood, pixels));
            }
        }
    }

    /// Takes the layers a worker rasterized at a new edge. A change whose
    /// edge is no longer the one wanted is dropped, so a slow change never
    /// replaces a later one.
    pub fn land_layers(&mut self, edge: u32, pixels: Pixels) {
        let Some(change) = self
            .change
            .as_mut()
            .filter(|c| c.edge == edge && c.base.is_none())
        else {
            return;
        };
        if edge == self.want {
            change.base = Some(pixels);
        } else {
            self.change = None;
        }
    }

    /// The layer change to make at the start of the frame at `t`, if any:
    /// a move to a new edge once every set kept is rasterized at it, or
    /// else the sets landed since and the release of each set neither drawn
    /// nor needed for [`RELEASE_AFTER`] s. Talking faces landed since
    /// replace those resident, and those resident are released once not
    /// needed for [`RELEASE_AFTER`] s; a move to a new edge leaves them
    /// behind, to be asked for again at the new edge while needed.
    pub fn plan(&mut self, robot: &Model, t: f64) -> Option<Plan> {
        let kept: Moods = std::array::from_fn(|i| {
            self.resident[i] && (MOODS[i] == self.drawn || t - self.last_used[i] < RELEASE_AFTER)
        });
        if let Some(change) = self.change.as_mut() {
            if change.base.is_some() && change.edge != self.want {
                self.change = None;
            } else if change.base.is_some() && moods_of(&kept).all(|m| change.covers(m)) {
                let change = self.change.take().expect("checked above");
                // Sets needed lately that the new edge already holds come
                // along, though not resident at the old edge yet.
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
                edge: self.edge,
                resident: bindings,
                fresh,
            },
            kept: Kept {
                resident,
                edge: self.edge,
                talk,
            },
        })
    }

    /// The change that moves the layers of the marks, the chest and the
    /// face sets of `resident` to a new edge.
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
                edge: change.edge,
                resident: bindings,
                fresh,
            },
            kept: Kept {
                resident,
                edge: change.edge,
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
        if kept.edge != self.edge {
            self.edge = kept.edge;
            self.landed.clear();
            self.talk_landed = None;
            // A builder that drew no talking faces at the old edge is asked
            // once more at the new one.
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

    /// Whether the robot's layers stay as they are: no move to a new edge
    /// is wanted or under way. A target that waits out [`SHRINK_AFTER`] to
    /// draw them smaller does not count: the smaller layers draw the robot
    /// no differently at its size, and while everything in view rests,
    /// stage time, and so that wait, stands still. A robot that holds
    /// still is drawn the same only once this holds.
    pub fn steady(&self) -> bool {
        self.change.is_none() && self.want == self.edge
    }

    /// Updates the edge the layers should have from this frame's target at
    /// `t`: `None` for a robot not drawn, or drawn where no target is worked
    /// out, which keeps its edge. A larger target is wanted at once, and a
    /// target at or below half the edge once it has stayed there for
    /// [`SHRINK_AFTER`] s.
    pub fn aim(&mut self, target: Option<u32>, t: f64) {
        match target {
            Some(target) if target > self.edge => {
                self.want = target;
                self.low_since = None;
            }
            Some(target) if 2 * target <= self.edge => {
                let since = *self.low_since.get_or_insert(t);
                self.want = if t - since >= SHRINK_AFTER {
                    target
                } else {
                    self.edge
                };
            }
            _ => {
                self.want = self.edge;
                self.low_since = None;
            }
        }
    }

    /// Marks `needed` as used at `t`, and returns the work to ask for: each
    /// needed set not resident or on its way; the talking faces of
    /// `talking`, the mood drawn while the robot talks, unless resident, on
    /// their way, or come back empty at this edge before; and, while the
    /// wanted edge differs from the edge, the move to it, one at a time,
    /// with each set it must keep.
    pub fn asks(&mut self, needed: &[Mood], talking: Option<Mood>, t: f64) -> Vec<Ask> {
        let mut asks = Vec::new();
        if let Some(mood) = talking {
            self.talk_used = t;
            let coming = self.talk_landed.as_ref().is_some_and(|(m, _)| *m == mood)
                || self.talk_in_flight == Some((mood, self.edge));
            let empty = self.talk_empty_at == Some(self.edge);
            if self.talk != Some(mood) && !coming && !empty {
                self.talk_in_flight = Some((mood, self.edge));
                asks.push(Ask::Talk {
                    mood,
                    edge: self.edge,
                });
            }
        }
        for &mood in needed {
            let i = mood_index(mood);
            self.last_used[i] = t;
            let coming = self.landed.iter().any(|(m, _)| *m == mood)
                || self.in_flight.contains(&(mood, self.edge));
            if !self.resident[i] && !coming {
                self.in_flight.push((mood, self.edge));
                asks.push(Ask::Faces {
                    mood,
                    edge: self.edge,
                });
            }
        }
        // The sets a new edge must hold: those kept resident, and those
        // needed now.
        let wanted: Moods = std::array::from_fn(|i| {
            let kept = self.resident[i]
                && (MOODS[i] == self.drawn || t - self.last_used[i] < RELEASE_AFTER);
            kept || needed.iter().any(|m| mood_index(*m) == i)
        });
        if self.change.is_none() && self.want != self.edge {
            let moods = wanted;
            self.change = Some(EdgeChange {
                edge: self.want,
                base: None,
                moods,
                extra: Vec::new(),
            });
            asks.push(Ask::Layers {
                moods: moods_of(&moods).collect(),
                edge: self.want,
            });
        }
        if let Some(change) = &self.change {
            for mood in moods_of(&wanted) {
                let edge = change.edge;
                if !change.covers(mood) && !self.in_flight.contains(&(mood, edge)) {
                    self.in_flight.push((mood, edge));
                    asks.push(Ask::Faces { mood, edge });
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
}
