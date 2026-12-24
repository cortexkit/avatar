//! Knitted toys in 3D: the shipped 2D type `creature.knitted-toys` built as
//! a [`Model`] from its layout ([`avatar_knitted_toys::layout::Layout`]),
//! at versions 1 to 4.
//!
//! A 3D toy is the same individual as its 2D drawing: a crocheted plush
//! with the 2D toy's plan, pieces, sewn-on parts, yarns, felt and face. It
//! comes from the layout of the row's own version and colour scheme at rest
//! (the neutral mood); the 3D toy adds only depth, read from the genome's
//! depth bytes 6144 to 6164 ([`Depth`]), which the 2D type never reads.
//! Version 2 with bit 0 of byte 16,002 clear draws what version 1 draws,
//! so it builds the same model; with the bit set its colours change.
//! Version 3 is version 2's toy with its Blocked face drawn as worried
//! waiting rather than anger, and a calmer Blocked posture to match
//! (`knitted_toys/moods.rs`); the face piece's front is flattened under
//! every mood's face ink, so the new Blocked face can change it. Version 4
//! is version 3's toy with every part grown from the genome; it moves as
//! version 3 does.
//!
//! # Space and units
//!
//! Model space is as [`crate::model`] describes it. A point (x, y) of the
//! 200-unit 2D canvas, y down, at depth z in canvas units toward the
//! viewer, becomes the model point `SCALE · (x − axis, ground − y, z)`
//! ([`to_model`]), where `axis` is the body piece's vertical axis and
//! `ground` the line the toy stands on
//! ([`avatar_knitted_toys::layout::Layout::ground_y`]). Every part's
//! projection coordinates are canvas units, y down, so the 2D drawings lie
//! on the toy where they lie on the canvas.
//!
//! # Shape
//!
//! - **Pieces** (`knitted_toys/pieces.rs`): the body, and a stacked toy's
//!   head, are worked in rounds about their vertical axes: each round a
//!   ring as wide as the 2D outline at its height, as deep as the depth
//!   traits make it, as full as the stuffing. A stacked head sits on its
//!   body, which is pressed in under it; the face piece's front is
//!   flattened under the head's face ink; a toy that sits on its feet has
//!   its body's base lowered onto the floor.
//! - **Parts** (`knitted_toys/parts.rs`): tubes along their 2D spines
//!   (ears, arms, wings, legs, tentacles, tails, horns, antlers and their
//!   tines, eye stalks, antennae), cones (nubs, unicorn horns, spines, a
//!   beak), thin felt (patches, pads, toe beans, frills, plates, a sprout's
//!   leaves, inner ears), stuffed rounds (feet, snouts, a bill, a knitted
//!   belly, eye bumps and eye balls), balls of yarn (pompoms) and strands
//!   (a tuft's loops). Each lies over or behind what it is sewn to as the
//!   2D draws it, touching it.
//! - **Grown toys** (`knitted_toys/grown.rs`): version 4's pieces turn more
//!   often and its parts have outlines and widths of their own, so they are
//!   meshed by how round each thing is. A lopsided toy's pieces are laid out
//!   even and bent as the 2D bends them; its rounds lie straight across the
//!   bent outline, and its parts are sewn onto the bent pieces where the 2D
//!   moves them to.
//!
//! # Look
//!
//! Every knitted surface carries knit coordinates
//! ([`crate::mesh::Mesh::knit`]) and its part's yarn
//! ([`crate::model::Material::yarn`], `knitted_toys/materials.rs`); felt
//! takes [`crate::model::Finish::FELT`]. Each material is the colour the
//! 2D fills its part with.
//!
//! # Textures
//!
//! A toy lists, in the order [`crate::inflated::bind_with`] gives: for
//! each mood its face pair (as drawn, then blinking) on the face canvas,
//! bound to the face piece; then, for a toy whose eyes are mounted, each
//! mounted eye's pairs, the left (−x) eye first, on the eye's own canvas,
//! bound to its eye ball or eye bump. The face texture is the face layer
//! without the mounted eyes: the head's and the snout's ink. It shows in
//! face slot [`crate::model::FACE`] on the snout's (or beak's) front and
//! on the face piece's front except where the snout covers it, so the
//! mouth opens on whichever of them carries it; and, as the 2D draws the
//! face over everything, on the front of whatever else the face's ink may
//! fall on past them, such as a talking mouth spilling onto a belly patch
//! or below a stacked head onto the body
//! ([`KnittedToysExtension::face_surfaces`]). Only front-facing triangles
//! show it. A mounted eye shows in
//! face slot 2 (left) or 3 (right) on its ball's or bump's front, and keeps
//! the mood's own drawing while the toy talks. The faces are drawn at the
//! knit detail size the toy was built for ([`build_detail`]); every canvas
//! is chosen at one fixed size, so the geometry is the same whatever that
//! size is.
//!
//! # Bones
//!
//! `root` lies on the floor under the axis, `body` at the same point,
//! `chest` above it and `head`: on a stacked toy at the neck, the head
//! piece rigid to it; on a one-piece toy 60% of the way from the planted
//! band to the face's lowest point. Arms (both pairs of four), ears, tails,
//! leg tentacles and arm tentacles have three bones along their spines,
//! legs and eye stalks two, gills, frills and a pompom tail one, and an
//! antenna, an antler, a tuft and a sprout one at its base. Horns, spines,
//! plates, nubs, eye bumps, snouts and beaks are rigid to `head`, and a
//! mounted eye follows its stalk's tip or its bump. Feet, a leg's or a leg
//! tentacle's stretch on the floor and a one-piece toy's base are carried
//! wholly by `root`.
//!
//! # Anchors and hands
//!
//! The anchors are `ground`, `headTop`, `face` and `hand.L` and `hand.R`
//! ([`crate::inflated::anchors`]); the hands follow [`HANDS`].
//!
//! # Motion
//!
//! Each mood carries the 2D's pose values for it, with `root` and what it
//! carries on the floor, and entering the happy mood plays a hop
//! (`knitted_toys/moods.rs`). The reactions and status loops are those
//! every gesturing type shares, made with the hands above, over breathing,
//! glances, the soft parts' sway and follow-through, blinks, talking and
//! the planted floor rule (`knitted_toys/motion.rs`).
#![deny(missing_docs)]

mod depth;
mod grown;
mod materials;
mod moods;
mod motion;
mod parts;
mod pieces;
mod rig;
mod rings;
mod textures;

pub use depth::{Depth, FIRST_BYTE as FIRST_DEPTH_BYTE, LAST_BYTE as LAST_DEPTH_BYTE};
pub use materials::{fill, yarn, BUTTON_GLOSS};
pub use moods::{
    pose3d, BLOCKED_WAITS_POSE3D, FOLLOW_LAG, FOLLOW_SHARE, HOP, ONE_PIECE_NOD, POSE3D,
};
pub use parts::{FELT_IN, FELT_OUT, FIN};
pub use pieces::{FLATTENING, FLAT_MARGIN};
pub use rig::{HandKind, HANDS, MAX_BONES, PLANT_FLOOR, TRIANGLE_CAP};
pub use textures::{Canvases, CANVAS_DETAIL, CANVAS_MARGIN, TALK_STEP};

use std::fmt;

use avatar_knitted_toys::layout::{
    EyeMount, FaceOwner, Layout, PartKind, Placement, Plan, Side, Version,
};
use avatar_knitted_toys::DEFAULT_DETAIL_PX;
use avatar_svg::Mood;

use crate::mesh::MeshError;
use crate::model::{check_texture_px, BuildOptions, Model, Picture, PictureSource};

/// The genome's length in bytes.
pub const GENOME_LEN: usize = 16_384;

/// Model units per canvas unit: a toy filling its 200-unit frame stands as
/// tall as a Wild++ creature filling its 240-unit canvas
/// ([`crate::wild_plus::SCALE`]).
pub const SCALE: f64 = crate::wild_plus::SCALE * 240.0 / 200.0;

/// Moves a canvas point (x, y), at depth `z` in canvas units toward the
/// viewer, to model space for a toy about canvas x `axis` standing on
/// canvas y `ground`.
pub fn to_model([x, y]: [f64; 2], z: f64, axis: f64, ground: f64) -> [f64; 3] {
    [SCALE * (x - axis), SCALE * (ground - y), SCALE * z].map(|v| v + 0.0)
}

/// Toy space: canvas units, x from the axis, y up from the floor, z toward
/// the viewer. Every solid is built here, then scaled to model space.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Space {
    pub axis: f64,
    pub ground: f64,
}

impl Space {
    /// The toy-space point of canvas point (x, y) at depth z.
    pub fn at(&self, x: f64, y: f64, z: f64) -> [f64; 3] {
        [x - self.axis, self.ground - y, z].map(|v| v + 0.0)
    }

    /// The canvas point of a toy-space point.
    pub fn canvas(&self, p: [f64; 3]) -> [f64; 2] {
        [p[0] + self.axis, self.ground - p[1]]
    }
}

/// Why a genome builds no toy model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum KnittedToysError {
    /// The mesh module refused a piece or a part.
    Mesh(MeshError),
}

impl fmt::Display for KnittedToysError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mesh(e) => write!(f, "a solid could not be built: {e}"),
        }
    }
}

impl std::error::Error for KnittedToysError {}

impl From<MeshError> for KnittedToysError {
    fn from(e: MeshError) -> Self {
        Self::Mesh(e)
    }
}

/// What a model part was built from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Source {
    /// The layout's piece of this index.
    Piece(usize),
    /// The layout's part of this index.
    Part(usize),
}

/// One sewn-on part as the 3D toy has it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ToyPart {
    /// What the 2D calls it.
    pub kind: PartKind,
    /// The side of the axis it grows on.
    pub side: Side,
    /// Whether the 2D draws it over what it is sewn to or behind it.
    pub placement: Placement,
    /// The model part built from it.
    pub part: usize,
    /// The model part it is sewn to.
    pub host: usize,
    /// Its own bones, from its root; empty for a part that follows its
    /// host or the trunk.
    pub bones: Vec<usize>,
    /// Its spine at rest in model space, from its root to its tip; a
    /// round's centre alone.
    pub spine: Vec<[f64; 3]>,
}

/// A mounted eye as the 3D toy has it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct ToyEye {
    /// Which eye.
    pub owner: FaceOwner,
    /// The model part it lies on: its stalk's ball or its bump.
    pub part: usize,
    /// The face slot that part shows: 2 for the left eye, 3 for the right.
    pub slot: u32,
}

/// The hand a side's gestures use.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct ToyHand {
    /// What serves as the hand.
    pub kind: HandKind,
    /// The layout part it is.
    pub part: usize,
    /// The bone its anchor follows.
    pub bone: usize,
    /// Its anchor at rest, in model space.
    pub at: [f64; 3],
}

/// What only a knitted toy has beside its [`Model`].
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct KnittedToysExtension {
    /// The version the toy is drawn at.
    pub version: Version,
    /// Whether it is drawn in the curated-palette (TOG) colours
    /// ([`avatar_svg::wild::Scheme::Tog`]: version 2 or later with bit 0 of
    /// byte 16,002 set).
    pub tog: bool,
    /// One piece, or a head stacked on a body.
    pub plan: Plan,
    /// The plan's name, such as `ball` or `snowman`.
    pub plan_name: &'static str,
    /// Where the eyes sit.
    pub eye_mount: EyeMount,
    /// Whether its mouth opens for talking: always, as every toy draws a
    /// mouth.
    pub talks: bool,
    /// The decoded depth traits.
    pub depth: Depth,
    /// The canvas y of the floor, which lies at model y = 0.
    pub ground: f64,
    /// The canvas x of the axis, which lies at model x = 0.
    pub axis: f64,
    /// The knit detail size, in pixels, its faces were drawn at.
    pub detail_px: u32,
    /// The face's canvases.
    pub canvases: Canvases,
    /// For each model part, what it was built from.
    pub sources: Vec<Source>,
    /// The model part of each piece, in layout order.
    pub pieces: Vec<usize>,
    /// The model part carrying the face: the head of a stacked toy, or the
    /// one piece.
    pub face: usize,
    /// The model part of the snout, bill or beak, when there is one.
    pub snout: Option<usize>,
    /// Every model part that shows the face texture: the face piece and the
    /// snout, then the surfaces the face's ink may fall on past them (a
    /// stacked toy's body, a patch sewn on a piece, a grown arm or fin that
    /// reaches into the face) that meet the face canvas.
    pub face_surfaces: Vec<usize>,
    /// Each sewn-on part, in layout order.
    pub parts: Vec<ToyPart>,
    /// The mounted eyes, the left first.
    pub eyes: Vec<ToyEye>,
    /// The hand on the viewer's left, then the right; `None` where the toy
    /// makes the gesture with its body alone.
    pub hands: [Option<ToyHand>; 2],
    /// The model parts carried wholly by `root`: feet and what is sewn on
    /// them.
    pub contacts: Vec<usize>,
    /// How coarsely the toy was meshed to keep within [`TRIANGLE_CAP`]: 0
    /// is the finest. For version 4, how often it was meshed again.
    pub density: u8,
}

/// The knitted toys extension of a model the knitted toys builder made.
///
/// # Panics
///
/// Panics when the model is not a knitted toy.
pub fn extension(model: &Model) -> &KnittedToysExtension {
    model
        .knitted_toys
        .as_ref()
        .expect("a model the knitted toys builder made carries the knitted toys extension")
}

/// Builds the toy a stored genome describes at `version`, with every
/// texture drawn at full detail.
pub fn build(genome: &[u8; GENOME_LEN], version: Version) -> Result<Model, KnittedToysError> {
    build_with(genome, version, BuildOptions::default())
}

/// Builds the toy a stored genome describes at `version` with the given
/// options, its faces drawn at full detail ([`DEFAULT_DETAIL_PX`]).
///
/// # Panics
///
/// Panics unless [`BuildOptions::texture_px`] is a power of two from
/// [`crate::model::TEXTURE_PX_MIN`] to [`crate::model::TEXTURE_PX_MAX`].
pub fn build_with(
    genome: &[u8; GENOME_LEN],
    version: Version,
    options: BuildOptions,
) -> Result<Model, KnittedToysError> {
    build_detail(genome, version, options, DEFAULT_DETAIL_PX)
}

/// As [`build_with`], with the faces drawn at the knit detail size
/// `detail_px` (the size in pixels the 2D drawing of the whole frame would
/// be shown at; 0 draws what 256 pixels show, as the 2D does). The
/// geometry does not depend on it.
///
/// # Panics
///
/// As [`build_with`].
pub fn build_detail(
    genome: &[u8; GENOME_LEN],
    version: Version,
    options: BuildOptions,
    detail_px: u32,
) -> Result<Model, KnittedToysError> {
    let layout = Layout::from_genome(genome, version);
    let model = build_layout(&layout, genome, options, detail_px)?;
    let (axis, ground) = model
        .knitted_toys
        .as_ref()
        .map_or((0.0, 0.0), |k| (k.axis, k.ground));
    let genome = Box::new(*genome);
    Ok(model.with_picture_source(PictureSource::new(move || {
        let tree = match version {
            Version::V1 => avatar_knitted_toys::render_tree(&genome, Mood::Neutral, None),
            Version::V2 => avatar_knitted_toys::render_tree_v2(&genome, Mood::Neutral, None),
            Version::V3 => avatar_knitted_toys::render_tree_v3(&genome, Mood::Neutral, None),
            Version::V4 => avatar_knitted_toys::render_tree_v4(&genome, Mood::Neutral, None),
        };
        Picture::from_tree(&tree, SCALE, [axis, ground])
    })))
}

/// Builds the toy `layout` describes, reading its depth and motion bytes
/// from `genome`: as [`build_detail`], for a layout already made.
///
/// # Panics
///
/// As [`build_with`].
pub fn build_layout(
    layout: &Layout,
    genome: &[u8; GENOME_LEN],
    options: BuildOptions,
    detail_px: u32,
) -> Result<Model, KnittedToysError> {
    check_texture_px(options.texture_px);
    rig::build(layout, genome, options, detail(detail_px))
}

/// A detail size as the 2D reads it: 0 is 256.
fn detail(px: u32) -> u32 {
    if px == 0 {
        DEFAULT_DETAIL_PX
    } else {
        px
    }
}

/// Rasterizes one mood's face set at `px` pixels a side from the genome
/// alone, without building the toy, its faces drawn at the knit detail
/// size `detail_px`: its face pair (as drawn, then blinking) and its
/// mounted eyes' pairs. Each texture comes with the index of its binding
/// in [`Model::textures`] of the toy the genome builds; a renderer shows
/// them together.
///
/// # Panics
///
/// As [`build_with`].
pub fn face_set(
    genome: &[u8; GENOME_LEN],
    version: Version,
    mood: Mood,
    px: u32,
    detail_px: u32,
) -> Vec<(usize, Vec<u8>)> {
    check_texture_px(px);
    let layout = Layout::from_genome(genome, version);
    textures::face_set(&layout, detail(detail_px), mood, px)
}

/// Rasterizes one mood's talking faces at `px` pixels a side from the
/// genome alone, each with its [`crate::model::talk_index`]: the half and
/// full openings ([`crate::model::TALK_OPENINGS`]), each as drawn and
/// blinking ([`TALK_STEP`] gives the 2D talking step each opening shows),
/// drawn at the knit detail size `detail_px`. Mounted eyes do not talk:
/// they keep the mood's own textures.
///
/// # Panics
///
/// As [`build_with`].
pub fn talking_faces(
    genome: &[u8; GENOME_LEN],
    version: Version,
    mood: Mood,
    px: u32,
    detail_px: u32,
) -> Vec<(usize, Vec<u8>)> {
    check_texture_px(px);
    let layout = Layout::from_genome(genome, version);
    textures::talking_faces(&layout, detail(detail_px), mood, px)
}
