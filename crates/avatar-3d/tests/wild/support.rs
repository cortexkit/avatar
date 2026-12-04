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
