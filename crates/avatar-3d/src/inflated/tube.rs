//! Tubes swept along a 2D spine and tilted toward or away from the viewer
//! about their root.

use avatar_svg::wild::math;

use super::floor::clip_floor;
use crate::mesh::{spine_tube, Mesh, MeshError, Solid, SpineTube};

/// A tube to sweep along a spine in the canvas plane (canvas units, y
/// down) and tilt about its root.
#[derive(Clone, Copy, Debug)]
pub struct Sweep<'a> {
    /// Points along the tube's middle, from its root to its tip.
    pub spine: &'a [[f64; 2]],
    /// The tube's half-width at each spine point.
    pub half_widths: &'a [f64],
    /// The tube's depth over its width.
    pub thickness: f64,
    /// Points round the tube.
    pub segments: u32,
    /// The tilt toward the viewer, in radians: the tip comes forward for a
    /// positive angle.
    pub angle: f64,
    /// The depth along z of the tube's middle at its root.
    pub root_z: f64,
    /// The canvas y of the floor: whatever of the tube reaches below it is
    /// cut away ([`clip_floor`]).
    pub floor: f64,
}

/// A tube [`sweep`] made.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Swept {
    /// The tube, set at its root depth, tilted, and cut at the floor where
    /// it reaches below it.
    pub solid: Solid,
    /// The unit direction from the spine's root to its tip in the plane.
    pub direction: [f64; 2],
    /// How far the tube's middle comes forward per canvas unit along
    /// `direction`, from the root toward the tip: the tangent of the angle.
    pub tilt: f64,
}

/// Sweeps the tube `sweep` describes: along its spine stretched from the
/// root by 1/cos of its angle, so that tilted it spans the spine seen from
/// the front, then tilted rigidly by the angle about the line through the
/// root across the spine's direction ([`tilt`]) with its root's middle at
/// `root_z`, then cut at the floor. `None` when nothing of the tilted tube
/// stands above the floor.
pub fn sweep(sweep: &Sweep) -> Result<Option<Swept>, MeshError> {
    let spine = sweep.spine;
    let root = spine[0];
    let tip = spine[spine.len() - 1];
    let d = [tip[0] - root[0], tip[1] - root[1]];
    let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
    let direction = if l > 0.0 {
        [d[0] / l, d[1] / l]
    } else {
        [0.0, 1.0]
    };
    let stretch = 1.0 / math::cos(sweep.angle);
    let stretched: Vec<[f64; 2]> = spine
        .iter()
        .map(|p| {
            let along = (p[0] - root[0]) * direction[0] + (p[1] - root[1]) * direction[1];
            let extra = along * (stretch - 1.0);
            [p[0] + direction[0] * extra, p[1] + direction[1] * extra]
        })
        .collect();
    let mut solid = spine_tube(&SpineTube {
        spine: &stretched,
        half_widths: sweep.half_widths,
        thickness: sweep.thickness,
        segments: sweep.segments,
    })?;
    tilt(&mut solid.mesh, root, direction, sweep.angle, sweep.root_z);
    let Some(solid) = clip_floor(&solid, sweep.floor) else {
        return Ok(None);
    };
    Ok(Some(Swept {
        solid,
        direction,
        tilt: math::tan(sweep.angle),
    }))
}

/// Tilts a tube rigidly by `angle` radians toward the viewer about the line
/// through `root` across `direction` in the plane, then sets it `root_z`
/// deep: a point `along` units along the tube from the root and z deep
/// moves to `along·cos − z·sin` along it and `along·sin + z·cos` deep. Its
/// normals turn with it, and its projection coordinates follow its
/// positions.
pub fn tilt(mesh: &mut Mesh, root: [f64; 2], direction: [f64; 2], angle: f64, root_z: f64) {
    let (s, c) = (math::sin(angle), math::cos(angle));
    for p in &mut mesh.positions {
        let along = (p[0] - root[0]) * direction[0] + (p[1] - root[1]) * direction[1];
        let (a, z) = (along * c - p[2] * s, along * s + p[2] * c);
        *p = [
            p[0] + direction[0] * (a - along),
            p[1] + direction[1] * (a - along),
            z + root_z,
        ]
        .map(|v| v + 0.0);
    }
    for n in &mut mesh.normals {
        let along = n[0] * direction[0] + n[1] * direction[1];
        let (a, z) = (along * c - n[2] * s, along * s + n[2] * c);
        *n = [
            n[0] + direction[0] * (a - along),
            n[1] + direction[1] * (a - along),
            z,
        ]
        .map(|v| v + 0.0);
    }
    for (q, p) in mesh.projection.iter_mut().zip(&mesh.positions) {
        *q = [p[0], p[1]];
    }
}
