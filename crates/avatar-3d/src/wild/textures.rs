//! The face, marks and hide textures and their bindings, drawn from the
//! layout and bound as every inflated type's are ([`crate::inflated::bind`]).

use avatar_svg::wild::layout::CANVAS;
use avatar_svg::wild::Layout;
use avatar_svg::{Mood, RenderTree};

use crate::inflated::{self, Layers};
use crate::model::{BuildOptions, Texture, TALK_OPENINGS};

/// The 2D talking step ([`avatar_svg::wild::face::TALK_STEPS`] of them)
/// each of the model's openings ([`TALK_OPENINGS`]) shows: the mood's own
/// mouth, then steps 2 and 3. The model has two openings past the rest and
/// the 2D three steps; the step from closed to half open carries most of
/// talking's motion, and step 1 opens too little to read at stage size, so
/// it is left out.
pub const TALK_STEP: [u8; TALK_OPENINGS.len()] = [0, 2, 3];

/// A Wild layout's drawings, as the shared texture binding takes them: the
/// face layer on the face canvas, the marks on the front (hide pattern,
/// belly and blush) as the front surface, and the hide pattern alone for
/// the back.
struct WildLayers<'a>(&'a Layout);

impl Layers for WildLayers<'_> {
    fn face_canvas(&self) -> Option<([f64; 2], u32)> {
        self.0.face_canvas().map(|canvas| {
            let origin = [f64::from(canvas.origin.0), f64::from(canvas.origin.1)];
            (origin, canvas.extent)
        })
    }

    fn face(&self, mood: Mood, step: u8, blinking: bool) -> Option<RenderTree> {
        let canvas = self.0.face_canvas()?;
        self.0
            .face_layer(mood, step, blinking)
            .map(|tree| canvas.place(&tree))
    }

    fn talks(&self) -> bool {
        self.0.talking_steps() > 0
    }

    fn talk_steps(&self) -> [u8; TALK_OPENINGS.len()] {
        TALK_STEP
    }

    fn canvas(&self) -> u32 {
        CANVAS
    }

    fn front_surface(&self) -> Option<RenderTree> {
        let front = self.0.front_marks();
        (!front.primitives.is_empty()).then_some(front)
    }

    fn hide(&self) -> Option<RenderTree> {
        (!self.0.hide().is_empty()).then(|| self.0.back_hide())
    }
}

/// Every texture of a Wild model whose body is part `body`, in binding
/// order; see [`super`]. With textures on, the marks, the hide and the
/// face pairs of `options.moods` are drawn at `options.texture_px`; every
/// other texture keeps its binding without pixels.
pub(super) fn build(layout: &Layout, body: usize, options: BuildOptions) -> Vec<Texture> {
    inflated::bind(&WildLayers(layout), body, options)
}

/// One mood's face pair drawn at `px`, each with the index of its binding;
/// see [`super::face_set`].
pub(super) fn face_set(layout: &Layout, mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    inflated::face_set(&WildLayers(layout), mood, px)
}

/// One mood's talking faces drawn at `px`, each with its talk index; see
/// [`super::talking_faces`].
pub(super) fn talking_faces(layout: &Layout, mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    inflated::talking_faces(&WildLayers(layout), mood, px)
}
