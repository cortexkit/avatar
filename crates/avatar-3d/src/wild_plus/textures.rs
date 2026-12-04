//! The face, stalk-eye, front-surface and hide textures and their
//! bindings, drawn from the layout and bound as every inflated type's are
//! ([`crate::inflated::bind_with`]).

use avatar_svg::{Mood, RenderTree};
use avatar_wild_plus::layout::{FaceCanvas, CANVAS};
use avatar_wild_plus::Layout;

use crate::inflated::{self, Layers};
use crate::model::{BuildOptions, Texture, TALK_OPENINGS};
use avatar_small_robots::MOODS;

/// The 2D talking step ([`Layout::talking_steps`] of them) each of the
/// model's openings ([`TALK_OPENINGS`]) shows: the mood's own mouth, then
/// steps 2 and 3, as for Wild ([`crate::wild::TALK_STEP`]).
pub const TALK_STEP: [u8; TALK_OPENINGS.len()] = [0, 2, 3];

/// How far a stalk eye's canvas reaches from the eye's centre, over its
/// radius: past the ball the eye lies on, so the ball's whole front shows
/// the drawing.
pub const EYE_CANVAS: f64 = 1.25;

/// The canvas a stalk eye centred at `centre` with radius `radius` is
/// drawn on: the smallest square with whole-unit corners that holds the
/// square [`EYE_CANVAS`] radii either side of the centre.
pub fn eye_canvas(centre: (f64, f64), radius: f64) -> FaceCanvas {
    let reach = EYE_CANVAS * radius;
    let (x0, y0) = ((centre.0 - reach).floor(), (centre.1 - reach).floor());
    let (x1, y1) = ((centre.0 + reach).ceil(), (centre.1 + reach).ceil());
    let extent = (x1 - x0).max(y1 - y0).max(1.0);
    FaceCanvas {
        origin: (x0 as i32, y0 as i32),
        extent: extent as u32,
    }
}

/// The stalk eyes in the order the model numbers them, the left (−x) eye
/// first: each with its index in [`Layout::stalk_eyes`] and its canvas.
pub(super) fn stalk_eyes(layout: &Layout) -> Vec<(usize, FaceCanvas)> {
    let mut eyes: Vec<(usize, FaceCanvas, f64)> = layout
        .stalk_eyes()
        .iter()
        .enumerate()
        .map(|(i, e)| (i, eye_canvas(e.centre, e.radius), e.centre.0))
        .collect();
    eyes.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
    eyes.into_iter().map(|(i, c, _)| (i, c)).collect()
}

/// A Wild++ layout's drawings, as the shared texture binding takes them.
struct PlusLayers<'a> {
    layout: &'a Layout,
    eyes: Vec<(usize, FaceCanvas)>,
    /// Whether the front is painted in any mood.
    painted: bool,
}

impl<'a> PlusLayers<'a> {
    fn new(layout: &'a Layout) -> Self {
        let painted = MOODS
            .iter()
            .any(|&m| !layout.front_surface(m).primitives.is_empty());
        Self {
            layout,
            eyes: stalk_eyes(layout),
            painted,
        }
    }
}

impl Layers for PlusLayers<'_> {
    fn face_canvas(&self) -> Option<([f64; 2], u32)> {
        self.layout.face_canvas().map(|canvas| {
            let origin = [f64::from(canvas.origin.0), f64::from(canvas.origin.1)];
            (origin, canvas.extent)
        })
    }

    fn face(&self, mood: Mood, step: u8, blinking: bool) -> Option<RenderTree> {
        let canvas = self.layout.face_canvas()?;
        self.layout
            .face_layer(mood, step, blinking)
            .map(|tree| canvas.place(&tree))
    }

    fn talks(&self) -> bool {
        self.layout.talking_steps() > 0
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

    fn hide(&self) -> Option<RenderTree> {
        let hide = self.layout.hide_pattern();
        (!hide.primitives.is_empty()).then_some(hide)
    }

    fn surface(&self, mood: Mood) -> Option<RenderTree> {
        self.painted.then(|| self.layout.front_surface(mood))
    }

    fn stalk_eyes(&self) -> Vec<([f64; 2], u32)> {
        self.eyes
            .iter()
            .map(|(_, c)| ([f64::from(c.origin.0), f64::from(c.origin.1)], c.extent))
            .collect()
    }

    fn stalk_eye(&self, eye: usize, mood: Mood, blinking: bool) -> Option<RenderTree> {
        let (index, canvas) = self.eyes.get(eye)?;
        self.layout
            .stalk_eye_layer(*index, mood, blinking)
            .map(|tree| canvas.place(&tree))
    }
}

/// Every texture of a Wild++ model whose body is part `body` and whose
/// stalk eyes, left first, are parts `stalks`, in binding order; see
/// [`super`].
pub(super) fn build(
    layout: &Layout,
    body: usize,
    stalks: &[usize],
    options: BuildOptions,
) -> Vec<Texture> {
    inflated::bind_with(&PlusLayers::new(layout), body, stalks, options)
}

/// One mood's face set drawn at `px`, each with the index of its binding;
/// see [`super::face_set`].
pub(super) fn face_set(layout: &Layout, mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    inflated::face_set(&PlusLayers::new(layout), mood, px)
}

/// One mood's talking faces drawn at `px`, each with its talk index; see
/// [`super::talking_faces`].
pub(super) fn talking_faces(layout: &Layout, mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    inflated::talking_faces(&PlusLayers::new(layout), mood, px)
}
