//! How the finished 2D geometry of a grown part becomes a solid: lines with
//! half-widths become round limbs, flat outlines become plates with rounded
//! edges, and turned profiles are lathed about their own axis.

use avatar_small_robots::layout::{Bolt, Spring, Stem, Turned};

use crate::mesh::{self, Extrusion, LimbEnd, Mesh, Outline};
use crate::robot::solids::{self, add, dot, merge, or_ball, scale, sub, Affine, V3};

/// Steps round a limb, and round one no thicker than [`THIN`].
pub const SIDES: u32 = 12;
pub const THIN_SIDES: u32 = 8;
/// The half-width up to which a limb is thin, in robot units.
const THIN: f64 = 2.6;
/// How thick a hose is in the groove between two ribs, as a share of its
/// thickness.
const GROOVE: f64 = 0.8;
/// The most steps round a turned part; a small one takes fewer ([`turns`]).
pub const TURNS: u32 = 20;

/// How many steps round a turned part of this radius takes, at most `most`.
fn turns(radius: f64, most: u32) -> u32 {
    let steps = match radius {
        r if r < 3.0 => 8,
        r if r < 6.0 => 12,
        r if r < 12.0 => 16,
        r if r < 24.0 => 20,
        _ => 24,
    };
    steps.min(most)
}

/// A ball, with as many steps as its size shows.
pub fn ball(centre: V3, radius: f64) -> Mesh {
    let (steps, rings) = match radius {
        r if r < 3.0 => (8, 4),
        r if r < 6.0 => (12, 6),
        _ => (16, 8),
    };
    let made = mesh::sphere(radius.max(0.05), steps, rings);
    solids::transform(or_ball(made, [0.0; 3], radius), &Affine::translate(centre))
}

/// How far a line or an outline may stray, in robot units, when points it
/// does not need are left out.
pub const STRAY: f64 = 0.12;
/// The same for the outline of a plate, a bolt or a palm.
const PLATE_STRAY: f64 = 0.35;

/// How far `p` is from the segment from `a` to `b`.
fn off(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let l = d[0] * d[0] + d[1] * d[1];
    let t = if l > 0.0 {
        ((q[0] * d[0] + q[1] * d[1]) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let e = [q[0] - t * d[0], q[1] - t * d[1]];
    (e[0] * e[0] + e[1] * e[1]).sqrt()
}

/// The points of an open line that are needed to keep within `tol` of it,
/// its ends always among them.
pub fn simplified(points: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    let last = points.len().saturating_sub(1);
    let mut kept = vec![false; points.len()];
    if points.is_empty() {
        return Vec::new();
    }
    (kept[0], kept[last]) = (true, true);
    let mut spans = vec![(0, last)];
    while let Some((from, to)) = spans.pop() {
        let far = (from + 1..to)
            .map(|i| (i, off(points[i], points[from], points[to])))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = far.filter(|(_, d)| *d > tol) {
            kept[i] = true;
            spans.extend([(from, i), (i, to)]);
        }
    }
    let mut out: Vec<[f64; 2]> = points
        .iter()
        .zip(&kept)
        .filter_map(|(p, k)| k.then_some(*p))
        .collect();
    out.dedup();
    out
}

/// [`simplified`] for a closed outline: split at its first point and the
/// point furthest from it.
pub fn simplified_outline(points: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    let n = points.len();
    if n < 5 {
        return points.to_vec();
    }
    let away = |p: &[f64; 2]| {
        let d = [p[0] - points[0][0], p[1] - points[0][1]];
        d[0] * d[0] + d[1] * d[1]
    };
    let far = (1..n)
        .max_by(|&a, &b| away(&points[a]).total_cmp(&away(&points[b])))
        .unwrap_or(n / 2);
    let mut ring = points.to_vec();
    ring.push(points[0]);
    let mut out = simplified(&ring[..=far], tol);
    out.pop();
    out.extend(simplified(&ring[far..], tol));
    out.pop();
    out
}

/// A round limb along `points`, `radii` thick to each side, its corners bent
/// rather than mitred, closed as `ends` says. At a corner it cannot bend
/// round, because it is too thick for the way there, one limb ends and the
/// next begins, their round ends meeting in a ball.
pub fn limb(points: &[V3], radii: &[f64], ends: [LimbEnd; 2]) -> Mesh {
    limb_sided(points, radii, ends, SIDES)
}

/// [`limb`] with at most `sides` steps round, a multiple of 4.
pub fn limb_sided(points: &[V3], radii: &[f64], ends: [LimbEnd; 2], sides: u32) -> Mesh {
    let mut line: Vec<V3> = Vec::with_capacity(points.len());
    let mut wide: Vec<f64> = Vec::with_capacity(points.len());
    for (p, r) in points.iter().zip(radii) {
        let near = |q: &V3| dot(sub(*p, *q), sub(*p, *q)) < 1e-9;
        if !line.last().is_some_and(near) {
            line.push(*p);
            wide.push(r.max(0.3));
        }
    }
    let last = line.len() - 1;
    if last == 0 {
        return ball(line[0], wide[0]);
    }
    let thick = wide.iter().copied().fold(0.0, f64::max);
    let sides = if thick <= THIN { THIN_SIDES } else { sides };
    let mut runs = Vec::new();
    let mut from = 0;
    while from < last {
        // The longest run from here that bends round all its corners.
        let to = (from + 1..=last)
            .take_while(|&to| {
                let (path, wide) = bent(&line[from..=to], &wide[from..=to]);
                roomy(&path, &wide)
            })
            .last()
            .unwrap_or(from + 1);
        let (path, mut wide) = bent(&line[from..=to], &wide[from..=to]);
        if from > 0 {
            // The two balls that meet here would share edges, which belong
            // to one surface each: the second is a hair smaller.
            wide[0] *= 0.998;
        }
        let end = |outer: bool, k: usize| if outer { ends[k] } else { LimbEnd::Round };
        let mesh = mesh::limb(
            &path,
            &wide,
            sides,
            2,
            [end(from == 0, 0), end(to == last, 1)],
        );
        runs.push(or_ball(mesh, line[from], wide[0]));
        from = to;
    }
    merge(runs)
}

/// Whether every bend of a limb leaves its surface a good way to run on the
/// inside, where its rings come nearest to each other: at least a third of
/// each segment. Closer, the surface there is a crumple.
fn roomy(path: &[V3], radii: &[f64]) -> bool {
    let along: Vec<V3> = path.windows(2).map(|w| sub(w[1], w[0])).collect();
    let len: Vec<f64> = along.iter().map(|d| dot(*d, *d).sqrt()).collect();
    // At each point, the tangent of half the turn there: how much of its
    // radius a ring takes off the segments beside it.
    let bend = |i: usize| {
        if i == 0 || i == along.len() {
            return 0.0;
        }
        let c = dot(along[i - 1], along[i]) / (len[i - 1] * len[i]).max(1e-12);
        ((1.0 - c).max(0.0) / (1.0 + c).max(1e-9)).sqrt()
    };
    (0..along.len()).all(|i| {
        let taken = radii[i] * bend(i) + radii[i + 1] * bend(i + 1);
        3.0 * taken <= 2.0 * len[i]
    })
}

/// A line whose sharp corners are cut and bent: each corner turning by more
/// than about 20 degrees becomes three points along a curve, as wide a curve
/// as the limb's thickness and its segments allow.
fn bent(points: &[V3], radii: &[f64]) -> (Vec<V3>, Vec<f64>) {
    let n = points.len();
    let mut path = vec![points[0]];
    let mut wide = vec![radii[0]];
    for i in 1..n.saturating_sub(1) {
        let (a, b) = (sub(points[i], points[i - 1]), sub(points[i + 1], points[i]));
        let (la, lb) = (dot(a, a).sqrt(), dot(b, b).sqrt());
        if la < 1e-6 || lb < 1e-6 {
            continue;
        }
        let (ua, ub) = (scale(a, 1.0 / la), scale(b, 1.0 / lb));
        if dot(ua, ub) > 0.94 {
            path.push(points[i]);
            wide.push(radii[i]);
            continue;
        }
        let cut = (1.7 * radii[i]).min(0.45 * la).min(0.45 * lb);
        let before = sub(points[i], scale(ua, cut));
        let after = add(points[i], scale(ub, cut));
        // A thin limb's corner is cut once, and its normals round it.
        let along: &[f64] = if radii[i] <= THIN {
            &[0.0, 1.0]
        } else {
            &[0.0, 0.5, 1.0]
        };
        for &t in along {
            let u = 1.0 - t;
            path.push(
                [0, 1, 2]
                    .map(|k| u * u * before[k] + 2.0 * u * t * points[i][k] + t * t * after[k]),
            );
            wide.push(radii[i]);
        }
    }
    path.push(points[n - 1]);
    wide.push(radii[n - 1]);
    (path, wide)
}

/// A stem as a round limb with round ends: `at` places its points, and `ink`
/// is how much thicker it is to each side than its line.
pub fn stem(s: &Stem, ink: f64, at: impl Fn([f64; 2]) -> V3) -> Mesh {
    stem_ending(s, ink, [LimbEnd::Round; 2], SIDES, at)
}

/// [`stem`] with its ends closed as `ends` says and at most `sides` steps
/// round.
pub fn stem_ending(
    s: &Stem,
    ink: f64,
    ends: [LimbEnd; 2],
    sides: u32,
    at: impl Fn([f64; 2]) -> V3,
) -> Mesh {
    let points: Vec<V3> = s.points.iter().map(|p| at(*p)).collect();
    let radii: Vec<f64> = s.half_widths.iter().map(|w| w + ink).collect();
    limb_sided(&points, &radii, ends, sides)
}

/// A hose: a limb along a stem, cut into `ribs` ribs by narrow grooves
/// spread evenly over its points, of which it has two a rib. Its ribs break
/// its edge, so it takes no more steps round than a thin limb.
pub fn ribbed(s: &Stem, ink: f64, ribs: u32, at: impl Fn([f64; 2]) -> V3) -> Mesh {
    let round = [LimbEnd::Round; 2];
    let line: Vec<V3> = s.points.iter().map(|p| at(*p)).collect();
    let wide: Vec<f64> = s.half_widths.iter().map(|w| w + ink).collect();
    if line.len() as u32 != 2 * ribs + 1 {
        return limb(&line, &wide, round);
    }
    let (mut points, mut radii) = (Vec::new(), Vec::new());
    for rib in 0..ribs as usize {
        // Each rib starts at its groove, is full a little way on, and stays
        // so until a little before the next one.
        for (share, depth) in [(0.0, GROOVE), (0.2, 1.0), (0.8, 1.0)] {
            let along: f64 = 2.0 * share;
            let i = 2 * rib + usize::from(along >= 1.0);
            let t = along - along.floor();
            points.push(add(scale(line[i], 1.0 - t), scale(line[i + 1], t)));
            let deep = if rib == 0 { 1.0 } else { depth };
            radii.push(deep * (wide[i] * (1.0 - t) + wide[i + 1] * t));
        }
    }
    points.push(line[line.len() - 1]);
    radii.push(wide[wide.len() - 1]);
    if roomy(&points, &radii) {
        if let Ok(mesh) = mesh::limb(&points, &radii, THIN_SIDES, 2, round) {
            return mesh;
        }
    }
    limb(&line, &wide, round)
}

/// How the open end of a turned part looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mouth {
    /// Closed flat.
    Flat,
    /// Hollowed out to this share of the part's length.
    Hollow(f64),
}

/// The profile of a turned part as lathe points (radius, height), closed to
/// the axis at both ends, its far end as `mouth` says.
pub fn profile(t: &Turned, ink: f64, mouth: Mouth) -> Vec<[f64; 2]> {
    let mut points: Vec<[f64; 2]> = simplified(&t.profile, STRAY)
        .iter()
        .map(|[along, half]| [half + ink, *along])
        .collect();
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
        return points;
    };
    points.insert(0, [0.0, first[1]]);
    match mouth {
        Mouth::Flat => points.push([0.0, last[1]]),
        Mouth::Hollow(share) => {
            // A lip as thick as bent sheet metal would be on a part this
            // wide, then the bowl behind it.
            let lip = (0.16 * last[0]).clamp(0.5, 1.4);
            let deep = share * (last[1] - first[1]);
            points.push([last[0] - lip, last[1]]);
            points.push([0.55 * (last[0] - lip), last[1] - 0.7 * deep]);
            points.push([0.0, last[1] - deep]);
        }
    }
    points.dedup();
    points
}

/// Lathes `points` (radius, height along `axis` from `base`).
pub fn lathed(points: &[[f64; 2]], base: V3, axis: V3, segments: u32) -> Mesh {
    let (lo, hi) = points.iter().fold((f64::INFINITY, 0.0_f64), |(lo, hi), p| {
        (lo.min(p[1]), hi.max(p[0]))
    });
    let mesh = mesh::lathe(points, turns(hi, segments));
    let mesh = or_ball(mesh, [0.0, lo, 0.0], hi);
    solids::transform(mesh, &Affine::along(axis, base))
}

/// A short drum with rounded edges, `half` its half-length along `axis`
/// about `centre`. `segments` is a multiple of 4, as for every lathed part.
pub fn boss(centre: V3, axis: V3, radius: f64, half: f64, round: f64, segments: u32) -> Mesh {
    let c = round.min(0.9 * half).min(0.6 * radius);
    // A quarter of a circle in two steps, or in one on a small part.
    let (s, k) = (0.292_893 * c, c);
    let mut points = vec![[0.0, -half], [radius - k, -half]];
    if c > 0.9 {
        points.push([radius - s, -half + s]);
    }
    points.extend([[radius, -half + k], [radius, half - k]]);
    if c > 0.9 {
        points.push([radius - s, half - s]);
    }
    points.extend([[radius - k, half], [0.0, half]]);
    // Without rounding the three points of an edge are one.
    points.dedup();
    lathed(&points, centre, axis, segments)
}

/// A flat outline as a plate `depth` thick, its edges rounded by at most
/// `bevel`, in the outline's own drawing frame (x, y down, z).
pub fn plate(outline: &[[f64; 2]], depth: f64, bevel: f64) -> Mesh {
    let points = simplified_outline(outline, PLATE_STRAY);
    let shape = Outline::new(&points).or_else(|_| Outline::new(outline));
    let Ok(shape) = shape else {
        solids::stand_in("a ball for a plate outline the mesh module refused");
        return solids::ball([points[0][0], points[0][1], 0.0], depth);
    };
    // A small plate's edge is one cut, which the normals smooth.
    let wide = points
        .iter()
        .map(|p| (p[0] - points[0][0]).abs().max((p[1] - points[0][1]).abs()))
        .fold(0.0, f64::max);
    let round = |bevel: f64| Extrusion {
        depth,
        bevel: bevel.clamp(0.0, 0.45 * depth),
        bevel_steps: if wide < 18.0 { 1 } else { 2 },
    };
    // Most outlines have room for the bevel; what room the others have is
    // much more work to find out.
    let made = mesh::extrude(&shape, &round(bevel))
        .or_else(|_| mesh::extrude(&shape, &round(bevel.min(0.99 * shape.max_bevel(2)))))
        .or_else(|_| mesh::extrude(&shape, &round(0.0)));
    let [x, y] = points[0];
    or_ball(made, [x, y, 0.0], depth)
}

/// A bolt head: its outline as a thick button, `half` its half-depth along
/// z, with its hub standing a little out of both faces, in the outline's own
/// drawing frame.
pub fn bolt(b: &Bolt, ink: f64, half: f64) -> Mesh {
    let [x, y] = b.centre;
    let k = (b.radius + ink) / b.radius;
    let outline: Vec<[f64; 2]> = b
        .outline
        .iter()
        .map(|p| [x + (p[0] - x) * k, y + (p[1] - y) * k])
        .collect();
    let r = b.radius + ink;
    let head = plate(&outline, 2.0 * half, (0.42 * r).min(0.8 * half));
    let hub = boss(
        [x, y, 0.0],
        [0.0, 0.0, 1.0],
        b.hub.min(0.5 * r).max(0.8),
        half + 0.9,
        0.6,
        12,
    );
    merge(vec![head, hub])
}

/// A spring as a coil of round wire: each two runs of the zigzag it is drawn
/// as are one turn. `at` places its ends.
pub fn coil(s: &Spring, ink: f64, at: impl Fn([f64; 2]) -> V3) -> Mesh {
    use avatar_svg::wild::math::{cos, sin};
    let [a, b] = s.ends.map(at);
    let turns = (0.5 * f64::from(s.runs)).max(1.0);
    let steps = (turns * 8.0).ceil() as usize;
    let frame = Affine::along(sub(b, a), a);
    let length = dot(sub(b, a), sub(b, a)).sqrt();
    let wire = s.half_width + ink;
    // The wire's runs may not touch: it is thinned where they would.
    let wire = wire.min(0.36 * length / turns).max(0.5);
    let points: Vec<V3> = (0..=steps)
        .map(|i| {
            let t = i as f64 / steps as f64;
            let phi = 2.0 * std::f64::consts::PI * turns * t;
            // The ends wind in, as far as the wire can bend, to rest on
            // what the spring stands between, a foot's narrow top included.
            let swing = s.swing * (6.0 * t.min(1.0 - t)).clamp(0.45, 1.0);
            let swing = swing.max(1.9 * wire);
            frame.apply([swing * cos(phi), length * t, swing * sin(phi)])
        })
        .collect();
    let radii = vec![wire; points.len()];
    let round = [LimbEnd::Round; 2];
    if roomy(&points, &radii) {
        if let Ok(mesh) = mesh::limb(&points, &radii, THIN_SIDES, 2, round) {
            return mesh;
        }
    }
    limb(&points, &radii, round)
}

/// A plain box of half extents `half`, centred on the origin of `frame`.
pub fn brick(frame: Affine, half: V3) -> Mesh {
    solids::block(frame, half, 0.0)
}

/// Moves a mesh up or down so that its lowest point is exactly on the
/// floor.
pub fn standing(mut mesh: Mesh) -> Mesh {
    let low = mesh
        .positions
        .iter()
        .map(|p| p[1])
        .fold(f64::INFINITY, f64::min);
    for p in &mut mesh.positions {
        p[1] = (p[1] - low) + 0.0;
    }
    mesh
}
