//! Pixel critters in 3D: the shipped 2D type `creature.pixel-critters`
//! built as a crisp voxel toy whose front view is its sprite, from the grid
//! view of the row's own version and colour scheme
//! ([`avatar_pixel_critters::Creature::grid`]), at versions 1 to 4.
//!
//! A 3D Pixel critter is the same individual as its 2D sprite: its cells,
//! parts, colours and faces all come from the grid, and the 3D adds only
//! depth, read from the genome's depth bytes 12288 to 12479 ([`Depth`]),
//! which the 2D type never reads. Version 2 with bit 0 of byte 16,002 clear
//! draws what version 1 draws, so it builds the same model; with the bit
//! set the grid is the TOG scheme's, whose palette may also change which
//! cells are filled, the eye mounts and the face footprint. Version 3 is
//! version 2's critter with its Blocked face and pose as worried waiting.
//! The face footprint covers every mood's face, so the new Blocked face can
//! change it, and with it the depth of the face host's front columns and
//! the joint caps next to them.
//! Version 4 is version 3's critter grown: its outline and its parts are
//! drawn cell by cell from the genome, and it may lean or swell to one side.
//! Its grid holds all of that, so the 3D needs no bend of its own; what
//! grown parts ask of the depth rules is stated in
//! `pixel_critters/place.rs`.
//!
//! # Space and units
//!
//! Each cell of the neutral fitted frame becomes a column of voxels, one
//! voxel a cube [`VOXEL`] model units on a side: the column's x and y are
//! the cell's, and its voxels run in z toward the viewer ([`Shape`]).
//! Model x = 0 lies at the middle of the lobe the critter stands on, and
//! model y = 0 under its lowest voxel, so it stands on the floor. Every
//! part's projection coordinates are grid units, y down, so the face
//! texture lies on the critter exactly where the sprite draws it.
//!
//! # Voxels
//!
//! Masses are row-by-row rounded solids and appendages grow from their
//! hosts with a root depth, a sweep and a thickness, as
//! `pixel_critters/place.rs` describes. In every column the part the
//! sprite draws there is the frontmost, and each face host's footprint
//! columns end at one front plane. Pieces that touch the rest only by an
//! edge or a corner, or not at all, are joined by bridges hidden behind
//! covered columns or bringing forward a column their own part shows; a
//! part no bridge can join is sprite-detached: it stays apart, gets no
//! joint cap and is reported ([`PixelCrittersExtension::detached`]).
//!
//! # Parts and colours
//!
//! Every anatomical part is a closed solid of its own, built as one
//! [`crate::model::Part`] for each pair of front slot and surface slot its
//! faces take, named `<part>#<k>` after the grid part, all on the
//! anatomical part's bone. Only the frontmost front face of a column that
//! the cell's owner shows takes the cell's front slot; every other face
//! takes the base level of its own surface slot. A patch the sprite paints
//! on a part's front (a belly, a chest or face patch, the inside of an
//! ear) is the surface slot only of the part's faces turned to the front;
//! faces turned any other way take the part's own ramp, so a front patch
//! never shows through on the back or sides. A coat marking (a spot or a
//! patch of the coat) wraps round: every face of its cell takes the
//! marking's ramp, the back and sides included. Each part's material has
//! the pixel finish's colours ([`crate::model::DirectionColours`]): the
//! front slot's colour in front and the other five directions stepped from
//! the surface slot's colour, with the critter's dark outline colour for
//! the step lines. Greedy meshing merges unit faces only within one part,
//! one pair of slots and one rest direction, and every part is drawn with
//! the pixel finish.
//!
//! # Face
//!
//! The frontmost front faces of the face footprint form one part, `face`,
//! in face slot [`crate::model::FACE`], on bone `head` (on a critter of one
//! lobe, `body`). Its textures are each mood's face layer over the
//! face-free colours ([`CANVAS_CELLS`]); a model lists, for each mood, its
//! face as drawn, then blinking. There is no voxel face relief.
//!
//! # Bones and anchors
//!
//! `root` and `body` lie on the floor under the axis, and `head` one voxel
//! above the head's lowest row at its middle depth, over the axis or at
//! version 4, whose head may sit to one side, over the middle of that row;
//! on a critter of one lobe `head` lies at `body`'s joint and binds nothing, the mass, its face
//! and its eye mounts riding `body`. Each moving part (ears, horns,
//! antlers, antennae, arms, wings, feet, legs, tentacles and the tail) has
//! a bone of its own at its hinge, `<kind>.<n>.<L|R>`, or `<kind>.<n>` for
//! one with no mirror partner, `<kind>` the grid's name for the part
//! without its side and `n` numbering that kind's parts on that side in
//! grid order; it carries a joint cap. Eye mounts follow `head`; every
//! other part follows the part it grows from. The anchors are `ground`,
//! `headTop`, `face` and `hand.L` and `hand.R`, a hand being an arm on
//! that side, else a wing, else an ear, horn, antler or antenna, else the
//! body alone ([`HANDS`]).
//!
//! # Motion
//!
//! Each mood takes the sprite's effective pose: arm, wing, tail and ear
//! carriages turn those parts' bones, stretch and widen scale the trunk
//! about the ground point, tilt and look turn the head (on one lobe the
//! body), and a pose that hops plays a hop on entering the mood. The
//! reactions and status loops are those every gesturing type shares, made
//! with the hands above. Every moving part keeps contact with its host,
//! and the critter stays on the floor (`pixel_critters/motion.rs`).
#![deny(missing_docs)]

mod bridge;
mod caps;
mod depth;
mod faces;
mod grown;
mod math;
mod motion;
mod place;
mod rig;
mod textures;
mod voxels;

pub use caps::HINGE_TURN;
pub use depth::{Depth, Has, FIRST_BYTE, LAST_BYTE, RESERVED, TRAITS};
pub use faces::{base, outward, UnitFace};
pub use place::MASS_CAP;
pub use rig::{HandKind, HANDS};
pub use textures::{CANVAS_CELLS, TALK_STEP};

use avatar_pixel_critters::{
    decode, decode_v2, decode_v3, decode_v4, Creature, Grid, PartKind, Side, GENOME_LEN,
};
use avatar_svg::wild::Scheme;
use avatar_svg::Mood;

use crate::model::{check_texture_px, BuildOptions, Model, Picture, PictureSource};

/// Model units per voxel, and so per cell of the sprite.
pub const VOXEL: f64 = 3.0 / 32.0;

/// A version of the Pixel critters type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Version {
    /// Version 1: today's colours.
    V1,
    /// Version 2: the colours bit 0 of byte 16,002 picks.
    V2,
    /// Version 3: version 2's critter, with Blocked drawn as worried
    /// waiting rather than anger: its face and its pose.
    V3,
    /// Version 4: version 3's critter with its outline and every part grown
    /// from the genome, and with one side of its body unlike the other where
    /// the genome says so.
    V4,
}

impl Version {
    /// Whether Blocked is worried waiting rather than anger.
    pub fn blocked_waits(self) -> bool {
        matches!(self, Version::V3 | Version::V4)
    }

    /// Whether the critter's parts are grown cell by cell from the genome
    /// rather than drawn from their kind and a few numbers.
    pub fn grown(self) -> bool {
        self == Version::V4
    }
}

/// The creature `genome` describes at `version`.
pub fn creature(genome: &[u8; GENOME_LEN], version: Version) -> Creature {
    match version {
        Version::V1 => decode(genome),
        Version::V2 => decode_v2(genome),
        Version::V3 => decode_v3(genome),
        Version::V4 => decode_v4(genome),
    }
}

/// What only a Pixel critter has beside its [`Model`].
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct PixelCrittersExtension {
    /// The version the critter is drawn at.
    pub version: Version,
    /// Whether it is drawn in the TOG colours (any version but 1 with bit 0
    /// of byte 16,002 set).
    pub tog: bool,
    /// Whether its body is one lobe, which carries the face.
    pub one_lobe: bool,
    /// The decoded depth traits.
    pub depth: Depth,
    /// The grid column line, in cells, at model x = 0.
    pub axis: f64,
    /// The grid row line at model y = 0.
    pub bottom: i32,
    /// Each grid part as the 3D critter has it, in grid order.
    pub anatomy: Vec<PixelPart>,
    /// For each model part, the grid part it was built from; `None` for
    /// the face.
    pub part_of: Vec<Option<usize>>,
    /// The face part's index in [`Model::parts`], if the critter has a face.
    pub face: Option<usize>,
    /// The sprite-detached parts, as grid part indices.
    pub detached: Vec<usize>,
    /// The moving parts left without a joint cap, as grid part indices.
    pub caps_omitted: Vec<usize>,
    /// Bridge voxels added behind covered columns and in front of a
    /// column's own part.
    pub bridges: [usize; 2],
}

/// One grid part as the 3D critter has it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PixelPart {
    /// Its name in the grid.
    pub name: String,
    /// What it is.
    pub kind: PartKind,
    /// Which of a mirrored pair it is.
    pub side: Side,
    /// The bone its voxels ride.
    pub bone: usize,
    /// Whether it has a bone of its own.
    pub moving: bool,
    /// Whether it is sprite-detached.
    pub detached: bool,
    /// The voxels of its joint cap.
    pub cap: usize,
    /// What it may serve as when the critter gestures with a hand.
    pub hand: Option<HandKind>,
    /// The model parts built from it.
    pub parts: Vec<usize>,
    /// Its tip at rest in model space: its voxel centre farthest from its
    /// hinge, or its first voxel's centre without a bone of its own.
    pub tip: [f64; 3],
}

/// The Pixel critters extension of a model the Pixel critters builder
/// made.
///
/// # Panics
///
/// Panics when the model is not a Pixel critter.
pub fn extension(model: &Model) -> &PixelCrittersExtension {
    model
        .pixel_critters
        .as_ref()
        .expect("a model the Pixel critters builder made carries its extension")
}

/// Whether a part of `kind` has a bone of its own.
pub fn moves(kind: PartKind) -> bool {
    matches!(
        kind,
        PartKind::Ear
            | PartKind::Horn
            | PartKind::Antler
            | PartKind::Antenna
            | PartKind::Arm
            | PartKind::Wing
            | PartKind::Foot
            | PartKind::Leg
            | PartKind::ForeLeg
            | PartKind::HindLeg
            | PartKind::Tentacle
            | PartKind::Tail
    )
}

/// A Pixel critter's voxels and unmerged surface, before it becomes a
/// [`Model`]. Voxel `[x, y, z]` fills the unit cube from (x, y, z): x and y
/// the cell's column and row in the neutral fitted frame (y down), z
/// toward the viewer.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Shape {
    /// The grid it was built from.
    pub grid: Grid,
    /// The decoded depth traits.
    pub depth: Depth,
    /// Every voxel, in the order of the space, with its grid part.
    pub voxels: Vec<([i32; 3], usize)>,
    /// Every joint cap voxel, with the moving part that carries it; each
    /// lies inside its host.
    pub caps: Vec<([i32; 3], usize)>,
    /// Every unit face of every part, before merging.
    pub faces: Vec<UnitFace>,
    /// For each cell of the face footprint, the face host it belongs to.
    pub face_of: Vec<Option<usize>>,
    /// For each grid part, the part it grows from in 3D.
    pub hosts: Vec<Option<usize>>,
    /// For each grid part, whether it has a bone of its own.
    pub moving: Vec<bool>,
    /// For each grid part, whether it is sprite-detached.
    pub detached: Vec<bool>,
    /// The moving parts left without a joint cap.
    pub caps_omitted: Vec<usize>,
    /// For each moving part, its hinge and its tip in voxel units.
    pub hinges: Vec<Option<([f64; 3], [f64; 3])>>,
    /// The head's mid-plane z (0 on one lobe).
    pub head_z: f64,
    /// The grid column line at model x = 0.
    pub axis: f64,
    /// The grid row line at model y = 0: one below the lowest voxel.
    pub bottom: i32,
    /// Bridge voxels added hidden and brought forward.
    pub bridges: [usize; 2],
    occ: voxels::Occupancy,
    cap_occ: voxels::Occupancy,
}

impl Shape {
    /// The shape of `creature`, read at `version` from the stored genome
    /// `genome`, which also gives the depth bytes.
    pub fn new(creature: &Creature, genome: &[u8; GENOME_LEN], version: Version) -> Self {
        let grid = creature.grid();
        let plan = place::Plan::new(creature, &grid, version.grown());
        let depth = Depth::new(genome, plan.has);
        let placed = place::place(&plan, &depth);
        let mut occ = place::rasterize(&plan, &placed.spans);
        let bridged = bridge::bridge(&plan, &mut occ, &placed.face_of);
        let parts = grid.parts();
        let moving: Vec<bool> = parts.iter().map(|p| moves(p.kind)).collect();
        let mut cap_occ = voxels::Occupancy::new();
        let mut capped: Vec<[i32; 3]> = Vec::new();
        let mut caps_omitted = Vec::new();
        let mut hinges = vec![None; parts.len()];
        for i in 0..parts.len() {
            if !moving[i] {
                continue;
            }
            let host = plan.host[i].unwrap_or(plan.stand);
            // A part turns with whatever hangs on it, such as an antenna's
            // knob or the tuft at a tail's end.
            let follows = |p: usize| p == i || (!moving[p] && plan.host[p] == Some(i));
            hinges[i] = Some(caps::hinge(&occ, i, host, &follows, plan.grown));
            if bridged.detached[i] {
                continue;
            }
            let cap = caps::cap(&occ, i, host, &capped);
            if cap.is_empty() {
                caps_omitted.push(i);
            }
            for v in cap {
                cap_occ.set(v, Some(i));
                capped.push(v);
            }
        }
        let bottom = occ.filled().map(|(v, _)| v[1]).max().unwrap_or(0) + 1;
        let fronts = faces::fronts(&occ);
        let faces = faces::Surface {
            grid: &grid,
            occ: &occ,
            caps: &cap_occ,
            face_of: &placed.face_of,
            fronts,
        }
        .faces();
        Self {
            depth,
            voxels: occ.filled().collect(),
            caps: cap_occ.filled().collect(),
            faces,
            face_of: placed.face_of,
            hosts: plan.host.clone(),
            moving,
            detached: bridged.detached,
            caps_omitted,
            hinges,
            head_z: placed.head_z,
            axis: plan.axis,
            bottom,
            bridges: [bridged.hidden, bridged.forward],
            occ,
            cap_occ,
            grid: grid.clone(),
        }
    }

    /// The part each voxel of the space belongs to, if any; caps aside.
    pub fn at(&self, v: [i32; 3]) -> Option<usize> {
        self.occ.get(v)
    }

    /// The moving part whose joint cap holds voxel `v`, if any.
    pub fn cap_at(&self, v: [i32; 3]) -> Option<usize> {
        self.cap_occ.get(v)
    }

    /// The z of the frontmost voxel of column (x, y), caps aside, if any.
    pub fn front(&self, x: i32, y: i32) -> Option<i32> {
        self.occ.front(x, y)
    }
}

/// The voxels and unmerged surface of the critter a stored genome describes
/// at `version`.
pub fn shape(genome: &[u8; GENOME_LEN], version: Version) -> Shape {
    Shape::new(&creature(genome, version), genome, version)
}

/// Builds the Pixel critter a stored genome describes at `version`, with
/// every texture drawn.
pub fn build(genome: &[u8; GENOME_LEN], version: Version) -> Model {
    build_with(genome, version, BuildOptions::default())
}

/// Builds the Pixel critter a stored genome describes at `version` with the
/// given options.
///
/// # Panics
///
/// Panics unless [`BuildOptions::texture_px`] is a power of two from
/// [`crate::model::TEXTURE_PX_MIN`] to [`crate::model::TEXTURE_PX_MAX`].
pub fn build_with(genome: &[u8; GENOME_LEN], version: Version, options: BuildOptions) -> Model {
    check_texture_px(options.texture_px);
    let creature = creature(genome, version);
    let shape = Shape::new(&creature, genome, version);
    let tog = version != Version::V1 && Scheme::of_genome(genome) == Scheme::Tog;
    let model = rig::build(
        &shape,
        &creature.genes.temper,
        genome,
        version,
        tog,
        options,
    );
    // One drawing unit is one cell of the grid the voxels stand on.
    let (axis, bottom) = (shape.axis, f64::from(shape.bottom));
    let genome = Box::new(*genome);
    model.with_picture_source(PictureSource::new(move || {
        let tree = self::creature(&genome, version).render_tree(Mood::Neutral);
        Picture::from_tree(&tree, VOXEL, [axis, bottom])
    }))
}

/// Rasterizes one mood's face set at `px` pixels a side from the genome
/// alone: its face as drawn, then blinking, each with the index of its
/// binding in [`Model::textures`] of the critter the genome builds. Empty
/// for a critter with no face.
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
    let grid = creature(genome, version).grid();
    let face = grid.footprint().contains(&true);
    textures::face_set(&grid, face, mood, px)
}

/// Rasterizes one mood's talking faces at `px` pixels a side from the
/// genome alone, each with its [`crate::model::talk_index`]: the half and
/// full openings ([`crate::model::TALK_OPENINGS`]), as drawn and blinking
/// ([`TALK_STEP`] gives the grid's talking step each shows). Empty for a
/// critter with no face.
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
    let grid = creature(genome, version).grid();
    let face = grid.footprint().contains(&true);
    textures::talking_faces(&grid, face, mood, px)
}
