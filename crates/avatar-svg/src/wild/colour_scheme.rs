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
//! [`ColourScheme::Tog`] takes each creature's body colour from the curated
//! palette table the classic creature draws from, instead of from wild's
//! colour recipes. The two hue bytes (161 and 162) that pick today's hue pick
//! one of the table's 2,048 entries, its slot: the top eleven bits of the
//! sixteen-bit number the two bytes form ([`tog_slot`]). An entry holds six
//! colours. Colour 1 is the body. Colour 0 is wild's part accent, which fills
//! its horns and limbs. Colour 5 is the background the table pairs with the
//! entry, offered to callers but drawn by no generator. Colours 2 to 4 are
//! further accents the generators do not use.
//!
//! The generators take the hue, saturation and lightness of the body from
//! the body colour's RGB ([`rgb_to_hsl`]). Each generator then splits its
//! colours in two:
//!
//! - Whatever a type computes from its body's saturation and lightness
//!   follows the TOG body, because those colours are meant to read as the
//!   body's own tones: shading ramps, the light and dark of a paint, the
//!   tones of a yarn's stitches, lighter and darker tints of the body.
//! - Colours that today are constants of wild's colour recipe (outline, ink,
//!   pupil, sclera, belly, mottle, and wild's own tone fills) come from the
//!   recipe nearest the TOG body ([`nearest_recipe`]), at the TOG hue, so
//!   they keep the contrast against the body that the recipe was designed
//!   for. Which recipe a type believes it draws also steers its other
//!   choices, such as light ink on a dark body.
//!
//! Cheeks that today follow the recipe's blush rule are made from the body
//! colour itself instead ([`cheek`]), and drawn see-through
//! ([`CHEEK_ALPHA`]). Cheeks whose colour does not come from the recipe keep
//! it.
//!
//! All the arithmetic here is basic arithmetic, so the colours are the same
//! on every platform.

use std::cell::Cell;

use avatar_phenotype::Rgb;

/// The classic creature's palette table, read from the one committed copy.
#[allow(clippy::large_const_arrays)]
mod table {
    include!("../../../avatar-genome/src/generated/palette.rs");
}

/// The table held once in memory, so looking up an entry copies nothing but
/// that entry.
static TOG_TABLE: [[[u8; 3]; 6]; 2048] = table::PALETTE_BASE;

/// Which colour scheme the creatures that read wild's colour bytes are drawn
/// in. An unstable preview; see the module documentation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColourScheme {
    /// The colours every shipped type and version draws: wild's recipes.
    #[default]
    Today,
    /// The body colour from the classic creature's curated palette table,
    /// with the other colours derived as the module documentation describes.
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

/// The palette table entry that hue bytes 161 and 162 pick: the top eleven
/// bits of the sixteen-bit number `b161 * 256 + b162`, so 0 to 2,047.
pub fn tog_slot(b161: u8, b162: u8) -> usize {
    (usize::from(b161) << 3) | usize::from(b162 >> 5)
}

/// The six colours of one palette table entry.
pub fn tog_entry(slot: usize) -> [Rgb; 6] {
    TOG_TABLE[slot].map(|[r, g, b]| Rgb { r, g, b })
}

/// Hue in degrees (0 to 360), saturation and lightness in percent, of an
/// 8-bit colour, as CSS defines them. A grey has hue 0 and saturation 0.
pub fn rgb_to_hsl(colour: Rgb) -> [f64; 3] {
    let [r, g, b] = [colour.r, colour.g, colour.b].map(|v| f64::from(v) / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let lightness = (max + min) / 2.0;
    let spread = max - min;
    if spread == 0.0 {
        return [0.0, 0.0, lightness * 100.0];
    }
    let saturation = spread / (1.0 - (2.0 * lightness - 1.0).abs());
    let hue = if max == r {
        60.0 * ((g - b) / spread).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / spread + 2.0)
    } else {
        60.0 * ((r - g) / spread + 4.0)
    };
    [hue, saturation * 100.0, lightness * 100.0]
}

/// Which of wild's colour recipes a body colour is nearest, by its
/// saturation and lightness in percent: 3 (dark) under 32% lightness, else
/// 4 (muted) under 35% saturation, else 0 (pastel) over 75% lightness, else 2
/// (toy saturated). The numbers are wild's recipe numbers.
pub fn nearest_recipe(saturation: f64, lightness: f64) -> u8 {
    if lightness < 32.0 {
        3
    } else if saturation < 35.0 {
        4
    } else if lightness > 75.0 {
        0
    } else {
        2
    }
}

/// How opaque a cheek made by [`cheek`] is. A type multiplies it into the
/// opacity it already draws an opaque cheek with.
pub const CHEEK_ALPHA: f64 = 0.75;

/// A cheek colour made from the body colour itself, as hue, saturation and
/// lightness: a little warmer (hue +10 degrees) and more saturated (+12
/// points, at most 90%), lighter on a dark body (+20 points under 45%
/// lightness) and deeper on a light one (-10 points), kept within 20% to 85%
/// lightness. Drawn at [`CHEEK_ALPHA`].
pub fn cheek(hue: f64, saturation: f64, lightness: f64) -> [f64; 3] {
    let lightness = if lightness < 45.0 {
        lightness + 20.0
    } else {
        lightness - 10.0
    };
    [
        (hue + 10.0).rem_euclid(360.0),
        (saturation + 12.0).min(90.0),
        lightness.clamp(20.0, 85.0),
    ]
}

/// The TOG scheme's colours for one genome, from its hue bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TogColour {
    /// The palette table entry, 0 to 2,047 ([`tog_slot`]).
    pub slot: usize,
    /// Colour 1 of the entry: the body.
    pub body: Rgb,
    /// Colour 0 of the entry: wild's part accent.
    pub part: Rgb,
    /// Colour 5 of the entry: the background the table pairs with it.
    pub background: Rgb,
    /// The body's hue in degrees, 0 to 360.
    pub hue: f64,
    /// The body's saturation in percent.
    pub saturation: f64,
    /// The body's lightness in percent.
    pub lightness: f64,
    /// The wild recipe nearest the body ([`nearest_recipe`]).
    pub recipe: u8,
}

impl TogColour {
    /// The TOG colours that hue bytes 161 and 162 pick, whatever the current
    /// scheme.
    pub fn from_hue_bytes(b161: u8, b162: u8) -> TogColour {
        let slot = tog_slot(b161, b162);
        let entry = tog_entry(slot);
        let [hue, saturation, lightness] = rgb_to_hsl(entry[1]);
        TogColour {
            slot,
            body: entry[1],
            part: entry[0],
            background: entry[5],
            hue,
            saturation,
            lightness,
            recipe: nearest_recipe(saturation, lightness),
        }
    }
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
    fn slot_is_the_top_eleven_bits_of_the_hue_bytes() {
        assert_eq!(tog_slot(0, 0), 0);
        assert_eq!(tog_slot(0, 31), 0);
        assert_eq!(tog_slot(0, 32), 1);
        assert_eq!(tog_slot(1, 0), 8);
        assert_eq!(tog_slot(0x12, 0xa7), 0x12a7 >> 5);
        assert_eq!(tog_slot(255, 255), 2047);
        for b161 in 0..=255_u8 {
            for b162 in [0_u8, 31, 32, 200, 255] {
                let value = (usize::from(b161) << 8) | usize::from(b162);
                assert_eq!(tog_slot(b161, b162), value >> 5);
            }
        }
    }

    #[test]
    fn entry_reads_the_committed_table() {
        let first = tog_entry(0);
        assert_eq!(
            first[0],
            Rgb {
                r: 129,
                g: 255,
                b: 38
            }
        );
        assert_eq!(
            first[1],
            Rgb {
                r: 0,
                g: 110,
                b: 214
            }
        );
        assert_eq!(
            first[5],
            Rgb {
                r: 159,
                g: 255,
                b: 217
            }
        );
        let tog = TogColour::from_hue_bytes(0, 31);
        assert_eq!(tog.slot, 0);
        assert_eq!(tog.body, first[1]);
        assert_eq!(tog.part, first[0]);
        assert_eq!(tog.background, first[5]);
    }

    #[test]
    fn hsl_of_known_colours() {
        assert_eq!(rgb_to_hsl(Rgb { r: 255, g: 0, b: 0 }), [0.0, 100.0, 50.0]);
        assert_eq!(rgb_to_hsl(Rgb { r: 0, g: 0, b: 255 }), [240.0, 100.0, 50.0]);
        assert_eq!(
            rgb_to_hsl(Rgb {
                r: 255,
                g: 255,
                b: 255
            }),
            [0.0, 0.0, 100.0]
        );
        let [h, s, l] = rgb_to_hsl(Rgb {
            r: 0,
            g: 110,
            b: 214,
        });
        assert!((h - 209.158).abs() < 0.001, "{h}");
        assert!((s - 100.0).abs() < 1e-9, "{s}");
        assert!((l - 41.961).abs() < 0.001, "{l}");
    }

    #[test]
    fn nearest_recipe_thresholds() {
        assert_eq!(nearest_recipe(80.0, 31.9), 3);
        assert_eq!(nearest_recipe(34.9, 50.0), 4);
        assert_eq!(nearest_recipe(35.0, 75.1), 0);
        assert_eq!(nearest_recipe(35.0, 75.0), 2);
        assert_eq!(nearest_recipe(20.0, 20.0), 3);
    }

    #[test]
    fn cheek_rule() {
        // A dark body: lighter by 20 points.
        assert_eq!(cheek(355.0, 50.0, 30.0), [5.0, 62.0, 50.0]);
        // A light body: deeper by 10 points; saturation capped at 90.
        assert_eq!(cheek(100.0, 85.0, 60.0), [110.0, 90.0, 50.0]);
        // Lightness kept within 20 to 85.
        assert_eq!(cheek(0.0, 0.0, 99.0), [10.0, 12.0, 85.0]);
        assert_eq!(cheek(0.0, 0.0, 0.0), [10.0, 12.0, 20.0]);
        assert_eq!(cheek(0.0, 0.0, 45.0), [10.0, 12.0, 35.0]);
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
