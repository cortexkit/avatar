//! The body: the outline with its weld discs and rosette lobes, grown by
//! the outline's ink and joined into one mirror-symmetric outline, then
//! inflated as every inflated type's body is.

use avatar_sprouts::layout::{Disc, Layout, Lens, Spline, Version};
use avatar_svg::wild::layout::Bounds;
use avatar_svg::wild::math;

use super::depth::Depth;
use super::solids::grown;
use super::union::{union, wound};
use super::INK;
use crate::inflated::islands;
use crate::inflated::{half_width, inflate_body, thickness, BodySpec, Silhouette};
use crate::mesh::{check, MeshError, Solid};

/// The grid cell a body is inflated on, in canvas units, as for Wild++;
/// a large body's is larger ([`BODY_ESTIMATE`]).
pub const CELL: f64 = 4.5;

/// Points each curve of the body outline is traced with.
pub const OUTLINE_POINTS: usize = 6;

/// Points round a weld disc.
pub const DISC_POINTS: usize = 24;

/// Points along each side of a rosette lobe.
pub const LOBE_POINTS: usize = 8;

/// How far the flattening band reaches past the face canvas on every side,
/// in the body's grid cells, as for Wild++.
pub const BAND_CELLS: f64 = 2.0;

/// How many triangles a body is meshed with, as estimated before it is
/// meshed: a body whose estimate on [`CELL`]-unit cells is larger is meshed
/// on cells as large as make the estimate this. Lower than Wild++'s, since
/// a Sprout's shoots take a larger share of the triangle budget.
pub const BODY_ESTIMATE: f64 = 3400.0;

/// The estimate's triangles per grid cell inside the outline, and per
/// cell's length of outline, as for Wild++.
const AREA_TRIANGLES: f64 = 9.0;
const RIM_TRIANGLES: f64 = 0.51;

/// The most triangles a body is meshed with before it is meshed again on
/// a coarser grid.
pub const BODY_TRIANGLES: f64 = 4800.0;

/// The grids a body is tried on, as multiples of its cell, as for Wild++.
pub const BODY_GRIDS: [f64; 5] = [1.0, 1.06, 0.95, 1.12, 0.9];

/// A Sprout's body in canvas units (x across, y down, z toward the
/// viewer).
#[derive(Clone, Debug)]
pub(super) struct Body {
    /// The inflated body.
    pub solid: Solid,
    /// The canvas y of the top and the bottom of the outline it was
    /// inflated from, which no depth byte or colour changes.
    pub extent: [f64; 2],
    /// Whether the weld discs and lobes joined the outline; `false` when
    /// the body is the outline alone.
    pub joined: bool,
}

/// A closed lens outline as a polygon, `points` along each side.
pub(super) fn lens_polygon(lens: &Lens, points: usize) -> Vec<[f64; 2]> {
    let start = lens.base;
    let mut out = vec![[start.0, start.1]];
    let mut from = start;
    for [c1, c2, end] in lens.cubics() {
        for k in 1..=points {
            let t = k as f64 / points as f64;
            let u = 1.0 - t;
            let (a, b, c, e) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            out.push([
                a * from.0 + b * c1.0 + c * c2.0 + e * end.0,
                a * from.1 + b * c1.1 + c * c2.1 + e * end.1,
            ]);
        }
        from = end;
    }
    out
}

/// The points of a closed spline traced with `per` points to each curve.
pub(super) fn ring_of(spline: &Spline, per: usize) -> Vec<[f64; 2]> {
    let points = spline.polygon(per);
    points.into_iter().map(|p| [p.0, p.1]).collect()
}

/// A weld disc, grown by the ink, as a ring.
pub(super) fn disc_ring(d: &Disc) -> Vec<[f64; 2]> {
    let r = d.radius + INK;
    let ring: Vec<[f64; 2]> = (0..DISC_POINTS)
        .map(|k| {
            let a = 2.0 * std::f64::consts::PI * k as f64 / DISC_POINTS as f64;
            [d.centre.0 + r * math::cos(a), d.centre.1 + r * math::sin(a)]
        })
        .collect();
    wound(&ring)
}

/// The outline the body is inflated from: the body outline, the weld discs
/// and the rosette lobes at rest, each grown by the ink, joined into one;
/// only the shapes reaching the right of the axis count, since the body is
/// built from its right half and mirrored. With the shapes not joining,
/// the outline alone.
pub(super) fn outline(layout: &Layout) -> (Vec<[f64; 2]>, bool) {
    let b = layout.body();
    let axis = layout.axis_x();
    let main = ring_of(&b.outline, OUTLINE_POINTS);
    let main = wound(&grown(&wound(&main), INK));
    let mut rings = vec![main.clone()];
    for d in &b.discs {
        if d.centre.0 < axis {
            continue;
        }
        rings.push(disc_ring(d));
    }
    if let Some(lobes) = &b.lobes {
        for lens in &lobes.lobes {
            let ring = wound(&lens_polygon(lens, LOBE_POINTS));
            let centre = ring.iter().map(|p| p[0]).sum::<f64>() / ring.len() as f64;
            if centre < axis {
                continue;
            }
            rings.push(wound(&grown(&ring, INK)));
        }
    }
    if rings.len() == 1 {
        return (main, true);
    }
    match union(&rings) {
        Some(ring) => (ring, true),
        None => (main, false),
    }
}

/// The depth floor a Sprout's body is inflated with: the least front depth
/// over half its trunk's widest row above `cut`. That is Wild's floor
/// ([`crate::wild::DEPTH_FLOOR`]), or more where the outline's convex hull
/// (the outline and its mirror image across `axis`, its notches filled)
/// holds a disc at least [`HULL_MARGIN`] times as large as the trunk's
/// largest: the front then reaches `front` times the hull's disc's radius,
/// as deep as the body's overall round shape makes it, so a lobed or
/// notched body is as thick from the side as a round one. The floor's
/// swell keeps the rim's depth and deepens only the middle. A body whose
/// hull adds less keeps Wild's floor, and is inflated without the swell's
/// cost, as before.
pub(super) fn convex_floor(
    outline: &[[f64; 2]],
    trunk: &[(f64, f64)],
    axis: f64,
    cut: f64,
    front: f64,
) -> f64 {
    let mut points: Vec<[f64; 2]> = outline
        .iter()
        .flat_map(|p| [*p, [2.0 * axis - p[0], p[1]]])
        .collect();
    let hull: Vec<(f64, f64)> = convex_hull(&mut points)
        .into_iter()
        .map(|p| (p[0], p[1]))
        .collect();
    let half = half_width(trunk, cut);
    if hull.len() < 3 || half <= 0.0 {
        return crate::wild::DEPTH_FLOOR;
    }
    let disc = thickness(&hull, cut, axis);
    if disc < HULL_MARGIN * thickness(trunk, cut, axis) {
        return crate::wild::DEPTH_FLOOR;
    }
    crate::wild::DEPTH_FLOOR.max(front * disc / half)
}

/// How much larger than the trunk's largest inside disc the disc inside the
/// outline's convex hull must be for the hull to set the body's depth.
pub const HULL_MARGIN: f64 = 1.1;

/// The convex hull of `points`, counter-clockwise with x right and y up,
/// by Andrew's monotone chain; `points` is sorted in place.
fn convex_hull(points: &mut [[f64; 2]]) -> Vec<[f64; 2]> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut hull: Vec<[f64; 2]> = Vec::with_capacity(points.len() + 1);
    for pass in 0..2 {
        let start = hull.len();
        let ordered: Box<dyn Iterator<Item = &[f64; 2]>> = if pass == 0 {
            Box::new(points.iter())
        } else {
            Box::new(points.iter().rev())
        };
        for &p in ordered {
            while hull.len() >= start + 2
                && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0
            {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    hull
}

/// The body of the creature `layout` describes with depth traits `depth`,
/// standing on canvas height `ground`, its band under the face canvas
/// `face` flattened. A lopsided creature's is the even body it is bent from.
/// A grown creature's has at most `room` triangles.
pub(super) fn body(
    layout: &Layout,
    depth: &Depth,
    ground: f64,
    face: Option<Bounds>,
    room: usize,
) -> Result<Body, MeshError> {
    if layout.version() == Version::V4 {
        return super::grown::body(layout, depth, ground, face, room);
    }
    let (outline, joined) = outline(layout);
    let tuples: Vec<(f64, f64)> = outline.iter().map(|p| (p[0], p[1])).collect();
    // The trunk is the body outline alone, grown by the ink.
    let trunk_ring = ring_of(&layout.body().outline, OUTLINE_POINTS);
    let trunk: Vec<(f64, f64)> = grown(&wound(&trunk_ring), INK)
        .into_iter()
        .map(|p| (p[0], p[1]))
        .collect();
    let floor = convex_floor(&outline, &trunk, layout.axis_x(), ground, depth.front);
    // Cells as large as bring the estimated triangles down to
    // BODY_ESTIMATE, as Wild++'s body is meshed.
    let (mut twice, mut perimeter) = (0.0, 0.0);
    for (i, a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        twice += a[0] * b[1] - b[0] * a[1];
        perimeter += ((b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1])).sqrt();
    }
    let (a, p) = (
        AREA_TRIANGLES * 0.5 * twice.abs(),
        RIM_TRIANGLES * perimeter,
    );
    let u = (-p + (p * p + 4.0 * a * BODY_ESTIMATE).sqrt()) / (2.0 * a);
    let mut base = (1.0 / u).max(CELL);
    let mut made: Option<(crate::inflated::Body, f64)> = None;
    for _ in 0..2 {
        let band = face.map(|b| {
            let m = BAND_CELLS * base * BODY_GRIDS.iter().copied().fold(1.0, f64::max);
            Bounds {
                left: b.left - m,
                top: b.top - m,
                right: b.right + m,
                bottom: b.bottom + m,
            }
        });
        let silhouette = Silhouette {
            outline: &tuples,
            trunk: &trunk,
            welded: &[],
            band,
            axis: layout.axis_x(),
        };
        for factor in BODY_GRIDS {
            let cell = base * factor;
            let body = inflate_body(
                &silhouette,
                &BodySpec {
                    cell,
                    levels: crate::wild::LEVELS,
                    front: depth.front,
                    back: depth.back,
                    floor,
                    cut: ground,
                },
            )?;
            let sound = check::watertight(&body.solid.mesh).is_ok()
                && check::outward(&body.solid.mesh).is_ok()
                && !super::solids::degenerate(&body.solid.mesh);
            made = Some((body, cell));
            if sound {
                break;
            }
        }
        let triangles = made.as_ref().map_or(0, |m| m.0.solid.mesh.triangles.len()) as f64;
        if triangles <= BODY_TRIANGLES {
            break;
        }
        base *= (triangles / BODY_TRIANGLES).sqrt();
    }
    let (body, _) = made.expect("the body is inflated at least once");
    let mut solid = body.solid;
    // Islands the grid leaves beyond a stretch of the outline thinner than
    // its cells that do not touch the body are left out, as Wild++'s are.
    let found = islands::islands(&solid.mesh);
    let apart: Vec<&Vec<usize>> = found
        .iter()
        .skip(1)
        .filter(|island| !islands::touches(&solid.mesh, island, &solid.mesh, &found[0]))
        .collect();
    islands::leave_out(&mut solid, &apart);
    let extent = outline
        .iter()
        .fold([f64::INFINITY, f64::NEG_INFINITY], |e, p| {
            [e[0].min(p[1]), e[1].max(p[1])]
        });
    Ok(Body {
        solid,
        extent,
        joined,
    })
}
