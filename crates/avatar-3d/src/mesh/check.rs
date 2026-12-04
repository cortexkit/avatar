//! Soundness checks of finished meshes. They are public so that a
//! builder's tests can hold its own solids to the standard the mesh
//! module's tests hold inflated solids and spine tubes to. Each returns a
//! description of the first failure it finds.

use std::collections::{HashMap, HashSet};

use super::{cross3, dot3, sub3, unit3, Inflation, Mesh, Region, Solid};

/// The cosine of 1 degree: the smallest angle a triangle may have.
const COS_1: f64 = 0.999_847_695_156_391_3;
/// The cosine of 20 degrees.
const COS_20: f64 = 0.939_692_620_785_908_4;
/// The cosine of 30 degrees.
const COS_30: f64 = 0.866_025_403_784_438_6;

/// Vertices at bit-for-bit equal positions taken as one: each vertex's
/// index among the distinct positions.
pub fn weld(mesh: &Mesh) -> Vec<usize> {
    let mut ids = HashMap::new();
    mesh.positions
        .iter()
        .map(|p| {
            let next = ids.len();
            *ids.entry(p.map(f64::to_bits)).or_insert(next)
        })
        .collect()
}

/// The triangles along each undirected edge of the welded mesh, keyed by
/// the edge's two welded vertices in increasing order, with whether each
/// runs along the edge from the smaller vertex to the larger.
type EdgeUses = HashMap<(usize, usize), Vec<(usize, bool)>>;

/// The [`EdgeUses`] of `mesh`, or why it has none: a triangle whose
/// corners weld together.
fn edge_uses(mesh: &Mesh) -> Result<EdgeUses, String> {
    let ids = weld(mesh);
    let mut edges = EdgeUses::new();
    for (t, corners) in mesh.triangles.iter().enumerate() {
        let [a, b, c] = corners.map(|i| ids[i as usize]);
        if a == b || b == c || c == a {
            return Err(format!("triangle {t} has two corners at one position"));
        }
        for (p, q) in [(a, b), (b, c), (c, a)] {
            edges
                .entry((p.min(q), p.max(q)))
                .or_default()
                .push((t, p < q));
        }
    }
    Ok(edges)
}

/// Watertight: every undirected edge of the welded mesh lies in exactly two
/// triangles, which run along it in opposite directions.
pub fn watertight(mesh: &Mesh) -> Result<(), String> {
    let mut edges: Vec<_> = edge_uses(mesh)?.into_iter().collect();
    edges.sort_unstable();
    for (edge, uses) in edges {
        if uses.len() != 2 || uses[0].1 == uses[1].1 {
            return Err(format!(
                "welded edge {edge:?} is used by {} triangles {uses:?}",
                uses.len()
            ));
        }
    }
    Ok(())
}

/// The volume the mesh encloses, positive when its triangles face out.
pub fn signed_volume(mesh: &Mesh) -> f64 {
    mesh.triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
            dot3(a, cross3(b, c)) / 6.0
        })
        .sum()
}

fn face_normal(mesh: &Mesh, t: usize) -> [f64; 3] {
    let [a, b, c] = mesh.triangles[t].map(|i| mesh.positions[i as usize]);
    cross3(sub3(b, a), sub3(c, a))
}

/// Outward: the signed volume is positive, and each vertex normal points
/// into the open half-space every triangle at that vertex faces.
pub fn outward(mesh: &Mesh) -> Result<(), String> {
    let volume = signed_volume(mesh);
    if volume.is_nan() || volume <= 0.0 {
        return Err(format!("the signed volume is {volume}"));
    }
    for t in 0..mesh.triangles.len() {
        let face = face_normal(mesh, t);
        for v in mesh.triangles[t] {
            let n = mesh.normals[v as usize];
            let agreement = dot3(n, face);
            if agreement.is_nan() || agreement <= 0.0 {
                let p = mesh.positions[v as usize];
                return Err(format!(
                    "vertex {v} at {p:?} has normal {n:?} against triangle {t}'s {:?}",
                    unit3(face)
                ));
            }
        }
    }
    Ok(())
}

/// Well shaped: every triangle's area is at least a millionth of the
/// squared diagonal of the mesh's bounding box, and every angle at least
/// 1 degree.
pub fn well_shaped(mesh: &Mesh) -> Result<(), String> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in &mesh.positions {
        for axis in 0..3 {
            lo[axis] = lo[axis].min(p[axis]);
            hi[axis] = hi[axis].max(p[axis]);
        }
    }
    let diagonal = sub3(hi, lo);
    let least = 1e-6 * dot3(diagonal, diagonal);
    for (t, corners) in mesh.triangles.iter().enumerate() {
        let p = corners.map(|i| mesh.positions[i as usize]);
        let area = 0.5 * dot3(face_normal(mesh, t), face_normal(mesh, t)).sqrt();
        if area.is_nan() || area < least {
            return Err(format!(
                "triangle {t} at {p:?} has area {area}, below {least}"
            ));
        }
        for corner in 0..3 {
            let u = sub3(p[(corner + 1) % 3], p[corner]);
            let v = sub3(p[(corner + 2) % 3], p[corner]);
            let cos = dot3(u, v) / (dot3(u, u) * dot3(v, v)).sqrt();
            if cos.is_nan() || cos > COS_1 {
                return Err(format!(
                    "triangle {t} at {p:?} has an angle under 1 degree (cosine {cos})"
                ));
            }
        }
    }
    Ok(())
}

/// The positions of a triangle's corners as bits, rotated to start at the
/// least, so that a triangle matches itself whichever corner it is listed
/// from.
fn canonical(corners: [[u64; 3]; 3]) -> [[u64; 3]; 3] {
    let first = (0..3).min_by_key(|i| corners[*i]).unwrap_or(0);
    [0, 1, 2].map(|k| corners[(first + k) % 3])
}

/// The bits of the point (2·axis − x, y, z), with a zero x written +0.
fn reflect(axis: f64, p: [f64; 3]) -> [u64; 3] {
    [2.0 * axis - p[0], p[1], p[2]].map(|v| (v + 0.0).to_bits())
}

/// Each triangle of `from` has a partner in `to` at its reflected
/// positions with its winding reversed, and each vertex one at its
/// reflected position.
fn mirrored_into(from: &Mesh, to: &Mesh, axis: f64) -> Result<(), String> {
    let points: HashSet<[u64; 3]> = to
        .positions
        .iter()
        .map(|p| p.map(|v| (v + 0.0).to_bits()))
        .collect();
    for (v, p) in from.positions.iter().enumerate() {
        if !points.contains(&reflect(axis, *p)) {
            return Err(format!("vertex {v} at {p:?} has no mirror image"));
        }
    }
    let triangles: HashSet<[[u64; 3]; 3]> = to
        .triangles
        .iter()
        .map(|t| canonical(t.map(|i| to.positions[i as usize].map(|v| (v + 0.0).to_bits()))))
        .collect();
    for (t, corners) in from.triangles.iter().enumerate() {
        let [a, b, c] = corners.map(|i| reflect(axis, from.positions[i as usize]));
        if !triangles.contains(&canonical([a, c, b])) {
            return Err(format!("triangle {t} has no mirror image"));
        }
    }
    Ok(())
}

/// Mirror-exact: every vertex (x, y, z) has a partner at exactly
/// (2·axis − x, y, z), and every triangle a partner at its corners' mirror
/// images, wound the other way.
pub fn mirror_exact(mesh: &Mesh, axis: f64) -> Result<(), String> {
    mirrored_into(mesh, mesh, axis)
}

/// Two meshes are exact mirror images of each other across x = axis, each
/// vertex and triangle of either having its partner in the other.
pub fn mirror_pair_exact(a: &Mesh, b: &Mesh, axis: f64) -> Result<(), String> {
    mirrored_into(a, b, axis)?;
    mirrored_into(b, a, axis)
}

/// Every vertex keeps within `cap`: z at most its front value and −z at
/// most its back value at the vertex's (x, y).
pub fn within_cap(mesh: &Mesh, cap: &dyn Fn([f64; 2]) -> [f64; 2]) -> Result<(), String> {
    for (v, p) in mesh.positions.iter().enumerate() {
        let [front, back] = cap([p[0], p[1]]);
        if p[2] > front || -p[2] > back {
            return Err(format!(
                "vertex {v} at {p:?} passes the cap [{front}, {back}]"
            ));
        }
    }
    Ok(())
}

/// For each triangle, the triangles sharing an edge with it in the welded
/// mesh.
fn neighbours(mesh: &Mesh) -> Result<Vec<Vec<usize>>, String> {
    let mut out = vec![Vec::new(); mesh.triangles.len()];
    let mut edges: Vec<_> = edge_uses(mesh)?.into_iter().collect();
    edges.sort_unstable();
    for (_, uses) in edges {
        for &(t, _) in &uses {
            for &(u, _) in &uses {
                if t != u {
                    out[t].push(u);
                }
            }
        }
    }
    Ok(out)
}

fn cos_between(a: [f64; 3], b: [f64; 3]) -> f64 {
    dot3(a, b) / (dot3(a, a) * dot3(b, b)).sqrt()
}

/// Smooth, for a solid from [`inflate`](super::inflate) of `region` by
/// `spec`, leaving out every triangle with a corner the solid flags as
/// rough (see [`Solid::rough`]):
/// - an interior triangle, whose corners all lie at least three cells
///   inside the region's outline and above the base, turns by at most 30
///   degrees from each triangle sharing an edge with it;
/// - every other triangle with no corner on the base plane faces within 20
///   degrees of the mean of its corners' normals.
///
/// Returns how many triangles were interior.
pub fn smooth_inflated(solid: &Solid, region: &Region, spec: &Inflation) -> Result<usize, String> {
    let mesh = &solid.mesh;
    let reach = 3.0 * spec.cell;
    let interior: Vec<bool> = mesh
        .positions
        .iter()
        .map(|p| {
            let xy = [p[0], p[1]];
            region.contains(xy)
                && region.distance_to_outline(xy) >= reach
                && spec.base.is_none_or(|base| base - p[1] >= reach)
        })
        .collect();
    let neighbours = neighbours(mesh)?;
    let rough = |t: usize| mesh.triangles[t].iter().any(|v| solid.rough[*v as usize]);
    let mut count = 0;
    for (t, corners) in mesh.triangles.iter().enumerate() {
        if rough(t) {
            continue;
        }
        let face = face_normal(mesh, t);
        if corners.iter().all(|v| interior[*v as usize]) {
            count += 1;
            for &u in &neighbours[t] {
                if rough(u) {
                    continue;
                }
                let cos = cos_between(face, face_normal(mesh, u));
                if cos.is_nan() || cos < COS_30 {
                    return Err(format!(
                        "interior triangle {t} turns from triangle {u} by more than 30 degrees (cosine {cos})"
                    ));
                }
            }
        } else if spec.base.is_none_or(|base| {
            corners
                .iter()
                .all(|v| mesh.positions[*v as usize][1] != base)
        }) {
            let mean = corners
                .iter()
                .fold([0.0; 3], |s, v| super::add3(s, mesh.normals[*v as usize]));
            let cos = cos_between(face, mean);
            if cos.is_nan() || cos < COS_20 {
                let p = corners.map(|v| mesh.positions[v as usize]);
                return Err(format!(
                    "triangle {t} at {p:?} faces more than 20 degrees from its corners' normals (cosine {cos})"
                ));
            }
        }
    }
    Ok(count)
}

/// Smooth, for a tube from [`spine_tube`](super::spine_tube): every
/// triangle without a rough corner turns by at most 30 degrees from each
/// triangle sharing an edge with it that has none either.
pub fn smooth_tube(solid: &Solid) -> Result<(), String> {
    let mesh = &solid.mesh;
    let neighbours = neighbours(mesh)?;
    let rough = |t: usize| mesh.triangles[t].iter().any(|v| solid.rough[*v as usize]);
    for (t, around) in neighbours.iter().enumerate() {
        if rough(t) {
            continue;
        }
        for &u in around {
            if rough(u) {
                continue;
            }
            let cos = cos_between(face_normal(mesh, t), face_normal(mesh, u));
            if cos.is_nan() || cos < COS_30 {
                return Err(format!(
                    "triangle {t} turns from triangle {u} by more than 30 degrees (cosine {cos})"
                ));
            }
        }
    }
    Ok(())
}
