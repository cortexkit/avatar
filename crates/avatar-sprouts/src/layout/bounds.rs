//! How far a drawn primitive's ink reaches, for the face box.

use avatar_svg::{Primitive, Segment, Shape, StrokeJoin, Transform};

use super::Bounds;

/// Tree coordinates per canvas unit.
const UNIT: f64 = 100.0;

/// The canvas-unit box a primitive's ink lies in: its path's control points
/// (a cubic lies within them), or a circle's or an ellipse's extremes,
/// placed by its transform and grown by its stroke's reach, which is half
/// the stroke's width, four times that at a miter join. `None` for a shape
/// with no points.
pub(super) fn ink_bounds(p: &Primitive) -> Option<Bounds> {
    let affine = p
        .transform
        .as_ref()
        .unwrap_or(&Transform { ops: Vec::new() })
        .affine();
    let q = |v: i64| v as f64 / (1_u64 << 32) as f64;
    let (a, b, c, d) = (q(affine.a.0), q(affine.b.0), q(affine.c.0), q(affine.d.0));
    let (tx, ty) = (affine.tx as f64, affine.ty as f64);
    let map = |x: i64, y: i64| {
        let (x, y) = (x as f64, y as f64);
        ((a * x + c * y + tx) / UNIT, (b * x + d * y + ty) / UNIT)
    };
    let mut points: Vec<(f64, f64)> = Vec::new();
    let mut push_segments = |segments: &[Segment]| {
        for s in segments {
            match *s {
                Segment::MoveTo { x, y } | Segment::LineTo { x, y } => points.push(map(x, y)),
                Segment::CubicTo {
                    cp1x,
                    cp1y,
                    cp2x,
                    cp2y,
                    x,
                    y,
                } => {
                    points.push(map(cp1x, cp1y));
                    points.push(map(cp2x, cp2y));
                    points.push(map(x, y));
                }
            }
        }
    };
    // How far an ellipse of radii (rx, ry) reaches across and down once
    // placed, in canvas units.
    let reach = |rx: f64, ry: f64| {
        let (ax, cy, bx, dy) = (a * rx, c * ry, b * rx, d * ry);
        (
            (ax * ax + cy * cy).sqrt() / UNIT,
            (bx * bx + dy * dy).sqrt() / UNIT,
        )
    };
    match &p.shape {
        Shape::Path { segments, .. } => push_segments(segments),
        Shape::CompoundPath { subpaths, .. } => {
            for sub in subpaths {
                push_segments(&sub.segments);
            }
        }
        &Shape::Circle { cx, cy, r } => {
            let (x, y) = map(cx, cy);
            let (hx, hy) = reach(r as f64, r as f64);
            points.extend([(x - hx, y - hy), (x + hx, y + hy)]);
        }
        &Shape::Ellipse { cx, cy, rx, ry } => {
            let (x, y) = map(cx, cy);
            let (hx, hy) = reach(rx as f64, ry as f64);
            points.extend([(x - hx, y - hy), (x + hx, y + hy)]);
        }
        &Shape::Rect { x, y, w, h } => {
            points.extend([map(x, y), map(x + w, y), map(x, y + h), map(x + w, y + h)]);
        }
    }
    let first = *points.first()?;
    let mut bounds = Bounds {
        left: first.0,
        top: first.1,
        right: first.0,
        bottom: first.1,
    };
    for (x, y) in points {
        bounds.left = bounds.left.min(x);
        bounds.top = bounds.top.min(y);
        bounds.right = bounds.right.max(x);
        bounds.bottom = bounds.bottom.max(y);
    }
    if let Some(stroke) = &p.stroke {
        // The stroke's width is in the primitive's own units: placed, it is
        // scaled by the transform's larger stretch.
        let stretch = (a * a + b * b).sqrt().max((c * c + d * d).sqrt());
        let half = stroke.width as f64 * stretch / UNIT / 2.0;
        let grow = if stroke.join == StrokeJoin::Miter {
            half * 4.0
        } else {
            half
        };
        bounds.left -= grow;
        bounds.top -= grow;
        bounds.right += grow;
        bounds.bottom += grow;
    }
    Some(bounds)
}

/// The box holding both boxes.
pub(super) fn union(a: Option<Bounds>, b: Option<Bounds>) -> Option<Bounds> {
    match (a, b) {
        (None, b) => b,
        (a, None) => a,
        (Some(a), Some(b)) => Some(Bounds {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        }),
    }
}
