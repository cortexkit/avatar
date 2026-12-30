//! The figures sand forms on a ringing plate: the same in every sector.

use std::f64::consts::{PI, TAU};

use avatar_svg::wild::math::{atan2, cos};

use crate::{
    contour::Grid,
    genes::Genes,
    inks::{mix, Inks},
    path::Layer,
};

pub fn draw(g: Genes, inks: &Inks, least: f64) -> Vec<Layer> {
    let sectors = [5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 12.0][g.pick(0, 7)];
    // Three sectors make faces, two eyes above a mouth, and four make
    // crosses.
    // Small pictures drop the finest of the three tones that make a figure.
    let bold = g.chance(27, 0.45);
    let tones = match (bold, least > 0.03) {
        (true, _) => 1,
        (false, true) => 2,
        (false, false) => 3,
    };
    let tone = |k: usize| {
        let i = 1 + 4 * k;
        (
            g.between(i, 0.35, 1.0) / (1.0 + 0.5 * k as f64),
            sectors * [1.0, 1.0, 2.0][k],
            g.between(i + 1, 0.5, if bold { 1.5 } else { 2.4 }) + 0.7 * k as f64,
            g.u(i + 2),
            if g.chance(i + 3, 0.5) { 1.0 } else { -1.0 },
        )
    };
    let all: Vec<_> = (0..tones).map(tone).collect();
    let (rings, ring_phase, ring_share) =
        (g.between(16, 0.5, 2.2), g.u(17), g.between(18, 0.1, 0.7));
    let field = |x: f64, y: f64| {
        let r = (x * x + y * y).sqrt();
        let angle = atan2(y, x) + PI / 2.0;
        // Close to the middle the sectors run together.
        let open = (r * 3.2).min(1.0);
        let mut sum = ring_share * cos((r * rings + ring_phase) * TAU);
        for &(share, turns, waves, phase, side) in &all {
            sum += share * open * side * cos(turns * angle) * cos((r * waves + phase) * TAU);
        }
        sum
    };
    let grid = Grid::new(if least > 0.03 { 72 } else { 120 }, &field);
    let level = g.s(19) * 0.25;
    let halo = g.between(20, 0.1, 0.22);
    let lead = inks.ink(0);
    let mut layers = Vec::new();
    if g.chance(21, 0.7) {
        let edge = if g.chance(22, 0.5) {
            inks.ink(1)
        } else {
            mix(inks.ground, lead, 0.45)
        };
        layers.push(Layer::fill(edge, grid.loops(level - halo)));
    }
    layers.push(Layer::fill(lead, grid.loops(level)));
    if g.chance(23, 0.65) {
        layers.push(Layer::fill(
            inks.ink(2),
            grid.loops(level + g.between(24, 0.35, 0.7)),
        ));
    }
    if g.chance(25, 0.4) {
        layers.push(Layer::fill(
            inks.ink(3),
            grid.loops(level + g.between(26, 0.8, 1.2)),
        ));
    }
    layers
}
