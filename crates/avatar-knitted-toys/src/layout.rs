//! A read-only description of one decoded toy as a version draws it, for
//! building the same toy in 3D.
//!
//! [`Layout`] gives everything a 3D builder needs to know about the 2D
//! drawing without re-deriving any of it: the plan (one piece, or a head
//! stacked on a body), how the toy is fitted into its frame, each stuffed
//! piece's outline and shape, every sewn-on part with its spine, widths or
//! outline, its yarn row by row and the surface it is sewn to, the knit
//! gauge, the ground line and what each mood does to the posture. It also
//! draws, as render trees, the face a 3D toy wears as textures: in every
//! mood, blinking and talking, at the size the toy is shown at, whole and
//! split by the surface that carries each feature.
//!
//! Every value comes from the same built toy [`crate::render_tree`] and the
//! later versions' functions draw, so a layout always describes the drawn
//! toy, and building a layout changes no drawing.
//!
//! # Lopsided toys
//!
//! Version 4 makes some toys lopsided. It builds such a toy even, its own
//! mirror image, then bends it, and [`Layout::bend`] gives that bend. The
//! two kinds of thing a toy is made of take it differently, and the layout
//! gives each as the drawing makes it:
//!
//! - The stuffed pieces are worked in level rounds and slump afterwards, so
//!   a [`Piece`] is given even, with the rows of the even piece, and the
//!   bend takes each of its points to where it is drawn.
//! - A sewn-on part keeps its shape and moves as a whole to where the spot
//!   it is sewn to comes to lie. So every [`Part`] is given where it is
//!   drawn, and nothing more has to be done to it. The joints and the eyes
//!   are given where they are drawn as well, and the face layer is the drawn
//!   toy's.
//!
//! A toy without a bend is drawn as it is laid out, and so is every toy of
//! versions 1 to 3.
//!
//! # Canvas units
//!
//! The 2D drawing builds a toy in its own toy units and places it in the
//! 200-unit frame with one transform: the toy's scale, then its offset
//! ([`Fit`]). The tree writes every coordinate in hundredths, so a canvas
//! unit is 100 tree units. A layout gives every point, length and box in
//! canvas units, already placed: a point is written as the drawing writes
//! it, each toy coordinate to a tenth of a toy unit, then scaled by the
//! scale written to thousandths and moved by the offset written to tenths.
//! Lengths are scaled by the same written scale. y runs down.
//!
//! The fit is worked out once over the poses of all seven moods, so the toy
//! keeps its size from mood to mood; a layout states it once and applies it
//! to everything it gives.
//!
//! # Rest and moods
//!
//! Everything is given at rest, before a mood moves anything. A mood poses
//! the toy through its [`Joint`]s: what hangs on a joint is moved by that
//! joint's pose and then by its parent's, up to the root. A joint's pose in
//! a mood ([`JointPose`]) scales about the joint's pivot, then turns about
//! it, then shifts. [`Posture`] gives the same values by name.
//!
//! # The face
//!
//! The face layer holds the eyes and their lids, the brows, the nose, the
//! mouth, the cheeks and the tear a sad toy sheds under its eye: exactly
//! what the 2D drawing embroiders and sews on the face, with no knit under
//! it. The other mood marks, which the drawing puts beside the head, are in
//! no layer ([`MOOD_MARKS`]). Each feature belongs to one surface, its
//! [`FaceOwner`]: a mounted eye to its stalk or bump, the nose and mouth on
//! a muzzle and a pig snout's nostrils to the snout, and everything else to
//! the head.

use std::sync::Arc;

use avatar_svg::wild::Scheme;
use avatar_svg::{Mood, Primitive, RenderTree, Rgb};

pub use crate::ink::Bounds;
pub use avatar_svg::wild::layout::GroundShadow;

use crate::build::{build, build_grown, Toy};
use crate::decode::{decode_grown, decode_in};
use crate::draw::{draw_in, make_ctx, shadow_ellipse, toy_ops, BUTTON_IDS, GROUND_SHADOW, RIM};
use crate::emit::m;
use crate::face::{draw_eye, draw_features, draw_tear, Feature, TALK_STEPS};
use crate::geom::{crossings, js_round, Pt};
use crate::grow::lopsided::{Bend as ToyBend, On};
use crate::ink::ink_bounds;
use crate::knit::{even_rows, Row as KnitRow, RowAt};
use crate::palette::Yarn as ToyYarn;
use crate::{mood_index, CANVAS, DEFAULT_DETAIL_PX};

/// Tree coordinates per canvas unit.
const UNIT: f64 = 100.0;

/// The seven moods in the order the drawing keeps them.
const MOODS: [Mood; 7] = [
    Mood::Neutral,
    Mood::Working,
    Mood::Happy,
    Mood::Waiting,
    Mood::Blocked,
    Mood::Sad,
    Mood::Sleepy,
];

/// A version of the knitted toys type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Version {
    /// [`crate::render_tree`]: today's colours.
    V1,
    /// [`crate::render_tree_v2`]: the colours bit 0 of byte 16,002 picks.
    V2,
    /// [`crate::render_tree_v3`]: version 2's toy, drawing Blocked as
    /// worried waiting rather than anger.
    V3,
    /// [`crate::render_tree_v4`]: version 3's toy with every part grown from
    /// far more of the genome, some of them lopsided.
    V4,
}

/// Which side of the toy's axis something lies on, as the viewer sees it:
/// right is toward larger canvas x.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    /// On the axis.
    Centre,
    Right,
}

impl Side {
    fn of_sign(v: f64) -> Side {
        if v > 0.0 {
            Side::Right
        } else if v < 0.0 {
            Side::Left
        } else {
            Side::Centre
        }
    }
}

/// How the toy is made up of stuffed pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Plan {
    /// One piece that is head and body at once, carrying the face.
    OnePiece,
    /// A head stacked on a body, its lower edge sewn down over the body's
    /// top; the head carries the face.
    Stacked,
}

/// How the toy is placed in the 200-unit frame.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Fit {
    /// Canvas units per toy unit, as the drawing writes it: to thousandths.
    pub scale: f64,
    /// Where the toy's origin lands, as the drawing writes it: to tenths.
    pub offset: (f64, f64),
    /// The scale that would make the toy's box, round every mood's pose,
    /// fill the frame inside its margins.
    pub full_scale: f64,
    /// The share of [`Self::full_scale`] the toy is drawn at: the size gene
    /// (byte 1028) makes a toy up to a sixth smaller, less so when its box
    /// already leaves much of the frame empty.
    pub size_share: f64,
    /// The size gene itself, from 0.83 to 1; version 4 moves it by up to
    /// 0.012 either way.
    pub size_gene: f64,
    /// The box round the toy in every mood's pose, placed.
    pub pose_box: Bounds,
}

impl Fit {
    /// The toy's height in the frame: the height of [`Self::pose_box`], in
    /// canvas units.
    pub fn toy_height(&self) -> f64 {
        self.pose_box.bottom - self.pose_box.top
    }

    /// The knit detail size for a toy shown `toy_px` device pixels tall
    /// (the height of its pose box on screen): the size of the whole frame
    /// the 2D drawing would be shown at for the toy to look that large,
    /// which is the size every detail tier of the drawing is chosen by.
    pub fn detail_px(&self, toy_px: f64) -> f64 {
        toy_px * f64::from(CANVAS) / self.toy_height()
    }
}

/// The knit's scale, which every knitted part shares.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Gauge {
    /// The height of one row of stitches, in canvas units: 6.6 times the
    /// yarn weight, whatever the toy's scale.
    pub row_height: f64,
    /// The width of one stitch across, in canvas units: 1.15 rows.
    pub stitch_width: f64,
    /// The yarn weight gene (byte 1025), from 0.86 to 1.3.
    pub yarn_weight: f64,
    /// How far a piece's rows bow down at their middle, as a share of the
    /// row's half-width (byte 1026).
    pub row_curve: f64,
    /// How far a piece's columns turn each round, the spiral a crocheted
    /// piece shows, in columns (byte 1027).
    pub drift: f64,
}

/// The five tones a yarn is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Yarn {
    /// The yarn's own colour: what the smallest icons fill a part with.
    pub base: Rgb,
    /// The shaded leg of a stitch, and the fill under rows drawn as
    /// grooves.
    pub mid: Rgb,
    /// The lit leg of a stitch.
    pub lit: Rgb,
    /// The dark between stitches: the fill under drawn stitches, and the
    /// grooves between rows.
    pub gap: Rgb,
    /// The shadow at a part's rim, and its seams.
    pub deep: Rgb,
}

impl Yarn {
    fn of(y: &ToyYarn) -> Yarn {
        Yarn {
            base: y.hex,
            mid: y.mid,
            lit: y.lit,
            gap: y.gap,
            deep: y.deep,
        }
    }
}

/// How a knitted part's rows are worked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Construction {
    /// A stuffed piece, in rounds from the crown down; row 0 is the crown.
    FromCrown,
    /// A tube, in rounds from the tip back to where it is sewn on; row 0 is
    /// the tip.
    FromTip,
    /// A flat round, from the middle out, six more stitches each round;
    /// row 0 is the middle.
    FromMiddle,
}

/// Where one row of a knitted part lies, in canvas units. Each is a
/// function of the angle `phi` round the row, which runs over the front:
/// from -pi/2 at one side through 0 at the middle to pi/2 at the other
/// for a piece or a tube, and the whole turn for a flat round.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum RowPlace {
    /// One point: a tube's tip, a piece's crown, a flat round's middle.
    Point((f64, f64)),
    /// The front of a piece's round: `(axis_x + half_width sin phi, y +
    /// sag cos phi)`, an arc whose middle dips by `sag`. Of a lopsided toy
    /// this is the even piece's round.
    Round {
        axis_x: f64,
        y: f64,
        half_width: f64,
        sag: f64,
    },
    /// A tube's round across its spine at `centre`: `centre + normal
    /// half_width sin phi + tangent half_width bulge cos phi`, bulging
    /// toward the tip. `normal` and `tangent` are unit vectors.
    Across {
        centre: (f64, f64),
        normal: (f64, f64),
        tangent: (f64, f64),
        half_width: f64,
        bulge: f64,
    },
    /// A flat round at `share` of the way from the middle of the part's
    /// [`Form::Round`] to its [`Part::outline`]. For an ellipse, as every
    /// round of versions 1 to 3 is, that is `(centre_x + rx share cos phi,
    /// centre_y + ry share sin phi)`.
    Ring { share: f64 },
}

/// One row of a knitted part.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Row {
    pub place: RowPlace,
    /// How many stitches the drawing lays along the row's front (the
    /// whole round of a flat round). A piece or a tube keeps every column
    /// on its wide rounds, half of them where the round's radius is under
    /// half the widest round's, and a quarter under a quarter: those are
    /// its decreases.
    pub stitches: u32,
    /// The yarn the row is knitted in. Stripes and colour changes fall on
    /// whole rows.
    pub yarn: Yarn,
}

/// A run of rows knitted in a yarn other than the part's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Band {
    pub first_row: usize,
    pub last_row: usize,
    pub yarn: Yarn,
}

/// How a knitted part is knitted.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Knit {
    pub construction: Construction,
    /// The part's own yarn.
    pub yarn: Yarn,
    /// How many columns of stitches the part shows across its front where
    /// it is widest: the 2D's visible front-column count. `None` for a
    /// flat round, whose rounds grow by six stitches each instead.
    pub front_columns: Option<u32>,
    pub rows: Vec<Row>,
}

impl Knit {
    /// The stripes and colour changes: each run of neighbouring rows in one
    /// yarn other than the part's own, in row order.
    pub fn bands(&self) -> Vec<Band> {
        let mut out: Vec<Band> = Vec::new();
        for (r, row) in self.rows.iter().enumerate() {
            if row.yarn == self.yarn {
                continue;
            }
            match out.last_mut() {
                Some(last) if last.yarn == row.yarn && last.last_row + 1 == r => last.last_row = r,
                _ => out.push(Band {
                    first_row: r,
                    last_row: r,
                    yarn: row.yarn,
                }),
            }
        }
        out
    }
}

/// Which stuffed piece a [`Piece`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PieceRole {
    /// The body: a one-piece toy's only piece, or what a head is stacked
    /// on.
    Body,
    /// A stacked toy's head.
    Head,
}

/// The genes that shape a piece, which its outline already shows.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct PieceShape {
    /// Width over height.
    pub aspect: f64,
    /// How much wider the base is than the crown: positive widens the
    /// bottom, negative the top.
    pub taper: f64,
    /// How much fuller (positive) or more pointed (negative) the crown is
    /// than an ellipse, halfway between its axes.
    pub crown_fullness: f64,
    /// The same for the base.
    pub base_fullness: f64,
    /// How deeply a bean's middle is pinched in; 0 for no waist.
    pub waist: f64,
    /// The share of the piece's height above its widest line.
    pub crown_share: f64,
    /// How far the outline's small lumps stray from the smooth shape, as a
    /// share of its radius.
    pub lump: f64,
}

/// One stuffed piece, at rest and, for a lopsided toy, before it is bent
/// ([`Layout::bend`]).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Piece {
    pub role: PieceRole,
    /// The closed outline, from the crown round the right side to the base
    /// and back up the left, mirror-symmetric about [`Self::axis_x`].
    pub outline: Vec<(f64, f64)>,
    /// The vertical line the piece is built about.
    pub axis_x: f64,
    pub top: f64,
    pub bottom: f64,
    /// The widest the outline reaches from the axis.
    pub half_width: f64,
    /// The outline's right side from the crown to the base as `(y,
    /// half-width)` pairs: the piece's half-width at each height it was
    /// traced at.
    pub profile: Vec<(f64, f64)>,
    /// For a piece that sits on the table, the height below which its
    /// outline is pressed flat.
    pub flat_from: Option<f64>,
    pub shape: PieceShape,
    /// For a head, the piece it sits on, an index into [`Layout::pieces`].
    pub rests_on: Option<usize>,
    /// The joint the piece hangs on, an index into [`Layout::joints`].
    pub joint: usize,
    pub knit: Knit,
    /// The piece's place in the order the 2D drawing draws the pieces and
    /// parts.
    pub draw_order: usize,
}

impl Piece {
    /// The outline's half-width at height `y`, from the axis: the farther
    /// of its outermost crossings with that line, 0 off the piece.
    pub fn half_width_at(&self, y: f64) -> f64 {
        let outline: Vec<Pt> = self.outline.iter().map(|&(x, y)| [x, y]).collect();
        let xs = crossings(&outline, y);
        match (xs.first(), xs.last()) {
            (Some(&a), Some(&b)) => (a - self.axis_x).abs().max((b - self.axis_x).abs()),
            _ => 0.0,
        }
    }
}

/// What grows at the sides of a toy's head, in the shipped kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EarKind {
    Round,
    Cat,
    Bunny,
    Floppy,
    Leaf,
    /// Three short tubes a side.
    Gills,
    /// Two hanging tentacles a side.
    Tentacles,
    /// A fan of three felt fins a side.
    Frill,
    /// A ram's horn curling round on itself.
    Ram,
}

/// What grows on a toy's crown, in the shipped kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CrownKind {
    Nub,
    Horn,
    Unicorn,
    /// An antler's beam.
    Antler,
    /// A tine sewn to an antler's beam.
    AntlerTine,
    /// An antenna's stalk, of yarn.
    Antenna,
    /// The pompom on an antenna's tip.
    AntennaBall,
    /// Three loose loops of yarn.
    Tuft,
    /// A sprout's stalk, of yarn.
    SproutStalk,
    /// A felt leaf on a sprout's stalk.
    SproutLeaf,
    /// A knitted cone in a crest.
    Spine,
    /// A felt plate in a crest, sewn on behind the head.
    Plate,
}

/// A toy's arms, in the shipped kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ArmKind {
    Nub,
    Long,
    Wing,
    /// One of two pairs of short arms, the upper pair or the lower.
    Four {
        lower: bool,
    },
    Tentacle,
}

/// What a toy stands on, in the shipped kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LegKind {
    /// A flat round foot sewn over the front of the base.
    Foot,
    /// A leg tube under the body.
    Leg,
    /// One of four or six tentacles fanning out under the body.
    Tentacle,
}

/// A toy's tail, in the shipped kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TailKind {
    Pompom,
    Curly,
    Long,
    Bushy,
    Spike,
}

/// A toy's snout, in the shipped kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SnoutKind {
    /// A round knitted muzzle carrying the nose and mouth.
    Muzzle,
    /// A round knitted pig's snout with nostrils.
    Pig,
    /// A small felt triangle.
    Beak,
    /// A flat knitted duck's bill.
    Bill,
}

/// A patch sewn on the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PatchKind {
    Belly,
    Spot,
    Heart,
    /// A button sewn over a shoulder, on the arm.
    JointButton,
}

/// What a sewn-on part is, in the shipped 2D's kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PartKind {
    /// One tube or felt fin of what grows at the head's sides.
    Ear(EarKind),
    /// The felt or knitted lining of a shop toy's ear.
    InnerEar,
    Crown(CrownKind),
    Arm(ArmKind),
    Leg(LegKind),
    /// A felt pad on a foot's sole, alone or under its toe beans.
    FootPad,
    /// One of a foot's three felt toe beans.
    ToeBean,
    Tail(TailKind),
    Snout(SnoutKind),
    /// A knitted stalk carrying a mounted eye.
    EyeStalk,
    /// The knitted ball on a stalk's tip that holds the eye.
    EyeBall,
    /// A knitted bump on the crown that holds an eye.
    EyeBump,
    Patch(PatchKind),
}

/// The shape a part is made in, in canvas units.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Form {
    /// A tube along `spine`, from where it is sewn on to its tip, reaching
    /// `half_widths[i]` either side of spine point `i`. Felt fins and
    /// leaves cut to a tube's outline are given this way too.
    Tube {
        spine: Vec<(f64, f64)>,
        half_widths: Vec<f64>,
    },
    /// A flat or stuffed round: an ellipse about `centre`, or on a grown toy
    /// a slightly uneven round of about that size, which the part's
    /// [`Part::outline`] gives.
    Round {
        centre: (f64, f64),
        rx: f64,
        ry: f64,
    },
    /// Felt cut to the part's outline.
    Cut,
    /// A ball of cut yarn. On a grown toy its yarn may stand out farther in
    /// some places, as the part's [`Part::outline`] does.
    Pompom { centre: (f64, f64), radius: f64 },
    /// Strands of yarn along `spine`, `half_width` either side.
    Strand {
        spine: Vec<(f64, f64)>,
        half_width: f64,
    },
    /// Loops of yarn, each an open run of points, `width` thick.
    Loops {
        loops: Vec<Vec<(f64, f64)>>,
        width: f64,
    },
    /// A flat round button.
    Disc { centre: (f64, f64), radius: f64 },
}

/// What a part is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Material {
    /// Knitted: [`Part::knit`] gives its rows.
    Knit(Yarn),
    /// Yarn shown as itself: a pompom, loops, strands.
    Strands(Yarn),
    /// Felt cut clean, edged in `edge`, with a running stitch round it at
    /// full size when `stitched`.
    Felt {
        fill: Rgb,
        edge: Rgb,
        stitched: bool,
    },
    /// A button, edged in `edge`.
    Button { fill: Rgb, edge: Rgb },
}

/// What a part is sewn to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Host {
    /// A stuffed piece, an index into [`Layout::pieces`].
    Piece(usize),
    /// Another part, an index into [`Layout::parts`].
    Part(usize),
}

/// Whether a part is drawn over what it is sewn to or behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Placement {
    Over,
    Behind,
}

/// One sewn-on part, at rest and where it is drawn, also on a lopsided toy.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Part {
    /// The drawing's name for the part: `ear-r`, `arm2-l`, `tine-r0` and
    /// so on.
    pub name: String,
    /// The class the drawing labels the part's main shape with.
    pub class: &'static str,
    pub kind: PartKind,
    /// The side of the toy's axis the part grows on, before a lopsided toy
    /// is bent. A sprout's leaves are
    /// a pair about the tip of their stalk, which may lean and curl: each
    /// is on the side of the stalk it grows toward, as seen with the stalk
    /// pointing up.
    pub side: Side,
    pub host: Host,
    pub placement: Placement,
    /// The joint the part hangs on, an index into [`Layout::joints`].
    pub joint: usize,
    pub form: Form,
    /// The closed outline the drawing fills (for loops and strands, every
    /// point of their runs).
    pub outline: Vec<(f64, f64)>,
    pub material: Material,
    /// The rows of a knitted part.
    pub knit: Option<Knit>,
    /// The part's place in the order the 2D drawing draws the pieces and
    /// parts.
    pub draw_order: usize,
}

/// One mood's pose of a joint, as the drawing writes it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct JointPose {
    /// The turn about the pivot, in degrees clockwise on the page, to a
    /// tenth of a degree.
    pub turn: f64,
    /// The shift after the turn, in canvas units.
    pub shift: (f64, f64),
    /// The scale about the pivot across and down, before the turn.
    pub scale: (f64, f64),
}

impl JointPose {
    const REST: JointPose = JointPose {
        turn: 0.0,
        shift: (0.0, 0.0),
        scale: (1.0, 1.0),
    };
}

/// A joint the parts on it move about.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Joint {
    /// The drawing's name: `root`, `head`, `armR`, `arm2L`, `earR`,
    /// `stalkL`, `tail`.
    pub name: &'static str,
    /// The joint this one moves with, an index into [`Layout::joints`].
    pub parent: Option<usize>,
    pub pivot: (f64, f64),
    poses: [JointPose; 7],
}

impl Joint {
    /// The joint's pose in `mood`; the identity where the drawing leaves
    /// it at rest.
    pub fn pose(&self, mood: Mood) -> JointPose {
        self.poses[mood_index(mood)]
    }
}

/// One mood's pose values by name. A value whose joint the toy lacks is at
/// rest: 0, or a scale of 1.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Posture {
    /// The right arm's turn in degrees clockwise (negative raises it); the
    /// left arm turns the other way.
    pub arm: f64,
    /// The same for the lower pair of four arms.
    pub lower_arm: f64,
    /// The right ear's turn; the left ear turns the other way.
    pub ear: f64,
    /// The right and the left eye stalk's turns.
    pub stalks: (f64, f64),
    /// A stacked head's turn about the neck.
    pub head_turn: f64,
    /// How far a stacked head drops, in canvas units.
    pub head_drop: f64,
    pub tail: f64,
    /// The whole toy's turn about the middle of its base.
    pub lean: f64,
    /// The whole toy's scale about the middle of its base, across and down.
    pub scale: (f64, f64),
    /// How far the whole toy is lifted, in canvas units.
    pub hop: f64,
}

/// Where a pair of eyes sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EyeMount {
    /// On the face: one eye, two or three.
    Face,
    /// Two eyes, each on a ball at the tip of a knitted stalk.
    Stalks,
    /// Two eyes, each on a knitted bump on the crown.
    Bumps,
}

/// The surface that carries a face feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FaceOwner {
    /// The piece that carries the face: every feature not given to another
    /// owner.
    Head,
    /// The snout: the nose and the mouth on a muzzle, a pig snout's
    /// nostrils.
    Snout,
    /// A mounted eye on that side, on its stalk's ball or its bump.
    Eye(Side),
}

/// One eye, at rest.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Eye {
    pub centre: (f64, f64),
    /// The eye's radius as laid out; an icon draws it no smaller than a
    /// least size on screen.
    pub radius: f64,
    pub side: Side,
    pub owner: FaceOwner,
}

/// A mark a mood draws besides the face's features, and whether the face
/// layer carries it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct MoodMark {
    pub mood: Mood,
    /// The class the drawing labels the mark with.
    pub class: &'static str,
    /// Whether the mark is on the face, so the face layer carries it. The
    /// others are drawn beside the head and are in no layer.
    pub in_face_layer: bool,
}

/// Every mood mark the drawing draws. The tear is sewn under an eye; the
/// rest stand beside the head. Version 3 draws Blocked with no anger mark.
pub const MOOD_MARKS: [MoodMark; 6] = [
    MoodMark {
        mood: Mood::Working,
        class: "sweat-drop",
        in_face_layer: false,
    },
    MoodMark {
        mood: Mood::Happy,
        class: "sparkle",
        in_face_layer: false,
    },
    MoodMark {
        mood: Mood::Waiting,
        class: "french-knot",
        in_face_layer: false,
    },
    MoodMark {
        mood: Mood::Blocked,
        class: "anger-mark",
        in_face_layer: false,
    },
    MoodMark {
        mood: Mood::Sad,
        class: "tear",
        in_face_layer: true,
    },
    MoodMark {
        mood: Mood::Sleepy,
        class: "zz",
        in_face_layer: false,
    },
];

/// How a lopsided toy is bent: one smooth map of the plane for each of its
/// stuffed pieces. A toy that leans leans as a whole, but only one piece of a
/// stacked toy swells, so the two maps may differ. The ground stays where it
/// is.
#[derive(Clone, Copy, Debug)]
pub struct Bend {
    bend: ToyBend,
    place: Place,
}

impl Bend {
    /// Where the drawing has the point `p` of the even piece `piece`, an
    /// index into [`Layout::pieces`].
    pub fn at(&self, piece: usize, p: (f64, f64)) -> (f64, f64) {
        let on = if piece == 0 { On::Body } else { On::Face };
        let Place { scale, ox, oy } = self.place;
        let q = self.bend.warp(on, [(p.0 - ox) / scale, (p.1 - oy) / scale]);
        (ox + q[0] * scale, oy + q[1] * scale)
    }
}

/// Places toy coordinates on the canvas as the drawing writes them.
#[derive(Clone, Copy, Debug)]
struct Place {
    /// The toy's scale to thousandths.
    scale: f64,
    /// The toy's offset to tenths.
    ox: f64,
    oy: f64,
}

impl Place {
    fn of(fit: &crate::build::Fit) -> Self {
        Place {
            scale: js_round(fit.s * 1000.0) / 1000.0,
            ox: m(fit.ox) as f64 / UNIT,
            oy: m(fit.oy) as f64 / UNIT,
        }
    }

    /// A toy coordinate as the drawing writes it, to a tenth of a toy unit.
    fn written(v: f64) -> f64 {
        m(v) as f64 / UNIT
    }

    fn x(&self, x: f64) -> f64 {
        self.ox + Self::written(x) * self.scale
    }

    fn y(&self, y: f64) -> f64 {
        self.oy + Self::written(y) * self.scale
    }

    fn at(&self, p: Pt) -> (f64, f64) {
        (self.x(p[0]), self.y(p[1]))
    }

    fn points(&self, points: &[Pt]) -> Vec<(f64, f64)> {
        points.iter().map(|&p| self.at(p)).collect()
    }

    fn len(&self, v: f64) -> f64 {
        v * self.scale
    }

    /// A shift as the drawing writes it: to a tenth of a toy unit, scaled.
    fn shift(&self, v: f64) -> f64 {
        Self::written(v) * self.scale
    }
}

/// What a part is sewn to, by name, before names become indices.
enum HostName {
    Body,
    FacePiece,
    Part(String),
}

/// The side a part's name gives, when it gives one: a segment after the
/// first that is `r` or `l`, alone or followed by an index, as in `ear-r`,
/// `tine-l1` and `eye-stalk-r`.
fn side_in_name(name: &str) -> Option<Side> {
    name.split('-').skip(1).find_map(|segment| {
        let mut chars = segment.chars();
        let side = match chars.next() {
            Some('r') => Side::Right,
            Some('l') => Side::Left,
            _ => return None,
        };
        chars.all(|c| c.is_ascii_digit()).then_some(side)
    })
}

/// The suffix after the last `-` of a part's name, its side letter first.
fn side_letter(name: &str) -> char {
    name.rsplit('-')
        .next()
        .and_then(|s| s.chars().next())
        .unwrap_or('r')
}

fn part_kind(g: &Toy, p: &crate::build::Part) -> PartKind {
    let t = &g.t;
    match p.group {
        "mounts" => match p.cls {
            "eye-stalk" => PartKind::EyeStalk,
            "eye-ball" => PartKind::EyeBall,
            _ => PartKind::EyeBump,
        },
        "ears" if p.cls == "inner-ear patches" => PartKind::InnerEar,
        "ears" => PartKind::Ear(match t.ears.kind {
            "round" => EarKind::Round,
            "cat" => EarKind::Cat,
            "bunny" => EarKind::Bunny,
            "floppy" => EarKind::Floppy,
            "leaf" => EarKind::Leaf,
            "gills" => EarKind::Gills,
            "tentacles" => EarKind::Tentacles,
            "frill" => EarKind::Frill,
            _ => EarKind::Ram,
        }),
        "horns" => PartKind::Crown(match (p.cls, t.top.kind) {
            ("horn antler tine", _) => CrownKind::AntlerTine,
            ("horn antler", _) => CrownKind::Antler,
            (_, "nubs") => CrownKind::Nub,
            (_, "unicorn") => CrownKind::Unicorn,
            _ => CrownKind::Horn,
        }),
        "antennae" if p.cls == "antenna-ball" => PartKind::Crown(CrownKind::AntennaBall),
        "antennae" => PartKind::Crown(CrownKind::Antenna),
        "tuft" => PartKind::Crown(CrownKind::Tuft),
        "sprout" if p.kind == "felt" => PartKind::Crown(CrownKind::SproutLeaf),
        "sprout" => PartKind::Crown(CrownKind::SproutStalk),
        "spines" if p.kind == "felt" => PartKind::Crown(CrownKind::Plate),
        "spines" => PartKind::Crown(CrownKind::Spine),
        "arms" => PartKind::Arm(match t.arms.kind {
            "nub" => ArmKind::Nub,
            "long" => ArmKind::Long,
            "wing" => ArmKind::Wing,
            "four" => ArmKind::Four {
                lower: p.id.starts_with("arm2"),
            },
            _ => ArmKind::Tentacle,
        }),
        "legs" => match p.cls {
            "foot limb" => PartKind::Leg(LegKind::Foot),
            "foot-pad patches" => PartKind::FootPad,
            "toe-bean patches" => PartKind::ToeBean,
            "leg limb" => PartKind::Leg(LegKind::Leg),
            _ => PartKind::Leg(LegKind::Tentacle),
        },
        "tail" => PartKind::Tail(match t.tail.kind {
            "pompom" => TailKind::Pompom,
            "curly" => TailKind::Curly,
            "long" => TailKind::Long,
            "bushy" => TailKind::Bushy,
            _ => TailKind::Spike,
        }),
        "face" => PartKind::Snout(match g.face().snout.map_or("", |s| s.kind) {
            "muzzle" => SnoutKind::Muzzle,
            "pig" => SnoutKind::Pig,
            "bill" => SnoutKind::Bill,
            _ => SnoutKind::Beak,
        }),
        _ => PartKind::Patch(match p.id.as_str() {
            "belly" => PatchKind::Belly,
            "heart" => PatchKind::Heart,
            _ => PatchKind::Spot,
        }),
    }
}

fn host_name(p: &crate::build::Part) -> HostName {
    let id = p.id.as_str();
    let letter = side_letter(id);
    if let Some(ear) = id.strip_suffix("-inner") {
        return HostName::Part(ear.to_owned());
    }
    if id.starts_with("eye-ball-") {
        return HostName::Part(format!("eye-stalk-{letter}"));
    }
    if id.starts_with("antenna-ball-") {
        return HostName::Part(format!("antenna-{letter}"));
    }
    if p.group == "sprout" && p.kind == "felt" {
        return HostName::Part("sprout-stalk".to_owned());
    }
    if let Some(rest) = id.strip_prefix("tine-") {
        return HostName::Part(format!("antler-{}", &rest[..1]));
    }
    if let Some(rest) = id.strip_prefix("pad-").or_else(|| id.strip_prefix("bean-")) {
        return HostName::Part(format!("foot-{}", &rest[..1]));
    }
    match p.group {
        "arms" | "legs" | "tail" | "patches" => HostName::Body,
        _ => HostName::FacePiece,
    }
}

fn side_of(g: &Toy, p: &crate::build::Part) -> Side {
    if let Some(side) = side_in_name(&p.id) {
        return side;
    }
    let t = &g.t;
    match (p.id.as_str(), p.group) {
        ("tail", _) => Side::of_sign(t.tail.side),
        // A heart sits to one side, or on the belly in the middle.
        ("heart", _) if g.belly.is_none() => Side::of_sign(t.patches.mend_side),
        // A crest's cones are numbered from the left; the middle one stands
        // on the axis.
        (id, "spines") => {
            let middle = (t.top.count.unwrap_or(3) - 1) / 2;
            let index: u32 = id
                .rsplit('-')
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or(middle);
            Side::of_sign(f64::from(index) - f64::from(middle))
        }
        _ => Side::Centre,
    }
}

fn form_of(p: &crate::build::Part, place: &Place) -> Form {
    match (p.kind, &p.tube) {
        ("stalk", Some(tb)) => Form::Strand {
            spine: place.points(&tb.spine),
            half_width: place.len(tb.ws[0]),
        },
        (_, Some(tb)) => Form::Tube {
            spine: place.points(&tb.spine),
            half_widths: tb.ws.iter().map(|&w| place.len(w)).collect(),
        },
        ("ring", None) => Form::Round {
            centre: place.at(p.c),
            rx: place.len(p.rx),
            ry: place.len(p.ry),
        },
        ("pompom", None) => Form::Pompom {
            centre: place.at(p.c),
            radius: place.len(p.r),
        },
        ("loops", None) => Form::Loops {
            loops: p.loops.iter().map(|l| place.points(l)).collect(),
            width: place.len(p.width),
        },
        _ => Form::Cut,
    }
}

fn material_of(p: &crate::build::Part) -> Material {
    match p.kind {
        "piece" | "tube" | "ring" => Material::Knit(Yarn::of(p.yarn())),
        "felt" => Material::Felt {
            fill: p.felt.expect("a felt part has its felt"),
            edge: p.felt_edge.expect("a felt part has its edge"),
            stitched: p.stitched,
        },
        _ => Material::Strands(Yarn::of(p.yarn())),
    }
}

fn row_place(at: RowAt, place: &Place) -> RowPlace {
    match at {
        RowAt::Point(q) => RowPlace::Point(place.at(q)),
        RowAt::Piece {
            ax, rho, y, sag, ..
        } => RowPlace::Round {
            axis_x: place.x(ax),
            y: place.y(y),
            half_width: place.len(rho),
            sag: place.len(sag),
        },
        RowAt::Tube { p, nn, t, w, bulge } => RowPlace::Across {
            centre: place.at(p),
            normal: (nn[0], nn[1]),
            tangent: (t[0], t[1]),
            half_width: place.len(w),
            bulge,
        },
        RowAt::Ring { f, .. } => RowPlace::Ring { share: f },
    }
}

/// How the part `p` is knitted in the rows `rows`, each in its yarn of
/// `yarns`.
fn knit_of(
    p: &crate::build::Part,
    rows: &[KnitRow],
    yarns: &[ToyYarn],
    place: &Place,
) -> Option<Knit> {
    let construction = match p.kind {
        "piece" => Construction::FromCrown,
        "tube" => Construction::FromTip,
        "ring" => Construction::FromMiddle,
        _ => return None,
    };
    let front_columns = match construction {
        Construction::FromMiddle => None,
        _ => rows.first().map(|row| row.cols as u32),
    };
    let rows = rows
        .iter()
        .zip(yarns)
        .map(|(row, yarn)| Row {
            place: row_place(row.at, place),
            stitches: row.n as u32,
            yarn: Yarn::of(yarn),
        })
        .collect();
    Some(Knit {
        construction,
        yarn: Yarn::of(p.yarn()),
        front_columns,
        rows,
    })
}

/// A drawing on the whole canvas with no background.
fn canvas_tree(primitives: Vec<Primitive>) -> RenderTree {
    RenderTree {
        canvas: CANVAS,
        background: None,
        pixel_grid: None,
        primitives,
    }
}

/// The size in pixels a detail size asks for: as the 2D drawing reads it,
/// 0 drawing what 256 pixels show.
fn pixels(detail_px: u32) -> f64 {
    f64::from(if detail_px == 0 {
        DEFAULT_DETAIL_PX
    } else {
        detail_px
    })
}

/// One decoded toy as a version draws it. See the module documentation.
#[derive(Clone)]
pub struct Layout {
    toy: Arc<Toy>,
    version: Version,
    scheme: Scheme,
    fit: Fit,
    gauge: Gauge,
    ground_y: f64,
    pieces: Vec<Piece>,
    parts: Vec<Part>,
    joints: Vec<Joint>,
    eyes: Vec<Eye>,
    owners: Vec<FaceOwner>,
    bend: Option<Bend>,
}

impl std::fmt::Debug for Layout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Layout")
            .field("version", &self.version)
            .field("scheme", &self.scheme)
            .field("plan", &self.plan_name())
            .field("pieces", &self.pieces.len())
            .field("parts", &self.parts.len())
            .field("joints", &self.joints.len())
            .field("eye_mount", &self.eye_mount())
            .finish_non_exhaustive()
    }
}

impl Layout {
    /// The layout of the toy `bytes` decodes to at `version`, in the
    /// colours that version draws it in: version 1 in today's colours,
    /// later versions in the scheme bit 0 of byte 16,002 picks.
    pub fn from_genome(bytes: &[u8; 16_384], version: Version) -> Self {
        let (tog, scheme) = match version {
            Version::V1 => (None, Scheme::Today),
            Version::V2 | Version::V3 | Version::V4 => {
                (crate::picked_tog(bytes), Scheme::of_genome(bytes))
            }
        };
        let traits = decode_in(bytes, tog);
        let mut toy = match version {
            Version::V1 | Version::V2 | Version::V3 => build(traits),
            Version::V4 => build_grown(traits, &decode_grown(bytes, tog)),
        };
        toy.blocked_waits = matches!(version, Version::V3 | Version::V4);
        Self::of(toy, version, scheme)
    }

    fn of(g: Toy, version: Version, scheme: Scheme) -> Self {
        let place = Place::of(&g.fit);
        // The order the drawing draws the pieces and parts in, which no mood
        // or size changes.
        let order = draw_in(make_ctx(&g, 0, 39.0)).out.drawn_parts;
        let order_of = |id: &str| {
            order
                .iter()
                .position(|drawn| drawn == id)
                .expect("the drawing draws every piece and part")
        };

        // The joints anything hangs on, with the root.
        let used = |name: &str| name == "root" || g.parts.iter().any(|p| p.rig == name);
        let names: Vec<&'static str> = g.rigs.iter().map(|r| r.name).filter(|&n| used(n)).collect();
        let joint_of = |name: &str| {
            names
                .iter()
                .position(|&n| n == name)
                .expect("every rig in use is a joint")
        };
        let joints: Vec<Joint> = g
            .rigs
            .iter()
            .filter(|r| used(r.name))
            .map(|r| Joint {
                name: r.name,
                parent: r.parent.map(joint_of),
                pivot: place.at(r.pivot),
                poses: std::array::from_fn(|mood| {
                    r.pose[mood].map_or(JointPose::REST, |p| JointPose {
                        turn: js_round(p.rot * 10.0) / 10.0,
                        shift: (place.shift(p.dx), place.shift(p.dy)),
                        scale: p.scale.unwrap_or((1.0, 1.0)),
                    })
                }),
            })
            .collect();

        let piece_part = |id: &str| {
            g.parts
                .iter()
                .find(|p| p.id == id)
                .expect("each piece is drawn as a part")
        };
        let piece_of = |role: PieceRole, id: &str| {
            let part = piece_part(id);
            // The part keeps its even piece when a lopsided toy is bent.
            let pc = part.piece.as_ref().expect("a piece part has its piece");
            let (rows, yarns) = even_rows(&g, part);
            let outline = place.points(&pc.outline);
            let axis_x = place.x(pc.c[0]);
            let ys = outline.iter().map(|q| q.1);
            let top = ys.clone().fold(f64::INFINITY, f64::min);
            let bottom = ys.fold(f64::NEG_INFINITY, f64::max);
            // The outline runs from the crown down the right side to the
            // base, then back up the left.
            let right = pc.outline.len() / 2 + 1;
            let profile = outline[..right]
                .iter()
                .map(|&(x, y)| (y, x - axis_x))
                .collect();
            let genes = &pc.p;
            Piece {
                role,
                outline,
                axis_x,
                top,
                bottom,
                half_width: place.len(pc.w),
                profile,
                flat_from: pc.flat_y.map(|y| place.y(y)),
                shape: PieceShape {
                    aspect: genes.aspect,
                    taper: genes.taper,
                    crown_fullness: genes.k_t,
                    base_fullness: genes.k_b,
                    waist: genes.pinch,
                    crown_share: genes.share,
                    lump: genes.lump,
                },
                rests_on: (role == PieceRole::Head).then_some(0),
                joint: joint_of(part.rig),
                knit: knit_of(part, &rows, &yarns, &place).expect("a piece is knitted"),
                draw_order: order_of(id),
            }
        };
        let mut pieces = vec![piece_of(PieceRole::Body, "body")];
        if g.head.is_some() {
            pieces.push(piece_of(PieceRole::Head, "head-piece"));
        }
        let face_piece = pieces.len() - 1;

        // The parts, then the joint buttons, which the drawing draws with
        // the arms they are sewn to.
        let mut parts = Vec::new();
        let mut hosts = Vec::new();
        for p in g.parts.iter().filter(|p| p.kind != "piece") {
            hosts.push(host_name(p));
            parts.push(Part {
                name: p.id.clone(),
                class: p.cls,
                kind: part_kind(&g, p),
                side: side_of(&g, p),
                host: Host::Piece(0),
                placement: Placement::Over,
                joint: joint_of(p.rig),
                form: form_of(p, &place),
                outline: place.points(&p.outline),
                material: material_of(p),
                knit: knit_of(p, &p.rows, &p.yarns, &place),
                draw_order: order_of(&p.id),
            });
        }
        let (fill, edge) = crate::draw::button_colours(&g.pal);
        for (i, &(centre, radius)) in g.joint_buttons.iter().enumerate() {
            let (name, arm, rig, side) = if i == 0 {
                (BUTTON_IDS[0], "arm-r", "armR", Side::Right)
            } else {
                (BUTTON_IDS[1], "arm-l", "armL", Side::Left)
            };
            hosts.push(HostName::Part(arm.to_owned()));
            parts.push(Part {
                name: name.to_owned(),
                class: "button",
                kind: PartKind::Patch(PatchKind::JointButton),
                side,
                host: Host::Piece(0),
                placement: Placement::Over,
                joint: joint_of(rig),
                form: Form::Disc {
                    centre: place.at(centre),
                    radius: place.len(radius),
                },
                outline: place.points(&crate::geom::ellipse_pts(centre, radius, radius, 32, 0.0)),
                material: Material::Button { fill, edge },
                knit: None,
                draw_order: order_of(name),
            });
        }
        let hosts: Vec<Host> = hosts
            .into_iter()
            .map(|host| match host {
                HostName::Body => Host::Piece(0),
                HostName::FacePiece => Host::Piece(face_piece),
                HostName::Part(name) => Host::Part(
                    parts
                        .iter()
                        .position(|p| p.name == name)
                        .expect("a part's host is built"),
                ),
            })
            .collect();
        for i in 0..parts.len() {
            let host_order = match hosts[i] {
                Host::Piece(k) => pieces[k].draw_order,
                Host::Part(k) => parts[k].draw_order,
            };
            parts[i].host = hosts[i];
            parts[i].placement = if parts[i].draw_order > host_order {
                Placement::Over
            } else {
                Placement::Behind
            };
        }

        let eyes = g
            .face()
            .eyes
            .iter()
            .map(|e| Eye {
                centre: place.at([e.x, e.y]),
                radius: place.len(e.r),
                side: Side::of_sign(e.side),
                owner: match e.rig {
                    None => FaceOwner::Head,
                    Some(_) => FaceOwner::Eye(Side::of_sign(e.side)),
                },
            })
            .collect();
        let mut owners = vec![FaceOwner::Head];
        if g.face().snout.is_some() {
            owners.push(FaceOwner::Snout);
        }
        if g.face().off_face {
            owners.extend([FaceOwner::Eye(Side::Right), FaceOwner::Eye(Side::Left)]);
        }

        let fit = g.fit;
        let fit = Fit {
            scale: place.scale,
            offset: (place.ox, place.oy),
            full_scale: fit.full,
            size_share: fit.s / fit.full,
            size_gene: g.t.size,
            pose_box: Bounds {
                left: place.x(fit.bbox[0]),
                top: place.y(fit.bbox[1]),
                right: place.x(fit.bbox[2]),
                bottom: place.y(fit.bbox[3]),
            },
        };
        let gauge = Gauge {
            row_height: place.len(g.rh),
            stitch_width: place.len(g.sw),
            yarn_weight: g.t.gauge,
            row_curve: g.t.curve,
            drift: g.t.drift,
        };
        Layout {
            version,
            scheme,
            fit,
            gauge,
            ground_y: place.y(g.ground_y),
            pieces,
            parts,
            joints,
            eyes,
            owners,
            bend: g.bend.map(|bend| Bend { bend, place }),
            toy: Arc::new(g),
        }
    }

    /// The version the layout describes.
    pub fn version(&self) -> Version {
        self.version
    }

    /// The colours the toy is drawn in.
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// One piece, or a head stacked on a body.
    pub fn plan(&self) -> Plan {
        if self.toy.t.stacked {
            Plan::Stacked
        } else {
            Plan::OnePiece
        }
    }

    /// The body plan's name: `ball`, `egg`, `loaf`, `bean`, `pear` or
    /// `pillar` for one piece, `chibi` or `snowman` for a stacked toy.
    pub fn plan_name(&self) -> &'static str {
        self.toy.t.plan
    }

    /// How the toy is placed in the frame.
    pub fn fit(&self) -> Fit {
        self.fit
    }

    /// The knit's scale.
    pub fn gauge(&self) -> Gauge {
        self.gauge
    }

    /// The line the toy stands on: the base of its body, or the lowest
    /// point of its feet or legs.
    pub fn ground_y(&self) -> f64 {
        self.ground_y
    }

    /// The width of the stroke round a knitted part, in its yarn's deep
    /// tone, in canvas units, as the drawing draws it at full size. It is
    /// centred on the part's edge, so half of it lies outside.
    pub fn rim_width(&self) -> f64 {
        RIM
    }

    /// The soft shadow the drawing lays on the ground under the toy.
    pub fn ground_shadow(&self) -> GroundShadow {
        let place = Place::of(&self.toy.fit);
        let (centre, [rx, ry]) = shadow_ellipse(&self.toy);
        let (colour, opacity) = GROUND_SHADOW;
        GroundShadow {
            centre: place.at(centre),
            radii: (place.len(rx), place.len(ry)),
            colour,
            opacity,
            soft: true,
        }
    }

    /// The stuffed pieces: the body, then a stacked toy's head. A lopsided
    /// toy's are given even, and [`Self::bend`] takes them to where they are
    /// drawn.
    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// How the drawing bends the even pieces [`Self::pieces`] gives, or
    /// `None` for a toy drawn as it is laid out.
    pub fn bend(&self) -> Option<&Bend> {
        self.bend.as_ref()
    }

    /// The closed outline of the piece `piece` where it is drawn: its own, or
    /// a lopsided toy's bent one.
    pub fn drawn_outline(&self, piece: usize) -> Vec<(f64, f64)> {
        let outline = &self.pieces[piece].outline;
        match &self.bend {
            None => outline.clone(),
            Some(bend) => outline.iter().map(|&p| bend.at(piece, p)).collect(),
        }
    }

    /// The index in [`Self::pieces`] of the piece that carries the face:
    /// the head of a stacked toy, or the one piece.
    pub fn face_piece(&self) -> usize {
        self.pieces.len() - 1
    }

    /// Every sewn-on part where it is drawn, in the order the toy is built,
    /// then the joint buttons.
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// The joints, each after its parent; the root comes first.
    pub fn joints(&self) -> &[Joint] {
        &self.joints
    }

    /// The index in [`Self::joints`] of the joint named `name`.
    pub fn joint_named(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|j| j.name == name)
    }

    /// What `mood` does to the posture, by name.
    pub fn posture(&self, mood: Mood) -> Posture {
        let pose = |name: &str| {
            self.joint_named(name)
                .map_or(JointPose::REST, |j| self.joints[j].pose(mood))
        };
        let (root, head) = (pose("root"), pose("head"));
        Posture {
            arm: pose("armR").turn,
            lower_arm: pose("arm2R").turn,
            ear: pose("earR").turn,
            stalks: (pose("stalkR").turn, pose("stalkL").turn),
            head_turn: head.turn,
            head_drop: head.shift.1,
            tail: pose("tail").turn,
            lean: root.turn,
            scale: root.scale,
            hop: -root.shift.1,
        }
    }

    /// Where the eyes sit.
    pub fn eye_mount(&self) -> EyeMount {
        match self.toy.t.eyes.mount {
            "stalks" => EyeMount::Stalks,
            "bumps" => EyeMount::Bumps,
            _ => EyeMount::Face,
        }
    }

    /// The eyes: on the face, a pair from left to right or one, or three
    /// with the raised middle one second; mounted, the left then the right.
    pub fn eyes(&self) -> &[Eye] {
        &self.eyes
    }

    /// The surfaces that carry the face's features: the head, the snout
    /// when there is one, and the mounted eyes, right then left. An owner
    /// may carry nothing in some moods, or at all (a beak).
    pub fn face_owners(&self) -> &[FaceOwner] {
        &self.owners
    }

    /// The toy's main yarn, which its pieces are knitted in.
    pub fn main_yarn(&self) -> Yarn {
        Yarn::of(&self.toy.pal.main)
    }

    /// How many talking openings [`Self::face_layer`] draws beyond the
    /// mood's own mouth: 3. Every toy draws a mouth in every mood, so every
    /// toy talks.
    pub fn talking_steps(&self) -> u8 {
        TALK_STEPS
    }

    /// Whether the toy's mouth opens for talking: always.
    pub fn talks(&self) -> bool {
        self.talking_steps() > 0
    }

    /// The face layer as a drawing on the whole canvas, at rest, at the
    /// detail size `detail_px` (the size in pixels the 2D drawing of the
    /// whole frame would be shown at; 0 for 256, as the drawing reads it):
    /// the mounted eyes, the cheeks, the eyes on the face, the nose, the
    /// mouth, the brows and a sad toy's tear, in the order the 2D drawing
    /// draws them, with the drawing's own line floors and least eye size
    /// for that size.
    ///
    /// At `opening` 0 the mouth is the mood's own, and an open-eyed face is
    /// exactly what the 2D drawing embroiders and sews on the face, before
    /// the mood poses it. Openings 1 to [`Self::talking_steps`] open the
    /// mouth for talking, each deeper and covering more than the one
    /// before; a larger opening returns `None`. `blinking` shuts every eye
    /// the mood draws open, each as one flat line of the embroidery thread
    /// through its centre, as wide as the eye is drawn; nothing else
    /// changes with the blink.
    pub fn face_layer(
        &self,
        mood: Mood,
        detail_px: u32,
        opening: u8,
        blinking: bool,
    ) -> Option<RenderTree> {
        (opening <= self.talking_steps()).then(|| {
            canvas_tree(
                self.face_ink(mood, detail_px, opening, blinking)
                    .into_iter()
                    .map(|(_, p)| p)
                    .collect(),
            )
        })
    }

    /// What `owner` carries of [`Self::face_layer`], in the same order:
    /// the face layers of the toy's owners split it between them, each
    /// primitive in exactly one. `None` for an owner the toy lacks, or an
    /// opening past the last.
    pub fn owner_layer(
        &self,
        owner: FaceOwner,
        mood: Mood,
        detail_px: u32,
        opening: u8,
        blinking: bool,
    ) -> Option<RenderTree> {
        if opening > self.talking_steps() || !self.owners.contains(&owner) {
            return None;
        }
        Some(canvas_tree(
            self.face_ink(mood, detail_px, opening, blinking)
                .into_iter()
                .filter(|&(o, _)| o == owner)
                .map(|(_, p)| p)
                .collect(),
        ))
    }

    /// The box every face layer at `detail_px` lies in, over every mood,
    /// talking opening and blink. It is worked out from the drawing's
    /// geometry: each primitive's path extremes, grown by its stroke's
    /// reach (half the stroke width, times the miter limit 4 for a miter
    /// join).
    pub fn face_box(&self, detail_px: u32) -> Option<Bounds> {
        self.ink_box_where(detail_px, |_| true)
    }

    /// The box everything `owner` carries lies in, measured as
    /// [`Self::face_box`] is. `None` for an owner that never carries
    /// anything.
    pub fn ink_box(&self, owner: FaceOwner, detail_px: u32) -> Option<Bounds> {
        self.ink_box_where(detail_px, |o| o == owner)
    }

    fn ink_box_where(&self, detail_px: u32, keep: impl Fn(FaceOwner) -> bool) -> Option<Bounds> {
        let mut boxes = Vec::new();
        for mood in MOODS {
            for opening in 0..=self.talking_steps() {
                for blinking in [false, true] {
                    for (owner, p) in self.face_ink(mood, detail_px, opening, blinking) {
                        if keep(owner) {
                            boxes.extend(ink_bounds(&p));
                        }
                    }
                }
            }
        }
        crate::ink::union(boxes)
    }

    /// The face features drawn at rest, each with the owner that carries
    /// it, in the order the 2D drawing draws them.
    fn face_ink(
        &self,
        mood: Mood,
        detail_px: u32,
        opening: u8,
        blinking: bool,
    ) -> Vec<(FaceOwner, Primitive)> {
        let g = &*self.toy;
        let face = g.face();
        let on_muzzle = face.snout.is_some_and(|s| s.kind == "muzzle");
        let owner_of = |feature: Feature| match feature {
            Feature::Nostrils => FaceOwner::Snout,
            Feature::Nose | Feature::Mouth if on_muzzle => FaceOwner::Snout,
            _ => FaceOwner::Head,
        };
        let mut c = make_ctx(g, mood_index(mood), pixels(detail_px));
        c.blink = blinking;
        c.talk = opening;
        let mut owners: Vec<FaceOwner> = Vec::new();
        c.group(toy_ops(&g.fit), |c| {
            // Mounted eyes come first, as the drawing draws them with their
            // mounts before the face.
            for (rig, side) in [("stalkR", Side::Right), ("stalkL", Side::Left)] {
                if let Some(eye) = face.eyes.iter().find(|e| e.rig == Some(rig)) {
                    draw_eye(c, eye);
                    owners.resize(c.out.primitives.len(), FaceOwner::Eye(side));
                }
            }
            draw_features(c, &mut |feature, drawn| {
                owners.resize(drawn, owner_of(feature));
            });
            draw_tear(c);
            owners.resize(c.out.primitives.len(), FaceOwner::Head);
        });
        owners.into_iter().zip(c.out.primitives).collect()
    }
}
