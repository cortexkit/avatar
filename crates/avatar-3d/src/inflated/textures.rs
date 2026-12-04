//! An inflated body's face, stalk-eye, front-surface and hide textures and
//! their bindings, from drawings a type supplies ([`Layers`]).
//!
//! A body's textures are, in order: for each mood in [`MOODS`] order its
//! face pair (as drawn, then blinking) on the face canvas, bound
//! [`TexturedFront`](TextureSurface::TexturedFront), when the body has a
//! face; then for each stalk eye, and for each mood, its pair on the
//! eye's own canvas, bound textured front on the part the eye lies on;
//! then, when the type paints the front per mood, each mood's front
//! surface ([`TextureContent::Surface`]) on the whole canvas, bound
//! [`FacingFront`](TextureSurface::FacingFront); then the front surface
//! layer every mood shares on the whole canvas, bound facing front, when it
//! has one; then its hide layer on the whole canvas, bound
//! [`FacingBack`](TextureSurface::FacingBack), when it has one. A mood's
//! face set is every texture of that mood: its face pair, its stalk-eye
//! pairs and its front surface. Only body triangles facing the front whose
//! projection overlaps the face canvas are tagged textured front
//! ([`tag_textured_front`]), so the face is drawn nowhere else.

use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::MOODS;
use avatar_svg::wild::layout::Bounds;
use avatar_svg::{Mood, RenderTree};

use crate::mesh::Mesh;
use crate::model::{
    facing, talk_index, BuildOptions, Facing, Texture, TextureBinding, TextureContent,
    TextureSurface, TALK_OPENINGS,
};

/// The drawings an inflated body's textures are made from, as its type
/// supplies them. Coordinates are the body's projection coordinates:
/// canvas units, y down.
pub trait Layers {
    /// The face canvas's top-left corner and edge, or `None` for a body
    /// with no face.
    fn face_canvas(&self) -> Option<([f64; 2], u32)>;

    /// The face in `mood` at 2D talking step `step` (0 for the mood's own
    /// mouth), as drawn or blinking, placed on the face canvas, or `None`
    /// when there is none.
    fn face(&self, mood: Mood, step: u8, blinking: bool) -> Option<RenderTree>;

    /// Whether the face draws a mouth, and so has talking faces.
    fn talks(&self) -> bool;

    /// The 2D talking step each of the model's openings
    /// ([`TALK_OPENINGS`]) shows.
    fn talk_steps(&self) -> [u8; TALK_OPENINGS.len()];

    /// The edge of the whole canvas the front surface and hide layers are
    /// drawn on, its top-left corner at the origin.
    fn canvas(&self) -> u32;

    /// The front surface layer every mood shares, shaded like the skin
    /// under it, on the whole canvas, or `None` when it draws nothing.
    fn front_surface(&self) -> Option<RenderTree>;

    /// The hide layer for the back, on the whole canvas, or `None` when the
    /// body has no hide pattern.
    fn hide(&self) -> Option<RenderTree>;

    /// The front surface layer in `mood`, for a type whose skin paint
    /// changes with the mood, on the whole canvas: either `Some` in every
    /// mood or `None` in every mood. `None` by default.
    fn surface(&self, mood: Mood) -> Option<RenderTree> {
        let _ = mood;
        None
    }

    /// Each stalk eye's canvas, in the order of [`TextureContent::StalkEye`]'s
    /// `eye` (the left, −x, eye first): its top-left corner and edge in
    /// the projection coordinates of the part it lies on. Empty by default.
    fn stalk_eyes(&self) -> Vec<([f64; 2], u32)> {
        Vec::new()
    }

    /// Stalk eye `eye` in `mood`, as drawn or blinking, placed on its
    /// canvas, or `None` when there is none.
    fn stalk_eye(&self, eye: usize, mood: Mood, blinking: bool) -> Option<RenderTree> {
        let _ = (eye, mood, blinking);
        None
    }
}

/// Draws a tree at `px` × `px`: RGBA8, rows top first, sRGB premultiplied by
/// alpha.
fn rasterize(tree: &RenderTree, px: u32) -> Vec<u8> {
    rasterize_tree(tree, px, &ImageOptions::default())
        .expect("a layer tree rasterizes at every texture edge")
        .pixels
}

/// One texture of a face set before it is drawn: what it shows, the
/// stalk eye it lies on (`None` for the body), and its canvas.
struct Planned {
    content: TextureContent,
    stalk: Option<usize>,
    surface: TextureSurface,
    origin: [f64; 2],
    extent: u32,
}

impl Planned {
    /// The drawing, from the type's layers.
    fn draw(&self, layers: &impl Layers) -> Option<RenderTree> {
        match self.content {
            TextureContent::Face { mood, blinking } => layers.face(mood, 0, blinking),
            TextureContent::StalkEye {
                eye,
                mood,
                blinking,
            } => layers.stalk_eye(eye, mood, blinking),
            TextureContent::Surface { mood } => layers.surface(mood),
            _ => None,
        }
    }
}

/// The face sets, which lead the body's textures, in binding order: each
/// mood's face pair, each stalk eye's pairs and each mood's front surface;
/// see the module documentation.
fn set_plan(layers: &impl Layers) -> Vec<Planned> {
    let mut out = Vec::new();
    if let Some((origin, extent)) = layers.face_canvas() {
        for mood in MOODS {
            for blinking in [false, true] {
                out.push(Planned {
                    content: TextureContent::Face { mood, blinking },
                    stalk: None,
                    surface: TextureSurface::TexturedFront,
                    origin,
                    extent,
                });
            }
        }
    }
    for (eye, (origin, extent)) in layers.stalk_eyes().into_iter().enumerate() {
        for mood in MOODS {
            for blinking in [false, true] {
                out.push(Planned {
                    content: TextureContent::StalkEye {
                        eye,
                        mood,
                        blinking,
                    },
                    stalk: Some(eye),
                    surface: TextureSurface::TexturedFront,
                    origin,
                    extent,
                });
            }
        }
    }
    if layers.surface(MOODS[0]).is_some() {
        let canvas = layers.canvas();
        for mood in MOODS {
            out.push(Planned {
                content: TextureContent::Surface { mood },
                stalk: None,
                surface: TextureSurface::FacingFront,
                origin: [0.0, 0.0],
                extent: canvas,
            });
        }
    }
    out
}

/// Every texture of a body that is part `body`, in binding order; see the
/// module documentation. With textures on, the shared front surface, the
/// hide and the face sets of `options.moods` are drawn at
/// `options.texture_px`; every other texture keeps its binding without
/// pixels.
///
/// # Panics
///
/// Panics when the type's layers have stalk eyes: [`bind_with`] binds them.
pub fn bind(layers: &impl Layers, body: usize, options: BuildOptions) -> Vec<Texture> {
    bind_with(layers, body, &[], options)
}

/// [`bind`] for a body whose stalk eyes lie on parts of their own:
/// `stalks[eye]` is the part stalk eye `eye` ([`Layers::stalk_eyes`]) lies
/// on.
///
/// # Panics
///
/// Panics unless `stalks` has one part for each of the type's stalk eyes.
pub fn bind_with(
    layers: &impl Layers,
    body: usize,
    stalks: &[usize],
    options: BuildOptions,
) -> Vec<Texture> {
    assert_eq!(
        stalks.len(),
        layers.stalk_eyes().len(),
        "one part for each stalk eye"
    );
    let px = options.texture_px;
    let mut out = Vec::new();
    for planned in set_plan(layers) {
        let drawn = options.textures
            && planned
                .content
                .mood()
                .is_some_and(|m| options.moods.contains(m));
        let pixels = drawn
            .then(|| planned.draw(layers))
            .flatten()
            .map(|tree| rasterize(&tree, px));
        out.push(Texture::new(
            TextureBinding::new(
                planned.stalk.map_or(body, |eye| stalks[eye]),
                planned.content,
                planned.surface,
                planned.origin,
                planned.extent,
            ),
            px,
            pixels,
        ));
    }
    let canvas = layers.canvas();
    if let Some(front) = layers.front_surface() {
        out.push(whole_canvas(
            body,
            TextureSurface::FacingFront,
            &front,
            canvas,
            options,
        ));
    }
    if let Some(hide) = layers.hide() {
        out.push(whole_canvas(
            body,
            TextureSurface::FacingBack,
            &hide,
            canvas,
            options,
        ));
    }
    out
}

/// A shaded layer on the whole canvas.
fn whole_canvas(
    body: usize,
    surface: TextureSurface,
    tree: &RenderTree,
    canvas: u32,
    options: BuildOptions,
) -> Texture {
    Texture::new(
        TextureBinding::new(body, TextureContent::Marks, surface, [0.0, 0.0], canvas),
        options.texture_px,
        options
            .textures
            .then(|| rasterize(tree, options.texture_px)),
    )
}

/// One mood's face set drawn at `px`, each texture with the index of its
/// binding in the textures [`bind`] lists: its face pair, its stalk-eye
/// pairs and its front surface, where the body has them. A renderer shows
/// all of them together, switching them on the same frame. Empty for a
/// body with none.
pub fn face_set(layers: &impl Layers, mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    set_plan(layers)
        .into_iter()
        .enumerate()
        .filter_map(|(index, planned)| {
            (planned.content.mood() == Some(mood))
                .then(|| planned.draw(layers))
                .flatten()
                .map(|t| (index, rasterize(&t, px)))
        })
        .collect()
}

/// One mood's talking faces drawn at `px`, each with its [`talk_index`]:
/// every opening past the rest ([`Layers::talk_steps`] gives the 2D talking
/// step each shows), as drawn and blinking. Empty for a body whose face
/// draws no mouth, or that has no face. Only the body's face talks: stalk
/// eyes keep the mood's own textures.
pub fn talking_faces(layers: &impl Layers, mood: Mood, px: u32) -> Vec<(usize, Vec<u8>)> {
    if layers.face_canvas().is_none() || !layers.talks() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (opening, step) in layers.talk_steps().iter().enumerate() {
        for blinking in [false, true] {
            let Some(index) = talk_index(opening, blinking) else {
                continue;
            };
            if let Some(tree) = layers.face(mood, *step, blinking) {
                out.push((index, rasterize(&tree, px)));
            }
        }
    }
    out
}

/// Tags textured front only the triangles of `mesh` that face the front
/// and whose projection overlaps `canvas`, the face canvas; none when
/// `canvas` is `None`, for a body with no face.
pub fn tag_textured_front(mesh: &mut Mesh, canvas: Option<Bounds>) {
    let Some(b) = canvas else {
        mesh.textured_front.fill(false);
        return;
    };
    let square = [b.left, b.top, b.right, b.bottom];
    for (t, corners) in mesh.triangles.iter().enumerate() {
        let front = facing(mesh, t) == Facing::Front;
        let projected = corners.map(|i| mesh.projection[i as usize]);
        mesh.textured_front[t] = front && overlaps(projected, square);
    }
}

/// Whether a triangle meets the box `[left, top, right, bottom]`, edges
/// included.
pub fn overlaps(t: [[f64; 2]; 3], b: [f64; 4]) -> bool {
    let (lo_x, hi_x) = (
        t[0][0].min(t[1][0]).min(t[2][0]),
        t[0][0].max(t[1][0]).max(t[2][0]),
    );
    let (lo_y, hi_y) = (
        t[0][1].min(t[1][1]).min(t[2][1]),
        t[0][1].max(t[1][1]).max(t[2][1]),
    );
    if hi_x < b[0] || lo_x > b[2] || hi_y < b[1] || lo_y > b[3] {
        return false;
    }
    let corners = [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]];
    let area =
        (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0]);
    for k in 0..3 {
        let (a, c) = (t[k], t[(k + 1) % 3]);
        // Every corner strictly outside this edge separates them.
        let outside = corners.iter().all(|q| {
            let side = (c[0] - a[0]) * (q[1] - a[1]) - (c[1] - a[1]) * (q[0] - a[0]);
            side * area < 0.0
        });
        if outside {
            return false;
        }
    }
    true
}
