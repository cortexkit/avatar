//! Thin rings that tremble more the farther out they lie.

use std::f64::consts::TAU;

use avatar_svg::wild::math::sin;

use crate::{
    genes::Genes,
    inks::{Inks, FIGURE},
    path::{polar, Contour, Layer},
};

pub fn draw(g: Genes, inks: &Inks, least: f64) -> Vec<Layer> {
    let core = g.between(0, 0.16, 0.34);
    let rings = g
        .count(1, 5, 11)
        .min(((0.94 - core) / (2.0 * least)) as usize);
    let pitch = (0.95 - core) / (rings as f64 + 0.35);
    let width = (pitch * g.between(2, 0.32, 0.55)).max(least);
    let waves = [9, 12, 16, 24, 32, 40, 48, 60][g.pick(3, 8)];
    // A wave needs room on the ring: about three line widths each.
    let fits = |r: f64| ((TAU * r / (3.0 * width.max(least))) as usize).max(3);
    let sharp = g.chance(4, 0.4);
    let (calm, wild) = (g.between(5, 0.0, 0.25), g.between(6, 0.35, 1.0));
    let twist = g.s(7) * 0.5;
    let two = g.chance(8, 0.4);

    let mut contours = vec![Vec::new(); 2];
    for i in 0..rings {
        let r = core + pitch * (i as f64 + 0.85);
        let out = i as f64 / (rings.max(2) - 1) as f64;
        let own = g.between(16 + i, 0.6, 1.25);
        let count = waves.min(fits(r));
        let swing = pitch * 0.5 * (calm + (wild - calm) * out) * own;
        let phase = twist * i as f64;
        let points: Vec<_> = if sharp {
            (0..2 * count)
                .map(|k| {
                    let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                    let t = (k as f64 * 0.5 + phase) / count as f64;
                    polar(r + side * swing, t * TAU)
                })
                .collect()
        } else {
            (0..8 * count)
                .map(|k| {
                    let t = k as f64 / 8.0;
                    let angle = (t + phase) / count as f64 * TAU;
                    polar(r + swing * sin(t * TAU), angle)
                })
                .collect()
        };
        let contour = if sharp {
            Contour::polygon(&points, true)
        } else {
            Contour::smooth(&points, true)
        };
        contours[if two { i % 2 } else { 0 }].push(contour);
    }
    let mut layers: Vec<_> = contours
        .into_iter()
        .enumerate()
        .map(|(i, c)| Layer::lines(inks.ink(i), width, c))
        .collect();
    // The label in the middle.
    let label = if inks.carries_identity() {
        0
    } else {
        g.count(9, 1, FIGURE - 1)
    };
    let disc = |r: f64| vec![Contour::circle((0.0, 0.0), r)];
    layers.push(Layer::fill(inks.ink(label), disc(core)));
    if g.chance(10, 0.45) {
        layers.push(Layer::fill(inks.ink(label + 1), disc(core * 0.62)));
    }
    layers.push(Layer::fill(inks.ground, disc((core * 0.2).max(least))));
    layers
}
