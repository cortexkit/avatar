use crate::geom::{grow, signed_double_area, Point};

#[derive(Clone, Copy, Default)]
pub(crate) struct Tabs {
    pub later: u32,
    pub middle: u32,
}

impl Tabs {
    pub const NONE: Self = Self {
        later: 0,
        middle: 0,
    };

    pub fn sheet(self, mut points: Vec<Point>, side: usize) -> Vec<Point> {
        grow(&mut points, 0.55);
        let edges = self.later | if side == 0 { self.middle } else { 0 };
        if edges == 0 {
            return points;
        }
        let winding = if signed_double_area(&points) > 0.0 {
            1.0
        } else {
            -1.0
        };
        let mut out = Vec::with_capacity(points.len() + edges.count_ones() as usize * 2);
        for (i, &a) in points.iter().enumerate() {
            out.push(a);
            if edges & (1 << i) == 0 {
                continue;
            }
            let b = points[(i + 1) % points.len()];
            let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
            let len = (dx * dx + dy * dy).sqrt();
            if len < 3.0 {
                continue;
            }
            // Taper the ends to keep the tab under the next plane.
            let d = (len / 3.0).min(4.0);
            let [tx, ty] = [dx / len * d, dy / len * d];
            out.push([a[0] + tx + ty * winding, a[1] + ty - tx * winding]);
            out.push([b[0] - tx + ty * winding, b[1] - ty - tx * winding]);
        }
        out
    }
}
