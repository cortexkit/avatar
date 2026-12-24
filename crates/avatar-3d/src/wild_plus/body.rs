//! The body: the welded outline inflated about the trunk, and the height of
//! its front, which parts drawn on or in front of it are laid on.

use avatar_svg::wild::layout::Bounds;
use avatar_wild_plus::layout::{Mass, MassShape};
use avatar_wild_plus::{Layout, Version};

use super::depth::Depth;
use super::grown::{self, Inside, Plan};
use super::{CELL, DEPTH_FLOOR, LEVELS, OUTLINE_POINTS};
use crate::inflated::scale::Scale;
use crate::inflated::{self, inflate_body, BodySpec, Silhouette, Welded};
use crate::mesh::{check, Inflation, MeshError, Region, Solid};

/// How far the flattening band reaches past the face canvas on every
/// side, in the body's grid cells.
pub const BAND_CELLS: f64 = 2.0;

/// Stations a polygon mass's spine is measured at along its long axis.
const STATIONS: usize = 9;

/// How many triangles a body is meshed with, as estimated before it is
/// meshed: a body whose estimate on [`CELL`]-unit cells is larger is meshed
/// on cells as large as make the estimate this.
pub const BODY_ESTIMATE: f64 = 5200.0;

/// The estimate's triangles per grid cell inside the outline.
pub const AREA_TRIANGLES: f64 = 9.0;

/// The estimate's triangles per cell's length of outline.
pub const RIM_TRIANGLES: f64 = 0.51;

/// The most triangles a body is meshed with on its first grid before it
/// is meshed again on a coarser one, where the estimate fell short.
pub const BODY_TRIANGLES: f64 = 6000.0;

/// The grids a body is tried on, as multiples of its cell: a body whose
/// mesh comes out unsound on one grid, where the outline happens to pass
/// too near a grid node, is inflated again on the next, which differs by a
/// few percent either way so that the body keeps its size in triangles.
pub const BODY_GRIDS: [f64; 5] = [1.0, 1.06, 0.95, 1.12, 0.9];

/// A Wild++ body in canvas units (x across, y down, z toward the viewer).
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Body {
    /// The welded outline as a polygon, each curve traced with
    /// [`OUTLINE_POINTS`] points.
    pub outline: Vec<(f64, f64)>,
    /// The outline as a region.
    pub region: Region,
    /// How the body was inflated, without its depth scale.
    pub spec: Inflation<'static>,
    /// The depth scale it was inflated with, if anything needed holding
    /// down or easing.
    pub scale: Option<Scale>,
    /// The radius of the largest disc inside the trunk above the cut.
    pub thickness: f64,
    /// Half the length of the trunk's widest row above the cut.
    pub half_width: f64,
    /// The region whose band near the outline is flattened: the face
    /// canvas grown by [`BAND_CELLS`] of the body's grid cells, or `None`
    /// without a face.
    pub band: Option<Bounds>,
    /// The inflated body.
    pub solid: Solid,
}

impl Body {
    /// The body `made` from the outline `outline`, flattened in `band`.
    fn new(outline: Vec<(f64, f64)>, made: inflated::Body, band: Option<Bounds>) -> Self {
        let inflated::Body {
            region,
            spec,
            scale,
            thickness,
            half_width,
            solid,
        } = made;
        Self {
            outline,
            region,
            spec,
            scale,
            thickness,
            half_width,
            band,
            solid,
        }
    }
}

/// A spine for the height cap: its points on the canvas and the
/// half-width of the mass at each.
type Spine = (Vec<(f64, f64)>, Vec<f64>);

/// A spine along a body-plan mass that is not the trunk, for the height
/// cap: a capsule's own axis, or for a polygon the middles of its chords
/// square to its long axis; `None` for a disc, which the field already
/// keeps about as deep as it is wide, and for a polygon too small to
/// measure.
fn mass_spine(mass: &Mass) -> Option<Spine> {
    match &mass.shape {
        &MassShape::Capsule {
            from,
            to,
            from_radius,
            to_radius,
        } => (from != to).then(|| (vec![from, to], vec![from_radius, to_radius])),
        MassShape::Polygon(points) => polygon_spine(points),
        _ => None,
    }
}

/// The spine of a polygon: its long axis is the principal axis of its
/// points; at [`STATIONS`] stations spread evenly along that axis, the
/// chord square to it from the first edge crossing to the last gives a
/// spine point at its middle and a half-width of half its length.
fn polygon_spine(points: &[(f64, f64)]) -> Option<Spine> {
    let n = points.len() as f64;
    if points.len() < 3 {
        return None;
    }
    let (mut cx, mut cy) = (0.0, 0.0);
    for p in points {
        cx += p.0;
        cy += p.1;
    }
    (cx, cy) = (cx / n, cy / n);
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for p in points {
        let (dx, dy) = (p.0 - cx, p.1 - cy);
        sxx += dx * dx;
        sxy += dx * dy;
        syy += dy * dy;
    }
    // The principal direction of the 2×2 covariance, from its larger
    // eigenvalue, using only square roots.
    let half = 0.5 * (sxx - syy);
    let large = 0.5 * (sxx + syy) + (half * half + sxy * sxy).sqrt();
    let (ux, uy) = if sxy != 0.0 {
        let (x, y) = (large - syy, sxy);
        let l = (x * x + y * y).sqrt();
        (x / l, y / l)
    } else if sxx >= syy {
        (1.0, 0.0)
    } else {
        (0.0, 1.0)
    };
    let (vx, vy) = (-uy, ux);
    let along = |p: &(f64, f64)| (p.0 - cx) * ux + (p.1 - cy) * uy;
    let (lo, hi) = points
        .iter()
        .map(along)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), t| {
            (a.min(t), b.max(t))
        });
    let mut spine = Vec::new();
    let mut widths = Vec::new();
    for k in 0..STATIONS {
        let t = lo + (hi - lo) * (k as f64 + 0.5) / STATIONS as f64;
        let o = (cx + ux * t, cy + uy * t);
        // Where the chord through o along v crosses each edge.
        let mut crossings = Vec::new();
        for i in 0..points.len() {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            let (sa, sb) = (along(&a) - t, along(&b) - t);
            if (sa <= 0.0) != (sb <= 0.0) {
                let f = sa / (sa - sb);
                let p = (a.0 + f * (b.0 - a.0), a.1 + f * (b.1 - a.1));
                crossings.push((p.0 - o.0) * vx + (p.1 - o.1) * vy);
            }
        }
        if crossings.len() < 2 {
            continue;
        }
        let (s0, s1) = crossings
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), s| {
                (a.min(*s), b.max(*s))
            });
        let mid = 0.5 * (s0 + s1);
        let point = (o.0 + vx * mid, o.1 + vy * mid);
        if spine.last() != Some(&point) {
            spine.push(point);
            widths.push((0.5 * (s1 - s0)).max(0.5));
        }
    }
    (spine.len() >= 2).then_some((spine, widths))
}

/// The body of the creature `layout` describes with depth traits `depth`,
/// cut at canvas height `cut`; see [`super`]. `plan` shares out the triangles
/// of a grown creature.
pub(super) fn body(
    layout: &Layout,
    outline: Vec<(f64, f64)>,
    depth: &Depth,
    cut: f64,
    plan: Option<&Plan>,
) -> Result<Body, MeshError> {
    let trunk = layout.trunk().outline();
    let spines: Vec<Spine> = layout
        .masses()
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != layout.trunk_index())
        .filter_map(|(_, m)| mass_spine(m))
        .collect();
    let welded: Vec<Welded> = spines
        .iter()
        .map(|(spine, half_widths)| Welded { spine, half_widths })
        .collect();
    if let Some(plan) = plan {
        let inside = Inside {
            trunk: &trunk,
            welded: &welded,
            triangles: plan.body,
        };
        let spec = BodySpec {
            cell: CELL,
            levels: LEVELS,
            front: depth.front,
            back: depth.back,
            floor: DEPTH_FLOOR,
            cut,
        };
        let (made, band) = grown::body(layout, &outline, &inside, spec)?;
        return Ok(Body::new(outline, made, band));
    }
    // The body is meshed on CELL-unit cells, or for a large body or a long
    // outline on cells as large as bring its estimated triangles down to
    // BODY_ESTIMATE, so that it keeps within its share of the triangle
    // budget; a body that still makes more than BODY_TRIANGLES triangles is
    // meshed again on cells as much larger as should bring it within them.
    let (mut twice, mut perimeter) = (0.0, 0.0);
    for (i, a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        twice += a.0 * b.1 - b.0 * a.1;
        perimeter += ((b.0 - a.0) * (b.0 - a.0) + (b.1 - a.1) * (b.1 - a.1)).sqrt();
    }
    // The estimate AREA_TRIANGLES·area·u² + RIM_TRIANGLES·perimeter·u for
    // u = 1/cell, solved for the u that makes it BODY_ESTIMATE.
    let (a, p) = (
        AREA_TRIANGLES * 0.5 * twice.abs(),
        RIM_TRIANGLES * perimeter,
    );
    let u = (-p + (p * p + 4.0 * a * BODY_ESTIMATE).sqrt()) / (2.0 * a);
    let mut base = (1.0 / u).max(CELL);
    let mut made: Option<(inflated::Body, Option<Bounds>)> = None;
    for _ in 0..2 {
        // The band covers the whole face canvas and a margin round it
        // BAND_CELLS grid cells wide, so that every triangle that meets
        // the canvas, and so may show the face, lies wholly within it.
        let band = layout.face_ground().map(|b| {
            let m = BAND_CELLS * base * BODY_GRIDS.iter().copied().fold(1.0, f64::max);
            Bounds {
                left: b.left - m,
                top: b.top - m,
                right: b.right + m,
                bottom: b.bottom + m,
            }
        });
        let silhouette = Silhouette {
            outline: &outline,
            trunk: &trunk,
            welded: &welded,
            band,
            axis: layout.axis_x(),
        };
        // A grid on which the outline passes too near a node and leaves
        // the mesh unsound is followed by the next of BODY_GRIDS.
        for factor in BODY_GRIDS {
            let body = inflate_body(
                &silhouette,
                &BodySpec {
                    cell: base * factor,
                    levels: LEVELS,
                    front: depth.front,
                    back: depth.back,
                    floor: DEPTH_FLOOR,
                    cut,
                },
            )?;
            let sound = check::watertight(&body.solid.mesh).is_ok()
                && check::outward(&body.solid.mesh).is_ok()
                && !super::shapes::degenerate(&body.solid.mesh);
            made = Some((body, band));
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
    let (made, band) = made.expect("the body is inflated at least once");
    Ok(Body::new(outline, made, band))
}

/// The outline the body of the creature `layout` describes is inflated from.
/// The coat of a grown creature is no part of it: its tufts are solids of
/// their own.
pub(super) fn skin_polygon(layout: &Layout) -> Vec<(f64, f64)> {
    if layout.version() != Version::V4 || layout.tufts().is_empty() {
        return outline_polygon(layout);
    }
    let mut points = layout.skin().to_vec();
    points.dedup();
    points
}

/// The outline of the creature `layout` describes as a polygon.
pub(super) fn outline_polygon(layout: &Layout) -> Vec<(f64, f64)> {
    let mut points = layout.outline().polygon(OUTLINE_POINTS);
    // A point equal to the one before it adds nothing to the region.
    points.dedup();
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long box's spine runs down its middle, as wide as the box.
    #[test]
    fn a_long_polygon_has_a_spine_down_its_middle() {
        let box_ = [(0.0, 0.0), (40.0, 0.0), (40.0, 10.0), (0.0, 10.0)];
        let (spine, widths) = polygon_spine(&box_).expect("a box has a spine");
        assert_eq!(spine.len(), STATIONS);
        for (p, w) in spine.iter().zip(&widths) {
            assert!((p.1 - 5.0).abs() < 1e-9, "{p:?}");
            assert!((w - 5.0).abs() < 1e-9, "{w}");
        }
        assert_ne!(spine[0].0, spine[STATIONS - 1].0);
    }
}
