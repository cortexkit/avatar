//! The silhouette protocol: each corpus genome at its own version, in the
//! neutral mood, seen from the front, against its 2D drawing; and version 4
//! of random genomes, as they are and as lopsided as they get, against
//! version 3 of the same.
//!
//! Both are rastered at [`PX`] pixels on the 2D canvas: the 2D drawing
//! without its ground shadow, a pixel set where its alpha is at least one
//! half, eroded by one pixel so its thinnest strokes drop out; the 3D
//! creature orthographically from the front, each pixel taking the nearest
//! part over it. The silhouettes overlap with a median intersection over union (IoU) of at least
//! [`MEDIAN_IOU`] and a worst of at least [`WORST_IOU`]; no growth covers
//! the face ink; and nothing the 2D paints behind the body shows in front
//! of it.

use avatar_3d::model::Model;
use avatar_3d::sprouts::{self, Source, SCALE};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_sprouts::layout::{DrawOrder, Layout, Version};
use avatar_sprouts::GENOME_LEN;
use avatar_svg::{Mood, RenderTree, Role};

use crate::support::{corpus_cases, median};

/// The raster's edge, in pixels.
const PX: usize = 512;

/// The least median and worst IoU over the corpus.
const MEDIAN_IOU: f64 = 0.95;
const WORST_IOU: f64 = 0.88;

/// The 2D canvas's edge, in canvas units.
const CANVAS: f64 = 240.0;

/// The pixels of `tree` whose alpha is at least one half.
fn mask(tree: &RenderTree) -> Vec<bool> {
    let image =
        rasterize_tree(tree, PX as u32, &ImageOptions::default()).expect("the tree rasterizes");
    image.pixels.chunks(4).map(|p| p[3] >= 128).collect()
}

/// `mask` less every pixel with an unset neighbour across an edge.
fn eroded(mask: &[bool]) -> Vec<bool> {
    let mut out = vec![false; mask.len()];
    for y in 1..PX - 1 {
        for x in 1..PX - 1 {
            let i = y * PX + x;
            out[i] = mask[i] && mask[i - 1] && mask[i + 1] && mask[i - PX] && mask[i + PX];
        }
    }
    out
}

/// The front view of `model`: each pixel's nearest part, if any, and
/// whether the front half of the body alone covers it. In a notch of the
/// outline of a berry a drupelet of the back shows behind a stem, which the
/// drawing has there as well.
fn front(model: &Model) -> (Vec<Option<usize>>, Vec<bool>) {
    let ext = sprouts::extension(model);
    let to_px = |p: [f64; 3]| {
        let k = PX as f64 / CANVAS;
        [
            (p[0] / SCALE + ext.axis) * k,
            (ext.ground - p[1] / SCALE) * k,
            p[2],
        ]
    };
    let mut depth = vec![f64::NEG_INFINITY; PX * PX];
    let mut top = vec![None; PX * PX];
    let mut body = vec![false; PX * PX];
    for (index, part) in model.parts.iter().enumerate() {
        let mesh = &part.mesh;
        let points: Vec<[f64; 3]> = mesh.positions.iter().map(|p| to_px(*p)).collect();
        for t in &mesh.triangles {
            let [a, b, c] = t.map(|i| points[i as usize]);
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area == 0.0 {
                continue;
            }
            let x0 = (a[0].min(b[0]).min(c[0]).floor().max(0.0)) as usize;
            let x1 = (a[0].max(b[0]).max(c[0]).ceil().min(PX as f64 - 1.0)) as usize;
            let y0 = (a[1].min(b[1]).min(c[1]).floor().max(0.0)) as usize;
            let y1 = (a[1].max(b[1]).max(c[1]).ceil().min(PX as f64 - 1.0)) as usize;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let p = [x as f64 + 0.5, y as f64 + 0.5];
                    let wa = ((b[0] - p[0]) * (c[1] - p[1]) - (b[1] - p[1]) * (c[0] - p[0])) / area;
                    let wb = ((c[0] - p[0]) * (a[1] - p[1]) - (c[1] - p[1]) * (a[0] - p[0])) / area;
                    let wc = 1.0 - wa - wb;
                    if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                        continue;
                    }
                    let z = wa * a[2] + wb * b[2] + wc * c[2];
                    let i = y * PX + x;
                    if index == 0 && z >= 0.0 {
                        body[i] = true;
                    }
                    if z > depth[i] {
                        depth[i] = z;
                        top[i] = Some(index);
                    }
                }
            }
        }
    }
    (top, body)
}

/// Whether the 2D paints part `index` of `model` behind the body: a free
/// stem, an organ drawn behind the stems or the body, the coat, a back
/// root.
fn behind(model: &Model, layout: &Layout, index: usize) -> bool {
    let ext = sprouts::extension(model);
    let shoots = layout.shoots(Mood::Neutral);
    match ext.sources[index] {
        Source::Axis { shoot, axis } => !shoots[shoot].axes[axis].welded,
        Source::Organ { shoot, organ } => shoots[shoot].organs[organ].order != DrawOrder::OverBody,
        Source::Coat { .. } => true,
        Source::Root { root, .. } => ext.roots[root].back,
        _ => false,
    }
}

/// What the front view of a creature shares with its 2D drawing.
pub struct Front {
    /// The overlap of the two silhouettes over their union.
    pub iou: f64,
    /// Pixels of the face's ink that something other than the body covers.
    pub covered: usize,
    /// Pixels where something the 2D paints behind the body shows in front
    /// of it.
    pub poke: usize,
}

/// Compares `model`, the creature of `genome` at `version`, with its 2D
/// drawing from the front.
pub fn compare(genome: &[u8; GENOME_LEN], version: Version, model: &Model) -> Front {
    let layout = Layout::from_genome(genome, version);
    let mut tree = match version {
        Version::V1 => avatar_sprouts::render_tree(genome, Mood::Neutral),
        Version::V2 => avatar_sprouts::render_tree_v2(genome, Mood::Neutral),
        Version::V3 => avatar_sprouts::render_tree_v3(genome, Mood::Neutral),
        Version::V4 => avatar_sprouts::render_tree_v4(genome, Mood::Neutral),
    };
    tree.primitives
        .retain(|p| p.role != Some(Role::GroundShadow));
    let drawn = eroded(&mask(&tree));
    let (top, body) = front(model);
    let (mut both, mut either) = (0, 0);
    for (d, t) in drawn.iter().zip(&top) {
        let built = t.is_some();
        both += usize::from(*d && built);
        either += usize::from(*d || built);
    }
    // Growth over the face ink.
    let mut covered = 0;
    if let Some(face) = layout.face_layer(Mood::Neutral, 0, false) {
        for (ink, t) in mask(&face).iter().zip(&top) {
            if *ink && t.is_some_and(|i| i != 0) {
                covered += 1;
            }
        }
    }
    // Parts painted behind the body showing in front of it.
    let mut poke = 0;
    for (i, t) in top.iter().enumerate() {
        if let Some(index) = t {
            if body[i] && *index != 0 && behind(model, &layout, *index) {
                poke += 1;
            }
        }
    }
    Front {
        iou: both as f64 / either.max(1) as f64,
        covered,
        poke,
    }
}

#[test]
fn the_front_view_matches_the_2d_silhouette() {
    let mut ious = Vec::new();
    let mut failures = Vec::new();
    let mut report = Vec::new();
    for (case, model) in corpus_cases() {
        let Front { iou, covered, poke } = compare(&case.genome, case.version, model);
        ious.push(iou);
        report.push(format!(
            "{}\tIoU {iou:.4}\tface covered {covered}\tpoke-through {poke}",
            case.label
        ));
        if covered > 0 || poke > 0 {
            failures.push(format!(
                "{}: {covered} face pixels covered, {poke} pixels poke through",
                case.label
            ));
        }
    }
    let middle = median(ious.clone());
    let worst = ious.iter().copied().fold(1.0, f64::min);
    println!("{}", report.join("\n"));
    println!("IoU median {middle:.4}, worst {worst:.4}");
    assert!(middle >= MEDIAN_IOU, "median IoU {middle}");
    assert!(worst >= WORST_IOU, "worst IoU {worst}");
    assert!(failures.is_empty(), "{failures:#?}");
}
