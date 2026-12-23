//! The body's outline, row by row. Version 3 builds a lobe from its size and
//! the shape of its corners, so its bodies are all the same few ovals. Here
//! every row of a lobe may be a cell wider or narrower than its kind gives,
//! and three broad genes move the crown, the middle and the base together:
//! shoulders, hips, cheeks and waists appear.
//!
//! The moves are worked out once, on the creature at rest, and a mood that
//! stretches or squashes the body carries them along.

use super::genes::Region;
use crate::face::Face;
use crate::genes::BrowGene;
use crate::grid::{clamp, rndi, AX};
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

    /// How far row `i` of `n` asks to move out.
    fn ask(&self, i: usize, n: usize) -> i32 {
        let own = if i < n / 2 {
            self.down.get(i)
        } else {
            self.up.get(n - 1 - i)
        };
        let u = (i as f64 + 0.5) / n as f64 * 2.0;
        let [a, b, c] = self.broad.map(f64::from);
        let broad = if u < 1.0 {
            a + (b - a) * u
        } else {
            b + (c - b) * (u - 1.0)
        };
        own.copied().unwrap_or(0) + rndi(broad)
    }
}

/// How the body's outline differs from version 3's: for each row of a lobe
/// at rest, how many cells it moves out.
#[derive(Clone, Debug)]
pub(crate) struct Outline {
    head: Vec<i32>,
    torso: Vec<i32>,
    /// The row of the head above which a stretch adds rows: over the face,
    /// so that the rows round the face stay with it.
    fold: usize,
}

impl Outline {
    /// The outline of the creature whose version 3 body and face are `l`
    /// and `face`.
    pub(crate) fn read(genes: &Region, l: &Layout, face: &Face, brows: BrowGene) -> Outline {
        let need = room_for(face, brows);
        let rows = Rows::read(genes, 0);
        let h = &l.head;
        let n = h.rows.len();
        // The crown: the rows above the eyes, or the upper third under eyes
        // that stand on top of the head.
        let crown = if face.bumps.is_some() {
            n / 3
        } else {
            (face.eye_top - h.top) as usize
        };
        let least: Vec<i32> = (0..n).map(|i| need(h.top + i as i32)).collect();
        let ask: Vec<i32> = (0..n).map(|i| rows.ask(i, n)).collect();
        let head = moves(&h.rows, &ask, &least, WIDEST, crown);
        let torso = l.torso.as_ref().map_or_else(Vec::new, |t| {
            let rows = Rows::read(genes, 12);
            let n = t.rows.len();
            let least: Vec<i32> = (0..n)
                .map(|i| if l.welded { need(t.top + i as i32) } else { 0 }.max(3))
                .collect();
            // A torso stays narrower than the head it carries.
            let most = if l.split { h.a.max(t.a) } else { WIDEST };
            let ask: Vec<i32> = (0..n).map(|i| rows.ask(i, n)).collect();
            moves(&t.rows, &ask, &least, most, n / 3)
        });
        Outline {
            head,
            torso,
            fold: crown.saturating_sub(2),
        }
    }

    /// Gives the lobes of `l` this outline. No row moves out further than
    /// `less` cells inside the widest a body may be: a creature that fills
    /// its frame with its limbs has less room for its body.
    pub(crate) fn shape(&self, l: &mut Layout, less: i32) {
        let widest = WIDEST - less;
        let shape = |lobe: &mut Lobe, moves: &[i32], fold: usize, crown: usize| {
            let n = lobe.rows.len();
            let ask: Vec<i32> = (0..n).map(|i| carried(moves, i, n, fold)).collect();
            let rows = settle(&lobe.rows, &ask, &vec![1; n], widest, crown);
            lobe.kind_rows = Some(std::mem::replace(&mut lobe.rows, rows));
        };
        shape(&mut l.head, &self.head, self.fold, self.fold);
        if let Some(t) = &mut l.torso {
            shape(t, &self.torso, self.torso.len() / 2, 0);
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
fn moves(kind: &[i32], ask: &[i32], least: &[i32], most: i32, crown: usize) -> Vec<i32> {
    settle(kind, ask, least, most, crown)
        .iter()
        .zip(kind)
        .map(|(w, k)| w - k)
        .collect()
}

/// The rows `kind`, each moved out by what `ask` asks and then made sound:
///
/// - a row is never narrower than `least`, as far as its kind's row was not;
/// - the `crown` rows at the top only widen downwards, so that a head never
///   ends in a flare or a knob;
/// - no single row sticks out from both its neighbours or falls in behind
///   both: a dent of one row is a broken edge, one of two rows is a waist.
fn settle(kind: &[i32], ask: &[i32], least: &[i32], most: i32, crown: usize) -> Vec<i32> {
    let n = kind.len();
    let low = |i: usize| least[i].min(kind[i]).max(1);
    let mut w: Vec<i32> = (0..n)
        .map(|i| clamp(kind[i] + ask[i], low(i), most.max(kind[i])))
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
        for i in 0..n {
            w[i] = w[i].max(low(i));
        }
    }
    w
}

/// The half-width a face needs in a row for every part of it version 3
/// draws: a cell of skin and the outline beside the eyes, the cheeks and the
/// mouth.
fn room_for(face: &Face, brows: BrowGene) -> impl Fn(i32) -> i32 {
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
    move |y| {
        let mut need = 1;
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
