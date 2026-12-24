//! How deep each part of a Pixel critter is: its depth span in every cell
//! of its mask, from the grid and the depth traits. The rules and their
//! constants are those of the private Pixel critters 3D prototype, which
//! tried them out on many genomes; they are all stated below.
//!
//! - **Masses.** The lobe the critter stands on and, on a torso, the head
//!   are row-by-row rounded solids: each row of the mask is a
//!   front-to-back superellipse as wide as the row, its depth at the middle
//!   the trait times the geometric mean of the row's width and the mass's
//!   reference width ([`mass_span`]). A torso's chest recedes under the
//!   chin, its belly bulges by the belly trait and, above legs, its bottom
//!   rows curve under. The head stands far enough forward to be in front of
//!   the body wherever the sprite draws it over the body, plus the
//!   head-forward trait, and its back reaches down to the body.
//! - **Appendages** grow from their host ([`Rule`]): the root sits a share
//!   of the way through the host's depth, each cell moves in depth by the
//!   sweep times its distance from the root along the part, and each cell is
//!   as thick front to back as a round tube of the part's local width times
//!   a flatness. Tails and wings grow out of the host's back and reach
//!   further back along an ease-out curve. Each cell's span reaches its
//!   parent's, so a swept part is a staircase with no cracks.
//! - **Who is in front.** Front parts (arms in front of the body, feet,
//!   legs, tentacles, an antenna's knob) bend forward until they are in
//!   front of the masses wherever the sprite draws them; every other part
//!   is cut back behind the part the sprite draws in each column. A part cut
//!   apart from its host this way reaches back to it.
//! - **The face plane.** Each face host's footprint columns end at one
//!   plane: the host's frontmost voxel front over them ([`face_plane`]).

use avatar_pixel_critters::{Creature, Grid, GridPart, LegKind, PartKind, SideKind, WingKind};

use super::depth::{Depth, Has};
use super::math::{exp, pow, round_up};
use super::voxels::{cell, in_grid, xy, Occupancy, Span, AREA, N, NB4, NB8, ZR};

/// The deepest a mass may be, in voxels.
pub const MASS_CAP: f64 = 14.0;

/// How fast a front part may bend forward along its length, in voxels per
/// cell.
const FRONT_SLOPE: f64 = 0.8;

/// The kinds the sprite sets at the sides of a mass, which widen it as
/// seen from the front and so deepen it.
const SIDE_KINDS: [PartKind; 6] = [
    PartKind::Ear,
    PartKind::Horn,
    PartKind::Tufts,
    PartKind::Frill,
    PartKind::Spines,
    PartKind::Arm,
];

/// What a creature's parts are, as the 3D builder places them.
pub(super) struct Plan<'a> {
    /// The grid the creature is built from.
    pub grid: &'a Grid,
    /// The grid's parts.
    pub parts: &'a [GridPart],
    /// The part each cell of the neutral sprite shows.
    pub owner: Vec<Option<usize>>,
    /// The lobe the critter stands on: the body of one lobe, or the torso.
    pub stand: usize,
    /// The head on a torso; `None` for a body of one lobe.
    pub head: Option<usize>,
    /// The part the face is drawn on.
    pub face_host: usize,
    /// The canvas x, in cells, of the standing lobe's middle.
    pub axis: f64,
    /// The lowest row any part reaches.
    pub floor_row: i32,
    /// Whether each part is a line: an antler or an antenna, which the
    /// sprite draws as lines, or a mask with no two-by-two block.
    pub line: Vec<bool>,
    /// Each part's host in 3D: the part it grows from, as the grid names
    /// it, except that arms, wings and a tail grow from whichever mass the
    /// sprite sets them against.
    pub host: Vec<Option<usize>>,
    /// An arm's flatness over a round tube, by the kind of arm.
    pub arm_flat: f64,
    /// Which parts there are, for the depth traits.
    pub has: Has,
    /// Whether the parts are grown cell by cell, as version 4 draws them:
    /// their widths change from cell to cell, and the critter may be
    /// lopsided.
    pub grown: bool,
}

impl<'a> Plan<'a> {
    pub fn new(creature: &Creature, grid: &'a Grid, grown: bool) -> Self {
        let parts = grid.parts();
        let owner = grid.cells().iter().map(|c| c.owner).collect();
        let stand = parts
            .iter()
            .position(|p| p.host.is_none())
            .expect("a critter stands on one lobe");
        let head = parts.iter().position(|p| p.kind == PartKind::Head);
        let mut x0 = N;
        let mut x1 = -1;
        let mut floor_row = 0;
        for (i, part) in parts.iter().enumerate() {
            for c in (0..AREA).filter(|&c| part.mask[c]) {
                let (x, y) = xy(c);
                floor_row = floor_row.max(y);
                if i == stand {
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                }
            }
        }
        let axis = f64::from(x0 + x1 + 1) / 2.0;
        // A bird's or a crab's legs are lines whatever cells they cover: a
        // grown one may turn into a block behind the body, where nobody sees
        // it, and its fellow may not.
        let thin_legs = grown && matches!(creature.genes.legs.kind, LegKind::Bird | LegKind::Crab);
        let line = parts
            .iter()
            .map(|p| {
                matches!(p.kind, PartKind::Antler | PartKind::Antenna)
                    || thin_legs && p.kind == PartKind::Leg
                    || !(0..N - 1).any(|y| {
                        (0..N - 1).any(|x| {
                            [(0, 0), (1, 0), (0, 1), (1, 1)]
                                .iter()
                                .all(|(dx, dy)| p.mask[cell(x + dx, y + dy)])
                        })
                    })
            })
            .collect();
        let mass_host = |part: &GridPart| -> usize {
            let Some(h) = head else { return stand };
            let (mut on_head, mut on_body) = (0, 0);
            for c in (0..AREA).filter(|&c| part.mask[c]) {
                let (x, y) = xy(c);
                for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let w = if (dx, dy) == (0, 0) { 4 } else { 1 };
                    if !in_grid(x + dx, y + dy) {
                        continue;
                    }
                    let n = cell(x + dx, y + dy);
                    if parts[h].mask[n] {
                        on_head += w;
                    }
                    if parts[stand].mask[n] {
                        on_body += w;
                    }
                }
            }
            if on_head > on_body {
                h
            } else {
                stand
            }
        };
        // A grown tail curls where it likes, often up behind a big head, and
        // still grows from the body it touches.
        let on_stand = |part: &GridPart| {
            let body = &parts[stand].mask;
            part.mask
                .iter()
                .zip(body)
                .any(|(tail, body)| *tail && *body)
        };
        let host = parts
            .iter()
            .map(|p| match p.kind {
                PartKind::Tail if grown && on_stand(p) => Some(stand),
                PartKind::Arm | PartKind::Wing | PartKind::Tail => Some(mass_host(p)),
                _ => p.host,
            })
            .collect();
        let kinds = |ks: &[PartKind]| parts.iter().any(|p| ks.contains(&p.kind));
        let has = Has {
            one_lobe: head.is_none(),
            ears: kinds(&[PartKind::Ear]),
            horns: kinds(&[PartKind::Horn, PartKind::Antler]),
            antennae: kinds(&[PartKind::Antenna]),
            frill: kinds(&[PartKind::Frill]),
            arms: kinds(&[PartKind::Arm]),
            legs: kinds(&[
                PartKind::Foot,
                PartKind::Leg,
                PartKind::ForeLeg,
                PartKind::HindLeg,
            ]),
            tentacles: kinds(&[PartKind::Tentacle]),
            tail: kinds(&[PartKind::Tail]),
            wings: kinds(&[PartKind::Wing]),
            insect_wings: kinds(&[PartKind::Wing])
                && creature.genes.side.wing == Some(WingKind::Insect),
        };
        let arm_flat = match creature.genes.side.kind {
            SideKind::Flipper => 0.5,
            SideKind::Claw => 0.8,
            _ => 0.95,
        };
        Self {
            grid,
            parts,
            owner,
            stand,
            head,
            face_host: grid.face_host(),
            axis,
            floor_row,
            line,
            host,
            arm_flat,
            has,
            grown,
        }
    }

    /// Whether part `i` is a mass: the standing lobe or the head on it.
    pub fn is_mass(&self, i: usize) -> bool {
        i == self.stand || Some(i) == self.head
    }

    /// The rows a mask fills: for each row, its first and last cell.
    fn rows(mask: &[bool]) -> Vec<Option<(i32, i32)>> {
        (0..N)
            .map(|y| {
                let xs: Vec<i32> = (0..N).filter(|&x| mask[cell(x, y)]).collect();
                Some((*xs.first()?, *xs.last()?))
            })
            .collect()
    }

    /// How wide a mass looks from the front, for its depth: 85% of the
    /// widest half of the sprite over the mass's rows, counting the mass and
    /// the parts the sprite sets at the sides of a mass, other than lines.
    /// Halves are measured from the axis, or on a grown critter as half of
    /// each row's whole width: its rows may lie to one side of the axis, and
    /// a row is no wider for that.
    fn visible_half(&self, mass: usize) -> f64 {
        let rows = Self::rows(&self.parts[mass].mask);
        let mut half: f64 = 0.0;
        let mut ends: Vec<Option<(i32, i32)>> = vec![None; N as usize];
        for (i, p) in self.parts.iter().enumerate() {
            if i != mass && (self.line[i] || !SIDE_KINDS.contains(&p.kind)) {
                continue;
            }
            for c in (0..AREA).filter(|&c| p.mask[c]) {
                let (x, y) = xy(c);
                if rows[y as usize].is_some() {
                    half = half.max((f64::from(x) + 0.5 - self.axis).abs() + 0.5);
                    let (a, b) = ends[y as usize].unwrap_or((x, x));
                    ends[y as usize] = Some((a.min(x), b.max(x)));
                }
            }
        }
        if self.grown {
            let wide = |(a, b): (i32, i32)| f64::from(b - a + 1) / 2.0;
            half = ends.into_iter().flatten().map(wide).fold(0.0, f64::max);
        }
        0.85 * half
    }
}

/// How a mass's rows are shaped; see [`mass_span`].
struct MassShape<'a> {
    /// Depth at the middle over the width.
    depth: f64,
    /// The share of the depth in front of the mid-plane.
    share: f64,
    /// The cross-section's exponent.
    round: f64,
    /// The mid-plane's z.
    zc: f64,
    /// Scales of the front and back halves by row.
    front: &'a dyn Fn(i32) -> f64,
    back: &'a dyn Fn(i32) -> f64,
    /// The least half-width a row's depth is worked out from.
    min_e: f64,
    /// The reference half-width.
    ref_half: f64,
    /// Whether the back is rounded to whole voxels apart from the front
    /// ([`mass_span`]).
    apart: bool,
}

/// A mass as a row-by-row rounded solid: each row of `mask` becomes a
/// front-to-back superellipse as wide as the row, whose depth at the middle
/// is the shape's depth times twice the geometric mean of the row's
/// half-width and the reference half-width, split by the share into the
/// halves in front of and behind the mid-plane. A mass whose deepest row
/// would pass [`MASS_CAP`] voxels is scaled down to it.
///
/// A row's thickness and its middle are rounded to whole voxels, so where
/// the one steps and the other does not the back goes out and in again, a
/// groove or a pit in the smooth round, and a belly in front dents the back.
/// With `apart` set, as for a grown critter, whose uneven outline would
/// scatter such pits all over its back, the back is rounded on its own and
/// only ever draws in toward the sides.
fn mass_span(mask: &[bool], o: &MassShape) -> Span {
    let rows = Plan::rows(mask);
    let half = |a: i32, b: i32| f64::from(b - a + 1) / 2.0;
    let emax = rows
        .iter()
        .flatten()
        .map(|&(a, b)| half(a, b))
        .fold(0.0, f64::max);
    let eref = emax.max(o.ref_half).max(o.min_e);
    let row_depth = |e: f64| o.depth * 2.0 * (e.max(o.min_e) * eref).sqrt();
    let mut deepest: f64 = 0.0;
    for (y, row) in rows.iter().enumerate() {
        if let Some((a, b)) = *row {
            let y = y as i32;
            let k = o.share * (o.front)(y) + (1.0 - o.share) * (o.back)(y);
            deepest = deepest.max(row_depth(half(a, b)) * k);
        }
    }
    let scale = if deepest > MASS_CAP {
        MASS_CAP / deepest
    } else {
        1.0
    };
    let mut span = Span::new();
    for (y, row) in rows.iter().enumerate() {
        let Some((a, b)) = *row else { continue };
        let y = y as i32;
        let e = half(a, b);
        let d = row_depth(e) * scale;
        let (kf, kb) = ((o.front)(y), (o.back)(y));
        let middle = f64::from(a + b + 1) / 2.0;
        for x in a..=b {
            let c = cell(x, y);
            if !mask[c] {
                continue;
            }
            let u = (f64::from(x) + 0.5 - middle).abs();
            let s = (u / e).min(1.0);
            let t = d * pow((1.0 - pow(s, o.round)).max(0.0), 1.0 / o.round);
            let (tf, tb) = (t * o.share * kf, t * (1.0 - o.share) * kb);
            let n = (tf + tb - 0.1).ceil().max(1.0);
            let lo = round_up(o.zc + (tf - tb) / 2.0 - (n - 1.0) / 2.0) as i32;
            if o.apart {
                // Voxel z reaches half a voxel to either side of z. The back
                // stands a fifth of a voxel further out than its depth, since
                // the thickness is always rounded up.
                let hi = lo + n as i32 - 1;
                let back = round_up(o.zc - tb + 0.3) as i32;
                span.set(c, back.min(hi), hi);
                continue;
            }
            span.set(c, lo, lo + n as i32 - 1);
        }
    }
    span
}

/// A smooth bump over rows, peaking at row `c` with half-width `h`.
fn bump(y: f64, c: f64, h: f64) -> f64 {
    let t = (y - c) / h;
    exp(-t * t)
}

/// A part that grows out of its host's back and reaches further back: a
/// tail or a wing.
#[derive(Clone, Copy, Debug)]
struct BackRoot {
    /// Where the root sits, from the host's mid-plane (0) to its back (1).
    share: f64,
    /// How many voxels further back than the root the tip goes.
    total: f64,
    /// How many voxels behind the host's back the tip reaches at least.
    min_reach: Option<f64>,
    /// The ease-out curve's exponent.
    curve: f64,
    /// How thin it tapers toward its tip, over its thickness at the root.
    taper: Option<f64>,
    /// A wing's thickness over its inner half, in voxels; its outer half is
    /// one voxel.
    thick: Option<f64>,
}

/// How an appendage grows from its host.
#[derive(Clone, Copy, Debug)]
struct Rule {
    /// The part it grows from.
    host: usize,
    /// Where its root sits in the host's depth, from back (0) to front (1).
    alpha: f64,
    /// Voxels it moves forward per cell from its root.
    sweep: f64,
    /// Its thickness over a round tube's.
    flat: f64,
    /// Whether it comes forward of the masses where the sprite draws it.
    front: bool,
    /// Whether it is a one-cell line, whose cells may join diagonally.
    line: bool,
    /// For a tail or a wing, how it grows out of the host's back.
    back: Option<BackRoot>,
    /// The z of the host's mid-plane.
    host_mid: f64,
    /// Whether the part is grown cell by cell ([`Plan::grown`]).
    grown: bool,
}

/// The depth spans of every part, with the head's mid-plane.
pub(super) struct Placed {
    /// Each part's span, in grid part order.
    pub spans: Vec<Span>,
    /// The head's mid-plane z (0 on one lobe).
    pub head_z: f64,
    /// For each cell of the face footprint, the face host it belongs to.
    pub face_of: Vec<Option<usize>>,
}

/// Places every part of `plan` with the depth traits `depth`.
pub(super) fn place(plan: &Plan, depth: &Depth) -> Placed {
    let parts = plan.parts;
    let mut spans: Vec<Option<Span>> = vec![None; parts.len()];

    // The masses.
    let stand_rows = Plan::rows(&parts[plan.stand].mask);
    let y0 = stand_rows.iter().position(Option::is_some).unwrap_or(0) as i32;
    let y1 = stand_rows.iter().rposition(Option::is_some).unwrap_or(0) as i32;
    let height = f64::from(y1 - y0 + 1);
    let belly = depth.belly;
    let belly_at: Box<dyn Fn(i32) -> f64> = if plan.head.is_none() {
        let footprint = plan.grid.footprint();
        let my = (0..AREA)
            .filter(|&c| footprint[c])
            .map(|c| xy(c).1)
            .max()
            .unwrap_or(y0 + (y1 - y0) / 2);
        let my = f64::from(my);
        let c = (my + 3.0).max(f64::from(y0) + 0.68 * (height - 1.0));
        let h = ((f64::from(y1) - c + 1.0) * 0.8).max(1.6);
        Box::new(move |y| {
            let y = f64::from(y);
            1.0 + belly * bump(y, c, h) * ((y - my - 1.0) / 2.0).clamp(0.0, 1.0)
        })
    } else {
        let c = f64::from(y0) + 0.62 * (height - 1.0);
        let h = (height * 0.36).max(1.6);
        Box::new(move |y| 1.0 + belly * bump(f64::from(y), c, h))
    };
    let chin = plan.head.map_or(-99, |h| {
        Plan::rows(&parts[h].mask)
            .iter()
            .rposition(Option::is_some)
            .unwrap_or(0) as i32
    });
    let under_legs = parts.iter().any(|p| {
        matches!(
            p.kind,
            PartKind::Leg | PartKind::ForeLeg | PartKind::HindLeg
        )
    });
    let shoulder = |y: i32| {
        if y <= chin {
            0.42
        } else if y == chin + 1 {
            0.75
        } else {
            1.0
        }
    };
    let under = |y: i32| match () {
        _ if !under_legs => 1.0,
        _ if y == y1 => 0.5,
        _ if y == y1 - 1 => 0.8,
        _ => 1.0,
    };
    let front = |y: i32| belly_at(y) * shoulder(y) * under(y);
    let back = |y: i32| {
        (if y <= chin { 0.8 } else { 1.0 }) * (if under_legs && y == y1 { 0.7 } else { 1.0 })
    };
    let body = mass_span(
        &parts[plan.stand].mask,
        &MassShape {
            depth: depth.body_depth,
            share: depth.front_share,
            round: depth.body_round,
            zc: 0.0,
            front: &front,
            back: &back,
            min_e: 2.2,
            ref_half: plan.visible_half(plan.stand),
            apart: plan.grown,
        },
    );
    let mut head_z = 0.0;
    if let Some(h) = plan.head {
        let one = |_: i32| 1.0;
        let shape = |zc: f64| MassShape {
            depth: depth.head_depth,
            share: depth.front_share,
            round: depth.head_round,
            zc,
            front: &one,
            back: &one,
            min_e: 0.0,
            ref_half: plan.visible_half(h),
            apart: plan.grown,
        };
        let head0 = mass_span(&parts[h].mask, &shape(0.0));
        let need = (0..AREA)
            .filter(|&c| plan.owner[c] == Some(h) && head0.has(c) && body.has(c))
            .map(|c| body.hi[c] + 1 - head0.hi[c])
            .fold(0, i32::max);
        head_z = f64::from(need) + depth.head_forward;
        let mut head = mass_span(&parts[h].mask, &shape(head_z));
        for c in 0..AREA {
            if head.has(c) && body.has(c) && head.lo[c] > body.hi[c] + 1 {
                head.lo[c] = body.hi[c] + 1;
            }
        }
        spans[h] = Some(head);
    }
    spans[plan.stand] = Some(body);

    // The appendages: those growing from a mass first, then those growing
    // from another part, each group from the back of the sprite forward.
    let mut rules: Vec<Option<Rule>> = (0..parts.len())
        .map(|i| rule_for(plan, depth, i, head_z))
        .collect();
    let mut order: Vec<usize> = (0..parts.len()).filter(|&i| rules[i].is_some()).collect();
    let rank = |i: &usize| {
        let r = rules[*i].expect("a rule");
        (usize::from(!plan.is_mass(r.host)), parts[*i].depth)
    };
    order.sort_by_key(rank);
    for &i in &order {
        let mut rule = rules[i].expect("a rule");
        if spans[rule.host].is_none() {
            rule.host = plan.stand;
            rule.host_mid = 0.0;
            rules[i] = Some(rule);
        }
        let host = spans[rule.host].as_ref().expect("the host is placed");
        let mut span = place_appendage(&parts[i].mask, &rule, host);
        special(
            plan,
            depth,
            i,
            &mut span,
            spans[plan.stand].as_ref().expect("the body"),
        );
        if let Some(head) = plan
            .head
            .filter(|&h| plan.grown && parts[i].kind == PartKind::Tail && h != rule.host)
        {
            pass_behind(&mut span, spans[head].as_ref().expect("the head"));
        }
        spans[i] = Some(span);
    }
    let mut spans: Vec<Span> = spans
        .into_iter()
        .map(|s| s.unwrap_or_else(Span::new))
        .collect();

    // Front parts come forward of the masses and the front parts before
    // them wherever the sprite draws them, bending rather than moving as a
    // whole.
    let mut front_order: Vec<usize> = order
        .iter()
        .copied()
        .filter(|&i| rules[i].is_some_and(|r| r.front))
        .collect();
    front_order.sort_by_key(|&i| parts[i].depth);
    let mut settled: Vec<usize> = std::iter::once(plan.stand).chain(plan.head).collect();
    for &i in &front_order {
        let cells = spans[i].cells();
        let mut need: Vec<(usize, i32)> = Vec::new();
        for &c in &cells {
            if plan.owner[c] != Some(i) {
                continue;
            }
            let n = settled
                .iter()
                .filter(|&&j| spans[j].has(c))
                .map(|&j| spans[j].hi[c] + 1 - spans[i].hi[c])
                .fold(0, i32::max);
            if n > 0 {
                need.push((c, n));
            }
        }
        if !need.is_empty() {
            let span = &mut spans[i];
            let along = |s: &Span, c: usize| s.dist[c].max(0.0);
            let offs: Vec<i32> = cells
                .iter()
                .map(|&c| {
                    let off = need
                        .iter()
                        .map(|&(d, n)| {
                            f64::from(n) - FRONT_SLOPE * (along(span, c) - along(span, d)).abs()
                        })
                        .fold(0.0, f64::max);
                    (off - 1e-6).ceil() as i32
                })
                .collect();
            for (&c, &off) in cells.iter().zip(&offs) {
                if off > 0 {
                    span.lo[c] += off;
                    span.hi[c] += off;
                }
            }
            watertight(span, &cells, rules[i].is_some_and(|r| r.line));
        }
        settled.push(i);
    }

    // Everything else stays behind the part the sprite draws in each
    // column. A wing and a tail where one covers the other keep an empty
    // voxel between them, so they stay separate masses.
    let apart = |k: PartKind| matches!(k, PartKind::Wing | PartKind::Tail);
    for c in 0..AREA {
        let Some(o) = plan.owner[c] else { continue };
        if !spans[o].has(c) {
            continue;
        }
        let (top, bottom) = (spans[o].hi[c], spans[o].lo[c]);
        for j in 0..parts.len() {
            if j == o || !spans[j].has(c) {
                continue;
            }
            if apart(parts[j].kind) && apart(parts[o].kind) && parts[j].kind != parts[o].kind {
                let now = spans[j].hi[c] >= bottom - 1;
                spans[j].limit(c, bottom - 2, now);
            } else {
                let now = spans[j].hi[c] >= top;
                spans[j].limit(c, top - 1, now);
            }
        }
    }

    // Each appendage touches its host or a part already attached.
    let mut attached: Vec<usize> = std::iter::once(plan.stand).chain(plan.head).collect();
    for &i in &order {
        let host = rules[i].expect("a rule").host;
        let mut span = std::mem::replace(&mut spans[i], Span::new());
        if plan.grown {
            reach_host(&mut span, &spans[host]);
        }
        let others: Vec<&Span> = attached.iter().map(|&j| &spans[j]).collect();
        reconnect(&mut span, &spans[host], &others);
        spans[i] = span;
        attached.push(i);
    }

    let face_of = face_plane(plan, &mut spans);
    if plan.grown {
        for &i in &order {
            let rule = rules[i].expect("a rule");
            if rule.back.is_some() {
                let mut span = std::mem::replace(&mut spans[i], Span::new());
                tuck_root(&mut span, &spans[rule.host]);
                spans[i] = span;
            }
            mend(plan, &mut spans, i, rule.line);
        }
    }
    Placed {
        spans,
        head_z,
        face_of,
    }
}

/// The rule part `i` grows by; `None` for a mass.
fn rule_for(plan: &Plan, depth: &Depth, i: usize, head_z: f64) -> Option<Rule> {
    if plan.is_mass(i) {
        return None;
    }
    let part = &plan.parts[i];
    let line = plan.line[i];
    let host = plan.host[i].unwrap_or(plan.stand);
    let mut r = Rule {
        host,
        alpha: 0.5,
        sweep: 0.0,
        flat: 0.9,
        front: false,
        line,
        back: None,
        host_mid: 0.0,
        grown: plan.grown,
    };
    match part.kind {
        PartKind::Ear => {
            r.alpha = depth.ear_root;
            r.sweep = -depth.ear_lean;
            r.flat = depth.ear_thickness;
        }
        PartKind::Horn | PartKind::Antler => {
            r.alpha = if part.side == avatar_pixel_critters::Side::Single {
                0.78
            } else {
                0.55
            };
            r.sweep = depth.horn_lean;
            r.flat = 1.0;
        }
        PartKind::Frill => {
            r.alpha = depth.crown_root;
            r.sweep = -0.3;
            r.flat = 0.45;
        }
        PartKind::Tufts => {
            r.alpha = 0.62;
            r.flat = 0.6;
        }
        PartKind::Spines => {
            r.alpha = 0.4;
            r.sweep = -0.15;
            r.flat = 0.7;
        }
        PartKind::Antenna => {
            r.alpha = depth.crown_root;
            r.sweep = depth.antenna_lean;
        }
        PartKind::AntennaKnob | PartKind::TailTip => {
            r.flat = 1.0;
            r.front = part.kind == PartKind::AntennaKnob;
        }
        PartKind::EyeMount => {
            r.alpha = 0.62;
            r.flat = 1.0;
        }
        PartKind::Arm => {
            let front = part.depth > plan.parts[host].depth;
            r.alpha = if front {
                depth.arm_root
            } else {
                1.0 - depth.arm_root
            };
            r.sweep = if front {
                depth.arm_reach
            } else {
                -depth.arm_reach * 0.5
            };
            r.flat = plan.arm_flat;
            r.front = front;
        }
        PartKind::Foot | PartKind::Leg | PartKind::ForeLeg | PartKind::HindLeg => {
            // A critter on four legs stands under its whole body: with all
            // four in one row across it, it would tip back over them.
            r.alpha = match part.kind {
                PartKind::ForeLeg if plan.grown => depth.leg_root + 0.14,
                PartKind::HindLeg if plan.grown => 0.9 - depth.leg_root,
                _ => depth.leg_root,
            };
            if !line {
                r.flat = 1.0;
                r.front = true;
            }
        }
        PartKind::Tentacle => {
            r.alpha = 0.5;
            r.flat = 0.95;
            r.front = true;
        }
        PartKind::Wing => {
            r.back = Some(BackRoot {
                share: depth.wing_root,
                total: depth.wing_sweep,
                min_reach: None,
                curve: 1.6,
                taper: None,
                thick: Some(depth.wing_thickness),
            });
        }
        PartKind::Tail => {
            r.back = Some(BackRoot {
                share: depth.tail_root,
                total: depth.tail_sweep,
                min_reach: Some(2.0),
                curve: 1.8,
                taper: Some(0.4),
                thick: None,
            });
            r.flat = depth.tail_round;
        }
        PartKind::Wisp | PartKind::Warts => {}
        PartKind::Body | PartKind::Torso | PartKind::Head => return None,
    }
    if Some(r.host) == plan.head {
        r.host_mid = head_z;
    }
    Some(r)
}

/// Distance from point (px, py), in cells, to the nearest cell outside the
/// mask, cells off the grid counting as outside.
fn edge_distance(px: f64, py: f64, in_mask: &dyn Fn(i32, i32) -> bool) -> f64 {
    let (cx, cy) = (px.floor() as i32, py.floor() as i32);
    let mut best = f64::INFINITY;
    for r in 0_i32..=14 {
        if f64::from(r - 1) >= best {
            break;
        }
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                let (x, y) = (cx + dx, cy + dy);
                if in_grid(x, y) && in_mask(x, y) {
                    continue;
                }
                let ex = (f64::from(x) - px).max(0.0).max(px - f64::from(x + 1));
                let ey = (f64::from(y) - py).max(0.0).max(py - f64::from(y + 1));
                best = best.min((ex * ex + ey * ey).sqrt());
            }
        }
    }
    best
}

/// For each cell of a part, its distance in from the part's edge and the
/// radius of the largest disc inside the part that covers it.
fn thickness_field(cells: &[usize], mask: &[bool]) -> (Vec<f64>, Vec<f64>) {
    let in_mask = |x: i32, y: i32| mask[cell(x, y)];
    let mut d = vec![0.0; AREA];
    let mut samples: Vec<(f64, f64, f64)> = Vec::new();
    for &i in cells {
        let (x, y) = xy(i);
        let (fx, fy) = (f64::from(x), f64::from(y));
        let dc = edge_distance(fx + 0.5, fy + 0.5, &in_mask);
        d[i] = dc;
        samples.push((fx + 0.5, fy + 0.5, dc));
        let right = in_grid(x + 1, y) && mask[cell(x + 1, y)];
        let down = in_grid(x, y + 1) && mask[cell(x, y + 1)];
        if right {
            samples.push((
                fx + 1.0,
                fy + 0.5,
                edge_distance(fx + 1.0, fy + 0.5, &in_mask),
            ));
        }
        if down {
            samples.push((
                fx + 0.5,
                fy + 1.0,
                edge_distance(fx + 0.5, fy + 1.0, &in_mask),
            ));
        }
        if right && down && mask[cell(x + 1, y + 1)] {
            samples.push((
                fx + 1.0,
                fy + 1.0,
                edge_distance(fx + 1.0, fy + 1.0, &in_mask),
            ));
        }
    }
    let mut radius = vec![0.0; AREA];
    for &i in cells {
        let (x, y) = xy(i);
        let (cx, cy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
        let mut r = d[i];
        for &(sx, sy, sd) in &samples {
            let (ex, ey) = (sx - cx, sy - cy);
            if sd > r && (ex * ex + ey * ey).sqrt() < sd - 1e-9 {
                r = sd;
            }
        }
        radius[i] = r;
    }
    (d, radius)
}

/// Voxels across a round cross-section at a cell `d` in from the edge of a
/// part whose local radius is `r`, times the flatness.
fn voxels_across(d: f64, r: f64, flat: f64) -> i32 {
    let half = (r * r - (r - d) * (r - d)).max(0.0).sqrt();
    round_up(2.0 * half * flat).max(1.0) as i32
}

/// `n` voxels centred as near `zc` as whole voxels allow.
fn span_around(zc: f64, n: i32) -> (i32, i32) {
    let lo = round_up(zc - f64::from(n - 1) / 2.0) as i32;
    (lo, lo + n - 1)
}

/// Places one appendage of `mask` by `r` on `host`'s span.
fn place_appendage(mask: &[bool], r: &Rule, host: &Span) -> Span {
    let cells: Vec<usize> = (0..AREA).filter(|&c| mask[c]).collect();
    let mut span = Span::new();
    if cells.is_empty() {
        return span;
    }
    let z_at = |i: usize| {
        let (lo, hi) = (f64::from(host.lo[i]), f64::from(host.hi[i]));
        lo + (hi - lo) * r.alpha
    };
    // The roots: the part's cells inside its host, or else next to it.
    let mut root_z: Vec<Option<f64>> = vec![None; AREA];
    for &i in &cells {
        if host.has(i) {
            root_z[i] = Some(z_at(i));
        }
    }
    if !cells.iter().any(|&i| root_z[i].is_some()) {
        for &i in &cells {
            let (x, y) = xy(i);
            let zs: Vec<f64> = NB8
                .iter()
                .filter(|(dx, dy)| in_grid(x + dx, y + dy) && host.has(cell(x + dx, y + dy)))
                .map(|(dx, dy)| z_at(cell(x + dx, y + dy)))
                .collect();
            if !zs.is_empty() {
                root_z[i] = Some(zs.iter().sum::<f64>() / zs.len() as f64);
            }
        }
    }
    let neighbours = |i: usize| -> Vec<(usize, f64)> {
        let (x, y) = xy(i);
        NB8.iter()
            .filter(|(dx, dy)| in_grid(x + dx, y + dy) && mask[cell(x + dx, y + dy)])
            .map(|&(dx, dy)| {
                let w = if dx != 0 && dy != 0 {
                    std::f64::consts::SQRT_2
                } else {
                    1.0
                };
                (cell(x + dx, y + dy), w)
            })
            .collect()
    };
    let back_on = |rows: &[i32]| -> f64 {
        let mut m = f64::INFINITY;
        for &y in rows {
            for x in 0..N {
                if host.has(cell(x, y)) {
                    m = m.min(f64::from(host.lo[cell(x, y)]));
                }
            }
        }
        m
    };
    let back_root_z = |at: &[usize], b: &BackRoot| -> f64 {
        let mut rows: Vec<i32> = at.iter().map(|&i| xy(i).1).collect();
        rows.sort_unstable();
        rows.dedup();
        let back = back_on(&rows);
        if back.is_finite() {
            r.host_mid + (back - r.host_mid) * b.share
        } else {
            r.host_mid
        }
    };
    let dist = &mut span.dist;
    let mut comp: Vec<i32> = vec![-1; AREA];
    let mut comp_z: Vec<f64> = Vec::new();
    let mut seen = vec![false; AREA];
    for &s in &cells {
        if seen[s] {
            continue;
        }
        let mut members = vec![s];
        seen[s] = true;
        let mut k = 0;
        while k < members.len() {
            for (n, _) in neighbours(members[k]) {
                if !seen[n] {
                    seen[n] = true;
                    members.push(n);
                }
            }
            k += 1;
        }
        let mut roots: Vec<usize> = members
            .iter()
            .copied()
            .filter(|&i| root_z[i].is_some())
            .collect();
        let z = if !roots.is_empty() {
            match &r.back {
                Some(b) => back_root_z(&roots, b),
                None => {
                    roots.iter().map(|&i| root_z[i].unwrap_or(0.0)).sum::<f64>()
                        / roots.len() as f64
                }
            }
        } else {
            let mut best: Option<(f64, usize, usize)> = None;
            for &i in &members {
                let (x, y) = xy(i);
                for h in (0..AREA).filter(|&h| host.has(h)) {
                    let (hx, hy) = xy(h);
                    let (ex, ey) = (f64::from(x - hx), f64::from(y - hy));
                    let dd = (ex * ex + ey * ey).sqrt();
                    if best.is_none_or(|(b, _, _)| dd < b) {
                        best = Some((dd, i, h));
                    }
                }
            }
            match best {
                None => {
                    roots = vec![members[0]];
                    0.0
                }
                Some((_, i, h)) => {
                    roots = vec![i];
                    match &r.back {
                        Some(b) => back_root_z(&[h], b),
                        None => z_at(h),
                    }
                }
            }
        };
        comp_z.push(z);
        let c = (comp_z.len() - 1) as i32;
        // Distances along the part from its roots, eight-connected, with
        // diagonal steps √2 long.
        let mut open: Vec<usize> = Vec::new();
        for &root in &roots {
            dist[root] = 0.0;
            comp[root] = c;
            open.push(root);
        }
        while !open.is_empty() {
            let mut k = 0;
            for j in 1..open.len() {
                if dist[open[j]] < dist[open[k]] {
                    k = j;
                }
            }
            let i = open.remove(k);
            for (n, w) in neighbours(i) {
                if dist[n] >= 0.0 && dist[n] <= dist[i] + w {
                    continue;
                }
                dist[n] = dist[i] + w;
                comp[n] = c;
                open.push(n);
            }
        }
    }
    let mut far = vec![0.0_f64; comp_z.len()];
    for &i in &cells {
        let k = comp[i] as usize;
        far[k] = far[k].max(span.dist[i]);
    }
    let progress = |i: usize| {
        let k = comp[i] as usize;
        if far[k] > 0.0 {
            span.dist[i] / far[k]
        } else {
            0.0
        }
    };
    // A tail sweeps at least far enough for its tip to end `min_reach`
    // voxels behind the deepest back over the rows it spans.
    let mut sweep_of: Vec<f64> = vec![r.back.map_or(0.0, |b| b.total); comp_z.len()];
    if let Some(BackRoot {
        min_reach: Some(reach),
        total,
        ..
    }) = r.back
    {
        let host_rows: Vec<i32> = (0..N)
            .filter(|&y| (0..N).any(|x| host.has(cell(x, y))))
            .collect();
        if !host_rows.is_empty() {
            let nearest = |y: i32| {
                host_rows.iter().copied().fold(host_rows[0], |b, h| {
                    if (h - y).abs() < (b - y).abs() {
                        h
                    } else {
                        b
                    }
                })
            };
            for (k, z) in comp_z.iter().enumerate() {
                let mut rows: Vec<i32> = cells
                    .iter()
                    .filter(|&&i| comp[i] as usize == k)
                    .map(|&i| nearest(xy(i).1))
                    .collect();
                rows.sort_unstable();
                rows.dedup();
                let back = back_on(&rows);
                if back.is_finite() {
                    sweep_of[k] = total.max(z - back + reach);
                }
            }
        }
    }
    let (d, radius) = thickness_field(&cells, mask);
    let mut across = vec![0; AREA];
    for &i in &cells {
        across[i] = voxels_across(d[i], radius[i], r.flat);
    }
    if r.grown {
        // Where a grown part is a cell wider for a step, one cell of it can
        // be thicker than all round it, which stands out as a wart. It takes
        // the thickness of the thickest cell beside it.
        let all = across.clone();
        for &i in &cells {
            let (x, y) = xy(i);
            let beside = NB4
                .iter()
                .filter(|(dx, dy)| in_grid(x + dx, y + dy))
                .map(|(dx, dy)| all[cell(x + dx, y + dy)])
                .max()
                .unwrap_or(0);
            if beside > 0 {
                across[i] = all[i].min(beside);
            }
        }
    }
    let mut root_n = vec![1; comp_z.len()];
    if r.back.is_some_and(|b| b.taper.is_some()) {
        for &i in &cells {
            if progress(i) <= 0.25 {
                let k = comp[i] as usize;
                root_n[k] = root_n[k].max(across[i]);
            }
        }
    }
    let mut placed: Vec<(usize, i32, i32)> = Vec::with_capacity(cells.len());
    for &i in &cells {
        let t = progress(i);
        let k = comp[i] as usize;
        let along = span.dist[i];
        let zc = match &r.back {
            Some(b) => {
                let sweep = -sweep_of[k] * (1.0 - pow(1.0 - t, b.curve));
                comp_z[k] + sweep.max(-along)
            }
            None => comp_z[k] + r.sweep * along,
        };
        let mut n = across[i];
        if let Some(BackRoot {
            taper: Some(taper), ..
        }) = r.back
        {
            let tapered = round_up(f64::from(root_n[k]) * (1.0 - (1.0 - taper) * t)).max(1.0);
            n = n.min(tapered as i32);
        }
        if let Some(BackRoot {
            thick: Some(thick), ..
        }) = r.back
        {
            n = if t < 0.5 { thick as i32 } else { 1 };
        }
        let (lo, hi) = span_around(zc, n);
        placed.push((i, lo, hi));
    }
    for (i, lo, hi) in placed {
        span.set(i, lo, hi);
    }
    watertight(&mut span, &cells, r.line);
    // A part rooted on the back reaches forward in its root columns to the
    // host's back surface, so it grows out of the host.
    if r.back.is_some() {
        for &i in &cells {
            if root_z[i].is_some() && host.has(i) && span.has(i) && span.hi[i] < host.lo[i] - 1 {
                span.hi[i] = host.lo[i] - 1;
            }
        }
    }
    span
}

/// The cells of `cells` that have a parent, from the root outward, each with
/// its parent: the neighbour nearest the root, a four-connected one first,
/// and a diagonal one for a line or where there is no other.
fn parents(span: &Span, cells: &[usize], line: bool) -> Vec<(usize, usize)> {
    let mut order = cells.to_vec();
    order.sort_by(|a, b| span.dist[*a].total_cmp(&span.dist[*b]));
    order.retain(|&i| span.dist[i] > 0.0);
    let parent_in = |set: &[(i32, i32)], i: usize| {
        let (x, y) = xy(i);
        let mut par: Option<usize> = None;
        for (dx, dy) in set {
            let (nx, ny) = (x + dx, y + dy);
            if !in_grid(nx, ny) {
                continue;
            }
            let n = cell(nx, ny);
            if !span.has(n) || span.dist[n] < 0.0 || span.dist[n] >= span.dist[i] {
                continue;
            }
            if par.is_none_or(|p| span.dist[n] < span.dist[p]) {
                par = Some(n);
            }
        }
        par
    };
    order
        .into_iter()
        .filter_map(|i| {
            let par = if line {
                parent_in(&NB8, i)
            } else {
                parent_in(&NB4, i).or_else(|| parent_in(&NB8, i))
            };
            Some((i, par?))
        })
        .collect()
}

/// Moves the cells of a tail that lie over `head` back until they clear it,
/// so that a tail curling up from the body goes round the head and not
/// through it.
fn pass_behind(span: &mut Span, head: &Span) {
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

/// Makes each cell's span reach its parent's ([`parents`]), so neighbouring
/// cells share a face.
fn watertight(span: &mut Span, cells: &[usize], line: bool) {
    for (i, par) in parents(span, cells, line) {
        if span.lo[i] > span.hi[par] {
            span.lo[i] = span.hi[par];
        }
        if span.hi[i] < span.lo[par] {
            span.hi[i] = span.lo[par];
        }
    }
}

/// How far, in cells along the part, the root of a tail or a wing shows on
/// its host's back.
const ROOT_SHOWN: i32 = 2;

/// Keeps the root of a tail or a wing inside its host but for the cells near
/// where the part leaves the host's outline. A grown part's cells behind
/// its host are as uneven as the rest of it, though the sprite never shows
/// them, and where they reach just past the host's back they litter it with
/// loose bumps. A part no cell of which leaves the outline is left as it is.
fn tuck_root(span: &mut Span, host: &Span) {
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
fn reach_host(span: &mut Span, host: &Span) {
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
fn mend(plan: &Plan, spans: &mut [Span], i: usize, line: bool) {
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

/// Feet, legs and tentacles, whose depth follows their anatomy: soles that
/// reach forward on the floor row, and tentacles in a ring under the body.
fn special(plan: &Plan, depth: &Depth, i: usize, span: &mut Span, body: &Span) {
    let part = &plan.parts[i];
    let toe = round_up(depth.foot_length) as i32;
    let floor = plan.floor_row;
    let body_rows = Plan::rows(&plan.parts[plan.stand].mask);
    let body_y1 = body_rows.iter().rposition(Option::is_some).unwrap_or(0) as i32;
    let cells = span.cells();
    match part.kind {
        PartKind::Foot => {
            for c in cells {
                let y = xy(c).1;
                if y == floor {
                    span.hi[c] += toe;
                    span.lo[c] -= 1;
                } else if y > body_y1 - 1 {
                    span.hi[c] += round_up(f64::from(toe) / 2.0) as i32;
                }
            }
        }
        PartKind::Leg | PartKind::ForeLeg | PartKind::HindLeg if !plan.line[i] => {
            for c in cells {
                let y = xy(c).1;
                if y == floor {
                    span.hi[c] += toe + 1;
                    span.lo[c] -= 1;
                } else if y == floor - 1 {
                    span.hi[c] += round_up(f64::from(toe) / 2.0) as i32 + 1;
                }
            }
        }
        PartKind::Leg | PartKind::ForeLeg | PartKind::HindLeg => {
            // A line leg ends in a toe pointing forward under its last
            // cell.
            for c in cells {
                let (x, y) = xy(c);
                if y == floor && y > 0 && part.mask[cell(x, y - 1)] {
                    span.hi[c] += toe + 1;
                    span.lo[c] -= 1;
                }
            }
        }
        PartKind::Tentacle => {
            // A ring under the body: the inner ones in front, the outer ones
            // at its sides, as far forward as the leg-root trait puts it.
            let (a, b) = body_rows[body_y1 as usize].unwrap_or((0, 0));
            let u_max = f64::from(b - a + 1) / 2.0 + 0.8;
            // The middle of the ring: the axis, or on a grown critter the
            // middle of the row the tentacles hang from.
            let middle = if plan.grown {
                f64::from(a + b + 1) / 2.0
            } else {
                plan.axis
            };
            let axis_cell = cell((middle.floor() as i32).clamp(0, N - 1), body_y1);
            let df = if body.has(axis_cell) {
                f64::from(body.hi[axis_cell])
            } else {
                3.0
            };
            for &c in &cells {
                let u = (f64::from(xy(c).0) + 0.5 - middle) / u_max;
                let f = (1.0 - u * u).max(0.0).sqrt();
                let zc = f * df * (depth.leg_root + 0.12);
                let n = (span.hi[c] - span.lo[c] + 1).min(3);
                let (lo, hi) = span_around(zc, n);
                span.set(c, lo, hi);
            }
            watertight(span, &cells, false);
        }
        _ => {}
    }
}

/// Whether `span` at cell `c` touches `host` at cell `h`: by a face in the
/// same column, or by a side face from the next column.
fn touches(span: &Span, host: &Span, c: usize, h: usize) -> bool {
    if !host.has(h) {
        return false;
    }
    if h == c {
        span.lo[c] <= host.hi[h] + 1 && span.hi[c] >= host.lo[h] - 1
    } else {
        span.lo[c] <= host.hi[h] && span.hi[c] >= host.lo[h]
    }
}

/// An appendage cut back where it is hidden can lose touch with its host:
/// if none of its cells touches the host or a part already attached, the
/// cell nearest the host reaches back (or forward, up to its limit) until
/// it does.
fn reconnect(span: &mut Span, host: &Span, others: &[&Span]) {
    let cells = span.cells();
    for s in std::iter::once(host).chain(others.iter().copied()) {
        for &c in &cells {
            let (x, y) = xy(c);
            if touches(span, s, c, c)
                || NB4.iter().any(|(dx, dy)| {
                    in_grid(x + dx, y + dy) && touches(span, s, c, cell(x + dx, y + dy))
                })
            {
                return;
            }
        }
    }
    let mut best: Option<(i32, usize, usize, bool, i32)> = None;
    for &c in &cells {
        let (x, y) = xy(c);
        for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            if !in_grid(x + dx, y + dy) {
                continue;
            }
            let h = cell(x + dx, y + dy);
            if !host.has(h) {
                continue;
            }
            let same = i32::from(h == c);
            let behind = host.lo[h] - span.hi[c] - same;
            let front = span.lo[c] - host.hi[h] - same;
            if behind > 0 && span.cap[c] < host.lo[h] - same {
                continue;
            }
            let gap = behind.max(front).max(0);
            if best.is_none_or(|b| gap < b.0) {
                best = Some((gap, c, h, front > 0, same));
            }
        }
    }
    if let Some((_, c, h, front, same)) = best {
        if front {
            span.lo[c] = host.hi[h] + same;
        } else {
            span.hi[c] = (host.lo[h] - same).min(span.cap[c]);
        }
    }
}

/// Gives each footprint cell its face host (its owner when that is a face
/// host, else the eye mount whose mask holds it, else the part the face is
/// drawn on) and makes each face host's footprint columns end at one plane,
/// the host's frontmost front over them, cutting back whatever else
/// reaches it there.
fn face_plane(plan: &Plan, spans: &mut [Span]) -> Vec<Option<usize>> {
    let hosts = plan.grid.face_hosts();
    let footprint = plan.grid.footprint();
    let face_of: Vec<Option<usize>> = (0..AREA)
        .map(|c| {
            if !footprint[c] {
                return None;
            }
            if let Some(o) = plan.owner[c].filter(|o| hosts.contains(o)) {
                return Some(o);
            }
            Some(
                hosts
                    .iter()
                    .copied()
                    .find(|&h| plan.parts[h].kind == PartKind::EyeMount && plan.parts[h].mask[c])
                    .unwrap_or(plan.face_host),
            )
        })
        .collect();
    for &f in &hosts {
        let cells: Vec<usize> = (0..AREA)
            .filter(|&c| face_of[c] == Some(f) && spans[f].has(c))
            .collect();
        let Some(plane) = cells.iter().map(|&c| spans[f].hi[c]).max() else {
            continue;
        };
        if plan.grown {
            for c in plate(plan, f, &cells) {
                spans[f].hi[c] = spans[f].hi[c].max(plane);
            }
        }
        for &c in &cells {
            spans[f].hi[c] = plane;
            for (j, span) in spans.iter_mut().enumerate() {
                if j != f && span.has(c) {
                    let now = span.hi[c] >= plane;
                    span.limit(c, plane - 1, now);
                }
            }
        }
    }
    face_of
}

/// The cells of face host `f` that lie between two of its footprint cells
/// `footprint`, in their row or in their column, and show the host. They
/// come level with the footprint, so that the face lies on one flat plate:
/// the rows of a grown head differ in width and so in depth, and where the
/// face between the eyes lay a voxel deeper the eyes would stand out as
/// boxes.
fn plate(plan: &Plan, f: usize, footprint: &[usize]) -> Vec<usize> {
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

/// The voxels of every part, back parts first, so the part the sprite
/// draws in each column ends frontmost there.
pub(super) fn rasterize(plan: &Plan, spans: &[Span]) -> Occupancy {
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by_key(|&i| plan.parts[i].depth);
    let mut occ = Occupancy::new();
    for i in order {
        let span = &spans[i];
        for c in span.cells() {
            let (x, y) = xy(c);
            for z in span.lo[c].max(-ZR)..=span.hi[c].min(ZR - 1) {
                occ.set([x, y, z], Some(i));
            }
        }
    }
    occ
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A round cross-section is as many voxels across as its chord, and a
    /// span of n voxels sits centred on its middle.
    #[test]
    fn cross_sections_and_spans() {
        assert_eq!(voxels_across(1.0, 1.0, 1.0), 2);
        assert_eq!(voxels_across(0.5, 2.0, 1.0), 3);
        assert_eq!(span_around(0.0, 3), (-1, 1));
        assert_eq!(span_around(0.5, 2), (0, 1));
    }
}
