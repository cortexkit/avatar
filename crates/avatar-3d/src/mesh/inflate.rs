//! Inflation: a filled region of the plane blown up into a rounded solid,
//! the way a flat soft toy is stuffed.
//!
//! A height field h solves ∇²h = −1 inside the region, zero on its outline
//! ([`field`]), so it grows with the local width of the shape: wide parts
//! bulge and thin parts stay slim. The solid's front lies at
//! `front·√(h/h_max)` and its back at `−back·√(h/h_max)`, which gives round
//! cross-sections: a strip becomes a tube and a disc an ellipsoid. A height
//! cap can hold either side lower. The surface is meshed with surface nets
//! ([`nets`]) and each vertex settled onto it by Newton steps, with normals
//! from the gradient of the surface's function.

mod field;
mod nets;
#[cfg(test)]
mod tests;

use std::fmt;

use super::{
    add3, dot3, face_cross, length, plus_zero, unit3, Mesh, MeshError, Region, AREA_EPSILON,
};
use field::Field;
use nets::{unit_or_up, Crease};

/// A vertex whose faces' mean normal turns from the surface's own normal
/// there by more than 20 degrees (this is its cosine) takes the faces'
/// mean.
const AGREE_COS: f64 = 0.939_692_620_785_908_4;

/// How [`inflate`] blows a region up into a solid.
///
/// Positions are in the region's own units, read as a 2D drawing reads
/// them: x across and y down, with the solid's front toward +z. Every
/// length must be finite and positive.
#[derive(Clone, Copy)]
pub struct Inflation<'a> {
    /// The edge of the square grid cells the solid is meshed on: about the
    /// length of a triangle edge. The grid's nodes lie at whole multiples
    /// of the cell in x and y, or, where the solid has an axis or a base,
    /// half a cell either side of it and on at whole cells from there.
    pub cell: f64,
    /// The front's depth toward +z where the region is widest (at the
    /// height field's highest node).
    pub front: f64,
    /// The back's depth toward −z there.
    pub back: f64,
    /// A flat base: the solid keeps the part of the region at y ≤ base and
    /// stands on a flat face there, as if the region were mirrored across
    /// the line, inflated, and cut along it. `None` leaves the whole region
    /// round.
    pub base: Option<f64>,
    /// The mirror axis x = axis of a region symmetric about it. The solid is
    /// built from the half of the region on the axis's far side from x = 0
    /// (the right half when the axis is 0) and that half mirrored, so it is
    /// exactly symmetric: every vertex's x has a partner at `2·axis − x`,
    /// bit for bit. That needs the half to lie within three times the
    /// axis's distance from x = 0, unless the axis is 0.
    pub axis: Option<f64>,
    /// A height cap: the largest front and back depth allowed at a point of
    /// the plane, as `[front, back]`, both positive. Every vertex keeps
    /// within it, the surface following the cap where it is lower than the
    /// field. On a symmetric solid the cap at a point is the smaller of its
    /// values there and at the mirror point. `None` leaves the field as it
    /// is.
    pub cap: Option<&'a dyn Fn([f64; 2]) -> [f64; 2]>,
    /// A depth scale: once the height field is solved, it is called with
    /// the field's relative height `√(h/h_max)` as a function of the plane,
    /// and returns a function of the plane, positive and finite, that
    /// multiplies both the front and the back depth there, so the front
    /// lies at `scale·front·√(h/h_max)`. Unlike a cap it leaves no crease
    /// where it acts: a smooth scale gives a smooth surface, its normals
    /// following the scaled surface's gradient. `None` leaves the field as
    /// it is, exactly as a scale of 1 would.
    pub scale: Option<&'a DepthScale<'a>>,
    /// How far from z = 0, as a fraction of the cell, the grid's levels next
    /// to it lie: one half when `None`. Only the parts of the region whose
    /// front reaches past that level are meshed, so a narrow part whose
    /// front stays shallower is left out; a smaller fraction keeps thinner
    /// parts, at the cost of a thin layer of cells round the rim. It must
    /// lie in (0, 0.5].
    pub levels: Option<f64>,
    /// A swell: the share `s` of the depth that grows with the field. The
    /// front and back depths at a point are multiplied by `1 − s + s·h/h_max`,
    /// where `h/h_max` is the field's height there over its highest, so the
    /// front lies at `front·((1 − s)·ρ + s·ρ³)` with `ρ = √(h/h_max)`: near
    /// the rim the solid is about as deep as one inflated `(1 − s)·front`
    /// deep, and toward the field's highest node it swells to the full
    /// `front`. It multiplies with the depth scale. `None` leaves the depths
    /// as they are; it must lie in [0, 1).
    pub swell: Option<f64>,
}

/// The type of [`Inflation::scale`]: given the field's relative height as
/// a function of the plane, the depth scale as a function of the plane.
pub type DepthScale<'a> = dyn Fn(&dyn Fn([f64; 2]) -> f64) -> Box<dyn Fn([f64; 2]) -> f64> + 'a;

impl fmt::Debug for Inflation<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Inflation")
            .field("cell", &self.cell)
            .field("front", &self.front)
            .field("back", &self.back)
            .field("base", &self.base)
            .field("axis", &self.axis)
            .field("cap", &self.cap.map(|_| "a function of the plane"))
            .field("scale", &self.scale.map(|_| "a function of the plane"))
            .field("levels", &self.levels)
            .field("swell", &self.swell)
            .finish()
    }
}

/// A solid mesh, and which of its vertices lie where its surface is not
/// smooth by design.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    /// The closed mesh.
    pub mesh: Mesh,
    /// One flag per vertex. An inflated solid flags the vertices where its
    /// region is finer than its grid can follow: each pinch cell, where two
    /// lobes of the region meet within one cell; the cells beside the closed
    /// end of a notch narrower than about two cells; and every vertex within
    /// one cell, in the plane, of an outline point where the outline turns
    /// faster than a circle one cell in radius, or where the region or a
    /// notch in it is narrower than two cells. A limb tube flags its tip's
    /// pole and the rim of its root's dome. The smoothness checks in
    /// [`check`](super::check) leave out triangles at a flagged vertex.
    pub rough: Vec<bool>,
}

/// Inflates `region` into a closed solid; see [`Inflation`].
///
/// The solid is closed, with any holes the region has passing right
/// through it. Its outward normals follow the surface's gradient, and at a
/// flat base each rim vertex is split into one on the wall and one on the
/// base, which faces +y. Each triangle whose face normal has z > 0 is tagged
/// textured front. Projection coordinates are each vertex's (x, y).
///
/// An error reports a non-finite or non-positive length, a cap value that
/// is not finite and positive, a region the grid finds no node inside, a
/// grid too large for its cell, and an axis too close to x = 0 for the
/// mirror to be exact.
pub fn inflate(region: &Region, spec: &Inflation) -> Result<Solid, MeshError> {
    inflate_creased(region, spec).map(|(solid, _)| solid)
}

/// [`inflate`], also saying which kind of crease, if any, each vertex lies
/// on.
fn inflate_creased(region: &Region, spec: &Inflation) -> Result<(Solid, Vec<Crease>), MeshError> {
    length(spec.cell, "cell", 0.0, false)?;
    length(spec.front, "front", 0.0, false)?;
    length(spec.back, "back", 0.0, false)?;
    if let Some(level) = spec.levels {
        if !level.is_finite() {
            return Err(MeshError::NonFinite);
        }
        if level <= 0.0 || level > 0.5 {
            return Err(MeshError::OutOfRange {
                parameter: "levels",
            });
        }
    }
    if let Some(swell) = spec.swell {
        if !swell.is_finite() {
            return Err(MeshError::NonFinite);
        }
        if !(0.0..1.0).contains(&swell) {
            return Err(MeshError::OutOfRange { parameter: "swell" });
        }
    }
    for value in [spec.base, spec.axis].into_iter().flatten() {
        if !value.is_finite() {
            return Err(MeshError::NonFinite);
        }
    }
    let Some(axis) = spec.axis.filter(|a| *a < 0.0) else {
        return build(region, spec);
    };
    // The half kept is the one away from x = 0: built in the image across
    // x = 0, where the axis is positive, then turned back.
    let flip = |p: [f64; 2]| [-p[0], p[1]];
    let rings: Vec<Vec<[f64; 2]>> = region
        .rings()
        .iter()
        .map(|ring| ring.iter().map(|p| flip(*p)).collect())
        .collect();
    let cap = spec.cap.map(|cap| move |p: [f64; 2]| cap(flip(p)));
    let scale = spec.scale.map(|scale| {
        move |height: &dyn Fn([f64; 2]) -> f64| -> Box<dyn Fn([f64; 2]) -> f64> {
            let inner = scale(&|p: [f64; 2]| height(flip(p)));
            Box::new(move |p: [f64; 2]| inner(flip(p)))
        }
    });
    let flipped = Inflation {
        axis: Some(-axis),
        cap: cap.as_ref().map(|c| c as &dyn Fn([f64; 2]) -> [f64; 2]),
        scale: scale.as_ref().map(|s| s as &DepthScale),
        ..*spec
    };
    let (mut solid, creases) = build(&Region::new(&rings)?, &flipped)?;
    let mesh = &mut solid.mesh;
    for p in mesh.positions.iter_mut().chain(&mut mesh.normals) {
        *p = plus_zero([-p[0], p[1], p[2]]);
    }
    for p in &mut mesh.projection {
        p[0] = -p[0] + 0.0;
    }
    for t in &mut mesh.triangles {
        t.swap(1, 2);
    }
    Ok((solid, creases))
}

fn build(region: &Region, spec: &Inflation) -> Result<(Solid, Vec<Crease>), MeshError> {
    let field = Field::new(region, spec.cell, spec.axis, spec.base)?;
    let scale = spec
        .scale
        .map(|scale| scale(&|p: [f64; 2]| field.sample(p[0], p[1]).0.max(0.0).sqrt()));
    let shape = Shape {
        field,
        front: spec.front,
        back: spec.back,
        axis: spec.axis,
        cap: spec.cap,
        scale,
        swell: spec.swell,
        level: spec.levels.unwrap_or(0.5),
    };
    let half = nets::surface_nets(&shape, spec.base)?;
    assemble(half, spec.axis)
}

/// The region's height field with the solid's depths, cap and scale.
struct Shape<'a> {
    field: Field,
    front: f64,
    back: f64,
    axis: Option<f64>,
    cap: Option<&'a dyn Fn([f64; 2]) -> [f64; 2]>,
    scale: Option<Box<dyn Fn([f64; 2]) -> f64>>,
    swell: Option<f64>,
    /// How far from z = 0 the grid's levels next to it lie, over the cell.
    level: f64,
}

impl Shape<'_> {
    /// The front and back depth at (x, y): the solid's own, times the
    /// depth scale there if it has one and the swell's factor if it swells.
    fn depths(&self, x: f64, y: f64) -> Result<[f64; 2], MeshError> {
        if self.scale.is_none() && self.swell.is_none() {
            return Ok([self.front, self.back]);
        }
        let mut s = 1.0;
        if let Some(scale) = &self.scale {
            s = scale([x, y]);
            if !s.is_finite() {
                return Err(MeshError::NonFinite);
            }
            if s <= 0.0 {
                return Err(MeshError::OutOfRange { parameter: "scale" });
            }
        }
        if let Some(swell) = self.swell {
            let h = self.field.sample(x, y).0.max(0.0);
            s *= 1.0 - swell + swell * h;
        }
        Ok([self.front * s, self.back * s])
    }

    /// The cap at (x, y), the smaller of its values there and at the mirror
    /// point on a symmetric solid.
    fn cap_at(&self, x: f64, y: f64) -> Result<Option<[f64; 2]>, MeshError> {
        let Some(cap) = self.cap else {
            return Ok(None);
        };
        let mut value = cap([x, y]);
        if let Some(axis) = self.axis {
            let mirror = cap([2.0 * axis - x, y]);
            value = [value[0].min(mirror[0]), value[1].min(mirror[1])];
        }
        if value.iter().any(|v| !v.is_finite()) {
            return Err(MeshError::NonFinite);
        }
        if value.iter().any(|v| *v <= 0.0) {
            return Err(MeshError::OutOfRange { parameter: "cap" });
        }
        Ok(Some(value))
    }

    /// The solid's function at `p`, negative inside and zero on the
    /// surface, and its gradient. Of the field's function
    /// `(z/depth)² − h/h_max` and the cap's `(z/cap)² − 1`, the larger
    /// applies.
    fn surface(&self, p: [f64; 3]) -> Result<(f64, [f64; 3]), MeshError> {
        let (h, g) = self.field.sample(p[0], p[1]);
        let front = p[2] >= 0.0;
        let side = usize::from(!front);
        let depth = self.depths(p[0], p[1])?[side];
        let zd = p[2] / depth;
        let value = zd * zd - h;
        let gradient = if self.scale.is_some() || self.swell.is_some() {
            // The scaled or swelled depth's slope by central differences, a
            // sixteenth of a cell either side, as the cap's below.
            let delta = self.field.xs.cell / 16.0;
            let at = |x: f64, y: f64| -> Result<f64, MeshError> { Ok(self.depths(x, y)?[side]) };
            let dx = (at(p[0] + delta, p[1])? - at(p[0] - delta, p[1])?) / (2.0 * delta);
            let dy = (at(p[0], p[1] + delta)? - at(p[0], p[1] - delta)?) / (2.0 * delta);
            let k = -2.0 * zd * zd / depth;
            [k * dx - g[0], k * dy - g[1], 2.0 * zd / depth]
        } else {
            [-g[0], -g[1], 2.0 * zd / depth]
        };
        if let Some(cap) = self.cap_at(p[0], p[1])? {
            let c = cap[side];
            let zc = p[2] / c;
            let capped = zc * zc - 1.0;
            if capped > value {
                // Central differences of the cap, a sixteenth of a cell
                // either side.
                let delta = self.field.xs.cell / 16.0;
                let at = |x: f64, y: f64| -> Result<f64, MeshError> {
                    Ok(self.cap_at(x, y)?.map_or(c, |cap| cap[side]))
                };
                let cx = (at(p[0] + delta, p[1])? - at(p[0] - delta, p[1])?) / (2.0 * delta);
                let cy = (at(p[0], p[1] + delta)? - at(p[0], p[1] - delta)?) / (2.0 * delta);
                let k = -2.0 * zc * zc / c;
                return Ok((capped, [k * cx, k * cy, 2.0 * zc / c]));
            }
        }
        Ok((value, gradient))
    }

    /// The outward unit normal at `p`, with the coordinates marked `fixed`
    /// (those across a mirror plane the point lies on) left out.
    fn normal(&self, p: [f64; 3], fixed: [bool; 3]) -> Result<[f64; 3], MeshError> {
        Ok(unit_or_up(self.surface(p)?.1, fixed))
    }
}

/// The whole mesh from its half: the half, then its mirror image with each
/// triangle's winding reversed, sharing the vertices on the axis. Normals a
/// face beside them would contradict are replaced by the faces' own.
fn assemble(half: nets::Half, axis: Option<f64>) -> Result<(Solid, Vec<Crease>), MeshError> {
    let count = half.positions.len();
    let mut positions = half.positions;
    let mut normals = half.normals;
    let mut crease = half.crease;
    let mut triangles = half.triangles;
    let mut image: Vec<u32> = (0..count as u32).collect();
    if let Some(axis) = axis {
        for v in 0..count {
            if half.on_axis[v] {
                continue;
            }
            let p = positions[v];
            let x = 2.0 * axis - p[0];
            if 2.0 * axis - x != p[0] {
                return Err(MeshError::OutOfRange { parameter: "axis" });
            }
            image[v] = u32::try_from(positions.len()).map_err(|_| MeshError::TooLarge)?;
            positions.push([x, p[1], p[2]]);
            normals.push(plus_zero([-normals[v][0], normals[v][1], normals[v][2]]));
            crease.push(crease[v]);
        }
        let mirrored: Vec<[u32; 3]> = triangles
            .iter()
            .map(|t| {
                [
                    image[t[0] as usize],
                    image[t[2] as usize],
                    image[t[1] as usize],
                ]
            })
            .collect();
        triangles.extend(mirrored);
    }
    u32::try_from(positions.len()).map_err(|_| MeshError::TooLarge)?;

    let faces: Vec<[f64; 3]> = triangles
        .iter()
        .map(|t| face_cross(&positions, *t))
        .collect();
    let mut around: Vec<Vec<usize>> = vec![Vec::new(); positions.len()];
    for (f, t) in triangles.iter().enumerate() {
        for v in t {
            around[*v as usize].push(f);
        }
    }
    for v in 0..count {
        // Where the surface turns faster than the faces round a vertex can
        // follow, as at a rim sharper than a cell, the vertex takes its
        // faces' mean normal, so shading follows the faces drawn.
        let mean = around[v].iter().fold([0.0; 3], |s, f| add3(s, faces[*f]));
        if dot3(mean, mean) > 0.0 && dot3(normals[v], unit3(mean)) < AGREE_COS {
            normals[v] = plus_zero(unit3(mean));
        }
        if axis.is_some() && half.on_axis[v] {
            normals[v] = plus_zero(unit3([0.0, normals[v][1], normals[v][2]]));
        }
        // A vertex whose normal a face beside it turns away from, as where
        // the surface folds within a cell, takes its faces' mean normal.
        let sound = |n: [f64; 3]| around[v].iter().all(|f| dot3(n, faces[*f]) > 0.0);
        if !sound(normals[v]) {
            let weighted = around[v].iter().fold([0.0; 3], |s, f| add3(s, faces[*f]));
            let even = around[v]
                .iter()
                .fold([0.0; 3], |s, f| add3(s, unit3(faces[*f])));
            let mut fixed = [unit3(weighted), unit3(even)]
                .into_iter()
                .find(|n| sound(*n))
                .unwrap_or_else(|| unit3(even));
            if axis.is_some() && half.on_axis[v] {
                fixed = unit3([0.0, fixed[1], fixed[2]]);
            }
            normals[v] = plus_zero(fixed);
        }
        if image[v] as usize != v {
            let n = normals[v];
            normals[image[v] as usize] = plus_zero([-n[0], n[1], n[2]]);
        }
    }

    if positions
        .iter()
        .chain(&normals)
        .flatten()
        .any(|v| !v.is_finite())
    {
        return Err(MeshError::NonFinite);
    }
    let mut textured_front = Vec::with_capacity(triangles.len());
    for face in &faces {
        if 0.5 * dot3(*face, *face).sqrt() < AREA_EPSILON {
            return Err(MeshError::Degenerate);
        }
        textured_front.push(face[2] > 0.0);
    }
    let solid = Solid {
        mesh: Mesh {
            projection: positions.iter().map(|p| [p[0], p[1]]).collect(),
            positions,
            normals,
            triangles,
            textured_front,
            pixel_finish: None,
            knit: None,
        },
        rough: crease.iter().map(|c| *c != Crease::None).collect(),
    };
    Ok((solid, crease))
}
