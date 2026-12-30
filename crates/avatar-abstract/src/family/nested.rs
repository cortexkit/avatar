//! Soft shapes one in the other, each turned a little further.

use std::f64::consts::TAU;

use avatar_svg::wild::math::cos;

use crate::{
    genes::Genes,
    inks::{Inks, FIGURE},
    path::{polar, Contour, Layer},
};

const POINTS: usize = 72;

pub fn draw(g: Genes, inks: &Inks, least: f64) -> Vec<Layer> {
    let levels = g.count(0, 3, 7).min((0.45 / least) as usize);
    // Two corners would look like an eye.
    let corners = [3.0, 4.0, 5.0, 6.0, 7.0, 8.0][g.pick(1, 6)];
    let depth = g.between(2, 0.05, 0.3) / (0.55 + corners / 7.0);
    // Four corners that turn from shape to shape would make bent arms, and
    // so a hooked cross.
    let twist = if corners == 4.0 { 0.0 } else { 0.5 * g.s(3) };
    let from = g.u(4) * TAU;
    let shrink = g.between(5, 0.85, 1.2);
    let slip = polar(g.between(6, 0.0, 0.05), g.u(7) * TAU);
    let rim = g.chance(8, 0.55);
    let two = g.chance(9, 0.4);

    let mut layers = Vec::new();
    let mut last = usize::MAX;
    // How far out each shape may reach, so that it stays inside the last.
    let mut room = [1.2; POINTS];
    for i in 0..levels {
        let t = (i as f64 + 0.35) / (levels as f64 + 0.15);
        let r = 0.98 * (1.0 - t * shrink * 0.92).max(0.07);
        let own = depth * g.between(16 + i, 0.5, 1.3);
        let angle = from + twist * i as f64;
        let points: Vec<_> = (0..POINTS)
            .map(|k| {
                let a = k as f64 / POINTS as f64 * TAU;
                let reach = (r * (1.0 + own * cos(corners * (a - angle)))).min(room[k]);
                room[k] = reach - (0.05f64).max(2.0 * least);
                let p = polar(reach.max(0.03), a);

                (p.0 + slip.0 * i as f64, p.1 + slip.1 * i as f64)
            })
            .collect();
        // Never the ink it lies on. The ground may come back inside.
        let choices: Vec<_> = (0..if two { 2 } else { FIGURE + 1 })
            .map(|c| if two && c == 1 { FIGURE } else { c })
            .filter(|&c| c != last && !(i == 0 && c == FIGURE))
            .collect();
        let pick = if i == 0 {
            0
        } else {
            choices[g.pick(24 + i, choices.len())]
        };
        let colour = |c: usize| {
            if c == FIGURE {
                inks.ground
            } else {
                inks.ink(c)
            }
        };
        let contour = Contour::smooth(&points, true);
        if rim {
            let ink = inks.ink(FIGURE - 1);
            let width = g.between(10, 0.03, 0.06).max(least) * 2.0;
            layers.push(Layer::lines(ink, width, vec![contour.clone()]));
        }
        layers.push(Layer::fill(colour(pick), vec![contour]));
        last = pick;
    }
    layers
}
