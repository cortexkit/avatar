//! Closing the holes and slits in a mass of hair.
//!
//! A mass is drawn outlines first and fills second. Where grown locks lean
//! together, or one bends down onto the hair again, they can enclose a small
//! gap: the outlines round it fill it with ink, and it shows as a dark hole
//! in the hair. A slit between two locks no wider than the outlines beside
//! it fills with ink as well and shows as a dark stub. No rule about pairs
//! of locks finds every such place, so the mass is laid on a fine grid, and
//! every patch of cells that no hair covers, and that is either cut off from
//! the outside or that narrow, gets a patch of the hair's colour.

use crate::geom::{box_of, max, pt, sample, sharp, Pt};
use crate::hair::{Fill, Mass};

/// The edge of a grid cell, in frame units.
const CELL: f64 = 0.75;

/// A patch of more cells than this is an opening, not a gap between locks.
const LARGEST: usize = 900;

/// A slit of fewer cells than this is only the corner between two locks.
const SMALLEST: usize = 8;

/// The mass on a grid of cells, with a free margin all round. A point of
/// the frame is first measured in cells from the corner of the grid.
struct Grid {
    left: f64,
    top: f64,
    w: usize,
    h: usize,
}

impl Grid {
    /// Marks the cells that lie well inside the closed line `poly`. A cell
    /// on the line counts as bare, so that a gap much narrower than a cell,
    /// where two shapes only just meet, is still found.
    fn cover(&self, cells: &mut [bool], poly: &[Pt]) {
        const INSET: f64 = 0.3;
        let poly: Vec<Pt> = poly
            .iter()
            .map(|p| pt((p.x - self.left) / CELL, (p.y - self.top) / CELL))
            .collect();
        let b = box_of(&poly);
        let top = max(0.0, b[1].floor()) as usize;
        let bottom = (max(0.0, b[3].ceil()) as usize).min(self.h);
        let mut cuts: Vec<(f64, i32)> = Vec::new();
        let mut hits = vec![0_u8; self.w];
        for row in top..bottom {
            hits.fill(0);
            // The cell's upper and lower part both have to be inside.
            for y in [row as f64 + INSET, row as f64 + 1.0 - INSET] {
                cuts.clear();
                let mut a = poly[poly.len() - 1];
                for &b in &poly {
                    if (a.y > y) != (b.y > y) {
                        let x = a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
                        cuts.push((x, if b.y > a.y { 1 } else { -1 }));
                    }
                    a = b;
                }
                cuts.sort_unstable_by(|p, q| p.0.total_cmp(&q.0));
                // As the fill is drawn: inside wherever the line winds round.
                let mut turns = 0;
                let mut from = 0.0;
                for &(x, way) in &cuts {
                    if turns == 0 {
                        from = x;
                    }
                    turns += way;
                    if turns == 0 {
                        let first = max(0.0, (from - INSET).ceil()) as usize;
                        let last = (max(0.0, (x - 1.0 + INSET).ceil()) as usize).min(self.w);
                        for h in hits.iter_mut().take(last).skip(first) {
                            *h += 1;
                        }
                    }
                }
            }
            for (c, h) in cells[row * self.w..].iter_mut().zip(&hits) {
                *c |= *h == 2;
            }
        }
    }

    /// The up to eight neighbours of a cell.
    fn near(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let (x, y) = ((i % self.w) as isize, (i / self.w) as isize);
        const STEPS: [(isize, isize); 8] = [
            (0, -1),
            (-1, 0),
            (1, 0),
            (0, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ];
        STEPS.iter().filter_map(move |(dx, dy)| {
            let (x, y) = (x + dx, y + dy);
            let inside = x >= 0 && y >= 0 && x < self.w as isize && y < self.h as isize;
            inside.then(|| y as usize * self.w + x as usize)
        })
    }

    /// `cells` and every cell beside one of them.
    fn wider(&self, cells: &[bool]) -> Vec<bool> {
        let mut out = cells.to_vec();
        for i in 0..cells.len() {
            if cells[i] {
                for j in self.near(i) {
                    out[j] = true;
                }
            }
        }
        out
    }

    /// The cells reached from the corner by steps to the side, up and down
    /// over cells that are not walls.
    fn reached(&self, walls: &[bool]) -> Vec<bool> {
        let mut seen = vec![false; walls.len()];
        let mut todo = vec![0];
        seen[0] = true;
        while let Some(i) = todo.pop() {
            for j in self.near(i) {
                let beside = j / self.w == i / self.w || j % self.w == i % self.w;
                if beside && !walls[j] && !seen[j] {
                    seen[j] = true;
                    todo.push(j);
                }
            }
        }
        seen
    }
}

/// Patches every small gap that the shapes of `m` enclose, and every slit
/// between them that is no wider than the outlines beside it.
pub fn close_gaps(m: &mut Mass) {
    let lines: Vec<Vec<Pt>> = m
        .fills
        .iter()
        .filter_map(|f| match f {
            Fill::Shape {
                pts, skin: false, ..
            } => Some(sample(pts, true, 4)),
            Fill::Circle { x, y, r, .. } => Some(ring(*x, *y, *r)),
            _ => None,
        })
        .collect();
    if lines.len() < 2 {
        return;
    }
    let b = box_of(&lines.concat());
    let grid = Grid {
        left: b[0] - 4.0,
        top: b[1] - 4.0,
        w: ((b[2] - b[0] + 8.0) / CELL) as usize + 1,
        h: ((b[3] - b[1] + 8.0) / CELL) as usize + 1,
    };
    let mut hair = vec![false; grid.w * grid.h];
    for line in &lines {
        grid.cover(&mut hair, line);
    }
    // The hair grown by the width of a thin outline and shrunk back again:
    // what it gains is every slit that the outlines beside it would close.
    let mut free: Vec<bool> = grid.wider(&grid.wider(&hair)).iter().map(|c| !c).collect();
    free = grid.wider(&grid.wider(&free));
    let slit: Vec<bool> = (0..hair.len()).map(|i| !hair[i] && !free[i]).collect();
    // What cannot be reached from outside past hair and slits is cut off.
    let walls: Vec<bool> = (0..hair.len()).map(|i| hair[i] || slit[i]).collect();
    let open = grid.reached(&walls);
    let mut gap: Vec<bool> = (0..hair.len()).map(|i| !hair[i] && !open[i]).collect();
    for i in 0..gap.len() {
        if !gap[i] {
            continue;
        }
        // One patch: for each of its rows, how far left and right it goes.
        let mut rows: Vec<(usize, usize, usize)> = Vec::new();
        let mut size = 0;
        // Whether the patch is a slit that opens to the outside.
        let mut opens = false;
        let mut todo = vec![i];
        gap[i] = false;
        while let Some(c) = todo.pop() {
            size += 1;
            let (x, y) = (c % grid.w, c / grid.w);
            match rows.iter_mut().find(|r| r.0 == y) {
                Some(r) => (r.1, r.2) = (r.1.min(x), r.2.max(x)),
                None => rows.push((y, x, x)),
            }
            for j in grid.near(c) {
                opens |= open[j];
                if gap[j] {
                    gap[j] = false;
                    todo.push(j);
                }
            }
        }
        if size <= LARGEST && (!opens || size >= SMALLEST) {
            rows.sort_unstable();
            m.patches.push(patch(&grid, &rows));
        }
    }
}

/// The outline of a patch, larger than its cells by a little more than one
/// so that it runs under the hair round it and leaves no seam.
fn patch(grid: &Grid, rows: &[(usize, usize, usize)]) -> Vec<Pt> {
    const OVER: f64 = 1.6;
    let at = |x: f64, y: f64| sharp(grid.left + x * CELL, grid.top + y * CELL);
    let side = |r: &(usize, usize, usize), right: bool| {
        let x = if right {
            r.2 as f64 + 1.0 + OVER
        } else {
            r.1 as f64 - OVER
        };
        at(x, r.0 as f64 + 0.5)
    };
    let (first, last) = (rows[0], rows[rows.len() - 1]);
    let (above, below) = (first.0 as f64 - OVER, last.0 as f64 + 1.0 + OVER);
    let mut pts = vec![at(first.1 as f64, above), at(first.2 as f64 + 1.0, above)];
    pts.extend(rows.iter().map(|r| side(r, true)));
    pts.push(at(last.2 as f64 + 1.0, below));
    pts.push(at(last.1 as f64, below));
    pts.extend(rows.iter().rev().map(|r| side(r, false)));
    pts
}

/// A circle as a closed line of twelve points.
fn ring(x: f64, y: f64, r: f64) -> Vec<Pt> {
    (0..12)
        .map(|i| {
            let u = crate::geom::up_dir(f64::from(i) * 30.0);
            sharp(x + u.0 * r, y + u.1 * r)
        })
        .collect()
}
