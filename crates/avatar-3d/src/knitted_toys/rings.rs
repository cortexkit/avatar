//! Closed surfaces made of rings, as a crocheted part is worked in rounds:
//! each round a loop of points, a pole where the knitting starts or
//! closes. Every solid of a 3D toy is one of these, so each of its
//! vertices knows its place in the knitting.

use avatar_svg::wild::math;

use crate::mesh::{KnitCoord, Mesh, MeshError, AREA_EPSILON, CREASE_COS};

/// How much further along its diagonals than an ellipse the fullest round
/// reaches: a superellipse of exponent 2.5 reaches 1.0718 times as far.
/// A round of fullness `f` reaches `1 + FULLNESS · f · (2 s c)²` times as
/// far as an ellipse at the point (s, c) of its turn.
pub(super) const FULLNESS: f64 = 0.0718;

/// What one round of a surface is.
#[derive(Clone, Debug)]
pub(super) enum Shape {
    /// One point: where the knitting starts or closes.
    Pole([f64; 3]),
    /// A loop of points, the same number in every loop of the surface,
    /// running the same way round in every loop.
    Loop(Vec<[f64; 3]>),
}

/// One round with its place in the knitting.
#[derive(Clone, Debug)]
pub(super) struct Ring {
    pub shape: Shape,
    /// The round's row, counted from where the knitting starts.
    pub row: f64,
    /// The round's length in rows.
    pub perimeter: f64,
}

/// The sine and cosine of each of `n` columns' angles round a round, `n` a
/// multiple of 4: column k lies at `−π + 2πk/n`, so column 0 is the back
/// and column n/2 the front. Only the first quadrant is evaluated; the rest
/// follow by exact symmetry, so a round symmetric about its middle plane
/// is so bit for bit.
pub(super) fn columns(n: usize) -> Vec<[f64; 2]> {
    let q = n / 4;
    let quarter: Vec<f64> = (0..=q)
        .map(|j| match j {
            0 => 0.0,
            j if j == q => 1.0,
            j => math::sin(std::f64::consts::FRAC_PI_2 * j as f64 / q as f64),
        })
        .collect();
    (0..n)
        .map(|k| {
            let (s, c) = (quarter[k % q], quarter[q - k % q]);
            // The turn from the front, θ = 2πk/n, then half a turn on.
            let [sin, cos] = match k / q {
                0 => [s, c],
                1 => [c, -s],
                2 => [-s, -c],
                _ => [-c, s],
            };
            [-sin + 0.0, -cos + 0.0]
        })
        .collect()
}

/// A loop round `centre` across `u` and in depth `v` (unit vectors):
/// `a` across, `front` deep toward +`v` and `back` toward −`v`, of
/// fullness `full`.
pub(super) fn loop_of(
    centre: [f64; 3],
    u: [f64; 3],
    v: [f64; 3],
    [a, front, back]: [f64; 3],
    full: f64,
    table: &[[f64; 2]],
) -> Vec<[f64; 3]> {
    table
        .iter()
        .map(|&[s, c]| {
            let k = 1.0 + FULLNESS * full * (2.0 * s * c) * (2.0 * s * c);
            let b = if c >= 0.0 { front } else { back };
            let (x, y) = (a * s * k, b * c * k);
            [
                centre[0] + u[0] * x + v[0] * y,
                centre[1] + u[1] * x + v[1] * y,
                centre[2] + u[2] * x + v[2] * y,
            ]
            .map(|p| p + 0.0)
        })
        .collect()
}

/// The length of an ellipse of half-axes `a` and `b` (Ramanujan's).
pub(super) fn ellipse_perimeter(a: f64, b: f64) -> f64 {
    let (a, b) = (a.abs(), b.abs());
    std::f64::consts::PI * (3.0 * (a + b) - ((3.0 * a + b) * (a + 3.0 * b)).max(0.0).sqrt())
}

/// The closed surface `rings` make, from the first ring to the last, both
/// poles: each loop joined to the next by a band of quads, each pole to
/// its loop by a fan. Its triangles face out whichever way the rings run;
/// when they had to be turned over, each loop's angles run the other way
/// round, so seen from outside a stitch keeps its sides. Normals are the
/// area-weighted mean of the faces at each vertex. `canvas` gives each
/// rest position's projection coordinate. The mesh carries knit
/// coordinates when `knit` is set; no triangle is tagged textured front.
pub(super) fn surface(
    rings: &[Ring],
    knit: bool,
    canvas: &dyn Fn([f64; 3]) -> [f64; 2],
) -> Result<Mesh, MeshError> {
    let n = rings
        .iter()
        .find_map(|r| match &r.shape {
            Shape::Loop(points) => Some(points.len()),
            Shape::Pole(_) => None,
        })
        .ok_or(MeshError::TooFewPoints { needed: 3 })?;
    let poles = |r: &Ring| matches!(r.shape, Shape::Pole(_));
    if rings.len() < 3 || !poles(&rings[0]) || !poles(&rings[rings.len() - 1]) || n < 3 {
        return Err(MeshError::TooFewPoints { needed: 3 });
    }
    let mut positions: Vec<[f64; 3]> = Vec::new();
    let mut coords: Vec<KnitCoord> = Vec::new();
    let mut first = Vec::with_capacity(rings.len());
    for ring in rings {
        first.push(positions.len());
        match &ring.shape {
            Shape::Pole(p) => {
                positions.push(*p);
                coords.push(KnitCoord {
                    angle: 0.5,
                    row: ring.row,
                    perimeter: ring.perimeter,
                });
            }
            Shape::Loop(points) => {
                if points.len() != n {
                    return Err(MeshError::OutOfRange {
                        parameter: "points per loop",
                    });
                }
                for (k, p) in points.iter().enumerate() {
                    positions.push(*p);
                    coords.push(KnitCoord {
                        angle: k as f64 / n as f64,
                        row: ring.row,
                        perimeter: ring.perimeter,
                    });
                }
            }
        }
    }
    if positions.iter().flatten().any(|v| !v.is_finite()) {
        return Err(MeshError::NonFinite);
    }
    let index = |v: usize| u32::try_from(v).map_err(|_| MeshError::TooLarge);
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    for i in 0..rings.len() - 1 {
        let (a0, b0) = (first[i], first[i + 1]);
        match (&rings[i].shape, &rings[i + 1].shape) {
            (Shape::Loop(_), Shape::Loop(_)) => {
                // Each quad is split along the diagonal its mirror image's
                // is, so a band symmetric about its middle plane is split
                // symmetrically: the first half of the columns one way,
                // the second half the other.
                for j in 0..n {
                    let k = (j + 1) % n;
                    let (a, b, c, d) = (a0 + j, a0 + k, b0 + j, b0 + k);
                    if 2 * j < n {
                        triangles.push([index(a)?, index(b)?, index(c)?]);
                        triangles.push([index(b)?, index(d)?, index(c)?]);
                    } else {
                        triangles.push([index(a)?, index(d)?, index(c)?]);
                        triangles.push([index(a)?, index(b)?, index(d)?]);
                    }
                }
            }
            (Shape::Pole(_), Shape::Loop(_)) => {
                for j in 0..n {
                    let k = (j + 1) % n;
                    triangles.push([index(a0)?, index(b0 + k)?, index(b0 + j)?]);
                }
            }
            (Shape::Loop(_), Shape::Pole(_)) => {
                for j in 0..n {
                    let k = (j + 1) % n;
                    triangles.push([index(a0 + j)?, index(a0 + k)?, index(b0)?]);
                }
            }
            (Shape::Pole(_), Shape::Pole(_)) => {
                return Err(MeshError::TooFewPoints { needed: 3 });
            }
        }
    }
    let cross = |t: &[u32; 3]| {
        let [a, b, c] = t.map(|i| positions[i as usize]);
        let (u, v) = (sub(b, a), sub(c, a));
        [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ]
    };
    let volume: f64 = triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| positions[i as usize]);
            let n = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            a[0] * n[0] + a[1] * n[1] + a[2] * n[2]
        })
        .sum();
    if volume < 0.0 {
        for t in &mut triangles {
            t.swap(1, 2);
        }
        // Column k becomes column n − k; a pole's half turn stays put.
        for c in &mut coords {
            let k = (c.angle * n as f64).round() as usize;
            c.angle = ((2 * n - k) % n) as f64 / n as f64;
            if k * 2 == n {
                c.angle = 0.5;
            }
        }
    }
    let mut faces = Vec::with_capacity(triangles.len());
    for t in &triangles {
        let f = cross(t);
        let area = 0.5 * (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
        if area.is_nan() || area < AREA_EPSILON {
            return Err(MeshError::Degenerate);
        }
        faces.push(f);
    }
    // Each corner's normal is the area-weighted mean of the faces round its
    // vertex that turn from its own face by less than the mesh module's
    // crease angle, so a sharp edge (a felt layer's rim, where a stub meets
    // its sole) keeps one normal on each side; corners whose normals agree
    // share a vertex.
    //
    // The faces round vertex v are `incident[starts[v]..starts[v + 1]]`, in
    // the triangles' order.
    let mut starts = vec![0_usize; positions.len() + 1];
    for &v in triangles.iter().flatten() {
        starts[v as usize + 1] += 1;
    }
    for v in 0..positions.len() {
        starts[v + 1] += starts[v];
    }
    let mut filled = starts.clone();
    let mut incident = vec![0_usize; 3 * triangles.len()];
    for (t, tri) in triangles.iter().enumerate() {
        for &v in tri {
            incident[filled[v as usize]] = t;
            filled[v as usize] += 1;
        }
    }
    let units: Vec<[f64; 3]> = faces
        .iter()
        .map(|f| {
            let l = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
            [f[0] / l, f[1] / l, f[2] / l]
        })
        .collect();
    let mut out_positions: Vec<[f64; 3]> = Vec::with_capacity(positions.len());
    let mut normals: Vec<[f64; 3]> = Vec::with_capacity(positions.len());
    let mut out_coords: Vec<KnitCoord> = Vec::with_capacity(positions.len());
    // The copies made so far of each vertex, one for each normal its corners
    // have: the last one made, and for each copy the one made before it.
    const NONE: u32 = u32::MAX;
    let mut last_copy = vec![NONE; positions.len()];
    let mut copy_before: Vec<u32> = Vec::with_capacity(positions.len());
    for (t, tri) in triangles.iter_mut().enumerate() {
        for slot in tri.iter_mut() {
            let v = *slot;
            let mut n = [0.0; 3];
            for &u in &incident[starts[v as usize]..starts[v as usize + 1]] {
                let agree = units[u][0] * units[t][0]
                    + units[u][1] * units[t][1]
                    + units[u][2] * units[t][2];
                if agree >= CREASE_COS {
                    for k in 0..3 {
                        n[k] += faces[u][k];
                    }
                }
            }
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if l.is_nan() || l == 0.0 {
                return Err(MeshError::Degenerate);
            }
            let n = [n[0] / l, n[1] / l, n[2] / l].map(|x| x + 0.0);
            let bits = n.map(f64::to_bits);
            let mut at = last_copy[v as usize];
            while at != NONE && normals[at as usize].map(f64::to_bits) != bits {
                at = copy_before[at as usize];
            }
            if at == NONE {
                at = index(out_positions.len())?;
                copy_before.push(last_copy[v as usize]);
                last_copy[v as usize] = at;
                out_positions.push(positions[v as usize]);
                normals.push(n);
                out_coords.push(coords[v as usize]);
            }
            *slot = at;
        }
    }
    let positions = out_positions;
    let coords = out_coords;
    let projection = positions.iter().map(|p| canvas(*p)).collect();
    Ok(Mesh {
        textured_front: vec![false; triangles.len()],
        projection,
        positions,
        normals,
        triangles,
        pixel_finish: None,
        knit: knit.then_some(coords),
    })
}

pub(super) fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(super) fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(super) fn scale(a: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub(super) fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(super) fn length(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// `a` scaled to unit length, or `None` for a vector too short to have a
/// direction.
pub(super) fn unit(a: [f64; 3]) -> Option<[f64; 3]> {
    let l = length(a);
    (l > 1e-12).then(|| scale(a, 1.0 / l))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::check;

    /// A ball of `n` columns from a pole at the top to a pole at the
    /// bottom, its rings running down or, with `up`, up.
    fn ball(n: usize, up: bool) -> Vec<Ring> {
        let table = columns(n);
        let mut rings = vec![Ring {
            shape: Shape::Pole([0.0, 1.0, 0.0]),
            row: 0.0,
            perimeter: 0.0,
        }];
        for k in 1..8 {
            let t = k as f64 / 8.0;
            let y = 1.0 - 2.0 * t;
            let r = (1.0 - y * y).sqrt();
            rings.push(Ring {
                shape: Shape::Loop(loop_of(
                    [0.0, y, 0.0],
                    [1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0],
                    [r, r, r],
                    0.5,
                    &table,
                )),
                row: k as f64,
                perimeter: 6.0 * r,
            });
        }
        rings.push(Ring {
            shape: Shape::Pole([0.0, -1.0, 0.0]),
            row: 8.0,
            perimeter: 0.0,
        });
        if up {
            rings.reverse();
        }
        rings
    }

    /// A surface is closed and faces out whichever way its rings run, and
    /// its knit coordinates follow the rings.
    #[test]
    fn a_ball_is_sound_either_way_round() {
        for up in [false, true] {
            let mesh = surface(&ball(16, up), true, &|p| [p[0], -p[1]]).expect("a ball");
            check::watertight(&mesh).expect("watertight");
            check::outward(&mesh).expect("outward");
            check::mirror_exact(&mesh, 0.0).expect("mirror-exact");
            let knit = mesh.knit.as_ref().expect("knit coordinates");
            assert_eq!(knit.len(), mesh.positions.len());
            assert!(knit.iter().all(|k| (0.0..1.0).contains(&k.angle)));
        }
    }

    /// The columns run from the back through the right (seen from +z, with
    /// −x as the across direction) to the front at half the turn, and are
    /// symmetric bit for bit.
    #[test]
    fn the_columns_are_exactly_symmetric() {
        let table = columns(24);
        assert_eq!(table[0], [0.0, -1.0]);
        assert_eq!(table[12], [0.0, 1.0]);
        for k in 1..24 {
            assert_eq!(table[k][0], -table[24 - k][0]);
            assert_eq!(table[k][1], table[24 - k][1]);
        }
    }
}
