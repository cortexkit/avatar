//! The grown coat: each thorn, spine cluster and bract has a length, a
//! lean, a width and a place of its own on each side of the body, as many
//! as version 3 draws.
//!
//! Hairs are too small and too many for that: genes for every one would be
//! seen only as untidiness. A fuzz has its lengths and its lean along the
//! edge instead, longer on a shoulder and combed down a flank, with a small
//! gene for each hair.

use super::{genes, Grow};
use crate::maths::{clamp, hyp, lerp, max, min};
use crate::skin::{Coat, CoatSite};

/// How many places on the edge have five bytes of their own.
const SITES: usize = 32;
/// How many knots of a fuzz's length, and of its lean, run down each side.
const KNOTS: usize = 8;

/// Shapes the coat of an even body, given in version 3's coordinates.
pub(crate) fn shape(gr: &Grow, coat: &mut Coat) {
    let o = genes::COAT;
    let n = coat.sites.len();
    if n == 0 {
        return;
    }
    let fuzz = coat.kind == "fuzz";
    let gaps: Vec<f64> = (0..n)
        .map(|i| {
            let (a, b) = if n == 1 {
                (0, 0)
            } else if i + 1 < n {
                (i, i + 1)
            } else {
                (i - 1, i)
            };
            let (p, q) = (coat.sites[a].p, coat.sites[b].p);
            min(hyp(q[0] - p[0], q[1] - p[1]), 24.0)
        })
        .collect();
    let along = |first: usize, i: usize| {
        let at = i as f64 / max(1.0, n as f64 - 1.0) * (KNOTS as f64 - 1.0);
        let k = min(at.floor(), KNOTS as f64 - 2.0);
        let j = o + first + k as usize;
        lerp(gr.signed(j), gr.signed(j + 1), at - k)
    };
    let site = |s: &CoatSite, i: usize, left: usize| {
        let e = [-s.n[1], s.n[0]];
        if fuzz {
            // Half a byte each for a hair's own length and lean; the left
            // side reads them the other way round.
            let b = gr.byte(o + 4 * KNOTS + i % (5 * SITES - 4 * KNOTS));
            let half = |v: u8| f64::from(v & 15) / 7.5 - 1.0;
            let own = [half(b >> 4), half(b)];
            let k = s.k * (1.0 + 0.45 * along(2 * KNOTS * left, i)) * (1.0 + 0.2 * own[left]);
            let lean = 0.6 * along(KNOTS + 2 * KNOTS * left, i) + 0.25 * own[1 - left];
            return CoatSite { k, lean, ..*s };
        }
        let g = o + 5 * (i % SITES);
        let k = clamp(s.k * gr.lin(g + left, 0.7, 1.4), 0.5, 1.7);
        let slide = 0.3 * gaps[i] * gr.signed(g + 4);
        CoatSite {
            p: [s.p[0] + e[0] * slide, s.p[1] + e[1] * slide],
            n: s.n,
            k,
            lean: 0.5 * gr.signed(g + 2 + left),
            // A thorn is broader the longer it is, and not the same on both
            // sides.
            wide: 0.8 + 0.4 * gr.unit(g + 1 - left),
        }
    };
    let right: Vec<CoatSite> = coat
        .sites
        .iter()
        .enumerate()
        .map(|(i, s)| site(s, i, 0))
        .collect();
    let left = coat
        .sites
        .iter()
        .enumerate()
        .map(|(i, s)| site(s, i, 1).mirrored())
        .collect();
    coat.sites = right;
    coat.left = Some(left);
}
