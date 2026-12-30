//! Writing a pattern as a render tree.

use avatar_svg::{
    FillRule, Mood, Paint, Primitive, RenderTree, Segment, Shape, Stroke, StrokeCap, StrokeJoin,
    Subpath,
};

use crate::{
    disc,
    inks::Inks,
    path::{Contour, Layer, Step, P},
};

/// The edge of the picture in canvas units.
const CANVAS: u32 = 240;
/// The disc's radius in canvas units.
const RADIUS: f64 = 114.0;

/// The thinnest line or gap a pattern may have at a size in pixels, in disc
/// units.
pub fn least(detail_px: u32) -> f64 {
    let pixels = match detail_px {
        1..=99 => 1.25 * f64::from(CANVAS) / f64::from(detail_px.max(24)),
        _ => 2.2,
    };
    pixels / RADIUS
}

pub fn tree(layers: &[Layer], inks: &Inks, mood: Mood) -> RenderTree {
    let print = disc::print(mood);
    let mut primitives = Vec::new();
    for piece in &print.pieces {
        let place = |p: P| (p.0 + piece.shift.0, p.1 + piece.shift.1);
        let outline = shape(&[piece.outline.map(place)], FillRule::NonZero);
        primitives.push(Primitive {
            paint: Paint::Solid { color: inks.ground },
            ..primitive(outline.clone(), "pattern-ground")
        });
        for layer in layers.iter().filter(|layer| !layer.contours.is_empty()) {
            let put = |p: P| place((p.0 * print.scale, p.1 * print.scale));
            let contours: Vec<_> = layer.contours.iter().map(|c| c.map(put)).collect();
            let mut drawn = primitive(shape(&contours, FillRule::EvenOdd), "pattern");
            match layer.width {
                Some(width) => {
                    drawn.stroke = Some(stroke(layer, width * print.scale));
                }
                None => drawn.paint = Paint::Solid { color: layer.ink },
            }
            drawn.clip = Some(outline.clone());
            primitives.push(drawn);
        }
    }
    if !print.beside.is_empty() {
        let layer = Layer::lines(inks.beside(), print.beside_width, Vec::new());
        primitives.push(Primitive {
            stroke: Some(stroke(&layer, print.beside_width)),
            ..primitive(shape(&print.beside, FillRule::NonZero), "pattern-beside")
        });
    }
    RenderTree {
        canvas: CANVAS,
        background: None,
        pixel_grid: None,
        primitives,
    }
}

fn stroke(layer: &Layer, width: f64) -> Stroke {
    Stroke {
        color: layer.ink,
        width: hundredths(width * RADIUS).max(1),
        cap: if layer.round {
            StrokeCap::Round
        } else {
            StrokeCap::Butt
        },
        join: StrokeJoin::Round,
    }
}

fn primitive(shape: Shape, label: &str) -> Primitive {
    Primitive {
        shape,
        transform: None,
        paint: Paint::None,
        stroke: None,
        opacity: None,
        clip: None,
        effects: Vec::new(),
        label: label.to_owned(),
        role: None,
    }
}

fn shape(contours: &[Contour], fill_rule: FillRule) -> Shape {
    let middle = f64::from(CANVAS) / 2.0;
    let at = |p: P| {
        (
            hundredths(middle + p.0 * RADIUS),
            hundredths(middle + p.1 * RADIUS),
        )
    };
    let subpaths = contours
        .iter()
        .map(|contour| {
            let (x, y) = at(contour.start);
            let mut segments = vec![Segment::MoveTo { x, y }];
            segments.extend(contour.steps.iter().map(|step| match *step {
                Step::Line(p) => {
                    let (x, y) = at(p);
                    Segment::LineTo { x, y }
                }
                Step::Cubic(a, b, c) => {
                    let ((cp1x, cp1y), (cp2x, cp2y), (x, y)) = (at(a), at(b), at(c));
                    Segment::CubicTo {
                        cp1x,
                        cp1y,
                        cp2x,
                        cp2y,
                        x,
                        y,
                    }
                }
            }));
            Subpath {
                segments,
                closed: contour.closed,
            }
        })
        .collect();
    Shape::CompoundPath {
        subpaths,
        fill_rule,
    }
}

/// A length in the hundredths of a canvas unit that the tree holds.
fn hundredths(v: f64) -> i64 {
    (v * 100.0).round() as i64
}
