//! Bending a finished solid in depth: a solid drawn from the front is made
//! deeper at some heights than at others without changing how it looks from
//! the front.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::{unit3, Mesh, MeshError};

/// Heights closer together than this are one.
const SAME: f64 = 1e-7;

/// Scales `mesh` along z by a factor that depends on the height y.
///
/// `profile` lists heights with their factors; between two of them the
/// factor runs straight, and beyond the first and the last it stays. The
/// domain: at least one entry, heights finite and increasing by more than
/// 0.01 each, factors above zero, and a mesh with neither pixel-finish data
/// nor knit coordinates.
///
/// The mesh is cut along each height at which the factor may bend, so its
/// surface follows the profile exactly, and keeps every x and y, its
/// silhouette from the front among them. A closed mesh stays closed.
/// Normals follow the bent surface, smoothed across the bends.
pub fn deepen(mut mesh: Mesh, profile: &[[f64; 2]]) -> Result<Mesh, MeshError> {
    if profile.iter().flatten().any(|v| !v.is_finite()) {
        return Err(MeshError::NonFinite);
    }
    let ordered = profile.windows(2).all(|w| w[1][0] - w[0][0] > 0.01);
    if profile.is_empty() || !ordered || profile.iter().any(|p| p[1] <= 0.0) {
        return Err(MeshError::OutOfRange {
            parameter: "profile",
        });
    }
    if mesh.pixel_finish.is_some() || mesh.knit.is_some() {
        return Err(MeshError::OutOfRange { parameter: "mesh" });
    }
    level(&mut mesh);
    for [height, _] in profile {
        cut(&mut mesh, *height);
    }
    let last = profile.len() - 1;
    let slope = |i: usize| {
        let ([a, p], [b, q]) = (profile[i], profile[i + 1]);
        (q - p) / (b - a)
    };
    // The factor at a height, and how fast it changes there: at a bend, the
    // mean of the two sides.
    let factor = |y: f64| {
        let i = profile.partition_point(|p| p[0] < y - SAME);
        if i > last {
            return (profile[last][1], 0.0);
        }
        let before = if i == 0 { 0.0 } else { slope(i - 1) };
        if (profile[i][0] - y).abs() <= SAME {
            let after = if i == last { 0.0 } else { slope(i) };
            return (profile[i][1], 0.5 * (before + after));
        }
        if i == 0 {
            return (profile[0][1], 0.0);
        }
        (profile[i - 1][1] + before * (y - profile[i - 1][0]), before)
    };
    for (p, n) in mesh.positions.iter_mut().zip(&mut mesh.normals) {
        let (q, change) = factor(p[1]);
        *n = unit3([n[0], n[1] - n[2] * p[2] * change / q, n[2] / q]);
        p[2] *= q;
    }
    Ok(mesh)
}

/// Turns the edges inside the mesh's flat fronts and backs so that they run
/// as level as they can: the fewer heights an edge spans, the fewer cuts
/// cross it. The surface stays what it was, as each pair of triangles whose
/// common edge is turned is flat.
fn level(mesh: &mut Mesh) {
    let flat: Vec<usize> = (0..mesh.triangles.len())
        .filter(|&t| {
            let ahead = |v: &u32| {
                let n = mesh.normals[*v as usize];
                n[0] == 0.0 && n[1] == 0.0
            };
            mesh.triangles[t].iter().all(ahead)
        })
        .collect();
    let at = |v: u32| mesh.positions[v as usize];
    // How far left of the way from a to b the point c lies.
    let left = |a: u32, b: u32, c: u32| {
        let (a, b, c) = (at(a), at(b), at(c));
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let spans = |a: u32, b: u32| (at(a)[1] - at(b)[1]).abs();
    let mut triangles = mesh.triangles.clone();
    for _ in 0..12 {
        // Every edge with the triangle on its left, in a fixed order.
        let mut edges: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        for &t in &flat {
            let [a, b, c] = triangles[t];
            edges.extend([((a, b), t), ((b, c), t), ((c, a), t)]);
        }
        let mut done = BTreeSet::new();
        let mut turned = false;
        for (&(a, b), &t) in &edges {
            let Some(&u) = edges.get(&(b, a)) else {
                continue;
            };
            if done.contains(&t) || done.contains(&u) {
                continue;
            }
            let other = |t: usize| {
                let corners = triangles[t];
                corners.into_iter().find(|v| *v != a && *v != b)
            };
            let (Some(c), Some(d)) = (other(t), other(u)) else {
                continue;
            };
            // Both new triangles must wind as the old ones do, with some
            // area each.
            let sign = left(a, b, c).signum();
            let room = 1e-3 * left(a, b, c).abs().min(left(b, a, d).abs());
            let (one, two) = (sign * left(a, d, c), sign * left(d, b, c));
            if spans(c, d) + 1e-9 < spans(a, b) && one > room && two > room {
                triangles[t] = [a, d, c];
                triangles[u] = [d, b, c];
                done.extend([t, u]);
                turned = true;
            }
        }
        if !turned {
            break;
        }
    }
    mesh.triangles = triangles;
}

/// Cuts every triangle that crosses the height `y` along it. The two
/// triangles at an edge get the same point on it, bit for bit.
fn cut(mesh: &mut Mesh, y: f64) {
    let side: Vec<i8> = mesh
        .positions
        .iter()
        .map(|p| match p[1] - y {
            d if d > SAME => 1,
            d if d < -SAME => -1,
            _ => 0,
        })
        .collect();
    let mut made: HashMap<(u32, u32), u32> = HashMap::new();
    let mut triangles = Vec::with_capacity(mesh.triangles.len());
    let mut tags = Vec::with_capacity(mesh.triangles.len());
    for (t, tag) in std::mem::take(&mut mesh.triangles)
        .into_iter()
        .zip(std::mem::take(&mut mesh.textured_front))
    {
        let sides = t.map(|v| side[v as usize]);
        if !(sides.contains(&1) && sides.contains(&-1)) {
            triangles.push(t);
            tags.push(tag);
            continue;
        }
        for keep in [1, -1] {
            let mut piece: Vec<u32> = Vec::with_capacity(4);
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let (sa, sb) = (sides[k], sides[(k + 1) % 3]);
                if sa != -keep {
                    piece.push(a);
                }
                if sa * sb < 0 {
                    piece.push(
                        *made
                            .entry((a.min(b), a.max(b)))
                            .or_insert_with(|| between(mesh, a, b, y)),
                    );
                }
            }
            let mut push = |t: [u32; 3]| {
                triangles.push(t);
                tags.push(tag);
            };
            match piece[..] {
                [a, b, c] => push([a, b, c]),
                [a, b, c, d] => {
                    // Along the shorter of the two diagonals.
                    let apart = |p: u32, q: u32| {
                        let (p, q) = (mesh.positions[p as usize], mesh.positions[q as usize]);
                        (0..3).map(|k| (p[k] - q[k]) * (p[k] - q[k])).sum::<f64>()
                    };
                    if apart(a, c) <= apart(b, d) {
                        push([a, b, c]);
                        push([a, c, d]);
                    } else {
                        push([a, b, d]);
                        push([b, c, d]);
                    }
                }
                _ => {}
            }
        }
    }
    mesh.triangles = triangles;
    mesh.textured_front = tags;
}

/// Adds the vertex at height `y` on the edge between two vertices.
fn between(mesh: &mut Mesh, a: u32, b: u32, y: f64) -> u32 {
    let (mut a, mut b) = (a as usize, b as usize);
    // From the lower end whichever way round the edge is given, so that
    // copies of its ends give the same point.
    if mesh.positions[a][1] > mesh.positions[b][1] {
        (a, b) = (b, a);
    }
    let (p, q) = (mesh.positions[a], mesh.positions[b]);
    let t = (y - p[1]) / (q[1] - p[1]);
    let mix = |u: f64, v: f64| u + (v - u) * t;
    let (m, n) = (mesh.normals[a], mesh.normals[b]);
    let (g, h) = (mesh.projection[a], mesh.projection[b]);
    mesh.positions.push([mix(p[0], q[0]), y, mix(p[2], q[2])]);
    mesh.normals.push(unit3([0, 1, 2].map(|k| mix(m[k], n[k]))));
    mesh.projection.push([0, 1].map(|k| mix(g[k], h[k])));
    mesh.positions.len() as u32 - 1
}

#[cfg(test)]
mod tests {
    use super::super::{check, extrude, Extrusion, Outline};
    use super::*;

    /// A bent box is closed, faces outward, keeps its front silhouette and
    /// is as deep at each height as its profile says.
    #[test]
    fn a_bent_box_follows_its_profile() {
        let outline =
            Outline::new(&[[-4.0, 0.0], [4.0, 0.0], [4.0, 10.0], [-4.0, 10.0]]).expect("a box");
        let spec = Extrusion {
            depth: 6.0,
            bevel: 0.5,
            bevel_steps: 2,
        };
        let straight = extrude(&outline, &spec).expect("a solid");
        let bent = deepen(straight.clone(), &[[2.0, 1.0], [6.0, 0.5], [8.0, 0.8]]).expect("bends");
        check::watertight(&bent).expect("closed");
        check::outward(&bent).expect("outward");
        let most = |mesh: &Mesh, y: f64| {
            mesh.positions
                .iter()
                .filter(|p| (p[1] - y).abs() < 1e-9)
                .map(|p| p[2])
                .fold(f64::NEG_INFINITY, f64::max)
        };
        assert!((most(&bent, 2.0) - 3.0).abs() < 1e-12);
        assert!((most(&bent, 6.0) - 1.5).abs() < 1e-12);
        assert!((most(&bent, 8.0) - 2.4).abs() < 1e-12);
        for k in 0..2 {
            let widest = |mesh: &Mesh| mesh.positions.iter().map(|p| p[k]).fold(0.0, f64::max);
            assert_eq!(widest(&bent), widest(&straight));
        }
    }

    #[test]
    fn a_profile_out_of_order_is_refused() {
        let outline = Outline::new(&[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]).expect("a triangle");
        let spec = Extrusion {
            depth: 1.0,
            bevel: 0.0,
            bevel_steps: 1,
        };
        let solid = extrude(&outline, &spec).expect("a solid");
        for profile in [&[][..], &[[1.0, 1.0], [0.0, 1.0]], &[[0.0, 0.0]]] {
            assert!(deepen(solid.clone(), profile).is_err(), "{profile:?}");
        }
    }
}
