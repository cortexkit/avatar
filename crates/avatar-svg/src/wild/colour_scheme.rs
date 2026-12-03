//! Unstable developer preview: draw the creatures that read wild's colour
//! bytes in another colour scheme, so that schemes can be compared side by
//! side.
//!
//! Compiled only with the `experimental-colour-schemes` feature. Nothing here
//! is covered by the golden corpus (`vectors/`, pinned by `avatar-vectors`),
//! and it makes no compatibility promise: the schemes, the colours they give
//! and the way a scheme is chosen may change or disappear in any release.
//! Stored avatars always draw in [`ColourScheme::Today`], the scheme every
//! shipped type and version draws; graduating another scheme would make it
//! a new type or version through dispatch, with its own corpus.
//!
//! # How a scheme reaches the generators
//!
//! The generators read the scheme from a per-thread setting rather than from
//! a parameter, so that the preview needs no change to any generator's
//! signature. [`with_scheme`] sets it for the length of one call and then
//! restores what was there before, even if the call panics. Outside such a
//! call the setting is always [`ColourScheme::Today`].
//!
//! # The TOG scheme
//!
//! [`ColourScheme::Tog`] draws each creature by the TOG colour rules, which
//! [`crate::wild::tog`] describes and which are built whether or not this
//! feature is on. This module only chooses those rules, through the
//! per-thread setting, and adds one colour the rules leave out: colour 5 of
//! the palette table entry, the background the table pairs with it, as
//! [`TogColour`]'s `background`. No generator draws that background. The
//! rules' functions are re-exported here, so the preview's callers keep
//! their paths.

use std::cell::Cell;

pub use super::tog::{
    cheek, nearest_recipe, rgb_to_hsl, tog_entry, tog_slot, TogColour, CHEEK_ALPHA,
};

/// Which colour scheme the creatures that read wild's colour bytes are drawn
/// in. An unstable preview; see the module documentation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColourScheme {
    /// The colours every shipped type and version draws: wild's recipes.
    #[default]
    Today,
    /// The body colour from the classic creature's curated palette table,
    /// with the other colours derived as [`crate::wild::tog`] describes.
    Tog,
}

thread_local! {
    static SCHEME: Cell<ColourScheme> = const { Cell::new(ColourScheme::Today) };
}

/// Runs `draw` with the generators on this thread drawing in `scheme`, then
/// restores the scheme that was set before, even if `draw` panics.
pub fn with_scheme<R>(scheme: ColourScheme, draw: impl FnOnce() -> R) -> R {
    struct Restore(ColourScheme);
    impl Drop for Restore {
        fn drop(&mut self) {
            SCHEME.with(|current| current.set(self.0));
        }
    }
    let _restore = Restore(SCHEME.with(|current| current.replace(scheme)));
    draw()
}

/// The scheme the generators on this thread draw in now.
pub fn current_scheme() -> ColourScheme {
    SCHEME.with(Cell::get)
}

/// The TOG colours for hue bytes 161 and 162 when this thread draws in
/// [`ColourScheme::Tog`], and `None` when it draws today's colours. This is
/// the one question each generator asks.
pub fn tog_colour(b161: u8, b162: u8) -> Option<TogColour> {
    (current_scheme() == ColourScheme::Tog).then(|| TogColour::from_hue_bytes(b161, b162))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_is_colour_5_of_the_entry() {
        let tog = TogColour::from_hue_bytes(0, 31);
        assert_eq!(tog.background, tog_entry(0)[5]);
        assert_eq!(
            TogColour::from_hue_bytes(0x12, 0xa7).background,
            tog_entry(tog_slot(0x12, 0xa7))[5]
        );
    }

    #[test]
    fn scheme_is_scoped_and_restored() {
        assert_eq!(current_scheme(), ColourScheme::Today);
        assert!(tog_colour(10, 20).is_none());
        let seen = with_scheme(ColourScheme::Tog, || {
            (current_scheme(), tog_colour(10, 20).map(|tog| tog.slot))
        });
        assert_eq!(seen, (ColourScheme::Tog, Some(tog_slot(10, 20))));
        assert_eq!(current_scheme(), ColourScheme::Today);
        let panicked = std::panic::catch_unwind(|| {
            with_scheme(ColourScheme::Tog, || panic!("a draw that fails"));
        });
        assert!(panicked.is_err());
        assert_eq!(current_scheme(), ColourScheme::Today);
    }
}
