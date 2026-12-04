//! The body and the layered limbs' tubes in canvas units, before the lean
//! and the move to model space.

use std::cell::OnceCell;

use avatar_svg::wild::layout::Side;
use avatar_svg::wild::{math, Layout};

use super::depth::Depth;
use super::edges::{segment_distance, Edges};
use super::ground::ground_cut;
use super::scale::Scale;
use super::{AXIS, CELL};
use crate::mesh::{
    inflate, mirror_pair, spine_tube, DepthScale, Inflation, Mesh, MeshError, Region, Solid,
    SpineTube,
};

/// Where the inflation grid's levels next to z = 0 lie, over the cell: a
/// tenth of a cell, so that the body keeps the thin spikes, horns and limb
/// tips a 2D outline often has, which at the grid's usual half a cell
/// would be too shallow to mesh and would drop out of the silhouette.
pub const LEVELS: f64 = 0.1;

/// Points round a layered limb's tube.
pub const SEGMENTS: u32 = 16;

/// How far behind the body's middle a layered limb's tube lies, in its
/// root half-widths: the 2D draws layered limbs behind the body.
pub const TUBE_BACK: f64 = 0.12;

/// How much of the body's front depth at a layered limb's root its tube may
/// reach there, so that the body's front hides the root as the 2D does.
pub const TUBE_TUCK: f64 = 0.85;

/// A Wild body's solids in canvas units (x across, y down, z toward the
/// viewer), as [`super::shape`] returns them.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Shape {
    /// The final outline as a region.
    pub region: Region,
    /// How the body was inflated, without its depth scale.
    pub spec: Inflation<'static>,
    /// The depth scale it was inflated with, if anything needed holding
    /// down or easing.
    pub scale: Option<Scale>,
    /// The canvas y of the ground cut.
    pub cut: f64,
    /// The radius of the largest disc inside the trunk above the cut, which
    /// the front depth is measured against.
    pub thickness: f64,
    /// The inflated body.
    pub body: Solid,
    /// The layered limbs' tubes, in layout order.
    pub tubes: Vec<Tube>,
}

impl Shape {
    /// The depth scale at `p`: 1 without one.
    pub fn scale_at(&self, p: [f64; 2]) -> f64 {
        self.scale.as_ref().map_or(1.0, |s| s.at(p))
    }
}

/// One layered limb's tube.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Tube {
    /// The limb's index in [`Layout::limbs`].
    pub limb: usize,
    /// The tube, set behind the body's middle and tilted.
    pub solid: Solid,
    /// The spine the tube follows. It is the limb's own, but for the rare
    /// limb that reaches below the cut, whose spine is shortened from the
    /// tip until the whole tube stands above it.
    pub spine: Vec<[f64; 2]>,
    /// The tube's depth along z at its root, before the tilt.
    pub root_z: f64,
    /// How far z grows per canvas unit along the limb, from the root toward
    /// the tip: the tangent of the pair's tilt.
    pub tilt: f64,
    /// The unit direction from the root to the tip in the plane.
    pub direction: [f64; 2],
}

impl Tube {
    /// The tube's middle along z at plane point `p`.
    pub fn z_at(&self, p: [f64; 2]) -> f64 {
        let r = self.spine[0];
        self.root_z
            + self.tilt * ((p[0] - r[0]) * self.direction[0] + (p[1] - r[1]) * self.direction[1])
    }
}

/// The radius of the largest disc inside `ring` above `cut`, found on a
/// 4-unit grid and refined on a half-unit grid round the best node.
pub(super) fn thickness(ring: &[(f64, f64)], cut: f64) -> f64 {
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
    let mut best = (0.0, [AXIS, y0]);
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

/// The front depth of `mesh` along the line through plane point `p`: the
/// largest z where a triangle facing the front covers `p`.
pub(super) fn front_z(mesh: &Mesh, p: [f64; 2]) -> Option<f64> {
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

/// Sets a tube `root_z` deep at its root and shears it along z by `tilt`
/// per unit along `direction` from `root`, turning its normals to match.
fn place(mesh: &mut Mesh, root: [f64; 2], direction: [f64; 2], root_z: f64, tilt: f64) {
    for p in &mut mesh.positions {
        let along = (p[0] - root[0]) * direction[0] + (p[1] - root[1]) * direction[1];
        p[2] = p[2] + root_z + tilt * along + 0.0;
    }
    for n in &mut mesh.normals {
        let m = [
            n[0] - tilt * direction[0] * n[2],
            n[1] - tilt * direction[1] * n[2],
            n[2],
        ];
        let l = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
        *n = m.map(|v| v / l + 0.0);
    }
}

/// The body and tubes; see [`super::shape`].
pub(super) fn shape(layout: &Layout, depth: &Depth) -> Result<Shape, MeshError> {
    let ring: Vec<[f64; 2]> = layout.outline().iter().map(|&(x, y)| [x, y]).collect();
    let region = Region::new(&[ring])?;
    let cut = ground_cut(layout);
    let thickness = thickness(layout.trunk(), cut);
    let front = depth.front * thickness;
    let back = depth.back * front;
    let spec = Inflation {
        cell: std::env::var("WILD_CELL")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(CELL),
        front,
        back,
        base: Some(cut),
        axis: Some(AXIS),
        cap: None,
        scale: None,
        levels: Some(
            std::env::var("WILD_LEVEL")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(LEVELS),
        ),
    };
    // The scale is built once the field is solved; a copy is kept for the
    // shape.
    let made = OnceCell::new();
    let builder = |height: &dyn Fn([f64; 2]) -> f64| -> Box<dyn Fn([f64; 2]) -> f64> {
        let scale = Scale::new(layout, front, back, cut, height);
        let _ = made.set(scale.clone());
        Box::new(move |p: [f64; 2]| scale.at(p))
    };
    let body = inflate(
        &region,
        &Inflation {
            scale: Scale::needed(layout).then_some(&builder as &DepthScale),
            ..spec
        },
    )?;
    let scale = made.into_inner();

    let mut tubes = Vec::new();
    for (index, limb) in layout.limbs().iter().enumerate() {
        if !limb.drawn || limb.welded || limb.side != Side::Right {
            continue;
        }
        let full: Vec<[f64; 2]> = limb.spine.iter().map(|&(x, y)| [x, y]).collect();
        let Some((mut solid, spine)) = tube_above(&full, &limb.half_widths, depth.thickness, cut)?
        else {
            continue;
        };
        let root = spine[0];
        let tip = spine[spine.len() - 1];
        let d = [tip[0] - root[0], tip[1] - root[1]];
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
        let direction = if l > 0.0 {
            [d[0] / l, d[1] / l]
        } else {
            [0.0, 1.0]
        };
        let half_depth = limb.half_widths[0] * depth.thickness;
        let body_z = front_z(&body.mesh, root).unwrap_or(0.0).max(0.0);
        let root_z = (TUBE_TUCK * body_z - half_depth).min(0.0) - TUBE_BACK * limb.half_widths[0];
        let tilt = math::tan(depth.tilt(limb.pair) * std::f64::consts::PI / 180.0);
        place(&mut solid.mesh, root, direction, root_z, tilt);
        let [right, left] = mirror_pair(&solid.mesh, AXIS)?;
        let mirror = |p: [f64; 2]| [2.0 * AXIS - p[0], p[1]];
        // The mirror image belongs to the pair's other limb.
        let twin = layout
            .limbs()
            .iter()
            .position(|o| o.pair == limb.pair && o.side == Side::Left && o.drawn && !o.welded);
        let made = Tube {
            limb: index,
            solid: Solid {
                mesh: right,
                rough: solid.rough.clone(),
            },
            spine: spine.clone(),
            root_z,
            tilt,
            direction,
        };
        tubes.push(made);
        if let Some(twin) = twin {
            tubes.push(Tube {
                limb: twin,
                solid: Solid {
                    mesh: left,
                    rough: solid.rough,
                },
                spine: spine.iter().map(|p| mirror(*p)).collect(),
                root_z,
                tilt,
                direction: [-direction[0], direction[1]],
            });
        }
    }
    tubes.sort_by_key(|t| t.limb);
    Ok(Shape {
        region,
        spec,
        scale,
        cut,
        thickness,
        body,
        tubes,
    })
}

/// The tube along `spine`, shortened from the tip while any of it reaches
/// below the cut, with the spine it follows; `None` when even its first
/// two points reach below.
fn tube_above(
    spine: &[[f64; 2]],
    half_widths: &[f64],
    thickness: f64,
    cut: f64,
) -> Result<Option<(Solid, Vec<[f64; 2]>)>, MeshError> {
    let mut n = spine.len();
    while n >= 2 {
        let solid = spine_tube(&SpineTube {
            spine: &spine[..n],
            half_widths: &half_widths[..n],
            thickness,
            segments: SEGMENTS,
        })?;
        if solid.mesh.positions.iter().all(|p| p[1] <= cut) {
            return Ok(Some((solid, spine[..n].to_vec())));
        }
        n -= 1;
    }
    Ok(None)
}
