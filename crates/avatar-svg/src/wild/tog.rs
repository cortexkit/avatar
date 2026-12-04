//! The TOG colour rules: a creature's colours taken from the curated palette
//! table the classic creature draws from, instead of from wild's colour
//! recipes.
//!
//! # Which colours the table gives
//!
//! The two hue bytes (161 and 162) that pick today's hue pick one of the
//! table's 2,048 entries, its slot: the top eleven bits of the sixteen-bit
//! number the two bytes form ([`tog_slot`]). An entry holds six colours.
//! Colour 1 is the body. Colour 0 is wild's part accent, which fills its
//! horns and limbs. Colours 2 to 5 are drawn by no generator.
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
//! it. Wild's own colours in this scheme are [`super::palette::resolve_tog`].
//!
//! All the arithmetic here is basic arithmetic, so the colours are the same
//! on every platform.
//!
//! # Where the table comes from
//!
//! The table is avatar-genome's `PALETTE_BASE`. This crate compiles its own
//! copy, `src/generated/tog_palette.rs`, which avatar-genome's palette mint
//! writes beside the original, so that the published package holds every
//! file it builds from. A test in avatar-genome checks that the two copies
//! are equal.

use avatar_phenotype::Rgb;

/// The classic creature's palette table, from this crate's copy.
#[allow(clippy::large_const_arrays)]
mod table {
    include!("../generated/tog_palette.rs");
}

/// The table held once in memory, so looking up an entry copies nothing but
/// that entry.
static TOG_TABLE: [[[u8; 3]; 6]; 2048] = table::PALETTE_BASE;

/// Which colours a creature is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scheme {
    /// The colours of wild's recipes, which every type draws in every
    /// version that does not offer the TOG scheme.
    Today,
    /// The body colour from the classic creature's palette table, with the
    /// other colours derived as the module documentation describes.
    Tog,
}

impl Scheme {
    /// The scheme a genome picks in a version that offers both schemes, such
    /// as wild's version 4: bit 0 of byte 16,002, 0 for [`Scheme::Today`] and
    /// 1 for [`Scheme::Tog`]. The other seven bits of that byte play no part.
    /// Versions that draw only today's colours never ask, so for them the
    /// bit changes nothing.
    pub fn of_genome(bytes: &[u8; super::GENOME_LEN]) -> Scheme {
        if bytes[16_002] & 1 == 0 {
            Scheme::Today
        } else {
            Scheme::Tog
        }
    }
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
    /// Colour 5 of the entry: the background the table pairs with it. Only
    /// the colour-scheme preview offers it; see [`crate::colour_scheme`].
    #[cfg(feature = "experimental-colour-schemes")]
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
    /// The TOG colours that hue bytes 161 and 162 pick.
    pub fn from_hue_bytes(b161: u8, b162: u8) -> TogColour {
        let slot = tog_slot(b161, b162);
        let entry = tog_entry(slot);
        let [hue, saturation, lightness] = rgb_to_hsl(entry[1]);
        TogColour {
            slot,
            body: entry[1],
            part: entry[0],
            #[cfg(feature = "experimental-colour-schemes")]
            background: entry[5],
            hue,
            saturation,
            lightness,
            recipe: nearest_recipe(saturation, lightness),
        }
    }
}

// The fractional values these tests need are written as ratios of whole
// numbers: scripts/const-drift.py requires every fractional literal under
// src/wild to appear in the browser copy of the wild generator
// (playground/web/index.html), which has no TOG colours to match them.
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
    fn genome_picks_its_scheme_with_bit_0_of_byte_16002() {
        let mut bytes = [0_u8; super::super::GENOME_LEN];
        for (value, scheme) in [
            (0, Scheme::Today),
            (1, Scheme::Tog),
            (0xfe, Scheme::Today),
            (0xff, Scheme::Tog),
            (0x2a, Scheme::Today),
            (0x2b, Scheme::Tog),
        ] {
            bytes[16_002] = value;
            assert_eq!(Scheme::of_genome(&bytes), scheme, "byte 16,002 = {value}");
        }
        // No other byte takes part, including its neighbours.
        let mut others = [0xff_u8; super::super::GENOME_LEN];
        others[16_002] = 0xfe;
        assert_eq!(Scheme::of_genome(&others), Scheme::Today);
        let mut others = [0_u8; super::super::GENOME_LEN];
        others[16_002] = 1;
        assert_eq!(Scheme::of_genome(&others), Scheme::Tog);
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
    }

    /// The same hash avatar-genome pins for its `PALETTE_BASE`, so this copy
    /// is checked inside this crate too.
    #[test]
    fn table_hash_is_pinned() {
        let mut hasher = blake3::Hasher::new();
        for slot in &TOG_TABLE {
            for colour in slot {
                hasher.update(colour);
            }
        }
        assert_eq!(
            hasher.finalize().to_hex().as_str(),
            "c5f14dae266fc9d875d3d4b6727f2cff228ac6c01eb012fe5813b1e9005198f8"
        );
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
        // Blue is largest, so the hue is 60 * ((r - g) / spread + 4) with
        // r = 0, g = 110 and spread = 214, all over 255: 60 * 746 / 214
        // degrees. The lightness is half of 214 / 255, in percent.
        let [h, s, l] = rgb_to_hsl(Rgb {
            r: 0,
            g: 110,
            b: 214,
        });
        let close = 1.0 / 1_000_000_000.0;
        assert!((h - 60.0 * 746.0 / 214.0).abs() < close, "{h}");
        assert!((s - 100.0).abs() < close, "{s}");
        assert!((l - 50.0 * 214.0 / 255.0).abs() < close, "{l}");
    }

    #[test]
    fn nearest_recipe_thresholds() {
        // Each threshold, on both sides.
        assert_eq!(nearest_recipe(80.0, 31.0), 3);
        assert_eq!(nearest_recipe(80.0, 32.0), 2);
        assert_eq!(nearest_recipe(34.0, 50.0), 4);
        assert_eq!(nearest_recipe(35.0, 50.0), 2);
        assert_eq!(nearest_recipe(35.0, 76.0), 0);
        assert_eq!(nearest_recipe(35.0, 75.0), 2);
        // Dark wins over muted.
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

    /// Entry 0's body is rgb(0, 110, 214): hue 209.2, saturation 100 and
    /// lightness 42.0, so its nearest recipe is 2 (toy saturated) and its
    /// cheek is hue 219, saturation 90 (capped) and lightness 62.
    #[test]
    fn wild_takes_body_part_and_cheek_from_the_entry() {
        use crate::wild::palette::{resolve, resolve_tog};
        let tog = TogColour::from_hue_bytes(0, 31);
        assert_eq!(tog.recipe, 2);
        let colours = resolve_tog(&tog);
        assert_eq!(colours.body, "#006ed6");
        assert_eq!(colours.part, "#81ff26");
        assert_eq!(colours.blush, "hsl(219 90% 62% / 0.75)");
        let recipe = resolve(2, tog.hue);
        assert_eq!(colours.outline, recipe.outline);
        assert_eq!(colours.belly, recipe.belly);
        assert_eq!(colours.ink, recipe.ink);
        assert_eq!(colours.pupil, recipe.pupil);
        assert_eq!(colours.sclera, recipe.sclera);
    }
}
