//! Stored-avatar type and generation-version routing, and the finished image
//! drawn from a stored avatar.
//!
//! A registry row names the representation that produced its genome. Routing
//! preserves that name rather than selecting a newer renderer, because a
//! generator change must never silently change an existing avatar.

use avatar_genome::{decode, Genome};
use avatar_phenotype::Q32;
use avatar_raster::{rasterize_tree, Image, ImageOptions, RasterError, MAX_SIZE_PX};
use avatar_svg::wild::{self, Generation};
use avatar_svg::{build_render_tree, Mood, RenderError, RenderParams, RenderTree, Rgb};

/// The stable registry type for the classic creature representation.
pub const CLASSIC: &str = "creature.classic";

/// The stable registry type for the wild creature representation.
pub const WILD: &str = "creature.wild";

/// The stable registry type for wild-plus: the wild body with more masses,
/// limbs, a coat and a hide pattern, drawn by `avatar_wild_plus`.
pub const WILD_PLUS: &str = "creature.wild-plus";

/// The stable registry type for sprouts: small plant creatures, drawn by
/// `avatar_sprouts`.
pub const SPROUTS: &str = "creature.sprouts";

/// The stable registry type for pixel critters: pixel-art creatures on a
/// 24 by 24 grid, drawn by `avatar_pixel_critters`.
pub const PIXEL_CRITTERS: &str = "creature.pixel-critters";

/// The stable registry type for knitted toys: crocheted plush creatures,
/// drawn by `avatar_knitted_toys`.
pub const KNITTED_TOYS: &str = "creature.knitted-toys";

/// The stable registry type for small robots: little machines, drawn by
/// `avatar_small_robots`.
pub const SMALL_ROBOTS: &str = "creature.small-robots";

/// The stable registry type for drawn heads: flat, front-facing heads drawn
/// in ink, drawn by `avatar_drawn_heads`.
pub const DRAWN_HEADS: &str = "creature.drawn-heads";

/// The stable registry type for folded paper: small animals cut from flat
/// planes, drawn by `avatar_folded_paper`.
pub const FOLDED_PAPER: &str = "creature.folded-paper";

/// The stable registry type for abstract: a round print with an abstract
/// pattern and no face, drawn by `avatar_abstract`. This library draws it,
/// but [`types`] does not list it yet.
pub const ABSTRACT: &str = "creature.abstract";

/// A creature type a person can pick for an avatar, as [`types`] lists it.
/// Only this crate builds one; marked non-exhaustive so a later release can
/// add a field without breaking code that reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct TypeInfo {
    /// The type string stored as `avatar_type` (one of the public constants).
    pub wire: &'static str,
    /// The version a new avatar of this type is written at: the version to
    /// store when an avatar is created with this type, or when an existing
    /// avatar changes to it.
    ///
    /// It moves to a newer version only in a release after every app can
    /// draw that version. A version first ships in
    /// [`versions`](Self::versions), so that apps learn to draw it, and
    /// becomes `current_version` in a later release; an app that wrote a
    /// version other apps cannot draw yet would leave them drawing nothing.
    /// Readers must still draw every version in `versions`, because a stored
    /// avatar keeps the version it was written at.
    pub current_version: u32,
    /// Every version this library draws, oldest first.
    pub versions: &'static [u32],
    /// The name a person sees.
    pub label: &'static str,
}

/// Every type with a catalogue entry, the offered ones first.
static TYPES: [TypeInfo; 9] = [
    TypeInfo {
        wire: WILD,
        current_version: 6,
        versions: &[1, 2, 3, 4, 5, 6],
        label: "Wild",
    },
    TypeInfo {
        wire: WILD_PLUS,
        current_version: 4,
        versions: &[1, 2, 3, 4],
        label: "Wild++",
    },
    TypeInfo {
        wire: SPROUTS,
        current_version: 4,
        versions: &[1, 2, 3, 4],
        label: "Sprouts",
    },
    TypeInfo {
        wire: PIXEL_CRITTERS,
        current_version: 4,
        versions: &[1, 2, 3, 4],
        label: "Pixel critters",
    },
    TypeInfo {
        wire: KNITTED_TOYS,
        current_version: 4,
        versions: &[1, 2, 3, 4],
        label: "Knitted toys",
    },
    TypeInfo {
        wire: SMALL_ROBOTS,
        current_version: 4,
        versions: &[1, 2, 3, 4],
        label: "Small robots",
    },
    TypeInfo {
        wire: DRAWN_HEADS,
        current_version: 4,
        versions: &[1, 2, 3, 4],
        label: "Drawn heads",
    },
    TypeInfo {
        wire: FOLDED_PAPER,
        current_version: 1,
        versions: &[1],
        label: "Folded paper",
    },
    TypeInfo {
        wire: ABSTRACT,
        current_version: 1,
        versions: &[1],
        label: "Abstract",
    },
];

/// How many entries of [`TYPES`] a person can pick, and [`types`] therefore
/// lists. A new type enters `TYPES` after them, so that the apps learn to
/// draw it, and is counted here only in a release after every app can: a
/// person who picked it earlier would see nothing in the other apps.
const OFFERED: usize = 8;

/// The creature types a person can pick for an avatar, in the order an app
/// shows them, so that every app offers the same names in the same order
/// and writes the same version.
///
/// [`CLASSIC`] is not listed: it is no longer offered for new avatars, and
/// only the avatars of retired agents, which are no longer in use, still
/// store it. Dispatch still draws it, at version 2, for those avatars.
/// [`ABSTRACT`] is not listed yet either: a new type is drawn first and
/// offered in a later release, once every app can draw it.
///
/// ```
/// use avatar::{render_tree_for_bytes, types, Mood, WILD};
///
/// let genome = vec![7_u8; 16_384];
/// for info in types() {
///     assert!(info.versions.contains(&info.current_version));
///     render_tree_for_bytes(&genome, info.wire, info.current_version, Mood::Neutral)
///         .expect("every listed type draws at its current version");
/// }
/// assert_eq!(types()[0].wire, WILD);
/// assert_eq!(types()[0].label, "Wild");
/// ```
pub fn types() -> &'static [TypeInfo] {
    &TYPES[..OFFERED]
}

const CLASSIC_VERSION: u32 = 2;
const CLASSIC_GENOME_BYTES: usize = 1_024;
const CLASSIC_CANVAS: u32 = 10_000;

/// The genome length of the eight types that read the stored genome wild
/// reads: the same 16,384 bytes, so a row can change between these types
/// and wild without a new genome.
const WILD_GENOME_BYTES: usize = wild::GENOME_LEN;

/// Why a stored avatar could not be rendered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DispatchError {
    /// The registry named a representation this library does not implement.
    UnsupportedType { requested: String },
    /// The representation is known, but this generation was not shipped here.
    UnsupportedVersion { avatar_type: String, requested: u32 },
    /// The stored bytes do not fit the selected representation's genome layout.
    GenomeLength { expected: usize, actual: usize },
    /// The selected renderer rejected one of its own render-time inputs.
    Render(RenderError),
    /// The requested image edge length was outside `1..=MAX_SIZE_PX` pixels.
    /// Only [`render_image`] returns this, and only for a row it accepted.
    ImageSize { requested: u32 },
    /// The rasterizer could not draw the tree. Only [`render_image`] returns
    /// this.
    Raster(RasterError),
}

impl std::fmt::Display for DispatchError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedType { requested } => {
                write!(formatter, "unsupported avatar type {requested:?}")
            }
            Self::UnsupportedVersion {
                avatar_type,
                requested,
            } => write!(
                formatter,
                "unsupported avatar version {requested} for type {avatar_type:?}"
            ),
            Self::GenomeLength { expected, actual } => {
                write!(
                    formatter,
                    "genome must contain {expected} bytes, received {actual}"
                )
            }
            Self::Render(error) => error.fmt(formatter),
            Self::ImageSize { requested } => write!(
                formatter,
                "image size must be 1 to {MAX_SIZE_PX} pixels, received {requested}"
            ),
            Self::Raster(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for DispatchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Render(error) => Some(error),
            Self::Raster(error) => Some(error),
            Self::UnsupportedType { .. }
            | Self::UnsupportedVersion { .. }
            | Self::GenomeLength { .. }
            | Self::ImageSize { .. } => None,
        }
    }
}

/// Builds the geometry tree for the type and generation version stored by a
/// registry row.
///
/// This takes a [`Genome`] so normal callers retain the genome crate's exact
/// 1 KiB invariant. The byte-level route still verifies the selected layout
/// before decoding, which keeps the fail-closed boundary explicit if a future
/// wire adapter supplies unvalidated bytes.
pub fn render_tree_for(
    genome: &Genome,
    avatar_type: &str,
    version: u32,
    mood: Mood,
) -> Result<RenderTree, DispatchError> {
    render_tree_for_bytes(genome.as_bytes(), avatar_type, version, mood)
}

/// Byte-level dispatch for callers holding UNVALIDATED genome bytes, such as
/// the C boundary an embedded app calls. The tree is drawn at full detail.
///
/// Checks run in a fixed order: type, then version, then the genome length
/// THAT TYPE requires. The order is part of the contract. A client must be
/// able to tell "this build cannot depict this type", which it answers by
/// drawing nothing, from "this row is malformed", which it reports. Checking
/// a length first would turn every row of a newer type, whose genome is a
/// different size, into a false report of corruption. And the length lives
/// with the type here, so no caller needs its own copy of it.
pub fn render_tree_for_bytes(
    genome_bytes: &[u8],
    avatar_type: &str,
    version: u32,
    mood: Mood,
) -> Result<RenderTree, DispatchError> {
    route(genome_bytes, avatar_type, version)?.render(mood, None)
}

/// Byte-level dispatch, like [`render_tree_for_bytes`], for a tree that will
/// be drawn `detail_px` pixels wide.
///
/// A type may draw less detail at small sizes, by design, so that a creature
/// the size of a dock icon stays legible. [`render_tree_for_bytes`] always
/// draws full detail. Knitted toys, small robots and drawn heads draw less
/// detail, and lines a screen pixel wide, at small sizes. Abstract draws
/// fewer and thicker elements below 100 pixels. Classic, wild, wild-plus,
/// sprouts, pixel critters and folded paper draw the same tree at every
/// size, so for them the result equals [`render_tree_for_bytes`]. The
/// checks, and their order, are the same as there.
///
/// A `detail_px` of 0 names no drawable size, so every type draws full
/// detail for it: the result equals [`render_tree_for_bytes`]. Every other
/// `u32` is accepted.
pub fn render_tree_for_bytes_at(
    genome_bytes: &[u8],
    avatar_type: &str,
    version: u32,
    mood: Mood,
    detail_px: u32,
) -> Result<RenderTree, DispatchError> {
    let detail_px = (detail_px != 0).then_some(detail_px);
    route(genome_bytes, avatar_type, version)?.render(mood, detail_px)
}

/// Draws a stored avatar as a finished square image `size_px` pixels wide.
///
/// Checks run in a fixed order. Type, version and genome length come first,
/// exactly as [`render_tree_for_bytes`] checks them, so a row this build
/// cannot depict is reported as such whatever size was asked for. Then
/// `size_px` must lie in `1..=MAX_SIZE_PX`, or the call fails with
/// [`DispatchError::ImageSize`].
///
/// The tree is drawn at the detail level for `size_px`, as
/// [`render_tree_for_bytes_at`] draws it, and rasterized by
/// [`avatar_raster::rasterize_tree`] with `options`. A rasterizer failure is
/// returned as [`DispatchError::Raster`].
///
/// The image is a pure function of the arguments. Nothing is cached and no
/// state outlives the call, so a host may cache images keyed by every
/// argument, and calls are safe to make from several threads at once.
///
/// ```
/// use avatar::{render_image, Alpha, GroundShadow, ImageOptions, Mood, WILD};
///
/// let genome = vec![7_u8; 16_384];
/// let options = ImageOptions {
///     ground_shadow: GroundShadow::Drop,
///     alpha: Alpha::Straight,
/// };
/// let image = render_image(&genome, WILD, 2, Mood::Neutral, 48, &options)
///     .expect("wild version 2 renders");
///
/// assert_eq!(image.size_px, 48);
/// assert_eq!(image.alpha, Alpha::Straight);
/// assert_eq!(image.pixels.len(), 48 * 48 * 4);
/// ```
pub fn render_image(
    genome_bytes: &[u8],
    avatar_type: &str,
    version: u32,
    mood: Mood,
    size_px: u32,
    options: &ImageOptions,
) -> Result<Image, DispatchError> {
    let route = route(genome_bytes, avatar_type, version)?;
    if !(1..=MAX_SIZE_PX).contains(&size_px) {
        return Err(DispatchError::ImageSize { requested: size_px });
    }
    let tree = route.render(mood, Some(size_px))?;
    rasterize_tree(&tree, size_px, options).map_err(DispatchError::Raster)
}

/// The colour that identifies a stored avatar, read from its genome rather
/// than from a drawing, for tinting what belongs to it: its quotes, speech
/// bubbles and the like.
///
/// The row is checked exactly as [`render_tree_for_bytes`] checks it: type,
/// then version, then the genome length that type requires, with the same
/// errors. Nothing is drawn.
///
/// Wild at versions 1 to 3, and the six newer types at version 1, return
/// wild's body colour for the genome: the solid fill of the body silhouette
/// that `creature.wild` draws, decoded from the palette bytes all seven
/// types share.
///
/// Wild versions 4 to 6 return the colour they fill the body with, in the
/// colours bit 0 of byte 16,002 picks: today's colours when the bit is 0, so
/// the same colour as versions 1 to 3, and the TOG colours when it is 1. The
/// six newer types at versions 2 to 4 return the same colour as wild version
/// 4. Version 5 of wild and version 3 of the newer types change only how the
/// Blocked mood is drawn, and the versions after them only the creature's
/// shapes, so they all keep that colour. Folded paper and abstract return it
/// from their first version on.
///
/// The result is therefore the same whichever type the row names within one
/// scheme generation: wild at versions 1 to 3 with the six newer types at
/// version 1, or wild versions 4 to 6 with the six newer types at versions
/// 2 to 4, folded paper and abstract. So a creature keeps its colour when
/// its type changes within a generation, even where the newer type softens
/// or quantizes that colour when drawing it. A change from one generation to
/// the other keeps the colour when bit 0 of byte 16,002 is 0, and may change
/// it when the bit is 1.
///
/// Classic returns its body's base colour: the palette's primary colour,
/// which fills the body's first, outlined layer. The shading drawn over it
/// runs from that colour to a darker shade, and a pattern may sit on top;
/// neither changes the result.
///
/// Like the other calls, this is a pure function of its arguments.
///
/// ```
/// use avatar::{identity_colour, DispatchError, KNITTED_TOYS, WILD};
///
/// let genome = vec![7_u8; 16_384];
/// let colour = identity_colour(&genome, WILD, 2).expect("wild version 2 is known");
///
/// // The colour comes from the genome alone, whichever type draws it.
/// assert_eq!(identity_colour(&genome, KNITTED_TOYS, 1), Ok(colour));
/// assert_eq!(
///     identity_colour(&genome[..1_024], WILD, 2),
///     Err(DispatchError::GenomeLength { expected: 16_384, actual: 1_024 })
/// );
/// ```
pub fn identity_colour(
    genome_bytes: &[u8],
    avatar_type: &str,
    version: u32,
) -> Result<Rgb, DispatchError> {
    Ok(route(genome_bytes, avatar_type, version)?.identity_colour())
}

/// The colour an app draws behind a stored avatar: a light tint whose hue
/// follows the row's [`identity_colour`], at the turn genome bytes 16,000
/// and 16,001 pick. [`avatar_svg::wild::palette::background`] documents the
/// rule; this call passes it the identity colour and those two bytes.
///
/// Every type but [`CLASSIC`] has a background. The row is checked as
/// [`identity_colour`] checks it: type, then version, then the genome length
/// that type requires, with the same errors, and no genome byte is read
/// before those checks pass.
///
/// Classic is refused as [`DispatchError::UnsupportedType`] at every version
/// and genome length, although [`identity_colour`] accepts it at version 2. An app draws no
/// background for it, as for any type it cannot draw.
///
/// Like the other calls, this is a pure function of its arguments.
///
/// ```
/// use avatar::{background_colour, identity_colour, DispatchError, CLASSIC, WILD};
///
/// let mut genome = vec![7_u8; 16_384];
/// let identity = identity_colour(&genome, WILD, 3).expect("wild version 3 is known");
/// // Byte 16,001 is 7, and 7 modulo 3 is 1: the hue opposite the identity's.
/// let opposite = background_colour(&genome, WILD, 3).expect("wild version 3 is known");
/// // 9 modulo 3 is 0: the identity's own hue.
/// genome[16_001] = 9;
/// assert_ne!(background_colour(&genome, WILD, 3), Ok(opposite));
/// // The byte changes the background, never the identity colour.
/// assert_eq!(identity_colour(&genome, WILD, 3), Ok(identity));
///
/// assert_eq!(
///     background_colour(&[0; 1_024], CLASSIC, 2),
///     Err(DispatchError::UnsupportedType { requested: CLASSIC.to_owned() })
/// );
/// ```
pub fn background_colour(
    genome_bytes: &[u8],
    avatar_type: &str,
    version: u32,
) -> Result<Rgb, DispatchError> {
    background_of(genome_bytes, avatar_type, version, Route::background_colour)
}

/// The identity colour for a dark page: the row's [`identity_colour`] made
/// to read on a dark page, for tinting what belongs to the avatar there.
/// [`avatar_svg::wild::palette::dark_identity`] documents the rule; this
/// call passes it the identity colour. In OKLCH it keeps the identity
/// colour's hue, holds its lightness to 0.72 to 0.82 and its chroma to at
/// most 0.13, so a dark body is lifted to a lighter shade of its colour and
/// a vivid one loses its neon edge.
///
/// The row is checked exactly as [`identity_colour`] checks it: type, then
/// version, then the genome length that type requires, with the same
/// errors. Classic is accepted at version 2, as [`identity_colour`] accepts
/// it. The result is therefore the same whichever type the row names within
/// one scheme generation, as [`identity_colour`]'s is.
///
/// Like the other calls, this is a pure function of its arguments.
///
/// ```
/// use avatar::{identity_colour_dark, DispatchError, CLASSIC, KNITTED_TOYS, WILD};
///
/// let genome = vec![7_u8; 16_384];
/// let colour = identity_colour_dark(&genome, WILD, 2).expect("wild version 2 is known");
///
/// // The colour comes from the genome alone, whichever type draws it.
/// assert_eq!(identity_colour_dark(&genome, KNITTED_TOYS, 1), Ok(colour));
/// // Classic has a dark identity colour too.
/// assert!(identity_colour_dark(&[0; 1_024], CLASSIC, 2).is_ok());
/// assert_eq!(
///     identity_colour_dark(&genome[..1_024], WILD, 2),
///     Err(DispatchError::GenomeLength { expected: 16_384, actual: 1_024 })
/// );
/// ```
pub fn identity_colour_dark(
    genome_bytes: &[u8],
    avatar_type: &str,
    version: u32,
) -> Result<Rgb, DispatchError> {
    let identity = route(genome_bytes, avatar_type, version)?.identity_colour();
    Ok(wild::palette::dark_identity(identity))
}

/// The background colour for a dark page: the hue of the row's
/// [`identity_colour`] at HSB saturation 38% and brightness 15%, so every
/// avatar's background is equally dark. Genome bytes 16,000 and 16,001,
/// which pick the light [`background_colour`], do not change it.
/// [`avatar_svg::wild::palette::dark_background`] documents the rule.
///
/// The row is checked exactly as [`background_colour`] checks it, with the
/// same errors: every type but [`CLASSIC`] has a background, and classic
/// is refused as [`DispatchError::UnsupportedType`] at every
/// version and genome length, although [`identity_colour_dark`] accepts it
/// at version 2.
///
/// Like the other calls, this is a pure function of its arguments.
///
/// ```
/// use avatar::{background_colour, background_colour_dark, DispatchError, CLASSIC, WILD};
///
/// let genome = vec![7_u8; 16_384];
/// let light = background_colour(&genome, WILD, 3).expect("wild version 3 is known");
/// let dark = background_colour_dark(&genome, WILD, 3).expect("wild version 3 is known");
/// // The background for a dark page is darker in every channel.
/// assert!(dark.r < light.r && dark.g < light.g && dark.b < light.b);
///
/// assert_eq!(
///     background_colour_dark(&[0; 1_024], CLASSIC, 2),
///     Err(DispatchError::UnsupportedType { requested: CLASSIC.to_owned() })
/// );
/// ```
pub fn background_colour_dark(
    genome_bytes: &[u8],
    avatar_type: &str,
    version: u32,
) -> Result<Rgb, DispatchError> {
    background_of(
        genome_bytes,
        avatar_type,
        version,
        Route::background_colour_dark,
    )
}

/// The checks [`background_colour`] and [`background_colour_dark`] share,
/// then `colour` of the accepted row.
fn background_of<'a>(
    genome_bytes: &'a [u8],
    avatar_type: &str,
    version: u32,
    colour: fn(Route<'a>) -> Option<Rgb>,
) -> Result<Rgb, DispatchError> {
    let unsupported = || DispatchError::UnsupportedType {
        requested: avatar_type.to_owned(),
    };
    // The type is checked against the catalogue before `route` runs, because
    // `route` accepts classic at version 2 and would refuse it at other
    // versions or lengths as a version or length error. Classic has no
    // background at all, so its type is what is refused.
    if !TYPES.iter().any(|info| info.wire == avatar_type) {
        return Err(unsupported());
    }
    colour(route(genome_bytes, avatar_type, version)?).ok_or_else(unsupported)
}

/// A stored row whose type, version and genome length have been accepted,
/// holding the genome in the layout its generator reads.
enum Route<'a> {
    ClassicV2(&'a [u8; CLASSIC_GENOME_BYTES]),
    Wild(&'a [u8; wild::GENOME_LEN], Generation),
    WildPlusV1(&'a [u8; WILD_GENOME_BYTES]),
    WildPlusV2(&'a [u8; WILD_GENOME_BYTES]),
    WildPlusV3(&'a [u8; WILD_GENOME_BYTES]),
    WildPlusV4(&'a [u8; WILD_GENOME_BYTES]),
    SproutsV1(&'a [u8; WILD_GENOME_BYTES]),
    SproutsV2(&'a [u8; WILD_GENOME_BYTES]),
    SproutsV3(&'a [u8; WILD_GENOME_BYTES]),
    SproutsV4(&'a [u8; WILD_GENOME_BYTES]),
    PixelCrittersV1(&'a [u8; WILD_GENOME_BYTES]),
    PixelCrittersV2(&'a [u8; WILD_GENOME_BYTES]),
    PixelCrittersV3(&'a [u8; WILD_GENOME_BYTES]),
    PixelCrittersV4(&'a [u8; WILD_GENOME_BYTES]),
    KnittedToysV1(&'a [u8; WILD_GENOME_BYTES]),
    KnittedToysV2(&'a [u8; WILD_GENOME_BYTES]),
    KnittedToysV3(&'a [u8; WILD_GENOME_BYTES]),
    KnittedToysV4(&'a [u8; WILD_GENOME_BYTES]),
    SmallRobotsV1(&'a [u8; WILD_GENOME_BYTES]),
    SmallRobotsV2(&'a [u8; WILD_GENOME_BYTES]),
    SmallRobotsV3(&'a [u8; WILD_GENOME_BYTES]),
    SmallRobotsV4(&'a [u8; WILD_GENOME_BYTES]),
    DrawnHeadsV1(&'a [u8; WILD_GENOME_BYTES]),
    DrawnHeadsV2(&'a [u8; WILD_GENOME_BYTES]),
    DrawnHeadsV3(&'a [u8; WILD_GENOME_BYTES]),
    DrawnHeadsV4(&'a [u8; WILD_GENOME_BYTES]),
    FoldedPaperV1(&'a [u8; WILD_GENOME_BYTES]),
    AbstractV1(&'a [u8; WILD_GENOME_BYTES]),
}

/// Accepts or refuses a stored row, checking type, then version, then the
/// genome length that type requires, as [`render_tree_for_bytes`] documents.
/// Every public call goes through here, so they all refuse a row the same way.
fn route<'a>(
    genome_bytes: &'a [u8],
    avatar_type: &str,
    version: u32,
) -> Result<Route<'a>, DispatchError> {
    // A type a person can pick also needs an entry in TYPES, and a version
    // added here belongs in its entry's versions. The catalogue tests fail
    // until both agree with these arms.
    match avatar_type {
        CLASSIC => match version {
            // Keep this arm when adding a newer version. Stored rows render at
            // their named generation; a new arm is additive rather than a
            // replacement for the already-shipped classic v2 behavior.
            CLASSIC_VERSION => Ok(Route::ClassicV2(genome_layout(genome_bytes)?)),
            requested => Err(DispatchError::UnsupportedVersion {
                avatar_type: avatar_type.to_owned(),
                requested,
            }),
        },
        WILD => match version {
            // Keep every shipped arm when adding a newer one. Stored rows
            // render at their named generation, so version 1 keeps drawing
            // its off-eye mood lids, version 2 its lopsided faces and
            // bodies, version 3 today's colours whatever byte 16,002 holds
            // and the small o mouth in Waiting, and version 4 its angry
            // Blocked face, for the rows that still store them.
            1 => Ok(Route::Wild(genome_layout(genome_bytes)?, Generation::V1)),
            2 => Ok(Route::Wild(genome_layout(genome_bytes)?, Generation::V2)),
            3 => Ok(Route::Wild(genome_layout(genome_bytes)?, Generation::V3)),
            4 => Ok(Route::Wild(genome_layout(genome_bytes)?, Generation::V4)),
            5 => Ok(Route::Wild(genome_layout(genome_bytes)?, Generation::V5)),
            6 => Ok(Route::Wild(genome_layout(genome_bytes)?, Generation::V6)),
            requested => Err(DispatchError::UnsupportedVersion {
                avatar_type: avatar_type.to_owned(),
                requested,
            }),
        },
        // Each of these types has shipped three generations. A fix to how one
        // draws is a new version with its own arm beside the shipped ones,
        // never an edit to the generator they call. Version 3 of each draws
        // version 2's creature with Blocked as worried waiting rather than
        // anger.
        WILD_PLUS => match version {
            // Version 2 draws version 1's creature in the colours bit 0 of
            // byte 16,002 picks, waiting with its resting mouth instead of a
            // small o; version 1 keeps today's colours and the o.
            1 => Ok(Route::WildPlusV1(genome_layout(genome_bytes)?)),
            2 => Ok(Route::WildPlusV2(genome_layout(genome_bytes)?)),
            3 => Ok(Route::WildPlusV3(genome_layout(genome_bytes)?)),
            // Version 4 grows version 3's creature from bytes 3072 to 4095,
            // in version 3's colours.
            4 => Ok(Route::WildPlusV4(genome_layout(genome_bytes)?)),
            requested => Err(unsupported_version(avatar_type, requested)),
        },
        SPROUTS => match version {
            // Version 2 draws version 1's creature in the colours bit 0 of
            // byte 16,002 picks, waiting with its resting mouth instead of a
            // small o; version 1 keeps today's colours and the o.
            1 => Ok(Route::SproutsV1(genome_layout(genome_bytes)?)),
            2 => Ok(Route::SproutsV2(genome_layout(genome_bytes)?)),
            3 => Ok(Route::SproutsV3(genome_layout(genome_bytes)?)),
            // Version 4 grows version 3's sprout from more of the genome: the
            // same parts in the same colours, each with a shape of its own.
            4 => Ok(Route::SproutsV4(genome_layout(genome_bytes)?)),
            requested => Err(unsupported_version(avatar_type, requested)),
        },
        PIXEL_CRITTERS => match version {
            // Version 2 draws version 1's creature in the colours bit 0 of
            // byte 16,002 picks; version 1 keeps today's colours.
            1 => Ok(Route::PixelCrittersV1(genome_layout(genome_bytes)?)),
            2 => Ok(Route::PixelCrittersV2(genome_layout(genome_bytes)?)),
            3 => Ok(Route::PixelCrittersV3(genome_layout(genome_bytes)?)),
            // Version 4 grows version 3's critter from bytes 2048 to 3071, in
            // version 3's colours.
            4 => Ok(Route::PixelCrittersV4(genome_layout(genome_bytes)?)),
            requested => Err(unsupported_version(avatar_type, requested)),
        },
        KNITTED_TOYS => match version {
            // Version 2 draws version 1's toy in the colours bit 0 of byte
            // 16,002 picks; version 1 keeps today's colours.
            1 => Ok(Route::KnittedToysV1(genome_layout(genome_bytes)?)),
            2 => Ok(Route::KnittedToysV2(genome_layout(genome_bytes)?)),
            3 => Ok(Route::KnittedToysV3(genome_layout(genome_bytes)?)),
            // Version 4 grows version 3's toy from bytes 2048 to 3071, in
            // version 3's colours.
            4 => Ok(Route::KnittedToysV4(genome_layout(genome_bytes)?)),
            requested => Err(unsupported_version(avatar_type, requested)),
        },
        SMALL_ROBOTS => match version {
            // Version 2 draws version 1's robot in the colours bit 0 of byte
            // 16,002 picks, waiting with its resting mouth where version 1
            // opens a small o; version 1 keeps today's colours and the o.
            1 => Ok(Route::SmallRobotsV1(genome_layout(genome_bytes)?)),
            2 => Ok(Route::SmallRobotsV2(genome_layout(genome_bytes)?)),
            3 => Ok(Route::SmallRobotsV3(genome_layout(genome_bytes)?)),
            // Version 4 grows version 3's robot from more of the genome: the
            // same parts in the same colours, with outlines, limbs and
            // fittings shaped by their own genes.
            4 => Ok(Route::SmallRobotsV4(genome_layout(genome_bytes)?)),
            requested => Err(unsupported_version(avatar_type, requested)),
        },
        DRAWN_HEADS => match version {
            // Version 2 draws version 1's head in the colours bit 0 of byte
            // 16,002 picks, waiting with its resting mouth where version 1
            // opens a small o; version 1 keeps today's colours and the o.
            1 => Ok(Route::DrawnHeadsV1(genome_layout(genome_bytes)?)),
            2 => Ok(Route::DrawnHeadsV2(genome_layout(genome_bytes)?)),
            3 => Ok(Route::DrawnHeadsV3(genome_layout(genome_bytes)?)),
            // Version 4 grows version 3's head from bytes 2048 to 3071, in
            // version 3's colours.
            4 => Ok(Route::DrawnHeadsV4(genome_layout(genome_bytes)?)),
            requested => Err(unsupported_version(avatar_type, requested)),
        },
        // Version 1 already picks its colours by bit 0 of byte 16,002, waits
        // with a closed mouth and draws Blocked as worried waiting.
        FOLDED_PAPER => match version {
            1 => Ok(Route::FoldedPaperV1(genome_layout(genome_bytes)?)),
            requested => Err(unsupported_version(avatar_type, requested)),
        },
        // Version 1 already takes its identity colour by bit 0 of byte
        // 16,002. It has no face, so its outline shows the mood.
        ABSTRACT => match version {
            1 => Ok(Route::AbstractV1(genome_layout(genome_bytes)?)),
            requested => Err(unsupported_version(avatar_type, requested)),
        },
        requested => Err(DispatchError::UnsupportedType {
            requested: requested.to_owned(),
        }),
    }
}

/// The refusal for a known type stored at a version this build did not ship.
fn unsupported_version(avatar_type: &str, requested: u32) -> DispatchError {
    DispatchError::UnsupportedVersion {
        avatar_type: avatar_type.to_owned(),
        requested,
    }
}

/// Views the stored bytes as a genome of exactly `LEN` bytes, the length the
/// selected type requires.
fn genome_layout<const LEN: usize>(genome_bytes: &[u8]) -> Result<&[u8; LEN], DispatchError> {
    genome_bytes
        .try_into()
        .map_err(|_| DispatchError::GenomeLength {
            expected: LEN,
            actual: genome_bytes.len(),
        })
}

impl Route<'_> {
    /// Draws the accepted row in `mood`. `detail_px` is the width in pixels
    /// the tree will be drawn at, or `None` for full detail. Only the types
    /// that draw less detail at small sizes read it; the generators of
    /// sprouts, pixel critters and folded paper take no size at all.
    fn render(self, mood: Mood, detail_px: Option<u32>) -> Result<RenderTree, DispatchError> {
        match self {
            Self::ClassicV2(bytes) => render_classic_v2(bytes, mood),
            Self::Wild(bytes, generation) => Ok(wild::render_tree(bytes, mood, generation)),
            Self::WildPlusV1(bytes) => Ok(avatar_wild_plus::render_tree(bytes, mood, detail_px)),
            Self::WildPlusV2(bytes) => Ok(avatar_wild_plus::render_tree_v2(bytes, mood, detail_px)),
            Self::WildPlusV3(bytes) => Ok(avatar_wild_plus::render_tree_v3(bytes, mood, detail_px)),
            Self::WildPlusV4(bytes) => Ok(avatar_wild_plus::render_tree_v4(bytes, mood, detail_px)),
            Self::SproutsV1(bytes) => Ok(avatar_sprouts::render_tree(bytes, mood)),
            Self::SproutsV2(bytes) => Ok(avatar_sprouts::render_tree_v2(bytes, mood)),
            Self::SproutsV3(bytes) => Ok(avatar_sprouts::render_tree_v3(bytes, mood)),
            Self::SproutsV4(bytes) => Ok(avatar_sprouts::render_tree_v4(bytes, mood)),
            Self::PixelCrittersV1(bytes) => Ok(avatar_pixel_critters::render_tree(bytes, mood)),
            Self::PixelCrittersV2(bytes) => Ok(avatar_pixel_critters::render_tree_v2(bytes, mood)),
            Self::PixelCrittersV3(bytes) => Ok(avatar_pixel_critters::render_tree_v3(bytes, mood)),
            Self::PixelCrittersV4(bytes) => Ok(avatar_pixel_critters::render_tree_v4(bytes, mood)),
            Self::KnittedToysV1(bytes) => {
                Ok(avatar_knitted_toys::render_tree(bytes, mood, detail_px))
            }
            Self::KnittedToysV2(bytes) => {
                Ok(avatar_knitted_toys::render_tree_v2(bytes, mood, detail_px))
            }
            Self::KnittedToysV3(bytes) => {
                Ok(avatar_knitted_toys::render_tree_v3(bytes, mood, detail_px))
            }
            Self::KnittedToysV4(bytes) => {
                Ok(avatar_knitted_toys::render_tree_v4(bytes, mood, detail_px))
            }
            Self::SmallRobotsV1(bytes) => {
                Ok(avatar_small_robots::render_tree(bytes, mood, detail_px))
            }
            Self::SmallRobotsV2(bytes) => {
                Ok(avatar_small_robots::render_tree_v2(bytes, mood, detail_px))
            }
            Self::SmallRobotsV3(bytes) => {
                Ok(avatar_small_robots::render_tree_v3(bytes, mood, detail_px))
            }
            Self::SmallRobotsV4(bytes) => {
                Ok(avatar_small_robots::render_tree_v4(bytes, mood, detail_px))
            }
            Self::DrawnHeadsV1(bytes) => {
                Ok(avatar_drawn_heads::render_tree(bytes, mood, detail_px))
            }
            Self::DrawnHeadsV2(bytes) => {
                Ok(avatar_drawn_heads::render_tree_v2(bytes, mood, detail_px))
            }
            Self::DrawnHeadsV3(bytes) => {
                Ok(avatar_drawn_heads::render_tree_v3(bytes, mood, detail_px))
            }
            Self::DrawnHeadsV4(bytes) => {
                Ok(avatar_drawn_heads::render_tree_v4(bytes, mood, detail_px))
            }
            Self::FoldedPaperV1(bytes) => Ok(avatar_folded_paper::render_tree(bytes, mood)),
            // This generator takes 0 as full detail.
            Self::AbstractV1(bytes) => Ok(avatar_abstract::render_tree(
                bytes,
                mood,
                detail_px.unwrap_or(0),
            )),
        }
    }

    /// The accepted row's identity colour, as [`identity_colour`] documents.
    fn identity_colour(self) -> Rgb {
        match self {
            Self::ClassicV2(bytes) => decode(&Genome::from_bytes(*bytes)).palette.primary,
            Self::Wild(bytes, Generation::V1 | Generation::V2 | Generation::V3)
            | Self::WildPlusV1(bytes)
            | Self::SproutsV1(bytes)
            | Self::PixelCrittersV1(bytes)
            | Self::KnittedToysV1(bytes)
            | Self::SmallRobotsV1(bytes)
            | Self::DrawnHeadsV1(bytes) => wild_body_colour(bytes),
            Self::Wild(bytes, _)
            | Self::WildPlusV2(bytes)
            | Self::WildPlusV3(bytes)
            | Self::WildPlusV4(bytes)
            | Self::SproutsV2(bytes)
            | Self::SproutsV3(bytes)
            | Self::SproutsV4(bytes)
            | Self::PixelCrittersV2(bytes)
            | Self::PixelCrittersV3(bytes)
            | Self::PixelCrittersV4(bytes)
            | Self::KnittedToysV2(bytes)
            | Self::KnittedToysV3(bytes)
            | Self::KnittedToysV4(bytes)
            | Self::SmallRobotsV2(bytes)
            | Self::SmallRobotsV3(bytes)
            | Self::SmallRobotsV4(bytes)
            | Self::DrawnHeadsV2(bytes)
            | Self::DrawnHeadsV3(bytes)
            | Self::DrawnHeadsV4(bytes)
            | Self::FoldedPaperV1(bytes)
            | Self::AbstractV1(bytes) => body_colour_in(bytes, wild::Scheme::of_genome(bytes)),
        }
    }

    /// The accepted row's background colour, as [`background_colour`]
    /// documents, or `None` for classic, which has none.
    fn background_colour(self) -> Option<Rgb> {
        let (b16000, b16001) = self.background_bytes()?;
        Some(wild::palette::background(
            self.identity_colour(),
            b16000,
            b16001,
        ))
    }

    /// The accepted row's background colour for a dark page, as
    /// [`background_colour_dark`] documents, or `None` for classic, which
    /// has no background.
    fn background_colour_dark(self) -> Option<Rgb> {
        let (b16000, b16001) = self.background_bytes()?;
        Some(wild::palette::dark_background(
            self.identity_colour(),
            b16000,
            b16001,
        ))
    }

    /// Genome bytes 16,000 and 16,001, which pick the background's hue, or
    /// `None` for classic, which has no background.
    fn background_bytes(&self) -> Option<(u8, u8)> {
        let bytes = match self {
            Self::ClassicV2(_) => return None,
            Self::Wild(bytes, _)
            | Self::WildPlusV1(bytes)
            | Self::WildPlusV2(bytes)
            | Self::WildPlusV3(bytes)
            | Self::WildPlusV4(bytes)
            | Self::SproutsV1(bytes)
            | Self::SproutsV2(bytes)
            | Self::SproutsV3(bytes)
            | Self::SproutsV4(bytes)
            | Self::PixelCrittersV1(bytes)
            | Self::PixelCrittersV2(bytes)
            | Self::PixelCrittersV3(bytes)
            | Self::PixelCrittersV4(bytes)
            | Self::KnittedToysV1(bytes)
            | Self::KnittedToysV2(bytes)
            | Self::KnittedToysV3(bytes)
            | Self::KnittedToysV4(bytes)
            | Self::SmallRobotsV1(bytes)
            | Self::SmallRobotsV2(bytes)
            | Self::SmallRobotsV3(bytes)
            | Self::SmallRobotsV4(bytes)
            | Self::DrawnHeadsV1(bytes)
            | Self::DrawnHeadsV2(bytes)
            | Self::DrawnHeadsV3(bytes)
            | Self::DrawnHeadsV4(bytes)
            | Self::FoldedPaperV1(bytes)
            | Self::AbstractV1(bytes) => bytes,
        };
        Some((bytes[16_000], bytes[16_001]))
    }
}

/// The colour wild fills its body silhouette with. The genome is decoded by
/// wild's own decoder, and the palette's CSS colour converted by the same
/// function that builds the body primitive's fill, so the two cannot differ.
fn wild_body_colour(bytes: &[u8; WILD_GENOME_BYTES]) -> Rgb {
    let creature = wild::decode_genome(bytes);
    wild::render::css_rgb(&wild::palette::resolve(creature.recipe, creature.hue).body)
}

/// The colour wild fills its body silhouette with when it draws the genome
/// in `scheme`, as version 4 does; the six newer types at version 2 return
/// the same colour. It decodes through [`wild::decode_genome_in`], which
/// takes the scheme as an argument, because [`wild::decode_genome`] always
/// decodes in today's colours. The colours are chosen exactly as wild's
/// generator chooses them for the body primitive's fill: the TOG colours
/// when the genome was decoded in them, else the recipe's.
fn body_colour_in(bytes: &[u8; WILD_GENOME_BYTES], scheme: wild::Scheme) -> Rgb {
    let creature = wild::decode_genome_in(bytes, scheme);
    let colours = match &creature.tog {
        Some(tog) => wild::palette::resolve_tog(tog),
        None => wild::palette::resolve(creature.recipe, creature.hue),
    };
    wild::render::css_rgb(&colours.body)
}

fn render_classic_v2(
    bytes: &[u8; CLASSIC_GENOME_BYTES],
    mood: Mood,
) -> Result<RenderTree, DispatchError> {
    let genome = Genome::from_bytes(*bytes);
    let params = RenderParams {
        mood,
        growth: Q32::ONE,
        canvas: CLASSIC_CANVAS,
    };
    build_render_tree(&decode(&genome), &params).map_err(DispatchError::Render)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn genome() -> Genome {
        Genome::from_bytes([0; CLASSIC_GENOME_BYTES])
    }

    #[test]
    fn supported_pair_routes_to_the_existing_tree_builder() {
        let genome = genome();
        let mood = Mood::Happy;
        let expected = build_render_tree(
            &decode(&genome),
            &RenderParams {
                mood,
                growth: Q32::ONE,
                canvas: CLASSIC_CANVAS,
            },
        )
        .unwrap();

        assert_eq!(
            render_tree_for(&genome, CLASSIC, CLASSIC_VERSION, mood),
            Ok(expected)
        );
    }

    #[test]
    fn unknown_type_is_refused_without_rendering() {
        let result = render_tree_for(
            &genome(),
            "creature.unknown",
            CLASSIC_VERSION,
            Mood::Neutral,
        );

        match result {
            Err(DispatchError::UnsupportedType { requested }) => {
                assert_eq!(requested, "creature.unknown");
            }
            other => panic!("expected unsupported type, got {other:?}"),
        }
    }

    #[test]
    fn unshipped_classic_version_is_refused_without_rendering() {
        let result = render_tree_for(&genome(), CLASSIC, 1, Mood::Neutral);

        match result {
            Err(DispatchError::UnsupportedVersion {
                avatar_type,
                requested,
            }) => {
                assert_eq!(avatar_type, CLASSIC);
                assert_eq!(requested, 1);
            }
            other => panic!("expected unsupported version, got {other:?}"),
        }
    }

    #[test]
    fn wrong_length_is_refused_before_the_classic_renderer_runs() {
        let result = render_tree_for_bytes(
            &[0; CLASSIC_GENOME_BYTES - 1],
            CLASSIC,
            CLASSIC_VERSION,
            Mood::Neutral,
        );

        assert_eq!(
            result,
            Err(DispatchError::GenomeLength {
                expected: CLASSIC_GENOME_BYTES,
                actual: CLASSIC_GENOME_BYTES - 1,
            })
        );
    }

    #[test]
    fn wild_dispatch_renders_every_mood_on_its_own_canvas() {
        // Version 4 takes its colours from bit 0 of byte 16,002, as version
        // 5 does, so the genome is drawn with that bit clear and with it set.
        let mut tog = wild::probe_genome(0);
        tog[16_002] |= 1;
        let mut today = tog;
        today[16_002] &= !1;
        for bytes in [today, tog] {
            for (version, generation) in [
                (1, Generation::V1),
                (2, Generation::V2),
                (3, Generation::V3),
                (4, Generation::V4),
                (5, Generation::V5),
                (6, Generation::V6),
            ] {
                for mood in wild::mood::ALL {
                    let tree = render_tree_for_bytes(&bytes, WILD, version, mood).unwrap();
                    assert_eq!(tree.canvas, 240);
                    assert_eq!(tree.extent(), 24_000);
                    assert_eq!(tree.background, None);
                    assert!(!tree.primitives.is_empty());
                    assert_eq!(tree, wild::render_tree(&bytes, mood, generation));
                }
            }
        }
    }

    #[test]
    fn wild_versions_route_to_their_own_generation() {
        let mut tog = wild::probe_genome(0);
        tog[16_002] |= 1;
        let mut today = tog;
        today[16_002] &= !1;
        for bytes in [today, tog] {
            for (version, expected) in [
                (1, Generation::V1),
                (2, Generation::V2),
                (3, Generation::V3),
                (4, Generation::V4),
                (5, Generation::V5),
                (6, Generation::V6),
            ] {
                assert!(
                    matches!(
                        route(&bytes, WILD, version),
                        Ok(Route::Wild(_, generation)) if generation == expected
                    ),
                    "version {version}"
                );
            }
        }
        // In the neutral mood, version 4 draws version 3's tree in today's
        // colours and differs from it in the TOG colours, so dispatch
        // reaches the colour choice.
        let v3 = |bytes: &[u8]| render_tree_for_bytes(bytes, WILD, 3, Mood::Neutral);
        let v4 = |bytes: &[u8]| render_tree_for_bytes(bytes, WILD, 4, Mood::Neutral);
        assert_eq!(v4(&today), v3(&today));
        assert_ne!(v4(&tog), v3(&tog));
        // Version 5 draws version 4's tree in every mood but Blocked, so
        // dispatch reaches version 5's Blocked face.
        let at = |version, mood| render_tree_for_bytes(&tog, WILD, version, mood);
        assert_eq!(at(5, Mood::Neutral), at(4, Mood::Neutral));
        assert_ne!(at(5, Mood::Blocked), at(4, Mood::Blocked));
    }

    #[test]
    fn dispatch_checks_type_then_version_then_type_specific_length() {
        for length in [0, 1_024, 16_383, 16_384, 16_385] {
            let bytes = vec![0; length];
            assert_eq!(
                render_tree_for_bytes(&bytes, "creature.unknown", 1, Mood::Neutral),
                Err(DispatchError::UnsupportedType {
                    requested: "creature.unknown".into()
                })
            );
            for version in [0, 7, u32::MAX] {
                assert_eq!(
                    render_tree_for_bytes(&bytes, WILD, version, Mood::Neutral),
                    Err(DispatchError::UnsupportedVersion {
                        avatar_type: WILD.into(),
                        requested: version
                    })
                );
            }
            if length != wild::GENOME_LEN {
                for version in [1, 2, 3, 4, 5, 6] {
                    assert_eq!(
                        render_tree_for_bytes(&bytes, WILD, version, Mood::Neutral),
                        Err(DispatchError::GenomeLength {
                            expected: wild::GENOME_LEN,
                            actual: length
                        })
                    );
                }
            }
        }
    }

    /// A generator as dispatch calls it: the genome, the mood and the size
    /// the tree will be drawn at, `None` meaning full detail.
    type Generator = fn(&[u8; WILD_GENOME_BYTES], Mood, Option<u32>) -> RenderTree;

    /// The six types registered at version 1, each with the generator that
    /// version must call. Sprouts and pixel critters draw the same tree at
    /// every size, so their generators take no size.
    fn new_types() -> [(&'static str, Generator); 6] {
        [
            (WILD_PLUS, avatar_wild_plus::render_tree),
            (SPROUTS, |bytes, mood, _| {
                avatar_sprouts::render_tree(bytes, mood)
            }),
            (PIXEL_CRITTERS, |bytes, mood, _| {
                avatar_pixel_critters::render_tree(bytes, mood)
            }),
            (KNITTED_TOYS, avatar_knitted_toys::render_tree),
            (SMALL_ROBOTS, avatar_small_robots::render_tree),
            (DRAWN_HEADS, avatar_drawn_heads::render_tree),
        ]
    }

    #[test]
    fn new_type_names_are_the_names_their_crates_draw() {
        assert_eq!(
            new_types().map(|(avatar_type, _)| avatar_type),
            [
                "creature.wild-plus",
                "creature.sprouts",
                "creature.pixel-critters",
                "creature.knitted-toys",
                "creature.small-robots",
                "creature.drawn-heads",
            ]
        );
        // Where a generator crate names its own type, the registry uses
        // that name.
        assert_eq!(SPROUTS, avatar_sprouts::TYPE);
        assert_eq!(PIXEL_CRITTERS, avatar_pixel_critters::TYPE);
        assert_eq!(avatar_pixel_critters::VERSION, 1);
        assert_eq!(DRAWN_HEADS, avatar_drawn_heads::CREATURE_TYPE);
    }

    #[test]
    fn new_types_render_version_1_through_their_own_generator() {
        let bytes = wild::probe_genome(0);
        let mut neutral = Vec::new();
        for (avatar_type, generator) in new_types() {
            for mood in wild::mood::ALL {
                let tree = render_tree_for_bytes(&bytes, avatar_type, 1, mood)
                    .unwrap_or_else(|error| panic!("{avatar_type} in {mood:?}: {error}"));
                assert!(!tree.primitives.is_empty(), "{avatar_type} in {mood:?}");
                assert_eq!(
                    tree,
                    generator(&bytes, mood, None),
                    "{avatar_type} in {mood:?}"
                );
            }
            neutral.push(generator(&bytes, Mood::Neutral, None));
        }
        // Every type draws the genome differently, so a route that called
        // another type's generator could not pass the comparison above.
        for (index, tree) in neutral.iter().enumerate() {
            assert!(!neutral[index + 1..].contains(tree));
        }
    }

    #[test]
    fn new_types_draw_the_detail_their_generator_draws_at_each_size() {
        let bytes = wild::probe_genome(0);
        for (avatar_type, generator) in new_types() {
            for detail_px in [1, 16, 48, 56, 96, 100, 256, 1_080, 2_048, u32::MAX] {
                assert_eq!(
                    render_tree_for_bytes_at(&bytes, avatar_type, 1, Mood::Sleepy, detail_px),
                    Ok(generator(&bytes, Mood::Sleepy, Some(detail_px))),
                    "{avatar_type} at {detail_px} px"
                );
            }
            // Three of the types leave detail out at small sizes, so the
            // comparison above fails if dispatch drops the size.
            let small = render_tree_for_bytes_at(&bytes, avatar_type, 1, Mood::Sleepy, 48);
            let full = render_tree_for_bytes(&bytes, avatar_type, 1, Mood::Sleepy);
            assert_eq!(
                small != full,
                [KNITTED_TOYS, SMALL_ROBOTS, DRAWN_HEADS].contains(&avatar_type),
                "{avatar_type} at 48 px against full detail"
            );
        }
    }

    #[test]
    fn every_type_draws_full_detail_at_0_px_and_accepts_the_extreme_sizes() {
        let wild_bytes = wild::probe_genome(0).to_vec();
        let rows = accepted_rows()
            .into_iter()
            .chain(new_types().map(|(avatar_type, _)| (wild_bytes.clone(), avatar_type, 1)));
        for (bytes, avatar_type, version) in rows {
            for mood in wild::mood::ALL {
                let label = format!("{avatar_type} version {version} in {mood:?}");
                let full = render_tree_for_bytes(&bytes, avatar_type, version, mood)
                    .unwrap_or_else(|error| panic!("{label}: {error}"));
                assert_eq!(
                    render_tree_for_bytes_at(&bytes, avatar_type, version, mood, 0),
                    Ok(full),
                    "{label} at 0 px"
                );
                for detail_px in [1, u32::MAX] {
                    let tree =
                        render_tree_for_bytes_at(&bytes, avatar_type, version, mood, detail_px)
                            .unwrap_or_else(|error| panic!("{label} at {detail_px} px: {error}"));
                    assert!(!tree.primitives.is_empty(), "{label} at {detail_px} px");
                }
            }
        }
    }

    #[test]
    fn new_types_check_type_then_version_then_length() {
        for length in [0, 1_024, 16_383, 16_384, 16_385] {
            let bytes = vec![0; length];
            // A near miss of a registered name is another, unknown type.
            for requested in [
                "creature.wild_plus",
                "creature.Sprouts",
                "pixel-critters",
                "creature.knitted-toys ",
                "creature.small-robots\0",
                "creature.drawn-head",
            ] {
                assert_eq!(
                    render_tree_for_bytes(&bytes, requested, 1, Mood::Neutral),
                    Err(DispatchError::UnsupportedType {
                        requested: requested.into()
                    })
                );
            }
            for (avatar_type, _) in new_types() {
                // Version 0 and the versions past the newest the type lists.
                let newest = *types()
                    .iter()
                    .find(|info| info.wire == avatar_type)
                    .and_then(|info| info.versions.last())
                    .expect("every newer type is in the catalogue");
                for version in [0, newest + 1, newest + 2, u32::MAX] {
                    assert_eq!(
                        render_tree_for_bytes(&bytes, avatar_type, version, Mood::Neutral),
                        Err(DispatchError::UnsupportedVersion {
                            avatar_type: avatar_type.into(),
                            requested: version
                        }),
                        "{avatar_type} version {version}, {length} bytes"
                    );
                }
                if length != WILD_GENOME_BYTES {
                    assert_eq!(
                        render_tree_for_bytes(&bytes, avatar_type, 1, Mood::Neutral),
                        Err(DispatchError::GenomeLength {
                            expected: WILD_GENOME_BYTES,
                            actual: length
                        }),
                        "{avatar_type}, {length} bytes"
                    );
                }
            }
        }
    }

    /// Wild-plus version 2 goes to its own generator, which draws the version
    /// 1 tree in today's colours and another tree in the TOG colours, and
    /// its identity colour is wild version 4's in both. The row is checked
    /// for its genome length as version 1 is.
    #[test]
    fn wild_plus_version_2_routes_to_its_own_generator() {
        let mut tog = wild::probe_genome(0);
        tog[16_002] |= 1;
        let mut today = tog;
        today[16_002] &= !1;
        for bytes in [today, tog] {
            assert!(matches!(
                route(&bytes, WILD_PLUS, 1),
                Ok(Route::WildPlusV1(_))
            ));
            assert!(matches!(
                route(&bytes, WILD_PLUS, 2),
                Ok(Route::WildPlusV2(_))
            ));
            for detail_px in [0, 1, 48, 256, u32::MAX] {
                assert_eq!(
                    render_tree_for_bytes_at(&bytes, WILD_PLUS, 2, Mood::Sleepy, detail_px),
                    Ok(avatar_wild_plus::render_tree_v2(
                        &bytes,
                        Mood::Sleepy,
                        (detail_px != 0).then_some(detail_px)
                    )),
                    "at {detail_px} px"
                );
            }
            assert_eq!(
                identity_colour(&bytes, WILD_PLUS, 2),
                identity_colour(&bytes, WILD, 4)
            );
        }
        let v1 = |bytes: &[u8]| render_tree_for_bytes(bytes, WILD_PLUS, 1, Mood::Neutral);
        let v2 = |bytes: &[u8]| render_tree_for_bytes(bytes, WILD_PLUS, 2, Mood::Neutral);
        assert_eq!(v2(&today), v1(&today));
        assert_eq!(v1(&tog), v1(&today));
        assert_ne!(v2(&tog), v1(&tog));
        assert_ne!(
            identity_colour(&tog, WILD_PLUS, 2),
            identity_colour(&tog, WILD_PLUS, 1)
        );
        for length in [0, 1_024, 16_383, 16_385] {
            assert_eq!(
                render_tree_for_bytes(&vec![0; length], WILD_PLUS, 2, Mood::Neutral),
                Err(DispatchError::GenomeLength {
                    expected: WILD_GENOME_BYTES,
                    actual: length
                }),
                "{length} bytes"
            );
        }
    }

    /// The six types registered at version 3, each with the generator that
    /// version must call.
    fn new_types_v3() -> [(&'static str, Generator); 6] {
        [
            (WILD_PLUS, avatar_wild_plus::render_tree_v3),
            (SPROUTS, |bytes, mood, _| {
                avatar_sprouts::render_tree_v3(bytes, mood)
            }),
            (PIXEL_CRITTERS, |bytes, mood, _| {
                avatar_pixel_critters::render_tree_v3(bytes, mood)
            }),
            (KNITTED_TOYS, avatar_knitted_toys::render_tree_v3),
            (SMALL_ROBOTS, avatar_small_robots::render_tree_v3),
            (DRAWN_HEADS, avatar_drawn_heads::render_tree_v3),
        ]
    }

    /// Version 3 of each newer type goes to its own generator at every size.
    /// It draws version 2's tree in every mood but Blocked, and its colours
    /// (identity, background and their dark forms) are version 2's in both
    /// colour schemes. The row is checked for its genome length as the
    /// earlier versions are.
    #[test]
    fn new_types_version_3_routes_to_its_own_generator() {
        let mut tog = wild::probe_genome(0);
        tog[16_002] |= 1;
        let mut today = tog;
        today[16_002] &= !1;
        for (avatar_type, generator) in new_types_v3() {
            for bytes in [today, tog] {
                for detail_px in [0, 48, 256] {
                    assert_eq!(
                        render_tree_for_bytes_at(&bytes, avatar_type, 3, Mood::Blocked, detail_px),
                        Ok(generator(
                            &bytes,
                            Mood::Blocked,
                            (detail_px != 0).then_some(detail_px)
                        )),
                        "{avatar_type} at {detail_px} px"
                    );
                }
                let at = |version, mood| render_tree_for_bytes(&bytes, avatar_type, version, mood);
                assert_eq!(at(3, Mood::Neutral), at(2, Mood::Neutral), "{avatar_type}");
                assert_ne!(at(3, Mood::Blocked), at(2, Mood::Blocked), "{avatar_type}");
                for colour in [
                    identity_colour,
                    background_colour,
                    identity_colour_dark,
                    background_colour_dark,
                ] {
                    assert_eq!(
                        colour(&bytes, avatar_type, 3),
                        colour(&bytes, avatar_type, 2),
                        "{avatar_type}"
                    );
                }
            }
            for length in [0, 1_024, 16_383, 16_385] {
                assert_eq!(
                    render_tree_for_bytes(&vec![0; length], avatar_type, 3, Mood::Neutral),
                    Err(DispatchError::GenomeLength {
                        expected: WILD_GENOME_BYTES,
                        actual: length
                    }),
                    "{avatar_type}, {length} bytes"
                );
            }
        }
        // Wild version 5's colours are version 4's.
        for bytes in [today, tog] {
            for colour in [
                identity_colour,
                background_colour,
                identity_colour_dark,
                background_colour_dark,
            ] {
                assert_eq!(colour(&bytes, WILD, 5), colour(&bytes, WILD, 4));
            }
        }
    }

    /// Sprouts version 2 goes to its own generator, which draws the version 1
    /// tree in today's colours and another tree in the TOG colours, at every
    /// size, and its identity colour is wild version 4's in both. The row is
    /// checked for its genome length as version 1 is.
    #[test]
    fn sprouts_version_2_routes_to_its_own_generator() {
        let mut tog = wild::probe_genome(0);
        tog[16_002] |= 1;
        let mut today = tog;
        today[16_002] &= !1;
        for bytes in [today, tog] {
            assert!(matches!(route(&bytes, SPROUTS, 1), Ok(Route::SproutsV1(_))));
            assert!(matches!(route(&bytes, SPROUTS, 2), Ok(Route::SproutsV2(_))));
            let expected = avatar_sprouts::render_tree_v2(&bytes, Mood::Sleepy);
            for detail_px in [0, 1, 48, 256, u32::MAX] {
                assert_eq!(
                    render_tree_for_bytes_at(&bytes, SPROUTS, 2, Mood::Sleepy, detail_px).as_ref(),
                    Ok(&expected),
                    "at {detail_px} px"
                );
            }
            assert_eq!(
                identity_colour(&bytes, SPROUTS, 2),
                identity_colour(&bytes, WILD, 4)
            );
        }
        let v1 = |bytes: &[u8]| render_tree_for_bytes(bytes, SPROUTS, 1, Mood::Neutral);
        let v2 = |bytes: &[u8]| render_tree_for_bytes(bytes, SPROUTS, 2, Mood::Neutral);
        assert_eq!(v2(&today), v1(&today));
        assert_eq!(v1(&tog), v1(&today));
        assert_ne!(v2(&tog), v1(&tog));
        assert_ne!(
            identity_colour(&tog, SPROUTS, 2),
            identity_colour(&tog, SPROUTS, 1)
        );
        for length in [0, 1_024, 16_383, 16_385] {
            assert_eq!(
                render_tree_for_bytes(&vec![0; length], SPROUTS, 2, Mood::Neutral),
                Err(DispatchError::GenomeLength {
                    expected: WILD_GENOME_BYTES,
                    actual: length
                }),
                "{length} bytes"
            );
        }
    }

    /// Pixel critters version 2 goes to its own generator, which draws the
    /// version 1 tree in today's colours and another tree in the TOG colours,
    /// at every size, and its identity colour is wild version 4's in both. The
    /// row is checked for its genome length as version 1 is.
    #[test]
    fn pixel_critters_version_2_routes_to_its_own_generator() {
        let mut tog = wild::probe_genome(0);
        tog[16_002] |= 1;
        let mut today = tog;
        today[16_002] &= !1;
        for bytes in [today, tog] {
            assert!(matches!(
                route(&bytes, PIXEL_CRITTERS, 1),
                Ok(Route::PixelCrittersV1(_))
            ));
            assert!(matches!(
                route(&bytes, PIXEL_CRITTERS, 2),
                Ok(Route::PixelCrittersV2(_))
            ));
            let expected = avatar_pixel_critters::render_tree_v2(&bytes, Mood::Sleepy);
            for detail_px in [0, 1, 48, 256, u32::MAX] {
                assert_eq!(
                    render_tree_for_bytes_at(&bytes, PIXEL_CRITTERS, 2, Mood::Sleepy, detail_px)
                        .as_ref(),
                    Ok(&expected),
                    "at {detail_px} px"
                );
            }
            assert_eq!(
                identity_colour(&bytes, PIXEL_CRITTERS, 2),
                identity_colour(&bytes, WILD, 4)
            );
        }
        let v1 = |bytes: &[u8]| render_tree_for_bytes(bytes, PIXEL_CRITTERS, 1, Mood::Neutral);
        let v2 = |bytes: &[u8]| render_tree_for_bytes(bytes, PIXEL_CRITTERS, 2, Mood::Neutral);
        assert_eq!(v2(&today), v1(&today));
        assert_eq!(v1(&tog), v1(&today));
        assert_ne!(v2(&tog), v1(&tog));
        assert_ne!(
            identity_colour(&tog, PIXEL_CRITTERS, 2),
            identity_colour(&tog, PIXEL_CRITTERS, 1)
        );
        for length in [0, 1_024, 16_383, 16_385] {
            assert_eq!(
                render_tree_for_bytes(&vec![0; length], PIXEL_CRITTERS, 2, Mood::Neutral),
                Err(DispatchError::GenomeLength {
                    expected: WILD_GENOME_BYTES,
                    actual: length
                }),
                "{length} bytes"
            );
        }
    }

    /// Knitted toys version 2 goes to its own generator, which is given the
    /// size the tree is drawn at and draws the version 1 tree in today's
    /// colours and another tree in the TOG colours, and its identity colour
    /// is wild version 4's in both. The row is checked for its genome length
    /// as version 1 is.
    #[test]
    fn knitted_toys_version_2_routes_to_its_own_generator() {
        let mut tog = wild::probe_genome(0);
        tog[16_002] |= 1;
        let mut today = tog;
        today[16_002] &= !1;
        for bytes in [today, tog] {
            assert!(matches!(
                route(&bytes, KNITTED_TOYS, 1),
                Ok(Route::KnittedToysV1(_))
            ));
            assert!(matches!(
                route(&bytes, KNITTED_TOYS, 2),
                Ok(Route::KnittedToysV2(_))
            ));
            for detail_px in [0, 1, 48, 56, 100, 256, u32::MAX] {
                assert_eq!(
                    render_tree_for_bytes_at(&bytes, KNITTED_TOYS, 2, Mood::Sleepy, detail_px),
                    Ok(avatar_knitted_toys::render_tree_v2(
                        &bytes,
                        Mood::Sleepy,
                        (detail_px != 0).then_some(detail_px)
                    )),
                    "at {detail_px} px"
                );
            }
            assert_eq!(
                identity_colour(&bytes, KNITTED_TOYS, 2),
                identity_colour(&bytes, WILD, 4)
            );
        }
        // Version 2 leaves detail out at small sizes as version 1 does, so
        // the comparison above fails if dispatch drops the size.
        assert_ne!(
            render_tree_for_bytes_at(&tog, KNITTED_TOYS, 2, Mood::Sleepy, 48),
            render_tree_for_bytes(&tog, KNITTED_TOYS, 2, Mood::Sleepy)
        );
        let v1 = |bytes: &[u8]| render_tree_for_bytes(bytes, KNITTED_TOYS, 1, Mood::Neutral);
        let v2 = |bytes: &[u8]| render_tree_for_bytes(bytes, KNITTED_TOYS, 2, Mood::Neutral);
        assert_eq!(v2(&today), v1(&today));
        assert_eq!(v1(&tog), v1(&today));
        assert_ne!(v2(&tog), v1(&tog));
        assert_ne!(
            identity_colour(&tog, KNITTED_TOYS, 2),
            identity_colour(&tog, KNITTED_TOYS, 1)
        );
        for length in [0, 1_024, 16_383, 16_385] {
            assert_eq!(
                render_tree_for_bytes(&vec![0; length], KNITTED_TOYS, 2, Mood::Neutral),
                Err(DispatchError::GenomeLength {
                    expected: WILD_GENOME_BYTES,
                    actual: length
                }),
                "{length} bytes"
            );
        }
    }

    /// Small robots version 2 goes to its own generator, which is given the
    /// size the tree is drawn at and draws the version 1 tree in today's
    /// colours and another tree in the TOG colours, and its identity colour
    /// is wild version 4's in both. The row is checked for its genome length
    /// as version 1 is.
    #[test]
    fn small_robots_version_2_routes_to_its_own_generator() {
        let mut tog = wild::probe_genome(0);
        tog[16_002] |= 1;
        let mut today = tog;
        today[16_002] &= !1;
        for bytes in [today, tog] {
            assert!(matches!(
                route(&bytes, SMALL_ROBOTS, 1),
                Ok(Route::SmallRobotsV1(_))
            ));
            assert!(matches!(
                route(&bytes, SMALL_ROBOTS, 2),
                Ok(Route::SmallRobotsV2(_))
            ));
            for detail_px in [0, 1, 48, 56, 100, 256, u32::MAX] {
                assert_eq!(
                    render_tree_for_bytes_at(&bytes, SMALL_ROBOTS, 2, Mood::Sleepy, detail_px),
                    Ok(avatar_small_robots::render_tree_v2(
                        &bytes,
                        Mood::Sleepy,
                        (detail_px != 0).then_some(detail_px)
                    )),
                    "at {detail_px} px"
                );
            }
            assert_eq!(
                identity_colour(&bytes, SMALL_ROBOTS, 2),
                identity_colour(&bytes, WILD, 4)
            );
        }
        // Version 2 leaves detail out at small sizes as version 1 does, so
        // the comparison above fails if dispatch drops the size.
        assert_ne!(
            render_tree_for_bytes_at(&tog, SMALL_ROBOTS, 2, Mood::Sleepy, 48),
            render_tree_for_bytes(&tog, SMALL_ROBOTS, 2, Mood::Sleepy)
        );
        let v1 = |bytes: &[u8]| render_tree_for_bytes(bytes, SMALL_ROBOTS, 1, Mood::Neutral);
        let v2 = |bytes: &[u8]| render_tree_for_bytes(bytes, SMALL_ROBOTS, 2, Mood::Neutral);
        assert_eq!(v2(&today), v1(&today));
        assert_eq!(v1(&tog), v1(&today));
        assert_ne!(v2(&tog), v1(&tog));
        assert_ne!(
            identity_colour(&tog, SMALL_ROBOTS, 2),
            identity_colour(&tog, SMALL_ROBOTS, 1)
        );
        for length in [0, 1_024, 16_383, 16_385] {
            assert_eq!(
                render_tree_for_bytes(&vec![0; length], SMALL_ROBOTS, 2, Mood::Neutral),
                Err(DispatchError::GenomeLength {
                    expected: WILD_GENOME_BYTES,
                    actual: length
                }),
                "{length} bytes"
            );
        }
    }

    /// Drawn heads version 2 goes to its own generator, which is given the
    /// size the tree is drawn at and draws the version 1 tree in today's
    /// colours and another tree in the TOG colours, and its identity colour
    /// is wild version 4's in both. The row is checked for its genome length
    /// as version 1 is.
    #[test]
    fn drawn_heads_version_2_routes_to_its_own_generator() {
        let mut tog = wild::probe_genome(0);
        tog[16_002] |= 1;
        let mut today = tog;
        today[16_002] &= !1;
        for bytes in [today, tog] {
            assert!(matches!(
                route(&bytes, DRAWN_HEADS, 1),
                Ok(Route::DrawnHeadsV1(_))
            ));
            assert!(matches!(
                route(&bytes, DRAWN_HEADS, 2),
                Ok(Route::DrawnHeadsV2(_))
            ));
            for detail_px in [0, 1, 48, 56, 100, 256, u32::MAX] {
                assert_eq!(
                    render_tree_for_bytes_at(&bytes, DRAWN_HEADS, 2, Mood::Sleepy, detail_px),
                    Ok(avatar_drawn_heads::render_tree_v2(
                        &bytes,
                        Mood::Sleepy,
                        (detail_px != 0).then_some(detail_px)
                    )),
                    "at {detail_px} px"
                );
            }
            assert_eq!(
                identity_colour(&bytes, DRAWN_HEADS, 2),
                identity_colour(&bytes, WILD, 4)
            );
        }
        // Version 2 leaves detail out at small sizes as version 1 does, so
        // the comparison above fails if dispatch drops the size.
        assert_ne!(
            render_tree_for_bytes_at(&tog, DRAWN_HEADS, 2, Mood::Sleepy, 48),
            render_tree_for_bytes(&tog, DRAWN_HEADS, 2, Mood::Sleepy)
        );
        let v1 = |bytes: &[u8]| render_tree_for_bytes(bytes, DRAWN_HEADS, 1, Mood::Neutral);
        let v2 = |bytes: &[u8]| render_tree_for_bytes(bytes, DRAWN_HEADS, 2, Mood::Neutral);
        assert_eq!(v2(&today), v1(&today));
        assert_eq!(v1(&tog), v1(&today));
        assert_ne!(v2(&tog), v1(&tog));
        assert_ne!(
            identity_colour(&tog, DRAWN_HEADS, 2),
            identity_colour(&tog, DRAWN_HEADS, 1)
        );
        for length in [0, 1_024, 16_383, 16_385] {
            assert_eq!(
                render_tree_for_bytes(&vec![0; length], DRAWN_HEADS, 2, Mood::Neutral),
                Err(DispatchError::GenomeLength {
                    expected: WILD_GENOME_BYTES,
                    actual: length
                }),
                "{length} bytes"
            );
        }
    }

    #[test]
    fn new_type_images_rasterize_the_tree_drawn_for_their_size() {
        let bytes = wild::probe_genome(0);
        for (avatar_type, _) in new_types() {
            for size_px in [0, 2_049, u32::MAX] {
                assert_eq!(
                    render_image(
                        &bytes,
                        avatar_type,
                        1,
                        Mood::Neutral,
                        size_px,
                        &ImageOptions::default()
                    ),
                    Err(DispatchError::ImageSize { requested: size_px }),
                    "{avatar_type}"
                );
            }

            let tree = render_tree_for_bytes_at(&bytes, avatar_type, 1, Mood::Happy, 64)
                .expect("an accepted row renders");
            let mut images = Vec::new();
            for options in all_options() {
                let expected = rasterize_tree(&tree, 64, &options).expect("the tree rasterizes");
                assert_eq!(
                    render_image(&bytes, avatar_type, 1, Mood::Happy, 64, &options).as_ref(),
                    Ok(&expected),
                    "{avatar_type} with {options:?}"
                );
                images.push(expected.pixels);
            }
            // Dropping the ground shadow changes the image exactly for the
            // types whose creature stands on one. The first and third option
            // sets differ only in the shadow.
            let shadow = tree
                .primitives
                .iter()
                .any(|primitive| primitive.role == Some(avatar_svg::Role::GroundShadow));
            assert_eq!(
                shadow,
                [WILD_PLUS, SPROUTS, KNITTED_TOYS, SMALL_ROBOTS].contains(&avatar_type),
                "{avatar_type} ground shadow"
            );
            assert_eq!(images[0] != images[2], shadow, "{avatar_type}");
        }
    }

    /// Rows that cover the classic generation and every wild generation,
    /// each with a genome of the length it requires, with version 4 in both
    /// the colours bit 0 of byte 16,002 can pick. The six newer types have
    /// their own tests below, because some of them draw less detail at small
    /// sizes.
    fn accepted_rows() -> [(Vec<u8>, &'static str, u32); 6] {
        let wild_bytes = wild::probe_genome(0).to_vec();
        let mut today = wild_bytes.clone();
        today[16_002] &= !1;
        let mut tog = wild_bytes.clone();
        tog[16_002] |= 1;
        [
            (vec![0; CLASSIC_GENOME_BYTES], CLASSIC, CLASSIC_VERSION),
            (wild_bytes.clone(), WILD, 1),
            (wild_bytes.clone(), WILD, 2),
            (wild_bytes, WILD, 3),
            (today, WILD, 4),
            (tog, WILD, 4),
        ]
    }

    fn all_options() -> [ImageOptions; 4] {
        use avatar_raster::{Alpha, GroundShadow};
        [
            (GroundShadow::Keep, Alpha::Premultiplied),
            (GroundShadow::Keep, Alpha::Straight),
            (GroundShadow::Drop, Alpha::Premultiplied),
            (GroundShadow::Drop, Alpha::Straight),
        ]
        .map(|(ground_shadow, alpha)| ImageOptions {
            ground_shadow,
            alpha,
        })
    }

    #[test]
    fn classic_and_wild_draw_the_full_detail_tree_at_every_detail_size() {
        for (bytes, avatar_type, version) in accepted_rows() {
            for mood in [Mood::Neutral, Mood::Sleepy] {
                let full = render_tree_for_bytes(&bytes, avatar_type, version, mood)
                    .expect("an accepted row renders");
                for detail_px in [0, 1, 16, 56, 100, 288, 1_080, 2_048, u32::MAX] {
                    assert_eq!(
                        render_tree_for_bytes_at(&bytes, avatar_type, version, mood, detail_px),
                        Ok(full.clone()),
                        "{avatar_type} version {version} at {detail_px} px"
                    );
                }
            }
        }
    }

    #[test]
    fn tree_at_a_size_and_image_refuse_rows_exactly_as_the_tree_call_does() {
        let checked_rows =
            [
                ("creature.unknown", 1),
                (CLASSIC, 1),
                (CLASSIC, CLASSIC_VERSION),
                (WILD, 0),
                (WILD, 1),
                (WILD, 2),
                (WILD, 3),
                (WILD, 4),
                (WILD, 5),
                (WILD, 6),
                (WILD, u32::MAX),
            ]
            .into_iter()
            .chain(new_types().into_iter().flat_map(|(avatar_type, _)| {
                [(avatar_type, 0), (avatar_type, 1), (avatar_type, 2)]
            }))
            .collect::<Vec<_>>();
        let refused_rows = [0, 1, 1_024, 16_383, 16_384, 16_385]
            .into_iter()
            .flat_map(|length| {
                checked_rows
                    .iter()
                    .map(move |&(avatar_type, version)| (vec![0; length], avatar_type, version))
            })
            .filter_map(|(bytes, avatar_type, version)| {
                render_tree_for_bytes(&bytes, avatar_type, version, Mood::Neutral)
                    .err()
                    .map(|error| (bytes, avatar_type, version, error))
            })
            .collect::<Vec<_>>();
        // Each kind of refusal must be among the rows checked.
        let refused =
            |kind: fn(&DispatchError) -> bool| refused_rows.iter().any(|(.., error)| kind(error));
        assert!(refused(|error| matches!(
            error,
            DispatchError::UnsupportedType { .. }
        )));
        assert!(refused(|error| matches!(
            error,
            DispatchError::UnsupportedVersion { .. }
        )));
        assert!(refused(|error| matches!(
            error,
            DispatchError::GenomeLength { .. }
        )));

        for (bytes, avatar_type, version, error) in refused_rows {
            for size_px in [0, 1, 256, 2_048, 2_049, u32::MAX] {
                let label = format!("{avatar_type} version {version}, {} bytes", bytes.len());
                assert_eq!(
                    render_tree_for_bytes_at(&bytes, avatar_type, version, Mood::Neutral, size_px)
                        .as_ref(),
                    Err(&error),
                    "{label}"
                );
                // An unusable size never hides why the row itself was refused.
                assert_eq!(
                    render_image(
                        &bytes,
                        avatar_type,
                        version,
                        Mood::Neutral,
                        size_px,
                        &ImageOptions::default()
                    ),
                    Err(error.clone()),
                    "{label} at {size_px} px"
                );
            }
        }
    }

    #[test]
    fn image_size_is_checked_after_the_row_is_accepted() {
        for (bytes, avatar_type, version) in accepted_rows() {
            for size_px in [0, 2_049, u32::MAX] {
                assert_eq!(
                    render_image(
                        &bytes,
                        avatar_type,
                        version,
                        Mood::Neutral,
                        size_px,
                        &ImageOptions::default()
                    ),
                    Err(DispatchError::ImageSize { requested: size_px }),
                    "{avatar_type} version {version}"
                );
            }
        }

        let bytes = wild::probe_genome(0);
        for size_px in [1, 2_048] {
            let image = render_image(
                &bytes,
                WILD,
                2,
                Mood::Neutral,
                size_px,
                &ImageOptions::default(),
            )
            .expect("the smallest and largest sizes render");
            assert_eq!(image.size_px, size_px);
            assert_eq!(image.pixels.len(), (size_px * size_px * 4) as usize);
        }
    }

    #[test]
    fn image_is_the_rasterized_tree_dispatch_draws_under_each_option() {
        for (bytes, avatar_type, version) in accepted_rows() {
            let tree = render_tree_for_bytes(&bytes, avatar_type, version, Mood::Happy)
                .expect("an accepted row renders");
            let mut images = Vec::new();
            for options in all_options() {
                let expected = rasterize_tree(&tree, 64, &options).expect("the tree rasterizes");
                let image = render_image(&bytes, avatar_type, version, Mood::Happy, 64, &options);
                assert_eq!(
                    image.as_ref(),
                    Ok(&expected),
                    "{avatar_type} version {version} with {options:?}"
                );
                images.push(expected.pixels);
            }
            // The wild creature has a ground shadow and soft edges, so every
            // option changes its pixels; a call that ignored the options
            // could not match all four.
            if avatar_type == WILD {
                for (index, image) in images.iter().enumerate() {
                    assert!(
                        !images[index + 1..].contains(image),
                        "two option sets gave the same wild image"
                    );
                }
            }
        }
    }

    #[test]
    fn image_errors_describe_themselves() {
        use std::error::Error;

        let size = DispatchError::ImageSize { requested: 2_049 };
        assert_eq!(
            size.to_string(),
            "image size must be 1 to 2048 pixels, received 2049"
        );
        assert!(size.source().is_none());

        // No generated tree fails to parse, so a rasterizer failure cannot be
        // provoked through dispatch; this pins how one is reported.
        let cause = RasterError::InvalidSvg {
            message: "unexpected end of stream".to_owned(),
        };
        let raster = DispatchError::Raster(cause.clone());
        assert_eq!(raster.to_string(), cause.to_string());
        assert_eq!(
            raster.source().map(ToString::to_string),
            Some(cause.to_string())
        );
    }

    /// Folded paper is drawn at every size by its own generator, in the
    /// colours the newest versions of the other types take from the genome.
    #[test]
    fn folded_paper_routes_to_its_own_generator() {
        let mut tog = wild::probe_genome(0);
        tog[16_002] |= 1;
        let mut today = tog;
        today[16_002] &= !1;
        for bytes in [today, tog] {
            for mood in wild::mood::ALL {
                let expected = avatar_folded_paper::render_tree(&bytes, mood);
                assert!(!expected.primitives.is_empty(), "{mood:?}");
                for detail_px in [0, 1, 48, 256, u32::MAX] {
                    assert_eq!(
                        render_tree_for_bytes_at(&bytes, FOLDED_PAPER, 1, mood, detail_px).as_ref(),
                        Ok(&expected),
                        "{mood:?} at {detail_px} px"
                    );
                }
            }
            for colour in [
                identity_colour,
                background_colour,
                identity_colour_dark,
                background_colour_dark,
            ] {
                assert_eq!(colour(&bytes, FOLDED_PAPER, 1), colour(&bytes, WILD, 6));
            }
            assert_eq!(
                identity_colour(&bytes, FOLDED_PAPER, 1),
                Ok(avatar_folded_paper::decode(&bytes).body_rgb)
            );
        }
        for length in [0, 1_024, 16_383, 16_385] {
            assert_eq!(
                render_tree_for_bytes(&vec![0; length], FOLDED_PAPER, 1, Mood::Neutral),
                Err(DispatchError::GenomeLength {
                    expected: WILD_GENOME_BYTES,
                    actual: length
                }),
                "{length} bytes"
            );
        }
        assert_eq!(FOLDED_PAPER, avatar_folded_paper::TYPE);
    }

    /// Abstract is drawn by its own generator at the detail for each size,
    /// in trees and in finished images, and coloured like the newest
    /// versions of the other types, although no app offers it yet.
    #[test]
    fn abstract_is_drawn_before_it_is_offered() {
        let mut tog = wild::probe_genome(0);
        // Woven bands, which are drawn in less detail at each smaller size
        // below.
        tog[1_024] = 0x4A;
        tog[16_002] |= 1;
        let mut today = tog;
        today[16_002] &= !1;
        for bytes in [today, tog] {
            let draw = |mood, px| avatar_abstract::render_tree(&bytes, mood, px);
            for mood in wild::mood::ALL {
                for detail_px in [0, 1, 28, 48, 256, u32::MAX] {
                    assert_eq!(
                        render_tree_for_bytes_at(&bytes, ABSTRACT, 1, mood, detail_px),
                        Ok(draw(mood, detail_px)),
                        "{mood:?} at {detail_px} px"
                    );
                }
                assert_eq!(
                    render_tree_for_bytes(&bytes, ABSTRACT, 1, mood),
                    Ok(draw(mood, 0)),
                    "{mood:?} in full detail"
                );
            }
            // Each size draws another tree, so the comparisons above and
            // below fail if dispatch drops the size.
            assert_ne!(draw(Mood::Neutral, 28), draw(Mood::Neutral, 48));
            assert_ne!(draw(Mood::Neutral, 48), draw(Mood::Neutral, 0));
            let options = ImageOptions::default();
            for size_px in [28, 48] {
                let image = rasterize_tree(&draw(Mood::Neutral, size_px), size_px, &options);
                assert_eq!(
                    render_image(&bytes, ABSTRACT, 1, Mood::Neutral, size_px, &options),
                    image.map_err(DispatchError::Raster),
                    "the image at {size_px} px"
                );
            }
            for colour in [
                identity_colour,
                background_colour,
                identity_colour_dark,
                background_colour_dark,
            ] {
                assert_eq!(colour(&bytes, ABSTRACT, 1), colour(&bytes, WILD, 6));
            }
            assert_eq!(
                identity_colour(&bytes, ABSTRACT, 1),
                Ok(avatar_abstract::decode(&bytes).identity)
            );
        }
        for length in [0, 1_024, 16_383, 16_385] {
            assert_eq!(
                render_tree_for_bytes(&vec![0; length], ABSTRACT, 1, Mood::Neutral),
                Err(DispatchError::GenomeLength {
                    expected: WILD_GENOME_BYTES,
                    actual: length
                }),
                "{length} bytes"
            );
        }
        assert_eq!(ABSTRACT, avatar_abstract::TYPE);
        assert!(types().iter().all(|info| info.wire != ABSTRACT));
    }

    #[test]
    fn catalogue_names_the_types_in_order_with_their_labels_and_versions() {
        let listed = TYPES
            .iter()
            .map(|info| (info.wire, info.label, info.current_version, info.versions))
            .collect::<Vec<_>>();
        assert_eq!(
            listed,
            [
                (WILD, "Wild", 6, &[1, 2, 3, 4, 5, 6][..]),
                (WILD_PLUS, "Wild++", 4, &[1, 2, 3, 4][..]),
                (SPROUTS, "Sprouts", 4, &[1, 2, 3, 4][..]),
                (PIXEL_CRITTERS, "Pixel critters", 4, &[1, 2, 3, 4][..]),
                (KNITTED_TOYS, "Knitted toys", 4, &[1, 2, 3, 4][..]),
                (SMALL_ROBOTS, "Small robots", 4, &[1, 2, 3, 4][..]),
                (DRAWN_HEADS, "Drawn heads", 4, &[1, 2, 3, 4][..]),
                (FOLDED_PAPER, "Folded paper", 1, &[1][..]),
                (ABSTRACT, "Abstract", 1, &[1][..]),
            ]
        );
        assert_eq!(types(), &TYPES[..8]);
    }

    #[test]
    fn catalogue_versions_all_draw_and_include_the_current_version() {
        let genome = wild::probe_genome(0);
        assert_eq!(genome.len(), 16_384);
        for info in &TYPES {
            let wire = info.wire;
            assert!(
                info.versions.contains(&info.current_version),
                "{wire} writes version {}, which it does not list",
                info.current_version
            );
            assert!(
                info.versions.windows(2).all(|pair| pair[0] < pair[1]),
                "{wire} lists its versions oldest first, each once"
            );
            for &version in info.versions {
                let tree = render_tree_for_bytes(&genome, wire, version, Mood::Neutral)
                    .unwrap_or_else(|error| panic!("{wire} version {version}: {error}"));
                assert!(!tree.primitives.is_empty(), "{wire} version {version}");
            }
        }
    }

    #[test]
    fn catalogue_versions_are_the_only_versions_dispatch_accepts() {
        let genome = wild::probe_genome(0);
        for info in &TYPES {
            let wire = info.wire;
            let newest = *info.versions.last().expect("every type lists a version");
            for version in (0..=newest + 3).chain([u32::MAX - 1, u32::MAX]) {
                if info.versions.contains(&version) {
                    continue;
                }
                assert_eq!(
                    render_tree_for_bytes(&genome, wire, version, Mood::Neutral),
                    Err(DispatchError::UnsupportedVersion {
                        avatar_type: wire.into(),
                        requested: version
                    }),
                    "{wire} version {version}"
                );
            }
        }
    }

    /// The value of every string constant declared at the top level of this
    /// file, read from its source: the type constants. Rust cannot list a
    /// module's constants, so reading the source is what makes a type
    /// constant added without a catalogue entry fail a test.
    fn type_constants_declared_in_this_file() -> Vec<&'static str> {
        include_str!("dispatch.rs")
            .lines()
            .filter_map(|line| line.strip_prefix("pub const "))
            .filter_map(|declaration| declaration.split_once(": &str = \""))
            .map(|(name, value)| {
                value
                    .strip_suffix("\";")
                    .unwrap_or_else(|| panic!("{name} is not one string literal on one line"))
            })
            .collect()
    }

    #[test]
    fn catalogue_lists_every_type_constant_but_classic_exactly_once() {
        let declared = type_constants_declared_in_this_file();
        assert!(declared.contains(&CLASSIC), "the scan finds the constants");
        // Every constant has a dispatch arm: no type ships a version 0, so
        // a routed type refuses it as a version, never as an unknown type.
        for &avatar_type in &declared {
            assert_eq!(
                render_tree_for_bytes(&[], avatar_type, 0, Mood::Neutral),
                Err(DispatchError::UnsupportedVersion {
                    avatar_type: avatar_type.into(),
                    requested: 0
                }),
                "{avatar_type} has a dispatch arm"
            );
        }

        let mut listed = TYPES.iter().map(|info| info.wire).collect::<Vec<_>>();
        listed.sort_unstable();
        let before = listed.len();
        listed.dedup();
        assert_eq!(listed.len(), before, "a type is listed twice");

        let mut drawn = declared
            .into_iter()
            .filter(|&avatar_type| avatar_type != CLASSIC)
            .collect::<Vec<_>>();
        drawn.sort_unstable();
        assert_eq!(
            listed, drawn,
            "TYPES must hold every type constant except CLASSIC"
        );
    }
}

#[cfg(test)]
mod extent_tests {
    use super::*;

    #[test]
    fn extent_matches_the_coordinates_primitives_actually_use() {
        // Pins the relationship a consumer relies on. If a future change made
        // canvas and coordinates agree, or diverge by a different factor,
        // extent() would start lying and every geometry consumer would draw
        // at the wrong scale while looking plausible.
        let genome = avatar_genome::derive_genome(&avatar_genome::SeatIdentity::Registered {
            project_id: "agent_extent_probe".to_owned(),
        });
        let tree = render_tree_for(&genome, CLASSIC, CLASSIC_VERSION, Mood::Neutral)
            .expect("classic v2 renders");

        let mut max_seen = 0_i64;
        for primitive in &tree.primitives {
            if let avatar_svg::Shape::Path { segments, .. } = &primitive.shape {
                for segment in segments {
                    if let avatar_svg::Segment::LineTo { x, y }
                    | avatar_svg::Segment::MoveTo { x, y } = segment
                    {
                        max_seen = max_seen.max(*x).max(*y);
                    }
                }
            }
        }

        assert!(
            max_seen > tree.extent() / 4,
            "geometry should span the extent"
        );
        assert!(
            max_seen <= tree.extent(),
            "geometry must not exceed the declared extent: {max_seen} > {}",
            tree.extent()
        );
        assert_eq!(tree.extent(), 1_000_000, "classic canvas is 10_000 units");
    }
}
