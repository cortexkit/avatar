//! Where drawn primitives put ink, worked out from their geometry rather
//! than from pixels.
//!
//! The drawing writes only straight runs, circles and ellipses, under
//! chains of translations, turns and scales. A primitive's bounds are its
//! points' extremes after its transform, a circle's or an ellipse's the
//! transformed ellipse's extremes. A stroke grows them by the farthest its
//! outline can reach from the path: half its width, times the miter limit
//! for a miter join (4, the SVG default, which the serializer never
//! overrides), as the transform scales it. Clips and masks are ignored, so
//! the bounds hold whatever the primitive is clipped to.

use avatar_svg::{Primitive, Segment, Shape, StrokeJoin, TransformOp};

pub use avatar_svg::wild::layout::Bounds;

use crate::geom::{cos, sin, TAU};

/// Tree coordinates per unit of the drawing.
const UNIT: f64 = 100.0;

/// The miter limit SVG applies when none is given.
const MITER_LIMIT: f64 = 4.0;

/// An affine map `(x, y) -> (a x + c y + e, b x + d y + f)` in tree units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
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

    /// The map a chain of operations makes, the first applied last, as an
    /// SVG `transform` list reads.
    pub fn of(ops: &[TransformOp]) -> Affine {
        ops.iter()
            .fold(Affine::IDENTITY, |map, op| map.then(&Affine::op(op)))
    }

    fn op(op: &TransformOp) -> Affine {
        match *op {
            TransformOp::Translate { tx, ty } => Affine {
                e: tx as f64,
                f: ty as f64,
                ..Affine::IDENTITY
            },
            TransformOp::Scale { sx, sy } => Affine {
                a: sx.0 as f64 / 4_294_967_296.0,
                d: sy.0 as f64 / 4_294_967_296.0,
                ..Affine::IDENTITY
            },
            TransformOp::Rotate { angle, cx, cy } => {
                let turn = f64::from(angle.0) / 65_536.0 * TAU;
                let (co, si) = (cos(turn), sin(turn));
                let (cx, cy) = (cx as f64, cy as f64);
                Affine {
                    a: co,
                    b: si,
                    c: -si,
                    d: co,
                    e: cx - co * cx + si * cy,
                    f: cy - si * cx - co * cy,
                }
            }
        }
    }

    /// This map applied after `inner`.
    fn then(&self, inner: &Affine) -> Affine {
        Affine {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    /// Where the map takes a point.
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    /// The most the map stretches any length: its largest singular value.
    fn stretch(&self) -> f64 {
        let p = self.a * self.a + self.b * self.b;
        let q = self.c * self.c + self.d * self.d;
        let r = self.a * self.c + self.b * self.d;
        let mean = (p + q) / 2.0;
        let spread = (((p - q) / 2.0) * ((p - q) / 2.0) + r * r).sqrt();
        (mean + spread).sqrt()
    }
}

/// A box that grows to hold what is added to it.
struct Extent {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Extent {
    fn new() -> Self {
        Extent {
            left: f64::INFINITY,
            top: f64::INFINITY,
            right: f64::NEG_INFINITY,
            bottom: f64::NEG_INFINITY,
        }
    }

    fn add(&mut self, (x, y): (f64, f64)) {
        self.left = self.left.min(x);
        self.top = self.top.min(y);
        self.right = self.right.max(x);
        self.bottom = self.bottom.max(y);
    }

    /// An ellipse with axes `(rx, 0)` and `(0, ry)` about `centre`, mapped.
    fn add_ellipse(&mut self, map: &Affine, centre: (f64, f64), rx: f64, ry: f64) {
        let (x, y) = map.apply(centre.0, centre.1);
        // The mapped ellipse is x(t) = x + u cos t + v sin t, with u and v
        // the mapped axes; it reaches |(u, v)| either side on each axis.
        let half_x = ((map.a * rx) * (map.a * rx) + (map.c * ry) * (map.c * ry)).sqrt();
        let half_y = ((map.b * rx) * (map.b * rx) + (map.d * ry) * (map.d * ry)).sqrt();
        self.add((x - half_x, y - half_y));
        self.add((x + half_x, y + half_y));
    }

    fn bounds(&self, grow: f64) -> Option<Bounds> {
        (self.left <= self.right).then_some(Bounds {
            left: (self.left - grow) / UNIT,
            top: (self.top - grow) / UNIT,
            right: (self.right + grow) / UNIT,
            bottom: (self.bottom + grow) / UNIT,
        })
    }
}

/// Every point a run of segments passes through or bends at.
fn segment_points(segments: &[Segment], out: &mut Vec<(f64, f64)>) {
    for segment in segments {
        match *segment {
            Segment::MoveTo { x, y } | Segment::LineTo { x, y } => out.push((x as f64, y as f64)),
            // The drawing writes no curves; a curve's control points hold
            // it, which is enough for a box.
            Segment::CubicTo {
                cp1x,
                cp1y,
                cp2x,
                cp2y,
                x,
                y,
            } => {
                out.push((cp1x as f64, cp1y as f64));
                out.push((cp2x as f64, cp2y as f64));
                out.push((x as f64, y as f64));
            }
        }
    }
}

/// The box a primitive puts ink in, after its transform, in the units the
/// drawing is made in: tree coordinates, which are hundredths, divided back
/// to whole units. `None` for a primitive with no points.
pub fn ink_bounds(primitive: &Primitive) -> Option<Bounds> {
    let map = primitive
        .transform
        .as_ref()
        .map_or(Affine::IDENTITY, |t| Affine::of(&t.ops));
    let mut extent = Extent::new();
    match &primitive.shape {
        Shape::Path { segments, .. } => {
            let mut points = Vec::new();
            segment_points(segments, &mut points);
            for (x, y) in points {
                extent.add(map.apply(x, y));
            }
        }
        Shape::CompoundPath { subpaths, .. } => {
            let mut points = Vec::new();
            for subpath in subpaths {
                segment_points(&subpath.segments, &mut points);
            }
            for (x, y) in points {
                extent.add(map.apply(x, y));
            }
        }
        &Shape::Circle { cx, cy, r } => {
            extent.add_ellipse(&map, (cx as f64, cy as f64), r as f64, r as f64)
        }
        &Shape::Ellipse { cx, cy, rx, ry } => {
            extent.add_ellipse(&map, (cx as f64, cy as f64), rx as f64, ry as f64)
        }
        &Shape::Rect { x, y, w, h } => {
            let (x, y, w, h) = (x as f64, y as f64, w as f64, h as f64);
            for (px, py) in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
                extent.add(map.apply(px, py));
            }
        }
    }
    let grow = primitive.stroke.as_ref().map_or(0.0, |stroke| {
        let reach = stroke.width as f64 / 2.0;
        let reach = if stroke.join == StrokeJoin::Miter {
            reach * MITER_LIMIT
        } else {
            reach
        };
        reach * map.stretch()
    });
    extent.bounds(grow)
}

/// The smallest box holding every box given; `None` when none is.
pub fn union(boxes: impl IntoIterator<Item = Bounds>) -> Option<Bounds> {
    boxes.into_iter().reduce(|a, b| Bounds {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    })
}

/// The box round everything `primitives` draw.
pub fn primitives_bounds(primitives: &[Primitive]) -> Option<Bounds> {
    union(primitives.iter().filter_map(ink_bounds))
}

#[cfg(test)]
mod tests {
    use super::*;
    use avatar_svg::{Bam16, Paint, Rgb, Stroke, StrokeCap, Transform, Q32};

    fn primitive(shape: Shape, ops: Vec<TransformOp>, stroke: Option<Stroke>) -> Primitive {
        Primitive {
            shape,
            transform: Some(Transform { ops }),
            paint: Paint::None,
            stroke,
            opacity: None,
            clip: None,
            effects: Vec::new(),
            label: String::new(),
            role: None,
        }
    }

    #[test]
    fn a_turned_and_scaled_circle_keeps_its_round_bounds() {
        // A circle of radius 10 at (100, 0), turned a quarter turn about the
        // origin and doubled: centre (0, 200), radius 20, in units of 1/100.
        let p = primitive(
            Shape::Circle {
                cx: 100,
                cy: 0,
                r: 10,
            },
            vec![
                TransformOp::Scale {
                    sx: Q32(2 * Q32::ONE.0),
                    sy: Q32(2 * Q32::ONE.0),
                },
                TransformOp::Rotate {
                    angle: Bam16(16_384),
                    cx: 0,
                    cy: 0,
                },
            ],
            None,
        );
        let b = ink_bounds(&p).expect("a circle has ink");
        assert!((b.left - -0.2).abs() < 1e-9, "{b:?}");
        assert!((b.right - 0.2).abs() < 1e-9, "{b:?}");
        assert!((b.top - 1.8).abs() < 1e-9, "{b:?}");
        assert!((b.bottom - 2.2).abs() < 1e-9, "{b:?}");
    }

    #[test]
    fn a_miter_joined_stroke_reaches_four_half_widths() {
        let line = Shape::Path {
            segments: vec![
                Segment::MoveTo { x: 0, y: 0 },
                Segment::LineTo { x: 100, y: 0 },
            ],
            closed: false,
            fill_rule: avatar_svg::FillRule::NonZero,
        };
        let stroke = |join| Stroke {
            color: Rgb { r: 0, g: 0, b: 0 },
            width: 10,
            cap: StrokeCap::Round,
            join,
        };
        let round = ink_bounds(&primitive(
            line.clone(),
            vec![],
            Some(stroke(StrokeJoin::Round)),
        ))
        .expect("ink");
        let miter =
            ink_bounds(&primitive(line, vec![], Some(stroke(StrokeJoin::Miter)))).expect("ink");
        assert_eq!(round.top, -0.05);
        assert_eq!(miter.top, -0.2);
    }
}
