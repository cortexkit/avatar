//! A read-only description of one decoded creature as a version draws it,
//! for building the same creature in 3D.
//!
//! [`Layout`] gives everything a 3D builder needs to know about the 2D
//! drawing without re-deriving any of it: the welded body outline and its
//! mirror axis, the body plan's masses, every part of the anatomy as the
//! drawing builds it, the face box, the colours, the ground line, and what
//! each mood does to the posture. It also draws, as render trees, what a 3D
//! creature wears as textures: the face in every mood, blinking and
//! talking; each eye on a stalk; the paint on the skin in every mood; and
//! the hide pattern alone.
//!
//! Every value comes from the same built creature [`crate::render_tree`]
//! and [`crate::render_tree_v2`] draw, so a layout always describes the
//! drawn creature.
//!
//! # Lopsided creatures
//!
//! Some version 4 creatures are lopsided. Such a creature is built even
//! first, its own mirror image, with every part in place, and is then bent
//! as a whole. The outline, the masses, the parts and the stalk eyes'
//! centres of a layout are those of the even creature, and
//! [`Layout::bend`] says where the drawing has them. The drawings a layout
//! gives, the face box and the face canvas are those of the bent creature,
//! because they are what is drawn. A creature that isn't lopsided has no
//! bend, and what is said of both is the same.
//!
//! # Rest coordinates
//!
//! Coordinates are on the 240-unit canvas the creature is drawn on, y down,
//! at rest: before a mood moves the body or turns a part. The drawing
//! shifts a lopsided creature sideways as a whole, by its offset written
//! with one decimal when that offset is more than 0.05 units
//! ([`Layout::shift`]). A layout applies that shift once, to every point
//! and pivot it gives, and its drawings carry it as their only transform.
//!
//! What the drawing draws is given as the drawing writes it: points to a
//! tenth of a unit, radii and widths to a hundredth. The body plan's
//! masses, which are welded into the outline rather than drawn, and the
//! stalk eyes' centres and radii are given exactly.
//!
//! # Moods
//!
//! The drawing of a mood is the rest drawing moved as follows, every turn
//! clockwise on the page and every pivot already shifted:
//!
//! 1. each part is turned about its [`AnatomyPart::root`], where the bend
//!    has it, by its [`AnatomyPart::turn`] in that mood;
//! 2. everything but the ground shadow and the mood's adjuncts is scaled
//!    about the ground point ([`Layout::axis_x`], [`Layout::ground_y`]) by
//!    `1 + (squash.0 - 1) * temper.squash` across and
//!    `1 + (squash.1 - 1) * temper.squash` down ([`Posture::squash`],
//!    [`Temper::squash`]);
//! 3. turned about the same point by `tilt * temper.tilt * temper.side`
//!    degrees;
//! 4. and raised by `lift * temper.squash` units.
//!
//! The drawing writes the scale factors and turns to two decimals.

use std::f64::consts::PI;
use std::fmt;
use std::sync::Arc;

use avatar_svg::wild::render::prepend_transform;
use avatar_svg::wild::{math, Scheme, GENOME_LEN};
use avatar_svg::{Mood, Primitive, RenderTree, Rgb, TransformOp};

pub use avatar_svg::wild::layout::{Bounds, GroundShadow};

pub use crate::coat::TuftKind;
pub use crate::parts::Run;

use crate::coat::Seg;
use crate::creature::{Built, Even};
use crate::draw::{n2, q1, q2};
use crate::face_draw::{face_prims_with, FaceDraw, TALK_STEPS};
use crate::geom::{max, Sdf};
use crate::grow::lopsided::{Frame, Lopsided, Move};
use crate::ink::{ink_bounds, union};
use crate::mood::{mood_turn, spec_at, way_for, Version, MOODS};
use crate::parts::{map_part, Part, Shape as LShape};
use crate::render::{
    body_shape, face_group, outer_ops, shadow_ellipse, surface_prims, with_ops, SHADOW_OPACITY,
};
use crate::PLANS;

/// The edge of the square canvas every creature is drawn on, in canvas
/// units.
pub const CANVAS: u32 = 240;

/// Tree coordinates per canvas unit.
const UNIT: f64 = 100.0;

/// Which side of the mirror axis something lies on, as the viewer sees it:
/// right is toward larger canvas x.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    /// On the axis.
    Centre,
    Right,
}

impl Side {
    /// The side a signed offset from the axis lies on.
    fn of(offset: f64) -> Side {
        if offset > 0.0 {
            Side::Right
        } else if offset < 0.0 {
            Side::Left
        } else {
            Side::Centre
        }
    }
}

/// What a body-plan mass is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MassKind {
    /// The wild body every creature has, which carries the face.
    Head,
    /// A torso under the head, or the body a long neck rises from.
    Torso,
    /// A neck from the head down to the torso.
    Neck,
    /// One of a stack of segments under the head.
    Segment,
    /// A round knob on the side of a segment.
    Knob,
    /// A round lobe welded to the head.
    Lobe,
    /// A tentacle hanging from a head cut off square.
    Tentacle,
    /// A thick leg under the head.
    Leg,
}

/// The shape of a body-plan mass.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum MassShape {
    /// A closed polygon.
    Polygon(Vec<(f64, f64)>),
    /// A disc.
    Disc { centre: (f64, f64), radius: f64 },
    /// A bar from `from` to `to` with round ends, its radius running
    /// evenly from `from_radius` to `to_radius` along it.
    Capsule {
        from: (f64, f64),
        to: (f64, f64),
        from_radius: f64,
        to_radius: f64,
    },
}

/// One mass of the body plan. The masses are welded, with the limbs and
/// crests welded on, into the one silhouette [`Layout::outline`] gives; they
/// are not drawn on their own.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Mass {
    pub kind: MassKind,
    /// A mass built in a mirrored pair is on one side; the head, a torso, a
    /// neck and a segment straddle the axis and are [`Side::Centre`].
    pub side: Side,
    pub shape: MassShape,
}

/// How many points a disc's outline, or each round end of a capsule's, is
/// traced with in [`Mass::outline`].
const ROUND_POINTS: usize = 48;

impl Mass {
    /// The mass's outline as a closed polygon. A disc is traced with 48
    /// points, and a capsule with its two straight sides and 25 points round
    /// each end.
    pub fn outline(&self) -> Vec<(f64, f64)> {
        match &self.shape {
            MassShape::Polygon(points) => points.clone(),
            &MassShape::Disc { centre, radius } => (0..ROUND_POINTS)
                .map(|i| {
                    let a = 2.0 * PI * i as f64 / ROUND_POINTS as f64;
                    (
                        centre.0 + radius * math::cos(a),
                        centre.1 + radius * math::sin(a),
                    )
                })
                .collect(),
            &MassShape::Capsule {
                from,
                to,
                from_radius,
                to_radius,
            } => {
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let length = (dx * dx + dy * dy).sqrt();
                let (ux, uy) = if length > 0.0 {
                    (dx / length, dy / length)
                } else {
                    (0.0, 1.0)
                };
                // Each end is half a circle, from the side at +normal round
                // the end to the side at -normal; between them the sides are
                // straight.
                let half = ROUND_POINTS / 2;
                let end = |centre: (f64, f64), radius: f64, ax: f64, ay: f64| {
                    (0..=half).map(move |i| {
                        let a = PI * i as f64 / half as f64;
                        let (c, s) = (math::cos(a), math::sin(a));
                        // At a = 0 the point lies along the normal
                        // (-ay, ax), and at a quarter turn along the axis
                        // direction (ax, ay), out past the end.
                        (
                            centre.0 + radius * (c * -ay + s * ax),
                            centre.1 + radius * (c * ax + s * ay),
                        )
                    })
                };
                let mut points: Vec<(f64, f64)> = end(to, to_radius, ux, uy).collect();
                points.extend(end(from, from_radius, -ux, -uy));
                points
            }
        }
    }

    /// The area the outline encloses.
    fn area(&self) -> f64 {
        let points = self.outline();
        let mut twice = 0.0;
        for (i, &(x0, y0)) in points.iter().enumerate() {
            let (x1, y1) = points[(i + 1) % points.len()];
            twice += x0 * y1 - x1 * y0;
        }
        (twice / 2.0).abs()
    }
}

/// One step of the body outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OutlineStep {
    /// A straight line to the point.
    Line((f64, f64)),
    /// A cubic Bezier curve with two control points, to the last point.
    Cubic((f64, f64), (f64, f64), (f64, f64)),
}

/// The closed body outline as the drawing draws it: the head and the body
/// plan's masses with the welded limbs and crests, its coat's wobble
/// included, mirror-symmetric about [`Layout::axis_x`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct BodyOutline {
    pub start: (f64, f64),
    /// The steps from `start` round to it again; the outline closes with a
    /// straight line back to `start` if the last step ends elsewhere.
    pub steps: Vec<OutlineStep>,
}

impl BodyOutline {
    /// The outline as a closed polygon, each curve traced with
    /// `points_per_curve` points after its start (at least one).
    pub fn polygon(&self, points_per_curve: usize) -> Vec<(f64, f64)> {
        let n = points_per_curve.max(1);
        let mut points = vec![self.start];
        let mut at = self.start;
        for step in &self.steps {
            match *step {
                OutlineStep::Line(to) => {
                    points.push(to);
                    at = to;
                }
                OutlineStep::Cubic(c1, c2, to) => {
                    for i in 1..=n {
                        let t = i as f64 / n as f64;
                        let v = 1.0 - t;
                        let (a, b, c, d) = (v * v * v, 3.0 * v * v * t, 3.0 * v * t * t, t * t * t);
                        points.push((
                            a * at.0 + b * c1.0 + c * c2.0 + d * to.0,
                            a * at.1 + b * c1.1 + c * c2.1 + d * to.1,
                        ));
                    }
                    at = to;
                }
            }
        }
        if points.len() > 1 && points.last() == Some(&self.start) {
            points.pop();
        }
        points
    }
}

/// One tuft of the coat, on the right half of the even creature's outline.
/// The left half has its mirror image. The body outline has it in it already
/// ([`Layout::outline`]); the skin it stands on is [`Layout::skin`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct CoatTuft {
    pub kind: TuftKind,
    /// Its edge from where it leaves the skin round to where it meets it
    /// again.
    pub edge: Vec<(f64, f64)>,
    /// The point of the edge that stands out farthest.
    pub tip: (f64, f64),
}

/// Where a part is drawn relative to the body. The drawing draws the back
/// parts, the behind parts, the body and the paint on its skin, the over
/// parts, the front parts and then the face, each group in
/// [`Layout::parts`] order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DrawOrder {
    /// Behind everything else: a tail.
    Back,
    /// Behind the body.
    Behind,
    /// Over the body and its skin: a welded limb's markings, suckers.
    Over,
    /// In front of the body and the over parts, under the face: feet,
    /// arms held in front.
    Front,
}

/// What one shape of a part draws.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Geometry {
    /// A closed polygon, filled, its outline stroked with butt caps and
    /// round joins.
    Polygon(Vec<(f64, f64)>),
    /// Closed polygons filled as one shape: each is stroked and filled in
    /// turn, then all are filled again over the strokes, so the seams
    /// between overlapping pieces vanish and only the outer edge shows.
    Polygons(Vec<Vec<(f64, f64)>>),
    /// A tube: a path stroked with round caps and joins, reaching
    /// `half_widths[i]` either side of its point `i`. An outline is a wider
    /// stroke of the same path drawn under it.
    Tube {
        path: Vec<(f64, f64)>,
        half_widths: Vec<f64>,
    },
    /// An open line drawn by its outline stroke alone, with round caps and
    /// joins: a rib, a vein or a ray drawn on the part.
    Line(Vec<(f64, f64)>),
    /// A disc, its outline stroked with butt caps and miter joins.
    Disc { centre: (f64, f64), radius: f64 },
    /// A glow: a disc of the fill colour fading from 0.6 opacity at a fifth
    /// of its radius to nothing at its edge.
    Glow { centre: (f64, f64), radius: f64 },
}

/// A stroke round a shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutlineStroke {
    pub colour: Rgb,
    /// The stroke's whole width across, in canvas units.
    pub width: f64,
}

/// One shape of a part, as the drawing draws it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PartShape {
    /// What the drawing calls the shape: "limb", "blade", "stalk", "rib",
    /// "glow" and so on.
    pub piece: &'static str,
    pub geometry: Geometry,
    /// How the outline of each polygon runs, one for each of a
    /// [`Geometry::Polygon`] or [`Geometry::Polygons`], for building it as a
    /// solid; empty for any other geometry.
    pub runs: Vec<Run>,
    /// The fill; none for a [`Geometry::Line`].
    pub fill: Option<Rgb>,
    pub outline: Option<OutlineStroke>,
    /// The opacity the shape is drawn at, 1 for opaque.
    pub opacity: f64,
    /// Whether this is the part's main shape, the one a limb welded into
    /// the silhouette gives up to the weld.
    pub base: bool,
}

/// One part of the anatomy, as the drawing builds it: a limb, an eye
/// stalk, the crest, the tail, a foot, a leg, the suckers on a tentacle.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct AnatomyPart {
    /// The drawing's name for the part: `limb-0-r`, `eyestalk-l`, `crest`,
    /// `tail` and so on.
    pub name: String,
    /// What the part is: one of [`crate::LIMB_KINDS`], `"eye stalk"`, one of
    /// [`crate::CRESTS`], `"tail"`, `"foot"`, `"bird leg"`, `"arched leg"`,
    /// `"hind leg"` or `"tentacle"`.
    pub kind: &'static str,
    /// The side the part grows on. A part built in a mirrored pair is on
    /// the left or the right, and so is the tail; the crest is centred.
    pub side: Side,
    /// The index of the group the part was built in. Parts built together
    /// as a mirrored pair share one, and a part built alone has its own.
    /// Groups are numbered from 0 in [`Layout::parts`] order.
    pub pair: usize,
    pub order: DrawOrder,
    /// The shapes, in the order they are drawn. A part whose limb was welded
    /// into the silhouette keeps only what is drawn over the weld.
    pub shapes: Vec<PartShape>,
    /// The part's colour: its main shape's fill, or the first fill among its
    /// shapes when no shape is marked main.
    pub fill: Option<Rgb>,
    /// The point the part grows from, which a mood turns it about.
    pub root: (f64, f64),
    /// The stalk eye the part carries, an index into
    /// [`Layout::stalk_eyes`].
    pub stalk_eye: Option<usize>,
    turns: [f64; 7],
}

impl AnatomyPart {
    /// How far `mood` turns the part about its root, in degrees clockwise
    /// on the page; 0 where the drawing leaves it unturned.
    pub fn turn(&self, mood: Mood) -> f64 {
        self.turns[mood_index(mood)]
    }
}

/// An eyeball on a stalk. Its eye, lid, brow and tear are drawn with the
/// stalk part, not with the face.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct StalkEye {
    /// The stalk part that carries the eye, an index into
    /// [`Layout::parts`].
    pub part: usize,
    pub side: Side,
    pub centre: (f64, f64),
    /// Where the eye is drawn: its centre, or where the bend of a lopsided
    /// creature takes that.
    pub drawn: (f64, f64),
    pub radius: f64,
}

/// How the drawing bends the even creature the layout's shapes describe.
/// The ground stays level and at its height.
#[derive(Clone, Debug)]
pub struct Bend {
    form: Lopsided,
    frame: Frame,
    /// How each of [`Layout::parts`] is moved.
    parts: Vec<Move>,
}

/// How the bend of a lopsided creature moves one of its parts.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum PartBend {
    /// Point by point, as the skin it lies on ([`Bend::at`]). A disc stays
    /// round: only its centre is moved.
    Skin,
    /// As one piece: the point `from` it grows from goes to `to`, and the
    /// part turns about it by the angle whose cosine and sine are `turn`,
    /// clockwise on the page.
    Whole {
        from: (f64, f64),
        to: (f64, f64),
        turn: (f64, f64),
    },
    /// An eye stalk: point by point ([`Bend::part_at`]), its foot with the
    /// skin and its eye straight sideways and up. The eye stays round.
    Stalk,
}

impl Bend {
    fn new(c: &Built, form: &Lopsided, even: &Even, shift: f64) -> Self {
        let frame = Frame {
            axis: even.frame.axis + shift,
            ..even.frame
        };
        let parts = even
            .parts
            .iter()
            .map(|part| form.part_move(&frame, &on_canvas(c, part, shift)))
            .collect();
        Self {
            form: form.clone(),
            frame,
            parts,
        }
    }

    /// Where the drawing has the point `p` of the even creature's skin.
    pub fn at(&self, p: (f64, f64)) -> (f64, f64) {
        let q = self.form.warp(&self.frame, [p.0, p.1]);
        (q[0], q[1])
    }

    /// How the bend moves the part `part`, an index into
    /// [`Layout::parts`].
    pub fn part(&self, part: usize) -> PartBend {
        match self.parts[part] {
            Move::Bent => PartBend::Skin,
            Move::Carried { from, to, turn } => PartBend::Whole {
                from: (from[0], from[1]),
                to: (to[0], to[1]),
                turn: (turn[0], turn[1]),
            },
            Move::Stalk { .. } => PartBend::Stalk,
        }
    }

    /// Where the drawing has the point `p` of the part `part` of the even
    /// creature.
    pub fn part_at(&self, part: usize, p: (f64, f64)) -> (f64, f64) {
        let q = self.parts[part].at(&self.form, &self.frame, [p.0, p.1]);
        (q[0], q[1])
    }

    /// The point of the even creature's skin the drawing has at `p`.
    pub fn back(&self, p: (f64, f64)) -> (f64, f64) {
        // The bend moves neighbouring points nearly alike, so going back by
        // what it moves the last guess comes much nearer each time.
        let mut q = p;
        for _ in 0..100 {
            let r = self.at(q);
            let off = (p.0 - r.0, p.1 - r.1);
            q = (q.0 + off.0, q.1 + off.1);
            if off.0.abs() + off.1.abs() < 1e-9 {
                break;
            }
        }
        q
    }
}

/// A part of the creature `c` given in model space, on the canvas and
/// shifted sideways by `shift`.
fn on_canvas(c: &Built, part: &Part, shift: f64) -> Part {
    let to = |q: [f64; 2]| [120.0 + shift + q[0] * c.s, 120.0 + (q[1] - c.my) * c.s];
    map_part(part, &to, c.s)
}

/// What a mood does to the posture.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Posture {
    /// How far the limbs droop, in radians, positive downward. Each part's
    /// [`AnatomyPart::turn`] already has it applied.
    pub droop: f64,
    /// The stretch across and down before the creature's temper.
    pub squash: (f64, f64),
    /// How far the body is raised, in canvas units, before the creature's
    /// temper.
    pub lift: f64,
    /// The roll, in degrees clockwise on the page, before the creature's
    /// temper.
    pub tilt: f64,
}

/// How strongly this creature carries its moods.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Temper {
    /// The way the creature tilts and glances: 1 or -1.
    pub side: f64,
    /// What a mood's tilt is multiplied by.
    pub tilt: f64,
    /// What a mood's droop is multiplied by.
    pub droop: f64,
    /// What a mood's squash and lift are multiplied by.
    pub squash: f64,
}

/// The colours of the body.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Colours {
    /// The head and the body's fill.
    pub body: Rgb,
    /// What a torso or another mass below the head is painted, in the
    /// front surface drawing; the body colour unless the creature's markings
    /// say otherwise.
    pub torso: Rgb,
    /// The body's and the parts' outline stroke.
    pub outline: Rgb,
    /// The belly patch, where there is one.
    pub belly: Rgb,
}

/// The square a face texture is drawn on, in whole canvas units: the
/// smallest square with whole-unit corners that holds the face box. Where
/// the box is narrower than it is tall the square is centred on it across,
/// and where it is shorter the square is centred on it down, to within half
/// a unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FaceCanvas {
    /// The square's top-left corner.
    pub origin: (i32, i32),
    /// The square's edge.
    pub extent: u32,
}

impl FaceCanvas {
    fn covering(face_box: Bounds) -> Self {
        let (left, top) = (face_box.left.floor(), face_box.top.floor());
        let (right, bottom) = (face_box.right.ceil(), face_box.bottom.ceil());
        let (width, height) = ((right - left) as i32, (bottom - top) as i32);
        let extent = width.max(height).max(1);
        FaceCanvas {
            origin: (
                left as i32 - (extent - width) / 2,
                top as i32 - (extent - height) / 2,
            ),
            extent: extent as u32,
        }
    }

    /// The bounds of the square in canvas units.
    pub fn bounds(&self) -> Bounds {
        let (x, y) = (f64::from(self.origin.0), f64::from(self.origin.1));
        let extent = f64::from(self.extent);
        Bounds {
            left: x,
            top: y,
            right: x + extent,
            bottom: y + extent,
        }
    }

    /// `tree`, a drawing on the whole canvas such as [`Layout::face_layer`],
    /// moved onto this square: its primitives and their masks are shifted by
    /// the square's origin, and the tree's canvas is the square's edge.
    /// Rastering the result shows only the square.
    pub fn place(&self, tree: &RenderTree) -> RenderTree {
        let mut primitives = tree.primitives.clone();
        let shift = TransformOp::Translate {
            tx: -i64::from(self.origin.0) * UNIT as i64,
            ty: -i64::from(self.origin.1) * UNIT as i64,
        };
        prepend_transform(&mut primitives, &[shift]);
        RenderTree {
            canvas: self.extent,
            background: tree.background,
            pixel_grid: None,
            primitives,
        }
    }
}

/// The position of `mood` in the moods' table.
fn mood_index(mood: Mood) -> usize {
    MOODS
        .iter()
        .position(|&m| m == mood)
        .expect("every mood is in the table")
}

/// One decoded creature as a version draws it. See the module
/// documentation.
#[derive(Clone)]
pub struct Layout {
    built: Arc<Built>,
    version: Version,
    scheme: Scheme,
    shift: f64,
    outline: BodyOutline,
    skin: Vec<(f64, f64)>,
    tufts: Vec<CoatTuft>,
    outline_width: f64,
    masses: Vec<Mass>,
    trunk: usize,
    parts: Vec<AnatomyPart>,
    stalk_eyes: Vec<StalkEye>,
    bend: Option<Bend>,
    face_box: Option<Bounds>,
    face_canvas: Option<FaceCanvas>,
    colours: Colours,
    ground_y: f64,
    postures: [Posture; 7],
    temper: Temper,
}

impl fmt::Debug for Layout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Layout")
            .field("version", &self.version)
            .field("scheme", &self.scheme)
            .field("plan", &self.plan())
            .field("shift", &self.shift)
            .field("masses", &self.masses.len())
            .field("parts", &self.parts.len())
            .field("stalk_eyes", &self.stalk_eyes.len())
            .field("face_canvas", &self.face_canvas)
            .field("lopsided", &self.bend.is_some())
            .finish_non_exhaustive()
    }
}

impl Layout {
    /// The layout of the creature `bytes` decodes to at `version`, in the
    /// colours that version draws it in: version 1 in today's colours,
    /// later versions in the scheme bit 0 of byte 16,002 picks.
    pub fn from_genome(bytes: &[u8; GENOME_LEN], version: Version) -> Self {
        let scheme = match version {
            Version::V1 => Scheme::Today,
            Version::V2 | Version::V3 | Version::V4 => Scheme::of_genome(bytes),
        };
        Self::of(crate::built(bytes, version), scheme)
    }

    fn of(c: Built, scheme: Scheme) -> Self {
        let shift_q = outer_shift(&c);
        let at_x = |x: f64| (q1(x) + shift_q) as f64 / UNIT;
        let at_y = |y: f64| q1(y) as f64 / UNIT;
        let at = |p: [f64; 2]| (at_x(p[0]), at_y(p[1]));
        let pal = &c.p;
        let ow = c.ow;

        let (start, segs) = match &c.even {
            Some(even) => (even.body_start, &even.body_segs),
            None => (c.body_start, &c.body_segs),
        };
        let outline = BodyOutline {
            start: at(start),
            steps: segs
                .iter()
                .map(|seg| match *seg {
                    Seg::L(p) => OutlineStep::Line(at(p)),
                    Seg::C(c1, c2, p) => OutlineStep::Cubic(at(c1), at(c2), at(p)),
                })
                .collect(),
        };

        // The bare skin: its right half, then the mirror image back up, of
        // the rounded points so that both are the same.
        let mut skin: Vec<(f64, f64)> = c.skin.iter().map(|&p| at(p)).collect();
        let axis = at_x(120.0);
        for k in (1..c.skin.len().max(1) - 1).rev() {
            skin.push((2.0 * axis - skin[k].0, skin[k].1));
        }
        let tufts = c
            .tufts
            .iter()
            .map(|tuft| CoatTuft {
                kind: tuft.kind,
                edge: tuft.edge.iter().map(|&p| at(p)).collect(),
                tip: at(tuft.tip),
            })
            .collect();

        // The masses, mapped from model space to the canvas and shifted.
        let shift = shift_q as f64 / UNIT;
        let frame =
            |x: f64, y: f64, flip: f64| (120.0 + flip * x * c.s + shift, 120.0 + (y - c.my) * c.s);
        let mut masses = Vec::new();
        for (sh, &kind) in c.b.shapes.iter().zip(&c.b.mass_kinds) {
            let mid = (sh.bx[0] + sh.bx[2]) / 2.0;
            let copies: &[f64] = if sh.pair { &[1.0, -1.0] } else { &[1.0] };
            for &flip in copies {
                let shape = match &sh.sdf {
                    Sdf::Poly(pts) => {
                        MassShape::Polygon(pts.iter().map(|q| frame(q[0], q[1], flip)).collect())
                    }
                    &Sdf::Circle { cx, cy, r } => MassShape::Disc {
                        centre: frame(cx, cy, flip),
                        radius: r * c.s,
                    },
                    &Sdf::Capsule {
                        ax,
                        ay,
                        ex,
                        ey,
                        ra,
                        rb,
                        ..
                    } => MassShape::Capsule {
                        from: frame(ax, ay, flip),
                        to: frame(ax + ex, ay + ey, flip),
                        from_radius: ra * c.s,
                        to_radius: rb * c.s,
                    },
                };
                masses.push(Mass {
                    kind,
                    side: if sh.pair {
                        Side::of(flip * mid)
                    } else {
                        Side::Centre
                    },
                    shape,
                });
            }
        }
        // The largest mass is the trunk; the first of equals wins.
        let mut trunk = 0;
        let mut largest = f64::NEG_INFINITY;
        for (i, mass) in masses.iter().enumerate() {
            let area = mass.area();
            if area > largest {
                largest = area;
                trunk = i;
            }
        }

        // Parts built together as a mirrored pair sit next to each other,
        // named alike but for a last "-r" or "-l".
        let stem = |name: &str| -> Option<String> {
            name.strip_suffix("-r")
                .or_else(|| name.strip_suffix("-l"))
                .map(str::to_owned)
        };
        let mut pairs = Vec::with_capacity(c.parts.len());
        // The group of the part before, while it waits for its twin.
        let mut waiting: Option<(usize, String)> = None;
        let mut groups = 0;
        for part in &c.parts {
            let own = stem(&part.name);
            match (waiting.take(), own) {
                (Some((group, twin)), Some(own)) if twin == own => pairs.push(group),
                (_, own) => {
                    pairs.push(groups);
                    waiting = own.map(|own| (groups, own));
                    groups += 1;
                }
            }
        }

        let bend = match (&c.lopsided, &c.even) {
            (Some(form), Some(even)) => Some(Bend::new(&c, form, even, shift)),
            _ => None,
        };
        // The parts of a lopsided creature before its bend, drawn in the
        // order and the colours settled on the bent ones.
        let even_parts: Option<Vec<Part>> = c.even.as_ref().map(|even| {
            let settled = |(part, bent): (&Part, &Part)| {
                let mut part = on_canvas(&c, part, 0.0);
                for (layer, bent) in part.layers.iter_mut().zip(&bent.layers) {
                    layer.fill = bent.fill;
                }
                part
            };
            even.parts.iter().zip(&c.parts).map(settled).collect()
        });
        let even_part = |i: usize| even_parts.as_ref().map_or(&c.parts[i], |parts| &parts[i]);

        let stalk_eyes: Vec<StalkEye> = c
            .face
            .eyes
            .iter()
            .filter_map(|e| {
                let name = e.part.as_ref()?;
                let part = c.parts.iter().position(|p| &p.name == name)?;
                let even = even_parts.as_ref().and_then(|parts| parts[part].eye);
                Some(StalkEye {
                    part,
                    side: Side::of(c.parts[part].side),
                    centre: even.map_or((e.x + shift, e.y), |e| (e.x + shift, e.y)),
                    drawn: (e.x + shift, e.y),
                    radius: e.r,
                })
            })
            .collect();

        let parts = c
            .parts
            .iter()
            .enumerate()
            .map(|(i, part)| {
                let shapes = part_shapes(even_part(i), pal, ow, &at);
                let fill = shapes
                    .iter()
                    .find(|s| s.base && s.fill.is_some())
                    .or_else(|| shapes.iter().find(|s| s.fill.is_some()))
                    .and_then(|s| s.fill);
                let mut turns = [0.0; 7];
                for (turn, mood) in turns.iter_mut().zip(MOODS) {
                    let sp = spec_at(mood, c.version);
                    let way = way_for(part);
                    let deg = mood_turn(part, sp.droop, &c.temper, way) * 180.0 / PI;
                    // The drawing leaves a turn this small out.
                    if deg.abs() > 0.05 {
                        *turn = deg;
                    }
                }
                AnatomyPart {
                    name: part.name.clone(),
                    kind: part.kind,
                    side: Side::of(part.side),
                    pair: pairs[i],
                    order: if part.back {
                        DrawOrder::Back
                    } else if part.front {
                        DrawOrder::Front
                    } else if part.over {
                        DrawOrder::Over
                    } else {
                        DrawOrder::Behind
                    },
                    shapes,
                    fill,
                    root: at(even_part(i).root),
                    stalk_eye: stalk_eyes.iter().position(|e| e.part == i),
                    turns,
                }
            })
            .collect();

        let postures = MOODS.map(|mood| {
            let sp = spec_at(mood, c.version);
            Posture {
                droop: sp.droop,
                squash: (sp.squash[0], sp.squash[1]),
                lift: sp.lift,
                tilt: sp.tilt,
            }
        });
        let temper = Temper {
            side: c.temper.side,
            tilt: c.temper.tilt,
            droop: c.temper.droop,
            squash: c.temper.squash,
        };
        let colours = Colours {
            body: pal.body,
            torso: pal.torso,
            outline: pal.outline,
            belly: pal.belly,
        };

        let mut layout = Layout {
            version: c.version,
            scheme,
            shift,
            outline,
            skin,
            tufts,
            outline_width: q2(ow) as f64 / UNIT,
            masses,
            trunk,
            parts,
            stalk_eyes,
            bend,
            face_box: None,
            face_canvas: None,
            colours,
            ground_y: at_y(c.ground_y),
            postures,
            temper,
            built: Arc::new(c),
        };
        layout.face_box = layout.measure_face_box();
        layout.face_canvas = layout.face_box.map(FaceCanvas::covering);
        layout
    }

    /// The union of the ink bounds of every face drawing in this colour
    /// scheme: every mood, talking opening and blink state, with the moods
    /// of versions 1 and 2, and of version 3 too in a version 3 layout.
    /// Versions 1 and 2 differ only in one mood's mouth, so their box
    /// depends on the colour scheme alone, and version 1 and version 2 in
    /// today's colours share it. Version 3's box holds version 2's.
    fn measure_face_box(&self) -> Option<Bounds> {
        let version = self.version;
        let versions: &[Version] = match version {
            Version::V1 | Version::V2 => &[Version::V1, Version::V2],
            // Version 4's moods are version 3's.
            Version::V3 | Version::V4 => &[Version::V1, Version::V2, version],
        };
        let mut boxes = Vec::new();
        for mood in MOODS {
            for (index, &version) in versions.iter().enumerate() {
                // A version that draws this mood as an earlier one does
                // adds nothing.
                if versions[..index]
                    .iter()
                    .any(|&earlier| spec_at(mood, earlier) == spec_at(mood, version))
                {
                    continue;
                }
                for opening in 0..=self.talking_steps() {
                    for blinking in [false, true] {
                        let face = self.face_primitives(mood, version, opening, blinking);
                        boxes.extend(face.iter().filter_map(ink_bounds));
                    }
                }
            }
        }
        union(boxes)
    }

    /// The version the layout describes.
    pub fn version(&self) -> Version {
        self.version
    }

    /// The colours the creature is drawn in.
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// The body plan, one of [`PLANS`].
    pub fn plan(&self) -> &'static str {
        PLANS[self.built.b.plan]
    }

    /// How far the drawing shifts the creature to the right as a whole, in
    /// canvas units: its offset written with one decimal when that is more
    /// than 0.05 units, else 0. Every coordinate the layout gives has it
    /// applied already.
    pub fn shift(&self) -> f64 {
        self.shift
    }

    /// The vertical line the body outline is mirror-symmetric about: the
    /// canvas centre, shifted.
    pub fn axis_x(&self) -> f64 {
        f64::from(CANVAS) / 2.0 + self.shift
    }

    /// The line the creature stands on, which a mood's squash and tilt are
    /// taken about.
    pub fn ground_y(&self) -> f64 {
        self.ground_y
    }

    /// How the drawing bends the even creature the layout's shapes describe:
    /// `None` for a creature that is drawn as its own mirror image, as every
    /// one is before version 4.
    pub fn bend(&self) -> Option<&Bend> {
        self.bend.as_ref()
    }

    /// The welded body outline as drawn, before a lopsided creature is bent
    /// ([`Self::bend`]).
    pub fn outline(&self) -> &BodyOutline {
        &self.outline
    }

    /// The skin the coat grows on, as a closed polygon: the body outline
    /// without the tufts, before a lopsided creature is bent. Without a coat
    /// it is the outline.
    pub fn skin(&self) -> &[(f64, f64)] {
        &self.skin
    }

    /// The tufts of the coat on the right half of the outline, from the
    /// crown down. The coat of a lumpy creature has none: its swells are part
    /// of the body, and only [`Self::outline`] has them.
    pub fn tufts(&self) -> &[CoatTuft] {
        &self.tufts
    }

    /// The width of the body's outline stroke, in canvas units.
    pub fn outline_width(&self) -> f64 {
        self.outline_width
    }

    /// The shadow the neutral drawing lays on the ground under the creature.
    pub fn ground_shadow(&self) -> GroundShadow {
        let [x, y, rx, ry] = shadow_ellipse(&self.built, false);
        let written = |v: f64| q1(v) as f64 / UNIT;
        GroundShadow {
            centre: (written(x) + self.shift, written(y)),
            radii: (written(rx), written(ry)),
            colour: self.built.p.shadow,
            opacity: SHADOW_OPACITY,
            soft: false,
        }
    }

    /// The body plan's masses, in the order they were welded, each mass of
    /// a mirrored pair as it was built and then its mirror image. The head
    /// comes first.
    pub fn masses(&self) -> &[Mass] {
        &self.masses
    }

    /// The trunk: the largest of [`Self::masses`] by area, the first of
    /// equals.
    pub fn trunk(&self) -> &Mass {
        &self.masses[self.trunk]
    }

    /// The index of [`Self::trunk`] in [`Self::masses`].
    pub fn trunk_index(&self) -> usize {
        self.trunk
    }

    /// Every part the drawing draws, one for each part it builds, in the
    /// order it builds them.
    pub fn parts(&self) -> &[AnatomyPart] {
        &self.parts
    }

    /// The eyes on stalks, each carried by one of [`Self::parts`]: none, or
    /// the right eye then the left.
    pub fn stalk_eyes(&self) -> &[StalkEye] {
        &self.stalk_eyes
    }

    /// The colours of the body.
    pub fn colours(&self) -> &Colours {
        &self.colours
    }

    /// What `mood` does to the posture.
    pub fn posture(&self, mood: Mood) -> Posture {
        self.postures[mood_index(mood)]
    }

    /// How strongly the creature carries its moods.
    pub fn temper(&self) -> Temper {
        self.temper
    }

    /// The box every face drawing lies in, over every mood of either
    /// version, every talking opening and both blink states in this colour
    /// scheme. It is worked out from the drawing geometry: each primitive's
    /// exact path extremes, grown by its stroke's reach (half the stroke
    /// width, times the miter limit 4 for a miter join). `None` for a
    /// creature whose face draws nothing outside its stalk eyes and skin.
    pub fn face_box(&self) -> Option<Bounds> {
        self.face_box
    }

    /// The square face textures are drawn on, which holds the face box.
    /// `None` without a face box.
    pub fn face_canvas(&self) -> Option<FaceCanvas> {
        self.face_canvas
    }

    /// The upright line the face is drawn about: the axis, or on a lopsided
    /// creature the line its eyes are moved to.
    pub fn face_x(&self) -> f64 {
        self.built.face.p.fx + self.shift
    }

    /// The part of the even creature's skin that the face canvas lies on:
    /// the canvas itself, or on a lopsided creature the box round the places
    /// the bend takes onto it. `None` without a face.
    pub fn face_ground(&self) -> Option<Bounds> {
        /// How many places are taken along the canvas each way.
        const PLACES: u32 = 8;
        let canvas = self.face_canvas?.bounds();
        let Some(bend) = &self.bend else {
            return Some(canvas);
        };
        let along = |a: f64, b: f64, i: u32| a + (b - a) * f64::from(i) / f64::from(PLACES);
        let mut out: Option<Bounds> = None;
        for i in 0..=PLACES {
            for j in 0..=PLACES {
                let x = along(canvas.left, canvas.right, i);
                let y = along(canvas.top, canvas.bottom, j);
                let (x, y) = bend.back((x, y));
                let b = out.get_or_insert(Bounds {
                    left: x,
                    top: y,
                    right: x,
                    bottom: y,
                });
                *b = Bounds {
                    left: b.left.min(x),
                    top: b.top.min(y),
                    right: b.right.max(x),
                    bottom: b.bottom.max(y),
                };
            }
        }
        out
    }

    /// How many talking openings [`Self::face_layer`] draws beyond the
    /// resting mouth: 3, or none when the face draws no mouth.
    pub fn talking_steps(&self) -> u8 {
        if self.built.face.p.mouth_fits {
            TALK_STEPS
        } else {
            0
        }
    }

    /// The face group as a drawing on the whole canvas: the nose, mouth,
    /// eyes, lids, brows, whiskers and tear, in the order the 2D drawing
    /// draws them, unclipped. The paint on the skin round the face is in
    /// [`Self::front_surface`]; the eyes on stalks are in
    /// [`Self::stalk_eye_layer`]; the mood's adjuncts beside the creature
    /// (a sweat drop, sparkles, thought dots, a fume, Zz) are in neither.
    ///
    /// At `opening` 0 the mouth is the mood's own, and an open-eyed face is
    /// exactly the face the 2D drawing shows. Openings 1 to
    /// [`Self::talking_steps`] open the mouth for talking, each more than
    /// the one before; a larger opening returns `None`. `blinking` shuts
    /// every open eye; nothing else changes with the blink.
    pub fn face_layer(&self, mood: Mood, opening: u8, blinking: bool) -> Option<RenderTree> {
        (opening <= self.talking_steps())
            .then(|| canvas_tree(self.face_primitives(mood, self.version, opening, blinking)))
    }

    fn face_primitives(
        &self,
        mood: Mood,
        version: Version,
        opening: u8,
        blinking: bool,
    ) -> Vec<Primitive> {
        let how = FaceDraw {
            version,
            blink: blinking,
            talk: opening,
        };
        let mut face = face_prims_with(&self.built, mood, how);
        with_ops(face_group(&mut face), &outer_ops(&self.built))
    }

    /// The eye on stalk `stalk` (an index into [`Self::stalk_eyes`]) in
    /// `mood` as a drawing on the whole canvas: its eye, lid and brow, and
    /// the tear a sad face sheds there, at rest. `blinking` shuts the eye.
    /// `None` for an index past the last stalk eye.
    pub fn stalk_eye_layer(&self, stalk: usize, mood: Mood, blinking: bool) -> Option<RenderTree> {
        let eye = self.stalk_eyes.get(stalk)?;
        let name = &self.parts[eye.part].name;
        let how = FaceDraw {
            version: self.version,
            blink: blinking,
            talk: 0,
        };
        let face = face_prims_with(&self.built, mood, how);
        let primitives = face
            .stalk
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, primitives)| primitives)
            .unwrap_or_default();
        Some(canvas_tree(with_ops(primitives, &outer_ops(&self.built))))
    }

    /// The paint on the body's skin in `mood`, as a drawing on the whole
    /// canvas with no body fill or outline: the flat paint, the hide pattern
    /// faded out round the face, the belly, the creases, and the paint the
    /// face puts on the skin (eye patches and streaks, the blush, which
    /// glows when happy, freckles, a muzzle or whisker pads, a mole). Each
    /// is clipped to the body outline, in the order the 2D drawing draws
    /// them.
    pub fn front_surface(&self, mood: Mood) -> RenderTree {
        let c = &self.built;
        let face = face_prims_with(c, mood, FaceDraw::resting(c));
        let body = body_shape(c.body_start, &c.body_segs);
        canvas_tree(surface_prims(c, &body, face.skin, &outer_ops(c)))
    }

    /// The hide pattern alone, for the back of the body: the pattern the
    /// front shows, clipped to the body outline but not faded, since the
    /// back has no face. Empty for a creature with no hide pattern.
    pub fn hide_pattern(&self) -> RenderTree {
        let c = &self.built;
        let body = body_shape(c.body_start, &c.body_segs);
        let primitives = with_ops(c.surface.pattern.clone(), &outer_ops(c))
            .into_iter()
            .map(|mut p| {
                p.clip = Some(body.clone());
                p
            })
            .collect();
        canvas_tree(primitives)
    }
}

/// The drawing's sideways shift of the whole creature, in tree units.
fn outer_shift(c: &Built) -> i64 {
    match outer_ops(c).first() {
        Some(TransformOp::Translate { tx, .. }) => *tx,
        _ => 0,
    }
}

/// The shapes of `part` as the drawing draws them, `at` mapping a point to
/// the rest coordinates it is drawn at.
fn part_shapes(
    part: &Part,
    pal: &crate::palette::Palette,
    ow: f64,
    at: &dyn Fn([f64; 2]) -> (f64, f64),
) -> Vec<PartShape> {
    let width = |w: f64| q2(w) as f64 / UNIT;
    let points = |pts: &[[f64; 2]]| pts.iter().map(|&p| at(p)).collect::<Vec<_>>();
    let mut shapes = Vec::new();
    for l in &part.layers {
        let fill = (!l.fill.is_empty()).then(|| pal.ink(l.fill));
        let line = l.line.map(|role| pal.ink(role));
        let opacity = l.op.filter(|&o| o < 1.0).map_or(1.0, n2);
        let outline = |w: f64| {
            line.map(|colour| OutlineStroke {
                colour,
                width: width(w),
            })
        };
        let (geometry, fill, outline, opacity) = match &l.shape {
            LShape::Poly(pts) => (Geometry::Polygon(points(pts)), fill, outline(ow), opacity),
            LShape::Set(polys) => (
                Geometry::Polygons(polys.iter().map(|p| points(p)).collect()),
                fill,
                outline(ow * 2.0),
                1.0,
            ),
            LShape::Tube { pts, mw } => {
                let w = max(*mw, 1.6);
                (
                    Geometry::Tube {
                        path: points(pts),
                        half_widths: vec![width(w) / 2.0; pts.len()],
                    },
                    fill,
                    outline(w + 2.0 * ow),
                    1.0,
                )
            }
            LShape::Curve { pts, lw } => {
                // A line with no stroke draws nothing.
                if line.is_none() {
                    continue;
                }
                (Geometry::Line(points(pts)), None, outline(*lw), opacity)
            }
            LShape::Disc { x, y, r } => (
                Geometry::Disc {
                    centre: at([*x, *y]),
                    radius: width(*r),
                },
                fill,
                outline(ow),
                opacity,
            ),
            LShape::Glow { x, y, r } => (
                Geometry::Glow {
                    centre: at([*x, *y]),
                    radius: width(*r),
                },
                fill,
                None,
                1.0,
            ),
        };
        let polygons = match &geometry {
            Geometry::Polygon(_) => 1,
            Geometry::Polygons(rings) => rings.len(),
            _ => 0,
        };
        let run = |i| l.runs.get(i).copied().unwrap_or(Run::Free);
        shapes.push(PartShape {
            piece: l.cls,
            geometry,
            runs: (0..polygons).map(run).collect(),
            fill,
            outline,
            opacity,
            base: l.base,
        });
    }
    shapes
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
