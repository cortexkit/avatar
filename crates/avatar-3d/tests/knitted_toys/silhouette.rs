//! The silhouette protocol: each corpus genome at its own version, in the
//! neutral mood, its 2D toy drawn at a detail size of 256 pixels, seen from
//! the front against its 2D drawing.
//!
//! Both are rastered at [`PX`] pixels on the 2D frame: the 2D drawing
//! without its ground shadow (the neutral mood draws no mood mark), a pixel
//! set where its alpha is at least one half, eroded by one pixel so its
//! thinnest strokes drop out; the 3D toy orthographically from the front,
//! each pixel taking the nearest part over it. The silhouettes overlap with
//! a median intersection over union (IoU) of at least [`MEDIAN_IOU`] and a
//! worst of at least [`WORST_IOU`]; no part but the face's own surfaces
//! covers the face's ink; and nothing the 2D paints behind a piece shows in
//! front of it within the piece's own silhouette.
//!
//! The face's own surfaces are the face piece, the snout and the mounted
//! eyes' balls and bumps. An eye bump is drawn behind the body in 2D, its
//! eye painted over the body; in 3D the eye lies on the bump's front, so
//! the bump comes through the body where its eye is, and is left out of the
//! behind-the-piece count.

use avatar_3d::knitted_toys::{self, Source, SCALE};
use avatar_3d::model::Model;
use avatar_knitted_toys::layout::{Layout, PartKind, Version};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_svg::{Mood, RenderTree, Role};

use crate::support::{corpus_cases, median};

/// The raster's edge, in pixels.
const PX: usize = 512;

/// The least median and worst IoU over the corpus.
const MEDIAN_IOU: f64 = 0.95;
const WORST_IOU: f64 = 0.88;

/// The 2D frame's edge, in canvas units.
const CANVAS: f64 = 200.0;

/// The detail size the 2D toy is drawn at.
const DETAIL: u32 = 256;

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

/// The front view of `model`: each pixel's nearest part, if any, and for
/// each part the pixels it covers.
fn front(model: &Model) -> (Vec<Option<usize>>, Vec<Vec<f32>>) {
    let ext = knitted_toys::extension(model);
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
    let mut covers = vec![vec![f32::NEG_INFINITY; PX * PX]; model.parts.len()];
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
                    covers[index][i] = covers[index][i].max(z as f32);
                    if z > depth[i] {
                        depth[i] = z;
                        top[i] = Some(index);
                    }
                }
            }
        }
    }
    (top, covers)
}

/// The model parts that carry the face: the face piece, the snout and the
/// mounted eyes' balls and bumps.
fn face_owners(model: &Model) -> Vec<usize> {
    let ext = knitted_toys::extension(model);
    let mut out = vec![ext.face];
    out.extend(ext.snout);
    out.extend(ext.eyes.iter().map(|e| e.part));
    out
}

/// The 2D draw order of each model part.
fn draw_orders(model: &Model, layout: &Layout) -> Vec<usize> {
    knitted_toys::extension(model)
        .sources
        .iter()
        .map(|s| match s {
            Source::Piece(k) => layout.pieces()[*k].draw_order,
            Source::Part(k) => layout.parts()[*k].draw_order,
            _ => usize::MAX,
        })
        .collect()
}

#[test]
fn the_front_view_matches_the_2d_silhouette() {
    let mut ious = Vec::new();
    let mut failures = Vec::new();
    let mut report = Vec::new();
    for (case, model) in corpus_cases() {
        let layout = case.layout();
        let ext = knitted_toys::extension(model);
        let mut tree = match case.version {
            Version::V1 => {
                avatar_knitted_toys::render_tree(&case.genome, Mood::Neutral, Some(DETAIL))
            }
            Version::V2 => {
                avatar_knitted_toys::render_tree_v2(&case.genome, Mood::Neutral, Some(DETAIL))
            }
            Version::V3 => {
                avatar_knitted_toys::render_tree_v3(&case.genome, Mood::Neutral, Some(DETAIL))
            }
            Version::V4 => {
                avatar_knitted_toys::render_tree_v4(&case.genome, Mood::Neutral, Some(DETAIL))
            }
        };
        tree.primitives
            .retain(|p| p.role != Some(Role::GroundShadow));
        let drawn = eroded(&mask(&tree));
        let (top, covers) = front(model);
        let (mut both, mut either) = (0, 0);
        for (d, t) in drawn.iter().zip(&top) {
            let built = t.is_some();
            both += usize::from(*d && built);
            either += usize::from(*d || built);
        }
        let iou = both as f64 / either.max(1) as f64;
        ious.push(iou);
        let owners = face_owners(model);
        // A part over the face's ink.
        let mut covered = 0;
        let mut what: std::collections::BTreeMap<String, usize> = Default::default();
        let face = layout
            .face_layer(Mood::Neutral, DETAIL, 0, false)
            .expect("a face");
        for (ink, t) in mask(&face).iter().zip(&top) {
            if *ink && t.is_some_and(|i| !owners.contains(&i)) {
                covered += 1;
                *what
                    .entry(format!(
                        "{} over the face",
                        model.parts[t.unwrap_or(0)].name
                    ))
                    .or_default() += 1;
            }
        }
        // Parts the 2D paints behind a piece showing in front of it.
        let orders = draw_orders(model, &layout);
        let mut poke = 0;
        let bumps: Vec<usize> = ext
            .parts
            .iter()
            .filter(|p| p.kind == PartKind::EyeBump)
            .map(|p| p.part)
            .collect();
        for &piece in &ext.pieces {
            for (i, t) in top.iter().enumerate() {
                if let Some(index) = t {
                    if covers[piece][i] > f32::NEG_INFINITY
                        && *index != piece
                        && orders[*index] < orders[piece]
                        && !bumps.contains(index)
                    {
                        poke += 1;
                        let key = format!(
                            "{} in front of {}",
                            model.parts[*index].name, model.parts[piece].name
                        );
                        if !what.contains_key(&key) {
                            // Where it first shows, and how far in front.
                            let k = CANVAS / PX as f64;
                            println!(
                                "  {} {key}: first at canvas ({:.1}, {:.1}), {:.2} units in front",
                                case.label,
                                (i % PX) as f64 * k,
                                (i / PX) as f64 * k,
                                (covers[*index][i] - covers[piece][i]) / SCALE as f32
                            );
                        }
                        *what.entry(key).or_default() += 1;
                    }
                }
            }
        }
        report.push(format!(
            "{}\tIoU {iou:.4}\tface covered {covered}\tpoke-through {poke}\t{what:?}",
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
