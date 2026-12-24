//! A body inflated from its outline about its trunk.

use std::cell::OnceCell;

use avatar_svg::wild::layout::Bounds;

use super::edges::{segment_distance, Edges};
use super::scale::Scale;
use crate::mesh::{inflate, DepthScale, Inflation, Mesh, MeshError, Region, Solid};

/// A part welded into a body's outline along a spine, such as a Wild
/// creature's welded limb. The body's height cap holds it, away from the
/// trunk, no deeper front to back than it is wide ([`super::scale`]).
#[derive(Clone, Copy, Debug)]
pub struct Welded<'a> {
    /// Points along the part's middle, from its root inside the trunk to
    /// its tip, in canvas units (y down).
    pub spine: &'a [(f64, f64)],
    /// The part's half-width at each spine point.
    pub half_widths: &'a [f64],
}

/// What an inflated body's shape is worked out from, all in canvas units
/// (y down), as a type supplies it.
#[derive(Clone, Copy, Debug)]
pub struct Silhouette<'a> {
    /// The body's whole outline, filled wherever its winding number is
    /// non-zero: the mesh is this outline inflated.
    pub outline: &'a [(f64, f64)],
    /// The trunk: the body's main mass within the outline. Its largest
    /// inside disc sets the front depth and its widest row the depth
    /// floor, and the height cap leaves it alone.
    pub trunk: &'a [(f64, f64)],
    /// The parts welded into the outline that the height cap holds to their
    /// width away from the trunk.
    pub welded: &'a [Welded<'a>],
    /// The region whose band near the outline is flattened, so that a
    /// texture drawn there is not seen edge-on; `None` for none. A Wild
    /// creature passes its face box.
    pub band: Option<Bounds>,
    /// The canvas x the body is mirror-symmetric about.
    pub axis: f64,
}

/// How deep a body is inflated and on what grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodySpec {
    /// The inflation grid's cell, in canvas units.
    pub cell: f64,
    /// Where the grid's levels next to z = 0 lie, over the cell
    /// ([`Inflation::levels`]).
    pub levels: f64,
    /// The front depth over the radius of the largest disc inside the
    /// trunk above the cut.
    pub front: f64,
    /// The back depth over the front depth.
    pub back: f64,
    /// The depth floor: the least front depth over half the trunk's widest
    /// row above the cut. A body the floor thickens keeps, near its rim,
    /// the depth it would have without the floor, and swells to the floor's
    /// depth toward its middle ([`Inflation::swell`]).
    pub floor: f64,
    /// The canvas y of the ground cut, where the body is cut flat.
    pub cut: f64,
}

/// An inflated body in canvas units (x across, y down, z toward the
/// viewer), with how it was inflated.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Body {
    /// The outline as a region.
    pub region: Region,
    /// How the body was inflated, without its depth scale.
    pub spec: Inflation<'static>,
    /// The depth scale it was inflated with, if anything needed holding
    /// down or easing.
    pub scale: Option<Scale>,
    /// The radius of the largest disc inside the trunk above the cut,
    /// which the front depth is measured against.
    pub thickness: f64,
    /// Half the length of the trunk's widest row above the cut, which sets
    /// the front depth's floor.
    pub half_width: f64,
    /// The inflated body.
    pub solid: Solid,
}

/// Inflates the outline of `silhouette` as `spec` says: on `spec.cell`-unit
/// cells about the mirror axis, cut flat at `spec.cut`, its front
/// `spec.front` times the radius of the largest disc inside the trunk deep
/// but at least `spec.floor` times half the trunk's widest row, its back
/// `spec.back` times the front, under the depth scale ([`Scale`]) that
/// holds the welded parts to their width and flattens the band under the
/// silhouette's region.
pub fn inflate_body(silhouette: &Silhouette, spec: &BodySpec) -> Result<Body, MeshError> {
    inflate_about(silhouette, spec, Some(silhouette.axis))
}

/// [`inflate_body`] for an outline that is not its own mirror image, though
/// its trunk is: the whole outline is meshed rather than its right half. The
/// depth scale is still the same on both sides of the axis.
pub(crate) fn inflate_uneven(silhouette: &Silhouette, spec: &BodySpec) -> Result<Body, MeshError> {
    inflate_about(silhouette, spec, None)
}

fn inflate_about(
    silhouette: &Silhouette,
    spec: &BodySpec,
    axis: Option<f64>,
) -> Result<Body, MeshError> {
    let ring: Vec<[f64; 2]> = silhouette.outline.iter().map(|&(x, y)| [x, y]).collect();
    let region = Region::new(&[ring])?;
    let cut = spec.cut;
    let thickness = thickness(silhouette.trunk, cut, silhouette.axis);
    let half_width = half_width(silhouette.trunk, cut);
    let unfloored = spec.front * thickness;
    let front = unfloored.max(spec.floor * half_width);
    let back = spec.back * front;
    // A body the floor thickens keeps, near its rim, the depth it would have
    // without the floor, and swells to the floor's depth toward its middle:
    // a texture's rim stays turned toward the viewer as before.
    let swell = (front > unfloored).then_some(1.0 - unfloored / front);
    let inflation = Inflation {
        cell: spec.cell,
        front,
        back,
        base: Some(cut),
        axis,
        cap: None,
        scale: None,
        levels: Some(spec.levels),
        swell,
    };
    // The scale is built once the field is solved; a copy is kept for the
    // body.
    let made = OnceCell::new();
    let builder = |height: &dyn Fn([f64; 2]) -> f64| -> Box<dyn Fn([f64; 2]) -> f64> {
        let scale = Scale::new(silhouette, front, back, cut, swell, height);
        let _ = made.set(scale.clone());
        Box::new(move |p: [f64; 2]| scale.at(p))
    };
    let solid = inflate(
        &region,
        &Inflation {
            scale: Scale::needed(silhouette).then_some(&builder as &DepthScale),
            ..inflation
        },
    )?;
    let scale = made.into_inner();
    Ok(Body {
        region,
        spec: inflation,
        scale,
        thickness,
        half_width,
        solid,
    })
}

/// The radius of the largest disc inside `ring` above `cut`, found on a
/// 4-unit grid and refined on a half-unit grid round the best node (round
/// the ring's top on the mirror axis `axis` when no node lies inside).
pub fn thickness(ring: &[(f64, f64)], cut: f64, axis: f64) -> f64 {
    let edges = Edges::new([ring], 0.0);
    let segments: Vec<([f64; 2], [f64; 2])> = (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            ([a.0, a.1], [b.0, b.1])
        })
        .filter(|(a, b)| a != b)
        .collect();
    let (mut x0, mut y0, mut x1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for &(x, y) in ring {
        (x0, y0, x1) = (x0.min(x), y0.min(y), x1.max(x));
    }
    let depth = |p: [f64; 2]| {
        if p[1] <= cut && edges.contains(p) {
            segments
                .iter()
                .map(|(a, b)| segment_distance(p, *a, *b))
                .fold(f64::INFINITY, f64::min)
        } else {
            0.0
        }
    };
    let mut best = (0.0, [axis, y0]);
    let step = 4.0;
    let mut y = (y0 / step).floor() * step;
    while y <= cut {
        let mut x = (x0 / step).floor() * step;
        while x <= x1 {
            let d = depth([x, y]);
            if d > best.0 {
                best = (d, [x, y]);
            }
            x += step;
        }
        y += step;
    }
    let centre = best.1;
    for j in -8..=8 {
        for i in -8..=8 {
            let p = [
                centre[0] + f64::from(i) * 0.5,
                centre[1] + f64::from(j) * 0.5,
            ];
            let d = depth(p);
            if d > best.0 {
                best = (d, p);
            }
        }
    }
    best.0
}

/// Half the length of the longest row inside `ring` above `cut`: the longest
/// horizontal chord between a crossing of the ring and the next. Rows are
/// taken at each vertex's height and at the cut; between two such heights
/// each chord's length changes linearly, so the longest lies on one of them.
pub fn half_width(ring: &[(f64, f64)], cut: f64) -> f64 {
    let mut rows: Vec<f64> = ring.iter().map(|p| p.1).filter(|y| *y <= cut).collect();
    rows.push(cut);
    let mut longest: f64 = 0.0;
    let mut crossings: Vec<f64> = Vec::new();
    for y in rows {
        crossings.clear();
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            // A vertex on the row counts as above it, so the ring crosses
            // the row once at a vertex it passes through, and twice at the
            // same x or not at all at a vertex where it only touches it.
            if (a.1 <= y) != (b.1 <= y) {
                crossings.push(a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1));
            }
        }
        crossings.sort_by(f64::total_cmp);
        for [left, right] in crossings.as_chunks::<2>().0 {
            longest = longest.max(right - left);
        }
    }
    0.5 * longest
}

/// The front depth of `mesh` along the line through plane point `p`: the
/// largest z where a triangle facing the front covers `p`.
pub fn front_z(mesh: &Mesh, p: [f64; 2]) -> Option<f64> {
    let mut best: Option<f64> = None;
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area == 0.0 {
            continue;
        }
        let wa = ((b[0] - p[0]) * (c[1] - p[1]) - (b[1] - p[1]) * (c[0] - p[0])) / area;
        let wb = ((c[0] - p[0]) * (a[1] - p[1]) - (c[1] - p[1]) * (a[0] - p[0])) / area;
        let wc = 1.0 - wa - wb;
        if wa < 0.0 || wb < 0.0 || wc < 0.0 {
            continue;
        }
        let z = wa * a[2] + wb * b[2] + wc * c[2];
        if best.is_none_or(|v| z > v) {
            best = Some(z);
        }
    }
    best
}
