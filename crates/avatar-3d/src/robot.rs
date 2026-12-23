//! Small robots in 3D: the shipped 2D type `creature.small-robots` built as
//! a [`Model`]: plain-data meshes, materials, a skeleton, anchors and
//! textures, with what only a robot has in its [`RobotExtension`].
//!
//! A 3D robot is the same individual as its 2D drawing. Every part,
//! proportion, colour and face comes from the 2D type's layout view
//! ([`avatar_small_robots::layout::Layout`]); the 3D robot adds only depth,
//! read from the genome's depth bytes 6144 to 6153 ([`Depth`]), which the 2D
//! type never reads. Moods are not baked in: the builder makes the neutral
//! rest pose, and a pose's bones move the parts.
//!
//! # Space and units
//!
//! Model space has +y up, the floor at y = 0 and the face looking along
//! +z. x is the 2D x unmirrored as seen from the front, so a name ending in
//! `.L` is on the viewer's left (−x) and `.R` on the right (+x). One model
//! unit is 100 robot units, the units the 2D hulls are built in: about one
//! body width ([`UNIT`]). A point (x, y) of a 2D drawing frame whose ground
//! offset is `oy` (the frame's y plus `oy` is the 2D ground y, which grows
//! downward from the floor at 0) becomes the model point
//! `UNIT · (x, −(y + oy), z)`; [`to_model`] states it once. The 2D picture
//! fit is never applied, so robots keep their relative sizes.
//!
//! # Bones
//!
//! Every robot has `root` at the floor under the middle of its base (it
//! moves only to leave the ground), `body` at the base of the lowest hull
//! (the trunk's pivot) and `head` at the head's base (its pivot in the 2D
//! drawing; on a pod, which has no neck, it sits at the body's joint). The
//! rest are present with their parts:
//!
//! - `neck` at the neck's base;
//! - `upperarm.X`, `forearm.X` and `wrist.X` at the shoulder, elbow and
//!   wrist, and `grip.X` at the wrist for a hand's jaws;
//! - `antenna.N` at each antenna's socket, and `stalk.L`, `stalk.R` at each
//!   eye stalk's base;
//! - `needle` at a chest gauge's centre, and `cable` or `pipe` at the mount
//!   of what trails behind;
//! - `leg.X` at each hip and `foot.X` at its ankle, where X is `L`, `R`, `M`
//!   for a middle leg, or `L1`, `R1`, `L2`… for splayed pairs from the
//!   front; `spring.0` for a pogo spring; `wheel.L`, `wheel.R`, `wheel.M`,
//!   or `wheel.0`, `wheel.1`… for a track's road wheels; `jet.0` at a
//!   hover nozzle's mount, and `exhaust.0` at its outlet, carrying the
//!   flame or the rings below it.
//!
//! # Textures
//!
//! Faces, stalk eyes, hull marks and a chest plate's drawing are drawn by
//! the 2D type into separate layers, as the [`crate::model`] module
//! describes. Projection coordinates and canvases are in robot units: the
//! rest-local 2D (x, y) of the part's texture frame for the hulls and
//! stalk eyes, and the solid's own build coordinates elsewhere. A robot
//! lists every binding whichever textures were rasterized, in a fixed
//! order: for each mood its face pair (as drawn, then blinking); on a
//! stalk robot a pair for each stalk eye in each mood; then the head's and
//! the chassis's marks; then, on a version 4 robot, the head's and the
//! chassis's panels, whose cuts run straight through the hull; then a chest
//! plate's drawing. [`face_set`] draws
//! any mood's faces at any allowed edge from the genome alone.
#![deny(missing_docs)]

mod build;
mod depth;
mod fittings;
mod gear;
mod grown;
mod hulls;
mod limbs;
pub mod mapping;
mod materials;
mod rigging;
mod skeleton;
mod solids;
mod textures;

pub use depth::{Depth, BACK_KINDS, FIRST_BYTE as FIRST_DEPTH_BYTE, LAST_BYTE as LAST_DEPTH_BYTE};
pub use materials::{LightKind, StatusLight, StatusTable};

use avatar_small_robots::layout::Frame;
use avatar_small_robots::{Mood, GENOME_LEN};

use crate::model::{check_texture_px, BuildOptions, Model, Picture, PictureSource};

/// Model units per robot unit: 100 robot units, about one body width, make
/// one model unit.
pub const UNIT: f64 = 0.01;

/// Moves a point of a 2D drawing frame, with depth `z` in robot units, to
/// model space. `oy` is the frame's ground offset at rest: the frame's y
/// plus `oy` is the 2D ground y, which grows downward from the floor at 0.
pub fn to_model([x, y]: [f64; 2], z: f64, oy: f64) -> [f64; 3] {
    [UNIT * x, -UNIT * (y + oy), UNIT * z].map(|v| v + 0.0)
}

/// What only a small robot has beside its [`Model`]: its depth traits,
/// running gear, status colours and the robot-only fields of each part.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct RobotExtension {
    /// The decoded depth traits.
    pub depth: Depth,
    /// The robot-only fields of each part, keyed by part index: entry `i`
    /// belongs to [`Model::parts`]`[i]`.
    pub parts: Vec<RobotPart>,
    /// Resolved colours of every status-painted material and of the chest
    /// LEDs, so no renderer re-implements the 2D status blends.
    pub status: StatusTable,
    /// The running gear's kind and whether it hovers.
    pub gear: GearInfo,
    /// Solids the [`crate::mesh`] module refused for this genome's numbers,
    /// each replaced by a simpler stand-in so that building never fails.
    /// Empty for every genome the tests build.
    pub stand_ins: Vec<&'static str>,
}

/// What the robot builder records of one part beside the model's part:
/// where in the 2D catalogue and layout it comes from.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct RobotPart {
    /// The mapping entry the part realises: a catalogue field and value
    /// ([`mapping::MAPPING`]).
    pub entry: (&'static str, &'static str),
    /// The component the part is, such as `head`, `mast` or `foot`. For a
    /// part of an assembly it is one of the assembly's members
    /// ([`mapping::Kind::Assembly`]).
    pub role: &'static str,
    /// The 2D drawing class of the fitting it comes from, or empty.
    pub class: &'static str,
    /// The 2D frame its placement is given in.
    pub frame: Frame,
    /// Where the 2D layout places the fitting, in `frame`'s robot units.
    pub placement: [f64; 2],
}

/// The running gear as a whole.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct GearInfo {
    /// The decoded gear kind.
    pub kind: &'static str,
    /// Whether the gear hovers in neutral; hover gear lands in sleepy.
    pub hover: bool,
}

/// The robot extension of a model the robot builder made.
///
/// # Panics
///
/// Panics when the model is not a small robot.
pub fn extension(model: &Model) -> &RobotExtension {
    model
        .robot
        .as_ref()
        .expect("a model the robot builder made carries the robot extension")
}

/// Builds the robot a stored genome describes, with every texture drawn.
/// It never fails: every bevel is clamped, down to zero if needed.
pub fn build(genome: &[u8; GENOME_LEN]) -> Model {
    build_with(genome, BuildOptions::default())
}

/// A version of `creature.small-robots` the 3D builder draws: the robot
/// and its colours as that version's 2D drawing has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Version {
    /// Version 1: today's colours, whatever bytes 16,000 to 16,002 hold
    /// ([`avatar_small_robots::decode`]).
    V1,
    /// Version 2: the same robot in the colours bit 0 of byte 16,002 picks:
    /// today's when it is 0, the TOG colours (`avatar_svg::wild::tog`) when
    /// it is 1 ([`avatar_small_robots::decode_v2`]).
    /// Its meshes, skeleton, motion and texture bindings are version 1's.
    V2,
    /// Version 3: version 2's robot, blocked as worried waiting rather than
    /// anger ([`avatar_small_robots::decode_v3`]). Its meshes, skeleton and
    /// texture bindings are version 2's, and so is every mood but Blocked,
    /// whose face, lights and pose are version 3's.
    V3,
    /// Version 4: version 3's robot with every part grown from more of the
    /// genome ([`avatar_small_robots::decode_v4`]): its own outlines, arms,
    /// hands, running gear and fittings, panels that run round its hulls,
    /// and in some robots a body that leans or swells to one side. Its
    /// skeleton's bones, its moods and its reactions are version 3's.
    V4,
}

impl Version {
    /// The version a stored row's version number names; `None` for one the
    /// 3D builder does not draw.
    pub fn of(version: u32) -> Option<Self> {
        match version {
            1 => Some(Self::V1),
            2 => Some(Self::V2),
            3 => Some(Self::V3),
            4 => Some(Self::V4),
            _ => None,
        }
    }

    /// The 2D robot the genome describes at this version.
    fn decode(self, genome: &[u8; GENOME_LEN]) -> avatar_small_robots::Creature {
        match self {
            Self::V1 => avatar_small_robots::decode(genome),
            Self::V2 => avatar_small_robots::decode_v2(genome),
            Self::V3 => avatar_small_robots::decode_v3(genome),
            Self::V4 => avatar_small_robots::decode_v4(genome),
        }
    }
}

/// Builds the robot a stored genome describes with the given options.
///
/// # Panics
///
/// Panics unless [`BuildOptions::texture_px`] is a power of two from
/// [`crate::model::TEXTURE_PX_MIN`] to [`crate::model::TEXTURE_PX_MAX`].
pub fn build_with(genome: &[u8; GENOME_LEN], options: BuildOptions) -> Model {
    build_at(genome, Version::V1, options)
}

/// Builds the robot a stored genome describes at `version` with the given
/// options: [`build_with`] at version 1, at version 2 the same model in the
/// colours the genome picks, at version 3 with version 3's Blocked, and at
/// version 4 with its grown parts.
///
/// # Panics
///
/// As [`build_with`].
pub fn build_at(genome: &[u8; GENOME_LEN], version: Version, options: BuildOptions) -> Model {
    check_texture_px(options.texture_px);
    let model = build::robot(
        &version.decode(genome),
        genome,
        matches!(version, Version::V3 | Version::V4),
        options,
    );
    let genome = Box::new(*genome);
    model.with_picture_source(PictureSource::new(move || {
        picture(&version.decode(&genome).render_tree(Mood::Neutral, None))
    }))
}

/// The picture of a robot's neutral 2D tree. The 2D type draws the robot
/// in robot units placed on its 240-unit canvas by a picture fit, a
/// translation and a scale, which every primitive but the ground shadow
/// takes first in its transform chain; a robot unit point (x, y) on the
/// ground frame becomes the model point `UNIT · (x, −y)` ([`to_model`]),
/// so a canvas point (x, y) becomes `UNIT / s · (x − tx, ty − y)`.
fn picture(tree: &avatar_svg::RenderTree) -> Option<Picture> {
    use avatar_svg::{Role, TransformOp};
    // The fit is the chain every drawn primitive's transform begins with.
    let mut chains = tree
        .primitives
        .iter()
        .filter(|p| p.role != Some(Role::GroundShadow))
        .map(|p| p.transform.as_ref().map_or(&[][..], |t| &t.ops[..]));
    let first = chains.next()?;
    let shared = chains.fold(first.len(), |n, ops| {
        first
            .iter()
            .zip(ops)
            .take(n)
            .take_while(|(a, b)| a == b)
            .count()
    });
    let mut fit = first[..shared].iter().peekable();
    // The 2D type leaves out a move of 0 and a scale of 1.
    let (tx, ty) = match fit.next_if(|op| matches!(op, TransformOp::Translate { .. })) {
        Some(&TransformOp::Translate { tx, ty }) => (tx as f64 / 100.0, ty as f64 / 100.0),
        _ => (0.0, 0.0),
    };
    let s = match fit.next() {
        Some(&TransformOp::Scale { sx, .. }) => sx.0 as f64 / (1_u64 << 32) as f64,
        _ => 1.0,
    };
    Picture::from_tree(tree, UNIT / s, [tx, ty])
}

/// Rasterizes one mood's face set at `px` pixels a side from the genome
/// alone, without building the robot: the head face and each stalk eye, as
/// drawn and blinking. Each texture comes with the index of its binding in
/// [`Model::textures`] of the robot the genome builds, in that order, and
/// its pixels are the ones a build at that edge draws: `px` × `px` RGBA8,
/// rows top first, sRGB premultiplied by alpha.
///
/// # Panics
///
/// Panics unless `px` is a power of two from
/// [`crate::model::TEXTURE_PX_MIN`] to [`crate::model::TEXTURE_PX_MAX`].
pub fn face_set(genome: &[u8; GENOME_LEN], mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    face_set_at(genome, Version::V1, mood, px)
}

/// Rasterizes one mood's face set as [`face_set`] does, for the robot the
/// genome describes at `version`.
///
/// # Panics
///
/// As [`face_set`].
pub fn face_set_at(
    genome: &[u8; GENOME_LEN],
    version: Version,
    mood: Mood,
    px: u32,
) -> Vec<(usize, Vec<u8>)> {
    check_texture_px(px);
    textures::face_set(&version.decode(genome), mood, px)
}

/// Rasterizes one mood's talking faces at `px` pixels a side from the
/// genome alone: the head face with its mouth half open and fully open
/// ([`crate::model::TALK_OPENINGS`]), each as drawn and blinking, each with
/// its [`crate::model::talk_index`]. Only the mouth differs from the mood's
/// own face textures: the eyes are drawn alike, so a renderer may swap
/// between the openings on any frame. A stalk robot's eyes keep their own
/// textures. The pixels are as [`face_set`] draws them; empty for a robot
/// without a head face.
///
/// # Panics
///
/// As [`face_set`].
pub fn talking_faces(genome: &[u8; GENOME_LEN], mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    talking_faces_at(genome, Version::V1, mood, px)
}

/// Rasterizes one mood's talking faces as [`talking_faces`] does, for the
/// robot the genome describes at `version`.
///
/// # Panics
///
/// As [`face_set`].
pub fn talking_faces_at(
    genome: &[u8; GENOME_LEN],
    version: Version,
    mood: Mood,
    px: u32,
) -> Vec<(usize, Vec<u8>)> {
    check_texture_px(px);
    textures::talking_faces(&version.decode(genome), mood, px)
}
