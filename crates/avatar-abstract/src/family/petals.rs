//! Wreaths of leaves that overlap round the middle.

use std::f64::consts::TAU;

use crate::{
    genes::Genes,
    inks::{Inks, FIGURE},
    path::{turn, Contour, Layer, Step},
};

pub fn draw(g: Genes, inks: &Inks, least: f64) -> Vec<Layer> {
    let wreaths = g.count(0, 1, 3);
    let count = [5, 6, 7, 8, 9, 10, 12, 14, 16][g.pick(1, 9)];
    let from = g.u(2) * TAU;
    let core = g.between(3, 0.08, 0.24);
    let mut layers = Vec::new();
    for w in 0..wreaths {
        let at = |k: usize| 16 + 16 * w + k;
        let reach = 0.96 - w as f64 * g.between(4, 0.2, 0.3);
        let root = if g.chance(at(0), 0.7) {
            core * 0.6
        } else {
            reach * 0.42
        };
        // Wide enough to touch the next leaf, or slim with room between.
        let half = TAU / count as f64 / 2.0 * reach * g.between(at(1), 0.45, 0.95);
        let half = half.clamp(1.5 * least, 0.42);
        let belly = g.between(at(2), 0.35, 0.8);
        let tip = g.pick(at(3), 3);
        let offset = if w % 2 == 1 { 0.5 } else { 0.0 };
        let leaf = |half: f64, root: f64, reach: f64| {
            let long = reach - root;
            let wide = root + long * belly;
            // A point, a round end, or a flat round one.
            let (blunt, out) = [(0.0, 0.82), (0.55, 1.0), (0.95, 1.0)][tip];
            Contour {
                start: (root, 0.0),
                steps: vec![
                    Step::Cubic(
                        (root + long * 0.12, half * 0.7),
                        (wide - long * 0.2, half),
                        (wide, half),
                    ),
                    Step::Cubic(
                        (wide + (reach - wide) * out, half),
                        (reach, half * blunt),
                        (reach, 0.0),
                    ),
                    Step::Cubic(
                        (reach, -half * blunt),
                        (wide + (reach - wide) * out, -half),
                        (wide, -half),
                    ),
                    Step::Cubic(
                        (wide - long * 0.2, -half),
                        (root + long * 0.12, -half * 0.7),
                        (root, 0.0),
                    ),
                ],
                closed: true,
            }
        };
        let wreath = |one: Contour, every: usize, skip: usize| -> Vec<Contour> {
            (0..count)
                .filter(|k| k % every == skip)
                .map(|k| {
                    let angle = from + (k as f64 + offset) / count as f64 * TAU;
                    one.map(|p| turn(p, angle))
                })
                .collect()
        };
        let ink = if w == 0 && inks.carries_identity() {
            inks.identity
        } else {
            inks.ink(w + g.pick(at(4), 2))
        };
        let turns = g.chance(at(5), 0.35) && count % 2 == 0;
        let outer = leaf(half, root, reach);
        if turns {
            layers.push(Layer::fill(ink, wreath(outer.clone(), 2, 0)));
            layers.push(Layer::fill(inks.ink(w + 2), wreath(outer, 2, 1)));
        } else {
            layers.push(Layer::fill(ink, wreath(outer, 1, 0)));
        }
        // A smaller leaf, a vein or nothing inside each.
        let long = reach - root;
        match g.pick(at(6), 4) {
            0 | 1 if half > 4.0 * least => {
                let share = g.between(at(7), 0.4, 0.68);
                let inner = leaf(
                    half * share,
                    root + long * 0.16,
                    reach - long * (1.0 - share) * 0.45,
                );
                // The leaves cover most of the ground. If that is the
                // identity colour, it comes back inside them.
                let ink = if inks.carries_identity() {
                    inks.ink(w + 3)
                } else {
                    inks.ground
                };
                layers.push(Layer::fill(ink, wreath(inner, 1, 0)));
            }
            2 if half > 3.0 * least => {
                let vein = Contour::polygon(
                    &[(root + long * 0.2, 0.0), (reach - long * 0.2, 0.0)],
                    false,
                );
                let width = (half * 0.16).max(least);
                layers.push(Layer::lines(inks.ground, width, wreath(vein, 1, 0)));
            }
            _ => {}
        }
    }
    let middle = |r: f64| vec![Contour::circle((0.0, 0.0), r)];
    let ink = if inks.carries_identity() {
        inks.identity
    } else {
        inks.ink(g.pick(5, FIGURE))
    };
    layers.push(Layer::fill(ink, middle(core)));
    if g.chance(6, 0.5) {
        layers.push(Layer::fill(inks.ground, middle(core * 0.5)));
    }
    layers
}
