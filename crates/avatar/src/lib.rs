//! Render a stored avatar.
//!
//! This is the one crate a Rust host depends on. A registry row stores an
//! avatar's genome bytes, its type (such as [`WILD`], [`CLASSIC`] or
//! [`KNITTED_TOYS`]) and the generation version that produced it.
//! [`render_image`] draws that row as a finished RGBA [`Image`].
//! [`render_tree_for_bytes`] instead routes the row to the generator that
//! draws it and returns the generic [`RenderTree`]; [`serialize_tree`] turns
//! the tree into SVG and [`serialize_tree_json`] into its canonical JSON.
//! [`identity_colour`] returns the colour that identifies the row's
//! creature, computed from its genome without drawing it, and
//! [`background_colour`] the colour to draw behind it. [`types`] lists
//! the creature types a person can pick for a new avatar, with their names
//! and the version to write.
//!
//! Registered types and the versions this build draws: [`CLASSIC`] 2 (a
//! 1,024-byte genome); [`WILD`] 1 to 4; and [`WILD_PLUS`], [`SPROUTS`],
//! [`PIXEL_CRITTERS`], [`KNITTED_TOYS`], [`SMALL_ROBOTS`] and
//! [`DRAWN_HEADS`] 1 and 2. Wild and the six newer types read the same
//! 16,384-byte genome, so the type alone selects the look.
//!
//! Dispatch, [`render_image`], [`identity_colour`], [`background_colour`]
//! and [`types`] are implemented here. Every other item is
//! re-exported unchanged from the crate that implements it, so a value from
//! here is the same type the lower-level crates use.
//!
//! ```
//! use avatar::{render_tree_for_bytes, serialize_tree, Mood, Shape, WILD};
//!
//! // A wild genome is 16,384 bytes; any byte pattern decodes to a creature.
//! let genome: Vec<u8> = (0..16_384_u32).map(|index| (index * 7 % 251) as u8).collect();
//! let tree = render_tree_for_bytes(&genome, WILD, 2, Mood::Happy).expect("wild version 2 renders");
//!
//! assert_eq!(tree.canvas, 240);
//! assert!(!tree.primitives.is_empty());
//! assert!(tree
//!     .primitives
//!     .iter()
//!     .any(|primitive| matches!(primitive.shape, Shape::Path { .. })));
//!
//! let svg = String::from_utf8(serialize_tree(&tree)).expect("SVG is UTF-8");
//! assert!(svg.starts_with("<svg"));
//! assert!(svg.trim_end().ends_with("</svg>"));
//! ```
//!
//! A classic genome is 1,024 bytes and is passed as a [`Genome`]:
//!
//! ```
//! use avatar::{render_tree_for, serialize_svg, Genome, Mood, CLASSIC};
//!
//! let genome = Genome::from_bytes([0; 1_024]);
//! let tree = render_tree_for(&genome, CLASSIC, 2, Mood::Neutral).expect("classic version 2 renders");
//!
//! let svg = String::from_utf8(serialize_svg(&tree)).expect("SVG is UTF-8");
//! assert!(svg.starts_with("<svg"));
//! ```

mod dispatch;

pub use avatar_genome::Genome;
pub use avatar_raster::{Alpha, GroundShadow, Image, ImageOptions, RasterError, MAX_SIZE_PX};
pub use avatar_svg::{
    serialize_svg, serialize_tree, serialize_tree_json, serialize_tree_with_id_prefix,
};
pub use avatar_svg::{
    Affine, Effect, FillRule, GradientStop, GradientUnits, Paint, Primitive, RenderTree, Role,
    Segment, Shape, Stroke, StrokeCap, StrokeJoin, Subpath, Transform, TransformOp,
};
pub use avatar_svg::{Bam16, Mood, RenderError, Rgb, Q32};
pub use dispatch::{
    background_colour, identity_colour, render_image, render_tree_for, render_tree_for_bytes,
    render_tree_for_bytes_at, types, DispatchError, TypeInfo, CLASSIC, DRAWN_HEADS, KNITTED_TOYS,
    PIXEL_CRITTERS, SMALL_ROBOTS, SPROUTS, WILD, WILD_PLUS,
};

/// Unstable preview, compiled only with the `experimental-colour-schemes`
/// feature and covered by no compatibility promise: a stored avatar drawn in
/// another colour scheme, for comparing schemes. Apps draw stored avatars
/// with [`render_image`] and [`identity_colour`].
#[cfg(feature = "experimental-colour-schemes")]
pub use avatar_svg::colour_scheme::ColourScheme;
#[cfg(feature = "experimental-colour-schemes")]
pub use dispatch::{identity_colour_with_scheme, render_image_with_scheme};
