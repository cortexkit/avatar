//! Wild++ creatures in 3D: the shipped 2D type `creature.wild-plus` built
//! as a [`Model`] from its layout ([`avatar_wild_plus::Layout`]), at
//! versions 1 to 4.
//!
//! A 3D Wild++ creature is the same individual as its 2D drawing. Its body
//! outline, its anatomy, its face, its colours, its skin paint and its hide
//! pattern all come from the layout of the row's own version and colour
//! scheme; the 3D creature adds only depth, read from the genome's depth
//! bytes 6160 to 6175 ([`Depth`]), which the 2D type never reads. Version
//! 2 with bit 0 of byte 16,002 clear draws what version 1 draws, so it
//! builds the same model, but for its Waiting face; with the bit set its
//! colours change, and so may its face box where the face's backing
//! follows the darker or lighter skin. Version 3 is version 2's creature
//! with its Blocked face drawn as worried waiting rather than anger; its
//! face box holds that face too, so the front flattened under the face can
//! differ from version 2's. Version 4 grows every shape from the genome and
//! makes some creatures lopsided. What follows holds for all of them; what
//! only version 4 does has a section of its own.
//!
//! # Space and units
//!
//! Model space is as [`crate::model`] describes it. A point (x, y) of the
//! 240-unit 2D canvas, y down, at depth z in canvas units toward the
//! viewer, becomes the model point `SCALE · (x − axis, cut − y, z)`
//! ([`to_model`]), where `axis` is the layout's mirror axis
//! ([`Layout::axis_x`], the canvas centre shifted as the 2D drawing shifts
//! a lopsided creature) and `cut` the canvas y of the ground cut. [`SCALE`]
//! was chosen so the median rest height of the Wild++ corpus creatures
//! (`vectors/wild-plus/corpus.tsv`) is within 5% of the median of the
//! robots the same genomes build. Every part's projection coordinates are
//! canvas units, y down, so the 2D drawings lie on the creature exactly
//! where they lie on the canvas.
//!
//! # Body
//!
//! The body is the layout's welded outline inflated about its trunk, the
//! body plan's largest mass, by the inflation the inflated types share
//! ([`crate::inflated::inflate_body`]), as Wild's body is: on [`CELL`]-unit
//! cells, or larger ones for a large body ([`BODY_ESTIMATE`]), about the
//! mirror axis, its front [`Depth::front`] times the radius
//! of the largest disc inside the trunk deep but at least [`DEPTH_FLOOR`]
//! times half the trunk's widest row, its back [`Depth::back`] times the
//! front; a body whose mesh comes out unsound on that grid is inflated
//! again on one a few percent coarser or finer ([`BODY_GRIDS`]). Away from the trunk, the height
//! cap holds the other masses no deeper than they are wide: a capsule
//! along its axis, a polygon along the middles of its chords square to its
//! long axis. The flattening band lies under the whole face canvas
//! ([`Layout::face_canvas`]) and [`BAND_CELLS`] grid cells round it, so every
//! textured-front triangle lies on the flattened front. The body stands
//! on the ground cut, chosen on the whole silhouette, its
//! parts included, so a creature that stands on its feet keeps them on the
//! floor; whatever reaches below the cut is cut away there.
//!
//! # Parts
//!
//! Every anatomy part is built from its shapes as the 2D draws them:
//! tubes, thin sheets, soft solids and balls, set in front of or behind
//! the body by the part's draw order, each touching what it grows from
//! ([`Built`], [`Piece`]). The whole creature leans forward or back by
//! [`Depth::lean`], each point moving along z by the lean times its height
//! above the cut. Where the grid leaves small islands beyond a stretch of
//! the outline or of a shape thinner than its cells, such as a tentacle's
//! tapering tip, an island that does not touch what it belongs to is left
//! out: it is a leftover of the grid, not anything the 2D drawing has.
//!
//! # Version 4
//!
//! A lopsided creature is built even and then bent. The layout hands out the
//! even creature and the bend its drawing goes through
//! ([`avatar_wild_plus::layout::Bend`]), and every solid, joint, tip and
//! anchor here goes through the same one, whatever its depth, so a lean
//! shows from the back and the sides as well. What the drawing moves as one
//! piece, such as a limb that grows out of the skin, moves as one here. The
//! drawings the creature wears are those of the bent creature. An even
//! creature skips the step and is its own mirror image to the last bit.
//!
//! The body is inflated from its bare skin, at most twice, and thin necks and
//! tips are widened first to what the grid can hold. Its coat, the tufts,
//! spines and warts on the skin, is made of small closed solids that belong
//! to the body's mesh; wool and fur have another row on the back, where the
//! drawing says nothing. A part isn't inflated: each of its shapes is made
//! straight from the outline the drawing gives it, so that thin ends stay
//! and round things look round. What is drawn on a shape is a patch that
//! follows its surface, a band goes round the limb, and parts that cross lie
//! in front of each other as they are drawn, as far as they can and still
//! touch the body. The ground cut leaves most of every foot.
//!
//! # Bones
//!
//! `root` lies on the floor under the axis, `body` at the same point,
//! `chest` and `head` above it on the axis, the head's joint below the
//! face, as Wild's. Each part that a mood turns ([`AnatomyPart::turn`] is
//! not 0 in some mood) and that is not drawn over the body has three bones
//! along its spine at 0%, 42% and 78% of its length: `limb.<pair>.<L|R>.0`
//! to `.2` for a part beside the axis (`.L` on the viewer's left, by its
//! root) and `limb.<pair>.C.0` to `.2` for one on it, `<pair>` its group
//! ([`AnatomyPart::pair`]); the tail has `tail.0` to `tail.2` and the crest
//! the one bone `crest`. Every other part, and the masses welded into the
//! body, follow the body's skin. Unlike Wild's, a lobe welded to the
//! body has no arm bones of its own.
//!
//! # Textures
//!
//! A Wild++ model lists, in the order [`crate::inflated::bind_with`]
//! gives: for each mood its face pair (as drawn, then blinking) on the
//! body's face canvas; then each stalk eye's pairs, left eye first, on the
//! eye's own canvas ([`textures::eye_canvas`]) on the ball at its stalk's
//! tip, which shows face slot 2 (left) or 3 (right); then each mood's
//! front surface ([`crate::model::TextureContent::Surface`]: flat paint,
//! hide pattern faded round the face, belly, creases and that mood's skin
//! paint) on the whole canvas, bound facing front, when the front is
//! painted in some mood; then the hide pattern alone on the whole canvas,
//! bound facing back, when the creature has one. A mood's face set is its
//! face pair, its stalk-eye pairs and its front surface; a renderer
//! switches them together. Only the body's face talks.
//!
//! # Anchors and hands
//!
//! The anchors are `ground`, `headTop`, `face` and `hand.L` and `hand.R`
//! ([`crate::inflated::anchors`]). A gesture made with a hand uses, on its
//! side, a side limb, else an ear, antenna, eye stalk or sprout on that
//! side, else a part on the axis that has bones, else the body alone
//! ([`HANDS`]).
//!
//! # Motion
//!
//! Each mood carries the 2D drawing's posture: the parts with bones turn
//! at their roots by their mood turns, the trunk scales and rolls about the
//! ground point by the mood's squash, lift and tilt as the creature's
//! temper scales them, and the root moves only for hops. The reactions and
//! status loops are those every gesturing type shares, made with the hands
//! above, over breathing, glances, blinks, talking and the planted floor
//! rule (`wild_plus/motion.rs`).
#![deny(missing_docs)]

mod bent;
mod body;
mod depth;
mod ground;
mod grown;
mod materials;
mod motion;
mod rig;
mod shapes;
mod textures;

pub use body::{
    Body, AREA_TRIANGLES, BAND_CELLS, BODY_ESTIMATE, BODY_GRIDS, BODY_TRIANGLES, RIM_TRIANGLES,
};
pub use depth::{Depth, FIRST_BYTE as FIRST_DEPTH_BYTE, LAST_BYTE as LAST_DEPTH_BYTE};
pub use materials::{finish, recipe};
pub use rig::{HandKind, Role, HANDS};
pub use shapes::{soft, Built, Eyeball, Piece, BEHIND, EYE_DEPTH, LIFT, NO_TILT, TUCK};
pub use textures::{eye_canvas, EYE_CANVAS, TALK_STEP};

use std::fmt;

use avatar_svg::wild::GENOME_LEN;
use avatar_svg::Mood;
use avatar_wild_plus::layout::AnatomyPart;
use avatar_wild_plus::{Layout, Version};

use crate::mesh::MeshError;
use crate::model::{check_texture_px, BuildOptions, Model, Picture, PictureSource};

/// Model units per canvas unit.
pub const SCALE: f64 = 0.0137;

/// The grid cell a body is inflated on, in canvas units, as for Wild; a
/// large body's is larger ([`BODY_ESTIMATE`]).
pub const CELL: f64 = 4.5;

/// Where the body's inflation grid's levels next to z = 0 lie, over the
/// cell, as for Wild ([`crate::wild::LEVELS`]).
pub const LEVELS: f64 = crate::wild::LEVELS;

/// The least front depth over half the trunk's widest row above the cut:
/// the floor Wild's bodies have ([`crate::wild::DEPTH_FLOOR`]).
pub const DEPTH_FLOOR: f64 = crate::wild::DEPTH_FLOOR;

/// Points each curve of the welded outline is traced with.
pub const OUTLINE_POINTS: usize = 6;

/// Moves a canvas point (x, y), at depth `z` in canvas units toward the
/// viewer, to model space for a creature mirrored about canvas x `axis`
/// and cut at canvas height `cut`.
pub fn to_model([x, y]: [f64; 2], z: f64, axis: f64, cut: f64) -> [f64; 3] {
    [SCALE * (x - axis), SCALE * (cut - y), SCALE * z].map(|v| v + 0.0)
}

/// Why a genome builds no Wild++ model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WildPlusError {
    /// The mesh module refused the body or a part.
    Mesh(MeshError),
}

impl fmt::Display for WildPlusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mesh(e) => write!(f, "the mesh could not be built: {e}"),
        }
    }
}

impl std::error::Error for WildPlusError {}

impl From<MeshError> for WildPlusError {
    fn from(e: MeshError) -> Self {
        Self::Mesh(e)
    }
}

/// What only a Wild++ creature has beside its [`Model`].
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct WildPlusExtension {
    /// The version the creature is drawn at.
    pub version: Version,
    /// Whether it is drawn in the curated-palette (TOG) colours
    /// ([`avatar_svg::wild::Scheme::Tog`]: version 2 or later with bit 0 of
    /// byte 16,002 set).
    pub tog: bool,
    /// Its body plan, one of [`avatar_wild_plus::PLANS`].
    pub plan: &'static str,
    /// Whether it has a face: with none it has no face slot, face textures
    /// or textured-front triangles on its body.
    pub face: bool,
    /// Whether its face draws a mouth, and so has talking faces.
    pub talks: bool,
    /// The decoded depth traits.
    pub depth: Depth,
    /// The canvas y of the ground cut, which lies at model y = 0.
    pub cut: f64,
    /// The canvas x of the mirror axis, which lies at model x = 0.
    pub axis: f64,
    /// For each part of the model, the index in [`Layout::parts`] of the
    /// anatomy part it was built from; `None` for the body.
    pub part_of: Vec<Option<usize>>,
    /// Each anatomy part, in layout order, as the 3D creature has it.
    pub chains: Vec<WildPlusPart>,
}

/// One anatomy part as the 3D creature has it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct WildPlusPart {
    /// Its index in [`Layout::parts`].
    pub layout: usize,
    /// How it moves.
    pub role: Role,
    /// Whether it lies on the viewer's left of the axis (−x), by its root.
    pub left: bool,
    /// What it may serve as when the creature makes a gesture with a hand.
    pub hand: Option<HandKind>,
    /// Its bones from the root: three for a chain or the tail, one for the
    /// crest, none for a part that follows the body.
    pub bones: Vec<usize>,
    /// The model parts built from it, its eye's ball included.
    pub parts: Vec<usize>,
    /// Its tip at rest, in model space.
    pub tip: [f64; 3],
}

/// The Wild++ extension of a model the Wild++ builder made.
///
/// # Panics
///
/// Panics when the model is not a Wild++ creature.
pub fn extension(model: &Model) -> &WildPlusExtension {
    model
        .wild_plus
        .as_ref()
        .expect("a model the Wild++ builder made carries the Wild++ extension")
}

/// The solids of a Wild++ creature in canvas units, before they are
/// leaned and moved to model space, as [`shape`] returns them.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Shape {
    /// The canvas y of the ground cut.
    pub cut: f64,
    /// The creature's height above the cut in canvas units: from the cut
    /// to the highest point of the body and every part's 2D shapes.
    pub height: f64,
    /// The inflated body.
    pub body: Body,
    /// The anatomy parts as built, in layout order.
    pub parts: Vec<Built>,
}

/// Builds the Wild++ creature a stored genome describes at `version`, with
/// every texture drawn.
pub fn build(genome: &[u8; GENOME_LEN], version: Version) -> Result<Model, WildPlusError> {
    build_with(genome, version, BuildOptions::default())
}

/// Builds the Wild++ creature a stored genome describes at `version` with
/// the given options.
///
/// # Panics
///
/// Panics unless [`BuildOptions::texture_px`] is a power of two from
/// [`crate::model::TEXTURE_PX_MIN`] to [`crate::model::TEXTURE_PX_MAX`].
pub fn build_with(
    genome: &[u8; GENOME_LEN],
    version: Version,
    options: BuildOptions,
) -> Result<Model, WildPlusError> {
    let layout = Layout::from_genome(genome, version);
    let model = build_layout(&layout, genome, options)?;
    let (axis, cut) = model
        .wild_plus
        .as_ref()
        .map_or((0.0, 0.0), |w| (w.axis, w.cut));
    let genome = Box::new(*genome);
    Ok(model.with_picture_source(PictureSource::new(move || {
        let tree = match version {
            Version::V1 => avatar_wild_plus::render_tree(&genome, Mood::Neutral, None),
            Version::V2 => avatar_wild_plus::render_tree_v2(&genome, Mood::Neutral, None),
            Version::V3 => avatar_wild_plus::render_tree_v3(&genome, Mood::Neutral, None),
            // Version 4, the one other version there is.
            _ => avatar_wild_plus::render_tree_v4(&genome, Mood::Neutral, None),
        };
        Picture::from_tree(&tree, SCALE, [axis, cut])
    })))
}

/// Builds the creature `layout` describes, reading its depth and motion
/// bytes from `genome`: as [`build_with`], for a layout already made.
///
/// # Panics
///
/// As [`build_with`].
pub fn build_layout(
    layout: &Layout,
    genome: &[u8; GENOME_LEN],
    options: BuildOptions,
) -> Result<Model, WildPlusError> {
    check_texture_px(options.texture_px);
    rig::build(layout, genome, options)
}

/// The canvas-unit solids of the creature `layout` describes with depth
/// traits `depth`; see [`Shape`].
pub fn shape(layout: &Layout, depth: &Depth) -> Result<Shape, WildPlusError> {
    Ok(rig::shape(layout, depth)?)
}

/// Whether a mood turns `part`: it has bones of its own unless it is drawn
/// over the body.
pub fn turns(part: &AnatomyPart) -> bool {
    avatar_small_robots::MOODS
        .iter()
        .any(|&m| part.turn(m) != 0.0)
}

/// Rasterizes one mood's face set at `px` pixels a side from the genome
/// alone, without building the creature: its face pair (as drawn, then
/// blinking), its stalk eyes' pairs and its front surface. Each texture
/// comes with the index of its binding in [`Model::textures`] of the
/// creature the genome builds; a renderer shows them together.
///
/// # Panics
///
/// As [`build_with`].
pub fn face_set(
    genome: &[u8; GENOME_LEN],
    version: Version,
    mood: Mood,
    px: u32,
) -> Result<Vec<(usize, Vec<u8>)>, WildPlusError> {
    check_texture_px(px);
    let layout = Layout::from_genome(genome, version);
    Ok(textures::face_set(&layout, mood, px))
}

/// Rasterizes one mood's talking faces at `px` pixels a side from the
/// genome alone, each with its [`crate::model::talk_index`]: the half and
/// full openings ([`crate::model::TALK_OPENINGS`]), each as drawn and
/// blinking ([`TALK_STEP`] gives the 2D talking step each opening shows).
/// Empty for a creature whose face draws no mouth, or that has no face.
/// Stalk eyes do not talk: they keep the mood's own textures.
///
/// # Panics
///
/// As [`build_with`].
pub fn talking_faces(
    genome: &[u8; GENOME_LEN],
    version: Version,
    mood: Mood,
    px: u32,
) -> Result<Vec<(usize, Vec<u8>)>, WildPlusError> {
    check_texture_px(px);
    let layout = Layout::from_genome(genome, version);
    Ok(textures::talking_faces(&layout, mood, px))
}
