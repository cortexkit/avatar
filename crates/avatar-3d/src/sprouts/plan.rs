//! What the builder makes before any bone exists: the pieces in canvas
//! units, each with how its skin will follow the skeleton, and the bones
//! the creature asks for, which the rig reduces to fit [`super::MAX_BONES`]
//! before it makes them.

use avatar_svg::Rgb;

use super::materials::Look;
use super::Source;
use crate::mesh::Solid;

/// Where a requested bone hangs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Parent {
    /// The trunk bone whose share is largest at this canvas y.
    Trunk(f64),
    /// `chest`.
    Chest,
    /// Another requested bone.
    Req(usize),
}

/// What a requested bone is, for the reductions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    /// A bone of a stem's, welded axis's or flower stalk's chain.
    Stem,
    /// A leaf's base bone.
    Leaf,
    /// The bone 45% along a leaf that serves as a hand.
    LeafHand,
    /// A simple blade's fold bone, one of the pair carrying span `segment`
    /// of its midrib.
    Fold {
        /// The span's place along the midrib, from the base.
        segment: usize,
    },
    /// A leaflet's or a needle's bone, which a reduction merges into its
    /// leaf's base bone.
    Leaflet {
        /// The leaf's base bone.
        leaf: usize,
    },
    /// Bone `k` along a pinnate leaf's rachis, which a reduction merges
    /// into the leaf's base bone with its leaflets'.
    Rachis {
        /// The leaf's base bone.
        leaf: usize,
        /// Its place along the rachis, from the leaf's base.
        k: usize,
    },
    /// Bone `k` of a crozier's chain of four.
    Crozier {
        /// The crozier's first bone.
        first: usize,
        /// Its place in the chain.
        k: usize,
    },
    /// Petal `k` of a flower head's hinges.
    Petal {
        /// The head, numbered across the creature.
        head: usize,
        /// The petal's place in the head.
        k: usize,
    },
    /// A fruit cluster's or a tendril's bone.
    Base,
    /// A coat site's bone.
    Coat {
        /// The site's index.
        site: usize,
    },
}

/// A bone the creature asks for, its joint in canvas units.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BoneReq {
    pub name: String,
    pub parent: Parent,
    pub joint: [f64; 3],
    pub class: Class,
}

/// How a piece's skin follows the skeleton, by requested bones.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Weights {
    /// The trunk's skin by height, as the body's.
    Trunk,
    /// Wholly `body`.
    Body,
    /// Wholly `root`.
    Root,
    /// Wholly one requested bone.
    Rigid(usize),
    /// A chain along a spine: each vertex shared by the bones either side
    /// of its place along the spine, the bones lying at `at` (fractions of
    /// the spine's length), and over the first `blend` canvas units of the
    /// spine handed over from `from`.
    Chain {
        bones: Vec<usize>,
        at: Vec<f64>,
        spine: Vec<[f64; 2]>,
        from: Parent,
        blend: f64,
    },
    /// A leg from its hip to its ankle: `body` at the hip handing over to
    /// `root` at the ankle.
    Leg { hip: [f64; 2], ankle: [f64; 2] },
    /// Wholly what `Parent` names: a requested bone, `chest`, or the
    /// trunk's skin at the height it gives.
    Follow(Parent),
    /// A simple blade on pairs of fold bones, one pair to each span of its
    /// midrib between `splits` (shares of its length): each vertex on the
    /// half of the midrib it lies on, the left bone of a pair (−x of the
    /// midrib's direction turned) or the right, and handed over from one
    /// span's pair to the next between the spans' middles.
    Fold {
        /// Each span's left and right bone.
        folds: Vec<[usize; 2]>,
        splits: Vec<f64>,
        midrib: Vec<[f64; 2]>,
        half_width: f64,
    },
}

/// One built piece in canvas units, placed in depth and cut at the floor.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub name: String,
    pub colour: Rgb,
    pub look: Look,
    pub solid: Solid,
    pub weights: Weights,
    pub source: Source,
}

/// The pieces and bone requests made so far.
#[derive(Clone, Debug, Default)]
pub(super) struct Plan {
    pub pieces: Vec<Piece>,
    pub reqs: Vec<BoneReq>,
}

impl Plan {
    /// Asks for a bone; returns its request's index.
    pub fn req(&mut self, name: String, parent: Parent, joint: [f64; 3], class: Class) -> usize {
        self.reqs.push(BoneReq {
            name,
            parent,
            joint,
            class,
        });
        self.reqs.len() - 1
    }
}
