//! The drupelets of a grown berry: round knobs all over it but on its front,
//! where the drawing paints them round the face.
//!
//! The 2D draws one at each place round the outline. Those are built where
//! they are drawn, and the rest carries on from them. Two drupelets that face
//! each other across the outline are the ends of a row that runs round the
//! back of the body, and between two such rows lies one shifted by half a
//! drupelet, so that each sits in the gap between four others, as on a real
//! berry. The rows also reach a little way round to the front, up to the
//! face.

use avatar_sprouts::layout::{Layout, Version};
use avatar_svg::wild::layout::Bounds;
use avatar_svg::wild::math;

use super::body::ring_of;
use super::grown::OUTLINE_POINTS;
use super::round::knob;
use super::solids::clip;
use super::union::wound;
use super::INK;
use crate::mesh::{Mesh, Solid};

/// How many triangles a berry's body is meshed with at the most: little of it
/// shows between its drupelets.
pub(super) const TRIANGLES: usize = 2200;

/// Whether the creature is a grown berry. The discs welded to its body are
/// its drupelets: too small and too close together for the grid, which would
/// leave a smooth edge. Each is a solid of its own. The earlier versions'
/// berries keep the smooth body they have.
pub(super) fn is_berry(layout: &Layout) -> bool {
    layout.version() == Version::V4 && layout.body().kind == "berry"
}

/// A drupelet: a ball of `radius` round `centre`, half of it out of the body
/// in the unit direction `out`.
#[derive(Clone, Copy, Debug)]
struct Drupelet {
    centre: [f64; 3],
    out: [f64; 3],
    radius: f64,
}

impl Drupelet {
    /// Whether, seen from the front, it lies clear of all the `marks`.
    fn clear_of(&self, marks: &[Bounds]) -> bool {
        let ([x, y, _], r) = (self.centre, self.radius);
        marks.iter().all(|m| {
            let near = [x.clamp(m.left, m.right), y.clamp(m.top, m.bottom)];
            let d = [x - near[0], y - near[1]];
            d[0] * d[0] + d[1] * d[1] >= r * r
        })
    }
}

/// The drupelets of a berry, each in its place.
pub(super) struct Drupelets {
    /// Those the 2D draws round the outline, and those that carry on from
    /// them.
    rim: Vec<Drupelet>,
    rest: Vec<Drupelet>,
}

impl Drupelets {
    /// The most triangles they take together, unless a plant leaves less.
    pub const TRIANGLES: usize = 6400;

    /// The drupelets of the berry `layout` describes, whose finished body is
    /// `body`, in canvas units.
    pub fn new(layout: &Layout, body: &Mesh) -> Self {
        let rim = rim(layout);
        let rest = rest(layout, body, &rim);
        Self { rim, rest }
    }

    /// Their solids, cut at the height `ground`: as round as `room` triangles
    /// for all of them allow.
    pub fn solids(&self, room: usize, ground: f64) -> Vec<Solid> {
        /// Points round a drupelet of the outline, and rings from its top to
        /// where it is widest, and the same for the others. The first make
        /// the creature's outline from the front, so they stay round longest.
        const DETAIL: [[[usize; 2]; 2]; 7] = [
            [[12, 4], [12, 4]],
            [[12, 4], [10, 3]],
            [[12, 4], [8, 3]],
            [[12, 4], [8, 2]],
            [[12, 4], [6, 2]],
            [[10, 3], [6, 2]],
            [[8, 2], [6, 2]],
        ];
        let taken = |detail: &[[usize; 2]; 2]| {
            let [rim, rest] = detail.map(|[round, rings]| 2 * round * rings);
            rim * self.rim.len() + rest * self.rest.len()
        };
        let fits = DETAIL.iter().find(|detail| taken(detail) <= room);
        let detail = fits.unwrap_or(&DETAIL[DETAIL.len() - 1]);
        let solids = |all: &[Drupelet], [round, rings]: [usize; 2]| -> Vec<Solid> {
            all.iter()
                .filter_map(|d| knob(d.centre, d.out, d.radius, round, rings))
                .filter_map(|k| clip(&k, ground))
                .collect()
        };
        let mut out = solids(&self.rim, detail[0]);
        out.extend(solids(&self.rest, detail[1]));
        out
    }
}

/// The drupelets the 2D draws round the outline.
fn rim(layout: &Layout) -> Vec<Drupelet> {
    let b = layout.drawn_body();
    let ring = wound(&ring_of(&b.outline, OUTLINE_POINTS));
    b.discs
        .iter()
        .map(|d| {
            let c = [d.centre.0, d.centre.1];
            let [x, y] = outward(&ring, c);
            Drupelet {
                centre: [c[0], c[1], 0.0],
                out: [x, y, 0.0],
                radius: d.radius + INK,
            }
        })
        .collect()
}

/// The drupelets that carry on from those of the `rim` over the sides and the
/// back of `body`.
fn rest(layout: &Layout, body: &Mesh, rim: &[Drupelet]) -> Vec<Drupelet> {
    /// How far apart the drupelets of one row are, over what an even lattice
    /// has: a little further than round the outline, as each costs triangles.
    const APART: f64 = 1.15;
    /// How near two drupelets may come, over the distance round the outline.
    const NEAREST: f64 = 0.8;
    /// How far round to the front the rows reach, in degrees from the side.
    const FRONT: f64 = 42.0;
    /// How much smaller a drupelet is at the top and the bottom than halfway
    /// up.
    const TAPER: f64 = 0.25;
    let marks = layout.face_marks();
    let (pitch, size) = (spacing(rim), mean(rim.iter().map(|d| d.radius)));
    let inset = inset(layout, rim);
    let (top, bottom) = rim
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(t, b), d| {
            (t.min(d.centre[1]), b.max(d.centre[1]))
        });
    let mut all = rim.to_vec();
    // From the middle of the berry out, so that where rows run together near
    // its top and bottom the drupelets of the longer row stay.
    let mut rows = rows(layout);
    let middle = 0.5 * (top + bottom);
    rows.sort_by(|a, b| {
        let off = |r: &Row| (r.height() - middle).abs();
        off(a).total_cmp(&off(b))
    });
    for row in rows {
        let Some(path) = Path::round(body, &row, FRONT) else {
            continue;
        };
        let u = (row.height() - middle) / (0.5 * (bottom - top)).max(1.0);
        let smaller = 1.0 - TAPER * (u * u).min(1.0);
        let wanted = 3.0_f64.sqrt() * APART * smaller * pitch;
        let steps = (path.back / wanted).round().max(1.0);
        let step = path.back / steps;
        let shift = if row.between { 0.5 } else { 0.0 };
        // One step before the row's start and one after its end lie in front.
        for k in -2..=(steps as i32 + 2) {
            let along = (f64::from(k) + shift) * step;
            let on_rim = !row.between && (k == 0 || k == steps as i32);
            let radius = size * smaller;
            // As deep in the body as those of the outline.
            let drupelet = |along: f64| {
                let (at, out) = path.at(along)?;
                Some(Drupelet {
                    centre: [0, 1, 2].map(|c| at[c] - inset * radius * out[c]),
                    out,
                    radius,
                })
            };
            let Some(new) = (!on_rim).then(|| drupelet(along)).flatten() else {
                continue;
            };
            // One in front has a twin in front of the row's other end, and
            // there is room for both or for neither.
            let in_front = !(0.0..=path.back).contains(&along);
            let clear = |d: Drupelet| d.clear_of(&marks);
            if in_front && !(clear(new) && drupelet(path.back - along).is_some_and(clear)) {
                continue;
            }
            let apart = |d: &Drupelet| {
                let v = [0, 1, 2].map(|c| d.centre[c] - new.centre[c]);
                (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
            };
            if all.iter().all(|d| apart(d) >= NEAREST * smaller * pitch) {
                all.push(new);
            }
        }
    }
    all.split_off(rim.len())
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, n) = values.fold((0.0, 0.0), |(sum, n), v| (sum + v, n + 1.0));
    if n > 0.0 {
        sum / n
    } else {
        0.0
    }
}

/// How far each drupelet of the outline is from the one nearest to it, on
/// average.
fn spacing(rim: &[Drupelet]) -> f64 {
    let nearest = |i: usize| {
        let far = |d: &Drupelet| {
            let c = rim[i].centre;
            let v = [d.centre[0] - c[0], d.centre[1] - c[1]];
            (v[0] * v[0] + v[1] * v[1]).sqrt()
        };
        let others = rim.iter().enumerate().filter(|(j, _)| *j != i);
        others.map(|(_, d)| far(d)).fold(f64::INFINITY, f64::min)
    };
    mean((0..rim.len()).map(nearest))
}

/// How far inside the body's outline the middles of the `rim`'s drupelets
/// lie, on average, over their radius.
fn inset(layout: &Layout, rim: &[Drupelet]) -> f64 {
    let ring = wound(&ring_of(&layout.drawn_body().outline, OUTLINE_POINTS));
    mean(rim.iter().map(|d| {
        let c = [d.centre[0], d.centre[1]];
        let (edge, out) = nearest_edge(&ring, c);
        ((edge[0] - c[0]) * out[0] + (edge[1] - c[1]) * out[1]) / d.radius
    }))
}

/// A row of drupelets, by where it starts on the right of the outline and
/// where it ends on the left.
#[derive(Clone, Copy, Debug)]
struct Row {
    right: [f64; 2],
    left: [f64; 2],
    /// Whether it lies between two rows that start and end at a drupelet of
    /// the outline.
    between: bool,
}

impl Row {
    fn height(&self) -> f64 {
        0.5 * (self.right[1] + self.left[1])
    }
}

/// The rows of a berry from its top down: one from every drupelet of the
/// outline to its twin on the other side, and one between every two of those.
/// The even body says which are twins, and the drawn one where they are.
fn rows(layout: &Layout) -> Vec<Row> {
    let (even, drawn) = (&layout.body().discs, &layout.drawn_body().discs);
    let axis = layout.axis_x();
    let at = |i: usize| [drawn[i].centre.0, drawn[i].centre.1];
    let twin = |i: usize| {
        let c = even[i].centre;
        let off = |j: usize| {
            let e = even[j].centre;
            (e.0 + c.0 - 2.0 * axis).abs() + (e.1 - c.1).abs()
        };
        (0..even.len()).min_by(|&a, &b| off(a).total_cmp(&off(b)))
    };
    let mut right: Vec<usize> = (0..even.len())
        .filter(|&i| even[i].centre.0 >= axis - 1e-6)
        .collect();
    right.sort_by(|&a, &b| even[a].centre.1.total_cmp(&even[b].centre.1));
    let whole: Vec<Row> = right
        .into_iter()
        .filter_map(|i| {
            Some(Row {
                right: at(i),
                left: at(twin(i)?),
                between: false,
            })
        })
        .collect();
    let half = |a: [f64; 2], b: [f64; 2]| [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
    let between = whole.windows(2).map(|w| Row {
        right: half(w[0].right, w[1].right),
        left: half(w[0].left, w[1].left),
        between: true,
    });
    let between: Vec<Row> = between.collect();
    whole.into_iter().chain(between).collect()
}

/// The way of a row over the surface of a body, from a little in front of
/// its right side round the back to a little in front of its left.
struct Path {
    /// Points of the surface and the directions out of it, and how far along
    /// each is: from 0 on the right side to `back` on the left.
    points: Vec<([f64; 3], [f64; 3], f64)>,
    back: f64,
}

impl Path {
    /// The way of `row` round `body`, reaching `front` degrees round to the
    /// front at both ends. `None` where there is no body at that height.
    fn round(body: &Mesh, row: &Row, front: f64) -> Option<Self> {
        /// Degrees from one point to the next.
        const STEP: f64 = 6.0;
        let reach = (front / STEP).round() as i32;
        let half = (180.0 / STEP) as i32;
        let middle = 0.5 * (row.right[0] + row.left[0]);
        let mut points: Vec<([f64; 3], [f64; 3], f64)> = Vec::new();
        let mut far = 0.0;
        for k in -reach..=half + reach {
            let a = f64::from(k) * STEP * std::f64::consts::PI / 180.0;
            let (sin, cos) = (math::sin(a), math::cos(a));
            // The row may end higher or lower than it starts.
            let t = 0.5 * (1.0 - cos);
            let y = row.right[1] + t * (row.left[1] - row.right[1]);
            let (p, out) = surface(body, [middle, y], [cos, -sin])?;
            if let Some((q, _, _)) = points.last() {
                let d = [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
                far += (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            }
            points.push((p, out, far));
        }
        let start = points[reach as usize].2;
        for p in &mut points {
            p.2 -= start;
        }
        let back = points[(reach + half) as usize].2;
        Some(Self { points, back })
    }

    /// The point `along` the way and the direction out of the body there.
    fn at(&self, along: f64) -> Option<([f64; 3], [f64; 3])> {
        let w = self
            .points
            .windows(2)
            .find(|w| (w[0].2..=w[1].2).contains(&along))?;
        let t = (along - w[0].2) / (w[1].2 - w[0].2).max(1e-9);
        let mix = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|k| a[k] + t * (b[k] - a[k]));
        Some((mix(w[0].0, w[1].0), unit(mix(w[0].1, w[1].1))))
    }
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|x| x / l.max(1e-12))
}

/// Where the level ray from the point `from` of the middle plane leaves
/// `body` in the direction `way`, across and in depth, and the direction out
/// of the body there.
fn surface(body: &Mesh, from: [f64; 2], way: [f64; 2]) -> Option<([f64; 3], [f64; 3])> {
    let [x0, y] = from;
    let mut best: Option<(f64, [f64; 3])> = None;
    for t in &body.triangles {
        let corners = t.map(|i| body.positions[i as usize]);
        // Where the triangle meets the ray's level.
        let mut ends: Vec<([f64; 2], [f64; 3])> = Vec::with_capacity(2);
        for k in 0..3 {
            let (a, b) = (corners[k], corners[(k + 1) % 3]);
            if (a[1] <= y) == (b[1] <= y) {
                continue;
            }
            let s = (y - a[1]) / (b[1] - a[1]);
            let normals = [t[k], t[(k + 1) % 3]].map(|i| body.normals[i as usize]);
            ends.push((
                [a[0] + s * (b[0] - a[0]) - x0, a[2] + s * (b[2] - a[2])],
                [0, 1, 2].map(|c| normals[0][c] + s * (normals[1][c] - normals[0][c])),
            ));
        }
        let [(a, na), (b, nb)] = ends[..] else {
            continue;
        };
        // How far to the side of the ray each end lies.
        let side = |p: [f64; 2]| p[0] * way[1] - p[1] * way[0];
        let (sa, sb) = (side(a), side(b));
        if (sa <= 0.0) == (sb <= 0.0) {
            continue;
        }
        let s = sa / (sa - sb);
        let p = [a[0] + s * (b[0] - a[0]), a[1] + s * (b[1] - a[1])];
        let far = p[0] * way[0] + p[1] * way[1];
        if far > best.map_or(0.0, |b| b.0) {
            best = Some((far, [0, 1, 2].map(|c| na[c] + s * (nb[c] - na[c]))));
        }
    }
    let (far, out) = best?;
    Some(([x0 + far * way[0], y, far * way[1]], unit(out)))
}

/// The outward normal of the closed `ring`, wound with a positive signed
/// area, at the edge nearest to `p`.
fn outward(ring: &[[f64; 2]], p: [f64; 2]) -> [f64; 2] {
    nearest_edge(ring, p).1
}

/// The point of the closed `ring` nearest to `p`, and the outward normal
/// there.
fn nearest_edge(ring: &[[f64; 2]], p: [f64; 2]) -> ([f64; 2], [f64; 2]) {
    let mut best = (f64::INFINITY, p, [0.0, -1.0]);
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if l == 0.0 {
            continue;
        }
        let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (l * l)).clamp(0.0, 1.0);
        let at = [a[0] + t * d[0], a[1] + t * d[1]];
        let off = [p[0] - at[0], p[1] - at[1]];
        let far = off[0] * off[0] + off[1] * off[1];
        if far < best.0 {
            best = (far, at, [d[1] / l, -d[0] / l]);
        }
    }
    (best.1, best.2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sprouts::{body_solid, Depth};
    use avatar_svg::wild::probe_genome;

    /// Drupelets go all the way round the back of a berry, none of them lies
    /// over anything the face draws, and there are as many to the left of
    /// the axis as to the right, but for one or two on it.
    #[test]
    fn drupelets_cover_all_but_the_face() {
        let mut berries = 0;
        for seed in 0..400 {
            let mut genome = Box::new(probe_genome(seed));
            // An even one: the solid below is the body before any bend.
            genome[2048] = 0;
            let layout = Layout::from_genome(&genome, Version::V4);
            if !is_berry(&layout) || layout.bend().is_some() {
                continue;
            }
            berries += 1;
            let body = body_solid(&layout, &Depth::new(&genome)).expect("a body");
            let all = rest(&layout, &body.mesh, &rim(&layout));
            let marks = layout.face_marks();
            for d in all.iter().filter(|d| d.centre[2] > 0.0) {
                assert!(d.clear_of(&marks), "seed {seed}: {d:?} covers the face");
            }
            let axis = layout.axis_x();
            let on = |side: f64| {
                let off = |d: &&Drupelet| side * (d.centre[0] - axis) > 0.5;
                all.iter().filter(off).count() as i32
            };
            assert!((on(1.0) - on(-1.0)).abs() <= 2, "seed {seed}: uneven");
            // Seen from behind, a drupelet lies near every place of the back.
            let pitch = spacing(&rim(&layout));
            let behind = body.mesh.positions.iter().zip(&body.mesh.normals);
            for (p, _) in behind.filter(|(_, n)| n[2] < -0.5) {
                let far = |d: &Drupelet| {
                    let v = [0, 1, 2].map(|k| d.centre[k] - p[k]);
                    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
                };
                let nearest = all.iter().map(far).fold(f64::INFINITY, f64::min);
                assert!(nearest < 1.3 * pitch, "seed {seed}: bare at {p:?}");
            }
        }
        assert!(berries > 10, "{berries} berries");
    }
}
