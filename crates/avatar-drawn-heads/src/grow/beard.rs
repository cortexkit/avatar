//! Grown facial hair. The beard's lower edge gets 9 knots of its own, each
//! tuft is a line grown as a lock of hair is, and the moustache gets its
//! own thickness, width, droop and tips. A goatee and a patch get their own
//! width and length.

use super::hair::{lock_genes_at, LockGenes};
use super::Grow;
use crate::genes::grown::{BEARD, TUFTS};
use crate::geom::lerp;

/// The genes a head's facial hair grows by.
#[derive(Clone, Debug)]
pub struct BeardGrow {
    /// Knots along the lower edge, at every 20 degrees from 100 to 260
    /// (straight down is 180), each from -1 to 1.
    pub edge: Vec<f64>,
    /// How much thicker the moustache is, as a factor.
    pub thick: f64,
    /// How much wider it is, as a factor.
    pub width: f64,
    /// How far its tips droop (positive) or turn up, from -1 to 1.
    pub droop: f64,
    /// How far its tips reach out past where version 3 ends them, -1 to 1.
    pub tips: f64,
    /// How much fuller a beard along the jaw stands, as a factor.
    pub full: f64,
    /// A goatee's and a patch's width and length, as factors.
    pub goatee_w: f64,
    pub goatee_len: f64,
    tufts: [LockGenes; 8],
}

impl BeardGrow {
    pub fn read(gr: &Grow) -> Self {
        let o = BEARD;
        Self {
            edge: gr.knots(o, 9),
            thick: lerp(0.78, 1.28, gr.unit(o + 9)),
            width: lerp(0.86, 1.16, gr.unit(o + 10)),
            droop: gr.signed(o + 11),
            tips: gr.signed(o + 12),
            full: lerp(0.72, 1.38, gr.unit(o + 13)),
            goatee_w: lerp(0.78, 1.25, gr.unit(o + 14)),
            goatee_len: lerp(0.7, 1.45, gr.unit(o + 15)),
            tufts: std::array::from_fn(|i| lock_genes_at(gr, TUFTS + 8 * i)),
        }
    }

    /// The genes of tuft `i`, 0 to 7.
    pub fn tuft(&self, i: usize) -> &LockGenes {
        &self.tufts[i % 8]
    }

    /// The lower edge's knot at `deg` round the head, faded out towards
    /// the jaw where the beard begins.
    pub fn edge_at(&self, deg: f64) -> f64 {
        let v = (deg - 100.0) / 20.0;
        if !(0.0..=8.0).contains(&v) {
            return 0.0;
        }
        let i = (v.floor() as usize).min(7);
        let t = v - i as f64;
        let s = t * t * (3.0 - 2.0 * t);
        lerp(self.edge[i], self.edge[i + 1], s)
    }
}
