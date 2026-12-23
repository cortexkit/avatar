//! Version 4: the critter version 3 draws, grown from more of its genome.
//!
//! Version 3 picks each part from a list and draws it the same way every
//! time, so its critters repeat. Version 4 keeps every pick version 3 makes,
//! every colour and every mood, and grows the shape of each part from genes
//! of its own ([`genes`] says where they are):
//!
//! - the body's outline moves a cell in or out row by row ([`outline`]);
//! - long ears, horns, arms, legs and tails are walks over cells, each step
//!   with its own turn and thickness ([`walk`]), and short ears are rows of
//!   numbers ([`ears`]);
//! - markings are patches of a map, and the belly, the light and the shade
//!   end where the genome says ([`coat`]);
//! - round the eyes, the face moves by single cells ([`look`]);
//! - a creature may be lopsided ([`lopsided`]).
//!
//! What a version 3 critter has depends on the room its frame leaves as well
//! as on its genes: the fit shortens limbs or leaves them off, and eyes or a
//! nose give way on a small head. Version 4 takes those decisions, and the
//! face itself, from the version 3 critter of the same genome ([`Picks`]), so
//! that growing a part never changes what the creature has.
//!
//! Decoding works out, and keeps in [`Grown`], everything that is the same in
//! every mood: what version 3 settled, how far each row of the outline moves,
//! the steps of every walk, the numbers of the ears, the feet and the wings'
//! edges, the map of the markings, where light and shade end, the changes to
//! the face, the lopsided forms, and how much of all this the creature gives
//! back to fit its frame ([`frame`]). No byte of the regions is read again
//! after that.
//!
//! Which cells all this covers is worked out each time a sprite is built,
//! because it depends on the pose: a mood stretches the body, lifts it, and
//! turns or raises what grows on it, and only then is it known where a walk
//! starts and which cells a bend moves. Two things are settled on the
//! creature at rest and carried into every mood, so that a mood moves a part
//! and never reshapes it: the turns a limb had room for
//! ([`crate::sprite::Ctx::rest`]) and the cells of the markings
//! ([`crate::sprite::Memo::marks0`]).

pub(crate) mod coat;
pub(crate) mod ears;
pub(crate) mod frame;
pub(crate) mod genes;
pub(crate) mod legs;
pub(crate) mod look;
pub(crate) mod lopsided;
pub(crate) mod outline;
#[cfg(test)]
mod tests;
pub(crate) mod walk;

use crate::body::Limb;
use crate::face::Face;
use crate::genes::Genes;
use crate::grid::{Mask, CW};
use crate::sprite::{Layout, Lim, Part};
use coat::{Belly, Edge, Map, Shades};
use ears::Ear;
use frame::Settled;
use genes::Region;
use look::Look;
use lopsided::Lopsided;
use outline::Outline;
use walk::Walk;

/// What version 3's critter settled that depends on room: how much each part
/// gave way to fit the frame, and its body and face at rest.
#[derive(Clone, Debug)]
pub(crate) struct Picks {
    pub(crate) lim: Lim,
    pub(crate) layout: Layout,
    pub(crate) face: Face,
    /// Whether its cheeks and its brows found room.
    pub(crate) cheeks: bool,
    pub(crate) brows: bool,
    /// Whether two small knobs found room between its ears.
    pub(crate) knobs: bool,
    /// A cell of its spots or patches that shows, in the middle of those that
    /// do. On most creatures whose genes ask for some, the face, the belly
    /// and the limbs leave no room, and none shows.
    pub(crate) marks: Option<i32>,
    /// The rows where limbs leave its sides ([`crate::body::roots`]).
    pub(crate) roots: [Option<i32>; 2],
}

/// The decoded genes only version 4 reads.
#[derive(Clone, Debug)]
pub(crate) struct Grown {
    pub(crate) picks: Picks,
    /// How it fits its frame, worked out once the rest is read.
    pub(crate) settled: Option<Settled>,
    pub(crate) outline: Outline,
    pub(crate) lopsided: Option<Lopsided>,
    top: Walk,
    pub(crate) ear: Ear,
    arm: Walk,
    leg: Walk,
    tail: Walk,
    pub(crate) wing: Wing,
    pub(crate) foot: Foot,
    pub(crate) arms: Fitting,
    pub(crate) tails: Fitting,
    pub(crate) map: Map,
    pub(crate) belly: Belly,
    pub(crate) shade: Shades,
    pub(crate) edge: Edge,
    pub(crate) look: Look,
}

impl Grown {
    pub(crate) fn read(bytes: &[u8], picks: Picks, kind: &Genes) -> Grown {
        let region = |at| Region::new(bytes, at);
        Grown {
            settled: None,
            outline: Outline::read(&region(genes::BODY), &picks, kind),
            lopsided: Lopsided::read(&region(genes::LOPSIDED), &picks),
            top: Walk::read(&region(genes::TOP), 0),
            ear: Ear::read(&region(genes::TOP)),
            arm: Walk::read(&region(genes::ARMS), 0),
            leg: Walk::read(&region(genes::LEGS), 0),
            tail: Walk::read(&region(genes::TAIL), 0),
            wing: Wing::read(&region(genes::WINGS)),
            foot: Foot::read(&region(genes::LEGS), Walk::BITS),
            arms: Fitting::read(&region(genes::ARMS), Walk::BITS),
            tails: Fitting::read(&region(genes::TAIL), Walk::BITS),
            map: Map::read(&region(genes::MARKS), kind.pattern.mirror),
            belly: Belly::read(&region(genes::BELLY)),
            shade: Shades::read(&region(genes::SHADE)),
            edge: Edge::read(&region(genes::COAT)),
            look: Look::read(&region(genes::FACE)),
            picks,
        }
    }

    /// The walk of a limb.
    pub(crate) fn walk(&self, limb: Limb) -> &Walk {
        match limb {
            Limb::Top => &self.top,
            Limb::Arm => &self.arm,
            Limb::Leg => &self.leg,
            Limb::Tail => &self.tail,
        }
    }
}

/// How a limb sits on the body and how it ends.
#[derive(Clone, Debug)]
pub(crate) struct Fitting {
    /// How many rows lower the limb leaves the body: -1, 0 or 1.
    pub(crate) low: i32,
    /// Whether the limb is a cell thicker over its first half, and at its
    /// end: a mitten, a paw or a blunt tip.
    pub(crate) stout: bool,
    pub(crate) full: bool,
}

impl Fitting {
    fn read(genes: &Region, at: usize) -> Fitting {
        Fitting {
            low: genes.step(at),
            stout: genes.bit(at + 2),
            full: genes.bit(at + 3),
        }
    }

    /// How many cells thicker the limb is at step `i` of `n` points.
    pub(crate) fn more(&self, i: usize, n: usize) -> i32 {
        i32::from((self.stout && 2 * i < n) || (self.full && i + 1 == n))
    }
}

/// The edges of a wing: for each column from the body outward, how many
/// cells its upper and its lower edge move.
#[derive(Clone, Debug)]
pub(crate) struct Wing {
    pub(crate) upper: [i32; 10],
    pub(crate) lower: [i32; 10],
}

impl Wing {
    fn read(genes: &Region) -> Wing {
        Wing {
            upper: std::array::from_fn(|k| genes.step(4 * k)),
            lower: std::array::from_fn(|k| genes.step(4 * k + 2)),
        }
    }

    /// The right-hand wing `m`, whose columns from `from` on stand clear of
    /// the body, with its own edges. The wing keeps its three rows or more
    /// where its kind has them, and no column stands out alone. When it is
    /// `reaching`, its edges move out and never in.
    pub(crate) fn shape(&self, m: &Mask, from: i32, reaching: bool) -> Mask {
        let Some(b) = m.bounds() else {
            return m.clone();
        };
        let mut out = Mask::new();
        let ends = |x: i32| {
            let on = |y: &i32| m.has(x, *y);
            ((b.y0..=b.y1).find(on), (b.y0..=b.y1).rev().find(on))
        };
        let mut list: Vec<(i32, i32, i32)> = Vec::new();
        for x in b.x0..=b.x1 {
            if let (Some(top), Some(bottom)) = ends(x) {
                let k = (x - from).max(0) as usize;
                let by = |edge: &[i32; 10]| {
                    if x < from {
                        0
                    } else {
                        let by = edge.get(k).copied().unwrap_or(0);
                        if reaching {
                            by.max(0)
                        } else {
                            by
                        }
                    }
                };
                let (mut t, mut e) = (top - by(&self.upper), bottom + by(&self.lower));
                if e - t < (bottom - top).min(2) {
                    (t, e) = (top, bottom);
                }
                list.push((x, t, e));
            }
        }
        for k in 1..list.len().saturating_sub(1) {
            let (a, c) = (list[k - 1], list[k + 1]);
            let l = &mut list[k];
            l.1 = l.1.max(a.1.min(c.1));
            l.2 = l.2.min(a.2.max(c.2));
        }
        // Every column touches the one before it.
        for k in 1..list.len() {
            let (_, t, e) = list[k - 1];
            let l = &mut list[k];
            if l.1 > e {
                l.1 = e;
            } else if l.2 < t {
                l.2 = t;
            }
        }
        for (x, t, e) in list {
            for y in t..=e {
                out.put(x, y);
            }
        }
        out
    }
}

/// The form of a foot, a cell at a time.
#[derive(Clone, Debug)]
pub(crate) struct Foot {
    /// How much further apart (1) or closer (-1) the feet stand.
    pub(crate) apart: i32,
    /// Whether the toe and the heel reach a cell further on the ground.
    pub(crate) toe: bool,
    pub(crate) heel: bool,
    /// Whether the row over the toe reaches as far as the toe.
    pub(crate) blunt: bool,
    /// Whether the instep is a cell wider on the outside, on the inside, and
    /// a row higher.
    pub(crate) out: bool,
    pub(crate) inn: bool,
    pub(crate) high: bool,
}

impl Foot {
    fn read(genes: &Region, at: usize) -> Foot {
        Foot {
            apart: genes.step(at),
            toe: genes.bit(at + 2),
            heel: genes.bit(at + 3),
            blunt: genes.bit(at + 4),
            out: genes.bit(at + 5),
            inn: genes.bit(at + 6),
            high: genes.bit(at + 7),
        }
    }
}

/// Takes away single loose cells and fills the small holes that grown parts
/// enclose where two of them cross: a
/// hole of a cell or two reads as a missing pixel. It is filled with the limb
/// furthest back that touches it, never with one of the lobes of the `body`,
/// which stay their own mirror image.
pub(crate) fn tidy(parts: &mut [Part], body: &[usize]) {
    let mut all = Mask::new();
    for p in parts.iter() {
        all.union(&p.mask);
    }
    // The tip of a frill whose root lies under wool or a grown flank is left
    // as a cell of its own beside the head, touching it at a corner at most.
    let beside = |all: &Mask, c: i32| [-1, 1, -CW, CW].iter().any(|d| all.at(c + d));
    for p in parts.iter_mut().filter(|p| p.group == "frills") {
        for c in p.mask.cells() {
            if !beside(&all, c) {
                p.mask.unput(c % CW, c / CW);
                all.unput(c % CW, c / CW);
            }
        }
    }
    let Some(b) = all.bounds() else {
        return;
    };
    // What is empty outside the creature's box is no hole.
    let within = |c: i32| {
        let (x, y) = (c % CW, c / CW);
        x >= b.x0 && x <= b.x1 && y >= b.y0 && y <= b.y1
    };
    let mut seen = Mask::new();
    for start in (b.y0 * CW..(b.y1 + 1) * CW).filter(|&c| within(c)) {
        if all.at(start) || seen.at(start) {
            continue;
        }
        // The empty cells joined to this one by their sides.
        let mut hole = vec![start];
        seen.set_at(start);
        let mut next = 0;
        let mut open = false;
        while next < hole.len() {
            let c = hole[next];
            next += 1;
            for d in [-1, 1, -CW, CW] {
                let n = c + d;
                if !within(n) {
                    open = true;
                } else if !all.at(n) && !seen.at(n) {
                    seen.set_at(n);
                    hole.push(n);
                }
            }
        }
        if open || hole.len() > LARGEST_HOLE {
            continue;
        }
        let touches = |p: &Part| {
            hole.iter()
                .any(|c| [-1, 1, -CW, CW].iter().any(|d| p.mask.at(c + d)))
        };
        let back = (0..parts.len())
            .filter(|i| !body.contains(i))
            .filter(|&i| !parts[i].line_only && touches(&parts[i]))
            .min_by_key(|&i| (parts[i].z, parts[i].ord));
        if let Some(i) = back {
            for &c in &hole {
                parts[i].mask.set_at(c);
            }
        }
    }
}

/// A larger hole is the gap under an arm, which belongs there.
const LARGEST_HOLE: usize = 2;
