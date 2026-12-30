//! Islands and seas in a few tones, round a calm middle.

use std::f64::consts::TAU;

use avatar_svg::wild::math::{atan2, cos};

use crate::{
    contour::Grid,
    genes::Genes,
    inks::{lightness, mix, Inks, FIGURE},
    path::{Contour, Layer},
};

pub fn draw(g: Genes, inks: &Inks, least: f64) -> Vec<Layer> {
    // The land winds round the middle: the noise runs along the turn and
    // the radius, bent by a second noise and by a twist.
    let deep = g.between(0, 1.4, 3.0);
    let twist = g.s(1) * 0.22;
    let bend = g.between(2, 0.3, 1.1);
    let fine = if least > 0.03 {
        0.0
    } else {
        g.between(3, 0.1, 0.26)
    };
    let sector = g.u(4) * TAU;
    let sided = g.between(5, 0.05, 0.4);
    let knots = 5.0;
    let field = |x: f64, y: f64| {
        let r = (x * x + y * y).sqrt();
        let angle = atan2(y, x);
        let (u, v) = ((angle / TAU + twist * r) * knots, r * deep + 1.0);
        let a = g.plane(64, 5, u, v) - 0.5;
        let b = g.plane(96, 5, u + 2.0, v + 2.5) - 0.5;
        let (u, v) = (u + a * bend, v + b * bend);
        let coarse = g.plane(128, 5, u, v);
        let detail = g.plane(160, 5, u * 2.0, v * 2.4);
        coarse * (1.0 - fine) + detail * fine + sided * cos(angle - sector) * r.min(1.0)
    };
    let grid = Grid::new(if least > 0.03 { 72 } else { 120 }, &field);

    // From the ground up: the tones climb in lightness, away from it.
    let mut steps: Vec<_> = inks.figure[..FIGURE - 1].to_vec();
    let up = lightness(inks.ground) < 0.62;
    steps.sort_by(|a, b| {
        let order = lightness(*a).total_cmp(&lightness(*b));
        if up {
            order
        } else {
            order.reverse()
        }
    });
    // Tones between the inks make the slopes soft.
    steps.insert(1, mix(steps[0], steps[1], 0.5));
    if g.chance(6, 0.5) {
        steps.insert(0, mix(inks.ground, steps[0], 0.45));
    }
    let sea = g.between(7, 0.4, 0.52);
    let rise = g.between(8, 0.06, 0.1);
    let mut layers: Vec<_> = steps
        .iter()
        .enumerate()
        .map(|(i, &ink)| Layer::fill(ink, grid.loops(sea + rise * i as f64)))
        .collect();
    if g.chance(9, 0.7) {
        let core = Contour::circle((0.0, 0.0), g.between(10, 0.1, 0.28));
        let ink = if g.chance(11, 0.65) {
            inks.ground
        } else {
            inks.ink(FIGURE - 1)
        };
        layers.push(Layer::fill(ink, vec![core]));
    }
    layers
}
