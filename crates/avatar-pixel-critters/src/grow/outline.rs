//! The body's outline, row by row. Version 3 builds a lobe from its size and
//! the shape of its corners, so its bodies are all the same few ovals. Here
//! every row of a lobe may stand a cell further in or out than the row before
//! it does, up to two cells from its kind's place, and three broad genes move
//! the crown, the middle and the base together: shoulders, hips, cheeks and
//! waists appear.
//!
//! The moves are worked out once, on the creature at rest, and a mood that
//! stretches or squashes the body carries them along.

use super::genes::Region;
use super::Picks;
use crate::face::Face;
use crate::genes::{BrowGene, Genes, LegKind, TopKind};
use crate::grid::{clamp, AX};
use crate::sprite::{Layout, Lobe};

/// The most a lobe grows to on each side of the axis: a cell stays free
/// between it and the frame.
const WIDEST: i32 = 11;

/// The outline genes of one lobe: 6 bits of broad genes, then two bits a row
/// for ten rows down from the top and ten up from the base.
#[derive(Clone, Debug)]
struct Rows {
    /// The crown, the middle and the base.
    broad: [i32; 3],
    down: [i32; 10],
    up: [i32; 10],
}

impl Rows {
    fn read(genes: &Region, byte: usize) -> Rows {
        let at = byte * 8;
        Rows {
            broad: std::array::from_fn(|k| genes.step(at + 2 * k)),
            down: std::array::from_fn(|k| genes.step(at + 6 + 2 * k)),
            up: std::array::from_fn(|k| genes.step(at + 26 + 2 * k)),
        }
    }

    /// How far each of `n` rows asks to move out. From the row in the middle
    /// the outline walks up and down: each row stands where the one before
    /// it does, or a cell further in or out. So a row that moves takes the
    /// rows behind it along, and shoulders, hips and waists come out of
    /// single steps.
    fn ask(&self, n: usize) -> Vec<i32> {
        let [crown, middle, base] = self.broad;
        let mid = n / 2;
        let mut out = vec![middle; n];
        for i in (0..mid).rev() {
            let step = self.down.get(i).copied().unwrap_or(0);
            // The crown's gene pulls the last rows its way.
            let pull = if i == mid / 2 { crown } else { 0 };
            out[i] = clamp(out[i + 1] + step + pull, -MOST, MOST);
        }
        for i in mid + 1..n {
            let step = self.up.get(n - 1 - i).copied().unwrap_or(0);
            let pull = if i == (mid + n) / 2 { base } else { 0 };
            out[i] = clamp(out[i - 1] + step + pull, -MOST, MOST);
        }
        out
    }
}

/// The byte of the region with the genes for the body's height.
const TALL: usize = 23;

/// How far a row may walk from its kind's place.
const MOST: i32 = 2;

/// How the body's outline differs from version 3's: for each row of a lobe
/// at rest, how many cells it moves out.
#[derive(Clone, Debug)]
pub(crate) struct Outline {
    head: Vec<i32>,
    torso: Vec<i32>,
    /// The row of the head above which a stretch adds rows: over the face,
    /// so that the rows round the face stay with it.
    fold: usize,
    /// A row more or less over the face, and under it.
    brow: i32,
    lower: i32,
    /// The row a lobe of its own takes that one at, from the top: under the
    /// mouth on a body of one lobe, in the middle of what shows of a torso.
    under: usize,
}

impl Outline {
    /// The outline of the creature whose version 3 critter settled `picks`
    /// and whose genes are `kind`.
    pub(crate) fn read(genes: &Region, picks: &Picks, kind: &Genes) -> Outline {
        let (l, face) = (&picks.layout, &picks.face);
        let need = room_for(&l.head, face, kind.face.brows);
        let [ears, arms] = picks.roots;
        // How far row `y`, `wide` cells wide, may move in and out.
        let range = |y: i32, wide: i32, most: i32| {
            let (mut lo, mut hi) = (need(y), most);
            // What reaches out from the side of a body loses its reach where
            // the row it leaves falls in: that row moves in a cell at most.
            if [ears, arms]
                .into_iter()
                .flatten()
                .any(|r| (r - y).abs() <= 1)
            {
                lo = lo.max(wide - 1);
            }
            // A crown much wider than its kind's own makes one flat brim
            // with ears that leave the sides of the head right under it, and
            // with arms that do so beside the eyes.
            let beside = arms.filter(|&r| face.bumps.is_none() && r <= face.eye_bottom);
            if ears.max(beside).is_some_and(|r| y <= r + 1) {
                (lo, hi) = (lo.max(wide - 1), hi.min(wide + 1));
            }
            // A pair on top of a head crowds together on a crown that falls
            // in, and hangs over the eyes.
            let pair = !matches!(kind.top.kind, TopKind::None | TopKind::Unicorn);
            if pair && face.bumps.is_none() && y < face.eye_top {
                lo = lo.max(wide - 1);
            }
            // Legs crowd under a base that falls in.
            if kind.legs.kind != LegKind::None && y >= l.trunk_bottom() - 3 {
                lo = lo.max(wide - 1);
            }
            // Between eyes on top of a head, a crown that falls in stands
            // there as a third stalk.
            if face
                .bumps
                .is_some_and(|b| y <= l.head.top_at((l.head.a - 1).min(b.ex)))
            {
                lo = lo.max(wide - 1);
            }
            [lo, hi]
        };
        let ranges = |lobe: &Lobe, most: i32| -> Vec<[i32; 2]> {
            let rows = lobe.rows.iter().enumerate();
            rows.map(|(i, &w)| range(lobe.top + i as i32, w, most))
                .collect()
        };
        let h = &l.head;
        let n = h.rows.len();
        // The crown: the rows above the eyes, or the upper third under eyes
        // that stand on top of the head.
        let crown = if face.bumps.is_some() {
            n / 3
        } else {
            (face.eye_top - h.top) as usize
        };
        let mut ask = Rows::read(genes, 0).ask(n);
        if kind.top.kind == TopKind::Unicorn && face.bumps.is_none() {
            // A horn that is as broad as the crown under it makes the whole
            // head a cone, or a hat with a tip. The crown keeps two cells
            // free at each side of it.
            for (ask, &wide) in ask.iter_mut().zip(&h.rows).take(crown + 1) {
                *ask = (*ask).max(5 - wide).max(0);
            }
        }
        let head = moves(&h.rows, &ask, &ranges(h, WIDEST), crown);
        let torso = l.torso.as_ref().map_or_else(Vec::new, |t| {
            // A torso stays narrower than the head it carries, and three
            // cells each side of the axis hold a belly.
            let most = if l.split { h.a.max(t.a) } else { WIDEST };
            let mut ranges = ranges(t, most);
            for r in &mut ranges {
                r[0] = r[0].max(3);
            }
            moves(
                &t.rows,
                &Rows::read(genes, 12).ask(t.rows.len()),
                &ranges,
                t.rows.len() / 3,
            )
        });
        let fold = crown.saturating_sub(2);
        let high = genes.step(8 * TALL);
        let low = genes.step(8 * TALL + 2);
        // What there is over the topmost eye with its brow, and how much of
        // the body shows under the mouth or the head.
        let over = face.eyes.iter().map(|e| e.y - h.top).min().unwrap_or(0);
        let (under, rows) = match &l.torso {
            Some(t) => {
                let shows = (h.bottom - t.top + 1).max(0) as usize;
                let shows = shows.min(t.rows.len());
                (shows + (t.rows.len() - shows) / 2, t.rows.len() - shows)
            }
            None => {
                let mouth = (face.mouth.with + 3 - h.top).max(0) as usize;
                (mouth.min(n - 2), n.saturating_sub(mouth))
            }
        };
        Outline {
            head,
            torso,
            fold,
            brow: if face.bumps.is_some() || (high < 0 && over < 5) {
                0
            } else {
                high
            },
            lower: if low < 0 && rows < 5 { 0 } else { low },
            under,
        }
    }

    /// Gives the lobes of `l` this outline. No row moves out further than
    /// `less` cells inside the widest a body may be: a creature that fills
    /// its frame with its limbs has less room for its body.
    ///
    /// The whole body is a row taller or shorter over the face and under it
    /// where its genes say so; `taller` says whether the frame has room.
    pub(crate) fn shape(&self, l: &mut Layout, less: i32, taller: bool) {
        let widest = WIDEST - less;
        let shape = |lobe: &mut Lobe, moves: &[i32], fold: usize, crown: usize| {
            let n = lobe.rows.len();
            let ask: Vec<i32> = (0..n).map(|i| carried(moves, i, n, fold)).collect();
            let rows = settle(&lobe.rows, &ask, &vec![[1, widest]; n], crown);
            lobe.kind_rows = Some(std::mem::replace(&mut lobe.rows, rows));
        };
        shape(&mut l.head, &self.head, self.fold, self.fold);
        if let Some(t) = &mut l.torso {
            shape(t, &self.torso, self.torso.len() / 2, 0);
        }
        let [brow, lower] = self.rows_more(taller);
        l.head.add_row(self.fold, brow);
        if let Some(t) = &mut l.torso {
            t.add_row(self.under, lower);
            l.head.top -= lower;
            l.head.bottom -= lower;
        } else {
            l.head.add_row(self.under, lower);
        }
    }

    fn rows_more(&self, taller: bool) -> [i32; 2] {
        [self.brow, self.lower].map(|k| if taller { k } else { k.min(0) })
    }

    /// Lifts the face `f` with the head where the body `l` grew under it. A
    /// face goes with the base of its head, and eyes above the head with its
    /// top, so only a face on a body of one lobe needs it.
    pub(crate) fn lift(&self, f: &mut Face, l: &Layout, taller: bool) {
        if l.torso.is_none() && f.bumps.is_none() {
            f.shift_down(-self.rows_more(taller)[1]);
        }
    }
}

/// The move of row `i` of `n` rows, from the `moves` of the lobe at rest:
/// the rows down to `fold` go with the top, the rest with the base.
fn carried(moves: &[i32], i: usize, n: usize, fold: usize) -> i32 {
    let rest = moves.len();
    let k = if i < fold.min(n) || n == rest {
        i
    } else {
        (i + rest).saturating_sub(n)
    };
    moves.get(k).copied().unwrap_or(0)
}

/// The moves that take the rows `kind` to a sound outline near what `ask`
/// asks for; see [`settle`].
fn moves(kind: &[i32], ask: &[i32], ranges: &[[i32; 2]], crown: usize) -> Vec<i32> {
    settle(kind, ask, ranges, crown)
        .iter()
        .zip(kind)
        .map(|(w, k)| w - k)
        .collect()
}

/// The rows `kind`, each moved out by what `ask` asks and then made sound:
///
/// - a row keeps to its range, the narrowest and the widest it may be, as far
///   as its kind's row did;
/// - the `crown` rows at the top only widen downwards, so that a head never
///   ends in a flare or a knob;
/// - no single row sticks out from both its neighbours or falls in behind
///   both: a dent of one row is a broken edge, one of two rows is a waist.
pub(super) fn settle(kind: &[i32], ask: &[i32], ranges: &[[i32; 2]], crown: usize) -> Vec<i32> {
    let n = kind.len();
    let low = |i: usize| ranges[i][0].min(kind[i]).max(1);
    let high = |i: usize| ranges[i][1].max(kind[i]);
    let mut w: Vec<i32> = (0..n)
        .map(|i| clamp(kind[i] + ask[i], low(i), high(i)))
        .collect();
    for _ in 0..4 {
        for i in (0..crown.min(n - 1)).rev() {
            w[i] = w[i].min(w[i + 1]);
        }
        for i in 1..n - 1 {
            let (a, b) = (w[i - 1], w[i + 1]);
            if w[i] > a.max(b) {
                w[i] = a.max(b).max(low(i));
            } else if w[i] < a.min(b) {
                w[i] = a.min(b);
            }
        }
        // The last row never flares.
        if n >= 2 && w[n - 1] > w[n - 2] {
            w[n - 1] = w[n - 2].max(low(n - 1));
        }
        for (i, w) in w.iter_mut().enumerate() {
            *w = (*w).max(low(i));
        }
    }
    w
}

/// The half-width a face needs in a row for every part of it version 3
/// draws: a cell of skin and the outline beside the eyes, the cheeks and the
/// mouth.
fn room_for(head: &Lobe, face: &Face, brows: BrowGene) -> impl Fn(i32) -> i32 {
    let eyes = if face.bumps.is_some() {
        0
    } else {
        face.eyes
            .iter()
            .map(|e| (e.x + e.w - AX).max(AX - e.x))
            .max()
            .unwrap_or(0)
    };
    let (top, bottom) = (face.eye_top - 1, face.eye_bottom + 2);
    // A brow lies two rows over its eye with skin over it too; a thick one
    // reaches two cells further out than the eye.
    let brow = match brows {
        BrowGene::None => 0,
        BrowGene::Thin | BrowGene::Short => eyes + 1,
        BrowGene::Thick => eyes + 3,
    };
    let m = face.mouth;
    // Eyes above the head need the crown they stand on: where it falls in,
    // they sink into the face.
    let stands = face
        .bumps
        .map(|b| (head.top_at((head.a - 1).min(b.ex)), b.ex + 1));
    move |y| {
        let mut need = 1;
        if let Some((row, wide)) = stands {
            if y >= row && y <= row + 1 {
                need = wide;
            }
        }
        if eyes > 0 && y >= top && y <= bottom {
            need = eyes + 2;
        }
        if eyes > 0 && y >= top - 2 && y <= bottom - 2 {
            need = need.max(brow);
        }
        // The outline runs over the skin above the brow.
        if y == top - 3 {
            need = need.max(brow - 1);
        }
        if y >= m.y - 1 && y <= m.y + 2 {
            need = need.max(m.w / 2 + m.dx.abs() + 2);
        }
        need
    }
}
