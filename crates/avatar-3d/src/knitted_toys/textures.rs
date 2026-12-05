//! The face and mounted-eye textures and their bindings, drawn from the
//! layout and bound as every inflated type's are
//! ([`crate::inflated::bind_with`]).
//!
//! The face texture is the face layer without the mounted eyes: the head's
//! and the snout's ink in one drawing on the face canvas, which talks. A
//! mounted eye's texture is its own ink on its own canvas, which keeps the
//! mood's drawing while the toy talks. Every canvas is chosen from the ink
//! the 2D draws at [`CANVAS_DETAIL`] pixels, grown by [`CANVAS_MARGIN`], so
//! the geometry a toy is built with is the same whatever detail size its
//! faces are drawn at.

use avatar_knitted_toys::layout::{FaceOwner, Layout, Side};
use avatar_knitted_toys::CANVAS;
use avatar_svg::wild::layout::{Bounds, FaceCanvas};
use avatar_svg::{Mood, RenderTree};

use crate::inflated::{self, Layers};
use crate::model::{BuildOptions, Texture, TALK_OPENINGS};

/// The 2D talking step each of the model's openings ([`TALK_OPENINGS`])
/// shows: the mood's own mouth, then steps 2 and 3 of the layout's three,
/// as for Wild ([`crate::wild::TALK_STEP`]).
pub const TALK_STEP: [u8; TALK_OPENINGS.len()] = [0, 2, 3];

/// The detail size, in pixels, whose ink the canvases are chosen from.
pub const CANVAS_DETAIL: u32 = 256;

/// How far, in canvas units, a canvas reaches past the ink it is chosen
/// from on every side, so the thicker lines of smaller detail sizes still
/// fall on it.
pub const CANVAS_MARGIN: f64 = 3.0;

/// The smallest square with whole-unit corners holding `b` grown by
/// [`CANVAS_MARGIN`].
fn square(b: Bounds) -> FaceCanvas {
    let (x0, y0) = (
        (b.left - CANVAS_MARGIN).floor(),
        (b.top - CANVAS_MARGIN).floor(),
    );
    let (x1, y1) = (
        (b.right + CANVAS_MARGIN).ceil(),
        (b.bottom + CANVAS_MARGIN).ceil(),
    );
    let extent = (x1 - x0).max(y1 - y0).max(1.0);
    FaceCanvas {
        origin: (x0 as i32, y0 as i32),
        extent: extent as u32,
    }
}

fn union(a: Option<Bounds>, b: Option<Bounds>) -> Option<Bounds> {
    match (a, b) {
        (Some(a), Some(b)) => Some(Bounds {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        }),
        (a, None) => a,
        (None, b) => b,
    }
}

/// The ink boxes and canvases of a toy's face, worked out once.
#[derive(Clone, Debug)]
pub struct Canvases {
    /// The head's own ink, at [`CANVAS_DETAIL`].
    pub head_ink: Option<Bounds>,
    /// The head's and the snout's ink together, at [`CANVAS_DETAIL`].
    pub face_ink: Option<Bounds>,
    /// The canvas of the face texture: the head's and the snout's ink.
    pub face: FaceCanvas,
    /// Each mounted eye's canvas, the left (−x) eye first, with its owner.
    pub eyes: Vec<(FaceOwner, FaceCanvas)>,
}

impl Canvases {
    /// The canvases of `layout`'s face.
    pub fn of(layout: &Layout) -> Self {
        let ink = |o| layout.ink_box(o, CANVAS_DETAIL);
        let head_ink = ink(FaceOwner::Head);
        let face_ink = if layout.face_owners().contains(&FaceOwner::Snout) {
            union(head_ink, ink(FaceOwner::Snout))
        } else {
            head_ink
        };
        let face = square(face_ink.unwrap_or(Bounds {
            left: 99.0,
            top: 99.0,
            right: 101.0,
            bottom: 101.0,
        }));
        let mut eyes = Vec::new();
        for side in [Side::Left, Side::Right] {
            let owner = FaceOwner::Eye(side);
            if layout.face_owners().contains(&owner) {
                let eye = layout.eyes().iter().find(|e| e.owner == owner);
                let disc = eye.map(|e| Bounds {
                    left: e.centre.0 - e.radius,
                    top: e.centre.1 - e.radius,
                    right: e.centre.0 + e.radius,
                    bottom: e.centre.1 + e.radius,
                });
                let b = union(ink(owner), disc).expect("a mounted eye has ink or a disc");
                eyes.push((owner, square(b)));
            }
        }
        Self {
            head_ink,
            face_ink,
            face,
            eyes,
        }
    }
}

/// A knitted toy layout's drawings at one detail size, as the shared
/// texture binding takes them.
struct ToyLayers<'a> {
    layout: &'a Layout,
    canvases: &'a Canvases,
    detail: u32,
}

impl ToyLayers<'_> {
    /// The face layer without the mounted eyes, which the layout draws
    /// first.
    fn face_tree(&self, mood: Mood, step: u8, blinking: bool) -> Option<RenderTree> {
        let mut tree = self.layout.face_layer(mood, self.detail, step, blinking)?;
        let mounted: usize = self
            .canvases
            .eyes
            .iter()
            .filter_map(|(o, _)| {
                self.layout
                    .owner_layer(*o, mood, self.detail, step, blinking)
            })
            .map(|t| t.primitives.len())
            .sum();
        tree.primitives.drain(..mounted);
        Some(tree)
    }
}

impl Layers for ToyLayers<'_> {
    fn face_canvas(&self) -> Option<([f64; 2], u32)> {
        let c = self.canvases.face;
        Some(([f64::from(c.origin.0), f64::from(c.origin.1)], c.extent))
    }

    fn face(&self, mood: Mood, step: u8, blinking: bool) -> Option<RenderTree> {
        self.face_tree(mood, step, blinking)
            .map(|tree| self.canvases.face.place(&tree))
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

    fn hide(&self) -> Option<RenderTree> {
        None
    }

    fn stalk_eyes(&self) -> Vec<([f64; 2], u32)> {
        self.canvases
            .eyes
            .iter()
            .map(|(_, c)| ([f64::from(c.origin.0), f64::from(c.origin.1)], c.extent))
            .collect()
    }

    fn stalk_eye(&self, eye: usize, mood: Mood, blinking: bool) -> Option<RenderTree> {
        let (owner, canvas) = self.canvases.eyes.get(eye)?;
        self.layout
            .owner_layer(*owner, mood, self.detail, 0, blinking)
            .map(|tree| canvas.place(&tree))
    }
}

/// Every texture of a toy whose face piece is part `head` and whose
/// mounted eyes, left first, lie on parts `eyes`, drawn at detail size
/// `detail`, in binding order.
pub(super) fn build(
    layout: &Layout,
    canvases: &Canvases,
    head: usize,
    eyes: &[usize],
    detail: u32,
    options: BuildOptions,
) -> Vec<Texture> {
    let layers = ToyLayers {
        layout,
        canvases,
        detail,
    };
    inflated::bind_with(&layers, head, eyes, options)
}

/// One mood's face set at `px`, each with the index of its binding.
pub(super) fn face_set(layout: &Layout, detail: u32, mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    let canvases = Canvases::of(layout);
    let layers = ToyLayers {
        layout,
        canvases: &canvases,
        detail,
    };
    inflated::face_set(&layers, mood, px)
}

/// One mood's talking faces at `px`, each with its talk index.
pub(super) fn talking_faces(
    layout: &Layout,
    detail: u32,
    mood: Mood,
    px: u32,
) -> Vec<(usize, Vec<u8>)> {
    let canvases = Canvases::of(layout);
    let layers = ToyLayers {
        layout,
        canvases: &canvases,
        detail,
    };
    inflated::talking_faces(&layers, mood, px)
}
