//! Surface nets over an inflated solid: one vertex in each grid cell the
//! surface passes through, settled onto the surface, and a quad round each
//! grid edge the surface crosses.
//!
//! The grid's nodes stand in columns over the field's nodes. The front's
//! levels lie at z = (k + ½)·cell and the back's at the same fractions of
//! the back depth, so the rim, where front and back meet at z = 0, runs
//! through the middle of one layer of cells, and a node at the back is
//! inside exactly when the node at the same level in front would be, but
//! for the caps. A column whose two levels next to z = 0 are not both
//! inside is outside at every level. So within a column the inside nodes
//! run unbroken through z = 0, and a level farther from z = 0 has no inside
//! node the level nearer it lacks.
//!
//! A cell's surface falls into pieces the way the cell's crossed edges
//! join round its faces. Where a face has two corners inside on one
//! diagonal and two outside on the other, the corners' bilinear
//! interpolant decides whether the inside joins across the face; both
//! cells sharing the face decide alike. Because a level farther from z = 0
//! never has an inside node the level nearer it lacks, and the interpolant
//! there only moves further outside, at most one of the two cells joins
//! the face's two pieces through its other faces, so every edge of the mesh
//! has two triangles. A pinch cell, with more than one piece, gets one
//! vertex per piece near its own crossings, so the mesh stays manifold
//! where two lobes of a region meet within one cell.
//!
//! A mirror plane is half a cell from the nearest nodes, so the cells
//! straddling it hold their vertices on the plane. At the axis the mirrored
//! half joins there; at the base the solid's wall ends there and a flat
//! base, tiled from the same cells, closes it.

use super::super::{add3, cross3, dot3, face_cross, scale3, sub3, unit3, MeshError, CREASE_COS};
use super::field::Mirror;
use super::Shape;

/// Newton steps that settle each vertex onto the surface.
const NEWTON_STEPS: usize = 8;

/// Halvings that find where the surface crosses a grid edge.
const BISECTIONS: usize = 20;

/// Relaxation steps that even out the wall's vertices.
const RELAX_STEPS: usize = 4;

/// How far each relaxation step moves a vertex toward its neighbours'
/// mean.
const RELAX: f64 = 0.5;

/// How far past its own cell a relaxing vertex may move, in cells.
const RELAX_REACH: f64 = 0.5;

/// How far within its cell a vertex is kept from the cell's faces, as a
/// fraction of the cell.
const INSET: f64 = 0.01;

/// One half of a symmetric solid, or all of one with no axis.
pub(super) struct Half {
    pub positions: Vec<[f64; 3]>,
    pub normals: Vec<[f64; 3]>,
    /// Whether each vertex lies on the mirror axis, so it is its own image.
    pub on_axis: Vec<bool>,
    /// Which vertices lie where the surface creases by design.
    pub crease: Vec<Crease>,
    pub triangles: Vec<[u32; 3]>,
}

/// Where a vertex lies on a crease the grid cannot smooth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Crease {
    /// Nowhere special.
    None,
    /// In a pinch cell, with more than one piece of surface.
    Pinch,
    /// In a cell beside a notch narrower than about two nodes.
    Notch,
    /// In a cell beside a part narrower than about two nodes.
    Thin,
    /// In a cell beside a rim rounder than the grid can follow.
    Sharp,
}

/// One column of the grid: the normalised height of its node, the cap on
/// its front and back depth (infinite where there is none), and whether
/// both its levels next to z = 0 are inside.
#[derive(Clone, Copy)]
struct Column {
    h: f64,
    cap: [f64; 2],
    core: bool,
}

/// No piece: the edge is not crossed.
const NO_PIECE: u8 = u8::MAX;

/// A cell's twelve edges as pairs of its corners, numbered a + 2b + 4d for
/// corner (a, b, d): first the four along x, numbered b + 2d, then those
/// along y, numbered 4 + a + 2d, then those along z, numbered 8 + a + 2b.
const EDGES: [[usize; 2]; 12] = [
    [0, 1],
    [2, 3],
    [4, 5],
    [6, 7],
    [0, 2],
    [1, 3],
    [4, 6],
    [5, 7],
    [0, 4],
    [1, 5],
    [2, 6],
    [3, 7],
];

/// A cell's six faces: each one's corners in order round it, and the edge
/// from each corner to the next.
const FACES: [([usize; 4], [usize; 4]); 6] = [
    ([0, 1, 3, 2], [0, 5, 1, 4]),
    ([4, 5, 7, 6], [2, 7, 3, 6]),
    ([0, 1, 5, 4], [0, 9, 2, 8]),
    ([2, 3, 7, 6], [1, 11, 3, 10]),
    ([0, 2, 6, 4], [4, 10, 6, 8]),
    ([1, 3, 7, 5], [5, 11, 7, 9]),
];

/// The vertices of a cell the surface passes through: one per piece of
/// surface, from `first` on, and the piece each crossed edge bounds.
#[derive(Clone, Copy)]
struct Patches {
    first: u32,
    of_edge: [u8; 12],
}

struct Nets<'s, 'a> {
    shape: &'s Shape<'a>,
    cell: f64,
    /// The back's level spacing over the front's: the back depth over the
    /// front depth.
    back_scale: f64,
    columns: Vec<Column>,
    /// Node levels run from −`back_levels` to `front_levels`, level k ≥ 0
    /// in front and level k < 0 behind.
    back_levels: isize,
    front_levels: isize,
    /// The first and last cell column, and the last cell row.
    first_column: isize,
    last_column: isize,
    last_row: isize,
    base: Option<f64>,
    out: Half,
    /// Each cell's first vertex and how its pieces fall, if the surface
    /// passes through it.
    cells: Vec<Option<Patches>>,
    /// Where each vertex may move while the wall relaxes; none for a
    /// pinch cell's vertices, which stay where they are.
    freedom: Vec<Option<Freedom>>,
    /// Whether each vertex lies in the layer of cells round z = 0, on the
    /// rim where front and back meet.
    rim: Vec<bool>,
    /// Which side each triangle of the wall lies on: front (+1), behind
    /// (−1) or neither (0, the base).
    side: Vec<i8>,
}

/// The box a vertex keeps within while the wall relaxes, and the
/// coordinates it keeps on a mirror plane.
struct Freedom {
    lo: [f64; 3],
    hi: [f64; 3],
    fixed: [bool; 3],
}

/// Meshes the solid `shape` describes, cut flat at `base` if given.
pub(super) fn surface_nets(shape: &Shape, base: Option<f64>) -> Result<Half, MeshError> {
    let field = &shape.field;
    let cell = field.xs.cell;
    let back_scale = shape.back / shape.front;
    // The fraction of each depth the levels next to z = 0 lie at.
    let near = 0.5 * cell / shape.front;
    let (nx, ny) = (field.xs.n, field.ys.n);
    let mut columns = Vec::with_capacity(nx * ny);
    let (mut deepest_front, mut deepest_back): (f64, f64) = (0.0, 0.0);
    for j in 0..ny {
        for i in 0..nx {
            let h = field.smoothed(i as isize, j as isize);
            let mut cap = [f64::INFINITY; 2];
            if h > 0.0 {
                if let Some(c) = shape.cap_at(field.xs.at(i as isize), field.ys.at(j as isize))? {
                    cap = c;
                }
                let root = h.max(0.0).sqrt();
                deepest_front = deepest_front.max((shape.front * root).min(cap[0]));
                deepest_back = deepest_back.max((shape.back * root).min(cap[1]));
            }
            let core = h > near * near && cap[0] > near * shape.front && cap[1] > near * shape.back;
            columns.push(Column { h, cap, core });
        }
    }
    let front_levels = (deepest_front / cell + 0.5).floor() as isize + 2;
    let back_levels = (deepest_back / (cell * back_scale) + 1.5).floor() as isize + 1;
    if front_levels + back_levels > 1 << 14 {
        return Err(MeshError::OutOfRange { parameter: "cell" });
    }
    let first_column = if field.xs.mirror == Mirror::Low { -1 } else { 0 };
    let last_column = nx as isize - 2;
    let last_row = if field.ys.mirror == Mirror::High {
        ny as isize - 1
    } else {
        ny as isize - 2
    };
    let count = (last_column - first_column + 1) * (last_row + 1) * (front_levels + back_levels);
    let mut nets = Nets {
        shape,
        cell,
        back_scale,
        columns,
        back_levels,
        front_levels,
        first_column,
        last_column,
        last_row,
        base,
        out: Half {
            positions: Vec::new(),
            normals: Vec::new(),
            on_axis: Vec::new(),
            crease: Vec::new(),
            triangles: Vec::new(),
        },
        cells: vec![None; count as usize],
        freedom: Vec::new(),
        rim: Vec::new(),
        side: Vec::new(),
    };
    nets.vertices()?;
    nets.quads()?;
    nets.relax()?;
    if std::env::var("RIM_SPLIT").is_ok() {
        nets.split_rims();
    }
    if base.is_some() {
        nets.base()?;
    }
    Ok(nets.out)
}

impl Nets<'_, '_> {
    fn column(&self, i: isize, j: isize) -> Column {
        let field = &self.shape.field;
        self.columns[field.ys.real(j) * field.xs.n + field.xs.real(i)]
    }

    /// The depth of node level `k`.
    fn z(&self, k: isize) -> f64 {
        let z = (k as f64 + 0.5) * self.cell;
        if k >= 0 {
            z
        } else {
            z * self.back_scale
        }
    }

    /// The solid's function at node (i, j, k): negative inside, but for a
    /// column whose levels next to z = 0 are not both inside.
    fn value(&self, i: isize, j: isize, k: isize) -> f64 {
        let column = self.column(i, j);
        let z = self.z(k);
        let (depth, cap) = if k >= 0 {
            (self.shape.front, column.cap[0])
        } else {
            (self.shape.back, column.cap[1])
        };
        let (zd, zc) = (z / depth, z / cap);
        (zd * zd - column.h).max(zc * zc - 1.0)
    }

    fn inside(&self, i: isize, j: isize, k: isize) -> bool {
        self.column(i, j).core && self.value(i, j, k) < 0.0
    }

    fn node(&self, i: isize, j: isize, k: isize) -> [f64; 3] {
        let field = &self.shape.field;
        [field.xs.at(i), field.ys.at(j), self.z(k)]
    }

    fn cell_index(&self, ci: isize, cj: isize, ck: isize) -> usize {
        let rows = self.last_row + 1;
        let levels = self.front_levels + self.back_levels;
        (((ci - self.first_column) * rows + cj) * levels + ck + self.back_levels) as usize
    }

    fn straddles_axis(&self, ci: isize) -> bool {
        self.shape.field.xs.mirror == Mirror::Low && ci == -1
    }

    fn straddles_base(&self, cj: isize) -> bool {
        self.shape.field.ys.mirror == Mirror::High && cj == self.last_row
    }

    /// One vertex per piece of every cell the surface passes through.
    fn vertices(&mut self) -> Result<(), MeshError> {
        for ci in self.first_column..=self.last_column {
            for cj in 0..=self.last_row {
                for ck in -self.back_levels..self.front_levels {
                    self.cell_vertices(ci, cj, ck)?;
                }
            }
        }
        Ok(())
    }

    fn cell_vertices(&mut self, ci: isize, cj: isize, ck: isize) -> Result<(), MeshError> {
        // The cell's corners, numbered a + 2b + 4d for corner
        // (ci + a, cj + b, ck + d), and their functions, positive outside.
        let mut value = [0.0; 8];
        let mut count = 0;
        for (c, v) in value.iter_mut().enumerate() {
            let (a, b, d) = ((c & 1) as isize, (c >> 1 & 1) as isize, (c >> 2) as isize);
            *v = self.signed(ci + a, cj + b, ck + d);
            count += usize::from(*v < 0.0);
        }
        if count == 0 || count == 8 {
            return Ok(());
        }
        let inside = value.map(|v| v < 0.0);

        // Join the crossed edges that bound one piece of surface on a face.
        let mut parent: [usize; 12] = std::array::from_fn(|e| e);
        fn root(parent: &mut [usize; 12], mut e: usize) -> usize {
            while parent[e] != e {
                e = parent[e];
            }
            e
        }
        let join = |parent: &mut [usize; 12], e: usize, f: usize| {
            let (re, rf) = (root(parent, e), root(parent, f));
            parent[re.max(rf)] = re.min(rf);
        };
        for (corners, edges) in FACES {
            let crossed: Vec<usize> = (0..4)
                .filter(|m| inside[corners[*m]] != inside[corners[(m + 1) % 4]])
                .collect();
            match crossed.len() {
                2 => join(&mut parent, edges[crossed[0]], edges[crossed[1]]),
                4 => {
                    // Corners alternate: `first` and the corner opposite it
                    // are inside. The surface between them is taken as the
                    // bilinear interpolant of the corners shows it: inside
                    // at the face's saddle point when the inside pair's
                    // product exceeds the outside pair's, the two inside
                    // corners then joined across the face.
                    let first = usize::from(!inside[corners[0]]);
                    let at = |m: usize| value[corners[(first + m) % 4]];
                    let edge = |m: usize| edges[(first + m) % 4];
                    if at(0) * at(2) > at(1) * at(3) {
                        join(&mut parent, edge(0), edge(1));
                        join(&mut parent, edge(2), edge(3));
                    } else {
                        join(&mut parent, edge(3), edge(0));
                        join(&mut parent, edge(1), edge(2));
                    }
                }
                _ => {}
            }
        }

        // Number the pieces in edge order, and gather each piece's
        // crossings.
        let mut of_edge = [NO_PIECE; 12];
        let mut pieces = 0_u8;
        let mut sums = [[0.0; 3]; 4];
        let mut counts = [0_u32; 4];
        for (e, &[p, q]) in EDGES.iter().enumerate() {
            if inside[p] == inside[q] {
                continue;
            }
            let r = root(&mut parent, e);
            if of_edge[r] == NO_PIECE {
                of_edge[r] = pieces;
                pieces += 1;
            }
            let piece = of_edge[r];
            of_edge[e] = piece;
            let point = self.edge_crossing([ci, cj, ck], p, q)?;
            let s = &mut sums[usize::from(piece)];
            *s = add3(*s, point);
            counts[usize::from(piece)] += 1;
        }

        let field = &self.shape.field;
        let m = INSET * self.cell;
        let lo = [field.xs.at(ci) + m, field.ys.at(cj) + m, self.z(ck) + m];
        let hi = [
            field.xs.at(ci + 1) - m,
            field.ys.at(cj + 1) - m,
            self.z(ck + 1) - m,
        ];
        let on_axis = self.straddles_axis(ci);
        let on_base = self.straddles_base(cj);
        let corner = |c: usize| {
            let (i, j) = (ci + (c & 1) as isize, cj + (c >> 1) as isize);
            field.ys.real(j) * field.xs.n + field.xs.real(i)
        };
        let kinds = std::env::var("CREASE_KINDS").unwrap_or_else(|_| "ns".to_owned());
        let depth = self.shape.front.min(self.shape.back);
        let sharp = |n: usize| {
            let g = field.slope[n];
            g > 0.0 && depth * depth * g < 2.0 * self.cell
        };
        let crease = if pieces > 1 {
            Crease::Pinch
        } else if kinds.contains('n') && self.notch_end(ci, cj) {
            Crease::Notch
        } else if kinds.contains('N') && (0..4).any(|c| field.notch[corner(c)]) {
            Crease::Notch
        } else if kinds.contains('t') && (0..4).any(|c| field.thin[corner(c)]) {
            Crease::Thin
        } else if kinds.contains('s') && (-2..=0).contains(&ck) && (0..4).any(|c| sharp(corner(c))) {
            Crease::Sharp
        } else {
            Crease::None
        };
        let first = self.out.positions.len() as u32;
        for piece in 0..usize::from(pieces) {
            let n = f64::from(counts[piece]);
            let mut p = sums[piece].map(|s| s / n);
            let (mut lo, mut hi) = (lo, hi);
            if on_axis {
                let axis = self.shape.axis.expect("a mirrored grid has an axis");
                (p[0], lo[0], hi[0]) = (axis, axis, axis);
            }
            if on_base {
                let base = self.base.expect("a grid cut at a base has one");
                (p[1], lo[1], hi[1]) = (base, base, base);
            }
            let fixed = [on_axis, on_base, false];
            let mut freedom = None;
            if pieces == 1 {
                p = self.settle(p, lo, hi, fixed)?;
            }
            // A vertex on the base stays where it settled: the base's rim
            // is tiled from these vertices as they are.
            if pieces == 1 && !on_base {
                // While relaxing, a vertex may move half a cell past its
                // own cell, but never across a mirror plane.
                let reach = RELAX_REACH * self.cell;
                let mut wide = ([0.0; 3], [0.0; 3]);
                for axis in 0..3 {
                    wide.0[axis] = if fixed[axis] { lo[axis] } else { lo[axis] - reach };
                    wide.1[axis] = if fixed[axis] { hi[axis] } else { hi[axis] + reach };
                }
                if let (Some(axis), false) = (self.shape.axis, on_axis) {
                    wide.0[0] = wide.0[0].max(axis + m);
                }
                if let (Some(base), false) = (self.base, on_base) {
                    wide.1[1] = wide.1[1].min(base - m);
                }
                freedom = Some(Freedom {
                    lo: wide.0,
                    hi: wide.1,
                    fixed,
                });
            }
            if let Some(cap) = self.shape.cap_at(p[0], p[1])? {
                p[2] = p[2].min(cap[0]).max(-cap[1]);
            }
            let normal = self.shape.normal(p, fixed)?;
            self.push(p, normal, on_axis, crease);
            self.freedom.push(freedom);
            self.rim.push(ck == -1);
        }
        let index = self.cell_index(ci, cj, ck);
        self.cells[index] = Some(Patches { first, of_edge });
        Ok(())
    }

    /// Whether the cell column (ci, cj) lies beside the closed end of a notch
    /// one node wide: one of its sides runs from a node in such a notch,
    /// with the inside on both its flanks, to an inside node.
    fn notch_end(&self, ci: isize, cj: isize) -> bool {
        let field = &self.shape.field;
        let at = |i: isize, j: isize| field.ys.real(j) * field.xs.n + field.xs.real(i);
        let inside = |i: isize, j: isize| field.inside[at(i, j)];
        let end = |(i, j): (isize, isize), (di, dj): (isize, isize)| {
            field.notch[at(i, j)]
                && inside(i + di, j + dj)
                && inside(i + dj, j + di)
                && inside(i - dj, j - di)
        };
        let sides = [
            ((ci, cj), (1, 0)),
            ((ci, cj + 1), (1, 0)),
            ((ci, cj), (0, 1)),
            ((ci + 1, cj), (0, 1)),
        ];
        sides.iter().any(|&((i, j), (di, dj))| {
            end((i, j), (di, dj)) || end((i + di, j + dj), (-di, -dj))
        })
    }

    /// The solid's function at node (i, j, k), negative exactly where the
    /// node is inside.
    fn signed(&self, i: isize, j: isize, k: isize) -> f64 {
        let value = self.value(i, j, k);
        if self.column(i, j).core {
            value
        } else {
            value.abs().max(f64::MIN_POSITIVE)
        }
    }

    /// Where the surface crosses the edge of cell `c` from corner `p` to
    /// corner `q`: exactly at the column's height along z, and by bisection
    /// across.
    fn edge_crossing(&self, c: [isize; 3], p: usize, q: usize) -> Result<[f64; 3], MeshError> {
        let node = |corner: usize| {
            [
                c[0] + (corner & 1) as isize,
                c[1] + (corner >> 1 & 1) as isize,
                c[2] + (corner >> 2) as isize,
            ]
        };
        let (np, nq) = (node(p), node(q));
        if np[2] == nq[2] {
            return self.crossing(np, nq);
        }
        let column = self.column(np[0], np[1]);
        let root = column.h.max(0.0).sqrt();
        let z = if c[2] >= 0 {
            (self.shape.front * root).min(column.cap[0])
        } else {
            -(self.shape.back * root).min(column.cap[1])
        };
        let at = self.node(np[0], np[1], c[2]);
        Ok([at[0], at[1], z.clamp(at[2], self.z(c[2] + 1))])
    }

    /// Where the surface crosses the grid edge from node `p` to node `q`:
    /// found by bisection on the interpolated surface, so the point lies on
    /// the surface the vertices settle onto.
    fn crossing(&self, p: [isize; 3], q: [isize; 3]) -> Result<[f64; 3], MeshError> {
        let (a, b) = (self.node(p[0], p[1], p[2]), self.node(q[0], q[1], q[2]));
        let at = |s: f64| {
            [
                a[0] + s * (b[0] - a[0]),
                a[1] + s * (b[1] - a[1]),
                a[2] + s * (b[2] - a[2]),
            ]
        };
        let below = self.shape.surface(a)?.0 < 0.0;
        if below == (self.shape.surface(b)?.0 < 0.0) {
            // A column outside because the cap on its other side is too
            // thin can leave both ends on one side: take the middle.
            return Ok(at(0.5));
        }
        let (mut from, mut to) = (0.0, 1.0);
        for _ in 0..BISECTIONS {
            let middle = 0.5 * (from + to);
            if (self.shape.surface(at(middle))?.0 < 0.0) == below {
                from = middle;
            } else {
                to = middle;
            }
        }
        Ok(at(0.5 * (from + to)))
    }

    /// Newton steps from `p` toward the surface along its function's
    /// gradient, keeping the coordinates marked `fixed` and the point within
    /// `lo..=hi`.
    fn settle(
        &self,
        mut p: [f64; 3],
        lo: [f64; 3],
        hi: [f64; 3],
        fixed: [bool; 3],
    ) -> Result<[f64; 3], MeshError> {
        for _ in 0..NEWTON_STEPS {
            let (f, mut g) = self.shape.surface(p)?;
            for (gi, fix) in g.iter_mut().zip(fixed) {
                if fix {
                    *gi = 0.0;
                }
            }
            let l = dot3(g, g);
            if !(l > 0.0) {
                break;
            }
            let k = f / l;
            for axis in 0..3 {
                p[axis] = (p[axis] - k * g[axis]).clamp(lo[axis], hi[axis]);
            }
        }
        Ok(p)
    }

    fn push(&mut self, p: [f64; 3], normal: [f64; 3], on_axis: bool, crease: Crease) -> u32 {
        let index = self.out.positions.len() as u32;
        self.out.positions.push(p);
        self.out.normals.push(normal);
        self.out.on_axis.push(on_axis);
        self.out.crease.push(crease);
        index
    }

    /// Evens out the wall's vertices: each moves part of the way toward the
    /// mean of its neighbours, along the surface, and settles back onto it.
    /// All move at once, from the positions before the step.
    fn relax(&mut self) -> Result<(), MeshError> {
        let count = self.out.positions.len();
        let mut rings: Vec<Vec<u32>> = vec![Vec::new(); count];
        for t in &self.out.triangles {
            for (k, v) in t.iter().enumerate() {
                rings[*v as usize].extend([t[(k + 1) % 3], t[(k + 2) % 3]]);
            }
        }
        for ring in &mut rings {
            ring.sort_unstable();
            ring.dedup();
        }
        for _ in 0..RELAX_STEPS {
            let mut moved = self.out.positions.clone();
            for v in 0..count {
                let (Some(freedom), false) = (&self.freedom[v], rings[v].is_empty()) else {
                    continue;
                };
                let p = self.out.positions[v];
                let n = f64::from(rings[v].len() as u32);
                let sum = rings[v]
                    .iter()
                    .fold([0.0; 3], |s, u| add3(s, self.out.positions[*u as usize]));
                let mut d = sub3(scale3(sum, 1.0 / n), p);
                let normal = self.out.normals[v];
                d = sub3(d, scale3(normal, dot3(d, normal)));
                let mut q = add3(p, scale3(d, RELAX));
                for axis in 0..3 {
                    q[axis] = q[axis].clamp(freedom.lo[axis], freedom.hi[axis]);
                }
                moved[v] = self.settle(q, freedom.lo, freedom.hi, freedom.fixed)?;
            }
            for v in 0..count {
                let Some(freedom) = &self.freedom[v] else {
                    continue;
                };
                let mut p = moved[v];
                if let Some(cap) = self.shape.cap_at(p[0], p[1])? {
                    p[2] = p[2].min(cap[0]).max(-cap[1]);
                }
                self.out.normals[v] = self.shape.normal(p, freedom.fixed)?;
                self.out.positions[v] = p;
            }
        }
        Ok(())
    }

    /// The vertex of the piece of cell `c` that grid edge `e` from node
    /// `from` along axis `axis` crosses.
    fn piece_vertex(&self, c: [isize; 3], from: [isize; 3], axis: usize) -> u32 {
        let patches = self.cells[self.cell_index(c[0], c[1], c[2])]
            .expect("a cell round a crossed edge has a vertex");
        let [a, b, d] = [0, 1, 2].map(|n| (from[n] - c[n]) as usize);
        let local = match axis {
            0 => b + 2 * d,
            1 => 4 + a + 2 * d,
            _ => 8 + a + 2 * b,
        };
        patches.first + u32::from(patches.of_edge[local])
    }

    /// A quad round every grid edge the surface crosses whose four cells
    /// are all in this half, wound counter-clockwise seen from outside.
    fn quads(&mut self) -> Result<(), MeshError> {
        let (b0, f1) = (-self.back_levels, self.front_levels - 1);
        // Edges along x, then y, then z: each with its four cells in order
        // round the edge's direction.
        for k in b0 + 1..=f1 {
            for j in 1..=self.last_row {
                for i in self.first_column..=self.last_column {
                    let cells = [[i, j - 1, k - 1], [i, j, k - 1], [i, j, k], [i, j - 1, k]];
                    self.quad([i, j, k], 0, cells);
                }
            }
        }
        for k in b0 + 1..=f1 {
            for j in 0..=self.last_row {
                for i in self.first_column + 1..=self.last_column {
                    let cells = [[i - 1, j, k - 1], [i - 1, j, k], [i, j, k], [i, j, k - 1]];
                    self.quad([i, j, k], 1, cells);
                }
            }
        }
        for k in b0..=f1 {
            for j in 1..=self.last_row {
                for i in self.first_column + 1..=self.last_column {
                    let cells = [[i - 1, j - 1, k], [i, j - 1, k], [i, j, k], [i - 1, j, k]];
                    self.quad([i, j, k], 2, cells);
                }
            }
        }
        Ok(())
    }

    /// The quad round the grid edge from node `p` one step along `axis`, if
    /// the surface crosses it.
    fn quad(&mut self, p: [isize; 3], axis: usize, cells: [[isize; 3]; 4]) {
        let mut q = p;
        q[axis] += 1;
        let (p_in, q_in) = (self.inside(p[0], p[1], p[2]), self.inside(q[0], q[1], q[2]));
        if p_in == q_in {
            return;
        }
        let mut corners = cells.map(|c| self.piece_vertex(c, p, axis));
        let mut outward = [0.0; 3];
        outward[axis] = 1.0;
        if !p_in {
            corners.reverse();
            outward[axis] = -1.0;
        }
        let triangles = split(&self.out.positions, corners, outward);
        self.out.triangles.extend(triangles);
        // An edge at or above the front's first level lies in front.
        self.side.extend([if p[2] >= 0 { 1 } else { -1 }; 2]);
    }

    /// Splits each rim vertex where the rim turns more sharply than the
    /// grid can follow: where its front faces' mean normal and its back
    /// faces' turn from each other by more than [`CREASE_COS`] allows, the
    /// back faces get a copy of the vertex, and each copy takes its own
    /// side's mean normal, as the module's other solids split creases.
    fn split_rims(&mut self) {
        let count = self.out.positions.len();
        let mut around: Vec<Vec<usize>> = vec![Vec::new(); count];
        for (t, corners) in self.out.triangles.iter().enumerate() {
            for v in corners {
                around[*v as usize].push(t);
            }
        }
        for v in 0..count {
            if !self.rim[v] {
                continue;
            }
            let mut means = [[0.0; 3]; 2];
            for &t in &around[v] {
                let face = face_cross(&self.out.positions, self.out.triangles[t]);
                let s = usize::from(self.side[t] < 0);
                means[s] = add3(means[s], face);
            }
            if means.iter().any(|m| !(dot3(*m, *m) > 0.0)) {
                continue;
            }
            let mut means = means.map(unit3);
            if self.out.on_axis[v] {
                means = means.map(|m| unit3([0.0, m[1], m[2]]));
            }
            if dot3(means[0], means[1]) >= CREASE_COS {
                continue;
            }
            let p = self.out.positions[v];
            let copy = self.push(p, means[1], self.out.on_axis[v], self.out.crease[v]);
            self.freedom.push(None);
            self.rim.push(false);
            self.out.normals[v] = means[0];
            for &t in &around[v] {
                if self.side[t] < 0 {
                    for corner in &mut self.out.triangles[t] {
                        if *corner as usize == v {
                            *corner = copy;
                        }
                    }
                }
            }
        }
    }

    /// The flat base: round each inside node next to the base, a quad on
    /// the base plane through the four cells round it, each cell's point
    /// being its wall vertex where the surface passes through it and its
    /// centre where it lies wholly inside.
    fn base(&mut self) -> Result<(), MeshError> {
        let cj = self.last_row;
        let mut points: Vec<Option<u32>> = vec![None; self.cells.len()];
        let (b0, f1) = (-self.back_levels, self.front_levels - 1);
        for k in b0 + 1..=f1 {
            for i in self.first_column + 1..=self.last_column {
                if !self.inside(i, cj, k) {
                    continue;
                }
                let cells = [[i - 1, cj, k - 1], [i - 1, cj, k], [i, cj, k], [i, cj, k - 1]];
                let mut corners = [0_u32; 4];
                for (corner, c) in corners.iter_mut().zip(cells) {
                    let index = self.cell_index(c[0], c[1], c[2]);
                    *corner = match points[index] {
                        Some(v) => v,
                        None => {
                            let v = self.base_point(c)?;
                            points[index] = Some(v);
                            v
                        }
                    };
                }
                let triangles = split(&self.out.positions, corners, [0.0, 1.0, 0.0]);
                self.out.triangles.extend(triangles);
                self.side.extend([0; 2]);
            }
        }
        Ok(())
    }

    /// The base's own vertex in base cell `c`, facing straight down out of
    /// the solid: a copy of the cell's wall vertex, or the cell's centre.
    fn base_point(&mut self, c: [isize; 3]) -> Result<u32, MeshError> {
        let on_axis = self.straddles_axis(c[0]);
        let p = match self.cells[self.cell_index(c[0], c[1], c[2])] {
            Some(patches) => self.out.positions[patches.first as usize],
            None => {
                let field = &self.shape.field;
                let x = match (on_axis, self.shape.axis) {
                    (true, Some(axis)) => axis,
                    _ => 0.5 * (field.xs.at(c[0]) + field.xs.at(c[0] + 1)),
                };
                let base = self.base.expect("only a cut solid has a base");
                let mut z = 0.5 * (self.z(c[2]) + self.z(c[2] + 1));
                if let Some(cap) = self.shape.cap_at(x, base)? {
                    // Where the cap dips between the nodes, the centre is
                    // kept a quarter cell inside it, clear of the rim.
                    let within = |c: f64| (c - 0.25 * self.cell).max(0.5 * c);
                    z = z.min(within(cap[0])).max(-within(cap[1]));
                }
                [x, base, z]
            }
        };
        Ok(self.push(p, [0.0, 1.0, 0.0], on_axis, Crease::None))
    }
}

/// Splits a quad, wound counter-clockwise round `outward`, into two
/// triangles along whichever diagonal leaves both facing `outward` and
/// keeps the worse of the two better shaped, preferring the first diagonal
/// on a tie.
fn split(positions: &[[f64; 3]], q: [u32; 4], outward: [f64; 3]) -> [[u32; 3]; 2] {
    let options = [
        [[q[0], q[1], q[2]], [q[0], q[2], q[3]]],
        [[q[1], q[2], q[3]], [q[1], q[3], q[0]]],
    ];
    let mut best = options[0];
    let mut best_score = f64::NEG_INFINITY;
    for option in options {
        let mut score = f64::INFINITY;
        for t in option {
            let [a, b, c] = t.map(|i| positions[i as usize]);
            let n = cross3(sub3(b, a), sub3(c, a));
            let edges = [sub3(b, a), sub3(c, b), sub3(a, c)];
            let squares: f64 = edges.iter().map(|e| dot3(*e, *e)).sum();
            // Twice the area over the summed squared edges: largest for an
            // equilateral triangle, near zero for a sliver.
            let quality = dot3(n, n).sqrt() / squares;
            // A triangle facing away ranks below every one facing out.
            let quality = if dot3(n, outward) > 0.0 {
                quality
            } else {
                quality - 1.0
            };
            score = score.min(quality);
        }
        if score > best_score {
            best_score = score;
            best = option;
        }
    }
    best
}

/// The unit normal of the surface function's gradient with the coordinates
/// marked `fixed` set to zero; +z when the gradient vanishes.
pub(super) fn unit_or_up(mut g: [f64; 3], fixed: [bool; 3]) -> [f64; 3] {
    for (gi, fix) in g.iter_mut().zip(fixed) {
        if fix {
            *gi = 0.0;
        }
    }
    if dot3(g, g) > 0.0 {
        unit3(g)
    } else {
        [0.0, 0.0, 1.0]
    }
}
