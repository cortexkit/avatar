//! The face's single cells. The eyes keep their kind and their size, which
//! are what a critter is recognised by at this scale. Around them the genome
//! moves things by one cell: where the pupils look, the glint in a dark eye,
//! the brows, the cheeks and the mouth, and how far apart and how high eyes
//! stand that are carried above the head.

use super::genes::Region;
use crate::face::Face;
use crate::genes::MouthKind;
use crate::grid::clamp;
use crate::sprite::Layout;

#[derive(Clone, Debug)]
pub(crate) struct Look {
    /// How much further apart and higher the bumps or stalks of the eyes
    /// stand.
    apart: i32,
    high: i32,
    /// How many cells wider the mouth is at each side, and whether it lies a
    /// row lower.
    mouth: i32,
    low: bool,
    /// Where the pupils of an eye with whites look at rest.
    pub(crate) gaze: (i32, i32),
    /// What a dark eye's glint is, besides one cell: 1 has a cell to its
    /// right, 2 one under it.
    pub(crate) glint: i32,
    /// Whether the brows lie a row higher, and how much longer they are.
    pub(crate) brow_up: bool,
    pub(crate) brow_long: i32,
    /// How far the cheeks lie from their place: out, and down.
    pub(crate) cheek: (i32, i32),
    /// Whether whiskers are a cell longer.
    pub(crate) whiskers: bool,
    /// How much wider at each side and how much deeper the muzzle is.
    pub(crate) muzzle: (i32, i32),
}

impl Look {
    pub(crate) fn read(genes: &Region) -> Look {
        Look {
            apart: genes.step(0),
            high: genes.step(2),
            mouth: genes.step(4),
            low: genes.bit(6),
            brow_up: genes.bit(7),
            gaze: (genes.step(8), genes.step(10)),
            glint: genes.bits(12, 2),
            brow_long: genes.step(14),
            cheek: (genes.step(16), i32::from(genes.bit(18))),
            whiskers: genes.bit(19),
            muzzle: (genes.step(20), genes.step(22)),
        }
    }

    /// Moves the eyes' mounts and the mouth of the face `f` on the body `l`.
    /// `higher` says whether the frame has room for higher eyes.
    pub(crate) fn settle(&self, f: &mut Face, l: &Layout, dark: bool, higher: bool) {
        let h = &l.head;
        if let Some(b) = &mut f.bumps {
            let was = *b;
            let least = (b.d >> 1) + 1;
            b.ex = clamp(b.ex + self.apart, least, was.ex.max(h.a - 1));
            if b.stalk > 0 {
                let by = self.high.max(1 - b.stalk);
                b.stalk += if higher { by } else { by.min(0) };
            }
            b.top -= b.stalk - was.stalk;
            // A mount without a stalk sits two rows deep in the head it
            // stands on, wherever the outline has moved to.
            if b.stalk == 0 {
                b.top = b.top.max(h.top_at((h.a - 1).min(b.ex)) + 2 - b.d);
            }
            let (dx, dy) = (b.ex - was.ex, b.top - was.top);
            for e in &mut f.eyes {
                e.x += e.side * dx;
                e.y += dy;
            }
            f.g += dx;
        }
        let m = &mut f.mouth;
        let mounted = f.bumps.is_some();
        // The widths each kind has a form for.
        let least = match m.kind {
            MouthKind::Tiny => m.w,
            MouthKind::Cat | MouthKind::Maw => 6,
            MouthKind::Beak | MouthKind::Buck => 4,
            _ if mounted => 4,
            _ => 2,
        };
        let most = match m.kind {
            MouthKind::Tiny => m.w,
            MouthKind::Beak => 6,
            MouthKind::Maw if dark => 6,
            _ if dark => 4,
            _ => 8.min(h.a - (h.a & 1)),
        };
        let fits =
            |w: i32, y: i32| (y - 1..=y + 1).all(|y| l.widest_at(y) >= w / 2 + m.dx.abs() + 2);
        let w = clamp(m.w + 2 * self.mouth, least, most.max(m.w));
        // A smile four cells wide curls up round a nose into a ring.
        let ring = m.kind == MouthKind::Smile && w == 4 && f.nose;
        if w != m.w && !ring && fits(w, m.y) {
            m.w = w;
        }
        let deepest = h.bottom - if l.split { 4 } else { 3 };
        if self.low && !mounted && m.y < deepest && m.with == m.y && fits(m.w, m.y + 1) {
            m.y += 1;
            m.with += 1;
            f.clear.y1 += 1;
        }
    }
}
