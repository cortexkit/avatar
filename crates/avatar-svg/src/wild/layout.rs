//! A read-only description of one decoded Wild creature as a version of the
//! generator draws it, for building the same creature in 3D.
//!
//! [`Layout`] gives everything a 3D builder needs to know about the 2D
//! drawing without re-deriving any of it: the body outline, the limbs, the
//! face's placement and the region its drawings cover, the belly, blush and
//! hide pattern, and the colours. It also draws, as render trees, the parts
//! a 3D creature wears as textures: the face for every mood, talking
//! opening and blink, the marks on the front, and the hide on the back.
//!
//! Every value is computed by the same code [`super::draw_full`] draws with,
//! so a layout always describes the drawn creature. Coordinates are on the
//! 240-unit canvas the creature is drawn on, y down; the creature is drawn
//! about the canvas centre, and its shapes are mirror-symmetric about the
//! vertical line through it ([`AXIS_X`]).
//!
//! Some version 6 creatures are lopsided. Such a creature is built even
//! first and then bent as a whole, and its layout has the two apart: the
//! shapes a body is built from (outline, trunk, limbs, belly and hide cells)
//! are those of the even creature, and [`Layout::bend`] says where the
//! drawing has each point of it. The face, the blush and every drawing the
//! layout makes are the bent creature's, as the 2D shows them.
//!
//! Versions 1 and 2 have no layout: they can draw a lopsided body and a
//! face off the axis with no even creature behind them, which a symmetric
//! 3D body cannot wear.

use std::fmt;

use super::{
    belly, belly_and_blush, blush_ellipses, body_mask, bounds, creature_colors, face,
    face_fade_mask, face_features, face_placement, ground_shadow_ellipse, grow, hide_cells,
    hide_primitives, limb_fill, mood, palette, render, ring_r_at, shape as wild, Creature,
    FaceInputs, FacePlacement, FaceStyle, Generation, Scene, BLUSH_OPACITY, GENOME_LEN,
    GROUND_SHADOW, OUTLINE_WIDTH,
};
use crate::tree::COORDS_PER_CANVAS_UNIT;
use crate::{FillRule, Mood, Primitive, RenderTree, Rgb, TransformOp};

mod grown;
pub use grown::Bend;

/// The edge of the square canvas every Wild creature is drawn on, in canvas
/// units.
pub const CANVAS: u32 = 240;

/// The canvas x every creature is drawn centred on, and the vertical line
/// the shapes of a layout are mirror-symmetric about.
pub const AXIS_X: f64 = 120.0;

/// The canvas y every creature is drawn centred on.
const CENTRE_Y: f64 = 120.0;

/// Why a creature has no layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LayoutError {
    /// The generation draws creatures that a layout cannot describe:
    /// versions 1 and 2.
    UnsupportedGeneration(Generation),
}

impl fmt::Display for LayoutError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedGeneration(generation) => write!(
                formatter,
                "wild generation {generation:?} has no layout; versions 3 and later do"
            ),
        }
    }
}

impl std::error::Error for LayoutError {}

/// An axis-aligned box in canvas units, y down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// A colour and the opacity it is drawn at: the drawing's own opacity times
/// the colour's alpha, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fill {
    pub color: Rgb,
    pub opacity: f64,
}

impl Fill {
    /// The fill a CSS colour `value` drawn at `opacity` paints.
    fn css(value: &str, opacity: f64) -> Self {
        let (color, alpha) = render::css_color(value);
        Fill {
            color,
            opacity: opacity * alpha,
        }
    }
}

/// The shadow a creature's neutral drawing lays on the ground: a level
/// ellipse of one colour, in canvas units. The other creature types'
/// layouts hand theirs out in this form too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundShadow {
    /// The ellipse's middle.
    pub centre: (f64, f64),
    /// Its radii across and down.
    pub radii: (f64, f64),
    /// Its colour.
    pub colour: Rgb,
    /// Its opacity: everywhere, or at its middle when it is `soft`.
    pub opacity: f64,
    /// Whether its opacity falls from the middle to nothing at the rim, in
    /// proportion to the share of the radius, instead of ending at a hard
    /// edge.
    pub soft: bool,
}

/// How a creature's body and limbs make up its silhouette, as drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Topology {
    /// The body ring alone. Either the genome has no limbs, or its limbs
    /// were to be welded on and the trace found no silhouette to mirror,
    /// so none is drawn.
    Bare,
    /// The limbs are welded into one traced silhouette with the body. The
    /// body outline is that silhouette.
    Welded,
    /// Each limb is a shape of its own, drawn behind the body in the body
    /// colour or a tone of it.
    Layered,
    /// Each limb is a shape of its own, drawn behind the body in the part
    /// accent colour.
    LayeredAccent,
}

/// Which side of the creature a limb is on, as the viewer sees it: right is
/// toward larger canvas x.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// One limb: a layered limb, or a welded limb whose root lies inside the
/// body outline, drawn or not.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Limb {
    /// The limb pair it belongs to: its index in the genome's limb list.
    pub pair: usize,
    /// Each pair is drawn as the decoded limb and its mirror image; of the
    /// two, the one whose tip is farther right is [`Side::Right`]. When the
    /// tips coincide the decoded limb is the right one.
    pub side: Side,
    /// Points along the limb's middle, from the root, which lies inside the
    /// body, to the tip. Fifteen, but for a layered limb of version 6, which
    /// has more, may start just beside the body, and ends at the very end of
    /// its tip.
    pub spine: Vec<(f64, f64)>,
    /// The limb's half-width at each spine point. The drawn capsule is the
    /// spine offset either side by these, closed by one point beyond the tip
    /// along the last spine step, at the tip's half-width. A layered limb of
    /// version 6 has its whole tip in its spine, so its last half-width is
    /// 0 and nothing lies beyond it.
    pub half_widths: Vec<f64>,
    /// Where the drawn root reaches back to, behind the spine's first point,
    /// and the half-width there: only on a layered limb of version 6. It lies
    /// inside the body but for a limb that starts beside a part too thin to
    /// hold it, and the way to it may turn sharply from the limb's own.
    pub root: Option<((f64, f64), f64)>,
    /// The two prongs of a forked tip, only on a layered limb of version 6.
    /// The spine of such a limb ends in the notch between them.
    pub prongs: Vec<Prong>,
    /// The capsule's closed outline as drawn: for a layered limb its own
    /// shape, for a welded one the shape that was welded on. A welded limb
    /// of version 6 has none: its skin is only ever part of the body's.
    pub outline: Vec<(f64, f64)>,
    /// The limb's fill; a welded limb is part of the body and has the body's.
    pub fill: Fill,
    /// Whether the limb is welded into the body outline rather than drawn
    /// as a shape of its own.
    pub welded: bool,
    /// How many spine points, counted from the root, lie inside the body
    /// outline (non-zero rule) before the first that does not. A layered
    /// limb is drawn as a shape of its own, so all of its points count.
    pub spine_inside: usize,
    /// Whether the limb is drawn. A layered limb always is. A welded limb
    /// is when its first [`WELDED_DRAWN_POINTS`] spine points all lie inside
    /// the outline, three quarters of its length. Its tip need not: the
    /// trace that welds limbs on samples a grid about 1.5 units across and
    /// then smooths the silhouette, which shaves pointed tips. On probe
    /// genomes 0 to 1999 about a third of welded limbs have their spine tip
    /// outside the outline, nearly all of them plainly drawn. A limb the
    /// trace left out, because it came loose from the body, leaves the
    /// outline near its root.
    pub drawn: bool,
}

/// One prong of a forked limb.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Prong {
    /// Points along the prong's middle, from inside the limb to its end.
    pub spine: Vec<(f64, f64)>,
    /// The half-width at each of them, 0 at the last.
    pub half_widths: Vec<f64>,
}

/// How many leading spine points of a welded limb, of the fifteen from root
/// to tip, must lie inside the body outline for the limb to count as drawn.
pub const WELDED_DRAWN_POINTS: usize = 12;

/// The square a face texture is drawn on, in whole canvas units: centred on
/// [`AXIS_X`], or on a lopsided creature on the whole unit nearest to the
/// middle of its face, its top at the face box's top rounded down, and its
/// edge the smallest even number of units that reaches the face box's left,
/// right and bottom. An even edge keeps the left edge on a whole unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceCanvas {
    /// The square's top-left corner.
    pub origin: (i32, i32),
    /// The square's edge.
    pub extent: u32,
}

impl FaceCanvas {
    /// The square about the whole canvas x `middle` that covers `face_box`.
    fn covering(face_box: Bounds, middle: f64) -> Self {
        let top = face_box.top.floor();
        let reach = (2.0 * (middle - face_box.left))
            .max(2.0 * (face_box.right - middle))
            .max(face_box.bottom - top);
        let extent = (2.0 * (reach / 2.0).ceil()).max(2.0);
        FaceCanvas {
            origin: ((middle - extent / 2.0) as i32, top as i32),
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

    /// `tree`, a drawing on the whole canvas such as [`Layout::face_layer`]
    /// or [`Layout::body_mask`], moved onto this square: its primitives and
    /// their masks are shifted by the square's origin, and the tree's canvas
    /// is the square's edge. Rastering the result shows only the square.
    pub fn place(&self, tree: &RenderTree) -> RenderTree {
        let mut primitives = tree.primitives.clone();
        let shift = TransformOp::Translate {
            tx: -i64::from(self.origin.0) * COORDS_PER_CANVAS_UNIT,
            ty: -i64::from(self.origin.1) * COORDS_PER_CANVAS_UNIT,
        };
        render::prepend_transform(&mut primitives, &[shift]);
        RenderTree {
            canvas: self.extent,
            background: tree.background,
            pixel_grid: None,
            primitives,
        }
    }
}

/// The belly patch: a shape following the body's own width profile below
/// the face, drawn clipped to the body.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Belly {
    pub outline: Vec<(f64, f64)>,
    pub fill: Fill,
}

/// One blush ellipse beside the face, drawn clipped to the body.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Blush {
    pub centre: (f64, f64),
    /// The radii across and down.
    pub radii: (f64, f64),
    /// How far the ellipse is turned about its centre, in degrees,
    /// clockwise: 0 before version 6.
    pub tilt: f64,
    pub fill: Fill,
}

/// One cell of the hide pattern, a Voronoi mottle. A cell is drawn with its
/// corners rounded, shrunk to 0.8 of its size about its centroid, and
/// clipped to the body; on the front it also fades out around the face.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct HideCell {
    pub cell: Vec<(f64, f64)>,
    pub fill: Fill,
}

/// The colours a creature is drawn in, from its palette recipe.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Colours {
    /// The body, and a welded limb.
    pub body: Fill,
    /// The body's and the limbs' outline strokes, and the face's accent
    /// strokes.
    pub outline: Fill,
    /// A layered limb in [`Topology::LayeredAccent`].
    pub part: Fill,
    /// The blush.
    pub blush: Fill,
    /// Line-work: brows, mouth lines and closed eyes.
    pub ink: Fill,
    /// Pupils.
    pub pupil: Fill,
    /// The light disc behind each pupil, on dark bodies only.
    pub sclera: Option<Fill>,
    /// The palette recipe's name.
    pub recipe_name: &'static str,
}

impl Colours {
    fn of(colors: &palette::Colors) -> Self {
        Colours {
            body: Fill::css(&colors.body, 1.0),
            outline: Fill::css(&colors.outline, 1.0),
            part: Fill::css(&colors.part, 1.0),
            blush: Fill::css(&colors.blush, 1.0),
            ink: Fill::css(&colors.ink, 1.0),
            pupil: Fill::css(&colors.pupil, 1.0),
            sclera: colors
                .sclera
                .as_deref()
                .map(|sclera| Fill::css(sclera, 1.0)),
            recipe_name: colors.name,
        }
    }
}

/// One decoded Wild creature as a version of the generator draws it. See
/// the module documentation.
#[derive(Clone, Debug)]
pub struct Layout {
    generation: Generation,
    outline: Vec<(f64, f64)>,
    trunk: Vec<(f64, f64)>,
    topology: Topology,
    limbs: Vec<Limb>,
    eyes: face::EyeKind,
    mouth: face::MouthKind,
    style: FaceStyle,
    placement: Option<FacePlacement>,
    /// The face version 6 grew.
    grown_face: Option<grow::Face>,
    bend: Option<Bend>,
    /// The face's place on the even creature, for a creature that is bent.
    even_placement: Option<FacePlacement>,
    face_box: Option<Bounds>,
    face_canvas: Option<FaceCanvas>,
    belly: Option<Belly>,
    blush: Vec<Blush>,
    hide: Vec<HideCell>,
    colours: Colours,
    palette: palette::Colors,
    recipe: usize,
    hue: f64,
    ground_y: f64,
    body_mask: Vec<Primitive>,
    front_marks: Vec<Primitive>,
    back_hide: Vec<Primitive>,
}

impl Layout {
    /// The layout of the creature `bytes` decodes to, at `generation`, in
    /// the colours that generation draws it in: versions 4 and later decode
    /// in the scheme the genome picks, as [`super::render_tree`] does.
    pub fn from_genome(
        bytes: &[u8; GENOME_LEN],
        generation: Generation,
    ) -> Result<Self, LayoutError> {
        let creature = match generation {
            Generation::V4 | Generation::V5 => {
                super::decode_genome_in(bytes, super::Scheme::of_genome(bytes))
            }
            Generation::V1 | Generation::V2 | Generation::V3 => super::decode_genome(bytes),
            Generation::V6 => grow::decode(bytes),
        };
        Self::new(&creature, generation)
    }

    /// The layout of `c` at `generation`, or an error for a generation
    /// without one: versions 3 and later have a layout, version 4 differs
    /// from version 3 only in the colours `c` was decoded in, and version 5
    /// from version 4 only in the Blocked face. Version 6 has the shapes
    /// [`grow::decode`] grew; a creature decoded without them gets version
    /// 5's, which is also what the 2D draws for it.
    pub fn new(c: &Creature, generation: Generation) -> Result<Self, LayoutError> {
        Self::build(c, generation, true)
    }

    /// The layout `c` would have at `generation` if the face search had
    /// found no room for a face: the same body, limbs and colours, with no
    /// face, belly or blush, and a hide pattern that does not fade around a
    /// face. Version 3 finds room for a face on almost every creature:
    /// every probe genome from 0 to 1999 has one, and only two of the next
    /// 28,000 do not. This lets faceless behaviour be tested on any genome.
    pub fn new_without_face(c: &Creature, generation: Generation) -> Result<Self, LayoutError> {
        Self::build(c, generation, false)
    }

    fn build(c: &Creature, generation: Generation, with_face: bool) -> Result<Self, LayoutError> {
        match (generation, &c.grown) {
            (Generation::V1 | Generation::V2, _) => {
                return Err(LayoutError::UnsupportedGeneration(generation))
            }
            (Generation::V6, Some(grown)) => return Ok(grown::layout(c, grown, with_face)),
            _ => {}
        }
        let cx = AXIS_X;
        let colors = creature_colors(c);
        let scene = Scene::new(c, cx, CENTRE_Y, generation);
        let outline = scene.outline.clone();
        let bbox = wild::bbox(&outline);
        let trunk = scene.raw.pts.iter().map(|&p| scene.to_canvas(p)).collect();
        let limbs = drawn_limbs(c, &scene, &colors);
        let topology = if c.exts.is_empty() || scene.merge_failed {
            Topology::Bare
        } else if scene.merged_mode {
            Topology::Welded
        } else if c.topology == 2 {
            Topology::LayeredAccent
        } else {
            Topology::Layered
        };

        let placement = face_placement(
            &outline,
            c.face_style.mouth_w,
            c.face_style.mouth_d,
            cx,
            generation,
        )
        .filter(|_| with_face);
        let body_mask = body_mask(render::polygon(&outline));
        let fade = placement.map(|p| face_fade_mask(p, bbox));
        let cells = hide_cells(c, cx, bbox);
        let mut front_marks = hide_primitives(&cells, &body_mask, fade.as_deref());
        let back_hide = hide_primitives(&cells, &body_mask, None);
        if let Some(p) = placement {
            front_marks.extend(belly_and_blush(c, &colors, p, &outline, cx, &body_mask));
        }
        let belly = placement
            .and_then(|p| belly(c, p, &outline, cx))
            .map(|(outline, fill)| Belly {
                outline,
                fill: Fill::css(&fill, 1.0),
            });
        let blush = placement
            .map(|p| {
                blush_ellipses(p)
                    .map(|(x, y, rx, ry)| Blush {
                        centre: (x, y),
                        radii: (rx, ry),
                        tilt: 0.0,
                        fill: Fill::css(&colors.blush, BLUSH_OPACITY),
                    })
                    .to_vec()
            })
            .unwrap_or_default();
        let hide = cells
            .into_iter()
            .map(|(cell, fill)| HideCell {
                cell,
                fill: Fill::css(&fill, 1.0),
            })
            .collect();

        Ok(Layout {
            generation,
            outline,
            trunk,
            topology,
            limbs,
            eyes: c.eyes,
            mouth: c.mouth,
            style: c.face_style,
            placement,
            grown_face: None,
            bend: None,
            even_placement: None,
            face_box: None,
            face_canvas: None,
            belly,
            blush,
            hide,
            colours: Colours::of(&colors),
            palette: colors,
            recipe: c.recipe,
            hue: c.hue,
            ground_y: bbox.3,
            body_mask,
            front_marks,
            back_hide,
        }
        .measured())
    }

    /// The same layout with its face box and face canvas worked out from the
    /// face it draws.
    fn measured(mut self) -> Self {
        let middle = match (&self.bend, self.placement) {
            (Some(_), Some(p)) => p.fx.round(),
            _ => AXIS_X,
        };
        self.face_box = self.measure_face_box();
        self.face_canvas = self.face_box.map(|b| FaceCanvas::covering(b, middle));
        self
    }

    /// The union of the ink bounds of every face drawing: every mood, every
    /// opening and both blink states. `None` without a face.
    fn measure_face_box(&self) -> Option<Bounds> {
        self.placement?;
        let mut drawings = Vec::new();
        for mood in mood::ALL {
            for opening in 0..=self.talking_steps() {
                for blinking in [false, true] {
                    drawings.extend(self.face_primitives(mood, opening, blinking));
                }
            }
        }
        bounds::union(drawings.iter().filter_map(bounds::ink_bounds))
    }

    /// The generation the layout describes.
    pub fn generation(&self) -> Generation {
        self.generation
    }

    /// The body outline: a closed polygon, filled under
    /// [`Self::fill_rule`]. For [`Topology::Welded`] it is the traced
    /// silhouette of the body and its welded limbs. It is drawn as it is
    /// here, or where [`Self::bend`] takes it.
    pub fn outline(&self) -> &[(f64, f64)] {
        &self.outline
    }

    /// The rule the body outline is filled by: non-zero winding. A body
    /// outline can cross itself, and where it winds to zero it leaves a
    /// hole.
    pub fn fill_rule(&self) -> FillRule {
        FillRule::NonZero
    }

    /// Whether `point` is inside the body outline under [`Self::fill_rule`].
    pub fn contains(&self, point: (f64, f64)) -> bool {
        winding(&self.outline, point) != 0
    }

    /// The body ring before any limb is welded on: the trunk. It is the
    /// outline itself unless the topology is [`Topology::Welded`].
    pub fn trunk(&self) -> &[(f64, f64)] {
        &self.trunk
    }

    /// How the drawing bends the even creature the layout's shapes describe,
    /// or `None` for a creature drawn as it is laid out. The outline, the
    /// trunk, the limbs, the belly and the hide cells are drawn where the
    /// bend takes their points.
    pub fn bend(&self) -> Option<&Bend> {
        self.bend.as_ref()
    }

    /// How the body and limbs make up the silhouette, as drawn.
    pub fn topology(&self) -> Topology {
        self.topology
    }

    /// The vertical line the creature is mirror-symmetric about.
    pub fn axis_x(&self) -> f64 {
        AXIS_X
    }

    /// Every limb copy the drawing contains or began from, pair by pair,
    /// each pair's decoded limb before its mirror image: each layered limb,
    /// and each welded limb whose root lies inside the body outline, drawn
    /// or not ([`Limb::drawn`]). None when a weld drew the bare trunk.
    pub fn limbs(&self) -> &[Limb] {
        &self.limbs
    }

    /// The limbs that are drawn ([`Limb::drawn`]), in [`Self::limbs`] order.
    pub fn drawn_limbs(&self) -> impl Iterator<Item = &Limb> {
        self.limbs.iter().filter(|limb| limb.drawn)
    }

    /// Where the face is placed, or `None` for a creature with no room for
    /// one: it is drawn with no eyes, brows, mouth, belly or blush.
    pub fn placement(&self) -> Option<FacePlacement> {
        self.placement
    }

    /// The creature's eye kind.
    pub fn eyes(&self) -> face::EyeKind {
        self.eyes
    }

    /// The creature's own mouth kind; some moods draw another in its place.
    pub fn mouth(&self) -> face::MouthKind {
        self.mouth
    }

    /// The creature's face proportions.
    pub fn face_style(&self) -> FaceStyle {
        self.style
    }

    /// The box every face drawing lies in, over all moods, talking openings
    /// and blink states, worked out from the drawing geometry rather than
    /// rastered: each primitive's exact path extremes after its transform,
    /// grown by its stroke's reach (half the stroke width, times the miter
    /// limit 4 for a miter join). The body clip is ignored, so the box can
    /// reach past the body. `None` without a face.
    pub fn face_box(&self) -> Option<Bounds> {
        self.face_box
    }

    /// The stretch of the body, as [`Self::outline`] has it, that the face
    /// lies on. It is the face box, but on a creature with a bend, whose face
    /// slides sideways with the body and not quite as far as the skin under
    /// it: there it is the box before and after the slide, and as wide on
    /// either side of the axis. `None` without a face.
    pub fn face_band(&self) -> Option<Bounds> {
        let drawn = self.face_box?;
        let (Some(even), Some(p)) = (self.even_placement, self.placement) else {
            return Some(drawn);
        };
        let (dx, dy) = (even.fx - p.fx, even.eye_y - p.eye_y);
        let half = [drawn.right, drawn.right + dx]
            .map(|x| x - AXIS_X)
            .into_iter()
            .chain([drawn.left, drawn.left + dx].map(|x| AXIS_X - x))
            .fold(0.0, f64::max);
        Some(Bounds {
            left: AXIS_X - half,
            top: drawn.top.min(drawn.top + dy),
            right: AXIS_X + half,
            bottom: drawn.bottom.max(drawn.bottom + dy),
        })
    }

    /// The square face textures are drawn on, which covers the face box.
    /// `None` without a face.
    pub fn face_canvas(&self) -> Option<FaceCanvas> {
        self.face_canvas
    }

    /// The belly patch, or `None` without a face or when the patch is too
    /// small to draw.
    pub fn belly(&self) -> Option<&Belly> {
        self.belly.as_ref()
    }

    /// The two blush ellipses, left then right; none without a face.
    pub fn blush(&self) -> &[Blush] {
        &self.blush
    }

    /// The hide pattern's cells, in drawing order; none when the creature
    /// has no hide pattern.
    pub fn hide(&self) -> &[HideCell] {
        &self.hide
    }

    /// The colours the creature is drawn in.
    pub fn colours(&self) -> &Colours {
        &self.colours
    }

    /// The palette recipe the colours come from, by index.
    pub fn recipe(&self) -> usize {
        self.recipe
    }

    /// The hue the palette recipe is applied at, in degrees.
    pub fn hue(&self) -> f64 {
        self.hue
    }

    /// The line the 2D creature stands on: the lowest point of its outline.
    /// The 2D drawing centres its ground shadow 4 units below it.
    pub fn ground_y(&self) -> f64 {
        self.ground_y
    }

    /// The width of the stroke round the body and round each layered limb,
    /// in [`Colours::outline`], in canvas units. It is centred on the
    /// outline, so half of it lies outside.
    pub fn outline_width(&self) -> f64 {
        OUTLINE_WIDTH
    }

    /// The box round the body as drawn, on a creature with a bend where the
    /// bend takes it: left, top, right and bottom.
    fn drawn_box(&self) -> (f64, f64, f64, f64) {
        match &self.bend {
            Some(bend) => {
                let bent: Vec<(f64, f64)> = self.outline.iter().map(|p| bend.at(*p)).collect();
                wild::bbox(&bent)
            }
            None => wild::bbox(&self.outline),
        }
    }

    /// The lowest point of the body as drawn: [`Self::ground_y`], but a
    /// little above it where a bend makes the whole creature smaller.
    pub fn feet_y(&self) -> f64 {
        self.drawn_box().3
    }

    /// The shadow the drawing lays on the ground under the creature.
    pub fn ground_shadow(&self) -> GroundShadow {
        let drawn = self.drawn_box();
        // A lopsided creature's shadow lies under its body's middle.
        let middle = match self.bend {
            Some(_) => (drawn.0 + drawn.2) / 2.0,
            None => AXIS_X,
        };
        let [x, y, rx, ry] = ground_shadow_ellipse(middle, drawn);
        let (colour, opacity) = render::css_color(GROUND_SHADOW);
        GroundShadow {
            centre: (x, y),
            radii: (rx, ry),
            colour,
            opacity,
            soft: false,
        }
    }

    /// How many talking openings [`Self::face_layer`] draws beyond the
    /// resting mouth: [`face::TALK_STEPS`], or none when the creature draws
    /// no mouth (no face, or a face whose mouth did not fit the body).
    pub fn talking_steps(&self) -> u8 {
        if self.placement.is_some_and(|p| p.mouth_fits) {
            face::TALK_STEPS
        } else {
            0
        }
    }

    /// The face as a drawing on the whole canvas: the eyes, the mood's lids,
    /// squints and brows, and the mouth, each clipped to the body as the 2D
    /// drawing clips them. Belly, blush and the mood's adjuncts drawn
    /// outside the body (the sleepy Zz, the working sweat bead) are left
    /// out.
    ///
    /// At `opening` 0 the mouth is the mood's own, and an open-eyed face is
    /// exactly the face the 2D drawing shows. Openings 1 to
    /// [`Self::talking_steps`] open the mouth for talking
    /// ([`face::talking_mouth`]); a larger opening returns `None`.
    /// `blinking` shuts every open eye ([`face::shut_eyes`]); nothing else
    /// changes with the blink. Without a face the drawing is empty.
    pub fn face_layer(&self, mood: Mood, opening: u8, blinking: bool) -> Option<RenderTree> {
        (opening <= self.talking_steps())
            .then(|| canvas_tree(self.face_primitives(mood, opening, blinking)))
    }

    fn face_primitives(&self, mood: Mood, opening: u8, blinking: bool) -> Vec<Primitive> {
        let Some(placement) = self.placement else {
            return Vec::new();
        };
        let inputs = FaceInputs {
            eyes: self.eyes,
            mouth: self.mouth,
            style: self.style,
            colors: &self.palette,
            placement,
            generation: self.generation,
            body_mask: &self.body_mask,
            grown: self.grown_face.as_ref(),
        };
        face_features(&inputs, mood, opening, blinking)
    }

    /// The marks on the front of the body as the 2D drawing draws them, with
    /// no body fill or outline: the hide pattern, faded out around the face,
    /// then the belly and the blush.
    pub fn front_marks(&self) -> RenderTree {
        canvas_tree(self.front_marks.clone())
    }

    /// The hide pattern alone, for the back of the body: the cells the front
    /// shows, clipped to the body but not faded, since the back has no face.
    pub fn back_hide(&self) -> RenderTree {
        canvas_tree(self.back_hide.clone())
    }

    /// The body outline as drawn, filled in opaque white: the region every face and
    /// mark drawing is clipped to.
    pub fn body_mask(&self) -> RenderTree {
        canvas_tree(self.body_mask.clone())
    }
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

/// Every limb copy `draw_full` draws or welds for `c`, with its spine and
/// fill: see [`Layout::limbs`].
fn drawn_limbs(c: &Creature, scene: &Scene, colors: &palette::Colors) -> Vec<Limb> {
    if scene.merge_failed {
        return Vec::new();
    }
    let mut limbs = Vec::new();
    for (pair, e) in c.exts.iter().enumerate() {
        let spine = wild::extremity_spine(
            e,
            ring_r_at(&scene.raw, scene.mean_r, e),
            scene.mean_r,
            false,
        );
        let half_widths: Vec<f64> = spine
            .half_widths
            .iter()
            .map(|w| w * scene.scale())
            .collect();
        // draw_full draws each pair as the decoded capsule and its mirror
        // image about the ring's vertical axis.
        let copies = [
            spine.spine.clone(),
            spine.spine.iter().map(|p| (-p.0, p.1)).collect(),
        ]
        .map(|points: Vec<(f64, f64)>| -> Vec<(f64, f64)> {
            points.iter().map(|&p| scene.to_canvas(p)).collect()
        });
        let tip_x = |points: &[(f64, f64)]| points[points.len() - 1].0;
        let decoded_side = if tip_x(&copies[0]) >= tip_x(&copies[1]) {
            [Side::Right, Side::Left]
        } else {
            [Side::Left, Side::Right]
        };
        let fill = if scene.merged_mode {
            Fill::css(&colors.body, 1.0)
        } else {
            Fill::css(&limb_fill(c, colors, pair), 1.0)
        };
        for (copy, (spine, side)) in copies.into_iter().zip(decoded_side).enumerate() {
            let spine_inside = if scene.merged_mode {
                spine
                    .iter()
                    .take_while(|&&point| winding(&scene.outline, point) != 0)
                    .count()
            } else {
                spine.len()
            };
            if spine_inside == 0 {
                continue;
            }
            let outline = scene.ext_outlines[2 * pair + copy]
                .1
                .iter()
                .map(|&p| scene.to_canvas(p))
                .collect();
            limbs.push(Limb {
                pair,
                side,
                spine,
                half_widths: half_widths.clone(),
                outline,
                fill,
                root: None,
                prongs: Vec::new(),
                welded: scene.merged_mode,
                drawn: !scene.merged_mode || spine_inside >= WELDED_DRAWN_POINTS,
                spine_inside,
            });
        }
    }
    limbs
}

/// The winding number of the closed polygon `outline` about `(x, y)`,
/// counted as [`super::merge::Poly::sdf`] counts it, so that it is non-zero
/// exactly where the outline's non-zero fill paints.
fn winding(outline: &[(f64, f64)], (x, y): (f64, f64)) -> i32 {
    let n = outline.len();
    let mut winding = 0;
    for i in 0..n {
        let (x1, y1) = outline[i];
        let (x2, y2) = outline[(i + 1) % n];
        let cross = (x2 - x1) * (y - y1) - (y2 - y1) * (x - x1);
        if y1 <= y && y2 > y && cross > 0.0 {
            winding += 1;
        } else if y2 <= y && y1 > y && cross < 0.0 {
            winding -= 1;
        }
    }
    winding
}
