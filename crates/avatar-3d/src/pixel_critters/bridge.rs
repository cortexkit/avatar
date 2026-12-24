//! Nothing floats. Pieces of a Pixel critter that touch the rest by no
//! face, edge or corner are joined to it by the cheapest run of voxels
//! stepping face to face, and solid pieces of four or more voxels that
//! touch the rest only by an edge or a corner are given a face of contact
//! the same way. A run passes only through places hidden from the front
//! (behind the frontmost voxel of a column the sprite covers), or brings
//! forward a column the piece's own part shows, whose front face keeps the
//! cell's colour; it never crosses a column the sprite leaves empty, so
//! the front view stays the sprite. A part no run can join is
//! sprite-detached: the sprite itself leaves it apart, or joins it only
//! diagonally where no hidden face contact exists. It stays apart and is
//! reported ([`Bridged::detached`]). On a grown critter, whose limbs step
//! from cell to cell in any direction, a part joined diagonally is attached:
//! its cells overlap in depth at every such step.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::place::Plan;
use super::voxels::{cell, nb26, step, Occupancy, N, NB6, ZR};

/// How many rounds each pass joins pieces in, at most.
const ROUNDS: usize = 16;

/// What bridging did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Bridged {
    /// Voxels added behind a covered column's frontmost voxel.
    pub hidden: usize,
    /// Voxels added in front of a column's frontmost voxel, in a column
    /// the voxel's own part shows.
    pub forward: usize,
    /// Whether each part is sprite-detached.
    pub detached: Vec<bool>,
}

/// The pieces of the critter: each voxel's piece label (0 for none) under
/// `steps`, and each piece's size and voxel count by part, from label 1.
fn pieces(
    occ: &Occupancy,
    steps: &[[i32; 3]],
    keep: &dyn Fn(usize) -> bool,
) -> (Vec<u32>, Vec<Piece>) {
    let volume = (N * N * 2 * ZR) as usize;
    let mut label = vec![0_u32; volume];
    let mut out = vec![Piece::default()];
    for (v, part) in occ.filled() {
        let i = Occupancy::index(v).expect("a voxel inside the space");
        if label[i] != 0 || !keep(part) {
            continue;
        }
        let n = out.len() as u32;
        let mut piece = Piece::default();
        let mut stack = vec![v];
        label[i] = n;
        while let Some(h) = stack.pop() {
            let p = occ.get(h).expect("a filled voxel");
            piece.size += 1;
            piece.add(p);
            for d in steps {
                let q = step(h, *d);
                let Some(qi) = Occupancy::index(q) else {
                    continue;
                };
                if label[qi] == 0 && occ.get(q).is_some_and(keep) {
                    label[qi] = n;
                    stack.push(q);
                }
            }
        }
        out.push(piece);
    }
    (label, out)
}

/// One piece of the critter.
#[derive(Clone, Debug, Default)]
struct Piece {
    size: usize,
    /// Voxels by part, in the order the parts were first met.
    counts: Vec<(usize, usize)>,
}

impl Piece {
    fn add(&mut self, part: usize) {
        match self.counts.iter_mut().find(|(p, _)| *p == part) {
            Some((_, n)) => *n += 1,
            None => self.counts.push((part, 1)),
        }
    }

    /// The part with the most voxels in the piece, the first met on a tie.
    fn main_part(&self) -> usize {
        let mut best = self.counts[0];
        for &c in &self.counts[1..] {
            if c.1 > best.1 {
                best = c;
            }
        }
        best.0
    }
}

/// The label of the piece holding the most voxels of part `stand`.
fn main_piece(pieces: &[Piece], stand: usize) -> u32 {
    let mut best = (0, 0);
    for (n, p) in pieces.iter().enumerate().skip(1) {
        let count = p
            .counts
            .iter()
            .find(|(q, _)| *q == stand)
            .map_or(0, |c| c.1);
        if count > best.1 {
            best = (n as u32, count);
        }
    }
    best.0
}

/// Joins the pieces of `occ` to the main one where a run may, then marks
/// the parts that stay apart as sprite-detached; see the module
/// documentation.
pub(super) fn bridge(plan: &Plan, occ: &mut Occupancy, face_of: &[Option<usize>]) -> Bridged {
    let mut out = Bridged {
        detached: vec![false; plan.parts.len()],
        ..Bridged::default()
    };
    let all = nb26();
    let mut fronts: Vec<Option<i32>> = (0..N * N).map(|c| occ.front(c % N, c / N)).collect();
    for (steps, solid_only) in [(&all[..], false), (&NB6[..], true)] {
        let mut skipped: Vec<(Vec<(usize, usize)>, usize)> = Vec::new();
        for _ in 0..ROUNDS {
            let (label, list) = pieces(occ, steps, &|_| true);
            let main = main_piece(&list, plan.stand);
            let stray = (1..list.len())
                .filter(|&n| n as u32 != main)
                .filter(|&n| {
                    let p = &list[n];
                    !solid_only || (p.size >= 4 && !p.counts.iter().any(|(q, _)| plan.line[*q]))
                })
                .filter(|&n| !skipped.contains(&(list[n].counts.clone(), list[n].size)))
                .min_by_key(|&n| (list[n].size, n));
            let Some(stray) = stray else { break };
            if !join(
                plan,
                occ,
                face_of,
                &label,
                (main, stray as u32),
                &list[stray],
                steps,
                &mut fronts,
                &mut out,
            ) {
                skipped.push((list[stray].counts.clone(), list[stray].size));
            }
        }
    }

    // Whatever still stays apart is sprite-detached, with whatever hangs
    // on it.
    loop {
        let detached = out.detached.clone();
        let keep = |p: usize| !detached[p];
        let mut changed = false;
        let (_, list) = pieces(occ, &all, &keep);
        let main = main_piece(&list, plan.stand);
        for (n, p) in list.iter().enumerate().skip(1) {
            if n as u32 != main && !p.counts.iter().any(|(q, _)| *q == plan.stand) {
                for &(q, _) in &p.counts {
                    changed |= !out.detached[q];
                    out.detached[q] = true;
                }
            }
        }
        if !changed && !plan.grown {
            let (_, list) = pieces(occ, &NB6, &keep);
            let main = main_piece(&list, plan.stand);
            for (n, p) in list.iter().enumerate().skip(1) {
                let loose = p.size >= 4 && !p.counts.iter().any(|(q, _)| plan.line[*q]);
                let holds_stand = p.counts.iter().any(|(q, _)| *q == plan.stand);
                if n as u32 != main && loose && !holds_stand {
                    for &(q, _) in &p.counts {
                        changed |= !out.detached[q];
                        out.detached[q] = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    out
}

/// Joins piece `stray` to piece `main` by the cheapest run, giving its
/// voxels to the stray piece's main part; false when no run may. A run
/// brings no column of the face footprint forward, so each face host's
/// footprint keeps its one front plane.
#[allow(clippy::too_many_arguments)]
fn join(
    plan: &Plan,
    occ: &mut Occupancy,
    face_of: &[Option<usize>],
    label: &[u32],
    (main, stray): (u32, u32),
    piece: &Piece,
    goal_steps: &[[i32; 3]],
    fronts: &mut [Option<i32>],
    out: &mut Bridged,
) -> bool {
    let part = piece.main_part();
    let volume = label.len();
    let mut cost = vec![u32::MAX; volume];
    let mut prev = vec![usize::MAX; volume];
    let mut heap = BinaryHeap::new();
    for (i, &l) in label.iter().enumerate() {
        if l == stray {
            cost[i] = 0;
            heap.push(Reverse((0_u32, i)));
        }
    }
    let mut goal = None;
    while let Some(Reverse((c, i))) = heap.pop() {
        if c > cost[i] {
            continue;
        }
        let v = Occupancy::voxel(i);
        let reaches = goal_steps
            .iter()
            .any(|d| Occupancy::index(step(v, *d)).is_some_and(|q| label[q] == main));
        if reaches {
            goal = Some(i);
            break;
        }
        for d in NB6 {
            let q = step(v, d);
            let Some(qi) = Occupancy::index(q) else {
                continue;
            };
            let l = label[qi];
            if l != 0 && l != stray {
                continue;
            }
            let at = cell(q[0], q[1]);
            let add = if l == stray {
                0
            } else {
                match fronts[at] {
                    Some(f) if f > q[2] => 1,
                    // The column comes forward: only one the stray part
                    // shows, so its front keeps the cell's colour.
                    Some(f)
                        if occ.get([q[0], q[1], f]) == Some(part)
                            && plan.owner[at] == Some(part)
                            && face_of[at].is_none() =>
                    {
                        3
                    }
                    _ => continue,
                }
            };
            let next = c + add;
            if next < cost[qi] {
                cost[qi] = next;
                prev[qi] = i;
                heap.push(Reverse((next, qi)));
            }
        }
    }
    let Some(mut h) = goal else { return false };
    while label[h] != stray {
        let v = Occupancy::voxel(h);
        let at = cell(v[0], v[1]);
        let front = fronts[at].expect("a run passes only covered columns");
        if v[2] < front {
            out.hidden += 1;
        } else {
            out.forward += 1;
            fronts[at] = Some(v[2]);
        }
        occ.set(v, Some(part));
        h = prev[h];
    }
    true
}
