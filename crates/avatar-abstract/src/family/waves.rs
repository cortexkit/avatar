//! Bands with wavy borders, one behind the other.

use std::f64::consts::TAU;

use avatar_svg::wild::math::sin;

use crate::{
    genes::Genes,
    inks::{Inks, FIGURE},
    path::{turn, Contour, Layer},
};

pub fn draw(g: Genes, inks: &Inks, least: f64) -> Vec<Layer> {
    let bands = g.count(0, 4, 7);
    // Mostly level, sometimes steep.
    let tilt = if g.chance(1, 0.7) { 0.25 } else { 1.5 } * g.s(2);
    let swell = g.between(3, 0.05, 0.13);
    let turns = g.between(4, 0.9, 2.6);
    let drift = g.between(5, 0.05, 0.5);
    let crest = g.pick(6, 3);
    let seam = g.chance(7, 0.25);

    let mut inks_down = Vec::new();
    for i in 0..bands {
        // The next ink down is never the one above it.
        let choices: Vec<_> = (0..=FIGURE)
            .filter(|c| i == 0 || inks_down[i - 1] != *c)
            .collect();
        inks_down.push(choices[g.pick(16 + i, choices.len())]);
    }
    let colour = |i: usize| match inks_down[i] {
        FIGURE => inks.ground,
        ink => inks.ink(ink),
    };
    // The widest band shows the identity colour, whatever the ink is.
    let mut depth: Vec<f64> = (0..bands).map(|i| g.between(24 + i, 0.6, 1.5)).collect();
    let total: f64 = depth.iter().sum();
    depth.iter_mut().for_each(|d| *d *= 2.0 / total);
    let widest = (0..bands).fold(0, |a, b| if depth[b] > depth[a] { b } else { a });

    let mut layers = Vec::new();
    let mut y = -1.0;
    for (i, &deep) in depth.iter().enumerate() {
        let ink = if i == widest {
            inks.identity
        } else {
            colour(i)
        };
        let own = g.between(32 + i, 0.6, 1.3);
        let phase = g.u(40) + drift * i as f64 + g.s(41 + i) * 0.12;
        let second = g.between(49 + i, 0.0, 0.45);
        let line = |shift: f64| -> Vec<_> {
            (0..=64)
                .map(|k| {
                    let x = -1.1 + 2.2 * f64::from(k) / 64.0;
                    let t = (x * 0.5 * turns + phase) * TAU;
                    let wave = match crest {
                        0 => sin(t),
                        // Round hills with sharp valleys, and the reverse.
                        1 => 1.0 - 2.0 * sin(t / 2.0).abs(),
                        _ => sin(t) * (1.0 - second) + sin(2.0 * t + 1.3) * second,
                    };
                    turn((x, y + shift + wave * swell * own), tilt)
                })
                .collect()
        };
        let mut edge = if i == 0 {
            vec![turn((-1.2, -1.3), tilt), turn((1.2, -1.3), tilt)]
        } else {
            line(0.0)
        };
        if seam && i > 0 {
            let width = (0.022f64).max(least);
            let c = vec![Contour::smooth(&edge, false)];
            layers.push(Layer::lines(inks.ground, width, c));
        }
        edge.push(turn((1.3, 1.4), tilt));
        edge.push(turn((-1.3, 1.4), tilt));
        layers.insert(
            layers.len() - usize::from(seam && i > 0),
            Layer::fill(ink, vec![Contour::polygon(&edge, true)]),
        );
        y += deep;
    }
    layers
}
