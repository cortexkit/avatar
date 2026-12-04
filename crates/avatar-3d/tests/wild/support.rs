//! Measurements the Wild tests share: the pinned genomes, front
//! silhouettes, the face sampling rule and depths through the body.

// Each test file uses only part of this module.
#![allow(dead_code)]

use avatar_3d::mesh::{Mesh, Region};
use avatar_3d::model::{facing, Facing, Model};
use avatar_3d::wild::{self, SCALE};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_svg::wild::layout::FaceCanvas;
use avatar_svg::wild::{mouth_y_for, probe_genome, Generation, Layout, GENOME_LEN};
use avatar_svg::{Mood, RenderTree};

use crate::meshes;

pub type Genome = Box<[u8; GENOME_LEN]>;

/// The canvas units a Wild creature is drawn on.
pub const CANVAS: usize = 240;

/// The corpus genomes, then probe genomes 0 to 63, labelled.
pub fn cases() -> Vec<(String, Genome)> {
    meshes::corpus()
        .into_iter()
        .map(|(id, genome)| (format!("corpus/{id}"), genome))
        .chain((0..meshes::PROBES).map(|s| (format!("probe/{s}"), Box::new(probe_genome(s)))))
        .collect()
}

/// A genome's version 3 layout.
pub fn layout(genome: &[u8; GENOME_LEN]) -> Layout {
    Layout::from_genome(genome, Generation::V3).expect("version 3 has a layout")
}

/// A genome's model at version 3 with the given options.
pub fn model(genome: &[u8; GENOME_LEN], options: avatar_3d::model::BuildOptions) -> Model {
    wild::build_with(genome, Generation::V3, options).expect("every pinned genome builds")
}

/// The canvas point a model point lies in front of.
pub fn to_canvas(model: &Model, p: [f64; 3]) -> [f64; 2] {
    let cut = wild::extension(model).cut;
    [p[0] / SCALE + wild::AXIS, cut - p[1] / SCALE]
}

/// Fills a mask of `CANVAS` × `CANVAS` pixels whose centres lie in a
/// triangle given in canvas units.
fn fill_triangle(mask: &mut [bool], t: [[f64; 2]; 3]) {
    let area =
        (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0]);
    if area == 0.0 {
        return;
    }
    let lo_x = t
        .iter()
        .map(|p| p[0])
        .fold(f64::INFINITY, f64::min)
        .floor()
        .max(0.0) as usize;
    let hi_x = t
        .iter()
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max)
        .ceil()
        .min(CANVAS as f64) as usize;
    let lo_y = t
        .iter()
        .map(|p| p[1])
        .fold(f64::INFINITY, f64::min)
        .floor()
        .max(0.0) as usize;
    let hi_y = t
        .iter()
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max)
        .ceil()
        .min(CANVAS as f64) as usize;
    for j in lo_y..hi_y {
        for i in lo_x..hi_x {
            let p = [i as f64 + 0.5, j as f64 + 0.5];
            if barycentric(t, p).is_some() {
                mask[j * CANVAS + i] = true;
            }
        }
    }
}

/// The barycentric weights of `p` in triangle `t`, or `None` outside it.
pub fn barycentric(t: [[f64; 2]; 3], p: [f64; 2]) -> Option<[f64; 3]> {
    let [a, b, c] = t;
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if area == 0.0 {
        return None;
    }
    let wa = ((b[0] - p[0]) * (c[1] - p[1]) - (b[1] - p[1]) * (c[0] - p[0])) / area;
    let wb = ((c[0] - p[0]) * (a[1] - p[1]) - (c[1] - p[1]) * (a[0] - p[0])) / area;
    let wc = 1.0 - wa - wb;
    (wa >= 0.0 && wb >= 0.0 && wc >= 0.0).then_some([wa, wb, wc])
}

/// The model's orthographic front silhouette at rest, every part, mapped
/// to canvas units and rastered one pixel per unit.
pub fn silhouette_3d(model: &Model) -> Vec<bool> {
    let mut mask = vec![false; CANVAS * CANVAS];
    for part in &model.parts {
        for t in &part.mesh.triangles {
            let corners = t.map(|i| to_canvas(model, part.mesh.positions[i as usize]));
            fill_triangle(&mut mask, corners);
        }
    }
    mask
}

/// The 2D body-and-limbs mask without the outline stroke: the body
/// outline and every layered limb's outline filled under the non-zero
/// rule, one pixel per unit.
pub fn silhouette_2d(layout: &Layout) -> Vec<bool> {
    let mut mask = vec![false; CANVAS * CANVAS];
    let mut fill = |ring: &[(f64, f64)]| {
        let region = Region::new(&[ring.iter().map(|&(x, y)| [x, y]).collect()]).expect("a ring");
        for j in 0..CANVAS {
            let y = j as f64 + 0.5;
            for [a, b] in region.spans_across(y) {
                for (i, m) in mask[j * CANVAS..(j + 1) * CANVAS].iter_mut().enumerate() {
                    let x = i as f64 + 0.5;
                    if a <= x && x < b {
                        *m = true;
                    }
                }
            }
        }
    };
    fill(layout.outline());
    for limb in layout.drawn_limbs().filter(|l| !l.welded) {
        fill(&limb.outline);
    }
    mask
}

/// Intersection over union of two masks.
pub fn iou(a: &[bool], b: &[bool]) -> f64 {
    let both = a.iter().zip(b).filter(|(x, y)| **x && **y).count();
    let either = a.iter().zip(b).filter(|(x, y)| **x || **y).count();
    both as f64 / either as f64
}

/// The rest normal's z at canvas point `p` of the body's front, by the
/// face sampling rule: the barycentric mean of the vertex normals of the
/// front-facing body triangle whose projection holds `p`, the frontmost
/// where several do; `None` where none does.
pub fn front_normal_z(mesh: &Mesh, p: [f64; 2]) -> Option<f64> {
    let mut best: Option<(f64, f64)> = None;
    for (t, corners) in mesh.triangles.iter().enumerate() {
        if facing(mesh, t) != Facing::Front {
            continue;
        }
        let proj = corners.map(|i| mesh.projection[i as usize]);
        let Some(w) = barycentric(proj, p) else {
            continue;
        };
        let z: f64 = (0..3)
            .map(|k| w[k] * mesh.positions[corners[k] as usize][2])
            .sum();
        let nz: f64 = (0..3)
            .map(|k| w[k] * mesh.normals[corners[k] as usize][2])
            .sum();
        if best.is_none_or(|(bz, _)| z > bz) {
            best = Some((z, nz));
        }
    }
    best.map(|(_, nz)| nz)
}

/// For each pixel of the face canvas at `px` pixels a side, the rest
/// normal's z at its centre ([`front_normal_z`]), row by row.
pub fn face_grid(mesh: &Mesh, canvas: FaceCanvas, px: u32) -> Vec<Option<f64>> {
    let mut out: Vec<Option<(f64, f64)>> = vec![None; (px * px) as usize];
    let step = f64::from(canvas.extent) / f64::from(px);
    let origin = [f64::from(canvas.origin.0), f64::from(canvas.origin.1)];
    for (t, corners) in mesh.triangles.iter().enumerate() {
        if facing(mesh, t) != Facing::Front {
            continue;
        }
        let proj = corners.map(|i| mesh.projection[i as usize]);
        let to_px = |v: f64, o: f64| (v - o) / step;
        let lo_x = proj
            .iter()
            .map(|p| to_px(p[0], origin[0]))
            .fold(f64::INFINITY, f64::min);
        let hi_x = proj
            .iter()
            .map(|p| to_px(p[0], origin[0]))
            .fold(f64::NEG_INFINITY, f64::max);
        let lo_y = proj
            .iter()
            .map(|p| to_px(p[1], origin[1]))
            .fold(f64::INFINITY, f64::min);
        let hi_y = proj
            .iter()
            .map(|p| to_px(p[1], origin[1]))
            .fold(f64::NEG_INFINITY, f64::max);
        let n = f64::from(px);
        let (i0, i1) = (lo_x.floor().max(0.0) as usize, hi_x.ceil().min(n) as usize);
        let (j0, j1) = (lo_y.floor().max(0.0) as usize, hi_y.ceil().min(n) as usize);
        for j in j0..j1 {
            for i in i0..i1 {
                let p = [
                    origin[0] + (i as f64 + 0.5) * step,
                    origin[1] + (j as f64 + 0.5) * step,
                ];
                let Some(w) = barycentric(proj, p) else {
                    continue;
                };
                let z: f64 = (0..3)
                    .map(|k| w[k] * mesh.positions[corners[k] as usize][2])
                    .sum();
                let nz: f64 = (0..3)
                    .map(|k| w[k] * mesh.normals[corners[k] as usize][2])
                    .sum();
                let cell = &mut out[j * px as usize + i];
                if cell.is_none_or(|(bz, _)| z > bz) {
                    *cell = Some((z, nz));
                }
            }
        }
    }
    out.into_iter().map(|c| c.map(|(_, nz)| nz)).collect()
}

/// Rasters a canvas tree moved onto the face canvas at `px`.
pub fn face_raster(canvas: FaceCanvas, tree: &RenderTree, px: u32) -> Vec<u8> {
    rasterize_tree(&canvas.place(tree), px, &ImageOptions::default())
        .expect("a face tree rasterizes")
        .pixels
}

/// How a face drawing sits on the body by the face sampling rule: its ink
/// pixels, and how many of them have a rest normal z of at least `least`.
pub fn ink_on_surface(
    pixels: &[u8],
    mask: &[u8],
    grid: &[Option<f64>],
    least: f64,
) -> (usize, usize) {
    let (mut ink, mut ok) = (0, 0);
    for (k, nz) in grid.iter().enumerate() {
        if pixels[4 * k + 3] > 0 && mask[4 * k + 3] > 0 {
            ink += 1;
            if nz.is_some_and(|z| z >= least) {
                ok += 1;
            }
        }
    }
    (ink, ok)
}

/// The centres of the drawn eyes, and of the mouth when it is drawn, in
/// canvas units.
pub fn feature_centres(layout: &Layout) -> (Vec<[f64; 2]>, Option<[f64; 2]>) {
    let Some(p) = layout.placement() else {
        return (Vec::new(), None);
    };
    let eyes = vec![[p.fx - p.ipd, p.eye_y], [p.fx + p.ipd, p.eye_y]];
    let mouth = p.mouth_fits.then(|| {
        let pivot = mouth_y_for(p.eye_y, p.r);
        let line = p.eye_y + 0.15 * p.r / 0.085;
        [p.fx, pivot + (line - pivot) * layout.face_style().mouth_d]
    });
    (eyes, mouth)
}

/// The mesh's depth front to back along the line through model point
/// (x, y): the largest z less the least where triangles cover the point.
pub fn depth_through(mesh: &Mesh, p: [f64; 2]) -> Option<f64> {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for corners in &mesh.triangles {
        let t = corners.map(|i| {
            let q = mesh.positions[i as usize];
            [q[0], q[1]]
        });
        // The weights do not depend on the winding.
        let Some(w) = barycentric(t, p) else {
            continue;
        };
        let z: f64 = (0..3)
            .map(|k| w[k] * mesh.positions[corners[k] as usize][2])
            .sum();
        lo = lo.min(z);
        hi = hi.max(z);
    }
    (hi >= lo).then_some(hi - lo)
}

/// Every mood.
pub fn moods() -> [Mood; 7] {
    avatar_small_robots::MOODS
}

/// The intersection over union of two masks over the rows whose centres
/// lie above canvas height `cut`.
pub fn iou_above(a: &[bool], b: &[bool], cut: f64) -> f64 {
    let rows = ((cut - 0.5).ceil().max(0.0) as usize).min(CANVAS);
    let n = rows * CANVAS;
    iou(&a[..n], &b[..n])
}

/// A creature's front silhouette against its 2D one: the IoU over the
/// whole canvas, and over the rows above its ground cut, since the flat
/// base is a deliberate change from the 2D outline.
pub fn silhouette_ious(model: &Model, layout: &Layout) -> (f64, f64) {
    let (s3, s2) = (silhouette_3d(model), silhouette_2d(layout));
    let cut = wild::extension(model).cut;
    (iou(&s3, &s2), iou_above(&s3, &s2, cut))
}

/// A creature listed as an exception to a threshold, with the value it
/// measured, which it may not fall below.
pub fn floor_of(exceptions: &[(&str, f64)], label: &str) -> Option<f64> {
    exceptions
        .iter()
        .find(|(l, _)| *l == label)
        .map(|(_, v)| *v)
}

fn face_cross(mesh: &Mesh, t: usize) -> [f64; 3] {
    let [a, b, c] = mesh.triangles[t].map(|i| mesh.positions[i as usize]);
    let (u, v) = (
        [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
        [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
    );
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

fn cos_between(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    dot / ((a[0] * a[0] + a[1] * a[1] + a[2] * a[2]) * (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]))
        .sqrt()
}

/// For each triangle, the triangles sharing an edge with it once
/// vertices at bit-for-bit equal positions are taken as one.
fn neighbours(mesh: &Mesh) -> Vec<Vec<usize>> {
    let mut ids = std::collections::HashMap::new();
    let welded: Vec<usize> = mesh
        .positions
        .iter()
        .map(|p| {
            let next = ids.len();
            *ids.entry(p.map(f64::to_bits)).or_insert(next)
        })
        .collect();
    let mut edges: std::collections::BTreeMap<(usize, usize), Vec<usize>> = Default::default();
    for (t, c) in mesh.triangles.iter().enumerate() {
        let [a, b, d] = c.map(|i| welded[i as usize]);
        for (p, q) in [(a, b), (b, d), (d, a)] {
            edges.entry((p.min(q), p.max(q))).or_default().push(t);
        }
    }
    let mut out = vec![Vec::new(); mesh.triangles.len()];
    for uses in edges.values() {
        for &t in uses {
            out[t].extend(uses.iter().copied().filter(|u| *u != t));
        }
    }
    out
}

/// How many triangles break the smoothness rules [`avatar_3d::mesh::check::smooth_inflated`]
/// applies to an inflated solid, which stops at the first: an interior
/// triangle turning more than 30 degrees from a neighbour, or another
/// triangle off the base facing more than 20 degrees from its corners'
/// normals, rough corners left out as there.
pub fn rough_triangles_inflated(
    solid: &avatar_3d::mesh::Solid,
    region: &Region,
    cell: f64,
    base: f64,
) -> usize {
    let mesh = &solid.mesh;
    let reach = 3.0 * cell;
    let interior: Vec<bool> = mesh
        .positions
        .iter()
        .map(|p| {
            let xy = [p[0], p[1]];
            region.contains(xy) && region.distance_to_outline(xy) >= reach && base - p[1] >= reach
        })
        .collect();
    let around = neighbours(mesh);
    let rough = |t: usize| mesh.triangles[t].iter().any(|v| solid.rough[*v as usize]);
    let mut count = 0;
    for (t, corners) in mesh.triangles.iter().enumerate() {
        if rough(t) {
            continue;
        }
        let face = face_cross(mesh, t);
        let bad = if corners.iter().all(|v| interior[*v as usize]) {
            around[t]
                .iter()
                .any(|&u| !rough(u) && cos_between(face, face_cross(mesh, u)) < COS_30)
        } else if corners
            .iter()
            .all(|v| mesh.positions[*v as usize][1] != base)
        {
            let mean = corners.iter().fold([0.0; 3], |s, v| {
                let n = mesh.normals[*v as usize];
                [s[0] + n[0], s[1] + n[1], s[2] + n[2]]
            });
            cos_between(face, mean) < COS_20
        } else {
            false
        };
        count += usize::from(bad);
    }
    count
}

/// How many triangles of a tube turn more than 30 degrees from a
/// neighbour, rough corners left out, as [`avatar_3d::mesh::check::smooth_tube`] judges them.
pub fn rough_triangles_tube(solid: &avatar_3d::mesh::Solid) -> usize {
    let mesh = &solid.mesh;
    let around = neighbours(mesh);
    let rough = |t: usize| mesh.triangles[t].iter().any(|v| solid.rough[*v as usize]);
    (0..mesh.triangles.len())
        .filter(|&t| {
            !rough(t)
                && around[t].iter().any(|&u| {
                    !rough(u) && cos_between(face_cross(mesh, t), face_cross(mesh, u)) < COS_30
                })
        })
        .count()
}

/// How many triangles [`avatar_3d::mesh::check::well_shaped`] would refuse:
/// smaller than a millionth of the squared diagonal of the mesh's box, or
/// with an angle under 1 degree.
pub fn slivers(mesh: &Mesh) -> usize {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in &mesh.positions {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let d = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let least = 1e-6 * (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
    (0..mesh.triangles.len())
        .filter(|&t| {
            let f = face_cross(mesh, t);
            let area = 0.5 * (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
            let p = mesh.triangles[t].map(|i| mesh.positions[i as usize]);
            let thin = (0..3).any(|c| {
                let (a, b, o) = (p[(c + 1) % 3], p[(c + 2) % 3], p[c]);
                let cos = cos_between(
                    [a[0] - o[0], a[1] - o[1], a[2] - o[2]],
                    [b[0] - o[0], b[1] - o[1], b[2] - o[2]],
                );
                cos.is_nan() || cos > COS_1
            });
            area.is_nan() || area < least || thin
        })
        .count()
}

/// The cosine of 1 degree.
const COS_1: f64 = 0.999_847_695_156_391_3;

/// The volume a closed mesh encloses, positive when it faces out.
pub fn signed_volume(mesh: &Mesh) -> f64 {
    avatar_3d::mesh::check::signed_volume(mesh)
}

/// How many vertex normals point against a triangle at the vertex, which
/// [`avatar_3d::mesh::check::outward`] allows none of.
pub fn inward_normals(mesh: &Mesh) -> usize {
    let mut bad = vec![false; mesh.positions.len()];
    for t in 0..mesh.triangles.len() {
        let face = face_cross(mesh, t);
        for v in mesh.triangles[t] {
            let n = mesh.normals[v as usize];
            let agreement = n[0] * face[0] + n[1] * face[1] + n[2] * face[2];
            if agreement.is_nan() || agreement <= 0.0 {
                bad[v as usize] = true;
            }
        }
    }
    bad.iter().filter(|b| **b).count()
}

/// The cosine of 20 degrees.
const COS_20: f64 = 0.939_692_620_785_908_4;
/// The cosine of 30 degrees.
const COS_30: f64 = 0.866_025_403_784_438_6;
