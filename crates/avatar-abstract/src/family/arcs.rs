//! Thick round-ended arcs, one ring inside the other.

use std::f64::consts::TAU;

use crate::{
    genes::Genes,
    inks::{Inks, FIGURE},
    path::{Contour, Layer},
};

pub fn draw(g: Genes, inks: &Inks, least: f64) -> Vec<Layer> {
    let rings = g.count(0, 4, 8).min((0.8 / (2.0 * least)) as usize).max(3);
    let inner = g.between(1, 0.12, 0.26);
    let pitch = (0.92 - inner) / (rings as f64 - 0.5);
    let width = pitch * g.between(2, 0.5, 0.8);
    let from = g.u(3) * TAU;
    // The arcs either wind on from ring to ring or start where they like.
    let wind = g.s(4) * 0.16 * TAU;
    let loose = g.between(5, 0.0, 1.0);
    let split = g.between(6, 0.0, 0.5);

    let mut layers = Vec::new();
    for i in 0..rings {
        let r = inner + pitch * i as f64;
        // The gap at the ends stays open at the inner rings too.
        let gap = (width * 1.5 / r).min(2.2);
        let sweep = g.between(16 + i, 0.3, 0.92) * TAU - gap;
        let sweep = sweep.max(0.5);
        let start = from + wind * i as f64 + g.s(24 + i) * loose * TAU * 0.5;
        // Every other ring shows the identity colour, if the ground does not.
        let ink = |k: usize| {
            if k == 0 && i % 2 == 1 && inks.carries_identity() {
                inks.identity
            } else {
                inks.ink(k + i + g.pick(32 + i, 2))
            }
        };
        layers.push(Layer::lines(
            ink(0),
            width,
            vec![Contour::arc((0.0, 0.0), r, start, start + sweep)],
        ));
        let left = TAU - sweep - 2.0 * gap;
        if g.chance(40 + i, split) && left > 0.25 {
            let a = start + sweep + gap;
            layers.push(Layer::lines(
                ink(1 + g.pick(48 + i, FIGURE - 1)),
                width,
                vec![Contour::arc((0.0, 0.0), r, a, a + left)],
            ));
        }
    }
    if inner > width * 1.4 + 0.05 && g.chance(7, 0.7) {
        let dot = Contour::circle((0.0, 0.0), (inner - width).max(0.05));
        layers.push(Layer::fill(inks.ink(g.pick(8, FIGURE)), vec![dot]));
    }
    layers
}
