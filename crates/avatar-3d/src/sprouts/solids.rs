//! The solids a Sprout is built from, in canvas units (x across, y down, z
//! toward the viewer): tubes along a spine with their widths, thin sheets
//! from a lens or from an outline, balls and cones, and the cup that turns
//! a sheet's edges toward the viewer.

use avatar_sprouts::layout::{Blade, Lens, Spline};
use avatar_svg::wild::math;

use crate::inflated::edges::segment_distance;
use crate::inflated::{clip_floor, thin_spine, thinned};
use crate::mesh::{
    check, inflate, sphere, spine_tube, Inflation, Mesh, MeshError, Region, Solid, SpineTube,
};

/// How finely the shoots, roots and coat are meshed: level 0 is the
/// finest; each level after it coarsens what costs the most triangles
/// first (the tubes' sides and points, the sheets' rows and the balls'
/// rings), and a creature over [`super::TRIANGLE_CAP`] is built again
/// at the next level, up to the coarsest: 2, or 3 for a grown creature.
///
/// A grown creature, one of version 4 or later, spends its triangles where
/// they show: its tubes and balls get as many points round as their size
/// needs to look round, and its tubes a cross-section only where they bend
/// or swell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Density {
    level: u8,
    grown: bool,
}

impl Density {
    /// The finest level, for a creature that is `grown` or not.
    pub fn finest(grown: bool) -> Self {
        Self { level: 0, grown }
    }

    /// The next coarser level, if there is one.
    pub fn coarser(self) -> Option<Self> {
        let coarsest = if self.grown { 3 } else { 2 };
        (self.level < coarsest).then_some(Self {
            level: self.level + 1,
            ..self
        })
    }

    /// The level, 0 for the finest.
    pub fn level(self) -> u8 {
        self.level
    }

    /// Whether the creature is grown.
    pub fn grown(self) -> bool {
        self.grown
    }

    fn pick<T: Copy>(self, values: [T; 3]) -> T {
        values[usize::from(self.level.min(2))]
    }

    /// The least multiple of 4, from 8 to `most`, of points round a circle
    /// of `radius` between which its edge strays at most `slack` from the
    /// circle.
    fn round(radius: f64, slack: f64, most: u32) -> u32 {
        (2..most / 4)
            .map(|k| 4 * k)
            .find(|&n| radius * (1.0 - math::cos(std::f64::consts::PI / f64::from(n))) <= slack)
            .unwrap_or(most)
    }

    /// Points round a tube of `radius`: [`TUBE_SEGMENTS`] for one at least
    /// [`THIN_TUBE`] in radius at level 0, else [`LINE_SEGMENTS`]. Round a
    /// grown creature's, as many as keep within [`Self::tube_slack`].
    pub fn tube_segments(self, radius: f64) -> u32 {
        if self.grown {
            return Self::round(radius, self.tube_slack(), 24);
        }
        if radius < THIN_TUBE || self.level > 0 {
            LINE_SEGMENTS
        } else {
            TUBE_SEGMENTS
        }
    }

    /// How far, in canvas units, a grown creature's tube may stray from the
    /// drawn one: 0.14, half a pixel where the creature is 860 pixels tall,
    /// then more.
    pub fn tube_slack(self) -> f64 {
        self.pick([0.14, 0.3, 0.6])
    }

    /// The most points of its spine a tube follows: 12, 8, 6.
    pub fn tube_points(self) -> usize {
        self.pick([TUBE_POINTS, 8, 6])
    }

    /// Stations along a lens sheet: 9, 6, 4, 3.
    pub fn lens_stations(self) -> usize {
        if self.level > 2 {
            return 3;
        }
        self.pick([LENS_STATIONS, 6, 4])
    }

    /// Points round a lens sheet's section: [`LENS_SECTION`], then 6.
    pub fn lens_section(self) -> usize {
        if self.level > 2 {
            6
        } else {
            LENS_SECTION
        }
    }

    /// Points round a ball of `radius`: 16, 12 or 8 at least
    /// [`SMALL_BALL`] across, 8 round a smaller one. Round a grown
    /// creature's, as many as its size needs, up to 32.
    pub fn ball_segments(self, radius: f64) -> u32 {
        if self.grown {
            return Self::round(radius, self.pick([0.07, 0.16, 0.4]), 32);
        }
        if radius < 0.5 * SMALL_BALL {
            BALL_SEGMENTS / 2
        } else {
            self.pick([BALL_SEGMENTS, 12, 8])
        }
    }

    /// How much coarser than level 0's an outline sheet's grid is: 1,
    /// 1.4, 2.
    pub fn sheet_scale(self) -> f64 {
        self.pick([1.0, 1.4, 2.0])
    }
}

/// Points round a tube at least [`THIN_TUBE`] in radius; a thinner one
/// takes [`LINE_SEGMENTS`].
pub const TUBE_SEGMENTS: u32 = 12;

/// The radius below which a tube is thin, in canvas units.
pub const THIN_TUBE: f64 = 2.5;

/// Points round a thin tube, a cone and a lens sheet.
pub const LINE_SEGMENTS: u32 = 8;

/// The most points of its spine a tube follows before long segments are
/// split.
pub const TUBE_POINTS: usize = 12;

/// The longest segment of a tube's spine, over its radius.
pub const SEGMENT_REACH: f64 = 12.0;

/// Points round a ball; a small one takes half as many.
pub const BALL_SEGMENTS: u32 = 16;

/// A ball less wide than this, in canvas units, is small.
pub const SMALL_BALL: f64 = 8.0;

/// Stations along a lens sheet.
pub const LENS_STATIONS: usize = 9;

/// A sheet's grid cell over the radius of the largest disc inside it,
/// between [`SHEET_CELL_MIN`] and [`SHEET_CELL_MAX`] canvas units, and at
/// most [`SHEET_CELLS`] cells over its area, as Wild++'s sheets are.
pub const SHEET_CELL: f64 = 0.7;

/// The finest grid a sheet is first tried on, in canvas units.
pub const SHEET_CELL_MIN: f64 = 1.0;

/// The coarsest grid a sheet is meshed on for its width alone.
pub const SHEET_CELL_MAX: f64 = 3.0;

/// The most grid cells a sheet covers.
pub const SHEET_CELLS: f64 = 25.0;

/// The coarsest a large sheet's grid may be, over its inside radius.
pub const SHEET_CELL_WIDEST: f64 = 0.9;

/// Where a sheet's grid levels next to z = 0 lie, over the cell.
pub const SHEET_LEVELS: f64 = 0.05;

/// How many grids, each finer than the last, a sheet is tried on.
pub const SHEET_TRIES: usize = 5;

/// The cosine of the sharpest turn a tube's spine keeps at one point,
/// 50 degrees: a tendril's tight coil is eased past it so its tube does
/// not fold.
const TURN_COS: f64 = 0.642_787_609_686_539_3;

/// The most a corner of a grown outline moves, over the distance it is
/// grown by.
const MITER_LIMIT: f64 = 2.0;

fn len2(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1])).sqrt()
}

/// `ring`, wound with a positive signed area, grown outward by `by`: each
/// corner moved along the bisector of its edges' outward normals as far as
/// keeps both edges `by` out, at most [`MITER_LIMIT`] times `by`, as
/// Wild++'s shapes are grown.
pub(super) fn grown(ring: &[[f64; 2]], by: f64) -> Vec<[f64; 2]> {
    if by <= 0.0 || ring.len() < 3 {
        return ring.to_vec();
    }
    let n = ring.len();
    let normal = |i: usize| {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = (dx * dx + dy * dy).sqrt();
        if l > 0.0 {
            [dy / l, -dx / l]
        } else {
            [0.0, 0.0]
        }
    };
    (0..n)
        .map(|i| {
            let (u, v) = (normal((i + n - 1) % n), normal(i));
            let m = [u[0] + v[0], u[1] + v[1]];
            let l2 = m[0] * m[0] + m[1] * m[1];
            if l2 <= 1e-12 {
                return ring[i];
            }
            let step = (2.0 * by / l2).min(MITER_LIMIT * by / l2.sqrt());
            [ring[i][0] + m[0] * step, ring[i][1] + m[1] * step]
        })
        .collect()
}

/// Whether some triangle of `mesh` has no area: under a millionth of the
/// squared diagonal of the mesh's box, as [`check::well_shaped`] measures.
pub(super) fn degenerate(mesh: &Mesh) -> bool {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &mesh.positions {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let d = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let least = 1e-6 * (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
    mesh.triangles.iter().any(|t| {
        let n = face_normal(mesh, *t);
        let area = 0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        area.is_nan() || area < least
    })
}

/// Whether a mesh is watertight, faces out and has no triangle without
/// area.
pub(super) fn sound(mesh: &Mesh) -> bool {
    check::watertight(mesh).is_ok() && check::outward(mesh).is_ok() && !degenerate(mesh)
}

/// The face normal of triangle `t`, its length twice the triangle's area.
pub(super) fn face_normal(mesh: &Mesh, t: [u32; 3]) -> [f64; 3] {
    let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
    let (u, v) = (
        [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
        [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
    );
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

/// The most corrections [`mend_normals`] makes to one vertex's normal.
const MEND_STEPS: usize = 256;

/// Gives each vertex of `mesh` whose normal faces away from one of its
/// triangles the first of these that faces every one of them: the
/// area-weighted mean of its triangles' normals, then a direction found by
/// adding, a fixed number of times at most, the unit normal of the
/// triangle it faces least to the plain mean of their unit normals; with
/// none, the last direction tried. Wild++'s leaned parts are mended the
/// same way.
pub(super) fn mend_normals(mesh: &mut Mesh) {
    let n = mesh.positions.len();
    let mut faces: Vec<Vec<[f64; 3]>> = vec![Vec::new(); n];
    for t in &mesh.triangles {
        let f = face_normal(mesh, *t);
        for i in t {
            faces[*i as usize].push(f);
        }
    }
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let unit = |a: [f64; 3]| {
        let l = dot(a, a).sqrt();
        (l > 0.0).then(|| a.map(|v| v / l + 0.0))
    };
    for (normal, faces) in mesh.normals.iter_mut().zip(&faces) {
        let agrees = |c: [f64; 3]| faces.iter().all(|f| dot(c, *f) > 0.0);
        if agrees(*normal) {
            continue;
        }
        let area = faces
            .iter()
            .fold([0.0; 3], |s, f| [s[0] + f[0], s[1] + f[1], s[2] + f[2]]);
        if let Some(c) = unit(area).filter(|c| agrees(*c)) {
            *normal = c;
            continue;
        }
        let units: Vec<[f64; 3]> = faces.iter().filter_map(|f| unit(*f)).collect();
        let mut d = units
            .iter()
            .fold([0.0; 3], |s, f| [s[0] + f[0], s[1] + f[1], s[2] + f[2]]);
        for _ in 0..MEND_STEPS {
            let Some(worst) = units
                .iter()
                .min_by(|a, b| dot(d, **a).total_cmp(&dot(d, **b)))
            else {
                break;
            };
            if dot(d, *worst) > 0.0 {
                break;
            }
            d = [d[0] + worst[0], d[1] + worst[1], d[2] + worst[2]];
        }
        if let Some(c) = unit(d) {
            *normal = c;
        }
    }
}

/// Moves a solid along z.
pub(super) fn shift_z(solid: &mut Solid, dz: f64) {
    for p in &mut solid.mesh.positions {
        p[2] = (p[2] + dz) + 0.0;
    }
}

/// The least and greatest z of a solid's vertices.
pub(super) fn z_range(solid: &Solid) -> [f64; 2] {
    solid
        .mesh
        .positions
        .iter()
        .fold([f64::INFINITY, f64::NEG_INFINITY], |r, p| {
            [r[0].min(p[2]), r[1].max(p[2])]
        })
}

/// A tube along `spine` with half-width `half_widths[i]` at point `i`,
/// `thickness` times as deep as wide: its spine thinned to [`TUBE_POINTS`]
/// points, long segments split, and a point the tube turns too sharply at
/// dropped until it can be swept. `None` when it cannot be swept.
pub(super) fn tube(
    spine: &[[f64; 2]],
    half_widths: &[f64],
    thickness: f64,
    density: Density,
) -> Option<Solid> {
    if density.grown() {
        return grown_tube(spine, half_widths, thickness, density);
    }
    let most = density.tube_points();
    let mut points: Vec<([f64; 2], f64)> = Vec::new();
    for (p, w) in spine.iter().zip(half_widths) {
        if points.last().is_none_or(|q| q.0 != *p) {
            points.push((*p, w.max(0.05)));
        }
    }
    if points.len() < 2 {
        return None;
    }
    if points.len() > most {
        let last = points.len() - 1;
        points = (0..most).map(|k| points[k * last / (most - 1)]).collect();
    }
    let widest = points.iter().map(|p| p.1).fold(0.0, f64::max);
    let mut split = vec![points[0]];
    for w in points.windows(2) {
        let ((a, wa), (b, wb)) = (w[0], w[1]);
        let pieces = (len2(a, b) / (SEGMENT_REACH * wa.min(wb).max(0.5)))
            .ceil()
            .clamp(1.0, 8.0) as usize;
        for k in 1..=pieces {
            let t = k as f64 / pieces as f64;
            split.push((
                [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])],
                wa + t * (wb - wa),
            ));
        }
    }
    let mut points = split;
    // A point the tube bends at more tightly than its width allows, so that
    // the inside of the bend would fold over itself, is dropped.
    let mut k = 1;
    while k + 1 < points.len() {
        let (p, q, r) = (points[k - 1].0, points[k].0, points[k + 1].0);
        let (a, b) = ([q[0] - p[0], q[1] - p[1]], [r[0] - q[0], r[1] - q[1]]);
        let (la, lb) = (len2(p, q), len2(q, r));
        let cross = (a[0] * b[1] - a[1] * b[0]).abs();
        let dot = a[0] * b[0] + a[1] * b[1];
        // The inner side moves back by w·tan(θ/2) at a turn of θ.
        let reach = points[k].1 * cross / (la * lb + dot).max(1e-12);
        // A turn of more than 50 degrees at one point is dropped too.
        if dot <= TURN_COS * la * lb || reach > 0.5 * la.min(lb) {
            points.remove(k);
        } else {
            k += 1;
        }
    }
    swept(points, thickness, density.tube_segments(widest))
}

/// A tube of a grown creature along `spine`: as [`tube`], with the points
/// that keep its edges within the density's slack of the drawn ones.
///
/// Where the spine bends more tightly than the tube is wide, as at the end
/// of a coil, no tube may follow it. The drawing has a round blob there, and
/// so has this: a ball at each place the tube leaves out.
fn grown_tube(
    spine: &[[f64; 2]],
    half_widths: &[f64],
    thickness: f64,
    density: Density,
) -> Option<Solid> {
    /// The longest stretch between two cross-sections, in canvas units, so
    /// that a tube bends smoothly when the creature's bones along it turn, and
    /// the most such stretches.
    const STRETCH: f64 = 10.0;
    const STRETCHES: f64 = 6.0;
    /// The most a tube strays from its line, over its half-width: a coil
    /// needs its points close together however thin it is.
    const STRAY: f64 = 0.15;
    /// How far from the tube's middle line a drawn point is left out, and
    /// how far apart the balls that stand for such points lie, over the
    /// half-width there.
    const LEFT_OUT: f64 = 0.5;
    const BEADS: f64 = 0.7;
    let (mut points, mut widths): (Vec<[f64; 2]>, Vec<f64>) = (Vec::new(), Vec::new());
    for (p, w) in spine.iter().zip(half_widths) {
        if points.last().is_none_or(|q| len2(*q, *p) > 1e-6) {
            points.push(*p);
            widths.push(w.max(0.05));
        }
    }
    if points.len() < 2 {
        return None;
    }
    let length: f64 = points.windows(2).map(|w| len2(w[0], w[1])).sum();
    let least = (length / STRETCH).ceil().clamp(1.0, STRETCHES) as usize;
    let widest = widths.iter().copied().fold(0.0, f64::max);
    let slack = density.tube_slack().min(STRAY * widest);
    // The tube's own line, and the places it leaves out.
    type Line = (Vec<[f64; 2]>, Vec<f64>);
    let left_out = |(points, widths): Line, (kept, _): &Line| -> Vec<([f64; 2], f64)> {
        let mut out: Vec<([f64; 2], f64)> = Vec::new();
        for (p, w) in points.into_iter().zip(widths) {
            let far = kept
                .windows(2)
                .map(|k| segment_distance(p, k[0], k[1]))
                .fold(f64::INFINITY, f64::min);
            if far > LEFT_OUT * w && out.last().is_none_or(|b| len2(b.0, p) > BEADS * w) {
                out.push((p, w));
            }
        }
        out
    };
    // A bend like a knee's needs its inside drawn out to the corner the
    // drawing has there; a coil, which bends as tightly all the way, has no
    // such corner and needs its inside held back.
    let fan = super::round::fanned(&points, &widths);
    let mut line = thinned(&fan.0, &fan.1, slack, least);
    let mut beads = left_out(fan, &line);
    if !beads.is_empty() {
        let held = thin_spine(&points, &widths, slack, least);
        let fewer = left_out((points, widths), &held);
        if fewer.len() < beads.len() {
            (line, beads) = (held, fewer);
        }
    }
    let segments = density.tube_segments(widest);
    let mut solids = vec![super::round::stem(&line.0, &line.1, thickness, segments)?];
    for (p, w) in beads {
        solids.extend(ball_of(p, w, thickness, segments));
    }
    joined(&solids)
}

/// A tube through `points`, each with its half-width, with `segments` points
/// round; points it cannot be swept through are left out.
fn swept(mut points: Vec<([f64; 2], f64)>, thickness: f64, segments: u32) -> Option<Solid> {
    loop {
        let path: Vec<[f64; 2]> = points.iter().map(|p| p.0).collect();
        let widths: Vec<f64> = points.iter().map(|p| p.1).collect();
        match spine_tube(&SpineTube {
            spine: &path,
            half_widths: &widths,
            thickness,
            segments,
        }) {
            Ok(mut solid) => {
                mend_normals(&mut solid.mesh);
                return Some(solid);
            }
            Err(MeshError::PathTooSharp { index }) if points.len() > 2 => {
                let drop = index.clamp(1, points.len() - 2);
                points.remove(drop);
            }
            Err(_) => return None,
        }
    }
}

/// The half-width profile of a lens along its length: for the inner ones of
/// `samples` + 1 stations along its first side, how far along the lens from
/// its base each lies and how far from its middle line.
fn lens_profile(lens: &Lens, samples: usize) -> Vec<(f64, f64)> {
    let [[c1, c2, tip], _] = lens.cubics();
    let base = lens.base;
    let d = lens.direction;
    let n = (-d.1, d.0);
    (1..samples)
        .map(|k| {
            let t = k as f64 / samples as f64;
            let u = 1.0 - t;
            let (a, b, c, e) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            let p = (
                a * base.0 + b * c1.0 + c * c2.0 + e * tip.0 - base.0,
                a * base.1 + b * c1.1 + c * c2.1 + e * tip.1 - base.1,
            );
            (p.0 * d.0 + p.1 * d.1, (p.0 * n.0 + p.1 * n.1).abs())
        })
        .collect()
}

/// How many stations a lens's profile is measured at.
const LENS_SAMPLES: usize = 36;

/// Points round a lens sheet's section.
pub const LENS_SECTION: usize = 8;

/// A thin closed sheet the shape of `lens`, widened by `extra` on each
/// side and cupped by `cup` ([`cup`]'s amount): rings of
/// [`LENS_SECTION`] points at stations along the lens's middle line, each
/// as wide as the lens there and `ratio` times as deep on each side,
/// closed by a point at the lens's base and one at its tip, so from the
/// front it spans the lens from end to end and ends where the 2D's tip
/// lies.
pub(super) fn lens_sheet(
    lens: &Lens,
    extra: f64,
    ratio: f64,
    cup: f64,
    density: Density,
) -> Option<Solid> {
    let length = lens.length;
    if length <= 0.0 || lens.half_width <= 0.0 {
        return None;
    }
    let (count, section) = (density.lens_stations(), density.lens_section());
    // A grown creature's lens has its stations where its outline turns, so
    // that a blunt tip is round.
    let own = density.grown().then(|| lens_profile(lens, count + 1));
    let profile = lens_profile(lens, LENS_SAMPLES);
    let d = lens.direction;
    let across = [-d.1, d.0];
    let widest = lens.half_width + extra;
    let k = cup / widest;
    let width_at = |s: f64| {
        profile
            .windows(2)
            .find(|w| w[0].0 <= s && s <= w[1].0)
            .map_or(0.0, |w| {
                let span = w[1].0 - w[0].0;
                let f = if span > 0.0 { (s - w[0].0) / span } else { 0.0 };
                w[0].1 + f * (w[1].1 - w[0].1)
            })
    };
    // The point at `along` units along the middle line, `side` across it
    // and `up` toward the viewer, cupped.
    let at = |along: f64, side: f64, up: f64| {
        [
            lens.base.0 + d.0 * along + across[0] * side,
            lens.base.1 + d.1 * along + across[1] * side,
            up + k * side * side,
        ]
    };
    let mut positions = vec![at(0.0, 0.0, 0.0)];
    for i in 0..count {
        let (s, w) = match &own {
            Some(own) => (own[i].0, own[i].1 + extra),
            None => {
                let s = length * (0.06 + 0.88 * i as f64 / (count - 1) as f64);
                (s, width_at(s) + extra)
            }
        };
        if w <= 0.0 {
            return None;
        }
        for j in 0..section {
            let a = 2.0 * std::f64::consts::PI * j as f64 / section as f64;
            positions.push(at(s, w * math::cos(a), ratio * w * math::sin(a)));
        }
    }
    let tip = positions.len();
    positions.push(at(length, 0.0, 0.0));
    let ring = |i: usize, j: usize| (1 + i * section + j % section) as u32;
    let mut triangles = Vec::new();
    for j in 0..section {
        triangles.push([0, ring(0, j + 1), ring(0, j)]);
        for i in 0..count - 1 {
            triangles.push([ring(i, j), ring(i, j + 1), ring(i + 1, j + 1)]);
            triangles.push([ring(i, j), ring(i + 1, j + 1), ring(i + 1, j)]);
        }
        triangles.push([ring(count - 1, j), ring(count - 1, j + 1), tip as u32]);
    }
    let mut mesh = Mesh {
        normals: vec![[0.0, 0.0, 1.0]; positions.len()],
        projection: positions.iter().map(|p| [p[0], p[1]]).collect(),
        textured_front: vec![false; triangles.len()],
        positions,
        triangles,
        pixel_finish: None,
        knit: None,
    };
    oriented(&mut mesh);
    face_normals_into_vertices(&mut mesh);
    let rough = vec![false; mesh.positions.len()];
    Some(Solid { mesh, rough })
}

/// Turns every triangle of a closed mesh round if they wind inward.
pub(super) fn oriented(mesh: &mut Mesh) {
    if check::signed_volume(mesh) < 0.0 {
        for t in &mut mesh.triangles {
            t.swap(1, 2);
        }
    }
}

/// Gives each vertex of `mesh` the area-weighted mean of its triangles'
/// normals, mended where that faces away from one of them.
pub(super) fn face_normals_into_vertices(mesh: &mut Mesh) {
    let mut sums = vec![[0.0; 3]; mesh.positions.len()];
    for t in &mesh.triangles {
        let f = face_normal(mesh, *t);
        for i in t {
            let s = &mut sums[*i as usize];
            *s = [s[0] + f[0], s[1] + f[1], s[2] + f[2]];
        }
    }
    for (n, s) in mesh.normals.iter_mut().zip(&sums) {
        let l = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
        if l > 0.0 {
            *n = s.map(|v| v / l + 0.0);
        }
    }
    mend_normals(mesh);
}

/// The radius of a disc about as large as fits in `ring`: twice its area
/// over its perimeter.
fn inside_radius(ring: &[[f64; 2]]) -> f64 {
    let area = super::union::signed_area(ring).abs();
    let perimeter: f64 = (0..ring.len())
        .map(|i| len2(ring[i], ring[(i + 1) % ring.len()]))
        .sum();
    if perimeter > 0.0 {
        2.0 * area / perimeter
    } else {
        0.0
    }
}

/// A thin closed sheet filling `ring` (wound with a positive signed area),
/// inflated on each side by `ratio` times the radius of a disc about as
/// large as fits in it, on cells as Wild++'s sheets are; `None` when it
/// cannot be meshed.
pub(super) fn outline_sheet(ring: &[[f64; 2]], ratio: f64, density: Density) -> Option<Solid> {
    if ring.len() < 3 {
        return None;
    }
    let radius = inside_radius(ring);
    if radius <= 0.0 {
        return None;
    }
    let region = Region::new(&[ring.to_vec()]).ok()?;
    let area = super::union::signed_area(ring).abs();
    let mut cell = density.sheet_scale()
        * (SHEET_CELL * radius)
            .clamp(SHEET_CELL_MIN, SHEET_CELL_MAX)
            .max((area / SHEET_CELLS).sqrt().min(SHEET_CELL_WIDEST * radius));
    let depth = ratio * radius;
    let mut fallback = None;
    for _ in 0..SHEET_TRIES {
        let spec = Inflation {
            cell,
            front: depth.max(0.25 * cell),
            back: depth.max(0.25 * cell),
            base: None,
            axis: None,
            cap: None,
            scale: None,
            levels: Some(SHEET_LEVELS),
            swell: None,
        };
        if let Ok(solid) = inflate(&region, &spec) {
            if sound(&solid.mesh) {
                return Some(solid);
            }
            fallback.get_or_insert(solid);
        }
        cell *= 0.7;
    }
    fallback
}

/// Points taken along each cubic piece of a blade's outline while its
/// stations are chosen: every station count tried ([`BLADE_STEPS`])
/// divides it.
pub const BLADE_SAMPLES: usize = 12;

/// The station counts each piece of a blade's outline is tried with,
/// fewest first.
pub const BLADE_STEPS: [usize; 5] = [1, 2, 3, 4, 6];

/// The farthest, in canvas units, the 2D outline may stray from a blade
/// sheet's rim between two stations at the finest density; coarser
/// densities allow [`Density::sheet_scale`] times as far.
pub const BLADE_TOLERANCE: f64 = 0.15;

/// The directions round a blade sheet's section, as (across, depth): an
/// eighth of a turn apart, from the rim on the outline's right side up over
/// the midrib to its left side and back under.
const BLADE_SECTION: [[f64; 2]; LENS_SECTION] = [
    [1.0, 0.0],
    [SQRT_HALF, SQRT_HALF],
    [0.0, 1.0],
    [-SQRT_HALF, SQRT_HALF],
    [-1.0, 0.0],
    [-SQRT_HALF, -SQRT_HALF],
    [0.0, -1.0],
    [SQRT_HALF, -SQRT_HALF],
];

/// The square root of one half.
const SQRT_HALF: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// Point `s` of [`BLADE_SAMPLES`] along piece `j` of the right side (from
/// the base to the tip) of a blade outline traced into `poly`, `n` pieces
/// to a side, or of its left side, which the outline traces back from the
/// tip to the base.
pub(super) fn outline_side(
    poly: &[[f64; 2]],
    n: usize,
    j: usize,
    s: usize,
    right: bool,
) -> [f64; 2] {
    let i = if right {
        j * BLADE_SAMPLES + s
    } else {
        (2 * n - j) * BLADE_SAMPLES - s
    };
    poly[i % poly.len()]
}

/// The farthest one piece of an outline, its [`BLADE_SAMPLES`] points and
/// the next piece's first given by `point`, strays from the polyline
/// through every `stride`-th of them.
fn piece_strays(point: &dyn Fn(usize) -> [f64; 2], stride: usize) -> f64 {
    let mut most: f64 = 0.0;
    for s in 0..=BLADE_SAMPLES {
        let from = (s / stride).min(BLADE_SAMPLES / stride - 1) * stride;
        let (a, b) = (point(from), point(from + stride));
        let p = point(s);
        let ab = [b[0] - a[0], b[1] - a[1]];
        let l = ab[0] * ab[0] + ab[1] * ab[1];
        let t = if l > 0.0 {
            (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / l).clamp(0.0, 1.0)
        } else {
            0.0
        };
        most = most.max(len2(p, [a[0] + t * ab[0], a[1] + t * ab[1]]));
    }
    most
}

/// The fewest of [`BLADE_STEPS`] stations that keep each of `pieces`
/// within `tolerance` of the polyline through them.
fn piece_steps(pieces: &[&dyn Fn(usize) -> [f64; 2]], tolerance: f64) -> usize {
    BLADE_STEPS
        .iter()
        .copied()
        .find(|&steps| {
            pieces
                .iter()
                .all(|point| piece_strays(*point, BLADE_SAMPLES / steps) <= tolerance)
        })
        .unwrap_or(BLADE_STEPS[BLADE_STEPS.len() - 1])
}

/// The signed area of the triangle `abc`, positive when it turns
/// counterclockwise in x and y.
fn turn(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]))
}

/// A thin closed sheet the shape of `blade`, built along its midrib rather
/// than on a grid, so that from the front its rim is the 2D outline
/// itself: `None` where the outline does not run as the 2D's blades do
/// (the base, the right edge, the tip, the left edge back, one cubic piece
/// per midrib segment on each side) or the sheet would fold over itself.
///
/// Each piece of the outline and its mirror piece on the other side are
/// cut at the fewest of [`BLADE_STEPS`] stations that keep the outline
/// within [`BLADE_TOLERANCE`] of the rim between them; the midrib is cut at
/// the same shares of its matching segment. At each station a ring of
/// [`LENS_SECTION`] points runs from the outline's point on the right side
/// over the midrib's point to the outline's point on the left side and back
/// under, each half an elliptic arc as deep at the midrib as `ratio` times
/// the radius of a disc about as large as fits in the blade, times the
/// station's half-width over the widest's (as an inflated sheet is), with
/// the base and the tip closed by single points.
///
/// A grown blade may be so wide for how it bends that the lines across it
/// cross on the inside of the bend. It is then built along the middle
/// between its two edges instead, and where that crosses itself too, without
/// the stations that do.
pub(super) fn blade_sheet(blade: &Blade, ratio: f64, density: Density) -> Option<Solid> {
    let sheet = |along| sheet_along(blade, along, ratio, density);
    let made = sheet(Along::Midrib);
    if made.is_some() || !density.grown() {
        return made;
    }
    sheet(Along::Middle).or_else(|| sheet(Along::Uncrossed))
}

/// The stations of a blade whose two halves both go on in their own sense
/// from each to the next: the others are left out. `None` when too few are
/// left.
fn uncrossed(stations: &[[[f64; 2]; 3]]) -> Option<Vec<[[f64; 2]; 3]>> {
    // How far each half goes on from station `a` to `b`, as areas.
    let goes_on = |a: &[[f64; 2]; 3], b: &[[f64; 2]; 3]| {
        [1, 2].map(|side| {
            let (one, two) = (turn(a[0], b[0], b[side]), turn(a[0], b[side], a[side]));
            [one, two]
        })
    };
    let mut sense = [0.0; 2];
    for w in stations.windows(2) {
        for (s, areas) in sense.iter_mut().zip(goes_on(&w[0], &w[1])) {
            *s += areas[0] + areas[1];
        }
    }
    let whole = sense[0].abs().max(sense[1].abs());
    let fits = |a: &[[f64; 2]; 3], b: &[[f64; 2]; 3]| {
        goes_on(a, b)
            .iter()
            .zip(&sense)
            .all(|(areas, s)| areas.iter().all(|area| area * s.signum() >= -1e-9 * whole))
    };
    let (first, last) = (stations.first()?, stations.last()?);
    let mut kept = vec![*first];
    for s in &stations[1..stations.len() - 1] {
        if fits(&kept[kept.len() - 1], s) {
            kept.push(*s);
        }
    }
    while kept.len() > 1 && !fits(&kept[kept.len() - 1], last) {
        kept.pop();
    }
    kept.push(*last);
    (kept.len() > 4).then_some(kept)
}

/// The line a blade's sheet is built along.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Along {
    /// Its midrib, as drawn.
    Midrib,
    /// The middle between its edges.
    Middle,
    /// That middle, without the stations whose lines across it cross the one
    /// before.
    Uncrossed,
}

/// [`blade_sheet`] along one line.
fn sheet_along(blade: &Blade, line: Along, ratio: f64, density: Density) -> Option<Solid> {
    let n = blade.midrib.len().checked_sub(1)?;
    if n < 2 || !blade.outline.closed || blade.outline.points.len() != 2 * n {
        return None;
    }
    let poly: Vec<[f64; 2]> = blade
        .outline
        .polygon(BLADE_SAMPLES)
        .into_iter()
        .map(|p| [p.0, p.1])
        .collect();
    if poly.len() != 2 * n * BLADE_SAMPLES {
        return None;
    }
    let mid: Vec<[f64; 2]> = blade.midrib.iter().map(|p| [p.0, p.1]).collect();
    let tolerance = BLADE_TOLERANCE * density.sheet_scale();
    // Each station: the midrib's point and the outline's on the right and
    // the left.
    let mut stations: Vec<[[f64; 2]; 3]> = Vec::new();
    for j in 0..n {
        let steps = piece_steps(
            &[&|s| outline_side(&poly, n, j, s, true), &|s| {
                outline_side(&poly, n, j, s, false)
            }],
            tolerance,
        );
        let stride = BLADE_SAMPLES / steps;
        for q in 0..steps {
            let s = q * stride;
            let t = s as f64 / BLADE_SAMPLES as f64;
            let (a, b) = (mid[j], mid[j + 1]);
            let right = outline_side(&poly, n, j, s, true);
            let left = outline_side(&poly, n, j, s, false);
            let middle = if line == Along::Midrib {
                [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
            } else {
                [0.5 * (right[0] + left[0]), 0.5 * (right[1] + left[1])]
            };
            stations.push([middle, right, left]);
        }
    }
    stations.push([mid[n]; 3]);
    if line == Along::Uncrossed {
        stations = uncrossed(&stations)?;
    }
    let last = stations.len() - 1;
    let halves: Vec<[f64; 2]> = stations
        .iter()
        .map(|[m, r, l]| [len2(*m, *r), len2(*m, *l)])
        .collect();
    let widest = halves
        .iter()
        .map(|h| 0.5 * (h[0] + h[1]))
        .fold(0.0, f64::max);
    if widest <= 0.0
        || halves[1..last]
            .iter()
            .any(|h| h[0].min(h[1]) <= 0.01 * widest)
    {
        return None;
    }
    // Each half's quads from the midrib to the rim must all turn the same
    // way in the front view: the right half one way, the left the other.
    let mut sense = [0.0_f64; 2];
    for (side, s) in sense.iter_mut().enumerate() {
        for w in stations.windows(2) {
            let ([m0, ..], [m1, ..]) = (w[0], w[1]);
            let (e0, e1) = (w[0][1 + side], w[1][1 + side]);
            for [a, b, c] in [[m0, m1, e1], [m0, e1, e0]] {
                if a == b || b == c || a == c {
                    continue;
                }
                let area = turn(a, b, c);
                if *s == 0.0 {
                    *s = area.signum();
                }
                if area * *s <= 0.0 {
                    return None;
                }
            }
        }
    }
    if sense[0] * sense[1] >= 0.0 {
        return None;
    }
    let mut ring: Vec<[f64; 2]> = stations.iter().map(|s| s[1]).collect();
    ring.extend(stations[1..last].iter().rev().map(|s| s[2]));
    let depth = ratio * inside_radius(&ring);
    let mut positions = vec![[mid[0][0], mid[0][1], 0.0]];
    for (k, [m, r, l]) in stations.iter().enumerate().take(last).skip(1) {
        let thick = depth * 0.5 * (halves[k][0] + halves[k][1]) / widest;
        for [across, up] in BLADE_SECTION {
            let (edge, share) = if across >= 0.0 {
                (r, across)
            } else {
                (l, -across)
            };
            positions.push([
                m[0] + share * (edge[0] - m[0]),
                m[1] + share * (edge[1] - m[1]),
                thick * up,
            ]);
        }
    }
    let tip = positions.len();
    positions.push([mid[n][0], mid[n][1], 0.0]);
    let count = last - 1;
    let ring = |i: usize, j: usize| (1 + i * LENS_SECTION + j % LENS_SECTION) as u32;
    let mut triangles = Vec::new();
    for j in 0..LENS_SECTION {
        triangles.push([0, ring(0, j + 1), ring(0, j)]);
        for i in 0..count - 1 {
            triangles.push([ring(i, j), ring(i, j + 1), ring(i + 1, j + 1)]);
            triangles.push([ring(i, j), ring(i + 1, j + 1), ring(i + 1, j)]);
        }
        triangles.push([ring(count - 1, j), ring(count - 1, j + 1), tip as u32]);
    }
    let mut mesh = Mesh {
        normals: vec![[0.0, 0.0, 1.0]; positions.len()],
        projection: positions.iter().map(|p| [p[0], p[1]]).collect(),
        textured_front: vec![false; triangles.len()],
        positions,
        triangles,
        pixel_finish: None,
        knit: None,
    };
    if check::signed_volume(&mesh) < 0.0 {
        for t in &mut mesh.triangles {
            t.swap(1, 2);
        }
    }
    face_normals_into_vertices(&mut mesh);
    if !sound(&mesh) {
        return None;
    }
    let rough = vec![false; mesh.positions.len()];
    Some(Solid { mesh, rough })
}

/// Where the ring of a [`star_sheet`] between its centre and its rim lies,
/// as a share of the way out.
const STAR_RING: f64 = 0.6;

/// A thin closed sheet filling the closed outline `outline`, built out from
/// a centre rather than on a grid, so that from the front its rim is the
/// outline itself: `None` where some ray from the outline's centroid would
/// leave it and come back (the outline is not star-shaped about it).
///
/// Each cubic piece of the outline is cut at the fewest of [`BLADE_STEPS`]
/// points that keep it within [`BLADE_TOLERANCE`] of the rim, as a blade's
/// is. A ring of those points drawn toward the centre ([`STAR_RING`])
/// stand off the plane, front and back, as an ellipsoid's do, as deep at
/// the centre as `ratio` times the radius of a disc about as large as fits
/// in the outline, as an inflated sheet is.
///
/// `centres` are more points to try as the centre where the outline is not
/// star-shaped about its centroid.
pub(super) fn star_sheet(
    outline: &Spline,
    centres: &[[f64; 2]],
    ratio: f64,
    density: Density,
) -> Option<Solid> {
    let m = outline.points.len();
    if m < 3 || !outline.closed {
        return None;
    }
    let poly: Vec<[f64; 2]> = outline
        .polygon(BLADE_SAMPLES)
        .into_iter()
        .map(|p| [p.0, p.1])
        .collect();
    if poly.len() != m * BLADE_SAMPLES {
        return None;
    }
    let tolerance = BLADE_TOLERANCE * density.sheet_scale();
    let mut ring: Vec<[f64; 2]> = Vec::new();
    for j in 0..m {
        let point = |s: usize| poly[(j * BLADE_SAMPLES + s) % poly.len()];
        let steps = piece_steps(&[&point], tolerance);
        let stride = BLADE_SAMPLES / steps;
        ring.extend((0..steps).map(|q| point(q * stride)));
    }
    let area = super::union::signed_area(&ring);
    if area == 0.0 {
        return None;
    }
    // The area centroid.
    let mut c = [0.0, 0.0];
    for (i, p) in ring.iter().enumerate() {
        let q = ring[(i + 1) % ring.len()];
        let k = p[0] * q[1] - q[0] * p[1];
        c = [c[0] + (p[0] + q[0]) * k, c[1] + (p[1] + q[1]) * k];
    }
    let c = [c[0] / (6.0 * area), c[1] / (6.0 * area)];
    let n = ring.len();
    let sees_all = |c: [f64; 2]| {
        let biggest = (0..n)
            .map(|i| turn(c, ring[i], ring[(i + 1) % n]).abs())
            .fold(0.0, f64::max);
        (0..n).all(|i| turn(c, ring[i], ring[(i + 1) % n]) * area > 1e-3 * biggest)
    };
    let mut centres = std::iter::once(&c).chain(centres);
    let c = *centres.find(|c| sees_all(**c))?;
    let depth = ratio * inside_radius(&ring);
    let shares: &[f64] = &[STAR_RING];
    // Front centre, back centre, then for each ring its front and back
    // copies, then the rim.
    let mut positions = vec![[c[0], c[1], depth], [c[0], c[1], -depth]];
    for &u in shares {
        let up = depth * (1.0 - u * u).sqrt();
        for z in [up, -up] {
            positions.extend(
                ring.iter()
                    .map(|p| [c[0] + u * (p[0] - c[0]), c[1] + u * (p[1] - c[1]), z]),
            );
        }
    }
    let rim = positions.len();
    positions.extend(ring.iter().map(|p| [p[0], p[1], 0.0]));
    let at = |level: usize, back: bool, i: usize| -> u32 {
        let i = i % n;
        if level == shares.len() {
            (rim + i) as u32
        } else {
            (2 + (2 * level + usize::from(back)) * n + i) as u32
        }
    };
    let mut triangles = Vec::new();
    for back in [false, true] {
        let centre = u32::from(back);
        for i in 0..n {
            triangles.push([centre, at(0, back, i), at(0, back, i + 1)]);
            for level in 0..shares.len() {
                let (a, b) = (at(level, back, i), at(level, back, i + 1));
                let (d, e) = (at(level + 1, back, i), at(level + 1, back, i + 1));
                triangles.push([a, d, e]);
                triangles.push([a, e, b]);
            }
        }
    }
    // The back's triangles wind the other way round.
    let half = triangles.len() / 2;
    for t in &mut triangles[half..] {
        t.swap(1, 2);
    }
    let mut mesh = Mesh {
        normals: vec![[0.0, 0.0, 1.0]; positions.len()],
        projection: positions.iter().map(|p| [p[0], p[1]]).collect(),
        textured_front: vec![false; triangles.len()],
        positions,
        triangles,
        pixel_finish: None,
        knit: None,
    };
    if check::signed_volume(&mesh) < 0.0 {
        for t in &mut mesh.triangles {
            t.swap(1, 2);
        }
    }
    face_normals_into_vertices(&mut mesh);
    if !sound(&mesh) {
        return None;
    }
    let rough = vec![false; mesh.positions.len()];
    Some(Solid { mesh, rough })
}

/// A sphere of `radius` round `centre` in the plane z = 0, `ratio` times
/// as deep as wide: [`BALL_SEGMENTS`] points round, or half as many for a
/// ball under [`SMALL_BALL`] units across.
pub(super) fn ball(centre: [f64; 2], radius: f64, ratio: f64, density: Density) -> Option<Solid> {
    ball_of(centre, radius, ratio, density.ball_segments(radius))
}

/// As [`ball`], with `segments` points round.
pub(super) fn ball_of(centre: [f64; 2], radius: f64, ratio: f64, segments: u32) -> Option<Solid> {
    if radius <= 0.0 {
        return None;
    }
    let mut mesh = sphere(radius, segments, segments / 2).ok()?;
    for p in &mut mesh.positions {
        *p = [p[0] + centre[0], p[1] + centre[1], p[2] * ratio].map(|v| v + 0.0);
    }
    for n in &mut mesh.normals {
        let m = [n[0] * ratio, n[1] * ratio, n[2]];
        let l = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
        *n = m.map(|v| v / l + 0.0);
    }
    for (q, p) in mesh.projection.iter_mut().zip(&mesh.positions) {
        *q = [p[0], p[1]];
    }
    let rough = vec![false; mesh.positions.len()];
    Some(Solid { mesh, rough })
}

/// A closed cone from a base circle centred at `base`, `radius` across in
/// the plane and `ratio` times that in depth, to a point at `tip`, with
/// [`LINE_SEGMENTS`] points round; `None` for a cone with no length or
/// width.
pub(super) fn cone(base: [f64; 2], tip: [f64; 2], radius: f64, ratio: f64) -> Option<Solid> {
    let l = len2(base, tip);
    if l <= 1e-6 || radius <= 1e-6 {
        return None;
    }
    let along = [(tip[0] - base[0]) / l, (tip[1] - base[1]) / l, 0.0];
    let across = [-along[1], along[0], 0.0];
    let n = LINE_SEGMENTS as usize;
    let ring: Vec<[f64; 3]> = (0..n)
        .map(|k| {
            // Half a step off the axes, so the rings of cones that share a
            // base never share a point.
            let a = 2.0 * std::f64::consts::PI * (k as f64 + 0.5) / n as f64;
            let (c, s) = (math::cos(a), math::sin(a));
            [
                base[0] + across[0] * radius * c,
                base[1] + across[1] * radius * c,
                radius * ratio * s,
            ]
            .map(|v| v + 0.0)
        })
        .collect();
    let mut positions = ring.clone();
    let apex = positions.len();
    positions.push([tip[0], tip[1], 0.0]);
    let cap = positions.len();
    positions.extend(ring.iter().copied());
    let centre = positions.len();
    positions.push([base[0], base[1], 0.0]);
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    // Each side triangle winds so its normal faces out of the cone, and
    // each cap triangle so its normal faces back along the cone.
    let side = |k: usize| k as u32;
    for k in 0..n {
        let j = (k + 1) % n;
        let t = [side(k), side(j), apex as u32];
        triangles.push(t);
        triangles.push([centre as u32, (cap + j) as u32, (cap + k) as u32]);
    }
    let mut mesh = Mesh {
        normals: vec![[0.0, 0.0, 1.0]; positions.len()],
        projection: positions.iter().map(|p| [p[0], p[1]]).collect(),
        textured_front: vec![false; triangles.len()],
        positions,
        triangles,
        pixel_finish: None,
        knit: None,
    };
    // The winding above faces out for one sense of `across`; flip every
    // triangle if the cone's volume came out negative.
    if check::signed_volume(&mesh) < 0.0 {
        for t in &mut mesh.triangles {
            t.swap(1, 2);
        }
    }
    let back = [-along[0], -along[1], 0.0];
    let mut sums = vec![[0.0; 3]; mesh.positions.len()];
    for t in &mesh.triangles {
        let f = face_normal(&mesh, *t);
        for i in t {
            let s = &mut sums[*i as usize];
            *s = [s[0] + f[0], s[1] + f[1], s[2] + f[2]];
        }
    }
    for (i, s) in sums.iter().enumerate() {
        mesh.normals[i] = if i >= cap {
            back
        } else {
            let l = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
            s.map(|v| v / l + 0.0)
        };
    }
    for (t, tag) in mesh.triangles.iter().zip(mesh.textured_front.iter_mut()) {
        *tag = face_normal_z(&mesh.positions, *t) > 0.0;
    }
    let rough = vec![false; mesh.positions.len()];
    Some(Solid { mesh, rough })
}

fn face_normal_z(positions: &[[f64; 3]], t: [u32; 3]) -> f64 {
    let [a, b, c] = t.map(|i| positions[i as usize]);
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Cups a sheet lying along the polyline `middle`: each vertex comes toward
/// the viewer by `amount · w · (d / w)²`, `d` its distance in the plane
/// from the middle line and `w` the sheet's half-width, so the edges curl
/// up and the front view does not change. Normals follow the surface's new
/// slope.
pub(super) fn cup(solid: &mut Solid, middle: &[[f64; 2]], half_width: f64, amount: f64) {
    if amount == 0.0 || half_width <= 0.0 || middle.len() < 2 {
        return;
    }
    let k = amount / half_width;
    let mesh = &mut solid.mesh;
    for (p, n) in mesh.positions.iter_mut().zip(mesh.normals.iter_mut()) {
        // The nearest point of the middle line, and the unit direction
        // from it to the vertex in the plane.
        let mut best = (f64::INFINITY, [0.0, 0.0]);
        for w in middle.windows(2) {
            let (a, b) = (w[0], w[1]);
            let ab = [b[0] - a[0], b[1] - a[1]];
            let l = ab[0] * ab[0] + ab[1] * ab[1];
            let t = if l > 0.0 {
                (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / l).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let q = [a[0] + t * ab[0], a[1] + t * ab[1]];
            let d = [p[0] - q[0], p[1] - q[1]];
            let dd = d[0] * d[0] + d[1] * d[1];
            if dd < best.0 {
                best = (dd, d);
            }
        }
        let d = best.0.sqrt();
        p[2] = (p[2] + k * d * d) + 0.0;
        // z = z₀ + k·d² has slope 2·k·d along the direction away from the
        // middle; a normal n of the old surface becomes n − nz·∇c.
        if d > 0.0 {
            let g = [2.0 * k * best.1[0], 2.0 * k * best.1[1]];
            let m = [n[0] - n[2] * g[0], n[1] - n[2] * g[1], n[2]];
            let l = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
            if l > 0.0 {
                *n = m.map(|v| v / l + 0.0);
            }
        }
    }
    mend_normals(mesh);
}

/// `solid` cut at the floor ([`clip_floor`]); where the cut leaves a
/// triangle without area, as where a vertex lies a hair off the floor, the
/// solid is cut again moved a hundredth of a unit further down, up to
/// [`CLIP_TRIES`] times.
pub(super) fn clip(solid: &Solid, ground: f64) -> Option<Solid> {
    clip_until(solid, ground, 0.01, |mesh| !degenerate(mesh))
}

/// [`clip`] for a leg of a grown creature. One that bends sharply right at
/// the floor may be cut along a line that crosses itself, and part of the cut
/// then faces up: it is cut again too, in steps of a twentieth of a unit.
pub(super) fn clip_leg(solid: &Solid, ground: f64) -> Option<Solid> {
    clip_until(solid, ground, 0.05, sound)
}

/// `solid` cut at the floor, and again moved `step` further down each time,
/// until the cut is `good`.
fn clip_until(
    solid: &Solid,
    ground: f64,
    step: f64,
    good: impl Fn(&Mesh) -> bool,
) -> Option<Solid> {
    let mut out = clip_floor(solid, ground)?;
    for k in 1..=CLIP_TRIES {
        if good(&out.mesh) {
            break;
        }
        let mut moved = solid.clone();
        for p in &mut moved.mesh.positions {
            p[1] += step * k as f64;
        }
        for q in &mut moved.mesh.projection {
            q[1] += step * k as f64;
        }
        match clip_floor(&moved, ground) {
            Some(c) => out = c,
            None => break,
        }
    }
    Some(out)
}

/// How many times [`clip`] cuts a solid again.
pub const CLIP_TRIES: usize = 4;

/// Joins solids into one mesh, each keeping its own vertices.
pub(super) fn joined(solids: &[Solid]) -> Option<Solid> {
    let mut out: Option<Solid> = None;
    for s in solids {
        match &mut out {
            None => out = Some(s.clone()),
            Some(o) => {
                let base = o.mesh.positions.len() as u32;
                o.mesh.positions.extend(&s.mesh.positions);
                o.mesh.normals.extend(&s.mesh.normals);
                o.mesh.projection.extend(&s.mesh.projection);
                o.mesh
                    .triangles
                    .extend(s.mesh.triangles.iter().map(|t| t.map(|i| i + base)));
                o.mesh.textured_front.extend(&s.mesh.textured_front);
                o.rough.extend(&s.rough);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cone is closed, faces out and has no triangle without area.
    #[test]
    fn a_cone_is_sound() {
        let c = cone([0.0, 0.0], [10.0, -4.0], 2.0, 0.8).expect("a cone");
        assert!(sound(&c.mesh));
    }

    /// A lens sheet is closed and faces out, and from the front it spans
    /// its lens from end to end.
    #[test]
    fn a_lens_sheet_spans_its_lens() {
        let lens = Lens {
            base: (0.0, 0.0),
            direction: (0.0, -1.0),
            length: 20.0,
            half_width: 5.0,
            roundness: 0.5,
        };
        let s = lens_sheet(&lens, 0.0, 0.18, 0.2, Density::finest(false)).expect("a sheet");
        assert!(sound(&s.mesh));
        let top = s.mesh.positions.iter().map(|p| p[1]).fold(0.0, f64::min);
        assert_eq!(top, -20.0);
    }
}
