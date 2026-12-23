//! What grows on the body: every leaf of a plant is its own leaf.

use super::{genes, Grow};
use crate::growth::{Site, SiteName};
use crate::organs::LeafOwn;

/// How many bytes one organ has.
const BYTES: usize = 8;

/// How many organs the genome has bytes for, and where each shoot's start:
/// six for the top shoot, eight for each side of the pair and four for the
/// tail. The places are fixed, so that a gene for the top shoot never turns
/// into one for an arm when the top shoot grows a leaf more.
pub(crate) const SLOTS: usize = 26;

/// The slots of the first organ on the right and on the left side of a
/// shoot.
fn slots(name: SiteName) -> [usize; 2] {
    match name {
        SiteName::Apex | SiteName::Stalk => [0, 0],
        SiteName::Ear | SiteName::Arm => [6, 14],
        SiteName::Tail => [22, 22],
    }
}

/// The shapes of a plant's organs, one for every slot.
#[derive(Clone, Debug)]
pub(crate) struct Plant {
    pub(crate) leaves: Vec<LeafOwn>,
}

impl Plant {
    pub(crate) fn read(gr: &Grow) -> Self {
        Self {
            leaves: (0..SLOTS)
                .map(|i| {
                    // A short leaf on the top shoot would vanish behind the
                    // flower there.
                    let shortest = if i < 6 { 0.86 } else { 0.68 };
                    leaf(gr, genes::ORGANS + BYTES * i, shortest)
                })
                .collect(),
        }
    }
}

/// One leaf's shape: how it differs from the leaf the plant's own genes
/// describe.
fn leaf(gr: &Grow, o: usize, shortest: f64) -> LeafOwn {
    LeafOwn {
        len: gr.lin(o, shortest, 1.32),
        wide: gr.lin(o + 1, 0.7, 1.3),
        peak: gr.lin(o + 2, 0.62, 1.5),
        bend: 0.55 * gr.signed(o + 3),
        twist: 0.6 * gr.signed(o + 4),
        depth: gr.lin(o + 5, 0.55, 1.5),
        turn: 0.34 * gr.signed(o + 6),
        lop: 0.24 * gr.signed(o + 7),
    }
}

/// Gives every shoot its place in the plant's list of organs.
pub(crate) fn place(sites: &mut [Site]) {
    for s in sites.iter_mut() {
        s.slots = Some(slots(s.name));
    }
}
