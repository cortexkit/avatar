//! The face, front-surface and skin textures and their bindings, drawn
//! from the layout and bound as every inflated type's are
//! ([`crate::inflated::bind`]).

use avatar_sprouts::layout::{Layout, Version, CANVAS};
use avatar_svg::wild::layout::{Bounds, FaceCanvas};
use avatar_svg::{Mood, RenderTree};

use super::berry::is_berry;
use crate::inflated::{self, Layers};
use crate::model::{BuildOptions, Texture, TALK_OPENINGS};

/// The 2D talking step each of the model's openings ([`TALK_OPENINGS`])
/// shows: the mood's own mouth, then steps 2 and 3, as for Wild
/// ([`crate::wild::TALK_STEP`]).
pub const TALK_STEP: [u8; TALK_OPENINGS.len()] = [0, 2, 3];

/// The square a face texture is drawn on: the smallest square with
/// whole-unit corners whose top-left corner is the face box's rounded
/// down, holding the face box. `None` for a creature whose face draws
/// nothing.
pub fn face_canvas(layout: &Layout) -> Option<FaceCanvas> {
    let b: Bounds = layout.face_box()?;
    let (x0, y0) = (b.left.floor(), b.top.floor());
    let extent = (b.right - x0).max(b.bottom - y0).ceil().max(2.0);
    Some(FaceCanvas {
        origin: (x0 as i32, y0 as i32),
        extent: extent as u32,
    })
}

/// A Sprout layout's drawings, as the shared texture binding takes them.
struct SproutLayers<'a> {
    layout: &'a Layout,
    canvas: Option<FaceCanvas>,
    /// Whether the front shows any marks: the skin's or the front-only
    /// marks, in some mood.
    painted: bool,
}

impl<'a> SproutLayers<'a> {
    fn new(layout: &'a Layout) -> Self {
        let painted = !layout.skin_marks().primitives.is_empty()
            || avatar_small_robots::MOODS
                .iter()
                .any(|&m| !layout.front_marks(m).primitives.is_empty());
        Self {
            layout,
            canvas: face_canvas(layout),
            painted,
        }
    }
}

impl Layers for SproutLayers<'_> {
    fn face_canvas(&self) -> Option<([f64; 2], u32)> {
        self.canvas.map(|c| {
            let origin = [f64::from(c.origin.0), f64::from(c.origin.1)];
            (origin, c.extent)
        })
    }

    fn face(&self, mood: Mood, step: u8, blinking: bool) -> Option<RenderTree> {
        let canvas = self.canvas?;
        self.layout
            .face_layer(mood, step, blinking)
            .map(|tree| canvas.place(&tree))
    }

    fn talks(&self) -> bool {
        self.layout.talks()
    }

    fn talk_steps(&self) -> [u8; TALK_OPENINGS.len()] {
        TALK_STEP
    }

    fn canvas(&self) -> u32 {
        CANVAS
    }

    fn front_surface(&self) -> Option<RenderTree> {
        None
    }

    /// The marks on the back. A grown berry has solid drupelets there in
    /// place of the ones the drawing paints.
    fn hide(&self) -> Option<RenderTree> {
        if self.layout.version() == Version::V4 && is_berry(self.layout) {
            return None;
        }
        let pattern = self.layout.skin_pattern();
        (!pattern.primitives.is_empty()).then_some(pattern)
    }

    /// The skin's marks as the 2D draws them in every mood, faded round
    /// the face, then the mood's front-only marks over them.
    fn surface(&self, mood: Mood) -> Option<RenderTree> {
        if !self.painted {
            return None;
        }
        let mut tree = self.layout.skin_marks();
        tree.primitives
            .extend(self.layout.front_marks(mood).primitives);
        Some(tree)
    }
}

/// Every texture of a Sprout whose body is part `body`, in binding order;
/// see [`super`].
pub(super) fn build(layout: &Layout, body: usize, options: BuildOptions) -> Vec<Texture> {
    inflated::bind(&SproutLayers::new(layout), body, options)
}

/// One mood's face set drawn at `px`; see [`super::face_set`].
pub(super) fn face_set(layout: &Layout, mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    inflated::face_set(&SproutLayers::new(layout), mood, px)
}

/// One mood's talking faces drawn at `px`; see [`super::talking_faces`].
pub(super) fn talking_faces(layout: &Layout, mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    inflated::talking_faces(&SproutLayers::new(layout), mood, px)
}
