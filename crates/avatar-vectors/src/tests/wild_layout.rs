//! Rastered checks of the Wild layout (`avatar_svg::wild::layout`), which
//! need a rasterizer that `avatar-svg` itself does not depend on. The
//! layout's face box is worked out from drawing geometry; these checks hold
//! it, and the face and talking drawings, against the pixels resvg draws.
//! "Corpus genomes" are the Wild reference corpus's genomes drawn at
//! version 3, whatever version their corpus rows pin.

use std::collections::BTreeSet;

use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_svg::wild::layout::{Bounds, Layout};
use avatar_svg::wild::{mood, probe_genome, Generation};
use avatar_svg::RenderTree;

use super::wild::{frozen_vectors, read_genome, WildVector};

/// The image edge every check rasters at, in pixels, over the whole
/// 240-unit canvas.
const SIZE_PX: u32 = 256;

/// The layouts of the corpus genomes, each named by its project id. Only
/// rows at versions 1 to 3 are read, which draw the 13 reference genomes.
fn corpus() -> Vec<(String, Layout)> {
    let ids: BTreeSet<String> = frozen_vectors()
        .into_iter()
        .filter(WildVector::before_version_4)
        .map(|row| row.project_id)
        .collect();
    assert_eq!(ids.len(), 13, "the wild corpus has thirteen genomes");
    ids.into_iter()
        .map(|id| {
            let layout =
                Layout::from_genome(&read_genome(&id), Generation::V3).expect("a version 3 layout");
            (id, layout)
        })
        .collect()
}

/// The alpha of every pixel of `tree` rastered at [`SIZE_PX`], rows top
/// first.
fn alpha(tree: &RenderTree) -> Vec<u8> {
    let image = rasterize_tree(tree, SIZE_PX, &ImageOptions::default()).expect("the tree rasters");
    let (pixels, _) = image.pixels.as_chunks::<4>();
    pixels.iter().map(|pixel| pixel[3]).collect()
}

/// Whether pixel `index` of a [`SIZE_PX`] raster of the canvas overlaps
/// `bounds`, given in canvas units.
fn overlaps(index: usize, bounds: Bounds) -> bool {
    let unit = 240.0 / f64::from(SIZE_PX);
    let size = SIZE_PX as usize;
    let (x, y) = ((index % size) as f64 * unit, (index / size) as f64 * unit);
    x + unit > bounds.left && x < bounds.right && y + unit > bounds.top && y < bounds.bottom
}

#[test]
fn face_ink_lies_inside_the_body_mask_and_the_face_box() {
    let mut drawings = 0;
    let mut ink_pixels = 0;
    for (id, layout) in corpus() {
        let face_box = layout.face_box().expect("every corpus genome has a face");
        let canvas = layout.face_canvas().unwrap().bounds();
        assert!(
            canvas.left <= face_box.left
                && canvas.top <= face_box.top
                && face_box.right <= canvas.right
                && face_box.bottom <= canvas.bottom,
            "{id}: the face canvas {canvas:?} misses part of the face box {face_box:?}"
        );
        let body = alpha(&layout.body_mask());
        for face_mood in mood::ALL {
            for opening in 0..=layout.talking_steps() {
                for blinking in [false, true] {
                    let layer = layout.face_layer(face_mood, opening, blinking).unwrap();
                    let at =
                        format!("{id} in {face_mood:?} at opening {opening}, blinking {blinking}");
                    for (index, &ink) in alpha(&layer).iter().enumerate() {
                        if ink == 0 {
                            continue;
                        }
                        assert!(
                            body[index] > 0,
                            "{at}: ink outside the body at pixel {index}"
                        );
                        assert!(
                            overlaps(index, face_box),
                            "{at}: ink outside the face box {face_box:?} at pixel {index}"
                        );
                        ink_pixels += 1;
                    }
                    drawings += 1;
                }
            }
        }
    }
    println!("{drawings} face drawings checked, {ink_pixels} ink pixels");
    assert_eq!(drawings, 13 * 7 * 4 * 2, "every corpus genome talks");
}

#[test]
fn each_talking_step_fills_more_of_the_face_than_the_last() {
    let probes = (0..64).map(|seed| {
        let layout = Layout::from_genome(&probe_genome(seed), Generation::V3).unwrap();
        (format!("seed {seed}"), layout)
    });
    let mut checked = 0;
    for (name, layout) in corpus().into_iter().chain(probes) {
        for face_mood in mood::ALL {
            let filled: Vec<usize> = (1..=layout.talking_steps())
                .map(|step| {
                    // The mouth's filled shape, the tongue included, without
                    // its outline stroke.
                    let mut tree = layout.face_layer(face_mood, step, false).unwrap();
                    tree.primitives
                        .retain(|p| p.label.starts_with("wild-mouth"));
                    for primitive in &mut tree.primitives {
                        primitive.stroke = None;
                    }
                    alpha(&tree).iter().filter(|&&a| a > 0).count()
                })
                .collect();
            assert_eq!(filled.len(), 3, "{name} has no talking steps");
            assert!(
                filled.windows(2).all(|pair| pair[0] < pair[1]),
                "{name} in {face_mood:?}: talking steps fill {filled:?} pixels"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 77 * 7);
}
