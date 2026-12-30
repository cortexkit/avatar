//! A board of square tiles with quarter discs, half discs, leaves and rings.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::{
    genes::Genes,
    inks::{Inks, FIGURE},
    path::{turn, Contour, Layer, P},
};

pub fn draw(g: Genes, inks: &Inks, least: f64) -> Vec<Layer> {
    let side = g.count(0, 3, 6).min((0.62 / (3.0 * least)) as usize).max(3);
    let tilt = if g.chance(1, 0.55) { PI / 4.0 } else { 0.0 } + g.s(2) * 0.12;
    let step = 2.06 / side as f64;
    // Each board uses a few kinds of tiles, and repeats or mirrors itself.
    let kinds = [g.pick(3, 6), g.pick(4, 6), g.pick(5, 6)];
    let order = [0, 1, 1, 2][g.pick(6, 4)];
    // Only a board whose tiles all differ may leave some empty: where they
    // repeat, most of the board would be.
    let plain = if order == 0 {
        g.between(7, 0.0, 0.2)
    } else {
        0.0
    };
    // Three inks of the five, so that a board stays calm.
    let first = if inks.carries_identity() {
        0
    } else {
        g.pick(8, FIGURE)
    };
    let palette = [FIGURE, first, (first + 1 + g.pick(9, FIGURE - 1)) % FIGURE];
    // The entry with the identity colour, if that is not the ground.
    const IDENTITY: usize = 1;

    // Every shape with the entry of the palette it is printed in.
    let mut shapes: Vec<(usize, Contour)> = Vec::new();
    for j in 0..side {
        for i in 0..side {
            // The tile whose genes this one shares.
            let (a, b) = match order {
                0 => (i, j),
                1 => (i.min(side - 1 - i), j.min(side - 1 - j)),
                _ => (i % 2, j % 2),
            };
            let at = 16 + 4 * (b * side + a);
            let back = g.pick(at, 3);
            let front = (back + 1 + g.pick(at + 1, 2)) % 3;
            let mut quarter = g.pick(at + 2, 4);
            if order == 1 {
                // Mirrored tiles turn with their place.
                quarter = match (i > a, j > b) {
                    (false, false) => 0,
                    (true, false) => 1,
                    (true, true) => 2,
                    (false, true) => 3,
                };
            }
            let kind = if g.chance(at + 3, plain) {
                usize::MAX
            } else {
                kinds[g.pick(at + 3, 3)]
            };
            let origin = (-1.03 + step * i as f64, -1.03 + step * j as f64);
            // Everything is a little larger than its place, and a figure more
            // so than the square behind it. Otherwise a fine line shows
            // between two tiles of one colour.
            let place = |p: P, grow: f64| {
                let p = ((p.0 - 0.5) * grow, (p.1 - 0.5) * grow);
                let q = turn(p, quarter as f64 * FRAC_PI_2);
                let on_board = (origin.0 + (q.0 + 0.5) * step, origin.1 + (q.1 + 0.5) * step);
                turn(on_board, tilt)
            };
            if palette[back] != FIGURE {
                let square = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
                let square = Contour::polygon(&square, true).map(|p| place(p, 1.006));
                shapes.push((back, square));
            }
            let third = 3 - back - front;
            let figure: Vec<(usize, Contour)> = match kind {
                0 => vec![(front, wedge((0.0, 0.0), 1.0, 0.0, FRAC_PI_2))],
                1 => vec![
                    (front, wedge((0.0, 0.0), 1.0, 0.0, FRAC_PI_2)),
                    (third, wedge((0.0, 0.0), 0.62, 0.0, FRAC_PI_2)),
                    (back, wedge((0.0, 0.0), 0.28, 0.0, FRAC_PI_2)),
                ],
                2 => vec![(front, wedge((0.5, 0.0), 0.5, 0.0, PI))],
                3 => vec![(front, leaf())],
                4 => vec![
                    (front, wedge((0.0, 0.0), 1.0, 0.0, FRAC_PI_2)),
                    (back, wedge((0.0, 0.0), 0.5, 0.0, FRAC_PI_2)),
                ],
                5 => vec![
                    (front, wedge((0.0, 0.0), 0.5, 0.0, FRAC_PI_2)),
                    (front, wedge((1.0, 1.0), 0.5, PI, PI + FRAC_PI_2)),
                ],
                _ => Vec::new(),
            };
            shapes.extend(
                figure
                    .into_iter()
                    .map(|(entry, contour)| (entry, contour.map(|p| place(p, 1.03)))),
            );
        }
    }
    // A tile shows only some of the palette, and a board that repeats or
    // mirrors itself may have only four different tiles. If none of them
    // shows the identity colour, it takes the place of the other ink, or the
    // print would not have it at all.
    let lost = inks.carries_identity() && shapes.iter().all(|(entry, _)| *entry != IDENTITY);
    shapes
        .into_iter()
        .map(|(entry, contour)| {
            let ink = match palette[entry] {
                FIGURE => inks.ground,
                _ if lost => inks.identity,
                ink => inks.ink(ink),
            };
            Layer::fill(ink, vec![contour])
        })
        .collect()
}

/// A slice of a disc.
fn wedge(centre: P, r: f64, from: f64, to: f64) -> Contour {
    let mut wedge = Contour::arc(centre, r, from, to);
    if to - from < TAU / 2.0 {
        wedge.steps.push(crate::path::Step::Line(centre));
    }
    wedge.closed = true;
    wedge
}

/// Two quarter circles from corner to corner.
fn leaf() -> Contour {
    let mut leaf = Contour::arc((0.0, 1.0), 1.0, -FRAC_PI_2, 0.0);
    leaf.arc_on((1.0, 0.0), 1.0, FRAC_PI_2, PI);
    leaf.closed = true;
    leaf
}
