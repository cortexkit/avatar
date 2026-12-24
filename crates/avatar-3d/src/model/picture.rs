//! Where a creature's own 2D picture lies at rest: the square
//! `avatar::render_image` draws, the ink the drawing puts in it, and how
//! the drawing's units map to model space.
//!
//! Every builder makes its 3D creature from the same 2D drawing, mapping
//! a drawing point (x, y), y down, to the model point
//! `scale · (x − origin x, origin y − y)` in the front plane; [`Picture`]
//! carries that map in this one form for every type, beside the drawing's
//! canvas and its ink. The ink is worked out from the neutral tree's
//! geometry, never from pixels ([`tree_ink`]).

use std::fmt;
use std::sync::Arc;

use avatar_svg::wild::math;
use avatar_svg::{
    Effect, Paint, Primitive, RenderTree, Role, Segment, Shape, StrokeCap, StrokeJoin, TransformOp,
};

/// Tree coordinates per canvas unit: a render tree's coordinates are a
/// hundred times finer than its canvas.
const COORDS_PER_CANVAS_UNIT: f64 = 100.0;

/// The SVG default miter limit: a miter join reaches at most this many
/// half stroke widths from its corner, and is cut flat (beveled) past it.
const MITER_LIMIT: f64 = 4.0;

/// A creature's 2D picture at rest, in the neutral mood, and where it lies
/// in model space.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Picture {
    /// The drawing's canvas edge in drawing units: the square
    /// `render_image` maps onto the image (240 for most types, 200 for a
    /// Knitted toy, 24 for a Pixel critter).
    pub canvas: f64,
    /// The cells across the canvas when the drawing is a pixel grid. The
    /// rasterizer then draws each cell a whole number of pixels wide, the
    /// cells together centred in the image ([`Self::ink_in_square`]).
    pub pixel_grid: Option<u32>,
    /// The box round everything the neutral drawing paints but its ground
    /// shadow, in drawing units, y down: left, top, right, bottom
    /// ([`tree_ink`]).
    pub ink: [f64; 4],
    /// The ellipse of the drawing's ground shadow, in drawing units, y
    /// down: its middle, then its radii across and down. `None` when the
    /// drawing has none.
    pub shadow: Option<[f64; 4]>,
    /// Model units per drawing unit.
    pub scale: f64,
    /// The drawing point at model x = 0, y = 0: on the creature's axis, on
    /// the floor.
    pub origin: [f64; 2],
}

impl Picture {
    /// The picture of `tree`, a creature's neutral drawing, whose builder
    /// maps a drawing point (x, y) to the model point
    /// `scale · (x − origin[0], origin[1] − y)`. `None` when the tree
    /// paints nothing but its ground shadow.
    pub fn from_tree(tree: &RenderTree, scale: f64, origin: [f64; 2]) -> Option<Self> {
        Some(Self {
            canvas: f64::from(tree.canvas),
            pixel_grid: tree.pixel_grid,
            ink: tree_ink(tree)?,
            shadow: tree_shadow(tree),
            scale,
            origin,
        })
    }

    /// The model x and y (in the front plane, z = 0) of a drawing point.
    pub fn to_model(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        [
            self.scale * (x - self.origin[0]),
            self.scale * (self.origin[1] - y),
        ]
    }

    /// The picture's square in model space: the model x of its left edge,
    /// the model y of its top edge and its edge in model units.
    pub fn square_in_model(&self) -> [f64; 3] {
        let [left, top] = self.to_model([0.0, 0.0]);
        [left, top, self.scale * self.canvas]
    }

    /// The ink box as shares of the picture's square, y down: left, top,
    /// right, bottom, each from 0 at the square's left or top edge to 1 at
    /// its right or bottom edge. `size_px` is the edge in pixels the
    /// picture is drawn at; it matters only for a pixel grid, which the
    /// rasterizer draws `size_px / cells` pixels a cell (rounded down) and
    /// centres, the odd leftover pixel to the right and bottom. `None`, or
    /// a size below one pixel a cell, maps the whole canvas onto the square.
    pub fn ink_in_square(&self, size_px: Option<u32>) -> [f64; 4] {
        let grid = self.pixel_grid.zip(size_px).and_then(|(cells, size)| {
            let cell_px = size.checked_div(cells)?;
            (cell_px > 0).then(|| {
                let drawing = f64::from(cell_px * cells);
                let margin = f64::from((size - cell_px * cells) / 2);
                (f64::from(size), drawing, margin)
            })
        });
        self.ink.map(|v| match grid {
            Some((size, drawing, margin)) => (margin + v / self.canvas * drawing) / size,
            None => v / self.canvas,
        })
    }
}

/// What works out a model's [`Picture`] when it is first asked for
/// ([`super::Model::picture`]): drawing the 2D tree takes longer than some
/// builds' budgets allow, and only a creature fitted to its picture on the
/// stage needs it.
#[derive(Clone)]
pub(crate) struct PictureSource(Arc<dyn Fn() -> Option<Picture> + Send + Sync>);

impl PictureSource {
    pub fn new(draw: impl Fn() -> Option<Picture> + Send + Sync + 'static) -> Self {
        Self(Arc::new(draw))
    }

    pub fn picture(&self) -> Option<Picture> {
        (self.0)()
    }
}

impl fmt::Debug for PictureSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PictureSource")
    }
}

/// The box round everything `tree` paints but its ground shadow, in
/// canvas units, y down: left, top, right, bottom; `None` when it paints
/// nothing else.
///
/// Each primitive's box is its geometry after its transform, the true
/// extremes of every cubic included, grown by its stroke: half the
/// stroke's width round every point of the path, as the transform
/// stretches it, the tip of each miter join within the miter limit, and
/// the corners of each square cap. A clip or a mask cuts the box to the
/// box round the clip or the mask's shapes. A primitive that paints
/// nothing (no fill and no stroke, or opacity 0) adds nothing.
pub fn tree_ink(tree: &RenderTree) -> Option<[f64; 4]> {
    union(
        tree.primitives
            .iter()
            .filter(|p| p.role != Some(Role::GroundShadow))
            .filter_map(primitive_ink),
    )
}

/// The ground shadow `tree` draws, an ellipse no transform turns, in canvas
/// units, y down: its middle, then its radii across and down.
fn tree_shadow(tree: &RenderTree) -> Option<[f64; 4]> {
    let shadow = tree
        .primitives
        .iter()
        .find(|p| p.role == Some(Role::GroundShadow))?;
    let &Shape::Ellipse { cx, cy, rx, ry } = &shadow.shape else {
        return None;
    };
    let map = Affine::of(shadow.transform.as_ref().map_or(&[][..], |t| &t.ops));
    let [x, y] = map.apply([cx as f64, cy as f64]);
    Some([x, y, map.a * rx as f64, map.d * ry as f64])
}

/// The box round what `primitive` paints, in canvas units.
fn primitive_ink(primitive: &Primitive) -> Option<[f64; 4]> {
    if primitive.opacity.is_some_and(|o| o.0 == 0) {
        return None;
    }
    let fills = !matches!(primitive.paint, Paint::None);
    let stroke = primitive.stroke.filter(|s| s.width > 0);
    if !fills && stroke.is_none() {
        return None;
    }
    let map = Affine::of(primitive.transform.as_ref().map_or(&[][..], |t| &t.ops));
    let mut extent = Extent::new();
    add_shape(&mut extent, &primitive.shape, &map);
    if let Some(stroke) = stroke {
        let half = stroke.width as f64 / 2.0;
        let (rx, ry) = map.unit_reach();
        extent.grow(half * rx, half * ry);
        for tip in stroke_tips(&primitive.shape, half, stroke.join, stroke.cap) {
            extent.add(map.apply(tip));
        }
    }
    let mut ink = extent.boxed()?;
    if let Some(clip) = &primitive.clip {
        let mut clipped = Extent::new();
        add_shape(&mut clipped, clip, &map);
        ink = intersect(ink, clipped.boxed()?)?;
    }
    for effect in &primitive.effects {
        if let Effect::Masked { mask } = effect {
            ink = intersect(ink, union(mask.iter().filter_map(primitive_ink))?)?;
        }
    }
    Some(ink)
}

/// The smallest box holding every one of `boxes`.
fn union(boxes: impl IntoIterator<Item = [f64; 4]>) -> Option<[f64; 4]> {
    boxes.into_iter().reduce(|a, b| {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    })
}

/// The overlap of two boxes, or `None` when they do not meet.
fn intersect(a: [f64; 4], b: [f64; 4]) -> Option<[f64; 4]> {
    let c = [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ];
    (c[0] <= c[2] && c[1] <= c[3]).then_some(c)
}

/// An affine map `(x, y) -> (a x + c y + e, b x + d y + f)` from tree
/// units to canvas units, as SVG's `matrix(a b c d e f)`.
#[derive(Clone, Copy, Debug)]
struct Affine {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Affine {
    const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    /// The map of a chain of operations, listed outermost first as SVG
    /// lists them, then from tree units to canvas units. It is composed in
    /// f64 rather than the fixed point `avatar_svg::Transform::affine`
    /// uses, so a translation is not rounded on the way.
    fn of(ops: &[TransformOp]) -> Self {
        let unit = 1.0 / COORDS_PER_CANVAS_UNIT;
        let to_canvas = Affine {
            a: unit,
            d: unit,
            ..Self::IDENTITY
        };
        ops.iter()
            .fold(to_canvas, |chain, op| chain.then(Self::op(*op)))
    }

    fn op(op: TransformOp) -> Self {
        let q32 = |value: i64| value as f64 / (1_u64 << 32) as f64;
        match op {
            TransformOp::Translate { tx, ty } => Affine {
                e: tx as f64,
                f: ty as f64,
                ..Self::IDENTITY
            },
            TransformOp::Scale { sx, sy } => Affine {
                a: q32(sx.0),
                d: q32(sy.0),
                ..Self::IDENTITY
            },
            TransformOp::Rotate { angle, cx, cy } => {
                let theta = f64::from(angle.0) / 65_536.0 * std::f64::consts::TAU;
                let (sin, cos) = (math::sin(theta), math::cos(theta));
                let (cx, cy) = (cx as f64, cy as f64);
                Affine {
                    a: cos,
                    b: sin,
                    c: -sin,
                    d: cos,
                    e: cx - cos * cx + sin * cy,
                    f: cy - sin * cx - cos * cy,
                }
            }
        }
    }

    /// This map applied after `inner`.
    fn then(self, inner: Affine) -> Affine {
        Affine {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    fn apply(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        [
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        ]
    }

    /// How far a circle of radius 1 reaches along x and along y once mapped.
    fn unit_reach(&self) -> (f64, f64) {
        (
            (self.a * self.a + self.c * self.c).sqrt(),
            (self.b * self.b + self.d * self.d).sqrt(),
        )
    }
}

/// A box being grown, in canvas units.
struct Extent {
    lo: [f64; 2],
    hi: [f64; 2],
}

impl Extent {
    fn new() -> Self {
        Self {
            lo: [f64::INFINITY; 2],
            hi: [f64::NEG_INFINITY; 2],
        }
    }

    fn add(&mut self, p: [f64; 2]) {
        for k in 0..2 {
            self.lo[k] = self.lo[k].min(p[k]);
            self.hi[k] = self.hi[k].max(p[k]);
        }
    }

    /// Grows a box that holds something by `x` either side and `y` above
    /// and below.
    fn grow(&mut self, x: f64, y: f64) {
        if self.lo[0] <= self.hi[0] {
            self.lo = [self.lo[0] - x, self.lo[1] - y];
            self.hi = [self.hi[0] + x, self.hi[1] + y];
        }
    }

    fn boxed(&self) -> Option<[f64; 4]> {
        (self.lo[0] <= self.hi[0]).then_some([self.lo[0], self.lo[1], self.hi[0], self.hi[1]])
    }
}

/// Adds what `shape` covers, mapped by `map`, before any stroke.
fn add_shape(extent: &mut Extent, shape: &Shape, map: &Affine) {
    match shape {
        Shape::Path { segments, .. } => add_segments(extent, segments, map),
        Shape::CompoundPath { subpaths, .. } => {
            for subpath in subpaths {
                add_segments(extent, &subpath.segments, map);
            }
        }
        &Shape::Circle { cx, cy, r } => add_ellipse(extent, map, (cx, cy), (r, r)),
        &Shape::Ellipse { cx, cy, rx, ry } => add_ellipse(extent, map, (cx, cy), (rx, ry)),
        &Shape::Rect { x, y, w, h } => {
            for (px, py) in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
                extent.add(map.apply([px as f64, py as f64]));
            }
        }
    }
}

/// Adds a path's points and the true extremes of its cubics, mapped.
fn add_segments(extent: &mut Extent, segments: &[Segment], map: &Affine) {
    let mut current = [0.0; 2];
    for segment in segments {
        match *segment {
            Segment::MoveTo { x, y } | Segment::LineTo { x, y } => {
                current = map.apply([x as f64, y as f64]);
                extent.add(current);
            }
            Segment::CubicTo {
                cp1x,
                cp1y,
                cp2x,
                cp2y,
                x,
                y,
            } => {
                let c1 = map.apply([cp1x as f64, cp1y as f64]);
                let c2 = map.apply([cp2x as f64, cp2y as f64]);
                let end = map.apply([x as f64, y as f64]);
                let xs = cubic_extremes(current[0], c1[0], c2[0], end[0]);
                let ys = cubic_extremes(current[1], c1[1], c2[1], end[1]);
                for (x, y) in xs.into_iter().zip(ys) {
                    // Each axis's extremes are found on their own; the
                    // pairing is arbitrary, but each value lands on its axis.
                    extent.add([x, y]);
                }
                current = end;
            }
        }
    }
}

/// The values a cubic Bezier coordinate takes at its ends and where its
/// derivative is 0 inside the curve, padded with its end values: its least
/// and greatest values are among them.
fn cubic_extremes(p0: f64, c1: f64, c2: f64, p3: f64) -> [f64; 4] {
    let a = p3 - 3.0 * c2 + 3.0 * c1 - p0;
    let b = 2.0 * (c2 - 2.0 * c1 + p0);
    let c = c1 - p0;
    let at = |t: f64| {
        let v = 1.0 - t;
        v * v * v * p0 + 3.0 * v * v * t * c1 + 3.0 * v * t * t * c2 + t * t * t * p3
    };
    let mut out = [p0, p3, p0, p3];
    let mut roots = Vec::with_capacity(2);
    if a.abs() < 1e-12 {
        if b.abs() > 1e-12 {
            roots.push(-c / b);
        }
    } else {
        let disc = b * b - 4.0 * a * c;
        if disc >= 0.0 {
            let sq = disc.sqrt();
            roots.push((-b + sq) / (2.0 * a));
            roots.push((-b - sq) / (2.0 * a));
        }
    }
    for (slot, t) in roots
        .into_iter()
        .filter(|t| *t > 0.0 && *t < 1.0)
        .enumerate()
    {
        out[2 + slot] = at(t);
    }
    out
}

/// Adds the extremes of the ellipse with centre `centre` and radii `radii`,
/// in tree units, once mapped.
fn add_ellipse(extent: &mut Extent, map: &Affine, centre: (i64, i64), radii: (i64, i64)) {
    let [cx, cy] = map.apply([centre.0 as f64, centre.1 as f64]);
    let (rx, ry) = (radii.0 as f64, radii.1 as f64);
    let reach_x = ((map.a * rx) * (map.a * rx) + (map.c * ry) * (map.c * ry)).sqrt();
    let reach_y = ((map.b * rx) * (map.b * rx) + (map.d * ry) * (map.d * ry)).sqrt();
    extent.add([cx - reach_x, cy - reach_y]);
    extent.add([cx + reach_x, cy + reach_y]);
}

/// The points of a stroke's outline that reach further than half its
/// width from the path, in the shape's own units: the tip of every miter
/// join within the miter limit, and the outer corners of every square cap
/// of an open contour. A circle, an ellipse or a rectangle has none: a
/// rectangle's miter tips are the corners of its box grown by half the
/// width.
fn stroke_tips(shape: &Shape, half: f64, join: StrokeJoin, cap: StrokeCap) -> Vec<[f64; 2]> {
    let mut tips = Vec::new();
    let mut contour = |segments: &[Segment], closed: bool| {
        let pieces = pieces(segments, closed);
        let n = pieces.len();
        if n == 0 {
            return;
        }
        if join == StrokeJoin::Miter {
            let joins = if closed { n } else { n - 1 };
            for i in 0..joins {
                let (a, b) = (&pieces[i], &pieces[(i + 1) % n]);
                if let Some(tip) = miter_tip(a.end, a.out, b.into, half) {
                    tips.push(tip);
                }
            }
        }
        if cap == StrokeCap::Square && !closed {
            let (first, last) = (&pieces[0], &pieces[n - 1]);
            square_cap(
                &mut tips,
                first.start,
                [-first.into[0], -first.into[1]],
                half,
            );
            square_cap(&mut tips, last.end, last.out, half);
        }
    };
    match shape {
        Shape::Path {
            segments, closed, ..
        } => contour(segments, *closed),
        Shape::CompoundPath { subpaths, .. } => {
            for subpath in subpaths {
                contour(&subpath.segments, subpath.closed);
            }
        }
        _ => {}
    }
    tips
}

/// One drawn piece of a contour: where it starts and ends, and its unit
/// direction leaving its start and arriving at its end.
struct Piece {
    start: [f64; 2],
    end: [f64; 2],
    into: [f64; 2],
    out: [f64; 2],
}

/// The pieces of a contour, leaving out those of no length, whose
/// direction is undefined, and for a closed contour the straight line
/// that closes it, unless its last point is its first.
fn pieces(segments: &[Segment], closed: bool) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut current = [0.0; 2];
    for segment in segments {
        match *segment {
            Segment::MoveTo { x, y } => current = [x as f64, y as f64],
            Segment::LineTo { x, y } => {
                let end = [x as f64, y as f64];
                if let Some(d) = direction(current, end) {
                    out.push(Piece {
                        start: current,
                        end,
                        into: d,
                        out: d,
                    });
                }
                current = end;
            }
            Segment::CubicTo {
                cp1x,
                cp1y,
                cp2x,
                cp2y,
                x,
                y,
            } => {
                let (c1, c2) = ([cp1x as f64, cp1y as f64], [cp2x as f64, cp2y as f64]);
                let end = [x as f64, y as f64];
                // A control point on its end point leaves the tangent to
                // the next point along.
                let into = direction(current, c1)
                    .or_else(|| direction(current, c2))
                    .or_else(|| direction(current, end));
                let out_dir = direction(c2, end)
                    .or_else(|| direction(c1, end))
                    .or_else(|| direction(current, end));
                if let (Some(into), Some(out_dir)) = (into, out_dir) {
                    out.push(Piece {
                        start: current,
                        end,
                        into,
                        out: out_dir,
                    });
                }
                current = end;
            }
        }
    }
    if let (true, Some(first), Some(last)) = (closed, out.first(), out.last()) {
        let (start, end) = (first.start, last.end);
        if let Some(d) = direction(end, start) {
            out.push(Piece {
                start: end,
                end: start,
                into: d,
                out: d,
            });
        }
    }
    out
}

/// The unit direction from `a` to `b`, or `None` when they coincide.
fn direction(a: [f64; 2], b: [f64; 2]) -> Option<[f64; 2]> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
    (l > 0.0).then(|| [d[0] / l, d[1] / l])
}

/// The tip of a miter join at `corner`, arriving along `t1` and leaving
/// along `t2`, half the stroke `half` wide, or `None` when the join is
/// beveled past the miter limit or the path runs straight on.
fn miter_tip(corner: [f64; 2], t1: [f64; 2], t2: [f64; 2], half: f64) -> Option<[f64; 2]> {
    // The miter reaches half / sin(θ/2) from the corner, θ the angle
    // between the two pieces at the corner, along the bisector outside
    // the turn, t1 − t2.
    let sin_half = ((1.0 + t1[0] * t2[0] + t1[1] * t2[1]) / 2.0)
        .max(0.0)
        .sqrt();
    if sin_half * MITER_LIMIT < 1.0 {
        return None;
    }
    let outward = direction(t2, t1)?;
    let reach = half / sin_half;
    Some([
        corner[0] + outward[0] * reach,
        corner[1] + outward[1] * reach,
    ])
}

/// Adds the two outer corners of a square cap at `end`, the contour
/// leaving along `out`.
fn square_cap(tips: &mut Vec<[f64; 2]>, end: [f64; 2], out: [f64; 2], half: f64) {
    let normal = [-out[1], out[0]];
    for side in [-1.0, 1.0] {
        tips.push([
            end[0] + half * (out[0] + side * normal[0]),
            end[1] + half * (out[1] + side * normal[1]),
        ]);
    }
}

#[cfg(test)]
mod tests {
    use avatar_svg::{FillRule, Rgb, Stroke, Transform, Q32};

    use super::*;

    fn primitive(shape: Shape, stroke: Option<Stroke>) -> Primitive {
        Primitive {
            shape,
            transform: None,
            paint: Paint::Solid {
                color: Rgb { r: 1, g: 2, b: 3 },
            },
            stroke,
            opacity: None,
            clip: None,
            effects: Vec::new(),
            label: String::new(),
            role: None,
        }
    }

    fn tree(primitives: Vec<Primitive>) -> RenderTree {
        RenderTree {
            canvas: 240,
            background: None,
            pixel_grid: None,
            primitives,
        }
    }

    fn close(a: [f64; 4], b: [f64; 4]) -> bool {
        (0..4).all(|k| (a[k] - b[k]).abs() < 1e-9)
    }

    fn stroke(width: i64, join: StrokeJoin, cap: StrokeCap) -> Stroke {
        Stroke {
            color: Rgb { r: 0, g: 0, b: 0 },
            width,
            cap,
            join,
        }
    }

    #[test]
    fn the_ground_shadow_and_what_paints_nothing_are_left_out() {
        let mut shadow = primitive(
            Shape::Ellipse {
                cx: 12_000,
                cy: 23_000,
                rx: 9_000,
                ry: 600,
            },
            None,
        );
        shadow.role = Some(Role::GroundShadow);
        let mut unpainted = primitive(
            Shape::Rect {
                x: 0,
                y: 0,
                w: 24_000,
                h: 24_000,
            },
            None,
        );
        unpainted.paint = Paint::None;
        let mut clear = unpainted.clone();
        clear.paint = Paint::Solid {
            color: Rgb { r: 0, g: 0, b: 0 },
        };
        clear.opacity = Some(Q32(0));
        let body = primitive(
            Shape::Circle {
                cx: 12_000,
                cy: 10_000,
                r: 5_000,
            },
            None,
        );
        assert!(close(
            tree_ink(&tree(vec![shadow, unpainted, clear, body])).unwrap(),
            [70.0, 50.0, 170.0, 150.0]
        ));
    }

    #[test]
    fn a_curve_reaches_its_true_apex_and_a_round_stroke_half_its_width_past_it() {
        // From (0, 0) to (10, 0) with control points (0, 8) and (10, 8):
        // the apex is at y = 6.
        let curve = Shape::Path {
            segments: vec![
                Segment::MoveTo { x: 0, y: 0 },
                Segment::CubicTo {
                    cp1x: 0,
                    cp1y: 800,
                    cp2x: 1_000,
                    cp2y: 800,
                    x: 1_000,
                    y: 0,
                },
            ],
            closed: false,
            fill_rule: FillRule::NonZero,
        };
        let line = primitive(
            curve,
            Some(stroke(200, StrokeJoin::Round, StrokeCap::Round)),
        );
        assert!(close(
            tree_ink(&tree(vec![line])).unwrap(),
            [-1.0, -1.0, 11.0, 7.0]
        ));
    }

    #[test]
    fn a_sharp_miter_join_reaches_its_tip_and_a_sharper_one_is_beveled() {
        // A spike pointing up at (0, 0), its arms running down to either
        // side.
        let spike = |angle_y: i64| Shape::Path {
            segments: vec![
                Segment::MoveTo {
                    x: -577,
                    y: angle_y,
                },
                Segment::LineTo { x: 0, y: 0 },
                Segment::LineTo { x: 577, y: angle_y },
            ],
            closed: false,
            fill_rule: FillRule::NonZero,
        };
        let miter = primitive(
            spike(1_000),
            Some(stroke(200, StrokeJoin::Miter, StrokeCap::Butt)),
        );
        let ink = tree_ink(&tree(vec![miter])).unwrap();
        // sin(30°) = 1/2 of a 60° join: the tip is 2 half widths up.
        assert!((ink[1] + 2.0).abs() < 1e-3, "{ink:?}");
        // A spike of about 2° is past the limit and beveled: half a width
        // round its point at most.
        let needle = primitive(
            spike(30_000),
            Some(stroke(200, StrokeJoin::Miter, StrokeCap::Butt)),
        );
        let ink = tree_ink(&tree(vec![needle])).unwrap();
        assert!((ink[1] + 1.0).abs() < 1e-9, "{ink:?}");
    }

    #[test]
    fn a_clip_cuts_the_box_and_a_transform_moves_it() {
        let mut clipped = primitive(
            Shape::Rect {
                x: 0,
                y: 0,
                w: 10_000,
                h: 10_000,
            },
            None,
        );
        clipped.clip = Some(Shape::Rect {
            x: 2_000,
            y: 3_000,
            w: 1_000,
            h: 1_000,
        });
        clipped.transform = Some(Transform {
            ops: vec![TransformOp::Translate { tx: 500, ty: -500 }],
        });
        assert!(close(
            tree_ink(&tree(vec![clipped])).unwrap(),
            [25.0, 25.0, 35.0, 35.0]
        ));
    }

    #[test]
    fn a_pixel_grid_is_centred_in_whole_pixels_a_cell() {
        let picture = Picture {
            canvas: 24.0,
            pixel_grid: Some(24),
            ink: [0.0, 12.0, 24.0, 24.0],
            shadow: None,
            scale: 1.0,
            origin: [12.0, 24.0],
        };
        // 100 px: 4 px a cell, 96 px drawn, 2 px margin on each side.
        let ink = picture.ink_in_square(Some(100));
        assert!(close(ink, [0.02, 0.5, 0.98, 0.98]), "{ink:?}");
        // 288 px: 12 px a cell, no margin.
        assert!(close(
            picture.ink_in_square(Some(288)),
            [0.0, 0.5, 1.0, 1.0]
        ));
        // Below one pixel a cell, and with no size, the canvas fills it.
        assert!(close(picture.ink_in_square(Some(20)), [0.0, 0.5, 1.0, 1.0]));
        assert!(close(picture.ink_in_square(None), [0.0, 0.5, 1.0, 1.0]));
    }
}
