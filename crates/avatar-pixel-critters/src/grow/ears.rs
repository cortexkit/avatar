//! Ears as proportions. A pointed ear is a triangle three to six cells wide
//! and a round one a disc four to eight cells across: too few cells for a
//! walk, which would turn them into splinters. Here every kind is a row of
//! numbers instead, and the genome moves each by a cell: the width of the
//! root, the height, where the tip stands over the root, which way each edge
//! bends, and how a round ear tips over.

use super::genes::Region;
use crate::grid::Mask;

#[derive(Clone, Debug)]
pub(crate) struct Ear {
    /// Cells wider at the root, taller, and further out on the head.
    pub(crate) wide: i32,
    pub(crate) tall: i32,
    pub(crate) out: i32,
    /// How far a pointed ear's tip moves outward over its root, and how far
    /// the upper half of a round one does.
    pub(crate) tip: i32,
    /// How the inner and the outer edge of a pointed ear run from the tip
    /// down: bulging, straight or hollow.
    pub(crate) bends: [i32; 2],
    /// Which end of the pale inside of an ear is left out: 1 the tip's row,
    /// 2 the root's.
    pub(crate) inside: i32,
}

impl Ear {
    /// Where an ear's genes start in its region, after those of the walk
    /// that horns and antennae take.
    const AT: usize = 48;

    pub(crate) fn read(genes: &Region) -> Ear {
        let step = |k: usize| genes.step(Ear::AT + 2 * k);
        // Most ears bulge, as version 3's all do.
        let bend = |k: usize| [-1, -1, 0, 1][genes.bits(Ear::AT + 2 * k, 2) as usize];
        Ear {
            wide: step(0),
            tall: step(1),
            out: step(2),
            tip: step(3),
            bends: [bend(4), bend(5)],
            inside: genes.bits(Ear::AT + 12, 2),
        }
    }

    /// The same ear with only what makes it larger or takes it further out.
    pub(crate) fn reaching(&self) -> Ear {
        Ear {
            wide: self.wide.max(0),
            tall: self.tall.max(0),
            out: self.out.max(0),
            tip: self.tip.max(0),
            bends: self.bends.map(|b| b.min(0)),
            inside: self.inside,
        }
    }

    /// The right-hand round ear `m`, whose rows from `root` down lie on the
    /// head: a column wider or narrower, a row taller or lower, its upper
    /// half moved a cell, and the whole further in or out. `columns` are the
    /// first and the last it may take.
    pub(crate) fn round(&self, m: &Mask, root: i32, columns: [i32; 2]) -> Mask {
        let Some(b) = m.bounds() else {
            return m.clone();
        };
        let row = |y: i32| -> Option<(i32, i32)> {
            let mut on = (b.x0..=b.x1).filter(|&x| m.has(x, y));
            let first = on.next()?;
            Some((first, on.next_back().unwrap_or(first)))
        };
        let mut rows: Vec<(i32, i32)> = (b.y0..=b.y1).rev().filter_map(row).collect();
        // The row over the root is where the ear grows taller or shorter: it
        // is the widest one that shows.
        let k = ((b.y1 - root + 1).max(0) as usize).min(rows.len() - 1);
        if self.tall > 0 {
            rows.insert(k, rows[k]);
        } else if self.tall < 0 && rows.len() as i32 > 4 && b.y0 < root - 2 {
            rows.remove(k);
        }
        let small = b.w <= 4;
        let half = rows.len() / 2;
        let mut out = Mask::new();
        for (j, &(x0, x1)) in rows.iter().enumerate() {
            let y = b.y1 - j as i32;
            let by = self.out + if j >= half { self.tip } else { 0 };
            let wide = if small { self.wide.max(0) } else { self.wide };
            let last = (x1 + by + wide).min(columns[1]);
            for x in (x0 + by).max(columns[0])..=last {
                out.put(x, y);
            }
        }
        out
    }
}
