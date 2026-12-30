//! Dots, thrown or in order.

use std::f64::consts::TAU;

use crate::{
    genes::Genes,
    inks::{Inks, FIGURE},
    path::{polar, turn, Contour, Layer, P},
};

/// The turn from one seed to the next in a sunflower, as a share of a circle.
const SEED_TURN: f64 = 0.381_966_011_250_105;

pub fn draw(g: Genes, inks: &Inks, least: f64) -> Vec<Layer> {
    let used = g.count(0, 2, FIGURE);
    let few = (0.55 / (least * least)) as usize;
    let count = g.count(1, 70, 230).min(few.max(24));
    // The room one dot has, as the radius of a disc.
    let room = 0.95 / (count as f64).sqrt();
    let places: Vec<P> = match g.pick(2, 4) {
        0 | 1 => {
            // A sunflower, or the same with arms where the turn is off.
            let off = if g.chance(3, 0.5) {
                0.0
            } else {
                g.s(4) * 0.007
            };
            let from = g.u(5) * TAU;
            (0..count)
                .map(|i| {
                    let r = 0.95 * ((i as f64 + 0.5) / count as f64).sqrt();
                    polar(r, from + (SEED_TURN + off) * TAU * i as f64)
                })
                .collect()
        }
        2 => rings(g, room),
        _ => {
            // A slanted grid, every other row moved by half.
            let (step, tilt) = (room * 1.9, g.u(5) * TAU / 4.0);
            let shifted = if g.chance(3, 0.6) { 0.5 } else { 0.0 };
            let n = (1.1 / step).ceil() as i32;
            (-n..=n)
                .flat_map(|j| (-n..=n).map(move |i| (i, j)))
                .map(|(i, j)| {
                    let slip = shifted * f64::from(j.rem_euclid(2));
                    turn(((f64::from(i) + slip) * step, f64::from(j) * step), tilt)
                })
                .filter(|p| p.0 * p.0 + p.1 * p.1 < 1.05)
                .collect()
        }
    };
    let (small, large) = (g.between(6, 0.18, 0.5), g.between(7, 0.72, 0.95));
    let zoom = g.between(8, 0.7, 2.2);
    let rule = g.pick(9, 3);
    let loose = g.between(10, 0.0, 0.6);
    let patches = g.chance(11, 0.4);

    let radii: Vec<f64> = places
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| {
            let r = (x * x + y * y).sqrt();
            let field = match rule {
                0 => g.plane(64, 6, x * zoom + 3.0, y * zoom + 3.0),
                1 => r,
                _ => 1.0 - r,
            };
            let own = g.u(256 + i * 2 % 512);
            let size = (field * (1.0 - loose) + own * loose).clamp(0.0, 1.0);
            room * (small + (large - small) * size)
        })
        .collect();
    // Dots too small for the picture are left out. If that is every one of
    // them, they are all drawn at the smallest size instead, or the print
    // would be a bare disc.
    let smallest = least * 0.5;
    let bare = radii.iter().all(|&radius| radius < smallest);

    let mut dots = vec![Vec::new(); FIGURE];
    for (i, (&(x, y), &radius)) in places.iter().zip(&radii).enumerate() {
        if radius < smallest && !bare {
            continue;
        }
        let ink = if patches {
            inks.throw(g.plane(128, 6, x * zoom + 3.0, y * zoom + 3.0), used)
        } else {
            inks.throw(g.u(257 + i * 2 % 512), used)
        };
        dots[ink].push(Contour::circle((x, y), radius.max(smallest)));
    }
    // The first ink may end up without dots: the noise that picks the inks
    // can stay high over the whole disc, and a small picture leaves out the
    // smallest dots. If the first ink is the identity colour, the first
    // group that has dots is printed in it instead, or the print would not
    // have it at all.
    if inks.carries_identity() && dots[0].is_empty() {
        if let Some(first) = dots.iter().position(|group| !group.is_empty()) {
            dots.swap(0, first);
        }
    }
    dots.into_iter()
        .enumerate()
        .map(|(i, c)| Layer::fill(inks.ink(i), c))
        .collect()
}

fn rings(g: Genes, room: f64) -> Vec<P> {
    let step = room * 1.85;
    let mut places = vec![(0.0, 0.0)];
    let mut r = step;
    let mut ring = 0;
    while r < 1.0 {
        let count = (TAU * r / step).floor();
        let from = g.u(32 + ring % 16) * TAU;
        places.extend((0..count as usize).map(|k| polar(r, from + k as f64 / count * TAU)));
        r += step;
        ring += 1;
    }
    places
}
