//! Grown lines and marks. Every line of age version 3 draws keeps its
//! place on the face, and takes from genes of its own its course (a bend),
//! its length and a small move from where version 3 puts it. Each freckle
//! and the mole move a little too. None of them appears where version 3
//! shows none.

use super::Grow;
use crate::creature::Creature;
use crate::genes::grown::MARKS;
use crate::geom::{hyp, lerp, mix, pt, unit_of, Pt};
use crate::lines::{age_lines, freckle_spots, mole_spot, GrownMarks, LineKind};

/// Where each kind of line's genes start, three bytes a line, and how far a
/// line of that kind may bend and move, in frame units, and how much longer
/// or shorter it may be.
fn line_genes(kind: LineKind) -> (usize, f64, f64, f64) {
    match kind {
        LineKind::Forehead => (0, 1.8, 2.0, 0.22),
        LineKind::Fold => (6, 2.0, 1.5, 0.16),
        LineKind::Bag => (12, 1.2, 1.0, 0.2),
        LineKind::Crow => (24, 1.0, 1.0, 0.28),
        LineKind::Frown => (36, 0.8, 0.8, 0.22),
        LineKind::Gaunt => (42, 1.5, 1.5, 0.2),
        LineKind::Chin => (48, 1.0, 1.0, 0.2),
    }
}

/// Where the freckles', the mole's and the blush's genes start.
const FRECKLES: usize = 51;
const MOLE: usize = 65;
const BLUSH: usize = 67;

/// Bends a line through `pts` by `bend` across its middle, makes it `len`
/// times as long about its middle, and moves it `move_by` across itself.
fn grow_line(pts: &[Pt], bend: f64, len: f64, move_by: f64) -> Vec<Pt> {
    let a = pts[0];
    let b = pts[pts.len() - 1];
    let c = mix(a, b, 0.5);
    let d = unit_of(a, b);
    let n = (-d.1, d.0);
    let mut out: Vec<Pt> = if pts.len() == 2 {
        vec![a, c, b]
    } else {
        pts.to_vec()
    };
    let total = hyp(b.x - a.x, b.y - a.y).max(1e-9);
    let last = out.len() - 1;
    for (i, p) in out.iter_mut().enumerate() {
        // How far along the line the point is, from 0 to 1.
        let t = if i == 0 || i == last {
            if i == 0 {
                0.0
            } else {
                1.0
            }
        } else {
            ((p.x - a.x) * d.0 + (p.y - a.y) * d.1) / total
        };
        let bow = bend * 4.0 * t * (1.0 - t);
        *p = pt(
            c.x + (p.x - c.x) * len + n.0 * (bow + move_by),
            c.y + (p.y - c.y) * len + n.1 * (bow + move_by),
        )
        .with_sharp(p.sharp);
    }
    out
}

/// The lines and spots of head `c`, grown.
pub fn grow_marks(gr: &Grow, c: &Creature) -> GrownMarks {
    let sz = c.head.size;
    let mut counts = [0usize; 7];
    let lines = age_lines(c)
        .into_iter()
        .map(|mut l| {
            let (start, bend, move_by, len) = line_genes(l.what);
            let slot = l.what as usize;
            let o = MARKS + start + 3 * counts[slot];
            counts[slot] += 1;
            l.pts = grow_line(
                &l.pts,
                bend * sz * gr.signed(o),
                1.0 + len * gr.signed(o + 1),
                move_by * sz * gr.signed(o + 2),
            );
            l
        })
        .collect();
    let freckles = freckle_spots(c)
        .into_iter()
        .enumerate()
        .map(|(i, q)| {
            let b = gr.byte(MARKS + FRECKLES + i % 14);
            let jx = f64::from(b & 0x0f) / 15.0 * 2.0 - 1.0;
            let jy = f64::from(b >> 4) / 15.0 * 2.0 - 1.0;
            pt(q.x + jx * 1.8 * sz, q.y + jy * 1.6 * sz)
        })
        .collect();
    let mole = mole_spot(c).map(|(q, dx)| {
        (
            pt(
                q.x + 3.0 * sz * gr.signed(MARKS + MOLE),
                q.y + lerp(-2.5, 2.5, gr.unit(MARKS + MOLE + 1)) * sz,
            ),
            dx,
        )
    });
    GrownMarks {
        lines,
        freckles,
        mole,
        blush: [
            2.5 * sz * gr.signed(MARKS + BLUSH),
            2.5 * sz * gr.signed(MARKS + BLUSH + 1),
            lerp(0.85, 1.18, gr.unit(MARKS + BLUSH + 2)),
        ],
    }
}
