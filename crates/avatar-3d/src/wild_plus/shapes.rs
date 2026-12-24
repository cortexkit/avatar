//! The parts other than the body: each anatomy part's shapes built as
//! solids and placed in depth by the part's draw order.
//!
//! # Shapes
//!
//! Each shape is built as wide as its 2D ink, its outline stroke included.
//! A tube path becomes a capped tube ([`crate::mesh::spine_tube`]),
//! [`Depth::thickness`] times as deep as wide, its path thinned to
//! [`TUBE_POINTS`] points and its long segments split. A line, drawn by its
//! stroke alone, becomes a tube as wide as the stroke. A filled outline,
//! grown by half its stroke, becomes a closed, inflated solid
//! ([`crate::mesh::inflate`]): a thin sheet, [`Depth::sheet`] times the
//! radius of the largest disc inside it deep on each side, or for the
//! parts a creature stands or grips with, its horns and its tail, a soft
//! solid [`Depth::soft`] times that radius deep ([`soft`]); one that
//! reaches below the floor stands on a flat face there. A disc becomes a
//! closed sphere, as deep as a soft solid's or a sheet's ratio makes it,
//! so a flat disc is a lens and a round one a ball. A glow is light, not a
//! solid, and is not built.
//!
//! # Depth
//!
//! A part's shapes are laid in the order they are drawn, each in a plane:
//!
//! - the first shape of a part drawn **behind** the body or at its
//!   **back** lies flat at z = 0 of the part's own frame;
//! - every other shape lies in the plane fitted by least squares to the
//!   surface under it, no steeper than [`MAX_SLOPE`], and raised until no
//!   point of the shape lies below that surface: the fronts of the part's
//!   shapes before it and, for a part drawn **over** or in **front** of
//!   the body, the body's front lifted by [`LIFT`] (z = 0 outside the
//!   body). Where the surface falls away under the shape, it is then
//!   lowered until it rests on it, so it touches what it is laid on. A
//!   shape standing on the floor tilts only across the canvas, keeping
//!   its base level.
//!
//! A shape is stretched along its plane's slope before it is laid, so
//! that from the front it spans its 2D shape. A line or tube lying wholly
//! off the shapes before it, such as a tuft at an ear's sharp tip, starts
//! at the nearest point their mesh has. A shape drawn over the body where
//! the 3D body does not reach, such as a sucker at a welded tentacle's
//! tip thinner than the body's grid, has nothing to rest on and is left
//! out.
//!
//! Then the part is placed by where it is drawn ([`DrawOrder`]):
//!
//! - **behind** and **back**: set behind the body's middle with its root
//!   tucked inside the body, as Wild's layered limbs are, a part drawn at
//!   the back a further depth of its own behind, and tilted rigidly about
//!   its root by its group's tilt ([`Depth::tilt`]), stretched along its
//!   length first so that from the front it spans its 2D shapes; a part
//!   reaching within [`NO_TILT`] of the creature's height of the floor is
//!   not tilted. Then it is moved along z as little as makes it reach
//!   [`CONTACT`] into the body, where the body near its outline is too
//!   thin for the tucked root to meet it; a part lying wholly off the
//!   body's mesh, rooted on a feature thinner than the body's grid keeps,
//!   is joined to it by a [`STEM`] from its root;
//! - **over**: as laid, on the body's front;
//! - **front**: as laid, its first shape further forward by half its
//!   depth times the share of it that lies over the body, so an arm held
//!   in front stands before the body and a foot below it stays under it.
//!
//! A part built in a mirrored pair is built once, on the viewer's right,
//! and mirrored across the axis, so the pair is mirror-exact. Whatever
//! reaches below the floor is cut away there.

use avatar_svg::wild::math;
use avatar_svg::Rgb;
use avatar_wild_plus::layout::{AnatomyPart, DrawOrder, Geometry, PartShape};
use avatar_wild_plus::{Layout, Version};

use super::depth::Depth;
use super::grown;
use crate::inflated::front::Front;
use crate::inflated::{clip_floor, tilt};
use crate::mesh::{
    check, inflate, mirror_pair, sphere, spine_tube, Inflation, Mesh, MeshError, Region, Solid,
    SpineTube,
};

/// How much of the body's front depth at a part's root the part may reach
/// there when it is drawn behind the body, so that the body's front hides
/// its root as the 2D does: Wild's [`crate::wild::TUBE_TUCK`].
pub const TUCK: f64 = 0.85;

/// How far behind the body's middle a part drawn behind it lies, in its
/// own front depths.
pub const BEHIND: f64 = 0.12;

/// A part whose lowest point is within this share of the creature's
/// height of the floor is not tilted, so a part the creature stands on
/// keeps its foot on the floor whatever the tilt byte.
pub const NO_TILT: f64 = 0.25;

/// How far a part laid on the body's front is lifted off it, in canvas
/// units, so that its rim does not sink into the body where the meshes'
/// facets differ.
pub const LIFT: f64 = 0.2;

/// A sphere's z depth over its radius for an eye on a stalk.
pub const EYE_DEPTH: f64 = 0.85;

/// Points round a tube at least [`THIN_TUBE`] wide; a thinner one, and a
/// line's, takes [`LINE_SEGMENTS`].
pub const TUBE_SEGMENTS: u32 = 12;

/// The radius below which a tube is thin, in canvas units.
pub const THIN_TUBE: f64 = 2.5;

/// The most points of its path a tube follows before long segments are
/// split.
pub const TUBE_POINTS: usize = 10;

/// The longest segment of a tube's path, over its radius.
pub const SEGMENT_REACH: f64 = 12.0;

/// Points round a line's tube.
pub const LINE_SEGMENTS: u32 = 8;

/// Points round a ball; a small one takes half as many.
pub const BALL_SEGMENTS: u32 = 16;

/// A ball less wide than this, in canvas units, is small.
pub const SMALL_BALL: f64 = 8.0;

/// A sheet's or soft solid's grid cell over the radius of the largest disc
/// inside its narrowest outline, between [`SHEET_CELL_MIN`] and
/// [`SHEET_CELL_MAX`] canvas units.
pub const SHEET_CELL: f64 = 0.7;

/// The finest grid a sheet or soft solid is first tried on, in canvas
/// units.
pub const SHEET_CELL_MIN: f64 = 1.0;

/// The coarsest grid a sheet or soft solid is meshed on for its narrowest
/// outline alone, in canvas units.
pub const SHEET_CELL_MAX: f64 = 3.0;

/// The most grid cells a sheet's or soft solid's outlines cover: a larger
/// one is meshed on coarser cells, up to [`SHEET_CELL_WIDEST`] times the
/// radius of its narrowest outline's inside disc, keeping the creature
/// within its triangle budget.
pub const SHEET_CELLS: f64 = 25.0;

/// The coarsest a large sheet's grid may be, over the radius of the
/// largest disc inside its narrowest outline.
pub const SHEET_CELL_WIDEST: f64 = 0.9;

/// Where a sheet's inflation grid's levels next to z = 0 lie, over the
/// cell ([`crate::mesh::Inflation::levels`]): low, so that a sheet keeps
/// the pointed tips its 2D outline has, where a tuft or a rib meets it.
pub const SHEET_LEVELS: f64 = 0.05;

/// How many grids, each finer than the last, a sheet is tried on.
pub const SHEET_TRIES: usize = 5;

/// The part kinds that are soft solids rather than thin sheets: what a
/// creature stands or grips with, its horns and its tail.
const SOFT_KINDS: [&str; 10] = [
    "nub",
    "claw",
    "horn",
    "foot",
    "arched leg",
    "hind leg",
    "bird leg",
    "tail",
    "tentacle",
    "pom",
];

/// The shape names that are always soft: balls and bulbs.
const SOFT_PIECES: [&str; 3] = ["pom", "bulb", "tail-tip"];

/// The shape names that mark another shape: always thin.
const MARKS: [&str; 11] = [
    "band", "inner", "crease", "ridge", "rib", "vein", "ray", "barb", "tuft", "shine", "sucker",
];

/// Whether a shape of a part of kind `kind` named `piece` is built as a
/// soft solid rather than a thin sheet.
pub fn soft(kind: &str, piece: &str) -> bool {
    !MARKS.contains(&piece) && (SOFT_KINDS.contains(&kind) || SOFT_PIECES.contains(&piece))
}

/// One built shape: its colour and its solid, in canvas units, placed and
/// cut at the floor.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Piece {
    /// The shape's index in its part's [`AnatomyPart::shapes`].
    pub shape: usize,
    /// The colour it is drawn in: its fill, or for a line its stroke, each
    /// laid over the part's colour at the shape's opacity.
    pub colour: Rgb,
    /// The solid.
    pub solid: Solid,
}

/// An eye on a stalk as built: a ball at the stalk's tip, whose front
/// shows the eye's drawing.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Eyeball {
    /// The index of the eye in [`Layout::stalk_eyes`].
    pub stalk_eye: usize,
    /// The eye's centre on the canvas, where its drawing lies.
    pub centre: [f64; 2],
    /// The ball, in canvas units. Its projection coordinates are moved so
    /// that the ball's middle lies at `centre`, where the eye's drawing
    /// is centred, wherever the tilt has moved the ball.
    pub solid: Solid,
}

/// One anatomy part as built.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Built {
    /// Its index in [`Layout::parts`].
    pub layout: usize,
    /// Where it is drawn relative to the body.
    pub order: DrawOrder,
    /// Whether it lies on the viewer's left of the axis (−x), by its root.
    pub left: bool,
    /// Its shapes as built, in draw order; a shape that is not built (a
    /// glow) or lies wholly below the floor is left out.
    pub pieces: Vec<Piece>,
    /// Its spine on the canvas, from its root to its tip: the path of its
    /// first tube, from the root, or else the line from its root to its
    /// farthest point.
    pub spine: Vec<[f64; 2]>,
    /// The spine's points where the built part has them, in canvas units:
    /// in the plane of the part's first shape, placed and tilted with it.
    pub spine3: Vec<[f64; 3]>,
    /// The eye it carries, for an eye stalk.
    pub eye: Option<Eyeball>,
}

/// What the parts are placed against.
pub(super) struct Context<'a> {
    pub layout: &'a Layout,
    pub depth: &'a Depth,
    /// The body's front.
    pub body: &'a Front,
    /// The body's back, turned over ([`crate::inflated::front::back_of`]).
    pub back: &'a Front,
    /// The canvas y of the ground cut.
    pub cut: f64,
    /// The creature's height above the cut, in canvas units.
    pub height: f64,
    /// How finely a grown creature's parts are made.
    pub detail: grown::Detail,
}

impl Context<'_> {
    /// The body's front at `p`, 0 outside it.
    fn body_at(&self, p: [f64; 2]) -> f64 {
        self.body.at(p).unwrap_or(0.0)
    }
}

/// The colour `c` laid over `under` at opacity `a`, rounded per channel.
fn over(under: Rgb, c: Rgb, a: f64) -> Rgb {
    let mix = |u: u8, v: u8| (f64::from(u) + (f64::from(v) - f64::from(u)) * a).round() as u8;
    Rgb {
        r: mix(under.r, c.r),
        g: mix(under.g, c.g),
        b: mix(under.b, c.b),
    }
}

/// A shape's colour; see [`Piece::colour`].
pub(super) fn colour_of(part: &AnatomyPart, shape: &PartShape, fallback: Rgb) -> Rgb {
    let own = match shape.geometry {
        Geometry::Line(_) => shape.outline.map(|o| o.colour),
        _ => shape.fill,
    };
    let under = part.fill.unwrap_or(fallback);
    let own = own.unwrap_or(under);
    if shape.opacity < 1.0 {
        over(under, own, shape.opacity)
    } else {
        own
    }
}

/// The radius of the largest disc inside `ring`, found on a grid a
/// twelfth of its smaller side apart and refined round the best node.
fn inside_radius(ring: &[[f64; 2]]) -> f64 {
    let (mut x0, mut y0, mut x1, mut y1) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for p in ring {
        (x0, y0, x1, y1) = (x0.min(p[0]), y0.min(p[1]), x1.max(p[0]), y1.max(p[1]));
    }
    let Ok(region) = Region::new(&[ring.to_vec()]) else {
        return 0.0;
    };
    let depth = |p: [f64; 2]| {
        if region.contains(p) {
            region.distance_to_outline(p)
        } else {
            0.0
        }
    };
    let step = ((x1 - x0).min(y1 - y0) / 12.0).max(1e-3);
    let mut best = (0.0, [0.5 * (x0 + x1), 0.5 * (y0 + y1)]);
    let mut y = y0 + 0.5 * step;
    while y < y1 {
        let mut x = x0 + 0.5 * step;
        while x < x1 {
            let d = depth([x, y]);
            if d > best.0 {
                best = (d, [x, y]);
            }
            x += step;
        }
        y += step;
    }
    let centre = best.1;
    for j in -4..=4 {
        for i in -4..=4 {
            let p = [
                centre[0] + f64::from(i) * step / 4.0,
                centre[1] + f64::from(j) * step / 4.0,
            ];
            let d = depth(p);
            if d > best.0 {
                best = (d, p);
            }
        }
    }
    best.0
}

/// `ring` wound so that its signed area in (x, y) is positive, so that
/// rings filled as one shape add up where they overlap, with that area.
fn wound(ring: &[(f64, f64)]) -> (Vec<[f64; 2]>, f64) {
    let mut out: Vec<[f64; 2]> = ring.iter().map(|&(x, y)| [x, y]).collect();
    out.dedup();
    if out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    let mut twice = 0.0;
    for i in 0..out.len() {
        let (a, b) = (out[i], out[(i + 1) % out.len()]);
        twice += a[0] * b[1] - b[0] * a[1];
    }
    if twice < 0.0 {
        out.reverse();
    }
    (out, 0.5 * twice.abs())
}

/// A filled region inflated on each side by `ratio` times the radius of
/// the largest disc inside its widest ring, on cells fine enough for its
/// narrowest ring but no more than [`SHEET_CELLS`] of them, and standing
/// on a flat face at canvas height `base` when one is given; `None` when
/// it cannot be meshed.
fn sheet(rings: &[(Vec<[f64; 2]>, f64)], ratio: f64, base: Option<f64>) -> Option<Solid> {
    let rings: Vec<&(Vec<[f64; 2]>, f64)> = rings.iter().filter(|r| r.0.len() >= 3).collect();
    if rings.is_empty() {
        return None;
    }
    let radii: Vec<f64> = rings.iter().map(|r| inside_radius(&r.0)).collect();
    let (narrowest, widest) = radii
        .iter()
        .fold((f64::INFINITY, 0.0_f64), |(a, b), r| (a.min(*r), b.max(*r)));
    if widest <= 0.0 {
        return None;
    }
    let region = Region::new(&rings.iter().map(|r| r.0.clone()).collect::<Vec<_>>()).ok()?;
    // Cells fine enough for the narrowest ring, so that no thin piece, such
    // as a leg reaching the floor, drops out of the mesh; coarser for a
    // large outline, to keep within the triangle budget, but never wider
    // than that ring's inside disc.
    let area: f64 = rings.iter().map(|r| r.1).sum();
    let mut cell = (SHEET_CELL * narrowest)
        .clamp(SHEET_CELL_MIN, SHEET_CELL_MAX)
        .max(
            (area / SHEET_CELLS)
                .sqrt()
                .min(SHEET_CELL_WIDEST * narrowest),
        );
    let depth = ratio * widest;
    let mut fallback = None;
    for _ in 0..SHEET_TRIES {
        // A depth below a quarter cell would leave nothing past the grid's
        // first level; no depth trait may drop a shape.
        let spec = Inflation {
            cell,
            front: depth.max(0.25 * cell),
            back: depth.max(0.25 * cell),
            base,
            axis: None,
            cap: None,
            scale: None,
            levels: Some(SHEET_LEVELS),
            swell: None,
        };
        // A grid that leaves the region's finest features unmeshable or
        // unsound is tried again finer.
        if let Ok(solid) = inflate(&region, &spec) {
            if sound(&solid.mesh) {
                return Some(solid);
            }
            fallback.get_or_insert(solid);
        }
        cell *= 0.7;
    }
    fallback
}

/// Whether a mesh is watertight, faces out and has no triangle without
/// area.
fn sound(mesh: &Mesh) -> bool {
    check::watertight(mesh).is_ok() && check::outward(mesh).is_ok() && !degenerate(mesh)
}

/// Whether some triangle of `mesh` has no area: under a millionth of the
/// squared diagonal of the mesh's box, as [`check::well_shaped`] measures.
pub fn degenerate(mesh: &Mesh) -> bool {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &mesh.positions {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let d = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let least = 1e-6 * (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
    mesh.triangles.iter().any(|t| {
        let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
        let (u, v) = (
            [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
            [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
        );
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let area = 0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        area.is_nan() || area < least
    })
}

/// A tube along `path`, `radius` wide and `thickness` times as deep, with
/// `segments` points round. A path that turns too sharply for the tube
/// is eased by dropping the point at fault until it can be swept.
fn tube(path: &[[f64; 2]], radius: f64, thickness: f64, segments: u32) -> Option<Solid> {
    let mut path: Vec<[f64; 2]> = path.to_vec();
    path.dedup();
    if path.len() < 2 || radius <= 0.0 {
        return None;
    }
    // A long path keeps TUBE_POINTS of its points, spread evenly along it
    // by index, its ends among them.
    if path.len() > TUBE_POINTS {
        let last = path.len() - 1;
        path = (0..TUBE_POINTS)
            .map(|k| path[k * last / (TUBE_POINTS - 1)])
            .collect();
    }
    // A segment much longer than the tube is wide is split, so that its
    // triangles keep angles a renderer can draw.
    let longest = SEGMENT_REACH * radius;
    let mut split = vec![path[0]];
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let pieces = (distance(a, b) / longest).ceil().clamp(1.0, 16.0) as usize;
        for k in 1..=pieces {
            let t = k as f64 / pieces as f64;
            split.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
        }
    }
    path = split;
    loop {
        let widths = vec![radius; path.len()];
        match spine_tube(&SpineTube {
            spine: &path,
            half_widths: &widths,
            thickness,
            segments,
        }) {
            Ok(solid) => return Some(solid),
            Err(MeshError::PathTooSharp { index }) if path.len() > 2 => {
                let drop = index.clamp(1, path.len() - 2);
                path.remove(drop);
            }
            Err(_) => return None,
        }
    }
}

/// A sphere of `radius` round `centre` in the plane, `ratio` times as deep
/// as wide, its middle at z = 0: [`BALL_SEGMENTS`] points round, or half
/// as many for a ball under [`SMALL_BALL`] units across.
fn ball(centre: [f64; 2], radius: f64, ratio: f64) -> Option<Solid> {
    let (segments, rings) = if radius < 0.5 * SMALL_BALL {
        (BALL_SEGMENTS / 2, BALL_SEGMENTS / 4)
    } else {
        (BALL_SEGMENTS, BALL_SEGMENTS / 2)
    };
    let mut mesh = sphere(radius, segments, rings).ok()?;
    for p in &mut mesh.positions {
        *p = [p[0] + centre[0], p[1] + centre[1], p[2] * ratio].map(|v| v + 0.0);
    }
    for n in &mut mesh.normals {
        let m = [n[0] * ratio, n[1] * ratio, n[2]];
        let l = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
        *n = m.map(|v| v / l + 0.0);
    }
    for (q, p) in mesh.projection.iter_mut().zip(&mesh.positions) {
        *q = [p[0], p[1]];
    }
    let rough = vec![false; mesh.positions.len()];
    Some(Solid { mesh, rough })
}

/// The flat solid of one shape at z = 0, before it is laid on anything;
/// `None` for a glow or a shape that cannot be built. A filled outline
/// reaching below `cut` stands on a flat face there. A line or tube with a
/// `lead` starts there before its first point.
fn shape_solid(
    part: &AnatomyPart,
    shape: &PartShape,
    depth: &Depth,
    cut: f64,
    at: &dyn Fn((f64, f64)) -> [f64; 2],
    lead: Option<[f64; 2]>,
) -> Option<Solid> {
    let soft = soft(part.kind, shape.piece);
    let ratio = if soft { depth.soft } else { depth.sheet };
    // How far the shape's outline stroke reaches past its path: the 2D
    // shape's ink, which the solid takes up so that shapes that meet at
    // their strokes in 2D meet in 3D.
    let reach = shape.outline.map_or(0.0, |o| 0.5 * o.width);
    let base = |rings: &[(Vec<[f64; 2]>, f64)]| {
        rings
            .iter()
            .flat_map(|r| &r.0)
            .any(|p| p[1] > cut)
            .then_some(cut)
    };
    let ring = |points: &[(f64, f64)]| {
        let (ring, _) = wound(&points.iter().map(|&p| tuple(at(p))).collect::<Vec<_>>());
        wound(
            &grown(&ring, reach)
                .iter()
                .map(|&p| tuple(p))
                .collect::<Vec<_>>(),
        )
    };
    match &shape.geometry {
        Geometry::Polygon(points) => {
            let rings = [ring(points)];
            sheet(&rings, ratio, base(&rings))
        }
        Geometry::Polygons(rings) => {
            let rings: Vec<(Vec<[f64; 2]>, f64)> = rings.iter().map(|r| ring(r)).collect();
            sheet(&rings, ratio, base(&rings))
        }
        Geometry::Tube { path, half_widths } => {
            let path: Vec<[f64; 2]> = lead
                .into_iter()
                .chain(path.iter().map(|&p| at(p)))
                .collect();
            let widest = half_widths.iter().copied().fold(0.0, f64::max);
            let radius = widest.max(reach);
            let segments = if radius < THIN_TUBE {
                LINE_SEGMENTS
            } else {
                TUBE_SEGMENTS
            };
            tube(&path, radius, depth.thickness, segments)
        }
        Geometry::Line(path) => {
            let path: Vec<[f64; 2]> = lead
                .into_iter()
                .chain(path.iter().map(|&p| at(p)))
                .collect();
            tube(&path, reach, depth.thickness, LINE_SEGMENTS)
        }
        &Geometry::Disc { centre, radius } => ball(at(centre), radius + reach, ratio),
        _ => None,
    }
}

/// The most a corner of a grown outline moves, over the distance it is
/// grown by, so a sharp corner is cut short rather than drawn out.
const MITER_LIMIT: f64 = 2.0;

/// `ring`, wound with a positive signed area, grown outward by `by`: each
/// corner moved along the bisector of its edges' outward normals as far as
/// keeps both edges `by` out, at most [`MITER_LIMIT`] times `by`.
fn grown(ring: &[[f64; 2]], by: f64) -> Vec<[f64; 2]> {
    if by <= 0.0 || ring.len() < 3 {
        return ring.to_vec();
    }
    let n = ring.len();
    // The outward normal of the edge from point i to point i + 1: with a
    // positive signed area the inside lies to the edge's left.
    let normal = |i: usize| {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = (dx * dx + dy * dy).sqrt();
        if l > 0.0 {
            [dy / l, -dx / l]
        } else {
            [0.0, 0.0]
        }
    };
    (0..n)
        .map(|i| {
            let (u, v) = (normal((i + n - 1) % n), normal(i));
            let m = [u[0] + v[0], u[1] + v[1]];
            let l2 = m[0] * m[0] + m[1] * m[1];
            if l2 <= 1e-12 {
                return ring[i];
            }
            // Along the bisector m, a step of 2·by/|m|² keeps both edges
            // `by` out.
            let step = (2.0 * by / l2).min(MITER_LIMIT * by / l2.sqrt());
            [ring[i][0] + m[0] * step, ring[i][1] + m[1] * step]
        })
        .collect()
}

fn tuple(p: [f64; 2]) -> (f64, f64) {
    (p[0], p[1])
}

/// Every plane point of a shape's geometry, for its extent.
pub(super) fn shape_points(shape: &PartShape, out: &mut Vec<[f64; 2]>) {
    match &shape.geometry {
        Geometry::Polygon(points) | Geometry::Line(points) => {
            out.extend(points.iter().map(|&(x, y)| [x, y]));
        }
        Geometry::Polygons(rings) => out.extend(rings.iter().flatten().map(|&(x, y)| [x, y])),
        Geometry::Tube { path, half_widths } => {
            for (p, w) in path.iter().zip(half_widths) {
                out.extend([[p.0 - w, p.1 - w], [p.0 + w, p.1 + w]]);
            }
        }
        &Geometry::Disc { centre, radius } => out.extend([
            [centre.0 - radius, centre.1 - radius],
            [centre.0 + radius, centre.1 + radius],
        ]),
        _ => {}
    }
}

/// The spine of `part`; see [`Built::spine`].
pub(super) fn spine_of(part: &AnatomyPart) -> Vec<[f64; 2]> {
    let root = [part.root.0, part.root.1];
    if let Some(Geometry::Tube { path, .. }) = part
        .shapes
        .iter()
        .map(|s| &s.geometry)
        .find(|g| matches!(g, Geometry::Tube { .. }))
    {
        let mut spine = vec![root];
        for &(x, y) in path {
            let p = [x, y];
            let last = spine[spine.len() - 1];
            if distance(p, last) > 0.5 {
                spine.push(p);
            }
        }
        if spine.len() >= 2 {
            return spine;
        }
    }
    let mut points = Vec::new();
    for shape in &part.shapes {
        shape_points(shape, &mut points);
    }
    let far = points.iter().copied().fold(root, |best, p| {
        if distance(p, root) > distance(best, root) {
            p
        } else {
            best
        }
    });
    if far == root {
        vec![root, [root[0], root[1] - 1.0]]
    } else {
        vec![root, far]
    }
}

/// The distance between two plane points.
fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (a[0] - b[0], a[1] - b[1]);
    (dx * dx + dy * dy).sqrt()
}

/// The unit direction from a spine's root to its tip, straight down for a
/// spine of no length.
fn direction(spine: &[[f64; 2]]) -> [f64; 2] {
    let (r, t) = (spine[0], spine[spine.len() - 1]);
    let l = distance(t, r);
    if l > 0.0 {
        [(t[0] - r[0]) / l, (t[1] - r[1]) / l]
    } else {
        [0.0, 1.0]
    }
}

/// The steepest plane a shape is laid in, as its slope (rise over run):
/// about 56 degrees.
pub const MAX_SLOPE: f64 = 1.5;

/// The plane a shape is laid in, through `centre` at depth `z`, rising
/// `slope` along the unit direction `slope_dir` in the plane of the canvas.
#[derive(Clone, Copy, Debug)]
pub(super) struct Plane {
    centre: [f64; 2],
    z: f64,
    slope: f64,
    slope_dir: [f64; 2],
}

impl Plane {
    /// The plane z = 0 through the middle of `points`.
    fn flat(points: &[[f64; 2]]) -> Self {
        Self {
            centre: middle(points),
            z: 0.0,
            slope: 0.0,
            slope_dir: [1.0, 0.0],
        }
    }

    /// How much a shape is stretched along the slope so that, turned into
    /// the plane, it spans its 2D shape from the front: 1/cos of the
    /// plane's angle.
    fn stretch(&self) -> f64 {
        (1.0 + self.slope * self.slope).sqrt()
    }

    /// Where the point `q` of a shape goes when the shape is stretched along
    /// the slope about the plane's centre, so that turned into the plane it
    /// spans its 2D shape seen from the front.
    pub fn along(&self, q: [f64; 2]) -> [f64; 2] {
        let along = (q[0] - self.centre[0]) * self.slope_dir[0]
            + (q[1] - self.centre[1]) * self.slope_dir[1];
        let extra = along * (self.stretch() - 1.0);
        [
            q[0] + self.slope_dir[0] * extra,
            q[1] + self.slope_dir[1] * extra,
        ]
    }

    /// How deep the plane lies at the point `p` of the canvas.
    pub fn height(&self, p: [f64; 2]) -> f64 {
        let along = (p[0] - self.centre[0]) * self.slope_dir[0]
            + (p[1] - self.centre[1]) * self.slope_dir[1];
        self.z + self.slope * along
    }

    /// Turns a flat solid built about z = 0 rigidly into the plane, about
    /// the line through its centre across the slope, and moves it
    /// `forward` further toward the viewer. A point `along` units along
    /// the slope and z deep moves to `along·cos − z·sin` along it and
    /// `along·sin + z·cos` deep, its normal turning with it, and its
    /// projection coordinates follow it.
    pub fn turn(&self, mesh: &mut Mesh, forward: f64) {
        let k = self.stretch();
        let (s, c) = (self.slope / k, 1.0 / k);
        let [ux, uy] = self.slope_dir;
        let z0 = self.z + forward;
        for p in &mut mesh.positions {
            let along = (p[0] - self.centre[0]) * ux + (p[1] - self.centre[1]) * uy;
            let (a, z) = (along * c - p[2] * s, along * s + p[2] * c);
            *p = [p[0] + ux * (a - along), p[1] + uy * (a - along), z + z0].map(|v| v + 0.0);
        }
        for n in &mut mesh.normals {
            let along = n[0] * ux + n[1] * uy;
            let (a, z) = (along * c - n[2] * s, along * s + n[2] * c);
            *n = [n[0] + ux * (a - along), n[1] + uy * (a - along), z].map(|v| v + 0.0);
        }
        for (q, p) in mesh.projection.iter_mut().zip(&mesh.positions) {
            *q = [p[0], p[1]];
        }
    }
}

/// The mean of `points`.
fn middle(points: &[[f64; 2]]) -> [f64; 2] {
    let n = points.len() as f64;
    let (mut x, mut y) = (0.0, 0.0);
    for p in points {
        x += p[0];
        y += p[1];
    }
    [x / n, y / n]
}

/// The plane a shape whose geometry passes through `points` is laid in on
/// a surface of height `height`: the least-squares plane through the
/// heights at the points, its slope at most [`MAX_SLOPE`], raised until no
/// point lies below the surface. With `level` the plane rises only across
/// the canvas, so a shape standing on the floor keeps its base level.
pub(super) fn fit(points: &[[f64; 2]], height: &dyn Fn([f64; 2]) -> f64, level: bool) -> Plane {
    let centre = middle(points);
    let heights: Vec<f64> = points.iter().map(|&p| height(p)).collect();
    let n = points.len() as f64;
    let mean = heights.iter().sum::<f64>() / n;
    // The slope by least squares about the centre: solve the 2×2 normal
    // equations of z − mean = b·dx + c·dy.
    let (mut sxx, mut sxy, mut syy, mut sxz, mut syz) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (p, h) in points.iter().zip(&heights) {
        let (dx, dy, dz) = (p[0] - centre[0], p[1] - centre[1], h - mean);
        sxx += dx * dx;
        sxy += dx * dy;
        syy += dy * dy;
        sxz += dx * dz;
        syz += dy * dz;
    }
    let (mut b, mut c) = (0.0, 0.0);
    if level {
        if sxx > 0.0 {
            b = sxz / sxx;
        }
    } else {
        let det = sxx * syy - sxy * sxy;
        if det > 1e-9 * (sxx * syy).max(1e-12) {
            b = (sxz * syy - syz * sxy) / det;
            c = (syz * sxx - sxz * sxy) / det;
        } else if sxx + syy > 0.0 {
            // The points lie on a line: the slope along it.
            let l = (sxx + syy).sqrt();
            let (ux, uy) = (sxx.sqrt() / l, sxy.signum() * syy.sqrt() / l);
            let s = (sxz * ux + syz * uy) / (sxx + syy);
            (b, c) = (s * ux, s * uy);
        }
    }
    let mut slope = (b * b + c * c).sqrt();
    let slope_dir = if slope > 0.0 {
        [b / slope, c / slope]
    } else {
        [1.0, 0.0]
    };
    slope = slope.min(MAX_SLOPE);
    let plane = |p: [f64; 2]| {
        mean + slope * ((p[0] - centre[0]) * slope_dir[0] + (p[1] - centre[1]) * slope_dir[1])
    };
    let raise = points
        .iter()
        .zip(&heights)
        .map(|(&p, h)| h - plane(p))
        .fold(f64::NEG_INFINITY, f64::max);
    Plane {
        centre,
        z: mean + raise,
        slope,
        slope_dir,
    }
}

/// Points a shape's geometry passes through, on the canvas: an outline's
/// corners, its centre and the points halfway from the centre to each
/// corner (an outline's rim may be meshed a cell inside its corners, so
/// its inside is sampled too), a path's points, and a disc's centre and
/// eight points round its rim.
pub(super) fn samples(shape: &PartShape) -> Vec<(f64, f64)> {
    let with_inside = |corners: Vec<(f64, f64)>| {
        let n = corners.len() as f64;
        let c = corners
            .iter()
            .fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
        let mut out = corners.clone();
        out.push(c);
        out.extend(
            corners
                .iter()
                .map(|p| (0.5 * (p.0 + c.0), 0.5 * (p.1 + c.1))),
        );
        out
    };
    match &shape.geometry {
        Geometry::Polygon(points) => with_inside(points.clone()),
        Geometry::Polygons(rings) => rings.iter().flat_map(|r| with_inside(r.clone())).collect(),
        Geometry::Line(points) => points.clone(),
        Geometry::Tube { path, .. } => path.clone(),
        &Geometry::Disc { centre, radius } => {
            let diagonal = radius * std::f64::consts::FRAC_1_SQRT_2;
            let mut out = vec![centre];
            for (dx, dy) in [
                (radius, 0.0),
                (diagonal, diagonal),
                (0.0, radius),
                (-diagonal, diagonal),
                (-radius, 0.0),
                (-diagonal, -diagonal),
                (0.0, -radius),
                (diagonal, -diagonal),
            ] {
                out.push((centre.0 + dx, centre.1 + dy));
            }
            out
        }
        _ => Vec::new(),
    }
}

/// How far, in canvas units, a part's first line or tube may be led to
/// the body's nearest point.
pub const LEAD_REACH: f64 = 10.0;

/// How far into the body a tilted part reaches at least, in canvas units,
/// where the body is deeper than twice this.
pub const CONTACT: f64 = 0.5;

/// The least move along z that brings some vertex of `meshes` into the
/// body: [`CONTACT`] inside its surface where it is deep enough, else to
/// its middle; 0 when a vertex lies there already, and `None` when no
/// vertex lies over the body.
pub(super) fn contact_shift<'a>(
    cx: &Context,
    meshes: impl Iterator<Item = &'a Mesh>,
) -> Option<f64> {
    let mut best: Option<f64> = None;
    for p in meshes.flat_map(|m| m.positions.iter()) {
        let q = [p[0], p[1]];
        let (Some(front), Some(back)) = (cx.body.at(q), cx.back.at(q)) else {
            continue;
        };
        let back = -back;
        let (lo, hi) = if front - back > 2.0 * CONTACT {
            (back + CONTACT, front - CONTACT)
        } else {
            let middle = 0.5 * (front + back);
            (middle, middle)
        };
        let shift = if p[2] < lo {
            lo - p[2]
        } else if p[2] > hi {
            hi - p[2]
        } else {
            0.0
        };
        if best.is_none_or(|b| shift.abs() < b.abs()) {
            best = Some(shift);
        }
    }
    best
}

/// Moves every solid of `built` by `z` toward the viewer.
pub(super) fn move_deep(built: &mut [(usize, Rgb, Solid)], z: f64) {
    for (_, _, solid) in built {
        for p in &mut solid.mesh.positions {
            p[2] = (p[2] + z) + 0.0;
        }
    }
}

/// The radius of the stem that joins a part lying wholly off the body to
/// it, in canvas units.
pub const STEM: f64 = 1.5;

/// A stem: a capped tube [`STEM`] wide from `from` to `to`, its middle
/// running straight between them in depth too.
fn stem(from: [f64; 3], to: [f64; 3]) -> Option<Solid> {
    let (a, b) = ([from[0], from[1]], [to[0], to[1]]);
    let length2 = (b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1]);
    if length2 <= 0.0 {
        return None;
    }
    let mut solid = tube(&[a, b], STEM, 1.0, LINE_SEGMENTS)?;
    for p in &mut solid.mesh.positions {
        let t = (((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / length2)
            .clamp(0.0, 1.0);
        p[2] = (p[2] + from[2] + t * (to[2] - from[2])) + 0.0;
    }
    Some(solid)
}

/// `a` and `b` as one solid of two closed shells, each keeping its own
/// vertices.
fn joined(a: &Solid, b: &Solid) -> Solid {
    let mut out = a.clone();
    let base = out.mesh.positions.len() as u32;
    out.mesh.positions.extend_from_slice(&b.mesh.positions);
    out.mesh.normals.extend_from_slice(&b.mesh.normals);
    out.mesh.projection.extend_from_slice(&b.mesh.projection);
    out.mesh
        .triangles
        .extend(b.mesh.triangles.iter().map(|t| t.map(|i| i + base)));
    out.mesh
        .textured_front
        .extend_from_slice(&b.mesh.textured_front);
    out.rough.extend_from_slice(&b.rough);
    out
}

/// A point of the part's plane tilted as [`tilt`] tilts a mesh.
fn tilt_point(p: [f64; 3], root: [f64; 2], d: [f64; 2], angle: f64, root_z: f64) -> [f64; 3] {
    let (s, c) = (math::sin(angle), math::cos(angle));
    let along = (p[0] - root[0]) * d[0] + (p[1] - root[1]) * d[1];
    let (a, z) = (along * c - p[2] * s, along * s + p[2] * c);
    [
        p[0] + d[0] * (a - along),
        p[1] + d[1] * (a - along),
        z + root_z,
    ]
}

/// The shapes of a part as they are laid on each other: each one's index,
/// colour and solid, and how deep each point of the part's spine lies.
type LaidShapes = (Vec<(usize, Rgb, Solid)>, Vec<f64>);

/// Builds the shapes of one part, whose points `at` places in the part's own
/// plane, and lays each on what it is drawn on; see the module
/// documentation.
fn lay(
    cx: &Context,
    part: &AnatomyPart,
    spine: &[[f64; 2]],
    at: &dyn Fn((f64, f64)) -> [f64; 2],
) -> LaidShapes {
    let fallback = cx.layout.colours().body;
    // The base each shape is laid on: z = 0 of the part's frame for a part
    // drawn behind the body, else the body's front lifted by LIFT.
    let on_body = !matches!(part.order, DrawOrder::Behind | DrawOrder::Back);
    let base = |p: [f64; 2]| {
        if on_body {
            cx.body_at(p) + LIFT
        } else {
            0.0
        }
    };
    let mut forward: Option<f64> = None;
    let mut stack: Option<Front> = None;
    let mut built: Vec<(usize, Rgb, Solid)> = Vec::new();
    for (k, shape) in part.shapes.iter().enumerate() {
        // The plane the shape is laid in, fitted to what lies under it.
        let laid = on_body || !built.is_empty();
        let mut points: Vec<[f64; 2]> = samples(shape).iter().map(|&p| at(p)).collect();
        if points.is_empty() {
            continue;
        }
        // A line or tube that grows from the shapes before it, such as a
        // tuft at an ear's tip, but lies wholly where their mesh does not
        // reach (a sharp tip is meshed a little short of the 2D one)
        // starts instead at the nearest point their mesh has, so that it
        // meets them.
        let lead = match (&shape.geometry, stack.as_ref()) {
            (Geometry::Line(path) | Geometry::Tube { path, .. }, Some(s)) if !path.is_empty() => {
                let off = path.iter().all(|&p| s.at(at(p)).is_none());
                off.then(|| s.nearest(at(path[0]))).flatten()
            }
            // The same for a part's first line or tube and the body: a
            // stalk rooted on the outline where the body's mesh stops a
            // little short of it starts at the body's nearest point.
            (Geometry::Line(path) | Geometry::Tube { path, .. }, None) if !path.is_empty() => {
                let off = path.iter().all(|&p| cx.body.at(at(p)).is_none());
                let start = at(path[0]);
                off.then(|| cx.body.nearest(start))
                    .flatten()
                    .filter(|q| distance(*q, start) <= LEAD_REACH)
                    .map(|q| at((q[0], q[1])))
            }
            _ => None,
        };
        points.extend(lead);
        // A shape drawn over the body where the 3D body does not reach (a
        // sucker at a welded tentacle's thin tip, which the body's grid is
        // too coarse to keep) has nothing to rest on, and is left out.
        if part.order == DrawOrder::Over
            && !points.iter().any(|&p| {
                cx.body.at(p).is_some() || stack.as_ref().is_some_and(|s| s.at(p).is_some())
            })
        {
            continue;
        }
        let plane = if laid {
            let under = stack.as_ref();
            let height = |p: [f64; 2]| {
                let b = base(p);
                under.and_then(|s| s.at(p)).map_or(b, |z| z.max(b))
            };
            // A shape the creature stands on keeps its base on the floor:
            // it is turned about a vertical line only.
            let floor = points.iter().any(|p| p[1] > cx.cut);
            fit(&points, &height, floor)
        } else {
            Plane::flat(&points)
        };
        // The shape is stretched along the plane's slope before it is
        // built, so that turned into the plane it spans its 2D shape seen
        // from the front.
        let at_plane = |p: (f64, f64)| plane.along(at(p));
        let lead = lead.map(|p| plane.along(p));
        let Some(mut solid) = shape_solid(part, shape, cx.depth, cx.cut, &at_plane, lead) else {
            continue;
        };
        // A part drawn in front of the body stands half its first shape's
        // depth further forward where it lies over the body: as far as the
        // share of its first shape's points over the body, so a foot below
        // the body stays under it.
        let forward = *forward.get_or_insert_with(|| {
            if part.order == DrawOrder::Front {
                let over = points.iter().filter(|&&p| cx.body.at(p).is_some()).count();
                let share = over as f64 / points.len() as f64;
                0.5 * share
                    * solid
                        .mesh
                        .positions
                        .iter()
                        .map(|p| p[2])
                        .fold(0.0, f64::max)
            } else {
                0.0
            }
        });
        let first = built.is_empty();
        plane.turn(&mut solid.mesh, if first { forward } else { 0.0 });
        // A shape the plane leaves clear of what it is laid on, where that
        // surface falls away under it, is lowered until it rests on it.
        if laid {
            let under = stack.as_ref();
            let host = |p: [f64; 2]| -> Option<f64> {
                let body = if on_body {
                    cx.body
                        .at(p)
                        .map(|z| z + LIFT + if first { forward } else { 0.0 })
                } else {
                    None
                };
                let shapes = under.and_then(|s| s.at(p));
                match (body, shapes) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (a, b) => a.or(b),
                }
            };
            let gap = solid
                .mesh
                .positions
                .iter()
                .filter_map(|p| host([p[0], p[1]]).map(|h| p[2] - h))
                .fold(f64::INFINITY, f64::min);
            if gap.is_finite() && gap > 0.0 {
                for p in &mut solid.mesh.positions {
                    p[2] = (p[2] - gap) + 0.0;
                }
            }
        }
        let front = stack.get_or_insert_with(|| {
            let mut b = [0.0; 4];
            let mut all = Vec::new();
            for shape in &part.shapes {
                shape_points(shape, &mut all);
            }
            let stretched: Vec<[f64; 2]> = all.iter().map(|p| at((p[0], p[1]))).collect();
            if !stretched.is_empty() {
                b = [
                    stretched.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min) - 8.0,
                    stretched.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min) - 8.0,
                    stretched
                        .iter()
                        .map(|p| p[0])
                        .fold(f64::NEG_INFINITY, f64::max)
                        + 8.0,
                    stretched
                        .iter()
                        .map(|p| p[1])
                        .fold(f64::NEG_INFINITY, f64::max)
                        + 8.0,
                ];
            }
            Front::new(b)
        });
        front.add(&solid.mesh);
        built.push((k, colour_of(part, shape, fallback), solid));
    }
    // The spine lies on the first shape's plane: the body's front for a part
    // laid on it.
    let spine_z = spine
        .iter()
        .map(|&p| {
            if on_body {
                cx.body_at(at((p[0], p[1]))) + LIFT + forward.unwrap_or(0.0)
            } else {
                0.0
            }
        })
        .collect();
    (built, spine_z)
}

/// Builds one part, in the plane of the canvas as drawn; see the module
/// documentation.
fn build_one(cx: &Context, index: usize) -> Result<Built, MeshError> {
    let layout = cx.layout;
    let part = &layout.parts()[index];
    let spine = spine_of(part);
    let d = direction(&spine);
    let root = spine[0];
    let perched = layout.version() == Version::V4 && grown::perched(part);
    let tilted = matches!(part.order, DrawOrder::Behind | DrawOrder::Back) && !perched;
    // The part's lowest point decides whether it may tilt: one the creature
    // stands on is never tilted, from its 2D shapes alone.
    let mut points = Vec::new();
    for shape in &part.shapes {
        shape_points(shape, &mut points);
    }
    let lowest = points
        .iter()
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    let angle = if tilted && lowest < cx.cut - NO_TILT * cx.height {
        cx.depth.tilt(part.pair) * std::f64::consts::PI / 180.0
    } else {
        0.0
    };
    // A tilted part is stretched along its length by 1/cos of the tilt, so
    // that seen from the front it spans its 2D shapes.
    let stretch = 1.0 / math::cos(angle);
    let at = |p: (f64, f64)| -> [f64; 2] {
        let along = (p.0 - root[0]) * d[0] + (p.1 - root[1]) * d[1];
        let extra = along * (stretch - 1.0);
        [p.0 + d[0] * extra, p.1 + d[1] * extra]
    };
    let (built, spine_z) = if layout.version() == Version::V4 {
        let laid = grown::lay(cx, part, &spine, &at);
        (laid.built, laid.spine_z)
    } else {
        lay(cx, part, &spine, &at)
    };
    // A part drawn behind the body is set behind its middle, its root
    // tucked inside the body, and tilted about its root.
    let (front_ext, back_ext) = built
        .iter()
        .flat_map(|b| &b.2.mesh.positions)
        .fold((0.0_f64, 0.0_f64), |(f, b), p| (f.max(p[2]), b.max(-p[2])));
    let root_z = if tilted {
        let body = cx.body_at(root).max(0.0);
        // Its front at the root comes no further forward than the body's
        // front there allows, so the body hides its root, but no further
        // back than the body's middle, so a part rooted at the outline,
        // where the body is thin, still meets it.
        let mut z = ((TUCK * body - front_ext).min(0.0) - BEHIND * front_ext).max(-front_ext);
        if part.order == DrawOrder::Back {
            z -= back_ext;
        }
        z
    } else {
        0.0
    };
    let mut built: Vec<(usize, Rgb, Solid)> = built;
    // Tilted, a part may pass in front of or behind the body where the
    // body is thin near its outline: it is then moved along z as little as
    // makes it reach CONTACT into the body.
    let root_z = if tilted {
        for (_, _, solid) in &mut built {
            tilt(&mut solid.mesh, root, d, angle, root_z);
        }
        match contact_shift(cx, built.iter().map(|b| &b.2.mesh)) {
            Some(shift) => {
                move_deep(&mut built, shift);
                root_z + shift
            }
            // A part lying wholly off the body's mesh, rooted where the
            // body's outline narrows to a feature thinner than the body's
            // grid keeps, is joined to the body by a stem from its root to
            // the body's nearest point, inside the first shape's solid.
            None => {
                let to = cx.body.nearest(root).map(|q| {
                    let front = cx.body.at(q).unwrap_or(0.0);
                    let back = cx.back.at(q).map_or(front, |b| -b);
                    [q[0], q[1], 0.5 * (front + back)]
                });
                let stem = to.and_then(|to| stem([root[0], root[1], root_z], to));
                if let (Some(stem), Some(first)) = (stem, built.first_mut()) {
                    first.2 = joined(&first.2, &stem);
                }
                root_z
            }
        }
    } else {
        root_z
    };
    let root_z = if tilted && layout.version() == Version::V4 {
        root_z + grown::set_back(cx, &mut built)
    } else {
        root_z
    };
    let place = |p: [f64; 3]| -> [f64; 3] {
        if tilted {
            tilt_point(p, root, d, angle, root_z)
        } else {
            p
        }
    };
    // The spine in 3D.
    let spine3: Vec<[f64; 3]> = spine
        .iter()
        .zip(spine_z)
        .map(|(&p, z)| {
            let q = at((p[0], p[1]));
            place([q[0], q[1], z])
        })
        .collect();
    let mut pieces = Vec::new();
    for (shape, colour, solid) in built {
        let solid = if layout.version() == Version::V4 {
            grown::stood(solid, cx.cut)
        } else {
            clip_floor(&solid, cx.cut)
        };
        let Some(solid) = solid else {
            continue;
        };
        pieces.push(Piece {
            shape,
            colour,
            solid,
        });
    }
    // The eye a stalk carries: a ball at its tip, in the stalk's plane.
    let eye = part.stalk_eye.and_then(|e| {
        let eye = layout.stalk_eyes()[e];
        let centre = at(eye.centre);
        let middle = place([centre[0], centre[1], 0.0]);
        let centre = [middle[0], middle[1]];
        let mut solid = if layout.version() == Version::V4 {
            grown::ball(cx.detail, centre, eye.radius, EYE_DEPTH)?
        } else {
            ball(centre, eye.radius, EYE_DEPTH)?
        };
        for p in &mut solid.mesh.positions {
            p[2] = (p[2] + middle[2]) + 0.0;
        }
        let at_eye = [eye.centre.0, eye.centre.1];
        for q in &mut solid.mesh.projection {
            *q = [
                (q[0] - middle[0]) + at_eye[0],
                (q[1] - middle[1]) + at_eye[1],
            ];
        }
        Some(Eyeball {
            stalk_eye: e,
            centre: at_eye,
            solid,
        })
    });
    Ok(Built {
        layout: index,
        order: part.order,
        left: root[0] < layout.axis_x(),
        pieces,
        spine,
        spine3,
        eye,
    })
}

/// `built`, the part on the viewer's right of a mirrored pair, and its
/// mirror image across the axis as part `index`, whose eye, if it carries
/// one, is eye `eye` of [`Layout::stalk_eyes`] centred at `centre`.
fn mirrored(
    built: &Built,
    index: usize,
    eye: Option<(usize, [f64; 2])>,
    axis: f64,
) -> Result<(Built, Built), MeshError> {
    let mirror2 = |p: [f64; 2]| [2.0 * axis - p[0], p[1]];
    let mut first = built.clone();
    let mut twin = built.clone();
    twin.layout = index;
    twin.left = !built.left;
    for (a, b) in first.pieces.iter_mut().zip(&mut twin.pieces) {
        let [m, image] = mirror_pair(&a.solid.mesh, axis)?;
        a.solid.mesh = m;
        b.solid.mesh = image;
    }
    twin.spine = built.spine.iter().map(|&p| mirror2(p)).collect();
    twin.spine3 = built
        .spine3
        .iter()
        .map(|p| [2.0 * axis - p[0], p[1], p[2]])
        .collect();
    twin.eye = None;
    if let (Some(a), Some((stalk_eye, centre))) = (first.eye.as_mut(), eye) {
        let [m, mut image] = mirror_pair(&a.solid.mesh, axis)?;
        a.solid.mesh = m;
        // The image's middle lies at the mirror of the first eye's centre;
        // its drawing is centred on its own.
        let shift = mirror2(a.centre);
        for q in &mut image.projection {
            *q = [(q[0] - shift[0]) + centre[0], (q[1] - shift[1]) + centre[1]];
        }
        twin.eye = Some(Eyeball {
            stalk_eye,
            centre,
            solid: Solid {
                mesh: image,
                rough: a.solid.rough.clone(),
            },
        });
    }
    Ok((first, twin))
}

/// Whether the parts `a` and `b` are each other's mirror image about `axis`,
/// to what the drawing's rounding leaves.
pub(super) fn are_mirrored(a: &AnatomyPart, b: &AnatomyPart, axis: f64) -> bool {
    const NEAR: f64 = 0.25;
    let points = |part: &AnatomyPart| {
        let mut points = vec![[part.root.0, part.root.1]];
        for shape in &part.shapes {
            points.extend(samples(shape).iter().map(|p| [p.0, p.1]));
        }
        points
    };
    // A mirrored shape can have its points in another order.
    let (a, b) = (points(a), points(b));
    let mirrored = |p: &[f64; 2], q: &[f64; 2]| {
        (2.0 * axis - p[0] - q[0]).abs() < NEAR && (p[1] - q[1]).abs() < NEAR
    };
    a.len() == b.len() && a.iter().all(|p| b.iter().any(|q| mirrored(p, q)))
}

/// Every anatomy part as built, in layout order; see the module
/// documentation. A mirrored pair is built on the viewer's right and
/// mirrored to the left.
pub(super) fn build(cx: &Context) -> Result<Vec<Built>, MeshError> {
    let layout = cx.layout;
    let parts = layout.parts();
    let axis = layout.axis_x();
    let mut out: Vec<Option<Built>> = vec![None; parts.len()];
    let mut i = 0;
    while i < parts.len() {
        let twin = (i + 1 < parts.len() && parts[i + 1].pair == parts[i].pair).then_some(i + 1);
        // One limb of a pair can be the odd one, an ear that flops or a
        // broken horn. A grown creature has it as it is drawn.
        let twin = twin.filter(|&j| {
            layout.version() != Version::V4 || are_mirrored(&parts[i], &parts[j], axis)
        });
        match twin {
            Some(j) => {
                // Build the one on the viewer's right and mirror it.
                let (right, left) = if parts[i].root.0 >= axis {
                    (i, j)
                } else {
                    (j, i)
                };
                let built = build_one(cx, right)?;
                let eye = parts[left].stalk_eye.map(|e| {
                    let c = layout.stalk_eyes()[e].centre;
                    (e, [c.0, c.1])
                });
                let (first, image) = mirrored(&built, left, eye, axis)?;
                out[right] = Some(first);
                out[left] = Some(image);
                i += 2;
            }
            None => {
                out[i] = Some(build_one(cx, i)?);
                i += 1;
            }
        }
    }
    let mut out: Vec<Built> = out.into_iter().flatten().collect();
    if layout.version() == Version::V4 {
        grown::order(cx, &mut out);
    }
    Ok(out)
}
