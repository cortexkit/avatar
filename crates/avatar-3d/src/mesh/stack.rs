//! Solids stacked from elliptical levels, as a round body drawn from the
//! front is built in depth when its left and right edge differ.

use super::{
    add3, count, cross3, dot3, length, scale3, sub3, unit3, unit_circle, Builder, Front, Mesh,
    MeshError, CREASE_COS,
};

/// One level of a [`stack`]: an ellipse perpendicular to the plane z = 0
/// that passes through its two ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    /// The two ends, in the plane z = 0.
    pub ends: [[f64; 2]; 2],
    /// Half the ellipse's extent along z.
    pub depth: f64,
}

/// The least cosine between a wedge's normal at a pole and the mean of all
/// wedges' for the pole to be one smooth vertex.
const POLE_COS: f64 = 0.935;

/// A solid stacked from levels, the surface running straight from each
/// level to the next.
///
/// The domain: at least three levels, the first and the last a point (both
/// ends equal; their depth is ignored) and every other an ellipse with ends
/// apart and a depth above zero, given so that the ends' order runs the
/// same way at every level and no two levels cross. `segments` (steps round
/// each ellipse) is a multiple of 4 from 4 to
/// [`MAX_STEPS`](super::MAX_STEPS).
///
/// Between levels that lie flat and centred on one axis the solid is the
/// lathe of their ends, squashed along z. It is closed. Where the surface
/// turns more sharply at a level than [`CREASE_COS`] allows, the level gets
/// one ring of vertices per side. Its silhouette from the front is the
/// outline through the levels' ends. Every triangle whose outward normal
/// has z > 0 is textured front.
pub fn stack(levels: &[Level], segments: u32) -> Result<Mesh, MeshError> {
    let segments = count(segments, "segments", 4, 4)?;
    if levels.len() < 3 {
        return Err(MeshError::TooFewPoints { needed: 3 });
    }
    let last = levels.len() - 1;
    for (i, level) in levels.iter().enumerate() {
        if level.ends.iter().flatten().any(|v| !v.is_finite()) {
            return Err(MeshError::NonFinite);
        }
        let pole = i == 0 || i == last;
        if (level.ends[0] == level.ends[1]) != pole {
            return Err(MeshError::OutOfRange {
                parameter: "level ends",
            });
        }
        if !pole {
            length(level.depth, "level depth", 0.0, false)?;
        }
    }
    // The middle of each level and its half axis across; at angle a the
    // level lies `sin a` of the way along the half axis and `cos a` of its
    // depth toward +z.
    let circle = unit_circle(segments);
    let half_way = unit_circle(2 * segments);
    let axes: Vec<([f64; 3], [f64; 3], f64)> = levels
        .iter()
        .map(|l| {
            let [a, b] = l.ends;
            (
                [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1]), 0.0],
                [0.5 * (b[0] - a[0]), 0.5 * (b[1] - a[1]), 0.0],
                if a == b { 0.0 } else { l.depth },
            )
        })
        .collect();
    let place = |i: usize, [s, c]: [f64; 2]| {
        let (centre, across, depth) = axes[i];
        add3(add3(centre, scale3(across, s)), [0.0, 0.0, depth * c])
    };
    let round = |i: usize, [s, c]: [f64; 2]| {
        let (_, across, depth) = axes[i];
        add3(scale3(across, c), [0.0, 0.0, -depth * s])
    };
    // The surface's normal between levels i and i + 1 at an angle; `out` is
    // set below so that it points outward.
    let band_normal = |i: usize, at: [f64; 2]| {
        let up = sub3(place(i + 1, at), place(i, at));
        unit3(cross3(add3(round(i, at), round(i + 1, at)), up))
    };
    let bands: Vec<Vec<[f64; 3]>> = (0..last)
        .map(|i| circle.iter().map(|at| band_normal(i, *at)).collect())
        .collect();
    // Which way round is outward: the volume swept from the axis, band by
    // band, is positive when the levels run the way the normals assume.
    let mut volume = 0.0;
    for i in 0..last {
        for j in 0..segments {
            let k = (j + 1) % segments;
            let [a, b, c, d] = [
                place(i, circle[j]),
                place(i, circle[k]),
                place(i + 1, circle[k]),
                place(i + 1, circle[j]),
            ];
            volume += dot3(a, cross3(b, c)) + dot3(a, cross3(c, d));
        }
    }
    let flip = volume < 0.0;
    let sign = if flip { -1.0 } else { 1.0 };
    let mut mesh = Builder::new();
    // For each level, the vertices the band before it and the band after it
    // use.
    let mut rings: Vec<(Vec<u32>, Vec<u32>)> = Vec::with_capacity(levels.len());
    for i in 0..=last {
        if i == 0 || i == last {
            let band = if i == 0 { 0 } else { last - 1 };
            let wedge: Vec<[f64; 3]> = (0..segments)
                .map(|j| scale3(band_normal(band, half_way[2 * j + 1]), sign))
                .collect();
            let mean = unit3(wedge.iter().fold([0.0; 3], |sum, n| add3(sum, *n)));
            let point = place(i, circle[0]);
            let smooth = wedge.iter().all(|n| dot3(*n, mean) >= POLE_COS);
            let ring: Vec<u32> = if smooth {
                vec![mesh.vertex(point, mean); segments]
            } else {
                wedge.iter().map(|n| mesh.vertex(point, *n)).collect()
            };
            rings.push((ring.clone(), ring));
            continue;
        }
        let (before, after) = (&bands[i - 1], &bands[i]);
        let smooth = before
            .iter()
            .zip(after)
            .all(|(a, b)| dot3(*a, *b) >= CREASE_COS);
        let mut ring = |normal: &dyn Fn(usize) -> [f64; 3]| -> Vec<u32> {
            (0..segments)
                .map(|j| mesh.vertex(place(i, circle[j]), scale3(normal(j), sign)))
                .collect()
        };
        if smooth {
            let shared = ring(&|j| add3(before[j], after[j]));
            rings.push((shared.clone(), shared));
        } else {
            let a = ring(&|j| before[j]);
            let b = ring(&|j| after[j]);
            rings.push((a, b));
        }
    }
    for i in 0..last {
        let (low, high) = (&rings[i].1, &rings[i + 1].0);
        for j in 0..segments {
            let k = (j + 1) % segments;
            let mut face = |[a, b, c]: [u32; 3]| {
                mesh.triangle(if flip { [a, c, b] } else { [a, b, c] }, false);
            };
            if i > 0 {
                let far = if i + 1 == last { high[j] } else { high[k] };
                face([low[j], low[k], far]);
            }
            if i + 1 < last {
                face([low[j], high[k], high[j]]);
            }
        }
    }
    mesh.finish(Front::FacingZ, |p| p)
}
