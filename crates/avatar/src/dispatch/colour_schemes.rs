//! Unstable preview: a stored avatar drawn in another colour scheme.
//!
//! Compiled only with the `experimental-colour-schemes` feature, and covered
//! by no compatibility promise: these calls, [`ColourScheme`] and the colours
//! each scheme gives may change or disappear in any release, and nothing
//! here is pinned by the golden corpus. Apps draw a stored avatar with
//! [`render_image`]; these calls exist so that a review tool can compare
//! colour schemes on the shipped generators. `avatar_svg::colour_scheme`
//! describes what each scheme draws.

use avatar_raster::{Image, ImageOptions};
use avatar_svg::colour_scheme::{with_scheme, ColourScheme, TogColour};
use avatar_svg::wild::Generation;
use avatar_svg::{Mood, Rgb};

use super::{render_image, route, DispatchError, Route};

/// [`render_image`] with the creature drawn in `scheme`. An unstable
/// preview; see the module documentation.
///
/// [`ColourScheme::Today`] draws exactly what [`render_image`] draws, byte for
/// byte. Classic draws the same in every scheme, because its colours already
/// come from the palette table the TOG scheme borrows, and so do wild
/// version 4 and wild-plus, sprouts, pixel critters, knitted toys and small
/// robots at version 2, which pick their colours from their own genome. The
/// arguments are checked, and refused with the same errors, exactly as
/// [`render_image`] checks them.
///
/// The scheme is set for the calling thread only, and only for the length of
/// the call, so calls on several threads at once do not affect each other.
pub fn render_image_with_scheme(
    genome_bytes: &[u8],
    avatar_type: &str,
    version: u32,
    mood: Mood,
    size_px: u32,
    options: &ImageOptions,
    scheme: ColourScheme,
) -> Result<Image, DispatchError> {
    with_scheme(scheme, || {
        render_image(genome_bytes, avatar_type, version, mood, size_px, options)
    })
}

/// [`identity_colour`](super::identity_colour) in `scheme`. An unstable
/// preview; see the module documentation.
///
/// In [`ColourScheme::Today`] it returns what `identity_colour` returns. In
/// [`ColourScheme::Tog`], wild at versions 1 to 3 and the six newer types at
/// version 1 return the TOG body colour, colour 1 of the palette table entry
/// the genome's hue bytes pick, which wild fills its body with in that
/// scheme; classic returns what `identity_colour` returns. Wild version 4
/// and wild-plus, sprouts, pixel critters, knitted toys and small robots at
/// version 2 pick their colours from their own genome and ignore the
/// preview, so in every scheme they return what `identity_colour` returns.
/// The arguments are checked, and refused with the same errors, exactly as
/// `identity_colour` checks them.
pub fn identity_colour_with_scheme(
    genome_bytes: &[u8],
    avatar_type: &str,
    version: u32,
    scheme: ColourScheme,
) -> Result<Rgb, DispatchError> {
    let route = route(genome_bytes, avatar_type, version)?;
    Ok(match (scheme, route) {
        (
            ColourScheme::Tog,
            Route::Wild(bytes, Generation::V1 | Generation::V2 | Generation::V3)
            | Route::WildPlusV1(bytes)
            | Route::SproutsV1(bytes)
            | Route::PixelCrittersV1(bytes)
            | Route::KnittedToysV1(bytes)
            | Route::SmallRobotsV1(bytes)
            | Route::DrawnHeadsV1(bytes),
        ) => TogColour::from_hue_bytes(bytes[161], bytes[162]).body,
        (_, route) => route.identity_colour(),
    })
}
