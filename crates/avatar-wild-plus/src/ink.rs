//! Where drawn primitives put ink on the canvas, worked out from their
//! geometry rather than from pixels, and the affine maps their transform
//! chains make.
//!
//! A path's bounds come from its curves' true extremes (the roots of each
//! cubic's derivative) after the primitive's transform, and a circle's or an
//! ellipse's from the transformed ellipse's extremes. A stroke grows them by
//! the farthest its outline can reach from the path: half its width, times
//! the miter limit for a miter join (4, the SVG default, which the
//! serializer never overrides) or times the square root of two for square
//! caps, as the transform scales it. Clips and masks are ignored, so the
//! bounds hold whatever the primitive is clipped to. This is the measure
//! the wild type's layout uses for its face box.

use avatar_svg::wild::layout::Bounds;
use avatar_svg::wild::math;
use avatar_svg::{Primitive, Segment, Shape, StrokeCap, StrokeJoin, TransformOp};

/// Tree coordinates per canvas unit.
const UNIT: f64 = 100.0;

/// The SVG default miter limit: a miter join reaches at most this many half
/// stroke widths from the path.
const MITER_LIMIT: f64 = 4.0;

/// An affine map `(x, y) -> (a x + c y + e, b x + d y + f)` in tree units,
/// as SVG's `matrix(a b c d e f)`.
#[derive(Clone, Copy, Debug)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    /// The map of a primitive's transform chain, in f64 rather than the
    /// fixed-point composition `avatar_svg::Transform::affine` makes, so that
    /// a translation is not rounded on the way.
    pub fn of(primitive: &Primitive) -> Self {
        Self::of_ops(
            primitive
                .transform
                .as_ref()
                .map_or(&[][..], |transform| &transform.ops[..]),
        )
    }

    /// The map of a chain of operations, listed outermost first as SVG
    /// lists them.
    pub fn of_ops(ops: &[TransformOp]) -> Self {
        ops.iter()
            .fold(Self::IDENTITY, |chain, op| chain.then(Self::op(*op)))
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

    /// This map applied after `inner`: SVG lists a chain outermost first,
    /// so each later operation is applied to a point before the earlier.
    pub fn then(self, inner: Affine) -> Affine {
        Affine {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    pub fn apply(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    /// How far a circle of radius 1 reaches along x and along y once mapped.
    fn unit_reach(&self) -> (f64, f64) {
        (
            (self.a * self.a + self.c * self.c).sqrt(),
            (self.b * self.b + self.d * self.d).sqrt(),
        )
    }
}

/// Bounds accumulated in tree units.
struct Extent {
    min: (f64, f64),
    max: (f64, f64),
}

impl Extent {
    fn new() -> Self {
        Extent {
            min: (f64::MAX, f64::MAX),
            max: (f64::MIN, f64::MIN),
        }
    }

    fn add(&mut self, (x, y): (f64, f64)) {
        self.min = (self.min.0.min(x), self.min.1.min(y));
        self.max = (self.max.0.max(x), self.max.1.max(y));
    }

    fn add_cubic(&mut self, p0: (f64, f64), c1: (f64, f64), c2: (f64, f64), p3: (f64, f64)) {
        let xs = cubic_extremes(p0.0, c1.0, c2.0, p3.0);
        let ys = cubic_extremes(p0.1, c1.1, c2.1, p3.1);
        for (x, y) in xs.into_iter().zip(ys) {
            // Each coordinate's extremes are found on its own; the pairing
            // is arbitrary, but every value lands in the right axis.
            self.min = (self.min.0.min(x), self.min.1.min(y));
            self.max = (self.max.0.max(x), self.max.1.max(y));
        }
    }

    fn is_empty(&self) -> bool {
        self.min.0 > self.max.0
    }
}

/// The values a cubic Bezier coordinate takes at its ends and at the roots
/// of its derivative inside the curve, padded with its end values: the
/// curve's least and greatest values are among them.
fn cubic_extremes(p0: f64, c1: f64, c2: f64, p3: f64) -> [f64; 4] {
    let a = p3 - 3.0 * c2 + 3.0 * c1 - p0;
    let b = 2.0 * (c2 - 2.0 * c1 + p0);
    let c = c1 - p0;
    let eval = |t: f64| {
        let v = 1.0 - t;
        v * v * v * p0 + 3.0 * v * v * t * c1 + 3.0 * v * t * t * c2 + t * t * t * p3
    };
    let mut out = [p0, p3, p0, p3];
    let mut roots: Vec<f64> = Vec::with_capacity(2);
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
        out[2 + slot] = eval(t);
    }
    out
}

/// The bounds of `shape` mapped by `map`, before any stroke, in canvas
/// units. `None` for a path with no points.
fn shape_bounds(shape: &Shape, map: &Affine) -> Option<Bounds> {
    let mut extent = Extent::new();
    let to = |x: i64, y: i64| map.apply((x as f64, y as f64));
    let mut add_segments = |segments: &[Segment]| {
        let mut current = (0.0, 0.0);
        for segment in segments {
            match *segment {
                Segment::MoveTo { x, y } | Segment::LineTo { x, y } => {
                    current = to(x, y);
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
                    let end = to(x, y);
                    extent.add_cubic(current, to(cp1x, cp1y), to(cp2x, cp2y), end);
                    current = end;
                }
            }
        }
    };
    match shape {
        Shape::Path { segments, .. } => add_segments(segments),
        Shape::CompoundPath { subpaths, .. } => {
            for subpath in subpaths {
                add_segments(&subpath.segments);
            }
        }
        &Shape::Circle { cx, cy, r } => add_ellipse(&mut extent, map, (cx, cy), (r, r)),
        &Shape::Ellipse { cx, cy, rx, ry } => add_ellipse(&mut extent, map, (cx, cy), (rx, ry)),
        &Shape::Rect { x, y, w, h } => {
            for corner in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
                extent.add(to(corner.0, corner.1));
            }
        }
    }
    (!extent.is_empty()).then_some(Bounds {
        left: extent.min.0 / UNIT,
        top: extent.min.1 / UNIT,
        right: extent.max.0 / UNIT,
        bottom: extent.max.1 / UNIT,
    })
}

/// The bounds of everything `primitive` paints, in canvas units: its
/// geometry after its transform, grown by its stroke, if it has one.
pub fn ink_bounds(primitive: &Primitive) -> Option<Bounds> {
    let map = Affine::of(primitive);
    let bounds = shape_bounds(&primitive.shape, &map)?;
    let Some(stroke) = primitive.stroke else {
        return Some(bounds);
    };
    let reach = if stroke.join == StrokeJoin::Miter {
        MITER_LIMIT
    } else if stroke.cap == StrokeCap::Square {
        std::f64::consts::SQRT_2
    } else {
        1.0
    };
    let half = stroke.width as f64 / 2.0 * reach / UNIT;
    let (gx, gy) = map.unit_reach();
    Some(Bounds {
        left: bounds.left - half * gx,
        top: bounds.top - half * gy,
        right: bounds.right + half * gx,
        bottom: bounds.bottom + half * gy,
    })
}

/// Adds the extremes of the ellipse with centre `centre` and radii `radii`,
/// both in tree units, once `map` has been applied to it.
fn add_ellipse(extent: &mut Extent, map: &Affine, centre: (i64, i64), radii: (i64, i64)) {
    let (cx, cy) = map.apply((centre.0 as f64, centre.1 as f64));
    let (rx, ry) = (radii.0 as f64, radii.1 as f64);
    // The mapped ellipse reaches sqrt((a rx)^2 + (c ry)^2) either side of
    // its centre along x, and likewise along y.
    let reach_x = ((map.a * rx) * (map.a * rx) + (map.c * ry) * (map.c * ry)).sqrt();
    let reach_y = ((map.b * rx) * (map.b * rx) + (map.d * ry) * (map.d * ry)).sqrt();
    extent.add((cx - reach_x, cy - reach_y));
    extent.add((cx + reach_x, cy + reach_y));
}

/// The smallest box holding every one of `bounds`, or `None` for none.
pub fn union(bounds: impl IntoIterator<Item = Bounds>) -> Option<Bounds> {
    bounds.into_iter().reduce(|a, b| Bounds {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::{
        ellipse, filled, lined, rotate, round_stroke, scale, stroke, translate, PathB,
    };
    use avatar_svg::{Rgb, Transform};

    const WHITE: Rgb = Rgb {
        r: 255,
        g: 255,
        b: 255,
    };

    fn close(a: Bounds, b: Bounds) -> bool {
        (a.left - b.left).abs() < 1e-9
            && (a.top - b.top).abs() < 1e-9
            && (a.right - b.right).abs() < 1e-9
            && (a.bottom - b.bottom).abs() < 1e-9
    }

    #[test]
    fn a_quadratic_arc_reaches_its_true_apex_not_its_control_point() {
        // The curve from (0, 0) to (10, 0) pulled toward (5, 12) peaks at
        // half the control point's height. (Its cubic control points are
        // whole hundredths, so the drawn curve is exactly this one.)
        let mut d = PathB::new();
        d.m2(0.0, 0.0);
        d.quad_to(0.0, 0.0, 5.0, 12.0, 10.0, 0.0);
        let primitive = lined(d.shape(), round_stroke(WHITE, 200), None, "test");
        assert!(close(
            shape_bounds(&primitive.shape, &Affine::of(&primitive)).unwrap(),
            Bounds {
                left: 0.0,
                top: 0.0,
                right: 10.0,
                bottom: 6.0
            }
        ));
        // A round stroke of width 2 reaches one unit past the path.
        assert!(close(
            ink_bounds(&primitive).unwrap(),
            Bounds {
                left: -1.0,
                top: -1.0,
                right: 11.0,
                bottom: 7.0
            }
        ));
    }

    #[test]
    fn transforms_move_scale_and_rotate_the_geometry_and_its_stroke() {
        // An ellipse of radii 4 and 2 about (10, 10), scaled by 2 across and
        // 3 down about that centre, then turned a quarter turn about it.
        let mut primitive = filled(ellipse(1000, 1000, 400, 200), WHITE, None, "test");
        primitive.stroke = Some(stroke(WHITE, 100, StrokeCap::Butt, StrokeJoin::Miter));
        primitive.transform = Some(Transform {
            ops: vec![
                rotate(90.0, 1000, 1000),
                translate(1000, 1000),
                scale(2.0, 3.0),
                translate(-1000, -1000),
            ],
        });
        // Scaled radii 8 across and 6 down; the quarter turn swaps them.
        assert!(close(
            shape_bounds(&primitive.shape, &Affine::of(&primitive)).unwrap(),
            Bounds {
                left: 4.0,
                top: 2.0,
                right: 16.0,
                bottom: 18.0
            }
        ));
        // The miter join reaches 4 half widths, scaled by 3 across (the
        // turned vertical scale) and 2 down.
        assert!(close(
            ink_bounds(&primitive).unwrap(),
            Bounds {
                left: 4.0 - 6.0,
                top: 2.0 - 4.0,
                right: 16.0 + 6.0,
                bottom: 18.0 + 4.0
            }
        ));
    }
}
