//! Rounded cells of two inks on a bent chessboard.

use std::f64::consts::{PI, TAU};

use avatar_svg::wild::math::sin;

use crate::{
    genes::Genes,
    inks::{Inks, FIGURE},
    path::{polar, turn, Contour, Layer, P},
};

pub fn draw(g: Genes, inks: &Inks, least: f64) -> Vec<Layer> {
    let fits = (0.9 / (2.4 * least)) as usize;
    let rows = g.count(0, 4, 8).min(fits.max(3));
    let fill = g.between(1, 0.7, 0.9);
    let round = g.between(2, 0.35, 1.0);
    let used = g.count(3, 1, 3);
    let checked = g.chance(4, 0.7);
    let tilt = g.u(5) * TAU;
    let (vary, zoom) = (g.between(6, 0.0, 0.3), g.between(7, 0.8, 2.0));

    let mut cells = vec![Vec::new(); FIGURE];
    let mut put = |row: i32, column: i32, place: &dyn Fn(f64, f64) -> P| {
        let at = place(0.0, 0.0);
        if at.0 * at.0 + at.1 * at.1 > 1.35 {
            return;
        }
        let ink = if checked {
            (row + column).rem_euclid(used as i32 + 1) as usize
        } else {
            row.rem_euclid(used as i32 + 1) as usize
        };
        let noise = g.plane(64, 6, at.0 * zoom + 3.0, at.1 * zoom + 3.0);
        let size = 0.5 * fill * (1.0 - vary * noise);
        // A square whose corners are cut round.
        let corner = size * round * 0.98;
        let straight = size - corner;
        let points: Vec<P> = (0..16)
            .map(|k| {
                let angle = (f64::from(k) + 0.5) / 16.0 * TAU;
                let p = polar(corner, angle);
                place(
                    p.0 + straight * if p.0 > 0.0 { 1.0 } else { -1.0 },
                    p.1 + straight * if p.1 > 0.0 { 1.0 } else { -1.0 },
                )
            })
            .collect();
        cells[ink % FIGURE].push(Contour::smooth(&points, true));
    };
    if g.chance(8, 0.45) {
        // Rings of cells round the middle.
        let columns = 4 * g.count(9, 4, 9).min(rows + 2) as i32;
        let twist = g.s(10) * 0.5;
        let grow = g.between(11, 0.75, 1.35);
        let inner = g.between(12, 0.08, 0.2);
        // Rings grow outward, so that the cells keep their proportions.
        let ring = |v: f64| {
            let t = (v / rows as f64).max(0.0);
            inner + (1.04 - inner) * (t * (1.0 - 0.45 * grow) + t * t * 0.45 * grow)
        };
        for row in 0..=rows as i32 {
            for column in 0..columns {
                put(row, column, &|x, y| {
                    let v = f64::from(row) + 0.5 + y;
                    let angle = (f64::from(column) + x + twist * v) / f64::from(columns);
                    polar(ring(v), angle * TAU + tilt)
                });
            }
        }
    } else {
        // A flat board whose rows and columns crowd together somewhere, and
        // which bulges or caves in.
        let bulge = g.between(9, -0.2, 1.1);
        let (across, down) = (g.between(10, 0.0, 0.8), g.between(12, 0.0, 0.8));
        let (at_x, at_y) = (g.u(11) * TAU, g.u(14) * TAU);
        let crowd = |v: f64, by: f64, at: f64| v + by * sin(v * PI + at) / PI;
        let step = 1.0 / rows as f64;
        let n = 2 * rows as i32;
        for row in -n..=n {
            for column in -n..=n {
                // Far outside, a board that caves in would fold back.
                let corner = (
                    crowd(f64::from(column) * step, across, at_x),
                    crowd(f64::from(row) * step, down, at_y),
                );
                if corner.0 * corner.0 + corner.1 * corner.1 > 1.6 {
                    continue;
                }
                put(row, column, &|x, y| {
                    let p = (
                        crowd((f64::from(column) + x) * step, across, at_x),
                        crowd((f64::from(row) + y) * step, down, at_y),
                    );
                    let far = p.0 * p.0 + p.1 * p.1;
                    let pull = (1.0 + bulge * far) / (1.0 + bulge);
                    turn((p.0 * pull, p.1 * pull), tilt)
                });
            }
        }
    }
    let ground_shows = g.chance(13, 0.5);
    cells
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !(ground_shows && *i == used && used > 1))
        .map(|(i, c)| Layer::fill(inks.ink(i), c))
        .collect()
}
