//! Sprouts in 3D: the shipped 2D type `creature.sprouts` built as a
//! [`Model`] from its layout ([`avatar_sprouts::layout::Layout`]), at
//! versions 1 to 4.
//!
//! A 3D Sprout is the same individual as its 2D drawing. Its body outline,
//! its shoots and organs, its roots, its coat, its colours, its face and its
//! marks all come from the layout of the row's own version and colour
//! scheme, at rest (the neutral mood); the 3D creature adds only depth,
//! read from the genome's depth bytes 6144 to 6167 ([`Depth`]), which the
//! 2D type never reads. Version 2 with bit 0 of byte 16,002 clear draws
//! what version 1 draws, so it builds the same model but for its Waiting
//! face; with the bit set its colours change. Version 3 is version 2's
//! Sprout with its Blocked face and pose drawn as worried waiting rather
//! than anger; the region flattened under the face covers every mood's
//! face, so the new Blocked face can change the body's front. Version 4 is
//! version 3's Sprout with every part grown from the genome, so that no two
//! are alike, and some creatures are lopsided (see "Version 4" below).
//!
//! # Space and units
//!
//! Model space is as [`crate::model`] describes it. A point (x, y) of the
//! 240-unit 2D canvas, y down, at depth z in canvas units toward the
//! viewer, becomes the model point `SCALE · (x − axis, ground − y, z)`
//! ([`to_model`]), where `axis` is the body's mirror axis at rest
//! ([`avatar_sprouts::layout::Layout::axis_x`]) and `ground` the line the
//! roots stand on ([`avatar_sprouts::layout::Layout::ground_y`]). Every
//! part's projection coordinates are canvas units, y down, so the 2D
//! drawings lie on the creature where they lie on the canvas.
//!
//! # Shape
//!
//! Every solid is as wide as the 2D ink it stands for: the masses the 2D
//! outlines as one (the body, its welded masses, the stems and the roots)
//! are grown by the outline's reach ([`INK`]).
//!
//! - **Body.** The body outline with its weld discs and its rosette lobes at
//!   rest, one mirror-symmetric outline for every kind, inflated through
//!   the shared [`crate::inflated::inflate_body`] as Wild++'s body is: its
//!   band under the face flattened, Wild's depth floor. A body curl (a
//!   taproot's or a pod's tip) and a welded shoot's own axis are tubes in
//!   the body's fill whose root span sinks into the body. A rosette's lobes
//!   keep their rest shape in every mood.
//! - **Stems, roots and tendrils** are tubes swept along their 2D axes with
//!   their widths ([`crate::mesh::spine_tube`]); roots stand on the floor.
//! - **Organs.** Simple blades are thin closed sheets built along their
//!   midribs, and a fan leaf and a bell out from their middles, so that
//!   from the front their rims are the 2D outlines themselves; leaflets,
//!   petals and the sepals and bud of a closed flower are thin closed
//!   sheets from their 2D lenses; the sheets are cupped across their
//!   midribs. Needles and a crozier's runs are tubes of the 2D stroke, the
//!   crozier's tight coil a ball at its tip; flowers are petals round a
//!   domed centre and a rose a ball of petals; berries are balls on
//!   stalks, a drop or a bean a soft solid from its outline; thorns are
//!   cones.
//! - **Coat.** Each coat site's elements as the layout lists them, on the
//!   rim of the body: thorns and spines as cones, bracts as thin sheets,
//!   fuzz as short thin tubes.
//!
//! Each piece lies in depth by its 2D draw order: what the 2D draws behind
//! the body (the stems, everything that grows from a free stem, the coat
//! and the back roots) lies wholly behind the plane [`GAP`] behind the
//! body's middle, so from the front the body hides it where the 2D's
//! does, and each organ lies on its stem; what the 2D draws as part of the
//! body (welded axes, curls, front roots) lies on the body's middle plane,
//! and flowers and fruit drawn over the body lie in front of the welded
//! axis that holds them. Whatever reaches below the floor is cut away
//! there.
//!
//! # Bones
//!
//! `root` lies on the floor under the axis, `body` at the same point,
//! `chest` and `head` above it on the axis, as Wild++'s. Each stem, welded
//! axis and flower stalk has a chain of bones along it
//! (`stem.<shoot>.<axis>.<k>`); a curl is rigid to `body`. Each leaf has a
//! bone at its base (`leaf.<i>`) and a second 45% along a leaf that can
//! serve as a hand. A simple blade's midrib is cut into two to four spans,
//! each with a pair of fold bones at its start, one per half
//! (`leaf.<i>.fold.<span>.L`, `.R`), so the blade bends and folds as the
//! 2D draws it by mood. A compound leaf has one bone per leaflet and per
//! needle, a pinnate leaf a chain of three along its rachis
//! (`leaf.<i>.rachis.<k>`), and a crozier a chain of four. Each petal has a
//! hinge bone at its base (`petal.<i>.<k>`), turning about the petal's own
//! tangent. Each fruit cluster and tendril has a bone at its base, and
//! each coat site one bone carrying all its elements. Roots are skinned
//! between `root`, which carries the whole support span, and `body`. A
//! creature that would need more than [`MAX_BONES`] bones is reduced as
//! [`Reduction`] lists, until it fits.
//!
//! # Version 4
//!
//! A grown Sprout is built as above, except that:
//!
//! - its body is built even and then bent as the 2D bends its drawing, and
//!   the knobs of a tuber and the lobes of a rosette move as the 2D moves
//!   each of them. Everything that grows on the body is built where the
//!   layout has it after the bend, because the 2D grows it there, each part
//!   in a shape of its own;
//! - a berry's drupelets are solid round knobs that carry on from the
//!   outline round its sides and its back; the front, where the drawing
//!   paints them, stays smooth, and the back wears no marks;
//! - a tube reaches into the inside corner of a sharp bend, as the drawn
//!   limb does; balls, tubes and knobs have as many sides as their size
//!   needs to look round; a thorn is a cone on its drawn triangle;
//! - a flower has a bone where it sits (`flower.<i>`), and its stalk
//!   stretches from the stem to there; a simple blade has three or four
//!   spans.
//!
//! # Textures
//!
//! A Sprout lists, in the order [`crate::inflated::bind`] gives: for each
//! mood its face pair (as drawn, then blinking) on the face canvas
//! ([`face_canvas`]); then, when the body has marks, each mood's front
//! surface ([`crate::model::TextureContent::Surface`]: the skin's marks
//! faded round the face as the 2D draws them, then the front-only marks,
//! the cheeks at that mood's opacity and a rosette's crease) on the whole
//! canvas, facing front; then the skin's marks without the fade on the
//! whole canvas, facing back. Only the body's face talks.
//!
//! # Anchors and hands
//!
//! The anchors are `ground`, `headTop`, `face` and `hand.L` and `hand.R`
//! ([`crate::inflated::anchors`]); the hands follow [`HANDS`].
//!
//! # Motion
//!
//! Each mood carries the 2D's posture for it: the body's move on `body`,
//! `root` and the support spans staying on the floor, and the plant as the
//! mood grows it, through the bones above (`sprouts/moods.rs`). The
//! reactions and status loops are those every gesturing type shares, made
//! with the hands above, over breathing, glances, a breeze through the
//! stems and leaves, blinks, talking and the planted floor rule
//! (`sprouts/motion.rs`).
#![deny(missing_docs)]

mod berry;
mod body;
mod coat;
mod depth;
mod grown;
mod hands;
mod materials;
mod moods;
mod motion;
mod organs;
mod plan;
mod rig;
mod round;
mod shoots;
mod solids;
mod textures;
mod union;

pub use depth::{Depth, FIRST_BYTE as FIRST_DEPTH_BYTE, LAST_BYTE as LAST_DEPTH_BYTE};
pub use hands::{HandKind, HANDS, STEM_HAND_SHARE, WELDED_HAND_SHARE};
pub use materials::{finish, Look};
pub use rig::{Reduction, MAX_BONES, PLANT_FLOOR, TRIANGLE_CAP};
pub use textures::{face_canvas, TALK_STEP};

use std::fmt;

use avatar_sprouts::layout::{Layout, OrganKind, Side, Version};
use avatar_sprouts::GENOME_LEN;
use avatar_svg::Mood;

use crate::mesh::MeshError;
use crate::model::{check_texture_px, BuildOptions, Model, Picture, PictureSource};

/// Model units per canvas unit, as for Wild++
/// ([`crate::wild_plus::SCALE`]): the 2D Sprouts and Wild++ creatures are
/// fitted to the same 240-unit canvas.
pub const SCALE: f64 = crate::wild_plus::SCALE;

/// How far the 2D's one outline round a mass (the body, its welded masses,
/// the stems and the roots) reaches past the mass's own path, in canvas
/// units: half the outline stroke the 2D draws twice its weight wide.
pub const INK: f64 = 1.7;

/// How far behind the body's middle plane, in canvas units, what the 2D
/// draws behind the body lies at the least.
pub const GAP: f64 = 0.5;

/// Moves a canvas point (x, y), at depth `z` in canvas units toward the
/// viewer, to model space for a creature mirrored about canvas x `axis`
/// standing on canvas y `ground`.
pub fn to_model([x, y]: [f64; 2], z: f64, axis: f64, ground: f64) -> [f64; 3] {
    [SCALE * (x - axis), SCALE * (ground - y), SCALE * z].map(|v| v + 0.0)
}

/// Why a genome builds no Sprout model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SproutsError {
    /// The mesh module refused the body.
    Mesh(MeshError),
}

impl fmt::Display for SproutsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mesh(e) => write!(f, "the body could not be built: {e}"),
        }
    }
}

impl std::error::Error for SproutsError {}

impl From<MeshError> for SproutsError {
    fn from(e: MeshError) -> Self {
        Self::Mesh(e)
    }
}

/// What a model part was built from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Source {
    /// The body, its weld discs and its rosette lobes.
    Body,
    /// The layout's body curl of this index.
    Curl(usize),
    /// Axis `axis` of shoot `shoot` ([`Layout::shoots`] at rest).
    Axis {
        /// The shoot's index.
        shoot: usize,
        /// The axis's index in the shoot.
        axis: usize,
    },
    /// Organ `organ` of shoot `shoot`.
    Organ {
        /// The shoot's index.
        shoot: usize,
        /// The organ's index in the shoot.
        organ: usize,
    },
    /// Root `root` ([`Layout::roots`] at rest): its leg, or its support
    /// span.
    Root {
        /// The root's index.
        root: usize,
        /// Whether the part is the root's support span.
        support: bool,
    },
    /// Coat site `site` ([`Layout::coat`] at rest).
    Coat {
        /// The site's index.
        site: usize,
    },
}

/// One axis of a shoot as the 3D creature has it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct SproutAxis {
    /// Whether it is welded to the body: a shoot's own axis on a welded
    /// site.
    pub welded: bool,
    /// Its bones from the root.
    pub bones: Vec<usize>,
    /// The model part built from it.
    pub part: Option<usize>,
}

/// One organ as the 3D creature has it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct SproutOrgan {
    /// What the 2D calls it.
    pub kind: OrganKind,
    /// The axis of its shoot it grows on; `None` at the shoot's foot.
    pub axis: Option<usize>,
    /// The side of the mirror axis its base lies on.
    pub side: Side,
    /// The model parts built from it.
    pub parts: Vec<usize>,
    /// The bones that carry it, its base bone first; empty for an organ
    /// that follows its host.
    pub bones: Vec<usize>,
    /// The model part it grows from: its axis's part, or the body.
    pub host: usize,
}

/// One shoot as the 3D creature has it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct SproutShoot {
    /// Where it grows, as the layout names it.
    pub place: &'static str,
    /// The side it grows on.
    pub side: Side,
    /// Whether its site is welded to the body.
    pub welded: bool,
    /// Its axes, in layout order.
    pub axes: Vec<SproutAxis>,
    /// Its organs, in layout order.
    pub organs: Vec<SproutOrgan>,
}

/// One root as the 3D creature has it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct SproutRoot {
    /// The side it stands on.
    pub side: Side,
    /// Whether the 2D draws it behind everything.
    pub back: bool,
    /// The model part of its leg.
    pub leg: Option<usize>,
    /// The model parts of its support span, which `root` carries whole.
    pub support: Vec<usize>,
}

/// One coat site as the 3D creature has it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct SproutCoatSite {
    /// The bone that carries its elements; `None` where the site was made
    /// rigid to the body ([`Reduction::RigidCoat`]).
    pub bone: Option<usize>,
    /// The model parts of its elements, in layout order.
    pub parts: Vec<usize>,
    /// Each element's tip at rest, in model space, in layout order.
    pub tips: Vec<[f64; 3]>,
}

/// The hand a side's gestures use.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct SproutHand {
    /// What serves as the hand.
    pub kind: HandKind,
    /// The shoot it belongs to.
    pub shoot: usize,
    /// The organ that serves as the hand or that the hand holds, if any.
    pub organ: Option<usize>,
    /// The bone its anchor follows.
    pub bone: usize,
    /// Its anchor at rest, in model space.
    pub at: [f64; 3],
}

/// What only a Sprout has beside its [`Model`].
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct SproutsExtension {
    /// The version the creature is drawn at.
    pub version: Version,
    /// Whether it is drawn in the curated-palette (TOG) colours
    /// ([`avatar_svg::wild::Scheme::Tog`]: version 2 or 3 with bit 0 of
    /// byte 16,002 set).
    pub tog: bool,
    /// Its body kind, one of [`avatar_sprouts::BODY_KINDS`].
    pub kind: &'static str,
    /// Whether it has a face.
    pub face: bool,
    /// Whether its mouth opens for talking.
    pub talks: bool,
    /// The decoded depth traits.
    pub depth: Depth,
    /// The canvas y of the floor, which lies at model y = 0.
    pub ground: f64,
    /// The canvas x of the mirror axis, which lies at model x = 0.
    pub axis: f64,
    /// For each model part, what it was built from.
    pub sources: Vec<Source>,
    /// The model part of each body curl, in layout order.
    pub curls: Vec<Option<usize>>,
    /// Each shoot, in layout order.
    pub shoots: Vec<SproutShoot>,
    /// Each root, in layout order.
    pub roots: Vec<SproutRoot>,
    /// Each coat site, in layout order.
    pub coat: Vec<SproutCoatSite>,
    /// The hand on the viewer's left, then the right; `None` where the
    /// creature makes the gesture with its body alone.
    pub hands: [Option<SproutHand>; 2],
    /// Whether the body's weld discs and rosette lobes joined its outline
    /// into one; `false` when the body was built from its outline alone.
    pub joined: bool,
    /// How coarsely the shoots, curls, roots and coat were meshed to keep
    /// within [`TRIANGLE_CAP`]: 0 is the finest.
    pub density: u8,
    /// Welded arms that could not serve as a hand, by shoot: their tube
    /// lies along the body's outline, so turning them would tear the weld.
    pub frozen: Vec<usize>,
    /// The bones the creature would have with no reduction.
    pub bones_wanted: usize,
    /// The reductions made to bring it within [`MAX_BONES`], in order.
    pub reductions: Vec<Reduction>,
}

/// The Sprouts extension of a model the Sprouts builder made.
///
/// # Panics
///
/// Panics when the model is not a Sprout.
pub fn extension(model: &Model) -> &SproutsExtension {
    model
        .sprouts
        .as_ref()
        .expect("a model the Sprouts builder made carries the Sprouts extension")
}

/// Builds the Sprout a stored genome describes at `version`, with every
/// texture drawn.
pub fn build(genome: &[u8; GENOME_LEN], version: Version) -> Result<Model, SproutsError> {
    build_with(genome, version, BuildOptions::default())
}

/// Builds the Sprout a stored genome describes at `version` with the given
/// options.
///
/// # Panics
///
/// Panics unless [`BuildOptions::texture_px`] is a power of two from
/// [`crate::model::TEXTURE_PX_MIN`] to [`crate::model::TEXTURE_PX_MAX`].
pub fn build_with(
    genome: &[u8; GENOME_LEN],
    version: Version,
    options: BuildOptions,
) -> Result<Model, SproutsError> {
    let layout = Layout::from_genome(genome, version);
    let model = build_layout(&layout, genome, options)?;
    let (axis, ground) = model
        .sprouts
        .as_ref()
        .map_or((0.0, 0.0), |s| (s.axis, s.ground));
    let genome = Box::new(*genome);
    Ok(model.with_picture_source(PictureSource::new(move || {
        let tree = match version {
            Version::V1 => avatar_sprouts::render_tree(&genome, Mood::Neutral),
            Version::V2 => avatar_sprouts::render_tree_v2(&genome, Mood::Neutral),
            Version::V3 => avatar_sprouts::render_tree_v3(&genome, Mood::Neutral),
            Version::V4 => avatar_sprouts::render_tree_v4(&genome, Mood::Neutral),
        };
        Picture::from_tree(&tree, SCALE, [axis, ground])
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
) -> Result<Model, SproutsError> {
    check_texture_px(options.texture_px);
    rig::build(layout, genome, options, MAX_BONES)
}

/// As [`build_with`], but within `bones` bones (at least the trunk's four)
/// rather than [`MAX_BONES`]: the reductions [`Reduction`] lists are made
/// as for a creature over the cap. It lets the reductions be checked on
/// creatures that need none.
#[doc(hidden)]
pub fn build_within(
    genome: &[u8; GENOME_LEN],
    version: Version,
    options: BuildOptions,
    bones: usize,
) -> Result<Model, SproutsError> {
    check_texture_px(options.texture_px);
    let layout = Layout::from_genome(genome, version);
    rig::build(&layout, genome, options, bones)
}

/// The body as inflated, in canvas units (x across, y down, z toward the
/// viewer) before it is moved to model space: the solid the model's `body`
/// part is made from, mirror-symmetric about the layout's axis. A lopsided
/// creature's is not yet bent, and one whose plant takes most of the
/// triangles has a body on larger cells in its model.
pub fn body_solid(layout: &Layout, depth: &Depth) -> Result<crate::mesh::Solid, SproutsError> {
    let canvas = face_canvas(layout);
    let bounds = canvas.map(|c| c.bounds());
    Ok(body::body(layout, depth, layout.ground_y(), bounds, TRIANGLE_CAP)?.solid)
}

/// Rasterizes one mood's face set at `px` pixels a side from the genome
/// alone, without building the creature: its face pair (as drawn, then
/// blinking) and its front surface. Each texture comes with the index of
/// its binding in [`Model::textures`] of the creature the genome builds; a
/// renderer shows them together.
///
/// # Panics
///
/// As [`build_with`].
pub fn face_set(
    genome: &[u8; GENOME_LEN],
    version: Version,
    mood: Mood,
    px: u32,
) -> Vec<(usize, Vec<u8>)> {
    check_texture_px(px);
    let layout = Layout::from_genome(genome, version);
    textures::face_set(&layout, mood, px)
}

/// Rasterizes one mood's talking faces at `px` pixels a side from the
/// genome alone, each with its [`crate::model::talk_index`]: the half and
/// full openings ([`crate::model::TALK_OPENINGS`]), each as drawn and
/// blinking ([`TALK_STEP`] gives the 2D talking step each opening shows).
/// Empty for a creature whose mouth cannot open.
///
/// # Panics
///
/// As [`build_with`].
pub fn talking_faces(
    genome: &[u8; GENOME_LEN],
    version: Version,
    mood: Mood,
    px: u32,
) -> Vec<(usize, Vec<u8>)> {
    check_texture_px(px);
    let layout = Layout::from_genome(genome, version);
    textures::talking_faces(&layout, mood, px)
}
