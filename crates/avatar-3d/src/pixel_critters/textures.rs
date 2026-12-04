//! The face texture of a Pixel critter and its bindings.
//!
//! A mood's face texture is that mood's face layer drawn over the cells'
//! face-free colours ([`Grid::composite`]), cell by cell: the 24 cells of
//! the neutral fitted frame sit in the top-left of a canvas
//! [`CANVAS_CELLS`] cells across, each cell `px / 32` pixels square, so a
//! cell's pixels are whole at every allowed edge (2 at
//! [`crate::model::TEXTURE_PX_MIN`]). The face part's projection
//! coordinates are grid units, so its UVs lie on cell boundaries, and the
//! binding's origin (0, 0) and extent [`CANVAS_CELLS`] are the same at
//! every edge.

use avatar_pixel_critters::{Grid, TALK_STEPS};
use avatar_small_robots::MOODS;
use avatar_svg::Mood;

use crate::model::{
    talk_index, BuildOptions, Texture, TextureBinding, TextureContent, TextureSurface,
    TALK_OPENINGS,
};

/// Cells across the face texture's canvas: the smallest power of two that
/// holds the grid's 24.
pub const CANVAS_CELLS: u32 = 32;

/// The grid's face-layer talking step each of the model's openings
/// ([`TALK_OPENINGS`]) shows: the mood's own mouth, then steps 1 and 2.
pub const TALK_STEP: [u8; TALK_OPENINGS.len()] = [0, 1, TALK_STEPS];

/// `mood`'s face as drawn or blinking at talking step `step`, over the
/// face-free colours, as RGBA8 pixels `px` a side; cells with no colour
/// are clear.
fn draw(grid: &Grid, mood: Mood, blinking: bool, step: u8, px: u32) -> Vec<u8> {
    let layer = grid
        .face_layer(mood, blinking, step)
        .expect("every talking step the model shows is drawn");
    let colours = grid.composite(&layer);
    let k = (px / CANVAS_CELLS) as usize;
    let px = px as usize;
    let mut pixels = vec![0_u8; px * px * 4];
    for (c, colour) in colours.iter().enumerate() {
        let Some(rgb) = colour else { continue };
        let (x, y) = (c % 24, c / 24);
        for row in y * k..(y + 1) * k {
            for col in x * k..(x + 1) * k {
                let at = 4 * (row * px + col);
                pixels[at..at + 4].copy_from_slice(&[rgb.r, rgb.g, rgb.b, 255]);
            }
        }
    }
    pixels
}

/// The binding of each face texture, for each mood in [`MOODS`] order as
/// drawn and then blinking, on part `face`.
fn bindings(face: usize) -> Vec<TextureBinding> {
    MOODS
        .iter()
        .flat_map(|&mood| {
            [false, true].map(|blinking| {
                TextureBinding::new(
                    face,
                    TextureContent::Face { mood, blinking },
                    TextureSurface::TexturedFront,
                    [0.0, 0.0],
                    CANVAS_CELLS,
                )
            })
        })
        .collect()
}

/// Every texture of a model whose face is part `face` (none without one),
/// with the pixels `options` asks for.
pub(super) fn build(grid: &Grid, face: Option<usize>, options: BuildOptions) -> Vec<Texture> {
    let Some(face) = face else { return Vec::new() };
    bindings(face)
        .into_iter()
        .map(|binding| {
            let TextureContent::Face { mood, blinking } = binding.content else {
                unreachable!("only faces are bound")
            };
            let drawn = options.textures && options.moods.contains(mood);
            let pixels = drawn.then(|| draw(grid, mood, blinking, 0, options.texture_px));
            Texture::new(binding, options.texture_px, pixels)
        })
        .collect()
}

/// One mood's face set at `px`, each texture with the index of its binding;
/// empty without a face.
pub(super) fn face_set(grid: &Grid, face: bool, mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    if !face {
        return Vec::new();
    }
    let k = MOODS
        .iter()
        .position(|&m| m == mood)
        .expect("MOODS lists every mood");
    [false, true]
        .iter()
        .enumerate()
        .map(|(b, &blinking)| (2 * k + b, draw(grid, mood, blinking, 0, px)))
        .collect()
}

/// One mood's talking faces at `px`, each with its talk index; empty
/// without a face.
pub(super) fn talking_faces(grid: &Grid, face: bool, mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    let mut out = Vec::new();
    if !face {
        return out;
    }
    for (opening, step) in TALK_STEP.iter().enumerate() {
        for blinking in [false, true] {
            if let Some(index) = talk_index(opening, blinking) {
                out.push((index, draw(grid, mood, blinking, *step, px)));
            }
        }
    }
    out
}
