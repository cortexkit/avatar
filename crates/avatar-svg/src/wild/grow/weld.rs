//! Welding limbs onto a grown trunk: one silhouette for the body and its
//! limbs, for the creatures whose limbs are part of the body.
//!
//! Version 5 traces its welded silhouette on a coarse grid, about 8 canvas
//! units to a cell, which rounds the body off and is part of how these
//! creatures look. It would also lose the form of a grown limb. Here the
//! grid is fine, and the traced line is smoothed afterwards by about as much
//! as the coarse grid did.

use super::trunk::close;
use super::Pt;
use crate::wild::merge::{mirror_resample_smooth, smin, trace_half, Poly};

/// The grid's cell, as a share of the silhouette's larger side.
const CELL: f64 = 1.0 / 84.0;
/// Grid squares of this many cells are skipped when the outline is nowhere
/// near them.
const BLOCK: usize = 6;
/// Points round the whole silhouette, and how often the line through them is
/// smoothed after the two passes the resampling makes itself.
const POINTS: usize = 240;
const PASSES: usize = 4;

/// The right half of the welded silhouette of the trunk, whose right half
/// is `right`, and `limbs`, closed outlines that come in mirrored pairs, or
/// `None` when no contour runs from the axis back to it. `weld` is the
/// radius of the fillet between them.
pub(super) fn weld(right: &[Pt], limbs: &[&[Pt]], weld: f64) -> Option<Vec<Pt>> {
    let mut shapes = vec![Poly::new(&close(right), 2)];
    shapes.extend(limbs.iter().map(|l| Poly::new(l, 1)));
    let (mut wide, mut top, mut bottom) = (0.0_f64, f64::MAX, f64::MIN);
    for p in limbs.iter().flat_map(|l| l.iter()).chain(right) {
        wide = wide.max(p.0);
        top = top.min(p.1);
        bottom = bottom.max(p.1);
    }
    let cell = (2.0 * wide).max(bottom - top) * CELL;
    let pad = weld + 2.0 * cell;
    let y0 = top - pad;
    let blocks = |span: f64| ((span / cell) as usize / BLOCK + 1).max(1) * BLOCK;
    let (columns, rows) = (blocks(wide + pad), blocks(bottom - top + 2.0 * pad));
    let value = |i: usize, j: usize| {
        let (x, y) = (i as f64 * cell, y0 + j as f64 * cell);
        shapes
            .iter()
            .fold(f64::MAX, |v, shape| smin(v, shape.sdf(x, y), weld))
    };
    let stride = columns + 1;
    let mut field = vec![0.0_f64; stride * (rows + 1)];
    // The field never changes faster than one unit per unit, so a square
    // whose middle is further from the outline than its corners are from its
    // middle has one sign throughout.
    let far = cell * BLOCK as f64 * 0.75;
    for bj in (0..rows).step_by(BLOCK) {
        for bi in (0..columns).step_by(BLOCK) {
            let middle = value(bi + BLOCK / 2, bj + BLOCK / 2);
            for j in bj..=bj + BLOCK {
                for i in bi..=bi + BLOCK {
                    let at = j * stride + i;
                    if middle.abs() > far {
                        if field[at] == 0.0 {
                            field[at] = middle;
                        }
                    } else if field[at] == 0.0 || field[at].abs() > far {
                        field[at] = value(i, j);
                    }
                }
            }
        }
    }
    let half = trace_half(&field, columns, y0, (cell, cell))?;
    let mut line = mirror_resample_smooth(&half, POINTS);
    line.truncate(POINTS / 2 + 1);
    let mirror = |p: Pt| (-p.0, p.1);
    let last = line.len() - 1;
    for _ in 0..PASSES {
        let before = line.clone();
        for i in 0..=last {
            let a = if i == 0 {
                mirror(before[1])
            } else {
                before[i - 1]
            };
            let b = before[i];
            let c = if i == last {
                mirror(before[last - 1])
            } else {
                before[i + 1]
            };
            line[i] = (
                b.0 * 0.5 + (a.0 + c.0) * 0.25,
                b.1 * 0.5 + (a.1 + c.1) * 0.25,
            );
        }
    }
    line[0].0 = 0.0;
    line[last].0 = 0.0;
    Some(line)
}
