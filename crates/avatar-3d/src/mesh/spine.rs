//! Tubes swept along a spine in the plane, as a limb drawn in 2D is built
//! in depth: an elliptical cross-section that follows the spine's
//! half-widths, closed at the root by a shallow dome and at the tip by a
//! rounded point.

use super::{
    add3, count, dot2, dot3, face_cross, length, plus_zero, scale3, sub2, unit2, unit3,
    unit_circle, Mesh, MeshError, Solid, AREA_EPSILON,
};

/// The root dome's depth along the spine, over the root's half-width: a
/// shallow cap, because the root lies inside the body it grows from.
pub const ROOT_DOME: f64 = 0.35;

/// How far the tip reaches past the spine's last point, over the last
/// half-width: as far as a 2D limb's pointed end reaches.
pub const TIP_LENGTH: f64 = 1.0;

/// How pointed the tip is, from 0 for a half ellipsoid toward 1 for a
/// sharper point: at the fraction `sin ψ` of the way to the tip's end, the
/// cross-section is `cos ψ·(1 − TIP_POINT·sin² ψ)` of the last half-width.
pub const TIP_POINT: f64 = 0.25;

/// How [`spine_tube`] sweeps a tube.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpineTube<'a> {
    /// The spine in the plane z = 0, from root to tip: at least two points,
    /// each different from the one before, turning by less than 90 degrees
    /// at each point.
    pub spine: &'a [[f64; 2]],
    /// The half-width across the spine at each spine point, all positive but
    /// the last, which may be 0: the tube then ends in a pole at the spine's
    /// last point, for a spine that has the shape of its tip in it.
    /// Neighbouring cross-sections must not cross where the spine bends.
    pub half_widths: &'a [f64],
    /// The cross-section's half-depth along z over its half-width.
    pub thickness: f64,
    /// Points round each cross-section: a multiple of 4, at least 8. The
    /// root dome and the tip each take a quarter as many rings.
    pub segments: u32,
}

/// Sweeps a closed tube along a spine; see [`SpineTube`].
///
/// Each spine point carries an elliptical cross-section square to the
/// spine, its half-width across the spine in the plane and its half-depth
/// along z, centred on z = 0. The cross-section's points are spaced evenly
/// in the direction their surface faces. Before the root, a half ellipsoid
/// [`ROOT_DOME`] times the root's half-width deep closes the tube; past the
/// tip, a rounded point [`TIP_LENGTH`] times the last half-width long ends
/// at a pole, or, with a last half-width of 0, the spine's last point is
/// that pole. Normals are the area-weighted mean of the faces round each
/// vertex, and the poles face along the spine. Each triangle whose face
/// normal has z > 0 is tagged textured front, and projection coordinates
/// are each vertex's (x, y). The solid's rough vertices are the tip's pole
/// and the ring where the root dome meets the tube.
pub fn spine_tube(spec: &SpineTube) -> Result<Solid, MeshError> {
    let spine = spec.spine;
    if spine.len() < 2 {
        return Err(MeshError::TooFewPoints { needed: 2 });
    }
    if spec.half_widths.len() != spine.len() {
        return Err(MeshError::OutOfRange {
            parameter: "half_widths",
        });
    }
    if spine.iter().flatten().any(|v| !v.is_finite()) {
        return Err(MeshError::NonFinite);
    }
    for (i, w) in spec.half_widths.iter().enumerate() {
        length(*w, "half_widths", 0.0, i + 1 == spine.len())?;
    }
    let thickness = length(spec.thickness, "thickness", 0.0, false)?;
    let segments = count(spec.segments, "segments", 8, 4)?;
    for i in 1..spine.len() {
        if spine[i] == spine[i - 1] {
            return Err(MeshError::RepeatedPoint { index: i });
        }
    }
    let steps: Vec<[f64; 2]> = spine.windows(2).map(|w| unit2(sub2(w[1], w[0]))).collect();
    for i in 1..steps.len() {
        if dot2(steps[i - 1], steps[i]) <= 0.0 {
            return Err(MeshError::PathTooSharp { index: i });
        }
    }
    // Each spine point's direction: the step there at the ends, and the
    // bisector of the steps either side elsewhere.
    let n = spine.len();
    let along: Vec<[f64; 2]> = (0..n)
        .map(|i| match i {
            0 => steps[0],
            i if i == n - 1 => steps[n - 2],
            i => unit2([steps[i - 1][0] + steps[i][0], steps[i - 1][1] + steps[i][1]]),
        })
        .collect();
    let across = |t: [f64; 2]| [-t[1], t[0], 0.0];
    let widths = spec.half_widths;
    for i in 0..n - 1 {
        for side in [1.0, -1.0] {
            let a = add3(lift(spine[i]), scale3(across(along[i]), side * widths[i]));
            let b = add3(
                lift(spine[i + 1]),
                scale3(across(along[i + 1]), side * widths[i + 1]),
            );
            let step = [b[0] - a[0], b[1] - a[1]];
            if dot2(step, steps[i]) <= 0.0 {
                return Err(MeshError::PathTooSharp { index: i });
            }
        }
    }

    // The cross-section: the unit ellipse with half-depth `thickness`, at
    // points whose normals turn by equal steps.
    let circle = unit_circle(segments);
    let k2 = thickness * thickness;
    let section: Vec<[f64; 2]> = circle
        .iter()
        .map(|&[sin, cos]| {
            let l = (cos * cos + k2 * sin * sin).sqrt();
            [cos / l, k2 * sin / l]
        })
        .collect();
    // Quarter turns in `quarter` steps, for the dome's and tip's profiles.
    let quarter = segments / 4;
    let turn = unit_circle(segments);

    let mut stations = Vec::new();
    let (root, tip) = (lift(spine[0]), lift(spine[n - 1]));
    let (root_dir, tip_dir) = (lift(along[0]), lift(along[n - 1]));
    let (w0, w1) = (widths[0], widths[n - 1]);
    // The root dome: a half ellipsoid, depth `dome` along the spine and
    // radius `w0`, with rings at equal steps of its meridian ellipse's
    // angle: they crowd toward the rim, where the dome turns fastest.
    let dome = ROOT_DOME * w0;
    stations.push(Station::Pole(
        add3(root, scale3(root_dir, -dome)),
        scale3(root_dir, -1.0),
    ));
    for m in (1..quarter).rev() {
        let [sin, cos] = turn[m];
        stations.push(Station::Ring {
            centre: add3(root, scale3(root_dir, -dome * sin)),
            across: across(along[0]),
            radius: w0 * cos,
        });
    }
    let (rings, tip_rings) = if w1 > 0.0 {
        (n, &turn[1..quarter])
    } else {
        (n - 1, &[][..])
    };
    for i in 0..rings {
        stations.push(Station::Ring {
            centre: lift(spine[i]),
            across: across(along[i]),
            radius: widths[i],
        });
    }
    let reach = TIP_LENGTH * w1;
    for &[sin, cos] in tip_rings {
        stations.push(Station::Ring {
            centre: add3(tip, scale3(tip_dir, reach * sin)),
            across: across(along[n - 1]),
            radius: w1 * cos * (1.0 - TIP_POINT * sin * sin),
        });
    }
    stations.push(Station::Pole(add3(tip, scale3(tip_dir, reach)), tip_dir));

    // Vertices, station by station, and the faces between neighbours.
    let mut positions = Vec::new();
    let mut pole_normals = Vec::new();
    let mut starts = Vec::new();
    let rim_station = quarter;
    let mut rough = Vec::new();
    for (s, station) in stations.iter().enumerate() {
        starts.push(positions.len() as u32);
        match *station {
            Station::Pole(p, facing) => {
                pole_normals.push((positions.len(), facing));
                positions.push(p);
                rough.push(s == stations.len() - 1);
            }
            Station::Ring {
                centre,
                across,
                radius,
            } => {
                for e in &section {
                    let offset = add3(scale3(across, e[0]), [0.0, 0.0, e[1]]);
                    positions.push(add3(centre, scale3(offset, radius)));
                    rough.push(s == rim_station);
                }
            }
        }
    }
    let mut triangles = Vec::new();
    for s in 0..stations.len() - 1 {
        let (a, b) = (starts[s], starts[s + 1]);
        for k in 0..segments as u32 {
            let k1 = (k + 1) % segments as u32;
            match (&stations[s], &stations[s + 1]) {
                (Station::Pole(..), _) => triangles.push([a, b + k1, b + k]),
                (_, Station::Pole(..)) => triangles.push([a + k, a + k1, b]),
                _ => {
                    triangles.push([a + k, a + k1, b + k1]);
                    triangles.push([a + k, b + k1, b + k]);
                }
            }
        }
    }
    if u32::try_from(positions.len()).is_err() {
        return Err(MeshError::TooLarge);
    }

    let faces: Vec<[f64; 3]> = triangles
        .iter()
        .map(|t| face_cross(&positions, *t))
        .collect();
    let mut sums = vec![[0.0; 3]; positions.len()];
    for (t, face) in triangles.iter().zip(&faces) {
        for v in t {
            sums[*v as usize] = add3(sums[*v as usize], *face);
        }
    }
    let mut normals: Vec<[f64; 3]> = sums.into_iter().map(unit3).collect();
    for (v, facing) in pole_normals {
        normals[v] = facing;
    }
    if positions
        .iter()
        .chain(&normals)
        .flatten()
        .any(|v| !v.is_finite())
    {
        return Err(MeshError::NonFinite);
    }
    let mut textured_front = Vec::with_capacity(triangles.len());
    for face in &faces {
        if 0.5 * dot3(*face, *face).sqrt() < AREA_EPSILON {
            return Err(MeshError::Degenerate);
        }
        textured_front.push(face[2] > 0.0);
    }
    Ok(Solid {
        mesh: Mesh {
            projection: positions.iter().map(|p| [p[0], p[1]]).collect(),
            positions: positions.into_iter().map(plus_zero).collect(),
            normals: normals.into_iter().map(plus_zero).collect(),
            triangles,
            textured_front,
            pixel_finish: None,
            knit: None,
        },
        rough,
    })
}

/// One station along the tube: a pole, with the way it faces, or a ring.
enum Station {
    Pole([f64; 3], [f64; 3]),
    Ring {
        centre: [f64; 3],
        across: [f64; 3],
        radius: f64,
    },
}

fn lift(p: [f64; 2]) -> [f64; 3] {
    [p[0], p[1], 0.0]
}
