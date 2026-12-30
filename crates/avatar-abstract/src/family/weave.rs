//! Bands that run over and under each other.

use std::f64::consts::{PI, TAU};

use avatar_svg::wild::math::{cos, sin};

use crate::{
    genes::Genes,
    inks::Inks,
    path::{turn, Contour, Layer, P},
};

const POINTS: usize = 240;

/// Where a band crosses another one, or itself.
struct Crossing {
    at: [(usize, f64); 2],
    /// Which of the two passes is on top.
    over: usize,
}

pub fn draw(g: Genes, inks: &Inks, least: f64) -> Vec<Layer> {
    let tilt = g.u(0) * TAU;
    let loops = loops(g, tilt);
    let widest = match loops.len() {
        1 => 0.16,
        3 => 0.15,
        4 => 0.115,
        _ => 0.09,
    };
    let width = (widest * g.between(1, 0.55, 1.0)).max(2.0 * least);
    let halo = (width * 0.2).max(least * 0.8);
    let parts = [1, 2, 3][g.pick(2, 3)];
    let crossings = crossings(&loops);

    // The ink of a band changes along it, but only under another band.
    let ink = |band: usize, t: f64| {
        let part = (t / POINTS as f64 * parts as f64) as usize;
        inks.ink(if loops.len() > 1 { band } else { part })
    };
    let piece = |band: usize, from: f64, to: f64| {
        let points: Vec<P> = (0..=((to - from).ceil() as usize).max(2))
            .map(|k| {
                let n = ((to - from).ceil().max(2.0)) as usize;
                along(&loops[band], from + (to - from) * k as f64 / n as f64)
            })
            .collect();
        Contour::smooth(&points, false)
    };
    let mut layers = Vec::new();
    for (band, points) in loops.iter().enumerate() {
        let pieces = if loops.len() > 1 { 1 } else { parts };
        let step = POINTS as f64 / pieces as f64;
        for part in 0..pieces {
            let from = part as f64 * step;
            let contour = if pieces == 1 {
                Contour::smooth(points, true)
            } else {
                piece(band, from, from + step)
            };
            let mut layer = Layer::lines(ink(band, from + 0.5), width, vec![contour]);
            layer.round = false;
            layers.push(layer);
        }
    }
    // Long enough to cover the band below it, also where they cross flatly.
    for crossing in &crossings {
        let (band, t) = crossing.at[crossing.over];
        let (other, u) = crossing.at[1 - crossing.over];
        let (a, b) = (direction(&loops[band], t), direction(&loops[other], u));
        let slant = (a.0 * b.1 - a.1 * b.0).abs().max(0.3);
        let speed = length(&loops[band], t);
        let reach = (width * 0.5 + halo) / slant;
        let half = (reach / speed).min(POINTS as f64 / 12.0);
        for (wide, colour, half) in [
            (width + 2.0 * halo, inks.ground, half),
            (width, ink(band, t), half + 1.0),
        ] {
            let mut layer = Layer::lines(colour, wide, vec![piece(band, t - half, t + half)]);
            layer.round = false;
            layers.push(layer);
        }
    }
    layers
}

/// The bands' middle lines.
fn loops(g: Genes, tilt: f64) -> Vec<Vec<P>> {
    let size = 0.86;
    let curve = |f: &dyn Fn(f64) -> P| -> Vec<P> {
        (0..POINTS)
            .map(|i| turn(f(i as f64 / POINTS as f64 * TAU), tilt))
            .collect()
    };
    match g.pick(3, 4) {
        // Three to five flat rings. Three are rounder than more would be,
        // because flat ones would make a six-pointed star.
        0 | 1 => {
            let count = [3, 3, 4, 4, 5][g.pick(4, 5)];
            let flat = if count == 3 {
                g.between(5, 0.52, 0.68)
            } else {
                g.between(5, 0.26, 0.48)
            };
            let spread = PI / count as f64 * g.between(6, 0.74, 0.9);
            (0..count)
                .map(|k| {
                    let own = spread * k as f64 + g.s(8 + k) * 0.07;
                    curve(&|t| turn((size * cos(t), size * flat * sin(t)), own))
                })
                .collect()
        }
        // One line that swings at two speeds.
        2 => {
            let (a, b) = [(2.0, 3.0), (3.0, 4.0), (4.0, 5.0), (3.0, 5.0)][g.pick(4, 4)];
            // Halfway between the phases at which the line runs back on
            // itself, and not far from there.
            let middle = if (a + b) % 2.0 == 0.0 { PI / 2.0 } else { 0.0 };
            let phase = middle + g.s(5) * 0.3 * PI / (2.0 * b);
            vec![curve(&|t| {
                (size * 0.9 * sin(a * t + phase), size * 0.9 * sin(b * t))
            })]
        }
        // A ring that winds round the middle several times.
        _ => {
            let (turns, waves) = [(2.0, 5.0), (3.0, 7.0), (2.0, 7.0), (3.0, 8.0)][g.pick(4, 4)];
            let deep = g.between(5, 0.2, 0.36);
            vec![curve(&|t| {
                let r = size * (1.0 - deep + deep * cos(waves * t));
                (r * cos(turns * t), r * sin(turns * t))
            })]
        }
    }
}

fn along(points: &[P], t: f64) -> P {
    let i = t.floor();
    let at = |i: f64| points[i.rem_euclid(POINTS as f64) as usize];
    let (a, b, t) = (at(i), at(i + 1.0), t - i);
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

fn length(points: &[P], t: f64) -> f64 {
    let (a, b) = (along(points, t - 0.5), along(points, t + 0.5));
    let d = (b.0 - a.0, b.1 - a.1);
    (d.0 * d.0 + d.1 * d.1).sqrt().max(1e-6)
}

fn direction(points: &[P], t: f64) -> P {
    let (a, b) = (along(points, t - 0.5), along(points, t + 0.5));
    let l = length(points, t);
    ((b.0 - a.0) / l, (b.1 - a.1) / l)
}

fn crossings(loops: &[Vec<P>]) -> Vec<Crossing> {
    let mut found = Vec::new();
    for (a, first) in loops.iter().enumerate() {
        for (b, second) in loops.iter().enumerate().skip(a) {
            for i in 0..POINTS {
                let from = if a == b { i + 2 } else { 0 };
                for j in from..POINTS {
                    if a == b && i == 0 && j + 1 == POINTS {
                        continue;
                    }
                    let end = |p: &[P], i: usize| (p[i], p[(i + 1) % POINTS]);
                    if let Some((t, u)) = meet(end(first, i), end(second, j)) {
                        found.push(Crossing {
                            at: [(a, i as f64 + t), (b, j as f64 + u)],
                            over: 0,
                        });
                    }
                }
            }
        }
    }
    // Along each band, over and under take turns. A band starts with what
    // its first known crossing asks for.
    let mut known = vec![false; found.len()];
    for band in 0..loops.len() {
        let mut passes: Vec<(f64, usize, usize)> = Vec::new();
        for (c, crossing) in found.iter().enumerate() {
            for (side, &(on, t)) in crossing.at.iter().enumerate() {
                if on == band {
                    passes.push((t, c, side));
                }
            }
        }
        passes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let begins_over = passes
            .iter()
            .enumerate()
            .find(|(_, &(_, c, _))| known[c])
            .is_none_or(|(k, &(_, c, side))| (found[c].over == side) == (k % 2 == 0));
        for (k, &(_, c, side)) in passes.iter().enumerate() {
            if !known[c] {
                known[c] = true;
                let over = (k % 2 == 0) == begins_over;
                found[c].over = if over { side } else { 1 - side };
            }
        }
    }
    found
}

/// Where two short lines cross, as a share of each.
fn meet((a, b): (P, P), (c, d): (P, P)) -> Option<(f64, f64)> {
    let (r, s) = ((b.0 - a.0, b.1 - a.1), (d.0 - c.0, d.1 - c.1));
    let across = r.0 * s.1 - r.1 * s.0;
    if across.abs() < 1e-12 {
        return None;
    }
    let o = (c.0 - a.0, c.1 - a.1);
    let (t, u) = (
        (o.0 * s.1 - o.1 * s.0) / across,
        (o.0 * r.1 - o.1 * r.0) / across,
    );
    ((0.0..1.0).contains(&t) && (0.0..1.0).contains(&u)).then_some((t, u))
}
