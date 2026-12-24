//! Islands: bits of a mesh that come apart from the rest of it. Inflating
//! a stretch of an outline thinner than the grid it is inflated on, such
//! as the tapering tip of a tentacle welded into a tentacled body or of a
//! tapering tail, can leave a row of small closed islands beyond the end
//! of the solid that touch nothing. They are leftovers of the grid, not
//! anything the 2D drawing has, so each island that does not touch its
//! host is left out of the mesh ([`leave_out`]); resting on the floor does
//! not count as touching.
//!
//! All of this works in canvas units, before the creature is leaned and
//! moved to model space.

use crate::mesh::{Mesh, Solid};

/// How near an island must come to its host to count as touching it, in
/// canvas units.
pub const REACH: f64 = 1.0;

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// The triangles of `mesh` joined into sets by shared corners, given each
/// vertex's id: one set per island, the largest first, then by their first
/// triangle.
fn group(mesh: &Mesh, id: &[usize], ids: usize) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..ids).collect();
    for tri in &mesh.triangles {
        let [a, b, c] = tri.map(|v| root(&mut parent, id[v as usize]));
        parent[b] = a;
        let (a, c) = (root(&mut parent, a), root(&mut parent, c));
        parent[c] = a;
    }
    let mut first: Vec<Option<usize>> = vec![None; ids];
    let mut out: Vec<Vec<usize>> = Vec::new();
    for (t, tri) in mesh.triangles.iter().enumerate() {
        let r = root(&mut parent, id[tri[0] as usize]);
        let k = *first[r].get_or_insert_with(|| {
            out.push(Vec::new());
            out.len() - 1
        });
        out[k].push(t);
    }
    out.sort_by(|a, b| b.len().cmp(&a.len()).then(a[0].cmp(&b[0])));
    out
}

/// The islands of `mesh`: its triangles in sets that share corners, with
/// vertices at exactly the same position counted as one, so a floor cap's
/// copied rim joins the solid it closes. The largest comes first, then by
/// their first triangle.
pub(crate) fn islands(mesh: &Mesh) -> Vec<Vec<usize>> {
    let n = mesh.positions.len();
    let by_index: Vec<usize> = (0..n).collect();
    let sets = group(mesh, &by_index, n);
    if sets.len() <= 1 {
        return sets;
    }
    // Weld by exact position: sort the vertices by position and give
    // each run of equal positions one id.
    let key = |v: usize| mesh.positions[v].map(|c| (c + 0.0).to_bits());
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&v| key(v));
    let mut id = vec![0; n];
    let mut ids = 0;
    for (k, &v) in order.iter().enumerate() {
        if k > 0 && key(order[k - 1]) != key(v) {
            ids += 1;
        }
        id[v] = ids;
    }
    group(mesh, &id, ids + 1)
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The squared distance from `p` to the triangle `abc`, by the closest
/// point on it (Ericson, Real-Time Collision Detection, 5.1.5).
fn distance_squared(p: [f64; 3], [a, b, c]: [[f64; 3]; 3]) -> f64 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    let at = |o: [f64; 3], d: [f64; 3], t: f64| [o[0] + t * d[0], o[1] + t * d[1], o[2] + t * d[2]];
    let closest = if d1 <= 0.0 && d2 <= 0.0 {
        a
    } else {
        let bp = sub(p, b);
        let (d3, d4) = (dot(ab, bp), dot(ac, bp));
        let cp = sub(p, c);
        let (d5, d6) = (dot(ab, cp), dot(ac, cp));
        let vc = d1 * d4 - d3 * d2;
        let vb = d5 * d2 - d1 * d6;
        let va = d3 * d6 - d5 * d4;
        if d3 >= 0.0 && d4 <= d3 {
            b
        } else if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            at(a, ab, d1 / (d1 - d3))
        } else if d6 >= 0.0 && d5 <= d6 {
            c
        } else if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            at(a, ac, d2 / (d2 - d6))
        } else if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
            at(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)))
        } else {
            let denom = 1.0 / (va + vb + vc);
            let (v, w) = (vb * denom, vc * denom);
            [
                a[0] + ab[0] * v + ac[0] * w,
                a[1] + ab[1] * v + ac[1] * w,
                a[2] + ab[2] * v + ac[2] * w,
            ]
        }
    };
    let d = sub(p, closest);
    dot(d, d)
}

/// Whether `p` lies inside the closed solid triangles `tris` of `mesh`
/// make up: the ray from it toward +z crosses them an odd number of times.
fn inside(p: [f64; 3], mesh: &Mesh, tris: &[usize]) -> bool {
    let mut crossings = 0;
    for &t in tris {
        let [a, b, c] = mesh.triangles[t].map(|v| mesh.positions[v as usize]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area == 0.0 {
            continue;
        }
        let wa = ((b[0] - p[0]) * (c[1] - p[1]) - (b[1] - p[1]) * (c[0] - p[0])) / area;
        let wb = ((c[0] - p[0]) * (a[1] - p[1]) - (c[1] - p[1]) * (a[0] - p[0])) / area;
        let wc = 1.0 - wa - wb;
        if wa < 0.0 || wb < 0.0 || wc < 0.0 {
            continue;
        }
        if wa * a[2] + wb * b[2] + wc * c[2] > p[2] {
            crossings += 1;
        }
    }
    crossings % 2 == 1
}

/// The vertices triangles `tris` of `mesh` use, each once, in order.
fn vertices(mesh: &Mesh, tris: &[usize]) -> Vec<usize> {
    let mut out: Vec<usize> = tris
        .iter()
        .flat_map(|&t| mesh.triangles[t])
        .map(|v| v as usize)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Whether some vertex of triangles `tris` of `mesh` lies inside the
/// closed solid triangles `host_tris` of `host` make up, or within
/// [`REACH`] of its surface.
fn reaches(mesh: &Mesh, tris: &[usize], host: &Mesh, host_tris: &[usize]) -> bool {
    let reach = REACH * REACH;
    vertices(mesh, tris).into_iter().any(|v| {
        let p = mesh.positions[v];
        inside(p, host, host_tris)
            || host_tris.iter().any(|&t| {
                let corners = host.triangles[t].map(|i| host.positions[i as usize]);
                distance_squared(p, corners) <= reach
            })
    })
}

/// Whether island `tris` of `mesh` touches the host triangles `host_tris`
/// of `host`: some vertex of either lies inside the other or within
/// [`REACH`] of its surface.
pub(crate) fn touches(mesh: &Mesh, tris: &[usize], host: &Mesh, host_tris: &[usize]) -> bool {
    reaches(mesh, tris, host, host_tris) || reaches(host, host_tris, mesh, tris)
}

/// Leaves the islands `apart` (each a set of triangles) out of `solid`:
/// their triangles go, and so do the vertices no other triangle uses, with
/// their normals, projection coordinates, rough flags and pixel-finish
/// data; the rest keep their order.
pub(crate) fn leave_out(solid: &mut Solid, apart: &[&Vec<usize>]) {
    if apart.is_empty() {
        return;
    }
    let mut gone = vec![false; solid.mesh.triangles.len()];
    for island in apart {
        for &t in island.iter() {
            gone[t] = true;
        }
    }
    let mesh = &mut solid.mesh;
    let mut used = vec![false; mesh.positions.len()];
    for (t, tri) in mesh.triangles.iter().enumerate() {
        if !gone[t] {
            tri.iter().for_each(|&v| used[v as usize] = true);
        }
    }
    // Each kept vertex's new index.
    let mut index = vec![u32::MAX; used.len()];
    let mut next = 0;
    for (v, &keep) in used.iter().enumerate() {
        if keep {
            index[v] = next;
            next += 1;
        }
    }
    let kept_triangles: Vec<bool> = gone.iter().map(|g| !g).collect();
    kept(&mut mesh.positions, &used);
    kept(&mut mesh.normals, &used);
    kept(&mut mesh.projection, &used);
    if let Some(directions) = &mut mesh.pixel_finish {
        kept(directions, &used);
    }
    if let Some(knit) = &mut mesh.knit {
        kept(knit, &used);
    }
    if solid.rough.len() == used.len() {
        kept(&mut solid.rough, &used);
    }
    let mesh = &mut solid.mesh;
    kept(&mut mesh.textured_front, &kept_triangles);
    kept(&mut mesh.triangles, &kept_triangles);
    for tri in &mut mesh.triangles {
        *tri = tri.map(|v| index[v as usize]);
    }
}

/// `list` with only the entries whose flag in `keep` is set, in order.
fn kept<T>(list: &mut Vec<T>, keep: &[bool]) {
    let mut at = 0;
    list.retain(|_| {
        at += 1;
        keep[at - 1]
    });
}
