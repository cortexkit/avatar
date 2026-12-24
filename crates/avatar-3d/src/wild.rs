//! Wild creatures in 3D: the shipped 2D type `creature.wild` built as a
//! [`Model`] from its layout ([`avatar_svg::wild::Layout`]).
//!
//! A 3D Wild creature is the same individual as its 2D drawing. Its body
//! outline, limbs, face, colours, belly, blush and hide pattern all come
//! from the layout of the generation it is drawn at; the 3D creature adds
//! only depth, read from the genome's depth bytes 6160 to 6175 ([`Depth`]),
//! which the 2D type never reads. Only generations with a layout are built:
//! version 3; version 4, which differs from it only in colour; version 5,
//! which differs from version 4 only in its Blocked face, drawn as worried
//! waiting rather than anger, and the Blocked posture that goes with it; and
//! version 6, whose parts grow from the genome and some of whose creatures
//! are lopsided. What follows holds for all of them; what only version 6
//! does has a section of its own.
//!
//! # Space and units
//!
//! Model space is as [`crate::model`] describes it. A point (x, y) of the
//! 240-unit 2D canvas, y down, at depth z in canvas units toward the
//! viewer, becomes the model point `SCALE · (x − 120, cut − y, z)`
//! ([`to_model`]), where `cut` is the canvas y of the ground cut
//! ([`ground_cut`]) and 120 the mirror axis. [`SCALE`] was chosen so the
//! median rest height of the Wild corpus creatures
//! (`vectors/wild/corpus.tsv`) is within 5% of the
//! median of the robots the same genomes build. Every part's projection
//! coordinates are canvas units, y down, so the 2D drawings lie on the
//! body exactly where they lie on the canvas.
//!
//! # Body and limbs
//!
//! The body is the layout's final outline inflated about its trunk by the
//! inflation the inflated types share ([`crate::inflated::inflate_body`])
//! on [`CELL`]-unit cells about the mirror axis and cut flat at the ground
//! cut, its grid's first levels a tenth of a cell from z = 0
//! ([`crate::mesh::Inflation::levels`]) so that thin spikes and limb tips
//! stay in the silhouette. Its front is [`Depth::front`] times the radius
//! of the largest disc inside the trunk (the body ring before limbs are
//! welded on) deep: a disc-shaped body becomes a ball as deep as
//! [`Depth::front`] makes it. A wide, short body, whose largest disc is
//! small for its width, is at least [`DEPTH_FLOOR`] times half the trunk's
//! widest row deep in front instead; it keeps the depth it would have
//! without that floor near its rim and swells to the floor's depth toward
//! its middle ([`crate::mesh::Inflation::swell`]), so that its face's rim
//! turns toward the viewer as before. Its back is [`Depth::back`] times
//! the front.
//! Welded limbs are part of the outline and so of the body. The spec's
//! height cap is realised as a smooth depth scale built from the layout
//! alone ([`scale`]): it holds each welded limb, away from the trunk, to a
//! depth that keeps it no deeper front to back than it is wide, and eases
//! the bulge near the outline under the face box, the region Wild passes
//! for the flattening band, and is exactly 1 elsewhere. Layered limbs are
//! tubes swept along their 2D spines ([`crate::inflated::sweep`]), a
//! mirrored pair as one tube and its
//! mirror image, set just behind the body's middle and tilted rigidly
//! toward or away from the viewer by their pair's depth byte, each swept
//! 1/cos of its tilt longer so that from the front it spans the 2D limb; a
//! tube reaching below the floor is cut flat there. The whole creature
//! leans forward or back by [`Depth::lean`]: each point moves along z by
//! the lean times its height above the cut, which moves nothing across the
//! front view.
//!
//! # Version 6
//!
//! A lopsided creature is built even and then bent. The layout hands out the
//! even creature and the bend its drawing goes through, and every solid,
//! joint, tip and anchor here goes through the same one
//! ([`crate::inflated::Bend`]), whatever its depth, so a lean shows from the
//! back and the sides as well. The drawings it wears are those of the bent
//! creature. An even creature skips the step and is its own mirror image to
//! the last bit.
//!
//! The body is inflated on finer cells than [`CELL`], for its smaller
//! shapes, or on larger ones where it would have more than 12,000 triangles.
//! Its outline is prepared first, so that nothing the drawing shows is lost
//! between the cells: whiskers, needles and thin necks are widened to what
//! the grid can hold, and a fin whose outline crosses itself at the neck is
//! untwisted. A layered limb is a tube with the drawn limb's own width at
//! every point and the shape of its tip, with a tube more for each prong of
//! a fork and for the elbow where the way to its root turns sharply. It
//! passes behind every part of the body its drawing passes behind.
//!
//! # Bones
//!
//! `root` lies on the floor under the axis, `body` at the same point (the
//! trunk's pivot), `chest` and `head` above it on the axis, the head's
//! joint below the face. Each drawn limb that is not frozen has three
//! bones along its spine, `limb.<pair>.<L|R>.0`, `.1` and `.2`, at 0%, 42%
//! and 78% of its length; `.L` is the limb on the viewer's left. Welded
//! limbs that touch each other away from the body are frozen: they have
//! no bones and follow the body. A side of the body with no side limb may
//! have a lobe arm, a bump of the outline that reads as a stubby arm, with
//! one bone `lobe.L` or `lobe.R`.
//!
//! # Textures
//!
//! A Wild model lists, in order: for each mood its face pair (as drawn,
//! then blinking) on the body's face canvas ([`Layout::face_canvas`]),
//! when the creature has a face; then the marks on the front (hide pattern,
//! belly and blush) on the whole canvas, bound
//! [`FacingFront`](crate::model::TextureSurface::FacingFront);
//! then the hide pattern alone on the whole canvas, bound
//! [`FacingBack`](crate::model::TextureSurface::FacingBack), when the
//! creature has one. They are bound as every inflated type's are
//! ([`crate::inflated::bind`]). Only body
//! triangles facing the front whose projection overlaps the face canvas
//! are tagged textured front, so the face is drawn nowhere else.
//! [`face_set`] and [`talking_faces`] draw a mood's faces from the genome
//! alone.
//!
//! # Motion
//!
//! The model's motion ([`crate::motion::Motion`]) is authored for Wild:
//! mood postures from [`POSTURES`] with head and limb attitudes, the idle
//! from the genome's motion bytes, the five reactions and the four status
//! loops written for the creature's own limbs, and the planted floor rule
//! ([`crate::motion::planted`]) with a chain for each limb and lobe arm
//! that has bones. A gesture made with a hand uses, on its side, a side
//! limb, else a lobe arm, else an ear or sprout ([`HANDS`], chosen by
//! [`crate::inflated::choose_hand`]), the limbs the `hand.L`
//! and `hand.R` anchors follow; with none the body plays it alone. A
//! creature without a face cuts its face sets, with no blink, and one
//! whose face draws no mouth talks with the nod alone.
//!
//! Every trunk and head turn, in postures, clips and the idle, is scaled
//! by the gain `clamp(1.1 · H / 2R, 0.3, 1)`, H the rest height and R half
//! the larger of the rest width and depth, since leans shear the skin
//! between the planted base and the head in proportion to the body's width
//! over its height. A reaction's or loop's trunk roll is further scaled by
//! `clamp(0.5 · plant · H / R / 10°, 0.3, 1)`, plant the share of the
//! height, from the floor up, whose skin follows `root` rather than the
//! trunk (the planted band), so the far edge of a wide base lifts by less
//! than half the band; posture rolls are halved. Squash is capped in the pose
//! ([`SQUASH_CAP`]).
#![deny(missing_docs)]

mod body;
mod depth;
mod ground;
pub(crate) mod grown;
mod materials;
mod motion;
mod rig;
mod textures;

// The depth scale a Wild body is inflated with is the shared inflation's.
pub use crate::inflated::scale;
pub use crate::inflated::{ground_cut_of, CUT_FALLBACK, CUT_SPAN, HEAD_TOP_CLEARANCE};
pub use body::{Shape, Tube, DEPTH_FLOOR, LEVELS, SEGMENTS, TUBE_BACK, TUBE_TUCK};
pub use depth::{Depth, FIRST_BYTE as FIRST_DEPTH_BYTE, LAST_BYTE as LAST_DEPTH_BYTE};
pub use ground::ground_cut;
pub use materials::{finish, GLOSS};
pub use motion::{
    HandKind, EAR_HAND_SHARE, HANDS, LOBE_SHARE, MOOD_EARS, MOOD_HEAD, MOOD_SIDES, POSTURES,
    SQUASH_CAP, WELDED_AMP, WELDED_ROOT_SHARE,
};
pub use rig::LimbKind;

use std::fmt;

use avatar_svg::wild::face::{EyeKind, MouthKind};
use avatar_svg::wild::layout::{Side, Topology};
use avatar_svg::wild::{Generation, Layout, LayoutError, GENOME_LEN};
use avatar_svg::Mood;

use crate::mesh::MeshError;
use crate::model::{check_texture_px, BuildOptions, Model, Picture, PictureSource};

/// Model units per canvas unit.
pub const SCALE: f64 = 0.0128;

/// The grid cell the body is inflated on, in canvas units.
pub const CELL: f64 = 4.5;

/// The canvas x every Wild creature is mirror-symmetric about.
pub const AXIS: f64 = 120.0;

/// Moves a canvas point (x, y), at depth `z` in canvas units toward the
/// viewer, to model space for a creature cut at canvas height `cut`.
pub fn to_model([x, y]: [f64; 2], z: f64, cut: f64) -> [f64; 3] {
    [SCALE * (x - AXIS), SCALE * (cut - y), SCALE * z].map(|v| v + 0.0)
}

/// Why a genome builds no Wild model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WildError {
    /// The generation has no layout: versions 1 and 2 are not built in 3D.
    Layout(LayoutError),
    /// The mesh module refused the body or a limb tube.
    Mesh(MeshError),
}

impl fmt::Display for WildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Layout(e) => write!(f, "{e}"),
            Self::Mesh(e) => write!(f, "the mesh could not be built: {e}"),
        }
    }
}

impl std::error::Error for WildError {}

impl From<LayoutError> for WildError {
    fn from(e: LayoutError) -> Self {
        Self::Layout(e)
    }
}

impl From<MeshError> for WildError {
    fn from(e: MeshError) -> Self {
        Self::Mesh(e)
    }
}

/// What only a Wild creature has beside its [`Model`].
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct WildExtension {
    /// The generation the creature is drawn at.
    pub generation: Generation,
    /// How its body and limbs make up its silhouette, as drawn.
    pub topology: Topology,
    /// Its eye kind.
    pub eyes: EyeKind,
    /// Its own mouth kind.
    pub mouth: MouthKind,
    /// Whether it has a face: with none it has no face slot, face textures
    /// or textured-front triangles.
    pub face: bool,
    /// Whether its face draws a mouth, and so has talking faces.
    pub talks: bool,
    /// The decoded depth traits.
    pub depth: Depth,
    /// The canvas y of the ground cut, which lies at model y = 0.
    pub cut: f64,
    /// Every drawn limb, in layout order.
    pub limbs: Vec<WildLimb>,
    /// The lobe arms, left before right.
    pub lobes: Vec<Lobe>,
}

/// One drawn limb as the 3D creature has it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct WildLimb {
    /// The limb pair it belongs to.
    pub pair: usize,
    /// The side of the creature it is on, as the viewer sees it.
    pub side: Side,
    /// Whether it is welded into the body rather than a tube of its own.
    pub welded: bool,
    /// Whether it touches another welded limb away from the body, so it
    /// has no bones and follows the body.
    pub frozen: bool,
    /// What the limb is for in reactions.
    pub kind: LimbKind,
    /// Its three bones from the root, unless frozen.
    pub bones: Option<[usize; 3]>,
    /// The tube part of a layered limb; `None` for a welded limb, and for
    /// the rare layered limb whose whole tube would reach below the floor.
    pub part: Option<usize>,
}

/// A lobe arm: a bump of the body's outline on a side with no side limb,
/// which turns on a bone of its own.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Lobe {
    /// Which side of the body it is on.
    pub side: Side,
    /// Its bone, `lobe.L` or `lobe.R`.
    pub bone: usize,
}

/// The Wild extension of a model the Wild builder made.
///
/// # Panics
///
/// Panics when the model is not a Wild creature.
pub fn extension(model: &Model) -> &WildExtension {
    model
        .wild
        .as_ref()
        .expect("a model the Wild builder made carries the Wild extension")
}

/// Builds the Wild creature a stored genome describes at `generation`, with
/// every texture drawn.
pub fn build(genome: &[u8; GENOME_LEN], generation: Generation) -> Result<Model, WildError> {
    build_with(genome, generation, BuildOptions::default())
}

/// Builds the Wild creature a stored genome describes at `generation` with
/// the given options. Versions 1 and 2 are refused.
///
/// # Panics
///
/// Panics unless [`BuildOptions::texture_px`] is a power of two from
/// [`crate::model::TEXTURE_PX_MIN`] to [`crate::model::TEXTURE_PX_MAX`].
pub fn build_with(
    genome: &[u8; GENOME_LEN],
    generation: Generation,
    options: BuildOptions,
) -> Result<Model, WildError> {
    let layout = Layout::from_genome(genome, generation)?;
    let model = build_layout(&layout, genome, options)?;
    let cut = model.wild.as_ref().map_or(0.0, |w| w.cut);
    let genome = Box::new(*genome);
    Ok(model.with_picture_source(PictureSource::new(move || {
        let tree = avatar_svg::wild::render_tree(&genome, Mood::Neutral, generation);
        Picture::from_tree(&tree, SCALE, [AXIS, cut])
    })))
}

/// Builds the creature `layout` describes, reading its depth and motion
/// bytes from `genome`: as [`build_with`], for a layout made another way,
/// such as [`Layout::new_without_face`].
///
/// # Panics
///
/// As [`build_with`].
pub fn build_layout(
    layout: &Layout,
    genome: &[u8; GENOME_LEN],
    options: BuildOptions,
) -> Result<Model, WildError> {
    check_texture_px(options.texture_px);
    rig::build(layout, genome, options)
}

/// The canvas-unit solids of the creature `layout` describes with depth
/// traits `depth`, before they are leaned and moved to model space: the
/// inflated body with how it was inflated, and the layered limbs' tubes.
pub fn shape(layout: &Layout, depth: &Depth) -> Result<Shape, WildError> {
    Ok(body::shape(layout, depth)?)
}

/// Rasterizes one mood's face pair (as drawn, then blinking) at `px`
/// pixels a side from the genome alone, without building the creature.
/// Each texture comes with the index of its binding in [`Model::textures`]
/// of the creature the genome builds; empty for a creature with no face.
///
/// # Panics
///
/// As [`build_with`].
pub fn face_set(
    genome: &[u8; GENOME_LEN],
    generation: Generation,
    mood: Mood,
    px: u32,
) -> Result<Vec<(usize, Vec<u8>)>, WildError> {
    check_texture_px(px);
    let layout = Layout::from_genome(genome, generation)?;
    Ok(textures::face_set(&layout, mood, px))
}

/// Rasterizes one mood's talking faces at `px` pixels a side from the
/// genome alone, each with its [`crate::model::talk_index`]: the half and
/// full openings ([`crate::model::TALK_OPENINGS`]), each as drawn and
/// blinking ([`TALK_STEP`] gives the 2D talking step each
/// opening shows). Empty for a creature whose face draws no mouth, or that
/// has no face.
///
/// # Panics
///
/// As [`build_with`].
pub fn talking_faces(
    genome: &[u8; GENOME_LEN],
    generation: Generation,
    mood: Mood,
    px: u32,
) -> Result<Vec<(usize, Vec<u8>)>, WildError> {
    check_texture_px(px);
    let layout = Layout::from_genome(genome, generation)?;
    Ok(textures::talking_faces(&layout, mood, px))
}

pub use textures::TALK_STEP;
