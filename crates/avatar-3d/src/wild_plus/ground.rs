//! Where a Wild++ creature is cut flat to stand on the floor.
//!
//! The 2D creature stands on its lowest point: often the body, but as
//! often its feet, its legs or a tail tip below the body. The cut is
//! chosen on the whole silhouette, the body outline and every part's
//! shapes, as Wild's is chosen on its body outline
//! ([`crate::inflated::ground_cut_of`]): lines at 2%, 3%, … 8% of the
//! silhouette's height above its lowest point are tried in order, and the
//! first whose filled stretches add up to at least [`CUT_SPAN`] of its
//! width is the cut; with none, the cut lies at [`CUT_FALLBACK`] of the
//! height. Whatever reaches below the cut is cut away there, so the
//! creature stands on a base of some width.

use avatar_wild_plus::layout::{Geometry, PartShape};
use avatar_wild_plus::{Layout, Version};

use super::shapes::shape_points;
use crate::inflated::{CUT_FALLBACK, CUT_SPAN};
use crate::mesh::Region;

/// Points each round end of a tube is traced with when its stretch across
/// a line is measured.
const ROUND: usize = 8;

/// The filled stretches across the line at height `y` of one shape whose
/// outline stroke reaches `reach` past its path.
fn spans(geometry: &Geometry, reach: f64, y: f64, out: &mut Vec<[f64; 2]>) {
    match geometry {
        Geometry::Polygon(points) => ring_spans(points, y, out),
        Geometry::Polygons(rings) => {
            for ring in rings {
                ring_spans(ring, y, out);
            }
        }
        Geometry::Tube { path, half_widths } => {
            for k in 0..path.len().saturating_sub(1) {
                let r = half_widths[k].max(half_widths[k + 1]).max(reach);
                capsule_span(path[k], path[k + 1], r, y, out);
            }
        }
        Geometry::Line(path) => {
            for k in 0..path.len().saturating_sub(1) {
                capsule_span(path[k], path[k + 1], reach, y, out);
            }
        }
        Geometry::Disc { centre, radius } => {
            let d = y - centre.1;
            if d.abs() < *radius {
                let half = (radius * radius - d * d).sqrt();
                out.push([centre.0 - half, centre.0 + half]);
            }
        }
        _ => {}
    }
}

fn ring_spans(points: &[(f64, f64)], y: f64, out: &mut Vec<[f64; 2]>) {
    if points.len() < 3 {
        return;
    }
    let ring: Vec<[f64; 2]> = points.iter().map(|&(x, y)| [x, y]).collect();
    if let Ok(region) = Region::new(&[ring]) {
        out.extend(region.spans_across(y));
    }
}

/// The stretch across the line at height `y` of the capsule of radius `r`
/// round the segment from `a` to `b`, traced as a polygon.
fn capsule_span(a: (f64, f64), b: (f64, f64), r: f64, y: f64, out: &mut Vec<[f64; 2]>) {
    if r <= 0.0 {
        return;
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = (dx * dx + dy * dy).sqrt();
    let (ux, uy) = if l > 0.0 {
        (dx / l, dy / l)
    } else {
        (1.0, 0.0)
    };
    // The capsule's outline: a half circle round each end, joined by the
    // straight sides. The half circles are traced by their square's
    // corners and edge midpoints, so the trace holds the capsule.
    let mut ring = Vec::with_capacity(2 * ROUND + 2);
    for (end, sign) in [(b, 1.0), (a, -1.0)] {
        for k in 0..=ROUND {
            let t = k as f64 / ROUND as f64;
            // From +normal round the end to −normal, through the square.
            let (s, c) = (2.0 * t - 1.0, if k == 0 || k == ROUND { 0.0 } else { 1.0 });
            let (nx, ny) = (-uy * sign, ux * sign);
            ring.push([
                end.0 + r * (-s * nx + c * ux * sign),
                end.1 + r * (-s * ny + c * uy * sign),
            ]);
        }
    }
    if let Ok(region) = Region::new(&[ring]) {
        out.extend(region.spans_across(y));
    }
}

/// The total length of the union of `spans`.
fn union_length(mut spans: Vec<[f64; 2]>) -> f64 {
    spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut total = 0.0;
    let mut current: Option<[f64; 2]> = None;
    for s in spans {
        match current {
            Some(c) if s[0] <= c[1] => current = Some([c[0], c[1].max(s[1])]),
            Some(c) => {
                total += c[1] - c[0];
                current = Some(s);
            }
            None => current = Some(s),
        }
    }
    if let Some(c) = current {
        total += c[1] - c[0];
    }
    total
}

/// How much of the height of a grown creature's foot stays above the cut at
/// least.
const FOOT_LEFT: f64 = 0.6;

/// The canvas y of the ground cut of the creature `layout` describes,
/// whose body outline is `outline`; see the module documentation. A grown
/// creature can have feet so small that they would lie below that cut and be
/// lost: it is cut lower, so that most of every foot is left.
pub(super) fn ground_cut(layout: &Layout, outline: &[(f64, f64)]) -> f64 {
    let cut = silhouette_cut(layout, outline);
    if layout.version() != Version::V4 {
        return cut;
    }
    let feet = layout.parts().iter().filter(|part| part.kind == "foot");
    let needed = feet.filter_map(|part| {
        let mut points = Vec::new();
        for shape in &part.shapes {
            shape_points(shape, &mut points);
        }
        let ys = points.iter().map(|p| p[1]);
        let [top, low] = ys.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], y| {
            [lo.min(y), hi.max(y)]
        });
        (top < low).then_some(top + FOOT_LEFT * (low - top))
    });
    needed.fold(cut, f64::max)
}

/// The cut chosen on the whole silhouette.
fn silhouette_cut(layout: &Layout, outline: &[(f64, f64)]) -> f64 {
    let ring: Vec<[f64; 2]> = outline.iter().map(|&(x, y)| [x, y]).collect();
    let body = Region::new(&[ring]).expect("a body outline is a region");
    // How far a shape's outline stroke reaches past its path.
    let reach = |shape: &PartShape| shape.outline.map_or(0.0, |o| 0.5 * o.width);
    let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut grow = |x: f64, y: f64, r: f64| {
        (x0, x1) = (x0.min(x - r), x1.max(x + r));
        (y0, y1) = (y0.min(y - r), y1.max(y + r));
    };
    for &(x, y) in outline {
        grow(x, y, 0.0);
    }
    for part in layout.parts() {
        for shape in &part.shapes {
            match &shape.geometry {
                Geometry::Polygon(points) => points.iter().for_each(|p| grow(p.0, p.1, 0.0)),
                Geometry::Polygons(rings) => {
                    rings.iter().flatten().for_each(|p| grow(p.0, p.1, 0.0))
                }
                Geometry::Tube { path, half_widths } => {
                    for (p, w) in path.iter().zip(half_widths) {
                        grow(p.0, p.1, w.max(reach(shape)));
                    }
                }
                Geometry::Line(path) => {
                    path.iter().for_each(|p| grow(p.0, p.1, reach(shape)));
                }
                Geometry::Disc { centre, radius } => grow(centre.0, centre.1, *radius),
                _ => {}
            }
        }
    }
    let height = y1 - y0;
    let across = x1 - x0;
    for percent in 2..=8 {
        let y = y1 - height * f64::from(percent) / 100.0;
        let mut spans = body.spans_across(y);
        for part in layout.parts() {
            for shape in &part.shapes {
                self::spans(&shape.geometry, reach(shape), y, &mut spans);
            }
        }
        if union_length(spans) >= CUT_SPAN * across {
            return y;
        }
    }
    y1 - height * CUT_FALLBACK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_spans_count_once() {
        assert_eq!(union_length(vec![[0.0, 2.0], [1.0, 3.0], [5.0, 6.0]]), 4.0);
        assert_eq!(union_length(Vec::new()), 0.0);
    }

    #[test]
    fn a_capsule_spans_its_width_across_its_middle() {
        let mut out = Vec::new();
        capsule_span((0.0, 0.0), (0.0, 10.0), 2.0, 5.0, &mut out);
        assert_eq!(out.len(), 1);
        assert!((out[0][0] + 2.0).abs() < 1e-9 && (out[0][1] - 2.0).abs() < 1e-9);
    }
}
