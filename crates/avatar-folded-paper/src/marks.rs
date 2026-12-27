use crate::{
    animal::Mark,
    genes::Reader,
    geom::{lerp, mirror, Point},
    tone::Scale,
};

pub(crate) fn regions(
    mark: Mark,
    x: f64,
    y: f64,
    top: f64,
    genes: [f64; 14],
) -> Vec<(Vec<Point>, Scale)> {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n] = genes.map(|v| v * 5.0);
    match mark {
        Mark::Blaze => vec![(
            vec![
                [113.0 + a, top - 6.0],
                [143.0 + b, top - 6.0],
                [140.0 + c, y + 6.0 + d],
                [128.0, y + 34.0 + e * 2.0],
                [116.0 + f, y + 6.0 + g],
            ],
            Scale::Pale,
        )],
        Mark::Patch => vec![(
            vec![
                [x - 30.0 + a, y - 12.0 + b],
                [x - 14.0 + c, y - 32.0 + d],
                [x + 12.0 + e, y - 32.0 + f],
                [x + 27.0 + g, y - 10.0 + h],
                [x + 24.0 + i, y + 16.0 + j],
                [x + 4.0 + k, y + 30.0 + l],
                [x - 20.0 + m, y + 24.0 + n],
            ],
            Scale::Mark,
        )],
        Mark::Cheeks => pair(
            &[
                [x - 26.0 + a, y + 22.0 + b],
                [x + 2.0 + c, y + 20.0 + d],
                [x - 8.0 + e, y + 42.0 + f],
            ],
            Scale::Blush,
        ),
        Mark::Crown => vec![(
            vec![
                [0.0, 0.0],
                [256.0, 0.0],
                [256.0, y - 30.0 + a],
                [128.0, y - 14.0 + b.max(-4.0)],
                [0.0, y - 30.0 + c],
            ],
            Scale::Mark,
        )],
        Mark::Stripes => [
            [128.0 + a * 0.4, 40.0 + b * 2.0, 10.0 + c * 0.5],
            [104.0 + d * 0.8, 30.0 + e * 1.6, 9.0 + f * 0.4],
            [152.0 + g * 0.8, 30.0 + h * 1.6, 9.0 + i * 0.4],
        ]
        .into_iter()
        .map(|[x, length, w]| {
            (
                vec![[x - w, top - 6.0], [x + w, top - 6.0], [x, top + length]],
                Scale::Mark,
            )
        })
        .collect(),
        _ => Vec::new(),
    }
}

fn pair(points: &[Point], scale: Scale) -> Vec<(Vec<Point>, Scale)> {
    vec![
        (points.to_vec(), scale),
        (points.iter().copied().map(mirror).collect(), scale),
    ]
}

#[derive(Clone, Copy)]
pub(crate) struct Cut {
    pub plane: usize,
    corner: usize,
    offset: usize,
    t: [f64; 2],
    pub light: f64,
}

pub(crate) fn splits(
    g: Reader<'_>,
    first: usize,
    count: usize,
    sizes: impl Iterator<Item = (usize, usize)>,
) -> Vec<Cut> {
    let eligible: Vec<_> = sizes.collect();
    if eligible.is_empty() {
        return Vec::new();
    }
    (0..count)
        .map(|n| {
            let z = first + n * 6;
            let (plane, corners) = eligible[g.pick(z, eligible.len())];
            let light = 0.34 + 0.3 * g.u(z + 4);
            Cut {
                plane,
                corner: g.pick(z + 1, corners),
                offset: if corners > 3 {
                    1 + g.pick(z + 5, corners - 2)
                } else {
                    1
                },
                t: [
                    0.3 + 0.4 * g.u(z + 2),
                    0.3 + 0.4 * (g.u(z + 2) + 0.3 * g.s(z + 3)).clamp(0.0, 1.0),
                ],
                light: if g.u(z + 5) * 7.0 % 1.0 < 0.5 {
                    light
                } else {
                    -light
                },
            }
        })
        .collect()
}

impl Cut {
    pub fn polygon(self, points: &[Point], side: usize) -> Vec<Point> {
        let len = points.len();
        let a = points[(self.corner + self.offset) % len];
        let b = points[(self.corner + self.offset + 1) % len];
        // The new corner stays on the existing edge so that the plane does not tear.
        (0..=self.offset)
            .map(|i| points[(self.corner + i) % len])
            .chain(std::iter::once(lerp(a, b, self.t[side])))
            .collect()
    }
}
