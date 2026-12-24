//! Joint caps and hinges of a Pixel critter's moving parts.
//!
//! A moving part turning about its hinge opens a wedge between its root and
//! its host. Its joint cap fills that wedge: voxels of the host carried by
//! the part, up to two cells into the host from each face where the part
//! touches it. At rest the cap lies inside the host. It is inset one voxel
//! from every surface of the host it would otherwise share: a cap voxel is
//! kept only where, for each side the cap may show, neither it nor any of
//! the eight voxels round it in that side's plane carries a face of the
//! host the critter shows there, so no face of the cap lies in the plane
//! of a face the host shows, overlapping it or beside it. A part with no
//! cap voxel left, or none touching its host, has no cap and is reported
//! ([`super::PixelCrittersExtension::caps_omitted`]).
//!
//! The hinge is the point about which a turn of the part pokes least into
//! the rest of the critter: of the middle of the faces where it touches its
//! host and the corners of their bounding box, the one about which turns of
//! [`HINGE_TURN`] degrees either way, in the picture's plane, leave the
//! fewest of the part's voxel centres inside other parts' voxels.

use std::f64::consts::PI;

use avatar_svg::wild::math;

use super::voxels::{step, Occupancy, NB6};

/// The turn, in degrees, a hinge is chosen for.
pub const HINGE_TURN: f64 = 25.0;

/// Two steps across the plane of a face along `d`.
fn across(d: [i32; 3]) -> [[i32; 3]; 2] {
    if d[0] != 0 {
        [[0, 1, 0], [0, 0, 1]]
    } else if d[1] != 0 {
        [[1, 0, 0], [0, 0, 1]]
    } else {
        [[1, 0, 0], [0, 1, 0]]
    }
}

/// The voxels of the cap of `part` on `host`: host voxels one or two steps
/// into the host from each face the part shares with it, inset as the
/// module documentation says, none already in another cap (`capped`).
pub(super) fn cap(occ: &Occupancy, part: usize, host: usize, capped: &[[i32; 3]]) -> Vec<[i32; 3]> {
    let mut out: Vec<[i32; 3]> = Vec::new();
    // Whether the host shows a face facing `d` at voxel `w`.
    let shown =
        |w: [i32; 3], d: [i32; 3]| occ.get(w) == Some(host) && occ.get(step(w, d)).is_none();
    let inset = |v: [i32; 3]| {
        NB6.iter().all(|&d| {
            if occ.get(step(v, d)) == Some(part) {
                return true;
            }
            let [s, t] = across(d);
            (-1..=1).all(|a| {
                (-1..=1).all(|b| {
                    let w = step(
                        v,
                        [
                            s[0] * a + t[0] * b,
                            s[1] * a + t[1] * b,
                            s[2] * a + t[2] * b,
                        ],
                    );
                    !shown(w, d)
                })
            })
        })
    };
    for (p, owner) in occ.filled() {
        if owner != part {
            continue;
        }
        for d in NB6 {
            let h = step(p, d);
            if occ.get(h) != Some(host) {
                continue;
            }
            let deeper = step(h, d);
            let candidates = if occ.get(deeper) == Some(host) {
                vec![h, deeper]
            } else {
                vec![h]
            };
            for v in candidates {
                if inset(v) && !out.contains(&v) && !capped.contains(&v) {
                    out.push(v);
                }
            }
        }
    }
    out.sort_by_key(|v| Occupancy::index(*v));
    out
}

/// The hinge of `part`, in voxel units of the space ([`super::voxels`]),
/// and its tip: the centre of its voxel farthest from the hinge.
/// `follows` tells which parts turn with it (itself and what hangs on it),
/// whose voxels a turn may pass through. A part that touches its host
/// nowhere turns about its own middle, or, when it `leans`, about the faces
/// where it touches other parts, if it does.
pub(super) fn hinge(
    occ: &Occupancy,
    part: usize,
    host: usize,
    follows: &dyn Fn(usize) -> bool,
    leans: bool,
) -> ([f64; 3], [f64; 3]) {
    let centre = |v: [i32; 3]| v.map(|a| f64::from(a) + 0.5);
    let own: Vec<[f64; 3]> = occ
        .filled()
        .filter(|(_, p)| *p == part)
        .map(|(v, _)| centre(v))
        .collect();
    // The middles of the faces the part shares with the parts `with` names.
    let shared = |with: &dyn Fn(usize) -> bool| {
        let mut out: Vec<[f64; 3]> = Vec::new();
        for (p, owner) in occ.filled() {
            if owner != part {
                continue;
            }
            for d in NB6 {
                if occ.get(step(p, d)).is_some_and(with) {
                    let c = centre(p);
                    out.push([
                        c[0] + 0.5 * f64::from(d[0]),
                        c[1] + 0.5 * f64::from(d[1]),
                        c[2] + 0.5 * f64::from(d[2]),
                    ]);
                }
            }
        }
        out
    };
    let mut contacts = shared(&|p| p == host);
    if contacts.is_empty() && leans {
        contacts = shared(&|p| !follows(p));
    }
    let mean = |points: &[[f64; 3]]| {
        let n = points.len() as f64;
        let mut m = [0.0; 3];
        for p in points {
            for k in 0..3 {
                m[k] += p[k];
            }
        }
        m.map(|v| v / n)
    };
    let hinge = if contacts.is_empty() {
        mean(&own)
    } else {
        let mut lo = contacts[0];
        let mut hi = contacts[0];
        for p in &contacts {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let mut candidates = vec![mean(&contacts)];
        for corner in 0..8 {
            let pick = |k: usize| if corner >> k & 1 == 0 { lo[k] } else { hi[k] };
            let c = [pick(0), pick(1), pick(2)];
            if !candidates.contains(&c) {
                candidates.push(c);
            }
        }
        let angle = HINGE_TURN * PI / 180.0;
        let (sin, cos) = (math::sin(angle), math::cos(angle));
        let pokes = |about: [f64; 3]| -> usize {
            let mut n = 0;
            for s in [sin, -sin] {
                for p in &own {
                    let (dx, dy) = (p[0] - about[0], p[1] - about[1]);
                    let q = [
                        about[0] + dx * cos - dy * s,
                        about[1] + dx * s + dy * cos,
                        p[2],
                    ];
                    let v = q.map(|a| a.floor() as i32);
                    if occ.get(v).is_some_and(|o| !follows(o)) {
                        n += 1;
                    }
                }
            }
            n
        };
        let mut best = (candidates[0], pokes(candidates[0]));
        for &c in &candidates[1..] {
            let n = pokes(c);
            if n < best.1 {
                best = (c, n);
            }
        }
        best.0
    };
    let mut tip = own[0];
    let far = |p: [f64; 3]| {
        let d = [p[0] - hinge[0], p[1] - hinge[1], p[2] - hinge[2]];
        d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
    };
    for &p in &own[1..] {
        if far(p) > far(tip) {
            tip = p;
        }
    }
    (hinge, tip)
}
