//! A read-only description of one decoded creature as a version draws it,
//! for building the same creature in 3D.
//!
//! [`Layout`] gives what a 3D builder needs to know about the 2D drawing
//! without re-deriving any of it: the body outline with what is welded to
//! it, every shoot with its stems and organs, the roots, the coat, the
//! colours, the ground line and what each mood does to the posture. It also
//! draws, as render trees, what a 3D creature wears as textures: the face
//! in every mood, blinking and talking; the marks on the front of the body
//! (the cheeks and a rosette's crease); and the marks on the skin.
//!
//! Every value comes from the same built creature [`crate::render_tree`]
//! and [`crate::render_tree_v2`] draw, so a layout always describes the
//! drawn creature.
//!
//! # Canvas units and the fit
//!
//! Everything is in canvas units: the 240-unit square the 2D draws on, y
//! down. A render tree's coordinates are 100 times finer. The 2D builds the
//! creature in its own units and places it on the canvas with one fit for
//! all seven moods ([`Layout::fit`]): a point `(x, y)` of the creature, its
//! feet's ground at `y = 0`, is drawn at `(fit.x + fit.scale * x,
//! fit.y + fit.scale * y)`. The layout applies the fit once, to every point,
//! width and length it gives. Points are exact, before the 2D rounds them to
//! a tenth of a unit for its path data. Line widths are the 2D's stroke
//! widths, which the 2D gives in canvas units already.
//!
//! # Rest and the moods
//!
//! The 2D grows the same plant again for every mood, and moves the body as a
//! whole: each mood squashes the body by [`MoodPose::squash`] and tips it by
//! [`MoodPose::tilt`] about its bottom ([`MoodPose::pivot`]), then shifts
//! it sideways and raises it ([`MoodPose::shift`], [`MoodPose::lift`]);
//! [`MoodPose::place`] does all four to a point. The roots stay on their
//! feet and bend at the knees to follow.
//!
//! Rest is the neutral mood. The body ([`Layout::body`]), the shoots
//! ([`Layout::shoots`]), the coat ([`Layout::coat`]), a rosette's lobes
//! ([`Layout::lobes`]), the eyes ([`Layout::eyes`]) and the three drawings
//! are given in the rest frame: where the neutral mood draws the body. A
//! mood's shoots, coat and lobes are as that mood grows them, in the rest
//! frame; [`MoodPose::place`] moves any of their points to where the mood
//! draws it. The roots ([`Layout::roots`]) are given where each mood draws
//! them, since the body's move does not move them.
//!
//! # The drawings
//!
//! The three drawings are drawn as the 2D draws them, without the body's
//! fill or outline, placed at rest: in a mood other than neutral the 2D
//! draws the same primitives moved by the mood's [`MoodPose::place`].
//!
//! - [`Layout::face_layer`]: the eyes, lids, brows and mouth, and the tear
//!   a sad face sheds, blinking and talking as asked.
//! - [`Layout::front_marks`]: the cheeks, a blush or freckles, at the mood's
//!   opacity (a blush is 1.2 times as opaque when happy), and a rosette's
//!   lobe crease as the neutral mood draws it.
//! - [`Layout::skin_marks`]: the skin's marks, clipped to the body outline
//!   and faded out round the face; [`Layout::skin_pattern`] gives them
//!   without the fade, for the back of a 3D body.
//!
//! # Lopsided creatures
//!
//! From version 4 on a sprout may be lopsided. The 2D builds it even, its
//! own mirror image, and then bends it: the outline goes through one smooth
//! map of the plane ([`Layout::bend`]), each lump and lobe welded to it moves
//! as one piece and gets a size of its own, and the place each shoot, root
//! and coat site grows from goes along. The plant then grows again from its
//! new place. [`Layout::body`] is the even body and [`Layout::drawn_body`]
//! the bent one. Everything else, the drawings among it, is as drawn.
//!
//! The 2D's other mood marks lie beside the head rather than on the face
//! and are in no drawing: the bead of sweat while working and the letters of
//! sleep.

mod bounds;
pub(crate) mod shapes;

use std::fmt;
use std::sync::Arc;

use avatar_svg::wild::tog::TogColour;
use avatar_svg::wild::Scheme;
use avatar_svg::{Mood as Mood2d, Primitive, RenderTree, Rgb, TransformOp};

pub use avatar_svg::wild::layout::{Bounds, GroundShadow};

use self::shapes::{dir, Frame};
pub use self::shapes::{
    Axis, Berry, Blade, Body, Bud, Coat, CoatElement, CoatSite, Crozier, Curl, Disc, DrawOrder,
    Eye, Fan, Flower, FlowerHead, Fruit, Leaflet, Leaflets, Lens, Line, Lobes, Needles, Organ,
    OrganKind, OrganShape, Point, Root, RootPiece, Rose, Shoot, Side, Spline, SplinePoint,
    SupportSpan, Thorn, Tube,
};
use crate::body::{Body as BuiltBody, Weld};
use crate::creature::{body_tf, creature, shoot_side, Creature};
use crate::face::{face_groups, talk_depth, FaceDraw, FaceMark, TALK_STEPS};
use crate::geometry::{group, smooth_axis, Node};
use crate::grow::lopsided::Lopsided;
use crate::growth::SiteName;
use crate::maths::{hyp, r3, rot, DEG};
use crate::mood::{mood_of, Version as Drawn, BLOCKED, MOODS, NEUTRAL, WAITING};
use crate::organs::{lobe_layout, lobe_shapes, Lobes as BuiltLobes};
use crate::reader::GENOME_LEN;
use crate::render::{draw_nodes, draw_skin, posed_ops, shadow_ellipse, SHADOW_OPACITY, WEIGHT};
use crate::roots::leg_parts;
use crate::skin::coat_parts;

/// The versions of `creature.sprouts` a [`Layout`] describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Version {
    /// Version 1: a waiting sprout opens its mouth in a small oval o.
    V1,
    /// Version 2: a waiting sprout keeps its own resting mouth, the one the
    /// neutral mood draws, because the o read as a startled "Oh!".
    V2,
    /// Version 3: version 2's sprout, except that Blocked reads as waiting
    /// on something rather than anger: no gritted teeth, knit brows or
    /// bristling.
    V3,
    /// Version 4: version 3's sprout, grown from far more of its genome, with
    /// a shape of its own for every part, and perhaps lopsided.
    V4,
}

impl From<Version> for Drawn {
    fn from(version: Version) -> Self {
        match version {
            Version::V1 => Drawn::V1,
            Version::V2 => Drawn::V2,
            Version::V3 => Drawn::V3,
            Version::V4 => Drawn::V4,
        }
    }
}

/// The edge of the square canvas every creature is drawn on, in canvas
/// units.
pub const CANVAS: u32 = 240;

/// The one scale and position the 2D gives a creature for all seven moods:
/// a point `(u, v)` of the creature, its ground at `v = 0`, is drawn at
/// `(x + scale * u, y + scale * v)` on the canvas. The ground line is at
/// `y`, and the body's mirror axis at rest at `x`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub scale: f64,
    pub x: f64,
    pub y: f64,
}

/// How the drawing bends an even creature into a lopsided one: one smooth map
/// of the whole canvas, in the rest frame. The foot of the body stays at its
/// height.
#[derive(Clone, Debug)]
pub struct Bend {
    form: Lopsided,
    /// The body's own coordinates to the canvas, at rest.
    rest: Frame,
}

impl Bend {
    /// Where the drawing has the point `p` of the even body's outline.
    pub fn at(&self, p: Point) -> Point {
        let (origin, scale) = (self.rest.origin, self.rest.scale);
        let q = [(p.0 - origin.0) / scale, (p.1 - origin.1) / scale];
        self.rest.point(self.form.map(q))
    }
}

/// What a mood does to the posture and to the plant.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct MoodPose {
    /// The point the body is squashed and tipped about: the bottom of the
    /// body on the mirror axis, at rest.
    pub pivot: Point,
    /// How far the body moves to the right, in canvas units.
    pub shift: f64,
    /// How far the body rises above its rest height, in canvas units; it
    /// sinks when this is negative.
    pub lift: f64,
    /// How far the body tips, in degrees clockwise on the page.
    pub tilt: f64,
    /// How far the body is stretched across and down.
    pub squash: (f64, f64),
    /// How far the shoots wilt (positive) or perk up (negative).
    pub droop: f64,
    /// How far side growth spreads from its stem, against rest.
    pub spread: f64,
    /// How far the leaves fold for the night, 0 to 1.
    pub fold: f64,
    /// How far the flowers open; one under 0.2 is drawn as a bud.
    pub bloom: f64,
    /// How far thorns and the coat stand out, against rest.
    pub bristle: f64,
    /// How far the shoots lean, positive clockwise.
    pub lean: f64,
    /// Where the eyes look, each component from -1 to 1. The 2D turns no
    /// head: this, with the body's tilt, is the face's whole attitude.
    pub gaze: (f64, f64),
}

impl MoodPose {
    /// Where the mood draws a point of the body given at rest: squashed and
    /// tipped about the pivot, then shifted and raised.
    pub fn place(&self, p: Point) -> Point {
        let (x, y) = (
            (p.0 - self.pivot.0) * self.squash.0,
            (p.1 - self.pivot.1) * self.squash.1,
        );
        let q = rot([x, y], self.tilt * DEG);
        (
            self.pivot.0 + self.shift + q[0],
            self.pivot.1 - self.lift + q[1],
        )
    }
}

/// The colours the creature is drawn in.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Colours {
    /// The body's fill, and every stem's but a fruit's stalk.
    pub body: Rgb,
    /// The outline of the body, its stems and its roots.
    pub outline: Rgb,
    /// A fruit's stalk's fill.
    pub stalk: Rgb,
    /// The roots drawn behind, and a rosette's crease.
    pub shade: Rgb,
    pub leaf: Rgb,
    pub leaf_dark: Rgb,
    pub leaf_light: Rgb,
    pub petal: Rgb,
    pub petal_dark: Rgb,
    pub petal_light: Rgb,
    pub flower_centre: Rgb,
    pub fruit: Rgb,
    pub fruit_dark: Rgb,
    pub thorn: Rgb,
    /// The blush on the cheeks, and its opacity at rest.
    pub blush: Rgb,
    pub blush_opacity: f64,
}

impl Colours {
    /// The colour the drawing strokes round a shape filled with `fill`:
    /// a leaf, a petal, a flower's centre and a fruit have a darker tone of
    /// their own, and everything else the creature's [`Self::outline`].
    pub fn stroke_round(&self, fill: Rgb) -> Rgb {
        if fill == self.body {
            self.outline
        } else if fill == self.leaf {
            self.leaf_dark
        } else if fill == self.petal || fill == self.flower_centre {
            self.petal_dark
        } else if fill == self.fruit {
            self.fruit_dark
        } else {
            self.outline
        }
    }
}

/// The position of `mood` in the moods' table.
fn mood_index(mood: Mood2d) -> usize {
    match mood {
        Mood2d::Neutral => 0,
        Mood2d::Working => 1,
        Mood2d::Happy => 2,
        Mood2d::Waiting => 3,
        Mood2d::Blocked => 4,
        Mood2d::Sad => 5,
        Mood2d::Sleepy => 6,
    }
}

/// One decoded creature as a version draws it. See the module
/// documentation.
#[derive(Clone)]
pub struct Layout {
    c: Arc<Creature>,
    version: Version,
    scheme: Scheme,
    /// The body's own coordinates to the canvas, at rest.
    rest: Frame,
    /// The creature's coordinates, its ground at 0, to the canvas.
    ground: Frame,
    rest_ops: Vec<TransformOp>,
    body: Body,
    /// The body as drawn and how it was bent, when the creature is lopsided.
    lopsided: Option<(Body, Bend)>,
    colours: Colours,
    talks: bool,
    face_box: Option<Bounds>,
}

impl fmt::Debug for Layout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Layout")
            .field("version", &self.version)
            .field("scheme", &self.scheme)
            .field("body", &self.body.kind)
            .field("fit", &self.fit())
            .field("talks", &self.talks)
            .finish_non_exhaustive()
    }
}

impl Layout {
    /// The layout of the creature `bytes` decodes to at `version`, in the
    /// colours that version draws it in: version 1 in today's colours,
    /// later versions in the scheme bit 0 of byte 16,002 picks.
    pub fn from_genome(bytes: &[u8; GENOME_LEN], version: Version) -> Self {
        let (scheme, tog) = match version {
            Version::V1 => (Scheme::Today, None),
            Version::V2 | Version::V3 | Version::V4 => match Scheme::of_genome(bytes) {
                Scheme::Today => (Scheme::Today, None),
                Scheme::Tog => (
                    Scheme::Tog,
                    Some(TogColour::from_hue_bytes(bytes[161], bytes[162])),
                ),
            },
        };
        Self::of(creature(bytes, tog, version.into()), version, scheme)
    }

    fn of(c: Creature, version: Version, scheme: Scheme) -> Self {
        let fit = c.fit;
        let neutral = &c.poses[NEUTRAL];
        let ground = Frame {
            origin: (fit.x, fit.y),
            scale: fit.s,
        };
        let rest = Frame {
            origin: (
                fit.x + fit.s * neutral.shift,
                fit.y + fit.s * (-neutral.lift + r3(-c.b.bottom)),
            ),
            scale: fit.s,
        };
        let drawn = body_of(&c.b, c.lobes.as_ref(), &neutral.mood, &rest);
        let (body, lopsided) = match (&c.even, &c.lopsided) {
            (Some(even), Some(form)) => {
                let bend = Bend {
                    form: form.clone(),
                    rest,
                };
                let even = body_of(&even.b, even.lobes.as_ref(), &neutral.mood, &rest);
                (even, Some((drawn, bend)))
            }
            _ => (drawn, None),
        };
        let p = &c.p;
        let colours = Colours {
            body: p.body,
            outline: p.outline,
            stalk: p.leaf_dark,
            shade: p.tone_down,
            leaf: p.leaf,
            leaf_dark: p.leaf_dark,
            leaf_light: p.leaf_light,
            petal: p.petal,
            petal_dark: p.petal_dark,
            petal_light: p.petal_light,
            flower_centre: p.centre,
            fruit: p.fruit,
            fruit_dark: p.fruit_dark,
            thorn: p.thorn,
            blush: p.blush,
            blush_opacity: p.blush_alpha,
        };
        let talks = talk_depth(&c).is_some();
        let rest_ops = posed_ops(&c, NEUTRAL);
        let mut layout = Layout {
            version,
            scheme,
            rest,
            ground,
            rest_ops,
            body,
            lopsided,
            colours,
            talks,
            face_box: None,
            c: Arc::new(c),
        };
        let marks = layout.measure_face_marks();
        layout.face_box = marks
            .into_iter()
            .fold(None, |all, b| bounds::union(all, Some(b)));
        layout
    }

    /// The version the layout describes.
    pub fn version(&self) -> Version {
        self.version
    }

    /// The colours the creature is drawn in.
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// The one scale and position the 2D places the creature with in every
    /// mood.
    pub fn fit(&self) -> Fit {
        Fit {
            scale: self.c.fit.s,
            x: self.c.fit.x,
            y: self.c.fit.y,
        }
    }

    /// How much of the outline shows round a mass of the body, a stem or a
    /// root, in canvas units: the drawing strokes each at twice this width
    /// and then fills it, which covers the inner half.
    pub fn outline_width(&self) -> f64 {
        WEIGHT
    }

    /// The shadow the neutral drawing lays on the ground under the feet.
    pub fn ground_shadow(&self) -> GroundShadow {
        let scale = self.ground.scale;
        let [x, y, rx, ry] = shadow_ellipse(self.c.poses[NEUTRAL].feet, 1.0 / scale);
        GroundShadow {
            centre: self.ground.point([x, y]),
            radii: (self.ground.len(rx), self.ground.len(ry)),
            colour: self.c.p.shadow,
            opacity: SHADOW_OPACITY,
            soft: false,
        }
    }

    /// The line the roots stand on.
    pub fn ground_y(&self) -> f64 {
        self.ground.origin.1
    }

    /// The vertical line the body outline is mirror-symmetric about, at rest.
    pub fn axis_x(&self) -> f64 {
        self.body.axis_x
    }

    /// The canvas x of the middle of the face at rest: where the point
    /// between the eyes of a pair lies. It is [`Self::axis_x`] unless the
    /// creature is lopsided.
    pub fn face_x(&self) -> f64 {
        self.rest.point([self.c.f.dx, 0.0]).0
    }

    /// The body at rest, its own mirror image: a lopsided creature's before
    /// the 2D bends it.
    pub fn body(&self) -> &Body {
        &self.body
    }

    /// The body at rest where the 2D draws it: [`Self::body`], bent on a
    /// lopsided creature. The two have the same discs, curls and lobes, one
    /// by one.
    pub fn drawn_body(&self) -> &Body {
        self.lopsided
            .as_ref()
            .map_or(&self.body, |(drawn, _)| drawn)
    }

    /// How the 2D bends [`Self::body`]; `None` for a creature that is not
    /// lopsided.
    pub fn bend(&self) -> Option<&Bend> {
        self.lopsided.as_ref().map(|(_, bend)| bend)
    }

    /// The colours of the creature's parts.
    pub fn colours(&self) -> &Colours {
        &self.colours
    }

    /// What `mood` does to the posture and to the plant.
    pub fn pose(&self, mood: Mood2d) -> MoodPose {
        let c = &self.c;
        let pose = &c.poses[mood_index(mood)];
        let neutral = &c.poses[NEUTRAL];
        let m = &pose.mood;
        let s = c.fit.s;
        MoodPose {
            pivot: self.rest.point([0.0, -r3(-c.b.bottom)]),
            shift: s * (pose.shift - neutral.shift),
            lift: s * (pose.lift - neutral.lift),
            tilt: m.tilt,
            squash: (m.sx, m.sy),
            droop: m.droop,
            spread: m.spread,
            fold: m.fold,
            bloom: m.bloom,
            bristle: m.bristle,
            lean: m.lean,
            gaze: (m.gaze[0], m.gaze[1]),
        }
    }

    /// Every shoot as `mood` grows it, in the rest frame: each shoot of a
    /// pair on its right, then on its left, in the order the 2D grows them.
    pub fn shoots(&self, mood: Mood2d) -> Vec<Shoot> {
        let c = &*self.c;
        let m = c.poses[mood_index(mood)].mood;
        let mut out = Vec::new();
        for site in &c.s {
            let sides: &[f64] = if site.pair { &[1.0, -1.0] } else { &[1.0] };
            for &side in sides {
                let grown = shoot_side(c, site, side, &m, Some(&self.rest));
                // The tip of the shoot's own axis, where what it holds grows.
                let tip = grown
                    .axes
                    .iter()
                    .position(|a| a.from.is_none())
                    .map(|i| (i, grown.axes[i].pts.len() - 1));
                // A grown plant's organ may leave its stem a little below
                // the node it is counted at.
                let at_tip = |o: &crate::growth::Organ| {
                    o.on.map(|a| (a, o.at)) == tip
                        && tip.is_some_and(|(axis, node)| {
                            let p = grown.axes[axis].pts[node];
                            hyp(o.p[0] - p[0], o.p[1] - p[1]) < 1e-9
                        })
                };
                let held = grown.placed.iter().enumerate();
                let held = held.filter(|(_, o)| at_tip(o)).map(|(i, _)| i).collect();
                let axes = grown
                    .axes
                    .iter()
                    .map(|ax| Axis {
                        tube: self.rest.tube(&ax.pts),
                        parent: ax.from.map(|f| (f, ax.from_at)),
                        welded: site.weld && ax.from.is_none(),
                        fill: if site.stalk { c.p.leaf_dark } else { c.p.body },
                    })
                    .collect();
                let mut organs = Vec::new();
                for (o, (_, shape, order)) in grown.placed.iter().zip(grown.organs) {
                    let (kind, fill) = match o.kind {
                        'L' => (OrganKind::Leaf, Some(c.p.leaf)),
                        'U' => (OrganKind::Flower, Some(c.p.petal)),
                        'K' => (OrganKind::Fruit, Some(c.p.fruit)),
                        'T' => (OrganKind::Thorn, Some(c.p.thorn)),
                        _ => (OrganKind::Tendril, None),
                    };
                    organs.push(Organ {
                        kind,
                        axis: o.on,
                        node: o.at,
                        base: self.rest.point(o.p),
                        heading: dir(o.h),
                        size: o.size,
                        order,
                        fill,
                        shape: shape.expect("a frame gives every organ its shape"),
                    });
                }
                out.push(Shoot {
                    place: site.name.name(),
                    side: match site.name {
                        _ if site.pair => Side::of(side),
                        // They grow from the top of the axis, wherever a
                        // lopsided creature's top is.
                        SiteName::Apex | SiteName::Stalk => Side::Centre,
                        _ => Side::of(site.root[0]),
                    },
                    paired: site.pair,
                    welded: site.weld,
                    late: grown.late,
                    axes,
                    organs,
                    held,
                });
            }
        }
        out
    }

    /// Every root as `mood` draws it, its knee bent to reach from where the
    /// mood put the body to its foot: each root of a pair on its right, then
    /// on its left, in the order the 2D builds them.
    pub fn roots(&self, mood: Mood2d) -> Vec<Root> {
        let c = &*self.c;
        let m = c.poses[mood_index(mood)].mood;
        let tf = body_tf(c, &m);
        let mut out = Vec::new();
        for leg in &c.rt.legs {
            let sides: &[f64] = if leg.pair { &[1.0, -1.0] } else { &[1.0] };
            for &side in sides {
                if let Some(root) = leg_parts(leg, side, &tf, Some(&self.ground)).1 {
                    out.push(root);
                }
            }
        }
        out
    }

    /// The coat as `mood` draws it, in the rest frame; `None` for a
    /// creature with no coat.
    pub fn coat(&self, mood: Mood2d) -> Option<Coat> {
        let c = &*self.c;
        let m = c.poses[mood_index(mood)].mood;
        coat_parts(&c.k, &c.p, &m, Some(&self.rest)).1
    }

    /// A rosette's lobes as `mood` draws them, in the rest frame: longer
    /// when perked up, shorter when wilted or folded, narrow and pointed
    /// when bristling, turned down by a wilt. `None` for any other body.
    pub fn lobes(&self, mood: Mood2d) -> Option<Lobes> {
        let c = &*self.c;
        let m = c.poses[mood_index(mood)].mood;
        let lobes = c.lobes.as_ref()?;
        Some(lobe_layout(lobes, c.b.w, &m, &self.rest))
    }

    /// The eyes as `mood` draws them, in the rest frame.
    pub fn eyes(&self, mood: Mood2d) -> Vec<Eye> {
        let c = &*self.c;
        let m = c.poses[mood_index(mood)].mood;
        face_groups(c, &m, FaceDraw::default())
            .drawn
            .iter()
            .map(|e| Eye {
                centre: self.rest.point(e.centre),
                half_width: self.rest.len(e.half_width),
                half_height: self.rest.len(e.half_height),
                open: e.open,
            })
            .collect()
    }

    /// Whether the mouth can open for talking: the widest talking mouths lie
    /// on the body. A creature whose mouth cannot open moves its head alone
    /// when it speaks.
    pub fn talks(&self) -> bool {
        self.talks
    }

    /// How many talking openings [`Self::face_layer`] draws beyond the
    /// resting mouth: 3, or none when the mouth cannot open.
    pub fn talking_steps(&self) -> u8 {
        if self.talks {
            TALK_STEPS
        } else {
            0
        }
    }

    /// The face in `mood` as a drawing on the whole canvas, at rest: the
    /// eyes, lids, brows and mouth, and the tear a sad face sheds, in the
    /// order the 2D draws them. The cheeks are in [`Self::front_marks`]; the
    /// sweat and the letters of sleep, drawn beside the head, are in no
    /// drawing.
    ///
    /// At `opening` 0 the mouth is the mood's own, and an open-eyed face is
    /// exactly the 2D's. Openings 1 to [`Self::talking_steps`] open the
    /// mouth for talking, each at least as wide as the one before and
    /// deeper; a larger opening returns `None`. `blinking` shuts every eye
    /// the mood draws open, each as one flat line through its centre as wide
    /// as the eye; nothing else changes with the blink.
    pub fn face_layer(&self, mood: Mood2d, opening: u8, blinking: bool) -> Option<RenderTree> {
        if opening > self.talking_steps() {
            return None;
        }
        let c = &*self.c;
        let m = c.poses[mood_index(mood)].mood;
        let nodes = face_nodes(c, &m, opening, blinking);
        Some(canvas_tree(draw_nodes(c, &nodes, &self.rest_ops)))
    }

    /// The marks on the front of the body in `mood`, as a drawing on the
    /// whole canvas at rest with no body fill or outline: a rosette's lobe
    /// crease as the neutral mood draws it, then the cheeks, a blush at the
    /// mood's opacity or freckles, as the 2D draws them.
    pub fn front_marks(&self, mood: Mood2d) -> RenderTree {
        let c = &*self.c;
        let m = c.poses[mood_index(mood)].mood;
        let mut nodes: Vec<Node> = Vec::new();
        if c.lobes.is_some() {
            nodes.push(lobe_shapes(c, &c.poses[NEUTRAL].mood).1);
        }
        nodes.extend(face_groups(c, &m, FaceDraw::default()).cheeks);
        canvas_tree(draw_nodes(c, &nodes, &self.rest_ops))
    }

    /// The skin's marks as a drawing on the whole canvas at rest, as the 2D
    /// draws them in every mood: clipped to the body outline and faded out
    /// round the face. Empty for a creature with no marks on its skin.
    pub fn skin_marks(&self) -> RenderTree {
        canvas_tree(draw_skin(&self.c, &self.rest_ops, true))
    }

    /// The skin's marks without the fade round the face, for the back of
    /// the body, which has no face: clipped to the body outline only.
    pub fn skin_pattern(&self) -> RenderTree {
        canvas_tree(draw_skin(&self.c, &self.rest_ops, false))
    }

    /// The box every face drawing lies in, over every mood of this version,
    /// every talking opening and both blink states, and up to version 3 also
    /// over version 1's and 2's moods (version 3's box holds version 2's):
    /// each primitive's control points, grown by its stroke's reach (half its
    /// width, four times that at a miter join). `None` for a face that draws
    /// nothing.
    pub fn face_box(&self) -> Option<Bounds> {
        self.face_box
    }

    /// The box of each thing drawn on the front of the face: every primitive
    /// [`Self::face_box`] holds, one by one, and every cheek in every mood.
    pub fn face_marks(&self) -> Vec<Bounds> {
        let c = &*self.c;
        let cheeks = c.poses.iter().flat_map(|pose| {
            let cheeks = face_groups(c, &pose.mood, FaceDraw::default()).cheeks;
            draw_nodes(c, &cheeks.into_iter().collect::<Vec<_>>(), &self.rest_ops)
        });
        let mut marks = self.measure_face_marks();
        marks.extend(cheeks.filter_map(|p| bounds::ink_bounds(&p)));
        marks
    }

    fn measure_face_marks(&self) -> Vec<Bounds> {
        let c = &*self.c;
        let mut moods: Vec<crate::mood::Mood> = (0..MOODS.len()).map(|i| c.poses[i].mood).collect();
        let mood_at =
            |index, version| mood_of(index, &c.t, c.b.bottom, c.b.w, c.b.h, c.rt.lift, version);
        match self.version {
            // The other version's waiting mouth.
            Version::V1 => moods.push(mood_at(WAITING, Drawn::V2)),
            Version::V2 => moods.push(mood_at(WAITING, Drawn::V1)),
            // Version 1's waiting mouth and version 2's Blocked face, so
            // that version 3's box holds version 2's.
            Version::V3 => {
                moods.push(mood_at(WAITING, Drawn::V1));
                moods.push(mood_at(BLOCKED, Drawn::V2));
            }
            Version::V4 => {}
        }
        let mut marks = Vec::new();
        for m in &moods {
            for opening in 0..=self.talking_steps() {
                for blinking in [false, true] {
                    let nodes = face_nodes(c, m, opening, blinking);
                    let drawn = draw_nodes(c, &nodes, &self.rest_ops);
                    marks.extend(drawn.iter().filter_map(bounds::ink_bounds));
                }
            }
        }
        marks
    }
}

/// The body `b` with a rosette's `lobes` in the neutral mood `m`, on the
/// canvas.
fn body_of(b: &BuiltBody, lobes: Option<&BuiltLobes>, m: &crate::mood::Mood, rest: &Frame) -> Body {
    let mut discs = Vec::new();
    let mut curls = Vec::new();
    for weld in &b.welds {
        match weld {
            Weld::Disc(d) => discs.push(rest.disc([d[0], d[1]], d[2])),
            Weld::Axis(axis) => curls.push(Curl {
                side: Side::of(axis.last().map_or(0.0, |p| p[0])),
                tube: rest.tube(&smooth_axis(axis, 4)),
            }),
        }
    }
    Body {
        kind: b.kind.name(),
        outline: rest.spline(&b.ctrl, true),
        axis_x: rest.point([0.0, 0.0]).0,
        top: rest.point([0.0, b.top]).1,
        bottom: rest.point([0.0, b.bottom]).1,
        discs,
        curls,
        lobes: lobes.map(|x| lobe_layout(x, b.w, m, rest)),
    }
}

/// The face layer's items: the face as `opening` and `blinking` draw it,
/// without the cheeks and without the marks drawn beside the head.
fn face_nodes(c: &Creature, m: &crate::mood::Mood, opening: u8, blinking: bool) -> Vec<Node> {
    let g = face_groups(
        c,
        m,
        FaceDraw {
            blink: blinking,
            talk: opening,
        },
    );
    let mut out = vec![group(g.eyes), group(g.lids), group(g.brows), group(g.mouth)];
    out.extend(
        g.marks
            .into_iter()
            .filter(|(mark, _)| *mark == FaceMark::Tear)
            .map(|(_, node)| node),
    );
    out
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
