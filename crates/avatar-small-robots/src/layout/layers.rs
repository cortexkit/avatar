//! Standalone drawings and their projection onto the original drawing frame.

use avatar_svg::{Primitive, RenderTree, Transform, TransformOp};

use crate::body::{chassis_rivets, chassis_skin};
use crate::draw::{Ctx, Out};
use crate::face::{Eye, Tech};
use crate::face_draw::{face, lens_eye};
use crate::geom::box_of;
use crate::grow::panels::Skin;
use crate::hull::Hull;
use crate::kit::P2;
use crate::marks::{chest_draw, draw_head_marks, head_skin};
use crate::parts::{pod_eye, stalk_at};
use crate::robot::Robot;
use crate::{Creature, Mood, FULL_DETAIL_PX, MOODS};

use super::bounds::Bounds;
use super::GRID;

/// Extra room around each layer in pre-fit robot units, before snapping.
pub const LAYER_MARGIN: f64 = 1.0;

/// A layer's bounds in its original pre-fit drawing frame (negative y is up).
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Region {
    /// Top-left corner, snapped outward to the tree's hundredth-unit grid.
    pub origin: [f64; 2],
    /// Width and height before square padding, in robot units.
    pub size: [f64; 2],
    /// Square canvas edge in robot units, rounded up from the longer side.
    pub extent: u32,
    /// Canvas units per pre-fit robot unit on both axes; always one.
    pub scale: f64,
    pub(super) origin_grid: [i64; 2],
}

impl Region {
    fn from_bounds(bounds: Bounds) -> Self {
        let origin_grid = bounds
            .min
            .map(|v| ((v - LAYER_MARGIN) * GRID).floor() as i64);
        let origin = origin_grid.map(|v| v as f64 / GRID);
        let size = std::array::from_fn(|i| bounds.max[i] + LAYER_MARGIN - origin[i]);
        Self {
            origin,
            size,
            extent: size[0].max(size[1]).ceil() as u32,
            scale: 1.0,
            origin_grid,
        }
    }

    /// Whether a point in the original frame is inside the unpadded region.
    pub fn contains(&self, point: [f64; 2]) -> bool {
        (0..2).all(|i| point[i] >= self.origin[i] && point[i] <= self.origin[i] + self.size[i])
    }
}

/// Transparent full-detail drawing and the binding back to its original frame.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Layer {
    /// Tree with its origin at the top left, padded on the right and bottom.
    pub tree: RenderTree,
    /// Binding in pre-fit robot units: head-local for face, stalks and head
    /// marks; upper-body-local for chassis rivets; the chest's own frame
    /// ([`super::ChestLayout::frame`]) for the chest.
    pub region: Region,
}

impl Layer {
    fn new(mut primitives: Vec<Primitive>, region: Region) -> Self {
        let [x, y] = region.origin_grid;
        for primitive in &mut primitives {
            shift(primitive, [-x, -y]);
        }
        Self {
            tree: RenderTree {
                canvas: region.extent,
                background: None,
                pixel_grid: None,
                primitives,
            },
            region,
        }
    }
}

// Prepend in SVG order so local operations run first. The same exact integer
// translation moves the shape, clip and any positioned paint together.
pub(super) fn shift(primitive: &mut Primitive, [tx, ty]: [i64; 2]) {
    if tx == 0 && ty == 0 {
        return;
    }
    let ops = &mut primitive
        .transform
        .get_or_insert_with(|| Transform { ops: Vec::new() })
        .ops;
    if let Some(TransformOp::Translate { tx: x, ty: y }) = ops.first_mut() {
        *x += tx;
        *y += ty;
        if *x == 0 && *y == 0 {
            ops.remove(0);
        }
    } else {
        ops.insert(0, TransformOp::Translate { tx, ty });
    }
    if ops.is_empty() {
        primitive.transform = None;
    }
}

pub(super) fn detail() -> Ctx {
    Ctx::new(f64::from(FULL_DETAIL_PX))
}

fn face_primitives(c: &Robot, mood: Mood, blinking: bool) -> Vec<Primitive> {
    face_primitives_talking(c, mood, blinking, 0.0)
}

/// The face's primitives with the mouth talking, opened by `open`
/// ([`crate::mood::MoodSpec::talking`]); at 0 they are the mood's own.
fn face_primitives_talking(c: &Robot, mood: Mood, blinking: bool, open: f64) -> Vec<Primitive> {
    let mut out = Out::new();
    let m = c.mood(mood).talking(&c.f.mouth, open);
    let m = if blinking { m.blinking() } else { m };
    out.group("rb-face", &[], |out| {
        face(out, &detail(), &c.f, &c.p, &c.head, &m)
    });
    out.prims
}

fn stalk_primitives(c: &Robot, side: f64, mood: Mood, blinking: bool) -> Vec<Primitive> {
    let mut out = Out::new();
    let m = c.mood(mood);
    let (_, [x, y]) = stalk_at(c, side, m);
    let e = Eye {
        x,
        y,
        ..pod_eye(c, side)
    };
    let blink;
    let m = if blinking {
        blink = m.blinking();
        &blink
    } else {
        m
    };
    lens_eye(&mut out, &detail(), &c.f, &c.p, &e, &m.eye_for(side), m);
    out.prims
}

pub(super) fn face_region(c: &Robot) -> Option<Region> {
    mood_region(
        |mood, blinking| face_primitives(c, mood, blinking),
        |_| None,
    )
}

pub(super) fn stalk_region(c: &Robot, side: f64) -> Option<Region> {
    if c.f.tech != Tech::Stalk {
        return None;
    }
    mood_region(
        |mood, blinking| stalk_primitives(c, side, mood, blinking),
        |mood| Some(stalk_at(c, side, c.mood(mood)).1),
    )
}

fn mood_region(
    draw: impl Fn(Mood, bool) -> Vec<Primitive>,
    centre: impl Fn(Mood) -> Option<P2>,
) -> Option<Region> {
    let mut bounds = Bounds::empty();
    for mood in MOODS {
        for blinking in [false, true] {
            bounds.include(Bounds::primitives(&draw(mood, blinking)));
        }
        if let Some(point) = centre(mood) {
            bounds.point(point);
        }
    }
    bounds.nonempty().map(Region::from_bounds)
}

fn marks_layer(out: Out) -> Option<Layer> {
    let region = Region::from_bounds(Bounds::primitives(&out.prims).nonempty()?);
    Some(Layer::new(out.prims, region))
}

/// A layer of a hull's skin. The panels of a grown hull run on past its
/// outline, so a drawing with panels takes the hull's own box, `dy` below
/// where the hull stands; one without takes the box it fills.
fn skin_layer(out: Out, hull: &Hull, dy: f64, panels: bool) -> Option<Layer> {
    if !panels {
        return marks_layer(out);
    }
    let [x0, y0, x1, y1] = box_of(&hull.poly);
    let region = Region::from_bounds(Bounds {
        min: [x0, y0 + dy],
        max: [x1, y1 + dy],
    });
    Some(Layer::new(out.prims, region))
}

impl Creature {
    /// Full-detail face in head-local robot units. With `blinking`, open eyes
    /// use a flat shut stroke; mood-closed eyes keep their own form. On a
    /// stalk robot the face contains the mouth but not the eyes.
    pub fn face_layer(&self, mood: Mood, blinking: bool) -> Option<Layer> {
        let c = &self.robot;
        Some(Layer::new(
            face_primitives(c, mood, blinking),
            face_region(c)?,
        ))
    }

    /// The face layer of [`Self::face_layer`] while the robot talks, with
    /// its mouth opened by `open` from 0 to 1 (clamped) over the mood's own
    /// mouth: at 0 it is exactly the mood's face layer, at 1 the mouth is
    /// fully open. Only the mouth differs from the mood's own face: the
    /// eyes, brows and every other mark are drawn as the mood draws them,
    /// blinking or not, and the layer has the face layer's region. A mouth
    /// form that cannot open (a progress bar, a zigzag, a wave) is drawn
    /// in an open form of its family. A stalk robot's eyes are drawn
    /// with their stalks ([`Self::stalk_eye_layer`]), unchanged.
    pub fn talking_face_layer(&self, mood: Mood, blinking: bool, open: f64) -> Option<Layer> {
        let c = &self.robot;
        Some(Layer::new(
            face_primitives_talking(c, mood, blinking, open),
            face_region(c)?,
        ))
    }

    /// One full-detail stalk eye alone, in head-local robot units: index 0
    /// is left (−x), 1 right (+x). Returns `None` for other indices and for
    /// a face without stalks. `blinking` uses the same rule as [`Self::face_layer`].
    pub fn stalk_eye_layer(&self, index: usize, mood: Mood, blinking: bool) -> Option<Layer> {
        let side = *[-1.0, 1.0].get(index)?;
        let c = &self.robot;
        let region = stalk_region(c, side)?;
        Some(Layer::new(
            stalk_primitives(c, side, mood, blinking),
            region,
        ))
    }

    /// Full-detail head surface marks in head-local robot units, retaining
    /// hull clipping. The lid on a can-shaped hull is geometry, not a mark.
    /// A version 4 head's panels are among its marks; they and their seams
    /// run on past its outline, for the edge of a solid to end.
    pub fn head_marks(&self) -> Option<Layer> {
        self.head_layer(false)
    }

    /// [`Self::head_marks`] with a pod's chest fitting ([`Self::chest_layer`])
    /// drawn over them, for a fitting that is painted straight onto the hull.
    pub fn head_marks_and_chest(&self) -> Option<Layer> {
        self.head_layer(self.robot.body.is_none())
    }

    fn head_layer(&self, chest: bool) -> Option<Layer> {
        let c = &self.robot;
        let mut out = Out::new();
        out.group("rb-head-shell", &[], |out| {
            draw_head_marks(out, &detail(), c, Skin::Front)
        });
        if chest {
            chest_draw(&mut out, &detail(), c, c.mood(Mood::Neutral));
        }
        skin_layer(out, &c.head, 0.0, !c.head_panels.cuts.is_empty())
    }

    /// The panels and seams of a version 4 head alone, over the same region
    /// as [`Self::head_marks`]: the cuts go straight through the hull, so
    /// this is what its sides and back show. `None` when the head has no
    /// panels. `round` says that the solid is round about its upright axis:
    /// a seam is then drawn thinner where the solid's surface runs along
    /// its cut, so that it looks as wide there as elsewhere.
    pub fn head_panels(&self, round: bool) -> Option<Layer> {
        let c = &self.robot;
        if c.head_panels.cuts.is_empty() {
            return None;
        }
        let mut out = Out::new();
        out.group("rb-head-shell", &[], |out| {
            head_skin(out, &detail(), c, Skin::Through { round })
        });
        skin_layer(out, &c.head, 0.0, true)
    }

    /// The panels and seams of a version 4 chassis alone, over the same
    /// region as [`Self::chassis_marks`]; `None` when it has no panels.
    /// `round` is as for [`Self::head_panels`].
    pub fn chassis_panels(&self, round: bool) -> Option<Layer> {
        let c = &self.robot;
        let body = c.body.as_ref().filter(|_| !c.body_panels.cuts.is_empty())?;
        let mut out = Out::new();
        out.group("rb-chassis-shell", &[], |out| {
            chassis_skin(out, &detail(), c, Skin::Through { round })
        });
        skin_layer(out, body, c.body_y, true)
    }

    /// Full-detail chassis rivets in upper-body-local robot units (including
    /// the chassis vertical offset), and a version 4 chassis's panels, which
    /// run on past its outline. Returns `None` with neither.
    pub fn chassis_marks(&self) -> Option<Layer> {
        self.chassis_layer(false)
    }

    /// [`Self::chassis_marks`] with the chest fitting
    /// ([`Self::chest_layer`]) drawn over them, for a fitting that is
    /// painted straight onto the hull.
    pub fn chassis_marks_and_chest(&self) -> Option<Layer> {
        self.chassis_layer(self.robot.body.is_some())
    }

    fn chassis_layer(&self, chest: bool) -> Option<Layer> {
        let c = &self.robot;
        let mut out = Out::new();
        out.group("rb-chassis-shell", &[], |out| {
            chassis_rivets(out, &detail(), c, Skin::Front)
        });
        if chest {
            chest_draw(&mut out, &detail(), c, c.mood(Mood::Neutral));
        }
        match &c.body {
            Some(b) => skin_layer(out, b, c.body_y, !c.body_panels.cuts.is_empty()),
            None => marks_layer(out),
        }
    }

    /// Full-detail chest fitting drawing in the chest's frame
    /// ([`super::ChestLayout::frame`]: upper-body-local on a chassis,
    /// head-local on a pod), drawn as the neutral mood draws it. Returns
    /// `None` when the robot has no chest. The light, gauge and LED kinds
    /// change with the mood in the full drawing; every other kind draws the
    /// same in every mood.
    pub fn chest_layer(&self) -> Option<Layer> {
        let mut out = Out::new();
        chest_draw(
            &mut out,
            &detail(),
            &self.robot,
            self.robot.mood(Mood::Neutral),
        );
        marks_layer(out)
    }
}
