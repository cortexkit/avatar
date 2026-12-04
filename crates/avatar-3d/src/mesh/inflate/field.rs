//! The height field a region inflates by: a Poisson solve on a square grid
//! of nodes, extended a few cells past the outline so that it can be
//! interpolated smoothly through the outline.
//!
//! The field h solves ∇²h = −1 inside the region with h = 0 on its outline.
//! Nodes beside the outline use Shortley–Weller arms: the difference along a
//! grid line that leaves the region ends where the line crosses the outline,
//! not at the next node, so the solution follows the outline between nodes.
//! A mirror plane (the axis of a symmetric region, or a flat base) holds a
//! zero-slope boundary: the node across it reads its mirror image's value.
//!
//! Outside the region, nodes within [`BAND`] cells of the outline continue
//! the one-dimensional profile of the equation, h = −g·t − t²/2 at distance
//! t past the outline, where g is the slope the solution leaves the outline
//! with nearby. Interpolating these values with the inside ones crosses zero
//! close to the outline itself, so the rim of the solid follows it.

use std::f64::consts::PI;

use super::super::region::segment_distance;
use super::super::{MeshError, Region};

/// Nodes kept past the region's extent on each open side of the grid: two
/// for the interpolation stencil and one more so the surface never reaches
/// the grid's edge.
pub(super) const MARGIN: usize = 3;

/// How many cells past the outline the field is continued.
const BAND: f64 = 4.0;

/// The Poisson solve stops when no node moves by more than this fraction of
/// the largest value in a sweep.
const TOLERANCE: f64 = 1e-11;

/// The most sweeps the Poisson solve makes.
const MAX_SWEEPS: usize = 50_000;

/// The most nodes a grid may have.
const MAX_NODES: usize = 1 << 22;

/// Which end of a row or column of nodes is a mirror plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mirror {
    /// Neither: the grid runs past the region at both ends.
    None,
    /// The plane half a cell before node 0: node −1 − k mirrors node k.
    Low,
    /// The plane half a cell after the last node: node n + k mirrors node
    /// n − 1 − k.
    High,
}

/// The node positions along one axis of the grid.
#[derive(Clone, Copy, Debug)]
pub(super) struct Lattice {
    anchor: f64,
    shift: f64,
    /// The spacing of nodes.
    pub cell: f64,
    /// How many real nodes there are; ghost nodes across a mirror plane
    /// read their mirror images.
    pub n: usize,
    /// Which end, if either, is a mirror plane.
    pub mirror: Mirror,
}

impl Lattice {
    /// Nodes at whole multiples of `cell`, covering `lo..=hi` with
    /// [`MARGIN`] nodes to spare at each end.
    fn plain(lo: f64, hi: f64, cell: f64) -> Self {
        let first = (lo / cell).floor() - MARGIN as f64;
        let last = (hi / cell).ceil() + MARGIN as f64;
        Self {
            anchor: 0.0,
            shift: first,
            cell,
            n: (last - first) as usize + 1,
            mirror: Mirror::None,
        }
    }

    /// Nodes half a cell either side of `plane` and on at whole cells from
    /// there toward `hi`, with [`MARGIN`] nodes to spare past it.
    fn above(plane: f64, hi: f64, cell: f64) -> Self {
        let reach = ((hi - plane) / cell - 0.5).ceil().max(0.0);
        Self {
            anchor: plane,
            shift: 0.5,
            cell,
            n: reach as usize + 1 + MARGIN,
            mirror: Mirror::Low,
        }
    }

    /// Nodes half a cell either side of `plane` and on at whole cells from
    /// there toward `lo`, with [`MARGIN`] nodes to spare past it.
    fn below(plane: f64, lo: f64, cell: f64) -> Self {
        let reach = ((plane - lo) / cell - 0.5).ceil().max(0.0);
        let n = reach as usize + 1 + MARGIN;
        Self {
            anchor: plane,
            shift: 0.5 - n as f64,
            cell,
            n,
            mirror: Mirror::High,
        }
    }

    /// The coordinate of node `i`, ghost nodes included.
    pub fn at(&self, i: isize) -> f64 {
        self.anchor + (i as f64 + self.shift) * self.cell
    }

    /// The real node node `i` reads its value from: its mirror image across
    /// a mirror plane, and the nearest end node past either end.
    pub fn real(&self, i: isize) -> usize {
        let n = self.n as isize;
        let i = match self.mirror {
            Mirror::Low if i < 0 => -1 - i,
            Mirror::High if i >= n => 2 * n - 1 - i,
            _ => i,
        };
        i.clamp(0, n - 1) as usize
    }

    /// The node at or before coordinate `v`, and how far `v` lies toward
    /// the next node, from 0 to 1.
    pub fn locate(&self, v: f64) -> (isize, f64) {
        let u = (v - self.anchor) / self.cell - self.shift;
        let i = u.floor();
        (i as isize, u - i)
    }
}

/// The normalised height field of one region on its grid.
pub(super) struct Field {
    /// Node positions across.
    pub xs: Lattice,
    /// Node positions down.
    pub ys: Lattice,
    /// Whether each real node, row by row, lies inside the region.
    pub inside: Vec<bool>,
    /// Whether each real node, row by row, lies outside the region in a
    /// notch narrower than about two nodes, where the surface turns faster
    /// than the grid can follow.
    pub notch: Vec<bool>,
    /// Whether each real node, row by row, lies inside the region in a part
    /// narrower than about two nodes, which the surface rounds off faster
    /// than the grid can follow.
    pub thin: Vec<bool>,
    /// The slope the normalised field leaves the outline with beside each
    /// real node next to the outline, row by row; zero elsewhere.
    pub slope: Vec<f64>,
    /// The height at each real node, row by row, over the largest height
    /// at any node: from 0 to 1 inside, negative outside.
    pub h: Vec<f64>,
}

/// One inside node's discrete equation: `diagonal · h = 1 + Σ weight · h`
/// over its inside neighbours.
struct Equation {
    node: usize,
    diagonal: f64,
    links: Vec<(usize, f64)>,
}

impl Field {
    /// The field of `region` on a grid of `cell`-sized squares. With an
    /// `axis`, only the part right of the vertical line x = axis is solved,
    /// with that line a mirror plane. With a `base`, only the part above
    /// the line y = base (smaller y) is, with that line a mirror plane.
    pub fn new(
        region: &Region,
        cell: f64,
        axis: Option<f64>,
        base: Option<f64>,
    ) -> Result<Self, MeshError> {
        let [x0, y0, x1, y1] = region.bounds();
        let xs = match axis {
            Some(a) => Lattice::above(a, x1, cell),
            None => Lattice::plain(x0, x1, cell),
        };
        let ys = match base {
            Some(b) => Lattice::below(b, y0, cell),
            None => Lattice::plain(y0, y1, cell),
        };
        if xs.n.checked_mul(ys.n).is_none_or(|n| n > MAX_NODES) {
            return Err(MeshError::OutOfRange { parameter: "cell" });
        }
        let (nx, ny) = (xs.n, ys.n);
        let index = |i: usize, j: usize| j * nx + i;

        // Inside or outside, row by row, from where each row crosses the
        // outline.
        let mut inside = vec![false; nx * ny];
        let mut rows = Vec::with_capacity(ny);
        for j in 0..ny {
            let spans = region.spans_across(ys.at(j as isize));
            for i in 0..nx {
                let x = xs.at(i as isize);
                inside[index(i, j)] = spans.iter().any(|s| s[0] < x && x < s[1]);
            }
            rows.push(spans);
        }
        if !inside.contains(&true) {
            return Err(MeshError::ZeroArea);
        }
        // Outside nodes in a notch narrower than about two nodes: those a
        // closing of the inside nodes by one node each way fills.
        let spread_by = |set: &[bool], all: bool, r: isize| -> Vec<bool> {
            (0..nx * ny)
                .map(|n| {
                    let (i, j) = ((n % nx) as isize, (n / nx) as isize);
                    let mut near = (-r..=r).flat_map(|dj| (-r..=r).map(move |di| (di, dj)));
                    let at = |(di, dj): (isize, isize)| set[ys.real(j + dj) * nx + xs.real(i + di)];
                    if all {
                        near.all(at)
                    } else {
                        near.any(at)
                    }
                })
                .collect()
        };
        let spread = |set: &[bool], all: bool| spread_by(set, all, 1);
        let closed = spread(&spread(&inside, false), true);
        let notch: Vec<bool> = closed.iter().zip(&inside).map(|(c, i)| *c && !i).collect();
        // Inside nodes in a part narrower than about two nodes: those an
        // opening of the inside nodes by one node each way empties.
        let opened = spread(&spread(&inside, true), false);
        let thin: Vec<bool> = opened.iter().zip(&inside).map(|(o, i)| *i && !o).collect();
        let columns: Vec<Vec<[f64; 2]>> = (0..nx)
            .map(|i| region.spans_down(xs.at(i as isize)))
            .collect();

        // Each inside node's equation, with its Shortley–Weller arms: the
        // distance to each neighbour, or to the outline where the grid line
        // leaves the region first. An arm across a mirror plane reaches the
        // node's own mirror image, whose value is its own, so that
        // neighbour drops out of the equation.
        let mut equations = Vec::new();
        let mut slopes: Vec<(usize, Vec<f64>)> = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                if !inside[index(i, j)] {
                    continue;
                }
                let (x, y) = (xs.at(i as isize), ys.at(j as isize));
                let row = rows[j].iter().find(|s| s[0] < x && x < s[1]);
                let column = columns[i].iter().find(|s| s[0] < y && y < s[1]);
                // (neighbour if inside, arm, whether across a mirror).
                let arm = |di: isize, dj: isize| -> (Option<usize>, f64, bool) {
                    let (ni, nj) = (i as isize + di, j as isize + dj);
                    let mirrored = (di < 0 && ni < 0 && xs.mirror == Mirror::Low)
                        || (dj > 0 && nj >= ny as isize && ys.mirror == Mirror::High);
                    if mirrored {
                        return (None, cell, true);
                    }
                    let real = ni >= 0 && nj >= 0 && (ni as usize) < nx && (nj as usize) < ny;
                    if real && inside[index(ni as usize, nj as usize)] {
                        return (Some(index(ni as usize, nj as usize)), cell, false);
                    }
                    let reach = match (di, dj, row, column) {
                        (1, _, Some(s), _) => s[1] - x,
                        (-1, _, Some(s), _) => x - s[0],
                        (_, 1, _, Some(s)) => s[1] - y,
                        (_, -1, _, Some(s)) => y - s[0],
                        _ => 0.5 * cell,
                    };
                    (None, reach.clamp(1e-9 * cell, cell), false)
                };
                let mut diagonal = 0.0;
                let mut links = Vec::new();
                let mut edge_slopes = Vec::new();
                for [(da, db), (dc, dd)] in [[(1, 0), (-1, 0)], [(0, 1), (0, -1)]] {
                    let sides = [arm(da, db), arm(dc, dd)];
                    let total = sides[0].1 + sides[1].1;
                    for (neighbour, reach, mirrored) in sides {
                        if mirrored {
                            continue;
                        }
                        let weight = 2.0 / (reach * total);
                        diagonal += weight;
                        match neighbour {
                            Some(n) => links.push((n, weight)),
                            None => edge_slopes.push(reach),
                        }
                    }
                }
                if !edge_slopes.is_empty() {
                    slopes.push((index(i, j), edge_slopes));
                }
                equations.push(Equation {
                    node: index(i, j),
                    diagonal,
                    links,
                });
            }
        }

        let mut h = vec![0.0; nx * ny];
        solve(&equations, &mut h, nx.max(ny));
        let top = equations.iter().map(|e| h[e.node]).fold(0.0, f64::max);
        if !(top > 0.0 && top.is_finite()) {
            return Err(MeshError::ZeroArea);
        }

        // The slope the solution leaves the outline with beside each node
        // that has an arm to it: along that arm, h rises from 0 as
        // g·s − s²/2, so g = h/s + s/2 at the node's distance s.
        let mut slope = vec![(0.0, 0_u32); nx * ny];
        let mut slope_sum = 0.0;
        let mut slope_count = 0_u32;
        for (node, reaches) in &slopes {
            for reach in reaches {
                let g = h[*node] / reach + 0.5 * reach;
                slope[*node].0 += g;
                slope[*node].1 += 1;
                slope_sum += g;
                slope_count += 1;
            }
        }
        let overall = if slope_count > 0 {
            slope_sum / f64::from(slope_count)
        } else {
            top / cell
        };

        // Distance to the outline from the outside nodes near it.
        let band = BAND * cell;
        let mut distance = vec![f64::INFINITY; nx * ny];
        for (a, b) in region.edges() {
            let (ia, _) = xs.locate(a[0].min(b[0]) - band);
            let (ib, _) = xs.locate(a[0].max(b[0]) + band);
            let (ja, _) = ys.locate(a[1].min(b[1]) - band);
            let (jb, _) = ys.locate(a[1].max(b[1]) + band);
            let i_range = ia.max(0)..=ib.min(nx as isize - 1);
            let j_range = ja.max(0)..=jb.min(ny as isize - 1);
            for j in j_range.clone() {
                for i in i_range.clone() {
                    let n = index(i as usize, j as usize);
                    if inside[n] {
                        continue;
                    }
                    let d = segment_distance([xs.at(i), ys.at(j)], a, b);
                    if d < distance[n] {
                        distance[n] = d;
                    }
                }
            }
        }

        // Continue the profile outside, with the slope of the nearest
        // nodes that border the outline.
        let far = -(overall * band + 0.5 * band * band);
        for j in 0..ny {
            for i in 0..nx {
                let n = index(i, j);
                if inside[n] {
                    continue;
                }
                let t = distance[n];
                if t > band {
                    h[n] = far;
                    continue;
                }
                let mut g = None;
                for reach in [2_isize, 4] {
                    let (mut sum, mut count) = (0.0, 0_u32);
                    for dj in -reach..=reach {
                        for di in -reach..=reach {
                            let (ni, nj) = (i as isize + di, j as isize + dj);
                            if ni < 0 || nj < 0 || ni >= nx as isize || nj >= ny as isize {
                                continue;
                            }
                            let (s, c) = slope[index(ni as usize, nj as usize)];
                            sum += s;
                            count += c;
                        }
                    }
                    if count > 0 {
                        g = Some(sum / f64::from(count));
                        break;
                    }
                }
                let g = g.unwrap_or(overall);
                h[n] = -(g * t + 0.5 * t * t);
            }
        }
        // The surface follows the field smoothed by a cubic B-spline over
        // the nodes, which rounds off what the grid cannot resolve, such as
        // the tip of a notch narrower than a cell. Scale it so its highest
        // node is 1.
        let mut field = Self {
            xs,
            ys,
            inside,
            notch,
            thin,
            slope: Vec::new(),
            h,
        };
        let top = (0..nx * ny)
            .map(|n| field.smoothed((n % nx) as isize, (n / nx) as isize))
            .fold(0.0, f64::max);
        if !(top > 0.0 && top.is_finite()) {
            return Err(MeshError::ZeroArea);
        }
        for v in &mut field.h {
            *v /= top;
        }
        field.slope = slope
            .iter()
            .map(|&(sum, count)| {
                if count > 0 {
                    sum / f64::from(count) / top
                } else {
                    0.0
                }
            })
            .collect();
        Ok(field)
    }

    /// The value at node (i, j), ghost nodes included, before smoothing.
    pub fn node(&self, i: isize, j: isize) -> f64 {
        self.h[self.ys.real(j) * self.xs.n + self.xs.real(i)]
    }

    /// The smoothed field at node (i, j): the B-spline's weights there are
    /// 1, 4 and 1 sixths across each axis.
    pub fn smoothed(&self, i: isize, j: isize) -> f64 {
        let mut value = 0.0;
        for (dj, wj) in [(-1, 1.0), (0, 4.0), (1, 1.0)] {
            let mut row = 0.0;
            for (di, wi) in [(-1, 1.0), (0, 4.0), (1, 1.0)] {
                row += wi * self.node(i + di, j + dj);
            }
            value += wj * row;
        }
        value / 36.0
    }

    /// The smoothed field at (x, y) and its gradient: the uniform cubic
    /// B-spline over the 4 × 4 nodes round the point, so both are smooth.
    pub fn sample(&self, x: f64, y: f64) -> (f64, [f64; 2]) {
        let (i, u) = self.xs.locate(x);
        let (j, v) = self.ys.locate(y);
        let (wu, du) = b_spline(u);
        let (wv, dv) = b_spline(v);
        let (mut value, mut gx, mut gy) = (0.0, 0.0, 0.0);
        for (b, (wv, dv)) in wv.iter().zip(&dv).enumerate() {
            for (a, (wu, du)) in wu.iter().zip(&du).enumerate() {
                let h = self.node(i - 1 + a as isize, j - 1 + b as isize);
                value += wu * wv * h;
                gx += du * wv * h;
                gy += wu * dv * h;
            }
        }
        (value, [gx / self.xs.cell, gy / self.ys.cell])
    }
}

/// Solves the equations by successive over-relaxation, sweeping the nodes
/// in a fixed order until the largest change in a sweep falls below
/// [`TOLERANCE`] of the largest value, or after [`MAX_SWEEPS`] sweeps.
fn solve(equations: &[Equation], h: &mut [f64], extent: usize) {
    // Near the best factor for a grid `extent` nodes across.
    let omega = (2.0 / (1.0 + PI / extent as f64)).clamp(1.0, 1.95);
    for _ in 0..MAX_SWEEPS {
        let mut change: f64 = 0.0;
        let mut top: f64 = 0.0;
        for e in equations {
            let mut sum = 1.0;
            for &(n, w) in &e.links {
                sum += w * h[n];
            }
            let old = h[e.node];
            let new = old + omega * (sum / e.diagonal - old);
            change = change.max((new - old).abs());
            top = top.max(new);
            h[e.node] = new;
        }
        if change <= TOLERANCE * top {
            break;
        }
    }
}

/// The uniform cubic B-spline's weights of the four nodes round a point a
/// fraction `t` of the way from the second to the third, and their
/// derivatives in `t`.
fn b_spline(t: f64) -> ([f64; 4], [f64; 4]) {
    let s = 1.0 - t;
    let (t2, t3) = (t * t, t * t * t);
    (
        [
            s * s * s / 6.0,
            (3.0 * t3 - 6.0 * t2 + 4.0) / 6.0,
            (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) / 6.0,
            t3 / 6.0,
        ],
        [
            -0.5 * s * s,
            0.5 * (3.0 * t2 - 4.0 * t),
            0.5 * (-3.0 * t2 + 2.0 * t + 1.0),
            0.5 * t2,
        ],
    )
}
