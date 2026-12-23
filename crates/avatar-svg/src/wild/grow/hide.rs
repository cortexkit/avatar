//! The grown hide pattern.
//!
//! Version 5 covers some creatures with soft blotches of even size, placed
//! by two bytes. The pattern keeps their number and their shades here, and
//! each blotch gets a place, a size, a stretch and a turn of its own. They
//! are stretched along a direction that flows over the body, as hair lies
//! on a hide, so that together they read as one coat: spots on one
//! creature, streaks on another. The pattern is mirrored like the body.

use std::f64::consts::PI;

use super::genes::{Genes, HIDE};
use super::Pt;
use crate::wild::surface::{cells, centroid, relax, Site};
use crate::wild::{math, GENOME_LEN};

/// Bytes each mirrored pair of blotches has.
const SLOT: usize = 5;

/// One blotch.
#[derive(Clone, Debug)]
pub struct Patch {
    pub outline: Vec<Pt>,
    /// Whether it is darker than the body rather than lighter.
    pub dark: bool,
}

/// The blotches grown from version 5's `sites` on an even body with the
/// bounding box `bbox`. Bytes 0 to 3 of the region are the coat's flow and
/// stretch; each pair of sites has its slot from byte 8 on: its place across
/// and down, its size, its stretch and its turn.
pub(super) fn grow(
    bytes: &[u8; GENOME_LEN],
    sites: &[Site],
    bbox: (f64, f64, f64, f64),
) -> Vec<Patch> {
    let g = Genes::new(bytes, HIDE);
    let slot = |pair: usize| 8 + SLOT * pair;
    let (_, top, half, bottom) = bbox;
    let (tall, middle) = ((bottom - top) / 2.0, (top + bottom) / 2.0);
    // The sites come in pairs, each followed by its mirror image.
    let mut placed: Vec<Site> = sites
        .iter()
        .enumerate()
        .map(|(i, site)| {
            let at = slot(i / 2);
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let x = (site.x.abs() + 0.16 * g.centred(at)).abs().max(0.03);
            Site {
                x: side * x * half,
                y: middle + (site.y + 0.16 * g.centred(at + 1)) * tall,
                shade: site.shade,
            }
        })
        .collect();
    relax(&mut placed, bbox, 2);
    let cells = cells(&placed, bbox);

    let flow = (PI * g.unit(0), 0.9 * g.centred(1), 0.8 * g.centred(2));
    let stretch = 0.75 * g.unit(3);
    let mut out = Vec::new();
    for (i, (site, cell)) in placed.iter().zip(&cells).enumerate() {
        if i % 2 == 1 || site.shade == 2 || cell.len() < 3 {
            continue;
        }
        let at = slot(i / 2);
        let c = centroid(cell);
        let angle =
            flow.0 + flow.1 * (c.1 - middle) / tall + flow.2 * c.0 / half + 0.5 * g.centred(at + 4);
        let long = 1.0 + (stretch + 0.35 * g.centred(at + 3)).max(0.0);
        let size = g.lin(at + 2, 0.62, 1.3);
        let (s, k) = (math::sin(angle), math::cos(angle));
        let outline: Vec<Pt> = cell
            .iter()
            .map(|p| {
                let (dx, dy) = (p.0 - c.0, p.1 - c.1);
                let along = (dx * k + dy * s) * size * long;
                let across = (dy * k - dx * s) * size / long;
                (c.0 + along * k - across * s, c.1 + along * s + across * k)
            })
            .collect();
        let mirrored = outline.iter().map(|p| (-p.0, p.1)).collect();
        for outline in [outline, mirrored] {
            out.push(Patch {
                outline,
                dark: site.shade == 0,
            });
        }
    }
    out
}
