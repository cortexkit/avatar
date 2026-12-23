//! Joining what is mounted beside a hull to it.
//!
//! The drawing puts a hip, a shoulder or an ear on the hull's outline. That
//! is on the hull where it is widest, at its middle depth; further to the
//! front or the back a round or tapering hull is narrower, and the joint
//! would hang beside it. A short strut then runs on into the hull.

use crate::mesh::{LimbEnd, Mesh};
use crate::robot::build::Builder;
use crate::robot::hulls::{back_z, front_z};
use crate::robot::solids::{add, dot, scale, sub, V3};
use crate::robot::UNIT;

use super::shapes::limb;

/// How far a strut goes on inside the hull, in robot units.
const INSIDE: f64 = 3.0;
/// The parts that are hulls, from the head down.
const HULLS: [&str; 3] = ["head", "chassis", "pelvis"];

/// Whether a point of robot space is inside a hull.
fn within(mesh: &Mesh, shift: [f64; 2], p: V3) -> bool {
    // Back to the hull's own drawing, y down.
    let q = [p[0] - shift[0], -p[1] - shift[1]];
    match (back_z(mesh, q), front_z(mesh, q)) {
        (Some(back), Some(front)) => p[2] * UNIT > back && p[2] * UNIT < front,
        _ => false,
    }
}

/// A strut `radius` thick to each side from `joint` into the nearest hull,
/// or `None` where the joint is already in one, or none is near.
pub fn strut(b: &Builder, joint: V3, radius: f64) -> Option<Mesh> {
    let mut nearest: Option<(f64, V3)> = None;
    for part in b.parts.iter().filter(|p| HULLS.contains(&&*p.name)) {
        let (mesh, mut lo, mut hi) = (&part.mesh, [f64::MAX; 2], [f64::MIN; 2]);
        for p in &mesh.positions {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k] / UNIT);
                hi[k] = hi[k].max(p[k] / UNIT);
            }
        }
        // The drawing's place in robot space, from any vertex.
        let (p, q) = (mesh.positions[0], mesh.projection[0]);
        let shift = [p[0] / UNIT - q[0], -p[1] / UNIT - q[1]];
        // Straight inward, at a height where the hull is not at its end.
        let quarter = 0.25 * (hi[1] - lo[1]);
        let middle = [
            0.5 * (lo[0] + hi[0]),
            joint[1].clamp(lo[1] + quarter, hi[1] - quarter),
            0.5 * joint[2],
        ];
        let way = sub(middle, joint);
        let long = dot(way, way).sqrt();
        if long < 1e-6 {
            return None;
        }
        let at = |d: f64| add(joint, scale(way, d / long));
        let steps = (long / 0.5).ceil() as u32;
        let reached = (0..=steps)
            .map(|i| 0.5 * f64::from(i))
            .find(|d| within(mesh, shift, at(*d)));
        if let Some(d) = reached {
            if nearest.is_none_or(|(least, _)| d < least) {
                nearest = Some((d, at(d + INSIDE)));
            }
        }
    }
    let (gap, end) = nearest?;
    // The joint's own body covers half of its thickness.
    (gap > 0.5 * radius).then(|| limb(&[joint, end], &[radius; 2], [LimbEnd::Round; 2]))
}
