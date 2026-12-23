//! What a grown body wears inside its outline: its markings, the edge of its
//! belly, and where light and shade end on it. Version 3 draws the same two
//! by two spots, the same ovals and the same crescents on every creature.
//!
//! In a sprite a single cell of another tone reads as a dead pixel, so
//! nothing here decides one cell alone: markings are patches of a map in
//! which every block goes with the majority round it, and the edges of light
//! and shade move two rows at a time.

use super::genes::Region;
use super::outline::settle;
use crate::body::Limb;
use crate::genes::{Marks, PatternGenes};
use crate::grid::{Mask, AX, CELLS, CH, CW};
use crate::palette::{BELLY, MARK};
use crate::sprite::{Layout, LobeId, Marking};

/// Blocks across half the body and down the whole of it.
const ACROSS: usize = 6;
const DOWN: usize = 8;

/// What a creature's markings are.
pub(crate) struct Kind {
    /// The ramp they are painted from, or `None` for darker places in the
    /// coat.
    ramp: Option<u8>,
    /// How much of the map they take at first: spots are where it wants a
    /// marking most, patches spread further. Where that finds no room, less
    /// will do.
    first: i32,
    /// How many there are at most.
    most: usize,
    /// Whether the left half mirrors the right one.
    mirror: bool,
}

impl Kind {
    /// The kind the genes `genes` ask for: `spots` or patches, or the darker
    /// places of a `mottled` coat.
    pub(crate) fn of(genes: &PatternGenes, spots: bool, mottled: bool) -> Kind {
        let ramp = match genes.marks {
            _ if mottled => None,
            Marks::PaleSpots => Some(BELLY),
            _ => Some(MARK),
        };
        Kind {
            ramp,
            first: if spots { 5 } else { 4 },
            most: match genes.marks {
                Marks::OnePatch if !mottled => 1,
                _ if spots => 2 + genes.count as usize,
                _ => 3,
            },
            mirror: genes.mirror && spots,
        }
    }
}

/// The map the markings are cut from, for the right and the left half.
#[derive(Clone, Debug)]
pub(crate) struct Map {
    /// How far each block and the blocks round it want a marking, 0 to 6: a
    /// block counts double and each neighbour once.
    want: [[[i32; ACROSS]; DOWN]; 2],
    /// The side a mirrored map shows on where it may show on one only.
    side: usize,
}

impl Map {
    pub(crate) fn read(genes: &Region, mirror: bool) -> Map {
        let bit = |side: usize, j: usize, i: usize| {
            let half = if mirror { 0 } else { side };
            i32::from(genes.bit((half * DOWN + j) * ACROSS + i))
        };
        let want = std::array::from_fn(|side| {
            std::array::from_fn(|j| {
                std::array::from_fn(|i| {
                    // Past an edge the block itself stands in for its
                    // neighbour; past the axis lies the other half.
                    let inner = if i > 0 {
                        bit(side, j, i - 1)
                    } else {
                        bit(1 - side, j, 0)
                    };
                    2 * bit(side, j, i)
                        + inner
                        + bit(side, j, (i + 1).min(ACROSS - 1))
                        + bit(side, j.saturating_sub(1), i)
                        + bit(side, (j + 1).min(DOWN - 1), i)
                })
            })
        });
        Map {
            want,
            side: usize::from(genes.bit(2 * ACROSS * DOWN)),
        }
    }

    /// The markings of the creature whose lobes are `l`: whole patches of
    /// the map on the cells that `free` leaves for them, up to as many as
    /// the kind has, largest first; `seen` says which of them show. Cells
    /// down to row `brow` take one only where it wraps round the edge of the
    /// head, further out than `reach` columns: on the forehead a marking is a
    /// sticker or a gem. Down to row `mouth` a mirrored pair would be a second
    /// pair of eyes, and one side goes without. Empty when no patch finds
    /// room.
    pub(crate) fn markings(
        &self,
        kind: &Kind,
        l: &Layout,
        rows: [i32; 2],
        reach: i32,
        free: impl Fn(i32) -> bool,
        seen: impl Fn(i32) -> bool,
    ) -> Vec<Marking> {
        let [brow, mouth] = rows;
        let (top, base) = (l.head.top, l.trunk_bottom());
        let wide = (top..=base).map(|y| l.widest_at(y)).max().unwrap_or(1);
        // How much of a patch shows: its cells inside the outline that no
        // limb lies over, as far as they make two by two blocks.
        let shown = |p: &Vec<i32>| {
            let mut m = Mask::new();
            for &c in p.iter().filter(|&&c| seen(c)) {
                m.set_at(c);
            }
            patches(&m).iter().map(Vec::len).max().unwrap_or(0)
        };
        // Large patches are looked for first, down to blocks that hardly want
        // a marking, and spots of four cells only where there is no room for
        // a larger one.
        let tries = [6, 4]
            .into_iter()
            .flat_map(|cells| (0..=kind.first).rev().map(move |least| (cells, least)));
        for (cells, least) in tries {
            let mut on = Mask::new();
            for y in top..=base {
                let j = (y - top) as usize * DOWN / (base - top + 1) as usize;
                for x in AX - wide..AX + wide {
                    let (side, out) = if x >= AX {
                        (0, x - AX)
                    } else {
                        (1, AX - 1 - x)
                    };
                    let i = out as usize * ACROSS / wide as usize;
                    let alone = kind.mirror && y < mouth && side != self.side;
                    let c = y * CW + x;
                    // On the axis one alone is a button, and one across it a
                    // band or an apron.
                    if out >= 1
                        && self.want[side][j][i] >= least
                        && !alone
                        && (y > brow || out >= reach)
                        && free(c)
                    {
                        on.put(x, y);
                    }
                }
            }
            let mut list = patches(&on);
            list.retain(|p| {
                let high = p.iter().any(|c| c / CW <= brow);
                let wraps = p.iter().any(|&c| !free(c - 1) || !free(c + 1));
                let shown = shown(p);
                shown >= if high { 6 } else { cells } && (!high || wraps)
            });
            list.sort_by_key(|p| std::cmp::Reverse(shown(p)));
            list.truncate(kind.most);
            if !list.is_empty() {
                return list
                    .iter()
                    .map(|p| marking(&rounded(p), kind.ramp, l))
                    .collect();
            }
        }
        Vec::new()
    }
}

/// A small patch as near cell `to` as one of `places` leaves room for, the
/// first of them that leaves any: for a creature none of whose markings show,
/// but which has one at that cell in version 3 and must keep one.
pub(crate) fn nearest(
    kind: &Kind,
    l: &Layout,
    to: i32,
    places: &[&dyn Fn(i32) -> bool],
) -> Option<Marking> {
    let far = |c: i32| (c % CW - to % CW).pow(2) + (c / CW - to / CW).pow(2);
    for place in places {
        for (w, h) in [(3, 2), (2, 3), (2, 2)] {
            let cells = |at: i32| (0..w * h).map(move |k| at + k / w * CW + k % w);
            let at = (CW + 1..(CH - 4) * CW)
                .filter(|&at| cells(at).all(place))
                .min_by_key(|&at| cells(at).map(far).sum::<i32>());
            if let Some(at) = at {
                return Some(marking(&cells(at).collect::<Vec<_>>(), kind.ramp, l));
            }
        }
    }
    None
}

/// The patches of a mask: its cells that lie in a two by two block of it, in
/// groups that touch along their sides.
fn patches(m: &Mask) -> Vec<Vec<i32>> {
    let mut left = Mask::new();
    for y in 0..CH - 1 {
        for x in 0..CW - 1 {
            if m.has(x, y) && m.has(x + 1, y) && m.has(x, y + 1) && m.has(x + 1, y + 1) {
                left.block(x, y, 2, 2);
            }
        }
    }
    let mut out = Vec::new();
    for start in 0..CELLS as i32 {
        if !left.at(start) {
            continue;
        }
        let mut list = vec![start];
        left.unput(start % CW, start / CW);
        let mut next = 0;
        while next < list.len() {
            let c = list[next];
            next += 1;
            for d in [-1, 1, -CW, CW] {
                if left.at(c + d) {
                    left.unput((c + d) % CW, (c + d) / CW);
                    list.push(c + d);
                }
            }
        }
        out.push(list);
    }
    out
}

/// A patch without the cells at its corners, where it is large enough to
/// have any: a square one is a panel, not a coat.
fn rounded(p: &[i32]) -> Vec<i32> {
    let on = |c: i32| p.contains(&c);
    let corner = |c: i32| {
        let across = [on(c - 1), on(c + 1)];
        let along = [on(c - CW), on(c + CW)];
        across != [true, true] && along != [true, true]
    };
    let left: Vec<i32> = p.iter().copied().filter(|&c| !corner(c)).collect();
    if left.len() >= 6 {
        left
    } else {
        p.to_vec()
    }
}

/// A patch as the moods carry it: by where it lies on its lobe.
fn marking(cells: &[i32], ramp: Option<u8>, l: &Layout) -> Marking {
    let first = cells[0] / CW;
    let (lobe, bottom) = match &l.torso {
        Some(t) if first > l.head.bottom => (LobeId::Torso, t.bottom),
        _ => (LobeId::Head, l.head.bottom),
    };
    Marking {
        lobe,
        ramp,
        cells: cells
            .iter()
            .map(|&c| (c % CW - AX, c / CW - bottom))
            .collect(),
    }
}

/// The edge of a belly, row by row.
#[derive(Clone, Debug)]
pub(crate) struct Belly {
    /// A row more at the top, one less, or neither, and a column at each
    /// side.
    tall: i32,
    wide: i32,
    /// Whether the first and the last row are a cell narrower at each side.
    ends: [bool; 2],
    /// How far each row moves out, from the top down.
    out: [i32; 10],
}

impl Belly {
    pub(crate) fn read(genes: &Region) -> Belly {
        Belly {
            tall: genes.step(0),
            wide: genes.step(2),
            ends: [genes.bit(4), genes.bit(5)],
            out: std::array::from_fn(|k| genes.step(6 + 2 * k)),
        }
    }

    /// The belly `m`, an oval on the axis, with its own edge, no more than
    /// `most` cells to a side. `higher` says whether it may take a row more.
    pub(crate) fn shape(&self, m: &Mask, most: i32, higher: bool) -> Mask {
        let Some(b) = m.bounds() else {
            return m.clone();
        };
        let mut kind: Vec<i32> = (b.y0..=b.y1)
            .map(|y| (AX..CW).take_while(|&x| m.has(x, y)).count() as i32)
            .collect();
        let mid = kind.len() / 2;
        if self.tall > 0 && higher {
            kind.insert(mid, kind[mid]);
        } else if self.tall < 0 && kind.len() > 3 {
            kind.remove(mid);
        }
        let n = kind.len();
        let ask: Vec<i32> = (0..n)
            .map(|i| self.wide + self.out.get(i).copied().unwrap_or(0))
            .collect();
        let mut rows = settle(&kind, &ask, &vec![[2, most.max(2)]; n], n / 2);
        for (k, end) in [(0, self.ends[0]), (n - 1, self.ends[1])] {
            rows[k] -= i32::from(end && rows[k] > 2);
        }
        let mut out = Mask::new();
        out.sym_rows(b.y1 - n as i32 + 1, &rows);
        out
    }
}

/// Where the spines, the tufts or the warts of a coat stand along the edge
/// of the body.
#[derive(Clone, Debug)]
pub(crate) struct Edge {
    along: [i32; 14],
}

impl Edge {
    pub(crate) fn read(genes: &Region) -> Edge {
        Edge {
            along: std::array::from_fn(|k| genes.step(2 * k)),
        }
    }

    /// Where the `k`th one stands that its kind puts at `at`: a cell further
    /// or nearer, no closer than `gap` to `last`, the one before it.
    pub(crate) fn place(&self, k: usize, at: i32, last: Option<i32>, gap: i32) -> i32 {
        let to = at + self.along.get(k).copied().unwrap_or(0);
        last.map_or(to.max(0), |last| to.max(last + gap))
    }
}

/// Where light and shade end on a part.
#[derive(Clone, Debug)]
pub(crate) struct Shade {
    /// How much further the light and the shade reach across the part, in
    /// steps of a seventh of its box.
    pub(crate) reach: [i32; 2],
    /// Whether the light falls steeper (1) or flatter (-1) than from the
    /// upper left corner.
    pub(crate) slope: i32,
    /// How the inner edge of the light walks from row to row, from the top
    /// down, and that of the shade from the base up: a cell further in or
    /// out than it stood in the row before.
    light: [i32; ROWS],
    dark: [i32; ROWS],
    /// How far the glint of a glossy coat lies from its kind's place.
    pub(crate) glint: (i32, i32),
}

/// How many rows the edges of light and shade have genes for.
const ROWS: usize = 12;

impl Shade {
    /// Bits one part's shading takes.
    const BITS: usize = 10 + 4 * ROWS;

    fn read(genes: &Region, at: usize) -> Shade {
        // As with a limb's walk, a step that turns straight back is a kink.
        let walk = |at: usize| {
            let mut steps: [i32; ROWS] = std::array::from_fn(|k| genes.step(at + 2 * k));
            for k in 1..ROWS {
                if steps[k] == -steps[k - 1] {
                    steps[k] = 0;
                }
            }
            steps
        };
        Shade {
            reach: [genes.step(at), genes.step(at + 2)],
            slope: genes.step(at + 4),
            glint: (genes.step(at + 6), genes.step(at + 8)),
            light: walk(at + 10),
            dark: walk(at + 10 + 2 * ROWS),
        }
    }

    /// How many cells wider the light is in each of `n` rows from its first
    /// one down, or the shade from its first one up when `dark`.
    pub(crate) fn walk(&self, dark: bool, n: usize) -> Vec<i32> {
        let steps = if dark { &self.dark } else { &self.light };
        let mut wide = 0;
        (0..n)
            .map(|k| {
                wide = (wide + steps.get(k).copied().unwrap_or(0)).clamp(-2, 2);
                wide
            })
            .collect()
    }
}

/// The shading of a whole creature: its head or its one lobe, the torso
/// under a head, and each of the limbs.
#[derive(Clone, Debug)]
pub(crate) struct Shades {
    pub(crate) head: Shade,
    pub(crate) torso: Shade,
    limbs: [Shade; 4],
}

impl Shades {
    pub(crate) fn read(genes: &Region) -> Shades {
        // A limb is too small for an edge that walks: its rows stay as its
        // kind has them.
        let limb = |k: usize| {
            let at = 2 * Shade::BITS + 6 * k;
            Shade {
                reach: [genes.step(at), genes.step(at + 2)],
                slope: genes.step(at + 4),
                light: [0; ROWS],
                dark: [0; ROWS],
                glint: (0, 0),
            }
        };
        Shades {
            head: Shade::read(genes, 0),
            torso: Shade::read(genes, Shade::BITS),
            limbs: std::array::from_fn(limb),
        }
    }

    pub(crate) fn limb(&self, limb: Limb) -> &Shade {
        &self.limbs[limb as usize]
    }
}
