//! Appendages as walks. Version 3 draws an ear, an arm or a tail from its
//! kind and a few numbers, so two creatures with the same numbers have the
//! same limb. Here the kind still gives the direction, the length and the
//! thickness, and the genome gives each step of the way from the root to the
//! tip: straight on or a cell to either side, and a cell thicker or not.

use super::genes::Region;
use crate::grid::{Dir, Mask, Pt, AX, CH, CW, GY, N};

/// How many steps a walk has genes for. Longer walks go straight on.
const STEPS: usize = 14;

/// The steps of one appendage, from its root outward.
#[derive(Clone, Debug)]
pub(crate) struct Walk {
    /// Per step: 0 straight on, 1 or -1 an eighth of a turn to a side.
    turns: [i32; STEPS],
    /// Per step: whether the appendage is a cell thicker there.
    thick: [bool; STEPS],
    /// One step more or less than the kind gives, or none.
    pub(crate) longer: i32,
    /// Whether it takes only the turns that lead further out or up.
    reaching: bool,
}

impl Walk {
    /// Bits one walk takes.
    pub(crate) const BITS: usize = 3 * STEPS + 2;

    /// The walk whose genes start at bit `at` of a region.
    pub(crate) fn read(genes: &Region, at: usize) -> Walk {
        let mut turns = [0; STEPS];
        let mut thick = [false; STEPS];
        for k in 0..STEPS {
            // The genes of a step lie together: the steps a short limb does
            // not take leave the same bits unread in every limb.
            turns[k] = genes.step(at + 3 * k);
            thick[k] = genes.bit(at + 3 * k + 2);
            // A step that turns back at once from the last turn is a kink,
            // which reads as a broken line. A limb goes straight for a step
            // before it bends the other way.
            if k > 0 && turns[k] == -turns[k - 1] {
                turns[k] = 0;
            }
        }
        Walk {
            turns,
            thick,
            longer: genes.step(at + 3 * STEPS),
            reaching: false,
        }
    }

    /// The walk from its step `from` on: the genes of the next of several
    /// limbs of one kind.
    pub(crate) fn later(&self, from: usize) -> Walk {
        let mut walk = self.clone();
        walk.turns.rotate_left(from);
        walk.thick.rotate_left(from);
        walk
    }

    /// The same walk with turns on its first two steps only, for a thin line
    /// with branches, which more turns would tangle.
    pub(crate) fn stiff(&self) -> Walk {
        let mut walk = self.clone();
        walk.turns[2..].fill(0);
        walk
    }

    /// The same walk without what takes it in or makes it shorter.
    pub(crate) fn reaching(&self) -> Walk {
        Walk {
            longer: self.longer.max(0),
            reaching: true,
            ..self.clone()
        }
    }

    /// The same walk with no step more than the kind gives.
    pub(crate) fn no_longer(&self) -> Walk {
        Walk {
            longer: self.longer.min(0),
            ..self.clone()
        }
    }

    pub(crate) fn turn(&self, k: usize) -> i32 {
        self.turns.get(k).copied().unwrap_or(0)
    }

    /// Whether step `k` is a cell thicker: where its gene and a neighbour's
    /// agree, so that a limb swells over two steps or more and never at one.
    pub(crate) fn swells(&self, k: usize) -> bool {
        let on = |k: usize| self.thick.get(k).copied().unwrap_or(false);
        on(k) && (on(k + 1) || (k > 0 && on(k - 1)))
    }

    pub(crate) fn raw(&self, k: usize) -> bool {
        self.thick.get(k).copied().unwrap_or(false)
    }

    /// The cells a pen visits from `at`, as [`crate::grid::trail`] gives
    /// them for `moves`, with this walk's own turns on the way. The first
    /// step leaves the body as the kind says. A turn is taken only where the
    /// limb, going straight on from there, still ends inside `room`; so a
    /// limb never ends further out than its kind's own or than `room`.
    pub(crate) fn path(&self, at: Pt, moves: &[(Dir, i32)], room: Room) -> Vec<Pt> {
        self.take(at, moves, room).0
    }

    /// [`Walk::path`] with the walk as it was taken: only the steps and the
    /// turns there was room for. A mood gives a limb other moves and other
    /// room; walked again from this one, it bends where it does at rest and
    /// nowhere else.
    pub(crate) fn take(&self, at: Pt, moves: &[(Dir, i32)], room: Room) -> (Vec<Pt>, Walk) {
        let mut taken = Walk {
            turns: [0; STEPS],
            longer: 0,
            reaching: false,
            ..self.clone()
        };
        let kind: Vec<Dir> = moves
            .iter()
            .flat_map(|&(d, k)| (0..k.max(0)).map(move |_| d))
            .collect();
        let mut steps = kind.clone();
        let mid = steps.len() / 2;
        if self.longer > 0 && !steps.is_empty() {
            steps.insert(mid, steps[mid]);
            let end = steps.iter().fold(at, |p, d| d.from(p));
            if room.holds(end) {
                taken.longer = 1;
            } else {
                steps = kind;
            }
        } else if self.longer < 0 && steps.len() > 3 {
            steps.remove(mid);
            taken.longer = -1;
        }
        let mut pts = vec![at];
        let mut p = at;
        for (i, &straight) in steps.iter().enumerate() {
            let turned = if i == 0 {
                straight
            } else {
                straight.turned(self.turn(i - 1))
            };
            let next = turned.from(p);
            let end = steps[i + 1..].iter().fold(next, |q, d| d.from(q));
            let ((sx, sy), (tx, ty)) = (straight.delta(), turned.delta());
            // Up is out for a limb that rises; one that hangs or lies keeps
            // its columns only.
            let out = !self.reaching || (tx >= sx && (sy >= 0 || ty <= sy));
            p = if out && room.holds(next) && room.holds(end) {
                if i > 0 && i <= STEPS {
                    taken.turns[i - 1] = self.turn(i - 1);
                }
                next
            } else {
                straight.from(p)
            };
            pts.push(p);
        }
        (pts, taken)
    }

    /// An appendage that stands on the head, drawn right-hand side as rows
    /// of cells, grown as a walk from its root up: each row above `root`
    /// may step a cell to either side of the row below it, some rows are a
    /// cell wider on the outside, and the whole may be a row taller or
    /// shorter.
    pub(crate) fn rise(&self, m: &Mask, root: i32, room: Room) -> Mask {
        let Some(b) = m.bounds() else {
            return m.clone();
        };
        let mut rows: Vec<Vec<i32>> = (b.y0..root)
            .rev()
            .map(|y| (b.x0..=b.x1).filter(|&x| m.has(x, y)).collect())
            .collect();
        if rows.is_empty() {
            return m.clone();
        }
        let mid = rows.len() / 2;
        if self.longer > 0 && room.holds((b.x0, b.y0 - 1)) {
            rows.insert(mid, rows[mid].clone());
        } else if self.longer < 0 && rows.len() > 3 {
            rows.remove(mid);
        }
        let mut out = Mask::new();
        for y in root..CH {
            for x in 0..CW {
                if m.has(x, y) {
                    out.put(x, y);
                }
            }
        }
        // How far the tip may drift from its root: a round ear that drifts
        // more than a cell is no longer round, and a long one that drifts more
        // than two is a hook.
        let tall = rows.len() as i32;
        let most = if b.w >= tall {
            1
        } else {
            (1 + tall / 4).min(2)
        };
        let mut off = 0;
        // The row below, as placed: its first and its last cell.
        let mut below: Option<(i32, i32)> = None;
        for (k, row) in rows.iter().enumerate() {
            let y = root - 1 - k as i32;
            let (Some(&first), Some(&last)) = (row.first(), row.last()) else {
                continue;
            };
            // Two cells stay free between a pair, and a row rests on two
            // cells of the row below or on all it has: one that touches it at
            // a corner looks loose.
            let fits = |o: i32| {
                let (x0, x1) = (first + o, last + o);
                let rests = below.is_none_or(|(b0, b1)| {
                    x1.min(b1) - x0.max(b0) + 1 >= (x1 - x0 + 1).min(b1 - b0 + 1).min(2)
                });
                x0 > AX && x1 <= room.x1 && rests
            };
            if k > 0 {
                let turn = self.turn(k - 1);
                let turn = if self.reaching { turn.max(0) } else { turn };
                let to = (off + turn).clamp(-most, most);
                if fits(to) {
                    off = to;
                }
            }
            for &x in row {
                out.put(x + off, y);
            }
            // The tip keeps its own width: a tip wider than what carries it
            // is a flag.
            let wide = self.swells(k) && k + 1 < rows.len() && last + off < room.x1;
            if wide {
                out.put(last + off + 1, y);
            }
            below = Some((first + off, last + off + i32::from(wide)));
        }
        out
    }
}

/// The cells of the working canvas a limb may end in, both ends included.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Room {
    pub(crate) x0: i32,
    pub(crate) x1: i32,
    pub(crate) y0: i32,
    pub(crate) y1: i32,
}

impl Room {
    /// The frame's cells for a right-hand limb whose pen reaches `r` cells
    /// round its point. The frame stands on the ground and is centred on
    /// the axis.
    pub(crate) fn frame(r: i32) -> Room {
        Room {
            x0: AX - N / 2 + r,
            x1: AX + N / 2 - 1 - r,
            y0: GY - N + r,
            y1: GY - 1 - r,
        }
    }

    pub(crate) fn holds(&self, (x, y): Pt) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }
}

impl Dir {
    /// The direction an eighth of a turn (`by` of them) to the left.
    fn turned(self, by: i32) -> Dir {
        const ROUND: [Dir; 8] = [
            Dir::E,
            Dir::Ne,
            Dir::N,
            Dir::Nw,
            Dir::W,
            Dir::Sw,
            Dir::S,
            Dir::Se,
        ];
        ROUND[(self as i32 + by).rem_euclid(8) as usize]
    }

    fn from(self, (x, y): Pt) -> Pt {
        let (dx, dy) = self.delta();
        (x + dx, y + dy)
    }
}
