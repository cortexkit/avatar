//! Exact bounds of what drawn primitives cover, in canvas units, worked out
//! from their geometry rather than from pixels.
//!
//! A path's bounds come from its curves' true extremes (the roots of each
//! cubic's derivative) after the primitive's transform, and a circle's or an
//! ellipse's from the transformed ellipse's extremes. A stroke grows them by
//! the farthest its outline can reach from the path: half its width, times
//! the miter limit for a miter join (4, the SVG default, which the
//! serializer never overrides) or times the square root of two for square
//! caps, as the transform scales it. Clips and masks are ignored, so the
//! bounds hold whatever the primitive is clipped to.

use super::{layout::Bounds, math, shape::cubic_extremes};
use crate::tree::COORDS_PER_CANVAS_UNIT;
use crate::{Primitive, Segment, Shape, StrokeCap, StrokeJoin, TransformOp};

/// The SVG default miter limit: a miter join reaches at most this many half
/// stroke widths from the path.
const MITER_LIMIT: f64 = 4.0;

/// An affine map `(x, y) -> (a x + c y + e, b x + d y + f)` in milliunits,
/// as SVG's `matrix(a b c d e f)`.
#[derive(Clone, Copy)]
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

    /// The map of a primitive's transform chain, in f64 rather than the
    /// fixed-point composition [`crate::Transform::affine`] makes, so that
    /// a translation is not rounded to a whole milliunit on the way.
    fn of(primitive: &Primitive) -> Self {
        let Some(transform) = &primitive.transform else {
            return Self::IDENTITY;
        };
        transform
            .ops
            .iter()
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

    fn apply(&self, (x, y): (f64, f64)) -> (f64, f64) {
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

/// Bounds accumulated in milliunits.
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

/// The bounds of `primitive`'s geometry after its transform, before any
/// stroke, in canvas units: what its path, circle, ellipse or rectangle
/// covers. `None` for a path with no points.
pub(crate) fn path_bounds(primitive: &Primitive) -> Option<Bounds> {
    let map = Affine::of(primitive);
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
    match &primitive.shape {
        Shape::Path { segments, .. } => add_segments(segments),
        Shape::CompoundPath { subpaths, .. } => {
            for subpath in subpaths {
                add_segments(&subpath.segments);
            }
        }
        &Shape::Circle { cx, cy, r } => add_ellipse(&mut extent, &map, (cx, cy), (r, r)),
        &Shape::Ellipse { cx, cy, rx, ry } => add_ellipse(&mut extent, &map, (cx, cy), (rx, ry)),
        &Shape::Rect { x, y, w, h } => {
            for corner in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
                extent.add(to(corner.0, corner.1));
            }
        }
    }
    (!extent.is_empty()).then(|| to_canvas(&extent))
}

/// The bounds of everything `primitive` paints, in canvas units: its
/// [`path_bounds`] grown by its stroke, if it has one.
pub(crate) fn ink_bounds(primitive: &Primitive) -> Option<Bounds> {
    let bounds = path_bounds(primitive)?;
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
    let half = stroke.width as f64 / 2.0 * reach / COORDS_PER_CANVAS_UNIT as f64;
    let (gx, gy) = Affine::of(primitive).unit_reach();
    Some(Bounds {
        left: bounds.left - half * gx,
        top: bounds.top - half * gy,
        right: bounds.right + half * gx,
        bottom: bounds.bottom + half * gy,
    })
}

/// Adds the extremes of the ellipse with centre `centre` and radii `radii`,
/// both in milliunits, once `map` has been applied to it.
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

fn to_canvas(extent: &Extent) -> Bounds {
    let unit = COORDS_PER_CANVAS_UNIT as f64;
    Bounds {
        left: extent.min.0 / unit,
        top: extent.min.1 / unit,
        right: extent.max.0 / unit,
        bottom: extent.max.1 / unit,
    }
}

/// The smallest box holding every one of `bounds`, or `None` for none.
pub(crate) fn union(bounds: impl IntoIterator<Item = Bounds>) -> Option<Bounds> {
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
    use crate::wild::render;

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
        let primitive = render::stroked(
            render::path(
                vec![
                    render::move_to(0.0, 0.0),
                    render::quadratic_to((0.0, 0.0), (5.0, 12.0), (10.0, 0.0)),
                ],
                false,
            ),
            render::stroke("white", 2.0, StrokeCap::Round, StrokeJoin::Round),
            "test",
        );
        let path = path_bounds(&primitive).unwrap();
        assert!(close(
            path,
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
        let mut primitive = render::filled(
            render::ellipse(10.0, 10.0, 4.0, 2.0),
            "white",
            1.0,
            Some(render::stroke(
                "white",
                1.0,
                StrokeCap::Butt,
                StrokeJoin::Miter,
            )),
            "test",
        );
        render::prepend_transform(
            std::slice::from_mut(&mut primitive),
            &[
                render::rotate(90.0, 10.0, 10.0),
                render::translate(10.0, 10.0),
                render::scale(2.0, 3.0),
                render::translate(-10.0, -10.0),
            ],
        );
        // Scaled radii 8 across and 6 down; the quarter turn swaps them.
        let path = path_bounds(&primitive).unwrap();
        assert!(close(
            path,
            Bounds {
                left: 4.0,
                top: 2.0,
                right: 16.0,
                bottom: 18.0
            }
        ));
        // The miter join reaches 4 half widths, scaled by 3 across (the
        // turned vertical scale) and 2 down.
        let ink = ink_bounds(&primitive).unwrap();
        assert!(close(
            ink,
            Bounds {
                left: 4.0 - 6.0,
                top: 2.0 - 4.0,
                right: 16.0 + 6.0,
                bottom: 18.0 + 4.0
            }
        ));
    }
}
