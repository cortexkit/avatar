//! A creature in 3D as plain data: the one model every creature type's
//! builder makes, every renderer draws and [`crate::motion::Actor`] poses.
//!
//! A [`Model`] is parts (each a mesh with one material, hung on one bone or
//! skinned), materials, a skeleton, named anchors, textures with their
//! bindings, the motion an actor poses it with and the parts that touch
//! the floor. Nothing in it belongs to one creature type, so a builder
//! makes a valid part from a name, a material, a mesh, a skin and a face
//! slot alone. What only one type has rides in that type's extension:
//! [`Model::robot`] for the small robots ([`crate::robot`]),
//! [`Model::wild`] for Wild creatures ([`crate::wild`]),
//! [`Model::wild_plus`] for Wild++ creatures ([`crate::wild_plus`]),
//! [`Model::pixel_critters`] for Pixel critters
//! ([`crate::pixel_critters`]), [`Model::sprouts`] for Sprouts
//! ([`crate::sprouts`]) and [`Model::knitted_toys`] for Knitted toys
//! ([`crate::knitted_toys`]).
//!
//! # Space and units
//!
//! Model space has +y up, the floor at y = 0 and the face looking along
//! +z. x is as seen from the front, so a name ending in `.L` is on the
//! viewer's left (−x) and `.R` on the right (+x). Each type's builder
//! states how its own units map to model units.
//!
//! # Parts, bones and skinning
//!
//! Every vertex is given at rest, in model space. Bones have identity rest
//! rotations, so a bone's rest matrix is the translation to its joint.
//! A rigid part follows one bone; a skinned part carries four joint
//! indices and weights per vertex ([`Skin`]). With model-space joint
//! matrices `M_j` for a pose and rest matrices `R_j`, a vertex `v` moves to
//! `Σ w_j · M_j · R_j⁻¹ · v`, which for a rigid part is `M_b · R_b⁻¹ · v`
//! ([`Skin::pose`]).
//!
//! # Textures
//!
//! Textures are drawn by the creature's 2D type into separate layers and
//! rasterized to square RGBA8 images, sRGB colour premultiplied by alpha,
//! as [`avatar_raster::rasterize_tree`] returns them. All of a model's
//! textures share one pixel edge, [`BuildOptions::texture_px`]
//! ([`TEXTURE_PX`] by default). Each texture has a [`TextureBinding`]: the
//! part it lies on, what it shows, which of the part's triangles may show
//! it, and its canvas origin and edge C in the part's projection units, so
//! `uv = (projection − origin) / C` on both axes and a fragment outside
//! `[0, 1]²` gets nothing from it. One part may carry several bindings.
//!
//! A face texture ([`TextureContent::is_face`]) shows in its part's face
//! slot ([`Part::face_slot`]), as the pose's face set and blink choose it,
//! unlit, on the part's textured-front triangles. Every other binding is a
//! shaded layer, drawn under the light like the paint below it. Each
//! triangle shows at most one shaded layer: the first binding of its part,
//! in texture order, whose [`TextureSurface`] admits the triangle, leaving
//! out a layer that belongs to another face set than the one shown
//! ([`TextureContent::Surface`], [`Model::shaded_layer_in`]). A
//! shaded layer fades out where the rest surface turns away from the
//! direction its drawing was projected along: by the rest normal's z for
//! a front binding, and by −z for [`TextureSurface::FacingBack`].
//!
//! A part may also carry one drawing that runs straight through it
//! ([`TextureSurface::Through`], [`Model::through_layer`]): the cuts between
//! a hull's panels, say, which lie the same on its front, its sides and its
//! back. It takes the place of the triangle's shaded layer as far as that
//! one has faded out, and all of it where the triangle has none, so the
//! same colour drawn in both runs on without a step round a rounded edge.
//! It never fades itself.
//!
//! A model lists every binding whichever textures were rasterized.
//!
//! # The pixel finish
//!
//! A builder may have a part drawn as flat-coloured voxels instead of
//! shaded. Its mesh then carries, for every vertex, the direction its quad
//! faced at rest, the vertex's place in the quad in voxels and which of
//! the quad's edges are steps ([`Mesh::pixel_finish`],
//! [`crate::mesh::QuadCorner`]), and its material a colour for each
//! direction and an outline colour ([`Material::directions`]). A renderer
//! colours each face by its rest direction whatever the pose, with no
//! lighting, samples the part's textures nearest-neighbour, so each texel
//! keeps its square edges, and draws a line [`STEP_LINE`] voxels wide in
//! the outline colour along each step edge.
//!
//! # The knit finish
//!
//! A knitted part's mesh carries each vertex's place in the knitting: its
//! angle round its round, its row and its round's perimeter in rows
//! ([`Mesh::knit`], [`crate::mesh::KnitCoord`]); its material carries a
//! [`Yarn`]: the yarns' tones, a row table giving each row its yarn and
//! decrease, and the column rule ([`Material::yarn`]). A renderer shades
//! the part as any other, its colour each row's plain yarn colour, and
//! draws the rows as grooves and the stitches over it as large as the
//! creature's knit detail size and the rows' size on screen allow
//! ([`GROOVES_FROM`], [`STITCHES_FROM`]). Felt and embroidery thread are
//! finishes ([`Finish::FELT`], [`Finish::THREAD`]).
//!
//! # The border and the ground shadow
//!
//! The 2D drawings stroke a dark border round every part and lay a flat
//! ellipse on the ground. A model carries both as its builder reads them
//! from the drawing's layout: the border's width ([`Model::border`]), its
//! colour round each part ([`Material::ink`]) and the ellipse
//! ([`Model::ground_shadow`]). A renderer draws the border outside the
//! parts, one width all over the creature on screen whatever each part's
//! distance, so that it reads as a drawn line.
#![deny(missing_docs)]

mod bound;
pub mod camera;
mod digest;
mod finish;
pub mod fit;
mod ground;
mod picture;
mod pixel;
mod skin;
mod yarn;

pub use camera::{
    Bounds, Camera, AZIMUTH, ELEVATION, FILL, FOV_Y, FRAME_PX, REACH_SAMPLES_PER_SECOND,
};
pub use digest::mesh_bytes;
pub use finish::{Emission, Finish, Material, FINISHES};
pub use ground::GroundShadow;
pub(crate) use picture::PictureSource;
pub use picture::{tree_ink, Picture};
pub use pixel::{DirectionColours, DIRECTION_STEPS, FLOOR_ABOVE_OUTLINE, STEP_LINE};
pub use skin::{strongest, Skin, INFLUENCES, WEIGHT_SUM_TOLERANCE};
pub use yarn::{
    Columns, Decrease, KnitRow, Yarn, YarnTones, GROOVES_FROM, ROW_SCALE, STITCHES_FROM,
};

use std::sync::OnceLock;

use avatar_small_robots::{Mood, MOODS};

use crate::knitted_toys::KnittedToysExtension;
use crate::mesh::Mesh;
use crate::motion::Motion;
use crate::pixel_critters::PixelCrittersExtension;
use crate::robot::RobotExtension;
use crate::sprouts::SproutsExtension;
use crate::wild::WildExtension;
use crate::wild_plus::WildPlusExtension;

/// The edge of every texture in pixels when built with the default
/// [`BuildOptions`].
pub const TEXTURE_PX: u32 = 256;

/// The smallest texture edge in pixels a model or a face set may be drawn
/// at.
pub const TEXTURE_PX_MIN: u32 = 64;

/// The largest texture edge in pixels a model or a face set may be drawn
/// at.
pub const TEXTURE_PX_MAX: u32 = 512;

/// Bytes of one RGBA8 texture at the default edge, [`TEXTURE_PX`].
pub const TEXTURE_BYTES: usize = (TEXTURE_PX * TEXTURE_PX * 4) as usize;

/// The face slot of a part that shows no face texture.
pub const NO_FACE: u32 = 0;

/// The face slot of the creature's own face: on a small robot the head's
/// face. Slots 2 and 3 are a small robot's left (−x) and right stalk eyes.
pub const FACE: u32 = 1;

/// How wide a creature's border is, as a share of its 2D drawing's stroke.
/// Half of a drawing's stroke covers the shape it runs round, while the
/// border lies wholly outside its part, and a solid's shading already sets
/// it off from the page, so a border as wide as the stroke looks much
/// heavier than the drawing's line.
pub const BORDER_SHARE: f64 = 0.45;

/// A creature built from a genome, as plain data.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Model {
    /// Every part, in the order its builder makes them.
    pub parts: Vec<Part>,
    /// Materials, which parts index.
    pub materials: Vec<Material>,
    /// Bones in parent-first order.
    pub bones: Vec<Bone>,
    /// Named attachment points.
    pub anchors: Vec<Anchor>,
    /// Indices of the parts that touch the floor at rest; empty when the
    /// creature hovers.
    pub grounded: Vec<usize>,
    /// Every texture with its binding, whichever were rasterized, in the
    /// order its builder fixes. Pixels are present for the shaded layers
    /// and the face sets of [`BuildOptions::moods`], unless the model was
    /// built with [`BuildOptions::textures`] off.
    pub textures: Vec<Texture>,
    /// Mood postures, idle, reactions and status loops, for
    /// [`crate::motion::Actor`] to pose the model with.
    pub motion: Motion,
    /// How wide the border round the creature's parts is, in model units:
    /// [`BORDER_SHARE`] of the 2D drawing's stroke width, on the drawing's
    /// own scale. `None`
    /// for a creature with no border, whose drawing has none to show round
    /// a part or shows it in the parts themselves.
    pub border: Option<f64>,
    /// The shadow the 2D drawing lays on the ground; `None` for a creature
    /// whose drawing has none.
    pub ground_shadow: Option<GroundShadow>,
    /// What only a small robot has, keyed by part index where it belongs
    /// to parts; `None` for a creature of another type.
    pub robot: Option<RobotExtension>,
    /// What only a Wild creature has; `None` for a creature of another
    /// type.
    pub wild: Option<WildExtension>,
    /// What only a Wild++ creature has; `None` for a creature of another
    /// type.
    pub wild_plus: Option<WildPlusExtension>,
    /// What only a Pixel critter has; `None` for a creature of another
    /// type.
    pub pixel_critters: Option<PixelCrittersExtension>,
    /// What only a Sprout has; `None` for a creature of another type.
    pub sprouts: Option<SproutsExtension>,
    /// What only a knitted toy has; `None` for a creature of another type.
    pub knitted_toys: Option<KnittedToysExtension>,
    /// The reach box and the stage camera, worked out on first use.
    framing: OnceLock<(Bounds, Camera)>,
    /// A box holding the reach box, worked out on first use.
    bound: OnceLock<Bounds>,
    /// What works out the creature's 2D picture; `None` for a model made
    /// without one.
    picture_source: Option<PictureSource>,
    /// The 2D picture, worked out on first use.
    picture: OnceLock<Option<Picture>>,
}

impl Model {
    /// A model of these parts, materials, bones, anchors, grounded parts,
    /// textures and motion, with no type's extension.
    pub fn new(
        parts: Vec<Part>,
        materials: Vec<Material>,
        bones: Vec<Bone>,
        anchors: Vec<Anchor>,
        grounded: Vec<usize>,
        textures: Vec<Texture>,
        motion: Motion,
    ) -> Self {
        Self {
            parts,
            materials,
            bones,
            anchors,
            grounded,
            textures,
            motion,
            border: None,
            ground_shadow: None,
            robot: None,
            wild: None,
            wild_plus: None,
            pixel_critters: None,
            sprouts: None,
            knitted_toys: None,
            framing: OnceLock::new(),
            bound: OnceLock::new(),
            picture_source: None,
            picture: OnceLock::new(),
        }
    }

    /// The same model whose 2D picture is `picture`, for a model a builder
    /// outside this crate makes.
    pub fn with_picture(self, picture: Picture) -> Self {
        let source = PictureSource::new(move || Some(picture));
        self.with_picture_source(source)
    }

    /// The same model whose 2D picture `source` works out when first asked
    /// for.
    pub(crate) fn with_picture_source(mut self, source: PictureSource) -> Self {
        self.picture_source = Some(source);
        self.picture = OnceLock::new();
        self
    }

    /// Where the creature's own 2D picture lies at rest: the square
    /// `avatar::render_image` draws for the row the model was built from,
    /// the neutral drawing's ink in it without the ground shadow, and how
    /// the drawing's units map to model space ([`Picture`]). `None` for a
    /// model made by [`Model::new`] alone, with no picture given.
    ///
    /// Building a model does not work it out: it draws the 2D tree, which
    /// some builds' budgets have no room for, and only a creature fitted to
    /// its picture on the stage needs it. The first call works it out and
    /// keeps it, so later calls, and clones made after it, return at once.
    pub fn picture(&self) -> Option<Picture> {
        *self.picture.get_or_init(|| {
            self.picture_source
                .as_ref()
                .and_then(PictureSource::picture)
        })
    }

    /// Whether [`Self::picture`] is worked out, so that it returns at once.
    /// It never works it out, nor waits for a thread working it out.
    pub fn pictured(&self) -> bool {
        self.picture.get().is_some()
    }

    /// The box the stage camera is fitted to: it holds every vertex at rest
    /// and in each pose sampled [`REACH_SAMPLES_PER_SECOND`] times a second,
    /// with the idle layer off, through everything the creature does from
    /// rest in each mood: its posture, every reaction, every status loop,
    /// every reaction played over every status loop once the loop has faded
    /// in, and the blend to each other mood.
    ///
    /// Building a model does not work it out: sampling those poses takes
    /// longer than the rest of the build, and only a creature shown alone
    /// on the stage needs it. The first call to this or [`Self::camera`]
    /// works out both and keeps them, so later calls, and clones made
    /// after it, return at once.
    pub fn reach(&self) -> Bounds {
        self.framing().0
    }

    /// The three-quarter stage camera that frames this creature through
    /// everything it does: [`camera::frame_box`] of [`Self::reach`] from
    /// [`AZIMUTH`] and [`ELEVATION`] on a square frame, unzoomed, bit for
    /// bit. Worked out on first use, as [`Self::reach`] is.
    pub fn camera(&self) -> Camera {
        self.framing().1
    }

    fn framing(&self) -> &(Bounds, Camera) {
        self.framing.get_or_init(|| camera::stage(self))
    }

    /// Whether [`Self::reach`] and [`Self::camera`] are worked out, so
    /// that they return at once. It never works them out, nor waits for a
    /// thread working them out.
    pub fn framed(&self) -> bool {
        self.framing.get().is_some()
    }

    /// A box holding [`Self::reach`], never smaller on any side, that does
    /// not pose the model: worked out from the rest skeleton and vertices
    /// and the largest turn, offset and scale the motion gives each bone
    /// (see `model/bound.rs` for why it holds every pose the reach box
    /// samples). It takes under a millisecond where the reach box takes
    /// tens. It is proven but loose: it lets each bone turn its whole
    /// allowed angle about any axis, so it is a few model units larger than
    /// the reach box on each side, and is meant only for sizing a plaza
    /// creature's texture layers, never for framing. For motion it cannot
    /// bound (a scale that could go below zero, or a skeleton out of
    /// parent-first order) it is the reach box itself. Worked out on first
    /// use and kept, as [`Self::reach`] is; it never works out the reach box
    /// otherwise.
    pub fn bound(&self) -> Bounds {
        *self
            .bound
            .get_or_init(|| bound::bound(self).unwrap_or_else(|| self.reach()))
    }

    /// The number of triangles over every part.
    pub fn triangle_count(&self) -> usize {
        self.parts.iter().map(|p| p.mesh.triangles.len()).sum()
    }

    /// The bytes of every texture at its edge, whether or not its pixels
    /// were drawn.
    pub fn texture_bytes(&self) -> usize {
        self.textures
            .iter()
            .map(|t| t.px as usize * t.px as usize * 4)
            .sum()
    }

    /// The index of the bone with this name.
    pub fn bone(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == name)
    }

    /// The anchor with this name.
    pub fn anchor(&self, name: &str) -> Option<&Anchor> {
        self.anchors.iter().find(|a| a.name == name)
    }

    /// The shaded layer triangle `triangle` of part `part` shows while the
    /// neutral face set shows: [`Self::shaded_layer_in`] for
    /// [`Mood::Neutral`]. On a model whose shaded layers belong to no mood
    /// (every type but Wild++) it is the first texture bound to the part,
    /// in texture order, that is not a face texture and whose surface
    /// admits the triangle (see [`TextureSurface::admits`]), whatever the
    /// face set. `None` when no binding of the part admits it.
    ///
    /// # Panics
    ///
    /// Panics when the part or the triangle does not exist.
    pub fn shaded_layer(&self, part: usize, triangle: usize) -> Option<usize> {
        self.shaded_layer_in(part, triangle, Mood::Neutral)
    }

    /// The shaded layer triangle `triangle` of part `part` shows while the
    /// face set of `mood` shows, as an index into [`Self::textures`]: the
    /// first texture bound to the part, in texture order, that is not a
    /// face texture, that belongs to no mood or to `mood` (a
    /// [`TextureContent::Surface`] belongs to its mood), and whose surface
    /// admits the triangle (see [`TextureSurface::admits`]). `None` when no
    /// such binding admits it. The drawing that runs through the part
    /// ([`Self::through_layer`]) is not one of them.
    ///
    /// # Panics
    ///
    /// Panics when the part or the triangle does not exist.
    pub fn shaded_layer_in(&self, part: usize, triangle: usize, mood: Mood) -> Option<usize> {
        let mesh = &self.parts[part].mesh;
        let textured_front = mesh.textured_front[triangle];
        let facing = facing(mesh, triangle);
        self.textures.iter().position(|t| {
            t.binding.part == part
                && !t.binding.content.is_face()
                && !t.binding.surface.is_through()
                && t.binding.content.mood().is_none_or(|m| m == mood)
                && t.binding.surface.admits(textured_front, facing)
        })
    }

    /// The drawing that runs straight through part `part`, as an index into
    /// [`Self::textures`]: the first texture bound to it with
    /// [`TextureSurface::Through`]. Every triangle of the part shows it
    /// where its own shaded layer does not.
    pub fn through_layer(&self, part: usize) -> Option<usize> {
        self.textures
            .iter()
            .position(|t| t.binding.part == part && t.binding.surface.is_through())
    }
}

/// Which way a triangle of `mesh` faces at rest: the sign of its outward
/// normal's z, from its corners' x and y in winding order.
pub fn facing(mesh: &Mesh, triangle: usize) -> Facing {
    let [a, b, c] = mesh.triangles[triangle].map(|i| mesh.positions[i as usize]);
    let z = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if z > 0.0 {
        Facing::Front
    } else if z < 0.0 {
        Facing::Back
    } else {
        Facing::Edge
    }
}

/// Which way a triangle's outward normal points along z at rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    /// z > 0: toward the viewer of the front.
    Front,
    /// z < 0: away from the viewer of the front.
    Back,
    /// z = 0: edge-on to the front.
    Edge,
}

/// How to build a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct BuildOptions {
    /// Whether to rasterize the textures. Off, every texture keeps its
    /// binding and has no pixels; the geometry is the same.
    pub textures: bool,
    /// The edge in pixels every rasterized texture is drawn at: a power of
    /// two from [`TEXTURE_PX_MIN`] to [`TEXTURE_PX_MAX`]. [`TEXTURE_PX`] by
    /// default.
    pub texture_px: u32,
    /// The moods whose face sets are rasterized, as drawn and blinking.
    /// The other moods' faces keep their bindings without pixels; the
    /// shaded layers are always rasterized when [`Self::textures`] is on.
    /// Every mood by default.
    pub moods: MoodSet,
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            textures: true,
            texture_px: TEXTURE_PX,
            moods: MoodSet::ALL,
        }
    }
}

impl BuildOptions {
    /// Options that leave the textures undrawn.
    pub fn untextured() -> Self {
        Self {
            textures: false,
            ..Self::default()
        }
    }

    /// These options with every texture drawn at `px` pixels a side.
    pub fn with_texture_px(self, px: u32) -> Self {
        Self {
            texture_px: px,
            ..self
        }
    }

    /// These options with only the face sets of `moods` rasterized.
    pub fn with_moods(self, moods: MoodSet) -> Self {
        Self { moods, ..self }
    }
}

/// A set of moods, such as the moods whose face sets a build rasterizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MoodSet {
    /// Bit i stands for the i-th mood of [`MOODS`].
    bits: u8,
}

impl MoodSet {
    /// Every mood.
    pub const ALL: Self = Self {
        bits: (1 << MOODS.len()) - 1,
    };

    /// No mood.
    pub const NONE: Self = Self { bits: 0 };

    fn bit(mood: Mood) -> u8 {
        let index = MOODS
            .iter()
            .position(|m| *m == mood)
            .expect("MOODS lists every mood");
        1 << index
    }

    /// This set with `mood` added.
    pub fn with(self, mood: Mood) -> Self {
        Self {
            bits: self.bits | Self::bit(mood),
        }
    }

    /// Whether `mood` is in the set.
    pub fn contains(self, mood: Mood) -> bool {
        self.bits & Self::bit(mood) != 0
    }
}

impl Default for MoodSet {
    /// Every mood, as a default build rasterizes.
    fn default() -> Self {
        Self::ALL
    }
}

impl FromIterator<Mood> for MoodSet {
    fn from_iter<I: IntoIterator<Item = Mood>>(moods: I) -> Self {
        moods.into_iter().fold(Self::NONE, Self::with)
    }
}

/// Refuses a texture edge outside the allowed powers of two.
pub(crate) fn check_texture_px(px: u32) {
    assert!(
        px.is_power_of_two() && (TEXTURE_PX_MIN..=TEXTURE_PX_MAX).contains(&px),
        "a texture edge is a power of two from {TEXTURE_PX_MIN} to {TEXTURE_PX_MAX} px, not {px}"
    );
}

/// The openings a talking face is drawn at, as the amounts the 2D type
/// opens the mouth by (such as
/// [`avatar_small_robots::Creature::talking_face_layer`]): the mood's own
/// mouth (the face set's own textures), half open and fully open.
pub const TALK_OPENINGS: [f64; 3] = [0.0, 0.5, 1.0];

/// The talking faces a model with a face has beside [`Model::textures`]:
/// for one mood, half open and fully open, each as drawn and blinking.
pub const TALK_FACES: usize = 4;

/// The opening nearest a smoothed speaking level
/// ([`crate::motion::Pose::speech`]), as an index into [`TALK_OPENINGS`];
/// a level exactly between two takes the wider one.
pub fn talk_opening(level: f64) -> usize {
    let mut best = 0;
    for (i, opening) in TALK_OPENINGS.iter().enumerate() {
        if (level - opening).abs() <= (level - TALK_OPENINGS[best]).abs() {
            best = i;
        }
    }
    best
}

/// The index among a mood's talking faces of the face at `opening` (an
/// index into [`TALK_OPENINGS`]), as drawn or blinking: `None` for the
/// mood's own mouth, which the face set draws.
pub fn talk_index(opening: usize, blinking: bool) -> Option<usize> {
    (1..TALK_OPENINGS.len())
        .contains(&opening)
        .then(|| 2 * (opening - 1) + usize::from(blinking))
}

/// Where a model's talking faces lie: the binding of its face, whose
/// canvas every mood's face shares; `None` for a model without one.
pub fn talk_binding(model: &Model) -> Option<TextureBinding> {
    model
        .textures
        .iter()
        .find(|t| matches!(t.binding.content, TextureContent::Face { .. }))
        .map(|t| t.binding)
}

/// The places a renderer keeps a model's textures in: one for each of
/// [`Model::textures`], in their order, then, on a model with a face,
/// [`TALK_FACES`] for the talking faces of the mood shown, in
/// [`talk_index`] order, each lying where [`talk_binding`] lies.
pub fn texture_slots(model: &Model) -> usize {
    model.textures.len() + talk_binding(model).map_or(0, |_| TALK_FACES)
}

/// The place among [`texture_slots`] of the talking face at `opening`, as
/// drawn or blinking: `None` for the mood's own mouth, or a model without
/// a face.
pub fn talk_slot(model: &Model, opening: usize, blinking: bool) -> Option<usize> {
    talk_binding(model)?;
    Some(model.textures.len() + talk_index(opening, blinking)?)
}

/// One mesh of a model with one material, hung on one bone or skinned.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Part {
    /// A name unique within the model, such as `head` or `arm.L.upper`.
    pub name: String,
    /// Index into [`Model::materials`].
    pub material: usize,
    /// The geometry at rest, in model space. Projection coordinates are in
    /// the units the part's texture bindings place their canvases in,
    /// which the type's builder documents.
    pub mesh: Mesh,
    /// How the part follows the skeleton.
    pub skin: Skin,
    /// The face slot a face texture on the part fills: [`NO_FACE`] when
    /// none lies on it, [`FACE`] for the creature's face, and 2 and 3 for
    /// a small robot's left and right stalk eyes. A renderer shows the
    /// slot's texture, as the pose chooses it, on the part's
    /// textured-front triangles.
    pub face_slot: u32,
}

impl Part {
    /// A part with no face slot.
    pub fn new(name: impl Into<String>, material: usize, mesh: Mesh, skin: Skin) -> Self {
        Self {
            name: name.into(),
            material,
            mesh,
            skin,
            face_slot: NO_FACE,
        }
    }

    /// This part showing face slot `slot`.
    pub fn with_face_slot(self, slot: u32) -> Self {
        Self {
            face_slot: slot,
            ..self
        }
    }
}

/// One bone of the skeleton.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Bone {
    /// The bone's name, unique within the model, such as `head` or
    /// `upperarm.L` (`.L` is −x).
    pub name: String,
    /// Index of the parent bone; `None` only for `root`.
    pub parent: Option<usize>,
    /// The joint's rest position in model space.
    pub joint: [f64; 3],
    /// Rest matrix, joint to model, column-major: the translation to
    /// `joint`, since every rest rotation is the identity.
    pub rest: [f64; 16],
}

impl Bone {
    /// A bone whose joint rests at `joint`, with the rest matrix that
    /// translates to it.
    pub fn new(name: impl Into<String>, parent: Option<usize>, joint: [f64; 3]) -> Self {
        let j = joint;
        Self {
            name: name.into(),
            parent,
            joint: j,
            rest: [
                1.0, 0.0, 0.0, 0.0, //
                0.0, 1.0, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, //
                j[0], j[1], j[2], 1.0,
            ],
        }
    }
}

/// A named point that follows a bone.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Anchor {
    /// `ground`, `headTop`, `face`, `hand.L` or `hand.R`.
    pub name: &'static str,
    /// The bone it follows; `None` for `ground`, which stays at the
    /// contact point whatever the root does.
    pub bone: Option<usize>,
    /// Offset from the bone's joint at rest, in model units; for `ground`
    /// the point itself.
    pub offset: [f64; 3],
}

impl Anchor {
    /// An anchor at `offset` from `bone`'s joint, or at `offset` itself
    /// when it follows no bone.
    pub fn new(name: &'static str, bone: Option<usize>, offset: [f64; 3]) -> Self {
        Self { name, bone, offset }
    }
}

/// One square RGBA8 texture and where it lies.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Texture {
    /// Where the texture is sampled.
    pub binding: TextureBinding,
    /// The texture's edge in pixels, which every texture of the model
    /// shares: [`BuildOptions::texture_px`] of its build.
    pub px: u32,
    /// `px` × `px` × 4 bytes, rows top first, sRGB premultiplied by alpha;
    /// `None` when not rasterized: built without textures, or a face of a
    /// mood outside [`BuildOptions::moods`].
    pub pixels: Option<Vec<u8>>,
}

impl Texture {
    /// A texture of `px` pixels a side at `binding`, with its pixels when
    /// they were drawn.
    pub fn new(binding: TextureBinding, px: u32, pixels: Option<Vec<u8>>) -> Self {
        Self {
            binding,
            px,
            pixels,
        }
    }
}

/// What a texture shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TextureContent {
    /// The face in a mood, as drawn or blinking.
    Face {
        /// The mood the face is drawn in.
        mood: Mood,
        /// Whether every open eye is drawn shut.
        blinking: bool,
    },
    /// One of a small robot's stalk eyes in a mood: 0 is the left (−x)
    /// eye.
    StalkEye {
        /// Which eye.
        eye: usize,
        /// The mood it is drawn in.
        mood: Mood,
        /// Whether it is drawn shut.
        blinking: bool,
    },
    /// Surface marks, shaded like the paint under them: a small robot's
    /// hull marks.
    Marks,
    /// A small robot's chest fitting's drawing on the front of its plate,
    /// shaded like the paint under it. Only chests drawn on a plate have
    /// one; a lamp, gauge or LED chest is geometry that moves or lights up
    /// instead.
    Chest,
    /// The paint on a body's front in a mood, shaded like the skin under
    /// it: a Wild++ creature's flat paint, hide pattern, belly, creases
    /// and that mood's skin paint (eye patches, blush, freckles). It is a
    /// shaded layer, not a face texture, but it belongs to its mood's face
    /// set. A renderer must take it from the same face set as the face: on
    /// each triangle its surface admits it shows the surface of the face
    /// set the pose shows ([`Model::shaded_layer_in`]), switching it on the
    /// same frame as the face, and keeps a mood's surface resident exactly
    /// while that mood's faces are.
    Surface {
        /// The mood the paint is drawn in.
        mood: Mood,
    },
}

impl TextureContent {
    /// Whether the texture is a face texture, which a part's face slot
    /// shows unlit as the pose chooses it, rather than a shaded layer.
    pub fn is_face(self) -> bool {
        matches!(self, Self::Face { .. } | Self::StalkEye { .. })
    }

    /// The mood whose face set the texture belongs to: the mood a face
    /// texture or a [`Self::Surface`] is drawn in; `None` for a shaded
    /// layer every mood shares.
    pub fn mood(self) -> Option<Mood> {
        match self {
            Self::Face { mood, .. } | Self::StalkEye { mood, .. } | Self::Surface { mood } => {
                Some(mood)
            }
            _ => None,
        }
    }
}

/// Which triangles of its part a texture may cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TextureSurface {
    /// Only triangles tagged textured front ([`Mesh::textured_front`]).
    TexturedFront,
    /// Every triangle whose outward normal has z > 0.
    FacingFront,
    /// Every triangle whose outward normal has z < 0: the back, which a
    /// drawing projected along −z covers. A shaded layer bound so fades by
    /// the rest normal's −z.
    FacingBack,
    /// Every triangle, whichever way it faces: a drawing that runs straight
    /// through the solid along z, so that each point of its surface shows
    /// the drawing at its own x and y. It shows as far as the triangle's
    /// shaded layer does not ([`Model::through_layer`]) and never fades.
    Through,
}

impl TextureSurface {
    /// Whether a triangle may show a texture bound with this surface, from
    /// its textured-front tag and which way its outward normal points at
    /// rest ([`facing`]).
    pub fn admits(self, textured_front: bool, facing: Facing) -> bool {
        match self {
            Self::TexturedFront => textured_front,
            Self::FacingFront => facing == Facing::Front,
            Self::FacingBack => facing == Facing::Back,
            Self::Through => true,
        }
    }

    /// Whether the drawing runs straight through the solid.
    pub fn is_through(self) -> bool {
        self == Self::Through
    }

    /// Whether the drawing was projected onto the back, along −z, so it
    /// fades by the rest normal's −z rather than its z.
    pub fn is_back(self) -> bool {
        self == Self::FacingBack
    }
}

/// Where a texture lies: `uv = (projection − origin) / extent` on both
/// axes, over the part's projection coordinates. On one surface shaded
/// layers draw over the paint (shaded like it) and faces over them
/// (unlit).
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct TextureBinding {
    /// Index into [`Model::parts`].
    pub part: usize,
    /// What the texture shows.
    pub content: TextureContent,
    /// Which triangles may show it.
    pub surface: TextureSurface,
    /// The canvas's top-left corner in the part's projection coordinates
    /// (y down).
    pub origin: [f64; 2],
    /// The canvas edge C in projection units; the canvas is square.
    pub extent: u32,
}

impl TextureBinding {
    /// A binding of `content` to part `part`, on the triangles `surface`
    /// admits, over the square canvas with top-left corner `origin` and
    /// edge `extent`.
    pub fn new(
        part: usize,
        content: TextureContent,
        surface: TextureSurface,
        origin: [f64; 2],
        extent: u32,
    ) -> Self {
        Self {
            part,
            content,
            surface,
            origin,
            extent,
        }
    }

    /// The texture coordinate of a projection coordinate, or `None` outside
    /// the canvas, where the texture contributes nothing.
    pub fn uv(&self, projection: [f64; 2]) -> Option<[f64; 2]> {
        let c = f64::from(self.extent);
        let uv = [
            (projection[0] - self.origin[0]) / c,
            (projection[1] - self.origin[1]) / c,
        ];
        uv.iter().all(|v| (0.0..=1.0).contains(v)).then_some(uv)
    }
}

#[cfg(test)]
mod tests {
    use avatar_small_robots::GENOME_LEN;

    use super::*;
    use crate::robot::build_with;

    /// A part may carry a layer on its front and another on its back: each
    /// triangle shows the first its surface admits, the back layer only on
    /// triangles facing away from the front, and an edge-on triangle
    /// neither.
    #[test]
    fn a_part_shows_its_front_layer_in_front_and_its_back_layer_behind() {
        let mut model = build_with(&[7; GENOME_LEN], BuildOptions::untextured());
        let part = 0;
        model.textures.retain(|t| t.binding.part != part);
        let layer = |surface| {
            let binding =
                TextureBinding::new(part, TextureContent::Marks, surface, [-500.0, -500.0], 1000);
            Texture::new(binding, TEXTURE_PX, None)
        };
        model.textures.push(layer(TextureSurface::FacingFront));
        model.textures.push(layer(TextureSurface::FacingBack));
        let (front, back) = (model.textures.len() - 2, model.textures.len() - 1);
        let mesh = &model.parts[part].mesh;
        let mut seen = [0; 2];
        for t in 0..mesh.triangles.len() {
            let want = match facing(mesh, t) {
                Facing::Front => Some(front),
                Facing::Back => Some(back),
                Facing::Edge => None,
            };
            assert_eq!(model.shaded_layer(part, t), want, "triangle {t}");
            match want {
                Some(i) if i == front => seen[0] += 1,
                Some(_) => seen[1] += 1,
                None => {}
            }
        }
        assert!(seen[0] > 0 && seen[1] > 0, "{seen:?}");
        // With the back layer alone, the front shows nothing.
        model.textures.remove(front);
        let back = model.textures.len() - 1;
        let mesh = &model.parts[part].mesh;
        for t in 0..mesh.triangles.len() {
            let want = (facing(mesh, t) == Facing::Back).then_some(back);
            assert_eq!(model.shaded_layer(part, t), want, "triangle {t}");
        }
    }

    #[test]
    fn each_surface_admits_its_own_triangles() {
        use Facing::{Back, Edge, Front};
        let admits = |s: TextureSurface| {
            [
                (true, Front),
                (false, Front),
                (false, Back),
                (true, Back),
                (false, Edge),
            ]
            .map(|(tagged, facing)| s.admits(tagged, facing))
        };
        assert_eq!(
            admits(TextureSurface::TexturedFront),
            [true, false, false, true, false]
        );
        assert_eq!(
            admits(TextureSurface::FacingFront),
            [true, true, false, false, false]
        );
        assert_eq!(
            admits(TextureSurface::FacingBack),
            [false, false, true, true, false]
        );
        assert!(TextureSurface::FacingBack.is_back());
        assert!(!TextureSurface::FacingFront.is_back());
        assert!(!TextureSurface::TexturedFront.is_back());
    }
}
