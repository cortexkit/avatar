//! Grown legs. A leg is only two to five cells long, so its walk is short:
//! most of its genes shape the foot, a cell at a time. Whatever the genes
//! say, two feet keep a gap between them and the creature stands on the
//! ground with both.

use super::walk::Room;
use super::Grown;
use crate::body::Limb;
use crate::genes::{LegGenes, LegKind};
use crate::grid::{clamp, Dir, Mask, AX, GY};
use crate::sprite::{Ctx, Lobe, PartOpts, Z_FEET, Z_HIND};

/// Draws the legs of a grown creature. `t` is the lobe they hang from, whose
/// half-width near its base is `room`, and `inner` the column, counted from
/// the axis, a leg stands at. False for a kind that has no walk of its own.
pub(crate) fn build(
    ctx: &mut Ctx,
    grown: &Grown,
    l: &LegGenes,
    t: &Lobe,
    room: i32,
    inner: i32,
) -> bool {
    let g = GY - 1;
    let bottom = ctx.l.bottom;
    let trunk_z = ctx.parts[ctx.trunk_part].z;
    let f = &grown.foot;
    let walk = grown.walk(Limb::Leg);
    let edge = AX + 11;
    let o = PartOpts::default();
    match l.kind {
        LegKind::Feet => {
            let w = 4 + l.big;
            let x0 = AX + clamp(inner.min(1.max(room - w + 1)) + f.apart, 1, 1.max(room - 2));
            let last = x0 + w - 1;
            let heel = x0 - i32::from(f.heel && x0 > AX + 1);
            let toe = (last + i32::from(f.toe)).min(edge);
            let mut m = Mask::new();
            m.span(g, heel, toe);
            m.span(g - 1, heel, if f.blunt { toe } else { last });
            m.span(g - 2, x0 + i32::from(!f.inn), last - i32::from(!f.out));
            if f.high {
                m.span(g - 3, x0 + 1, last - 1);
            }
            ctx.add_pair("foot", "legs", Z_FEET, m, o, false, None);
        }
        LegKind::Legs => {
            let w = (3 + l.big).min(2.max(room - 1));
            let x0 = AX
                + clamp(
                    clamp(inner, 1, 1.max(room - w)) + f.apart,
                    1,
                    1.max(room - w),
                );
            let m = leg(ctx, grown, x0, w, 0);
            for p in ctx.add_pair("leg", "legs", trunk_z, m, o, false, None) {
                ctx.parts[p].ord -= 1000;
            }
        }
        LegKind::Bird => {
            let x = AX
                + clamp(
                    (inner + 1).min(1.max(room - 2)) + f.apart,
                    2,
                    2.max(room - 1),
                );
            // It leaves the body where the body still has its column.
            let from = (t.top..=bottom)
                .rev()
                .find(|&y| t.width_at(y) > x - AX)
                .unwrap_or(bottom);
            let moves = [(Dir::S, g - from)];
            // Its foot reaches a cell further in than the leg. A gap stays
            // between the two feet: joined, thin legs look like one stand.
            let pts = walk.path((x, from), &moves, ground(AX + 2));
            let mut m = Mask::new();
            let mut foot = x;
            for &(px, y) in &pts {
                m.put(px, y.min(g));
                foot = px;
            }
            for y in pts[pts.len() - 1].1..=g {
                m.put(foot, y);
            }
            let back = 1 + i32::from(f.heel && foot > AX + 2);
            let toe = 1 + l.big + i32::from(f.toe);
            m.span(g, foot - back, (foot + toe).min(edge));
            let o = PartOpts {
                line_only: true,
                ..o
            };
            ctx.add_pair("leg", "legs", Z_HIND, m, o, false, None);
        }
        LegKind::Quad => {
            // Fore legs in front, hind legs outside and behind.
            let w = 3;
            let at = clamp(inner, 1, 1.max(room - w - 2));
            let x0 = AX + clamp(at + f.apart, 1, 1.max(room - w - 1));
            let x1 = (x0 + w).min(AX + room - 2) + i32::from(f.out);
            let front = leg(ctx, grown, x0, w, 0);
            let mut hind = Mask::new();
            let far = w + l.big;
            hind.block(x1, bottom - 2, far, g - bottom + 2);
            hind.span(g - 1, x1, (x1 + far - 1 + i32::from(f.high)).min(edge));
            for p in ctx.add_pair("leg-fore", "legs", trunk_z, front, o, false, None) {
                ctx.parts[p].ord -= 1000;
            }
            let o = PartOpts { darker: 1, ..o };
            ctx.add_pair("leg-hind", "legs", Z_HIND, hind, o, false, None);
        }
        LegKind::Tentacles => {
            let mut m = Mask::new();
            let count = clamp((room + 1) / 4, 1, 3);
            for k in 0..count {
                let x = AX + 1 + 4 * k;
                let outer = k == count - 1;
                let down = g - bottom - i32::from((k + l.spread) & 1 != 0) - i32::from(outer);
                let mut moves = vec![(Dir::S, 1.max(down + 1))];
                if outer {
                    moves.push((if l.big != 0 { Dir::E } else { Dir::Se }, 1));
                }
                // Each has the genes of four steps, and stays in its own four
                // columns unless it is the outermost.
                let own = walk.later(4 * k as usize);
                let mut range = ground(x);
                if !outer {
                    range.x1 = x + 1;
                } else {
                    range.x1 = edge - 1;
                }
                range.y1 = g - 1;
                let pts: Vec<_> = own
                    .path((x, bottom - 1), &moves, range)
                    .into_iter()
                    .filter(|p| p.1 < g)
                    .collect();
                // A thicker disc reaches a row lower, too low at the ground.
                m.stroke(&pts, |_, i| {
                    3 + i32::from(outer && own.swells(i) && pts[i].1 + 2 <= g)
                });
            }
            for p in ctx.add_pair("tentacle", "legs", trunk_z, m, o, false, None) {
                ctx.parts[p].ord -= 1000;
            }
        }
        LegKind::Wisp => {
            let n = g - bottom;
            let side = if l.side != 0 { 1 } else { -1 };
            let mut hw = 2.max(t.width_at(bottom) - 1);
            let shrink = crate::grid::spread(hw - 1, n, 1);
            let drift = crate::grid::spread(2 + l.big + (n >> 1), n, 1);
            let mut c = AX;
            let mut m = Mask::new();
            for j in 0..=n {
                if j > 0 {
                    let k = j as usize - 1;
                    hw = 1.max(hw - shrink[k]);
                    let by = drift[k] + walk.turn(k);
                    c += side * by.max(0);
                }
                let more = i32::from(j > 0 && j < n && walk.raw(j as usize));
                m.span(bottom + j, c - hw - more, c + hw - 1 + more);
            }
            let p = ctx.add("wisp", "legs", trunk_z, m, o, false);
            ctx.parts[p].ord -= 1000;
        }
        LegKind::Crab => {
            let mut m = Mask::new();
            let ya = bottom - 1;
            let xa = AX + 1.max(t.width_at(ya) - 2);
            let yb = clamp(bottom - 3 - l.big, t.top + 2, bottom);
            let xb = AX + t.width_at(yb) - 1;
            let near = [(Dir::Se, g - ya)];
            let far = [(Dir::E, 1 + (l.spread & 1)), (Dir::Se, g - yb)];
            for (k, (from, moves)) in [((xa, ya), &near[..]), ((xb, yb), &far[..])]
                .into_iter()
                .enumerate()
            {
                let own = walk.later(6 * k).no_longer();
                let mut range = ground(AX + 2);
                range.x1 = edge;
                let pts = own.path(from, moves, range);
                for &(x, y) in &pts {
                    m.put(x, y);
                }
                // Every leg reaches the ground.
                let (x, y) = pts[pts.len() - 1];
                for yy in y..=g {
                    m.put(x, yy);
                }
            }
            let o = PartOpts {
                line_only: true,
                ..o
            };
            ctx.add_pair("leg", "legs", Z_HIND, m, o, false, None);
        }
        LegKind::None => return false,
    }
    true
}

/// A leg `w` cells wide that stands at column `x0`, right-hand side, with
/// its foot. Between the body and the foot it may bend a cell to a side.
fn leg(ctx: &Ctx, grown: &Grown, x0: i32, w: i32, from: usize) -> Mask {
    let g = GY - 1;
    let bottom = ctx.l.bottom;
    let f = &grown.foot;
    let walk = grown.walk(Limb::Leg);
    let edge = AX + 11;
    let mut m = Mask::new();
    m.block(x0, bottom - 1, w, 2);
    let mut x = x0;
    for (k, y) in (bottom + 1..=g).enumerate() {
        let to = x + walk.turn(from + k);
        if to > AX && (to - x0).abs() <= 1 && to + w <= edge {
            x = to;
        }
        m.span(y, x, x + w - 1);
    }
    let heel = x - i32::from(f.heel && x > AX + 1);
    let toe = (x + w - 1 + i32::from(!f.inn) + i32::from(f.toe)).min(edge);
    m.span(g, heel, toe);
    m.span(g - 1, heel, if f.blunt { toe } else { x + w - 1 });
    m
}

/// The cells a leg may walk over: down to the ground, no further inward
/// than column `inner`.
fn ground(inner: i32) -> Room {
    Room {
        x0: inner,
        x1: AX + 10,
        y0: 0,
        y1: GY - 1,
    }
}
