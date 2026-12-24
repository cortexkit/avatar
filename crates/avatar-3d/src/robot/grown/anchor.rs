//! Joining what is mounted beside a hull to it.
//!
//! The drawing puts a hip, a shoulder or an ear on the hull's outline. That
//! is on the hull where it is widest, at its middle depth; further to the
//! front or the back a round or tapering hull is narrower, and the joint
//! would hang beside it. A short strut then runs on into the hull.

use crate::mesh::{LimbEnd, Mesh};
use crate::robot::build::Builder;
use crate::robot::solids::{add, dot, scale, sub, V3};
use crate::robot::UNIT;

use super::shapes::limb;

/// How far a strut goes on inside the hull, in robot units.
const INSIDE: f64 = 3.0;
/// How much more room a round top has inside its hull than its radius:
/// neither the top nor the hull is a true curve between its corners.
const ROOM: f64 = 0.4;
/// How far from a joint a hull is looked for, and how finely.
const MOST: f64 = 30.0;
const STEP: f64 = 1.0;
/// The parts that are hulls, from the head down.
const HULLS: [&str; 3] = ["head", "chassis", "pelvis"];

/// How far back and how far forward a mesh reaches at a place seen from the
/// front, all in model space; `None` beside the mesh.
pub fn span(mesh: &Mesh, [x, y]: [f64; 2]) -> Option<[f64; 2]> {
    let mut found: Option<[f64; 2]> = None;
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|v| mesh.positions[v as usize]);
        // Most triangles lie beside the place, and most of those above or
        // below it.
        if (a[1] < y && b[1] < y && c[1] < y)
            || (a[1] > y && b[1] > y && c[1] > y)
            || (a[0] < x && b[0] < x && c[0] < x)
            || (a[0] > x && b[0] > x && c[0] > x)
        {
            continue;
        }
        let side = |p: V3, q: V3| (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0]);
        let w = [side(b, c), side(c, a), side(a, b)];
        let area = w[0] + w[1] + w[2];
        if area == 0.0 || w.iter().any(|w| w * area < 0.0) {
            continue;
        }
        let z = (w[0] * a[2] + w[1] * b[2] + w[2] * c[2]) / area;
        found = Some(found.map_or([z; 2], |[lo, hi]| [lo.min(z), hi.max(z)]));
    }
    found
}

/// How far back and how far forward a mesh reaches where it is cut at `x`
/// from front to back, at each of `heights` or anywhere above it, all in
/// model space; `None` beside the mesh, over it and below it.
fn span_over<const N: usize>(mesh: &Mesh, x: f64, heights: [f64; N]) -> [Option<[f64; 2]>; N] {
    // A hair off the middle, where many vertices lie.
    let x = x + 1.3e-7;
    let mut found = [None; N];
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|v| mesh.positions[v as usize]);
        if (a[0] < x) == (b[0] < x) && (b[0] < x) == (c[0] < x) {
            continue;
        }
        // The two sides of the triangle the cut goes through.
        let mut cut = [[0.0; 2]; 2];
        let mut n = 0;
        for (p, q) in [(a, b), (b, c), (c, a)] {
            if (p[0] < x) != (q[0] < x) {
                let s = (x - p[0]) / (q[0] - p[0]);
                cut[n] = [p[1] + s * (q[1] - p[1]), p[2] + s * (q[2] - p[2])];
                n += 1;
            }
        }
        let [p, q] = if cut[0][0] < cut[1][0] {
            cut
        } else {
            [cut[1], cut[0]]
        };
        (low, high) = (low.min(p[0]), high.max(q[0]));
        for (&y, found) in heights.iter().zip(&mut found) {
            if q[0] < y {
                continue;
            }
            // What of the cut is at least that high.
            let from = if p[0] < y {
                p[1] + (y - p[0]) / (q[0] - p[0]) * (q[1] - p[1])
            } else {
                p[1]
            };
            let [lo, hi] = found.unwrap_or([f64::INFINITY, f64::NEG_INFINITY]);
            *found = Some([lo.min(from).min(q[1]), hi.max(from).max(q[1])]);
        }
    }
    for (y, found) in heights.iter().zip(&mut found) {
        if *y < low || *y > high {
            *found = None;
        }
    }
    found
}

/// How far back and how far forward the middle of a ball of `radius` at the
/// place `[x, y]` of robot space may be, seen from the front, for the ball
/// to be inside a hull or under its floor wherever a hull hides it: the
/// least and the greatest depth, the first above the second where the hull
/// is too thin. `None` where no hull hides any of it.
pub fn room(b: &Builder, [x, y]: [f64; 2], radius: f64) -> Option<[f64; 2]> {
    /// Where the ball is cut from front to back, as shares of its radius.
    /// They lie close together at its sides, where the edge of a round hull
    /// may run through it.
    const CUTS: [f64; 11] = [
        -0.98, -0.92, -0.84, -0.7, -0.4, 0.0, 0.4, 0.7, 0.84, 0.92, 0.98,
    ];
    /// The places looked at from the top of each cut down to its middle:
    /// their heights and depths, as shares of the cut's radius. Below, the
    /// ball is no wider and what is over it no less.
    const UP: [[f64; 2]; 4] = [[1.0, 0.0], [0.87, 0.5], [0.5, 0.87], [0.0, 1.0]];
    let radius = radius + ROOM;
    let hulls = b.parts.iter().filter(|p| HULLS.contains(&&*p.name));
    let rooms = hulls.filter_map(|hull| {
        let mut room: Option<[f64; 2]> = None;
        for cut in CUTS {
            let r = radius * (1.0 - cut * cut).sqrt();
            let heights = UP.map(|[up, _]| (y + up * r) * UNIT);
            let spans = span_over(&hull.mesh, (x + cut * radius) * UNIT, heights);
            for (span, [_, deep]) in spans.iter().zip(UP) {
                let Some([back, front]) = span else { continue };
                let [lo, hi] = room.unwrap_or([f64::NEG_INFINITY, f64::INFINITY]);
                room = Some([
                    lo.max(back / UNIT + deep * r),
                    hi.min(front / UNIT - deep * r),
                ]);
            }
        }
        room
    });
    // The hull with the most room is the one the ball is in.
    rooms.max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
}

/// Whether a point of robot space is inside a hull.
fn within(mesh: &Mesh, p: V3) -> bool {
    let p = scale(p, UNIT);
    span(mesh, [p[0], p[1]]).is_some_and(|[back, front]| p[2] > back && p[2] < front)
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
        let far = |k: usize| joint[k] < lo[k] - MOST || joint[k] > hi[k] + MOST;
        if far(0) || far(1) {
            continue;
        }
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
        let most = nearest.map_or(MOST, |(d, _)| d).min(long);
        let reached = (0..=(most / STEP) as u32)
            .map(|i| STEP * f64::from(i))
            .find(|d| within(mesh, at(*d)));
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
