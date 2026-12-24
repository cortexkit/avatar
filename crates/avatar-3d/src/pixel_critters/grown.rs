//! The placement rules only a grown critter needs, one whose parts version 4
//! draws cell by cell: limbs that turn and thicken at every step, tails that
//! curl where they like, and rows that differ in width from one to the next.
//! `pixel_critters/place.rs` calls each where its order of work needs it.
//!
//! None of them changes what the sprite shows: they reach back behind a
//! column's front, or bring forward cells their own part shows.

use super::place::{parents, touches, watertight, Plan};
use super::voxels::{cell, in_grid, xy, Span, AREA, N, NB4};

/// Moves the cells of a tail that lie over `head` back until they clear it,
/// so that a tail curling up from the body goes round the head and not
/// through it.
pub(super) fn pass_behind(span: &mut Span, head: &Span) {
    let cells = span.cells();
    for &c in cells.iter().filter(|&&c| head.has(c)) {
        let into = span.hi[c] - head.lo[c] + 1;
        if into > 0 {
            span.lo[c] -= into;
            span.hi[c] -= into;
        }
    }
    watertight(span, &cells, false);
}

/// How far, in cells along the part, the root of a tail or a wing shows on
/// its host's back.
const ROOT_SHOWN: i32 = 2;

/// Keeps the root of a tail or a wing inside its host but for the cells near
/// where the part leaves the host's outline. A grown part's cells behind
/// its host are as uneven as the rest of it, though the sprite never shows
/// them, and where they reach just past the host's back they litter it with
/// loose bumps. A part no cell of which leaves the outline is left as it is.
pub(super) fn tuck_root(span: &mut Span, host: &Span) {
    let cells = span.cells();
    let mut near: Vec<usize> = cells.iter().copied().filter(|&c| !host.has(c)).collect();
    if near.is_empty() {
        return;
    }
    let mut shown = near.clone();
    for _ in 0..ROOT_SHOWN {
        let mut next = Vec::new();
        for &c in &near {
            let (x, y) = xy(c);
            for (dx, dy) in NB4 {
                if !in_grid(x + dx, y + dy) {
                    continue;
                }
                let n = cell(x + dx, y + dy);
                if span.has(n) && !shown.contains(&n) {
                    shown.push(n);
                    next.push(n);
                }
            }
        }
        near = next;
    }
    for c in cells.into_iter().filter(|c| !shown.contains(c)) {
        span.lo[c] = span.lo[c].max(host.lo[c]);
        span.hi[c] = span.hi[c].max(span.lo[c]);
    }
}

/// Lets an appendage that stands clear in front of its host, held off by
/// another part between them (a foot under an arm, say), reach back to it
/// where the two are nearest, so that it hangs from its host and not from
/// that part alone.
pub(super) fn reach_host(span: &mut Span, host: &Span) {
    let cells = span.cells();
    let touching = |&c: &usize| {
        let (x, y) = xy(c);
        touches(span, host, c, c)
            || NB4.iter().any(|(dx, dy)| {
                in_grid(x + dx, y + dy) && touches(span, host, c, cell(x + dx, y + dy))
            })
    };
    if cells.iter().any(touching) {
        return;
    }
    let gaps: Vec<(usize, i32)> = cells
        .into_iter()
        .filter(|&c| host.has(c))
        .map(|c| (c, span.lo[c] - host.hi[c] - 1))
        .filter(|&(_, gap)| gap > 0)
        .collect();
    let Some(least) = gaps.iter().map(|&(_, gap)| gap).min() else {
        return;
    };
    for (c, gap) in gaps {
        if gap <= least + 1 {
            span.lo[c] = host.hi[c] + 1;
        }
    }
}

/// Joins the cells of appendage `i` to their parents ([`parents`]) where
/// cutting it back behind other parts took one away from the other, and
/// makes the joints between cells that meet only at a corner of the sprite
/// hold: a grown limb turns at every step, and seen from the side a run of
/// voxels that meet at single edges falls apart.
///
/// - The one of two cells that lies further forward reaches back to the
///   other.
/// - Where another part covers one of the two cells between a diagonal pair,
///   the limb goes round that corner behind it, and the pair shares faces.
/// - Where the sprite shows both of them empty, the two cells overlap by two
///   voxels in depth.
///
/// Nothing comes forward and no empty column is filled, so the front view
/// stays the sprite.
pub(super) fn mend(plan: &Plan, spans: &mut [Span], i: usize, line: bool) {
    // Lets the one of two neighbouring cells that lies further forward reach
    // back to the other.
    fn join(span: &mut Span, a: usize, b: usize) {
        span.lo[a] = span.lo[a].min(span.hi[b]);
        span.lo[b] = span.lo[b].min(span.hi[a]);
    }
    let cells = spans[i].cells();
    for (c, par) in parents(&spans[i], &cells, line) {
        join(&mut spans[i], c, par);
        let ((x, y), (px, py)) = (xy(c), xy(par));
        if x == px || y == py {
            continue;
        }
        let corners = [cell(x, py), cell(px, y)];
        if let Some(k) = corners.into_iter().find(|&k| spans[i].has(k)) {
            join(&mut spans[i], c, k);
            join(&mut spans[i], k, par);
            continue;
        }
        let (lo, hi) = (
            spans[i].lo[c].max(spans[i].lo[par]),
            spans[i].hi[c].min(spans[i].hi[par]),
        );
        let covered = |k: &usize| {
            plan.owner[*k].is_some_and(|o| o != i && spans[o].has(*k) && spans[o].hi[*k] > hi)
        };
        match corners.into_iter().find(covered) {
            Some(k) => spans[i].set(k, lo, hi),
            None => {
                for k in [c, par] {
                    spans[i].lo[k] = spans[i].lo[k].min(hi - 1);
                }
            }
        }
    }
}

/// The cells of face host `f` that lie between two of its footprint cells
/// `footprint`, in their row or in their column, and show the host. They
/// share the footprint's plane, so that the face lies on one flat plate: the
/// rows of a grown head differ in width and so in depth, and with a brow or
/// a nose a voxel behind the eyes the eyes would stand out like blocks glued
/// on, or lie in holes with it a voxel in front.
pub(super) fn plate(plan: &Plan, f: usize, footprint: &[usize]) -> Vec<usize> {
    let on = |x: i32, y: i32| footprint.contains(&cell(x, y));
    (0..AREA)
        .filter(|&c| plan.owner[c] == Some(f) && !footprint.contains(&c))
        .filter(|&c| {
            let (x, y) = xy(c);
            (0..x).any(|a| on(a, y)) && (x + 1..N).any(|a| on(a, y))
                || (0..y).any(|a| on(x, a)) && (y + 1..N).any(|a| on(x, a))
        })
        .collect()
}
