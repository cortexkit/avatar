//! The solids only a grown Sprout has: fruit and roses with a rim of their
//! own, long fruit turned from their outlines, and thorns whose foot lies
//! where the 2D draws it.

use avatar_sprouts::layout::Spline;
use avatar_svg::wild::math;

use super::solids::{
    face_normals_into_vertices, oriented, outline_side, sound, Density, BLADE_SAMPLES,
};
use crate::mesh::{Mesh, Solid, ROOT_DOME, TIP_POINT};

/// The mesh of `positions` and `triangles`, turned to face outward.
fn solid(positions: Vec<[f64; 3]>, triangles: Vec<[u32; 3]>) -> Option<Solid> {
    let mut mesh = Mesh {
        normals: vec![[0.0, 0.0, 1.0]; positions.len()],
        projection: positions.iter().map(|p| [p[0], p[1]]).collect(),
        textured_front: vec![false; triangles.len()],
        positions: positions.iter().map(|p| p.map(|v| v + 0.0)).collect(),
        triangles,
        pixel_finish: None,
        knit: None,
    };
    oriented(&mut mesh);
    face_normals_into_vertices(&mut mesh);
    let rough = vec![false; mesh.positions.len()];
    Some(Solid { mesh, rough })
}

/// A closed skin over rings of `n` points each, from the point `first`
/// before them to the point `last` after them.
fn skin(first: [f64; 3], rings: &[Vec<[f64; 3]>], last: [f64; 3]) -> Option<Solid> {
    let n = rings.first()?.len();
    let mut positions = vec![first];
    positions.extend(rings.iter().flatten());
    let end = positions.len() as u32;
    positions.push(last);
    let at = |ring: usize, k: usize| (1 + ring * n + k % n) as u32;
    let mut triangles = Vec::new();
    for k in 0..n {
        triangles.push([0, at(0, k + 1), at(0, k)]);
        for r in 0..rings.len() - 1 {
            triangles.push([at(r, k), at(r, k + 1), at(r + 1, k + 1)]);
            triangles.push([at(r, k), at(r + 1, k + 1), at(r + 1, k)]);
        }
        triangles.push([at(rings.len() - 1, k), at(rings.len() - 1, k + 1), end]);
    }
    solid(positions, triangles)
}

/// A tube through the points of `spine` with a half-width at each, and
/// `thickness` times as deep as wide, with `segments` points round.
///
/// It starts blunt, as whatever a Sprout's tubes grow from hides where they
/// start, and ends in a rounded point as long as it is wide to each side
/// there, as [`crate::mesh::spine_tube`]'s do.
pub(super) fn stem(
    spine: &[[f64; 2]],
    half_widths: &[f64],
    thickness: f64,
    segments: u32,
) -> Option<Solid> {
    let last = spine.len().checked_sub(1).filter(|last| *last > 0)?;
    let step = |k: usize| {
        let d = [spine[k + 1][0] - spine[k][0], spine[k + 1][1] - spine[k][1]];
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
        [d[0] / l, d[1] / l]
    };
    // The way the tube runs at each point: halfway between the steps to
    // either side.
    let along = |k: usize| {
        let (a, b) = (step(k.saturating_sub(1)), step(k.min(last - 1)));
        let d = [a[0] + b[0], a[1] + b[1]];
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-9);
        [d[0] / l, d[1] / l]
    };
    let circle: Vec<[f64; 2]> = (0..segments)
        .map(|k| {
            let a = 2.0 * std::f64::consts::PI * f64::from(k) / f64::from(segments);
            [math::cos(a), math::sin(a)]
        })
        .collect();
    let ring = |[x, y]: [f64; 2], d: [f64; 2], w: f64| -> Vec<[f64; 3]> {
        circle
            .iter()
            .map(|[c, s]| [x - d[1] * w * c, y + d[0] * w * c, thickness * w * s])
            .collect()
    };
    let mut rings: Vec<Vec<[f64; 3]>> = (0..=last)
        .map(|k| ring(spine[k], along(k), half_widths[k]))
        .collect();
    let on = |p: [f64; 2], d: [f64; 2], far: f64| [p[0] + d[0] * far, p[1] + d[1] * far];
    let (end, way, w) = (spine[last], along(last), half_widths[last]);
    let caps = if segments < 12 { 2 } else { 3 };
    for k in 1..caps {
        let a = std::f64::consts::FRAC_PI_2 * f64::from(k) / f64::from(caps);
        let (s, c) = (math::sin(a), math::cos(a));
        rings.push(ring(
            on(end, way, w * s),
            way,
            w * c * (1.0 - TIP_POINT * s * s),
        ));
    }
    let root = on(spine[0], along(0), -ROOT_DOME * half_widths[0]);
    let tip = on(end, way, w);
    skin([root[0], root[1], 0.0], &rings, [tip[0], tip[1], 0.0])
}

/// Where the segments from `a` to `b` and from `c` to `d` cross.
fn crossing(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> Option<[f64; 2]> {
    let (u, v, w) = (
        [b[0] - a[0], b[1] - a[1]],
        [d[0] - c[0], d[1] - c[1]],
        [c[0] - a[0], c[1] - a[1]],
    );
    let area = u[0] * v[1] - u[1] * v[0];
    if area.abs() < 1e-12 {
        return None;
    }
    let t = (w[0] * v[1] - w[1] * v[0]) / area;
    let q = (w[0] * u[1] - w[1] * u[0]) / area;
    let on = |x: f64| (0.0..=1.0).contains(&x);
    (on(t) && on(q)).then(|| [a[0] + t * u[0], a[1] + t * u[1]])
}

/// The spine and half-widths of a tube with the inside of its sharp bends
/// drawn out to where the drawing has it.
///
/// Where a limb bends more tightly than it is wide, the edge on the inside
/// of the bend runs past itself and back. The drawing fills all of it, so
/// what one sees is the corner where the edge crosses itself. The
/// cross-sections in between fan out about that corner here, from close to it
/// to where the outside of the limb was, so that they no longer cross each
/// other.
pub(super) fn fanned(spine: &[[f64; 2]], half_widths: &[f64]) -> (Vec<[f64; 2]>, Vec<f64>) {
    /// How far from the corner the cross-sections start, over their length.
    const START: f64 = 0.04;
    /// The longest bend that counts as one, over the half-width: a coil's
    /// edge meets itself again a whole turn later, and that is no corner.
    const LONGEST: f64 = 6.0;
    let last = spine.len() - 1;
    let length = |k: usize| {
        let d = [spine[k + 1][0] - spine[k][0], spine[k + 1][1] - spine[k][1]];
        (d[0] * d[0] + d[1] * d[1]).sqrt()
    };
    let step = |k: usize| {
        let l = length(k).max(1e-12);
        [
            (spine[k + 1][0] - spine[k][0]) / l,
            (spine[k + 1][1] - spine[k][1]) / l,
        ]
    };
    let mut sides = [1.0, -1.0].map(|side| {
        (0..=last)
            .map(|k| {
                let (a, b) = (step(k.saturating_sub(1)), step(k.min(last - 1)));
                let d = [a[0] + b[0], a[1] + b[1]];
                let far = side * half_widths[k] / (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-9);
                [spine[k][0] - d[1] * far, spine[k][1] + d[0] * far]
            })
            .collect::<Vec<[f64; 2]>>()
    });
    for inner in 0..2 {
        let edge = sides[inner].clone();
        let mut i = 0;
        while i + 2 < last {
            let mut run = length(i) + length(i + 1);
            let mut corner = None;
            for j in i + 2..last {
                run += length(j);
                if run > LONGEST * half_widths[i] {
                    break;
                }
                if let Some(at) = crossing(edge[i], edge[i + 1], edge[j], edge[j + 1]) {
                    corner = Some((at, j));
                }
            }
            let Some((at, j)) = corner else {
                i += 1;
                continue;
            };
            for k in i + 1..=j {
                let out = sides[1 - inner][k];
                sides[inner][k] = [0, 1].map(|c| at[c] + START * (out[c] - at[c]));
            }
            i = j;
        }
    }
    let [left, right] = sides;
    left.iter()
        .zip(&right)
        .map(|(a, b)| {
            let d = [b[0] - a[0], b[1] - a[1]];
            (
                [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])],
                0.5 * (d[0] * d[0] + d[1] * d[1]).sqrt(),
            )
        })
        .unzip()
}

/// The spine and half-widths of a tube that grows out of the body, with the
/// foot it has inside the body rounded off. The drawing cuts it square there
/// and hides that behind the body, or welds the two into one outline, but
/// where the body slopes away from it a corner of a square foot would stick
/// out as a fin.
pub(super) fn rooted(spine: &[[f64; 2]], half_widths: &[f64]) -> (Vec<[f64; 2]>, Vec<f64>) {
    /// How far up the tube the rounding reaches, over the foot's half-width,
    /// and at most, in canvas units: a foot lies about that deep.
    const REACH: f64 = 0.8;
    const DEEPEST: f64 = 8.0;
    /// Where on that stretch the foot gets a cross-section, and how wide.
    const FOOT: [[f64; 2]; 3] = [[0.0, 0.5], [0.3, 0.8], [0.65, 0.95]];
    let reach = (REACH * half_widths[0]).min(DEEPEST);
    let mut along = 0.0;
    let (mut points, mut widths) = (Vec::new(), Vec::new());
    let mut foot = FOOT.iter().peekable();
    for k in 0..spine.len() - 1 {
        let (a, b) = (spine[k], spine[k + 1]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
        while let Some([at, wide]) = foot.next_if(|f| f[0] * reach < along + l) {
            let t = (at * reach - along) / l;
            points.push([a[0] + t * d[0], a[1] + t * d[1]]);
            let w = half_widths[k] + t * (half_widths[k + 1] - half_widths[k]);
            widths.push(wide * w);
        }
        along += l;
        if along >= reach || k + 2 == spine.len() {
            points.push(b);
            widths.push(half_widths[k + 1]);
        }
    }
    (points, widths)
}

/// A round knob on a body: the half of a ball of `radius` round `centre`
/// that faces `out`, a unit direction, with a shallow end inside the body.
/// It has `round` points round it and `rings` rings from its top to where it
/// is widest.
pub(super) fn knob(
    centre: [f64; 3],
    out: [f64; 3],
    radius: f64,
    round: usize,
    rings: usize,
) -> Option<Solid> {
    let unit = |v: [f64; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        v.map(|x| x / l)
    };
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    // Two directions across it, the first level.
    let level = if out[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let side = unit(cross(level, out));
    let up = cross(out, side);
    let at = |far: f64, a: f64, b: f64| {
        [0, 1, 2].map(|k| centre[k] + radius * (far * out[k] + a * side[k] + b * up[k]))
    };
    let all: Vec<Vec<[f64; 3]>> = (1..=rings)
        .map(|r| {
            let a = std::f64::consts::FRAC_PI_2 * r as f64 / rings as f64;
            let (s, c) = (math::sin(a), math::cos(a));
            (0..round)
                .map(|k| {
                    let b = 2.0 * std::f64::consts::PI * k as f64 / round as f64;
                    at(c, s * math::cos(b), s * math::sin(b))
                })
                .collect()
        })
        .collect();
    skin(at(1.0, 0.0, 0.0), &all, at(-0.5, 0.0, 0.0))
}

/// A soft ball round `centre` whose widest ring, seen from the front, is the
/// closed outline `rim`, and which is `ratio` times as deep as it is wide.
pub(super) fn blob(
    centre: [f64; 2],
    radius: f64,
    rim: &Spline,
    ratio: f64,
    density: Density,
) -> Option<Solid> {
    let wanted = density.ball_segments(radius) as usize;
    let per = wanted.div_ceil(rim.points.len().max(1)).max(1);
    let rim: Vec<[f64; 2]> = rim.polygon(per).iter().map(|p| [p.0, p.1]).collect();
    // From the front to the back, as many rings as give cells about as long
    // as they are wide, one of them the rim itself.
    let half = (rim.len() / 4).max(2);
    let deep = ratio * radius;
    let rings: Vec<Vec<[f64; 3]>> = (1..2 * half)
        .map(|r| {
            let a = std::f64::consts::FRAC_PI_2 * r as f64 / half as f64;
            let (out, up) = (math::sin(a), math::cos(a));
            rim.iter()
                .map(|p| {
                    [
                        centre[0] + out * (p[0] - centre[0]),
                        centre[1] + out * (p[1] - centre[1]),
                        deep * up,
                    ]
                })
                .collect()
        })
        .collect();
    let pole = |z: f64| [centre[0], centre[1], z];
    skin(pole(deep), &rings, pole(-deep))
}

/// A solid turned from the closed `outline` of a long fruit, which runs from
/// where the fruit hangs down its right side to its tip and back up its left:
/// at every place along it as wide as the outline and `ratio` times as deep.
pub(super) fn plump(outline: &Spline, ratio: f64, density: Density) -> Option<Solid> {
    let n = outline.points.len() / 2;
    if n < 2 || !outline.closed || outline.points.len() != 2 * n {
        return None;
    }
    let poly: Vec<[f64; 2]> = outline
        .polygon(BLADE_SAMPLES)
        .iter()
        .map(|p| [p.0, p.1])
        .collect();
    // Two stations to a curve, and four on the two at the ends, where the
    // outline turns fastest.
    let mut sides: Vec<[[f64; 2]; 2]> = Vec::new();
    for j in 0..n {
        let steps = if j == 0 || j + 1 == n { 4 } else { 2 };
        for q in 0..steps {
            let s = q * BLADE_SAMPLES / steps;
            sides.push([true, false].map(|right| outline_side(&poly, n, j, s, right)));
        }
    }
    let (base, tip) = (sides[0][0], poly[n * BLADE_SAMPLES]);
    let half = |[r, l]: &[[f64; 2]; 2]| {
        let d = [r[0] - l[0], r[1] - l[1]];
        0.5 * (d[0] * d[0] + d[1] * d[1]).sqrt()
    };
    let widest = sides.iter().map(half).fold(0.0, f64::max);
    let segments = density.ball_segments(widest) as usize;
    let rings: Vec<Vec<[f64; 3]>> = sides[1..]
        .iter()
        .map(|side| {
            let [r, l] = side;
            let deep = ratio * half(side);
            (0..segments)
                .map(|k| {
                    let a = 2.0 * std::f64::consts::PI * k as f64 / segments as f64;
                    let c = 0.5 * math::cos(a);
                    [
                        0.5 * (r[0] + l[0]) + c * (r[0] - l[0]),
                        0.5 * (r[1] + l[1]) + c * (r[1] - l[1]),
                        deep * math::sin(a),
                    ]
                })
                .collect()
        })
        .collect();
    let made = skin([base[0], base[1], 0.0], &rings, [tip[0], tip[1], 0.0])?;
    sound(&made.mesh).then_some(made)
}

/// A cone from the base edge `a` to `b` of a drawn triangle to its tip: seen
/// from the front it is the triangle, and it is `ratio` times as deep at its
/// foot as it is wide. `None` for one with no length or width.
pub(super) fn spike(
    a: [f64; 2],
    tip: [f64; 2],
    b: [f64; 2],
    ratio: f64,
    density: Density,
) -> Option<Solid> {
    let middle = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
    let side = [0.5 * (b[0] - a[0]), 0.5 * (b[1] - a[1])];
    let radius = (side[0] * side[0] + side[1] * side[1]).sqrt();
    let long = [tip[0] - middle[0], tip[1] - middle[1]];
    let across = (long[0] * side[1] - long[1] * side[0]).abs();
    if radius <= 1e-6 || across <= 1e-6 * radius {
        return None;
    }
    let n = density.tube_segments(radius) as usize;
    let step = std::f64::consts::PI / n as f64;
    // The points lie half a step off the base edge, so that spikes that
    // share a foot never share a point of their rings, and that much further
    // out, so that the two next to each corner still reach it.
    let out = 1.0 / math::cos(step);
    let ring: Vec<[f64; 3]> = (0..n)
        .map(|k| {
            let t = step * (2 * k + 1) as f64;
            let c = out * math::cos(t);
            [
                middle[0] + c * side[0],
                middle[1] + c * side[1],
                ratio * radius * math::sin(t),
            ]
        })
        .collect();
    // The foot has a rim of its own, so that it stays flat where it shows.
    let mut positions = ring.clone();
    positions.push([tip[0], tip[1], 0.0]);
    positions.extend(ring);
    positions.push([middle[0], middle[1], 0.0]);
    let (apex, cap, centre) = (n as u32, n + 1, (2 * n + 1) as u32);
    let mut triangles = Vec::new();
    for k in 0..n {
        let j = (k + 1) % n;
        triangles.push([k as u32, j as u32, apex]);
        triangles.push([centre, (cap + j) as u32, (cap + k) as u32]);
    }
    solid(positions, triangles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use avatar_sprouts::layout::SplinePoint;

    fn spline(points: &[(f64, f64)]) -> Spline {
        Spline {
            points: points
                .iter()
                .map(|&point| SplinePoint {
                    point,
                    tension: 1.0,
                })
                .collect(),
            closed: true,
        }
    }

    /// The box round a mesh's vertices.
    fn extent(solid: &Solid) -> ([f64; 3], [f64; 3]) {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &solid.mesh.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    }

    /// A blob reaches as far as its rim to each side, one side further than
    /// the other, and as deep as asked.
    #[test]
    fn a_blob_has_its_rim() {
        let rim = spline(&[
            (12.0, 0.0),
            (7.0, 7.0),
            (0.0, 9.0),
            (-7.0, 6.0),
            (-9.0, 0.0),
            (-7.0, -7.0),
            (0.0, -10.0),
            (7.0, -7.0),
        ]);
        let b = blob([0.0, 0.0], 10.0, &rim, 0.8, Density::finest(true)).expect("a blob");
        let (lo, hi) = extent(&b);
        assert!((hi[0] - 12.0).abs() < 0.1 && (lo[0] + 9.0).abs() < 0.2);
        assert!((hi[2] - 8.0).abs() < 1e-9 && (lo[2] + 8.0).abs() < 1e-9);
    }

    /// A spike covers its triangle from the front, also a hooked one.
    #[test]
    fn a_spike_is_as_long_and_wide_as_its_triangle() {
        let (a, tip, b) = ([-3.0, 0.0], [5.0, -12.0], [3.0, 0.0]);
        let s = spike(a, tip, b, 0.9, Density::finest(true)).expect("a spike");
        let (lo, hi) = extent(&s);
        assert!((lo[0] + 3.0).abs() < 1e-9 && (lo[1] + 12.0).abs() < 1e-9);
        assert!((hi[1]).abs() < 1e-9 && (hi[2] - 2.7).abs() < 0.3);
    }
}
