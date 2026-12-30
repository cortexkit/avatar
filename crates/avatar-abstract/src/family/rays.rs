//! Lines of uneven length that start from a core.

use std::f64::consts::TAU;

use crate::{
    genes::{ease, Genes},
    inks::{Inks, FIGURE},
    path::{polar, Contour, Layer},
};

pub fn draw(g: Genes, inks: &Inks, least: f64) -> Vec<Layer> {
    let core = g.between(0, 0.12, 0.36);
    let start = core + g.between(1, 0.03, 0.12).max(least);
    let fits = (TAU * start / (2.0 * least)).floor() as usize;
    let count = g.count(2, 32, 96).min(fits.max(16));
    let width = (TAU * start / count as f64 * g.between(3, 0.5, 0.78)).max(least);
    let used = g.count(4, 2, FIGURE);
    // The outline the ends follow: a few soft hills, and each ray's own.
    let knots = g.count(5, 3, 8);
    let own = g.between(6, 0.05, 0.6);
    let (short, long) = (g.between(7, 0.02, 0.3), g.between(8, 0.85, 1.0));
    let from = g.u(9);
    let blocks = g.chance(10, 0.35);
    let ends = g.pick(11, 5);

    let mut lines = vec![Vec::new(); FIGURE];
    let mut knobs = vec![Vec::new(); FIGURE];
    let mut wedges = vec![Vec::new(); FIGURE];
    for i in 0..count {
        let t = i as f64 / count as f64;
        let angle = (t + from) * TAU;
        let hill = ease(ease(g.around(16, knots, t)));
        let length = short + (long - short) * (hill * (1.0 - own) + g.u(32 + i) * own);
        let end = start + (0.95 - start) * length;
        let ink = if blocks {
            inks.throw(g.around(128, 5, t), used)
        } else {
            inks.throw(g.u(144 + i), used)
        };
        let (a, b) = (polar(start, angle), polar(end, angle));
        if ends == 1 {
            // A wedge, as wide at its end as the rays lie apart there.
            let half = TAU / count as f64 * 0.31;
            let (c, d) = (polar(end, angle - half), polar(end, angle + half));
            wedges[ink].push(Contour::polygon(&[a, c, d], true));
            continue;
        }
        lines[ink].push(Contour::polygon(&[a, b], false));
        if ends == 0 && i % 2 == 0 {
            knobs[ink].push(Contour::circle(b, width * 1.05));
        }
    }
    let mut layers: Vec<Layer> = lines
        .into_iter()
        .enumerate()
        .map(|(i, c)| Layer::lines(inks.ink(i), width, c))
        .collect();
    layers.extend(
        [knobs, wedges]
            .into_iter()
            .flat_map(|kind| kind.into_iter().enumerate())
            .map(|(i, c)| Layer::fill(inks.ink(i), c)),
    );
    // A plain core: with a ring or a dot in it, it would look like an eye.
    if inks.carries_identity() || g.chance(12, 0.6) {
        let ink = if inks.carries_identity() {
            inks.identity
        } else {
            inks.ink(g.pick(13, FIGURE))
        };
        layers.push(Layer::fill(ink, vec![Contour::circle((0.0, 0.0), core)]));
    }
    layers
}
