//! The face, marks and hide textures and their bindings.

use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::MOODS;
use avatar_svg::wild::layout::{FaceCanvas, CANVAS};
use avatar_svg::wild::Layout;
use avatar_svg::{Mood, RenderTree};

use crate::model::{
    talk_index, BuildOptions, Texture, TextureBinding, TextureContent, TextureSurface,
    TALK_OPENINGS,
};

/// The 2D talking step ([`avatar_svg::wild::face::TALK_STEPS`] of them)
/// each of the model's openings ([`TALK_OPENINGS`]) shows: the mood's own
/// mouth, then steps 2 and 3. The model has two openings past the rest and
/// the 2D three steps; the step from closed to half open carries most of
/// talking's motion, and step 1 opens too little to read at stage size, so
/// it is left out.
pub const TALK_STEP: [u8; TALK_OPENINGS.len()] = [0, 2, 3];

/// The face pair of each mood, in [`MOODS`] order, as the body's textures
/// lead with them: as drawn, then blinking. Empty without a face.
fn face_plan(layout: &Layout) -> Vec<(TextureContent, FaceCanvas)> {
    let Some(canvas) = layout.face_canvas() else {
        return Vec::new();
    };
    MOODS
        .iter()
        .flat_map(|&mood| {
            [false, true].map(|blinking| (TextureContent::Face { mood, blinking }, canvas))
        })
        .collect()
}

/// A face drawing at `opening` (a 2D talking step) moved onto its canvas.
fn face_tree(
    layout: &Layout,
    canvas: FaceCanvas,
    mood: Mood,
    step: u8,
    blinking: bool,
) -> Option<RenderTree> {
    layout
        .face_layer(mood, step, blinking)
        .map(|tree| canvas.place(&tree))
}

/// Draws a tree at `px` × `px`: RGBA8, rows top first, sRGB premultiplied by
/// alpha.
fn rasterize(tree: &RenderTree, px: u32) -> Vec<u8> {
    rasterize_tree(tree, px, &ImageOptions::default())
        .expect("a Wild layer tree rasterizes at every texture edge")
        .pixels
}

/// Every texture of a Wild model whose body is part `body`, in binding
/// order; see [`super`]. With textures on, the marks, the hide and the
/// face pairs of `options.moods` are drawn at `options.texture_px`; every
/// other texture keeps its binding without pixels.
pub(super) fn build(layout: &Layout, body: usize, options: BuildOptions) -> Vec<Texture> {
    let px = options.texture_px;
    let mut out = Vec::new();
    for (content, canvas) in face_plan(layout) {
        let TextureContent::Face { mood, blinking } = content else {
            unreachable!("the face plan holds faces");
        };
        let drawn = options.textures && options.moods.contains(mood);
        let pixels = drawn
            .then(|| face_tree(layout, canvas, mood, 0, blinking))
            .flatten()
            .map(|tree| rasterize(&tree, px));
        let origin = [f64::from(canvas.origin.0), f64::from(canvas.origin.1)];
        out.push(Texture::new(
            TextureBinding::new(
                body,
                content,
                TextureSurface::TexturedFront,
                origin,
                canvas.extent,
            ),
            px,
            pixels,
        ));
    }
    let front = layout.front_marks();
    if !front.primitives.is_empty() {
        out.push(whole_canvas(
            body,
            TextureSurface::FacingFront,
            &front,
            options,
        ));
    }
    if !layout.hide().is_empty() {
        out.push(whole_canvas(
            body,
            TextureSurface::FacingBack,
            &layout.back_hide(),
            options,
        ));
    }
    out
}

/// A marks texture on the whole canvas.
fn whole_canvas(
    body: usize,
    surface: TextureSurface,
    tree: &RenderTree,
    options: BuildOptions,
) -> Texture {
    Texture::new(
        TextureBinding::new(body, TextureContent::Marks, surface, [0.0, 0.0], CANVAS),
        options.texture_px,
        options
            .textures
            .then(|| rasterize(tree, options.texture_px)),
    )
}

/// One mood's face pair drawn at `px`, each with the index of its binding;
/// see [`super::face_set`].
pub(super) fn face_set(layout: &Layout, mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    face_plan(layout)
        .into_iter()
        .enumerate()
        .filter_map(|(index, (content, canvas))| match content {
            TextureContent::Face { mood: m, blinking } if m == mood => {
                face_tree(layout, canvas, mood, 0, blinking).map(|t| (index, rasterize(&t, px)))
            }
            _ => None,
        })
        .collect()
}

/// One mood's talking faces drawn at `px`, each with its talk index; see
/// [`super::talking_faces`].
pub(super) fn talking_faces(layout: &Layout, mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    let Some(canvas) = layout.face_canvas() else {
        return Vec::new();
    };
    if layout.talking_steps() == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (opening, step) in TALK_STEP.iter().enumerate() {
        for blinking in [false, true] {
            let Some(index) = talk_index(opening, blinking) else {
                continue;
            };
            if let Some(tree) = face_tree(layout, canvas, mood, *step, blinking) {
                out.push((index, rasterize(&tree, px)));
            }
        }
    }
    out
}
