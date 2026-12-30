//! Outlines of the places where a field is high.

use crate::path::{Contour, P};

/// How far beyond the disc the grid reaches. The disc's edge cuts off what
/// lies outside it, the closing line along the grid's border included.
const REACH: f64 = 1.06;

/// A field's values on a grid, for outlines at several levels.
pub struct Grid {
    side: usize,
    pitch: f64,
    values: Vec<f64>,
}

const NONE: usize = usize::MAX;

impl Grid {
    /// `cells` is the number of grid cells across the disc.
    pub fn new(cells: usize, field: &impl Fn(f64, f64) -> f64) -> Self {
        let side = cells + 1;
        let pitch = 2.0 * REACH / cells as f64;
        let mut values = Vec::with_capacity(side * side);
        for j in 0..side {
            for i in 0..side {
                values.push(field(i as f64 * pitch - REACH, j as f64 * pitch - REACH));
            }
        }
        Self {
            side,
            pitch,
            values,
        }
    }

    /// The value at a grid point. The border counts as low, so that every
    /// outline closes.
    fn at(&self, i: usize, j: usize, level: f64) -> f64 {
        if i == 0 || j == 0 || i + 1 == self.side || j + 1 == self.side {
            level - 1.0
        } else {
            self.values[j * self.side + i]
        }
    }

    /// The outlines of the places above `level`, to be filled by the
    /// even-odd rule.
    pub fn loops(&self, level: f64) -> Vec<Contour> {
        // Each grid edge the outline crosses has a number: twice its first
        // point's, plus one if it runs down. In every cell the outline goes
        // from an edge where the high side ends, clockwise, to one where it
        // begins, so each crossed edge has exactly one successor.
        let side = self.side;
        let mut next = vec![NONE; 2 * side * side];
        for j in 0..side - 1 {
            for i in 0..side - 1 {
                let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                let values = corners.map(|(i, j)| self.at(i, j, level));
                let high = values.map(|v| v > level);
                let edges = [
                    2 * (j * side + i),
                    2 * (j * side + i + 1) + 1,
                    2 * ((j + 1) * side + i),
                    2 * (j * side + i) + 1,
                ];
                // Where all four edges are crossed, the middle decides
                // whether the two high corners touch.
                let joined = values.iter().sum::<f64>() / 4.0 > level;
                for k in 0..4 {
                    if !(high[k] && !high[(k + 1) % 4]) {
                        continue;
                    }
                    let ends = |k: usize| !high[k] && high[(k + 1) % 4];
                    let turns: [usize; 3] = if joined { [1, 2, 3] } else { [3, 2, 1] };
                    let to = turns
                        .into_iter()
                        .map(|d| (k + d) % 4)
                        .find(|&k| ends(k))
                        .expect("a high side that ends also begins");
                    next[edges[k]] = edges[to];
                }
            }
        }
        let mut loops = Vec::new();
        for first in 0..next.len() {
            let mut points = Vec::new();
            let mut edge = first;
            while next[edge] != NONE {
                points.push(self.crossing(edge, level));
                edge = std::mem::replace(&mut next[edge], NONE);
            }
            // Every other point is enough for a soft line. A small outline
            // keeps all of them, or it would lose its form.
            if points.len() > 40 {
                points = points.into_iter().step_by(2).collect();
            }
            if points.len() > 3 {
                loops.push(Contour::smooth(&points, true));
            }
        }
        loops
    }

    fn crossing(&self, edge: usize, level: f64) -> P {
        let (i, j) = (edge / 2 % self.side, edge / 2 / self.side);
        let (i2, j2) = if edge.is_multiple_of(2) {
            (i + 1, j)
        } else {
            (i, j + 1)
        };
        let (a, b) = (self.at(i, j, level), self.at(i2, j2, level));
        // Kept off the grid points, where neighbouring crossings would meet.
        let t = ((level - a) / (b - a)).clamp(0.02, 0.98);
        let place = |v: f64| v * self.pitch - REACH;
        (
            place(i as f64 + (i2 - i) as f64 * t),
            place(j as f64 + (j2 - j) as f64 * t),
        )
    }
}
