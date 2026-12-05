//! The dark versions of the identity and background colours, and the OKLab
//! arithmetic they are worked in.
//!
//! The identity colour (`avatar::identity_colour`, the creature's body
//! fill) and the background colour ([`super::palette::background`]) were
//! made for light pages. On a dark page the light background glares, and a
//! dark creature's identity colour all but disappears. [`dark_identity`]
//! and [`dark_background`] give the colours to use on a dark page instead.
//! They read nothing but the light colours and the two genome bytes that
//! pick the background, so they agree across types and versions exactly as
//! the light colours do.
//!
//! Both are worked in OKLCH, the polar form of Björn Ottosson's OKLab:
//! lightness L, chroma C = √(a² + b²) and hue h = atan2(b, a). Equal OKLab
//! lightness looks equally light whatever the hue, which HSL lightness does
//! not: an HSL yellow looks far brighter than an HSL blue at the same
//! lightness. So one lightness bound gives every hue the same contrast
//! against a dark page.
//!
//! # The same bytes on every platform
//!
//! Every value is an `f64` computed with operations IEEE 754 rounds exactly
//! on every platform: `+ − × ÷`, square roots, comparisons and rounding. The
//! cube roots OKLab takes and the powers 2.4 and 1/2.4 of the sRGB transfer
//! function are found by Newton's method with a fixed number of steps
//! ([`NEWTON_STEPS`]); the hue's arctangent, sine and cosine come from
//! [`super::math`]. No maths library is called.

use super::math;
use crate::Rgb;

/// The lightness range the dark identity colour is held to: a dark body is
/// lifted to a lighter shade of its colour, and a near-white one is toned
/// down a little.
const DARK_IDENTITY_LIGHTNESS: [f64; 2] = [0.72, 0.82];
/// The most chroma the dark identity colour keeps, so vivid colours lose
/// their neon edge on a dark page.
const DARK_IDENTITY_CHROMA: f64 = 0.13;
/// An identity colour darker than this is a dark creature's. A deep tile
/// would swallow it, and its outline is darker still, so its dark
/// background is a lighter card in its own colour instead.
const DARK_CREATURE_LIGHTNESS: f64 = 0.56;
/// How much lighter than a dark creature's identity colour its dark
/// background is, up to [`LIFTED_TILE_LIGHTNESS`].
const LIFT: f64 = 0.28;
/// The lightest a dark creature's dark background is.
const LIFTED_TILE_LIGHTNESS: f64 = 0.66;
/// The most chroma a dark creature's dark background keeps.
const LIFTED_TILE_CHROMA: f64 = 0.06;
/// Every other creature's dark background: a deep tint at this lightness
/// and chroma.
const DEEP_TILE_LIGHTNESS: f64 = 0.27;
const DEEP_TILE_CHROMA: f64 = 0.045;

/// A chroma below this is a grey's. Converting a grey to OKLab leaves a
/// chroma of at most 4e-8, rounding in the published matrices rather than
/// colour, while the 8-bit colours nearest the greys, one channel one step
/// from a grey, have at least 1e-3 (the least is rgb(254, 255, 255)'s). The
/// tests check both bounds.
const GREY_CHROMA: f64 = 1e-5;

/// How many steps of Newton's method each root takes. The input that needs
/// the most is the smallest cube root OKLab takes of an 8-bit colour, about
/// 1.6e-5, which reaches its root from 1 in 14 steps; every later step
/// leaves it unchanged. The tests check that 32 steps give the same value
/// as 128 for the smallest input each root sees.
const NEWTON_STEPS: usize = 32;

/// How many times [`in_srgb`] halves the chroma interval it searches. After
/// 32 halvings the chroma found is within 0.13 / 2³² (3e-11) of the most
/// that fits, far below what 8-bit channels can show.
const BISECTION_STEPS: usize = 32;

/// The identity colour for a dark page, from `identity`, the light identity
/// colour (`avatar::identity_colour`'s result).
///
/// In OKLCH it keeps `identity`'s hue, holds its lightness to 0.72 to 0.82,
/// and keeps its chroma up to at most 0.13. A grey stays grey. A colour
/// outside sRGB then keeps its lightness and hue and loses chroma until it
/// fits, and each channel is rounded to 8 bits, half away from zero.
pub fn dark_identity(identity: Rgb) -> Rgb {
    srgb(dark_identity_oklch(oklch(identity)))
}

/// The background colour for a dark page, from `identity`, the light
/// identity colour (`avatar::identity_colour`'s result), and genome bytes
/// 16,000 and 16,001, which pick the light background
/// ([`super::palette::background`]).
///
/// In OKLCH, when `identity`'s lightness is below 0.56, a dark creature's,
/// it is a lighter card in the creature's own colour: `identity`'s hue, its
/// lightness plus 0.28 up to at most 0.66, and its chroma up to at most
/// 0.06, so a grey creature's card is grey. Otherwise it is a deep tint:
/// the light background's hue, at lightness 0.27 and chroma 0.045. The two
/// bytes therefore change only the deep tint. A colour outside sRGB then
/// keeps its lightness and hue and loses chroma until it fits, and each
/// channel is rounded to 8 bits, half away from zero.
///
/// A dark creature's card does not take the light background's hue: at
/// that lightness and chroma most hues the bytes pick read as muddy olive
/// or khaki.
pub fn dark_background(identity: Rgb, b16000: u8, b16001: u8) -> Rgb {
    let light_background = super::palette::background(identity, b16000, b16001);
    srgb(dark_background_oklch(
        oklch(identity),
        oklch(light_background),
    ))
}

/// [`dark_identity`]'s colour in OKLCH, before it is fitted to sRGB.
fn dark_identity_oklch(identity: Oklch) -> Oklch {
    let [darkest, lightest] = DARK_IDENTITY_LIGHTNESS;
    Oklch {
        lightness: identity.lightness.clamp(darkest, lightest),
        chroma: identity.chroma.min(DARK_IDENTITY_CHROMA),
        hue: identity.hue,
    }
}

/// [`dark_background`]'s colour in OKLCH, before it is fitted to sRGB, from
/// the light identity and background colours in OKLCH.
fn dark_background_oklch(identity: Oklch, light_background: Oklch) -> Oklch {
    if identity.lightness < DARK_CREATURE_LIGHTNESS {
        Oklch {
            lightness: (identity.lightness + LIFT).min(LIFTED_TILE_LIGHTNESS),
            chroma: identity.chroma.min(LIFTED_TILE_CHROMA),
            hue: identity.hue,
        }
    } else {
        Oklch {
            lightness: DEEP_TILE_LIGHTNESS,
            chroma: DEEP_TILE_CHROMA,
            hue: light_background.hue,
        }
    }
}

/// A colour in OKLCH.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Oklch {
    /// OKLab lightness L: 0 is black and 1 is white.
    lightness: f64,
    /// Chroma C = √(a² + b²); 0 for a grey.
    chroma: f64,
    /// Hue h = atan2(b, a), in radians from −π to π. A grey's is 0, and
    /// means nothing, because its chroma is 0.
    hue: f64,
}

/// An 8-bit sRGB colour in OKLCH. A chroma below [`GREY_CHROMA`] is a
/// grey's, and is returned as 0 with hue 0.
fn oklch(colour: Rgb) -> Oklch {
    let [lightness, a, b] = oklab(colour);
    let chroma = (a * a + b * b).sqrt();
    if chroma < GREY_CHROMA {
        return Oklch {
            lightness,
            chroma: 0.0,
            hue: 0.0,
        };
    }
    Oklch {
        lightness,
        chroma,
        hue: math::atan2(b, a),
    }
}

/// An 8-bit sRGB colour in OKLab: lightness L and the axes a and b.
fn oklab(colour: Rgb) -> [f64; 3] {
    let [red, green, blue] = [colour.r, colour.g, colour.b].map(srgb_to_linear);
    // Ottosson's published matrices: linear sRGB to cone responses, whose
    // cube roots map to OKLab.
    let l = root(
        0.4122214708 * red + 0.5363325363 * green + 0.0514459929 * blue,
        3,
    );
    let m = root(
        0.2119034982 * red + 0.6806995451 * green + 0.1073969566 * blue,
        3,
    );
    let s = root(
        0.0883024619 * red + 0.2817188376 * green + 0.6299787005 * blue,
        3,
    );
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

/// `colour` as 8-bit sRGB: fitted to sRGB by [`in_srgb`], then each channel
/// encoded and rounded, half away from zero, from 255 times its value.
fn srgb(colour: Oklch) -> Rgb {
    let [r, g, b] = linear(in_srgb(colour)).map(encode);
    Rgb { r, g, b }
}

/// `colour` if it lies inside sRGB, where every linear channel is within 0
/// to 1. Otherwise `colour` with the same lightness and hue and the most
/// chroma that fits, found by halving the interval from 0 to its chroma
/// [`BISECTION_STEPS`] times and keeping the end that fits. Every lightness
/// the dark colours take is inside 0 to 1, where chroma 0, a grey, fits.
fn in_srgb(colour: Oklch) -> Oklch {
    if fits(colour) {
        return colour;
    }
    let (mut inside, mut outside) = (0.0, colour.chroma);
    for _ in 0..BISECTION_STEPS {
        let middle = (inside + outside) / 2.0;
        if fits(Oklch {
            chroma: middle,
            ..colour
        }) {
            inside = middle;
        } else {
            outside = middle;
        }
    }
    Oklch {
        chroma: inside,
        ..colour
    }
}

/// Whether every linear channel of `colour` is within 0 to 1.
fn fits(colour: Oklch) -> bool {
    linear(colour)
        .iter()
        .all(|channel| (0.0..=1.0).contains(channel))
}

/// The linear-light red, green and blue of `colour`, by Ottosson's inverse
/// matrices.
fn linear(colour: Oklch) -> [f64; 3] {
    let a = colour.chroma * math::cos(colour.hue);
    let b = colour.chroma * math::sin(colour.hue);
    let l = colour.lightness + 0.3963377774 * a + 0.2158037573 * b;
    let m = colour.lightness - 0.1055613458 * a - 0.0638541728 * b;
    let s = colour.lightness - 0.0894841775 * a - 1.2914855480 * b;
    let (l, m, s) = (l * l * l, m * m * m, s * s * s);
    [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    ]
}

/// An 8-bit sRGB channel as linear light, 0 to 1.
fn srgb_to_linear(channel: u8) -> f64 {
    let encoded = f64::from(channel) / 255.0;
    if encoded <= 0.04045 {
        encoded / 12.92
    } else {
        // x^2.4 = x² · (x^(1/5))².
        let x = (encoded + 0.055) / 1.055;
        let fifth_root = root(x, 5);
        x * x * fifth_root * fifth_root
    }
}

/// Linear light as an 8-bit sRGB channel, rounded half away from zero from
/// 255 times the encoded value. Light outside 0 to 1 is held to it first.
fn encode(linear: f64) -> u8 {
    let linear = linear.clamp(0.0, 1.0);
    let encoded = if linear <= 0.0031308 {
        12.92 * linear
    } else {
        // v^(1/2.4) = (v^(1/12))⁵, and v^(1/12) = √√∛v.
        let twelfth_root = root(linear, 3).sqrt().sqrt();
        let fifth_power = twelfth_root * twelfth_root * twelfth_root * twelfth_root * twelfth_root;
        1.055 * fifth_power - 0.055
    };
    // In 0 to 255 already; the clamp only keeps the cast honest.
    (encoded * 255.0).round().clamp(0.0, 255.0) as u8
}

/// The `n`th root of `x`, and 0 for `x` of 0 or below, by [`NEWTON_STEPS`]
/// steps of Newton's method.
fn root(x: f64, n: u32) -> f64 {
    root_after(x, n, NEWTON_STEPS)
}

/// The `n`th root of `x`, and 0 for `x` of 0 or below, after `steps` steps
/// of Newton's method.
///
/// It starts at 1, or at `x` when that is larger, which is at or above the
/// root, and from above each step falls toward the root. Each step keeps
/// the smaller of the old and new value, so rounding next to the root
/// cannot start a cycle between two values: once the root is reached, the
/// remaining steps leave it unchanged.
fn root_after(x: f64, n: u32, steps: usize) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut y = x.max(1.0);
    for _ in 0..steps {
        let mut power = 1.0;
        for _ in 1..n {
            power *= y;
        }
        let next = (f64::from(n - 1) * y + x / power) / f64::from(n);
        y = y.min(next);
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }

    /// Byte 16,001 values that pick the light background's own hue, the
    /// opposite hue and a matching hue; byte 16,000 is 0, so the matching
    /// hue is the identity's turned by 120 degrees.
    const OWN: (u8, u8) = (0, 0);
    const OPPOSITE: (u8, u8) = (0, 1);
    const MATCHING: (u8, u8) = (0, 2);

    /// Checks one identity colour's dark identity colour, and its dark
    /// background for the own, opposite and matching light backgrounds.
    fn check(identity: Rgb, dark: Rgb, backgrounds: [Rgb; 3]) {
        assert_eq!(
            dark_identity(identity),
            dark,
            "dark identity of {identity:?}"
        );
        for ((b16000, b16001), expected) in [OWN, OPPOSITE, MATCHING].into_iter().zip(backgrounds) {
            assert_eq!(
                dark_background(identity, b16000, b16001),
                expected,
                "dark background of {identity:?}, bytes {b16000} and {b16001}"
            );
        }
    }

    // The values below were worked out independently in double precision
    // with library powers, roots and trigonometry. Hues are in degrees
    // here; the code works in radians. None of these colours needs its
    // chroma cut to fit sRGB.

    /// rgb(255, 0, 0) is L 0.6280, C 0.2577, h 29.2. Its dark identity
    /// colour is raised to L 0.72 and cut to C 0.13. At L 0.6280 it is not
    /// a dark creature, so its dark background is L 0.27, C 0.045 at the
    /// light background's hue: rgb(248, 221, 221) (own) is h 17.7,
    /// rgb(221, 248, 248) (opposite) h -163.3 and rgb(221, 248, 221) (a
    /// 120-degree turn) h 145.2.
    #[test]
    fn pure_red() {
        check(
            rgb(255, 0, 0),
            rgb(235, 131, 116),
            [rgb(58, 29, 30), rgb(1, 45, 46), rgb(23, 44, 24)],
        );
    }

    /// rgb(128, 128, 128) is L 0.5999 and a grey: its dark identity colour
    /// is the grey at L 0.72. It is not a dark creature, so its dark
    /// background is the deep tint at the light background's hue. A grey's
    /// light background takes hue 0, as pure red's does, so the tints are
    /// pure red's.
    #[test]
    fn a_grey() {
        check(
            rgb(128, 128, 128),
            rgb(164, 164, 164),
            [rgb(58, 29, 30), rgb(1, 45, 46), rgb(23, 44, 24)],
        );
    }

    /// rgb(66, 41, 91), the dark recipe's body at hue 270, is L 0.3366,
    /// C 0.0885, h -54.8. Its dark identity colour is raised to L 0.72 and
    /// keeps its chroma. It is a dark creature, so whatever the bytes pick,
    /// its dark background is its own hue at L 0.3366 + 0.28 = 0.6166 and
    /// C 0.06.
    #[test]
    fn a_dark_purple() {
        let card = rgb(142, 124, 163);
        check(rgb(66, 41, 91), rgb(178, 151, 209), [card; 3]);
    }

    /// rgb(233, 227, 216), the cream recipe's body at hue 40, is L 0.9175,
    /// C 0.0161, h 82.8. Its dark identity colour is lowered to L 0.82 and
    /// keeps its chroma. Its HSL hue is 38.8, printed as 39, so its light
    /// backgrounds are rgb(248, 239, 221) (own, h 84.6), rgb(221, 231, 248)
    /// (opposite, h -98.9) and rgb(221, 248, 239) (turned to 159, h 173.6).
    #[test]
    fn a_near_white_cream() {
        check(
            rgb(233, 227, 216),
            rgb(201, 195, 185),
            [rgb(49, 36, 9), rgb(26, 38, 60), rgb(8, 45, 37)],
        );
    }

    /// Every grey's OKLab chroma is far below [`GREY_CHROMA`], and every
    /// colour one channel one step from a grey is far above it.
    #[test]
    fn the_grey_chroma_separates_greys_from_their_nearest_colours() {
        let chroma = |colour: Rgb| {
            let [_, a, b] = oklab(colour);
            (a * a + b * b).sqrt()
        };
        let mut greys: f64 = 0.0;
        let mut nearest = f64::INFINITY;
        for value in 0..=255_u8 {
            greys = greys.max(chroma(rgb(value, value, value)));
            for neighbour in [value.checked_sub(1), value.checked_add(1)]
                .into_iter()
                .flatten()
            {
                for channel in 0..3 {
                    let mut channels = [value; 3];
                    channels[channel] = neighbour;
                    let [r, g, b] = channels;
                    nearest = nearest.min(chroma(rgb(r, g, b)));
                }
            }
        }
        assert!(greys < 4e-8, "greys reach chroma {greys}");
        assert!(
            nearest > 1e-3,
            "a colour next to a grey has chroma {nearest}"
        );
        assert!(greys * 100.0 < GREY_CHROMA && GREY_CHROMA * 100.0 < nearest);
    }

    /// A grey identity colour gives a grey dark identity colour, and a grey
    /// dark creature a grey card.
    #[test]
    fn greys_stay_grey() {
        let mut dark_creatures = 0;
        for value in 0..=255_u8 {
            let grey = rgb(value, value, value);
            let colour = oklch(grey);
            assert_eq!((colour.chroma, colour.hue), (0.0, 0.0), "{grey:?}");
            let dark = dark_identity(grey);
            assert!(
                dark.r == dark.g && dark.g == dark.b,
                "{grey:?} gives {dark:?}"
            );
            if colour.lightness < DARK_CREATURE_LIGHTNESS {
                dark_creatures += 1;
                for (b16000, b16001) in [OWN, OPPOSITE, MATCHING] {
                    let card = dark_background(grey, b16000, b16001);
                    assert!(
                        card.r == card.g && card.g == card.b,
                        "{grey:?} gives {card:?}"
                    );
                }
            }
        }
        // rgb(116, 116, 116) is the lightest dark creature among the greys.
        assert_eq!(dark_creatures, 117);
    }

    /// For colours across the whole sRGB cube: before rounding, every dark
    /// colour's lightness and chroma are within the rule's bounds, and
    /// fitting it to sRGB keeps its lightness and hue and never adds
    /// chroma. The 8-bit colour, read back, is within rounding of them.
    #[test]
    fn every_dark_colour_keeps_its_lightness_and_chroma_bounds() {
        // Reading back an 8-bit colour moves its lightness and chroma by
        // less than this, as half a step of each channel can.
        const ROUNDING: f64 = 0.005;
        let mut lifted = 0;
        let mut deep = 0;
        let mut fitted = 0;
        let values: Vec<u8> = (0..=255).step_by(15).collect();
        for &r in &values {
            for &g in &values {
                for &b in &values {
                    let identity = rgb(r, g, b);
                    let colour = oklch(identity);

                    let target = dark_identity_oklch(colour);
                    let [darkest, lightest] = DARK_IDENTITY_LIGHTNESS;
                    assert!((darkest..=lightest).contains(&target.lightness));
                    assert!(target.chroma <= DARK_IDENTITY_CHROMA);
                    let fitted_target = in_srgb(target);
                    assert_eq!(fitted_target.lightness, target.lightness);
                    assert_eq!(fitted_target.hue, target.hue);
                    assert!(fitted_target.chroma <= target.chroma);
                    fitted += usize::from(fitted_target != target);
                    let back = oklch(dark_identity(identity));
                    assert!(
                        back.lightness > darkest - ROUNDING && back.lightness < lightest + ROUNDING,
                        "{identity:?}: {back:?}"
                    );
                    assert!(
                        back.chroma < DARK_IDENTITY_CHROMA + ROUNDING,
                        "{identity:?}: {back:?}"
                    );

                    for (b16000, b16001) in [OWN, OPPOSITE, MATCHING, (4, 2), (200, 131)] {
                        let light =
                            oklch(super::super::palette::background(identity, b16000, b16001));
                        let target = dark_background_oklch(colour, light);
                        let (lightness, chroma) = if colour.lightness < DARK_CREATURE_LIGHTNESS {
                            lifted += 1;
                            assert!(target.lightness <= LIFTED_TILE_LIGHTNESS);
                            assert!(target.lightness > colour.lightness);
                            assert!(target.chroma <= LIFTED_TILE_CHROMA);
                            assert_eq!(target.hue, colour.hue);
                            (target.lightness, target.chroma)
                        } else {
                            deep += 1;
                            assert_eq!(target.lightness, DEEP_TILE_LIGHTNESS);
                            assert_eq!(target.chroma, DEEP_TILE_CHROMA);
                            assert_eq!(target.hue, light.hue);
                            (DEEP_TILE_LIGHTNESS, DEEP_TILE_CHROMA)
                        };
                        let fitted_target = in_srgb(target);
                        assert_eq!(fitted_target.lightness, target.lightness);
                        assert!(fitted_target.chroma <= target.chroma);
                        let back = oklch(dark_background(identity, b16000, b16001));
                        assert!(
                            (back.lightness - lightness).abs() < ROUNDING,
                            "{identity:?}, bytes {b16000} and {b16001}: {back:?}"
                        );
                        assert!(
                            back.chroma < chroma + ROUNDING,
                            "{identity:?}, bytes {b16000} and {b16001}: {back:?}"
                        );
                    }
                }
            }
        }
        // Both branches of the dark background were reached, and some
        // identity colours, on the edge of sRGB, needed fitting.
        assert!(lifted > 0 && deep > 0);
        assert!(fitted > 0);
    }

    /// An identity colour below lightness 0.56 is a dark creature's, and
    /// one at 0.56 is not.
    #[test]
    fn the_lifted_card_starts_below_lightness_0_56() {
        let light_background = oklch(rgb(248, 221, 221));
        let below = f64::from_bits(DARK_CREATURE_LIGHTNESS.to_bits() - 1);
        for (lightness, expected) in [
            (DARK_CREATURE_LIGHTNESS, DEEP_TILE_LIGHTNESS),
            (below, LIFTED_TILE_LIGHTNESS),
            (0.3, 0.58),
        ] {
            let identity = Oklch {
                lightness,
                chroma: 0.1,
                hue: 1.0,
            };
            let dark = dark_background_oklch(identity, light_background);
            assert!(
                (dark.lightness - expected).abs() < 1e-12,
                "lightness {lightness}: {dark:?}"
            );
        }

        // The greys on either side: rgb(116, 116, 116) is L 0.5590, a dark
        // creature, whose card is the grey at L 0.66 whatever the bytes;
        // rgb(117, 117, 117) is L 0.5624, whose deep tint follows the bytes.
        assert!(oklch(rgb(116, 116, 116)).lightness < DARK_CREATURE_LIGHTNESS);
        assert!(oklch(rgb(117, 117, 117)).lightness > DARK_CREATURE_LIGHTNESS);
        for (b16000, b16001) in [OWN, OPPOSITE, MATCHING] {
            assert_eq!(
                dark_background(rgb(116, 116, 116), b16000, b16001),
                rgb(146, 146, 146)
            );
        }
        check(
            rgb(117, 117, 117),
            rgb(164, 164, 164),
            [rgb(58, 29, 30), rgb(1, 45, 46), rgb(23, 44, 24)],
        );
    }

    /// A colour outside sRGB keeps its lightness and hue, and its chroma is
    /// cut to the last value the bisection found inside: two more final
    /// bisection intervals of chroma lie outside.
    #[test]
    fn a_colour_outside_srgb_loses_only_chroma() {
        for colour in [
            Oklch {
                lightness: 0.5,
                chroma: 0.4,
                hue: -1.67,
            },
            Oklch {
                lightness: 0.82,
                chroma: 0.3,
                hue: 2.0,
            },
            Oklch {
                lightness: 0.27,
                chroma: 0.2,
                hue: 0.5,
            },
        ] {
            assert!(!fits(colour), "{colour:?}");
            let fitted = in_srgb(colour);
            assert_eq!(fitted.lightness, colour.lightness);
            assert_eq!(fitted.hue, colour.hue);
            assert!(fits(fitted), "{colour:?}");
            let interval = colour.chroma / 4_294_967_296.0;
            assert!(
                !fits(Oklch {
                    chroma: fitted.chroma + 2.0 * interval,
                    ..colour
                }),
                "{colour:?}"
            );
        }
        // A colour inside sRGB comes back as it was.
        let inside = Oklch {
            lightness: 0.6,
            chroma: 0.05,
            hue: 1.0,
        };
        assert_eq!(in_srgb(inside), inside);
        // rgb(255, 153, 136), L 0.7847 and C 0.1257, is inside the dark
        // identity bounds already, on the edge of sRGB. The published
        // matrices are given to 10 digits, so converting it to OKLab and
        // back puts its red channel 2e-8 above 1: it is fitted, and comes
        // back as itself.
        let edge = rgb(255, 153, 136);
        assert_ne!(
            in_srgb(dark_identity_oklch(oklch(edge))),
            dark_identity_oklch(oklch(edge))
        );
        assert_eq!(dark_identity(edge), edge);
    }

    /// Every 8-bit channel survives the trip to linear light and back.
    #[test]
    fn channels_survive_linear_light() {
        for channel in 0..=255_u8 {
            assert_eq!(encode(srgb_to_linear(channel)), channel);
        }
    }

    /// The smallest input each root sees reaches its root well within
    /// [`NEWTON_STEPS`], so further steps change nothing, and the roots
    /// agree with the standard library's to within a few units in the last
    /// place.
    #[test]
    // The standard library's roots and powers are an independent oracle
    // here, never used to compute a colour.
    #[allow(clippy::disallowed_methods)]
    fn roots_converge_within_the_fixed_steps() {
        // The smallest cone response of an 8-bit colour: one channel one
        // step above 0, times the smallest matrix entry.
        let smallest_cone = srgb_to_linear(1) * 0.0514459929;
        let mut inputs = vec![
            (smallest_cone, 3),
            // The smallest linear light encoded through the power.
            (f64::from_bits(0.0031308_f64.to_bits() + 1), 3),
            // The smallest sRGB value decoded through the power.
            (
                (f64::from_bits(0.04045_f64.to_bits() + 1) + 0.055) / 1.055,
                5,
            ),
        ];
        for index in 1..=1_000 {
            let x = f64::from(index) / 1_000.0;
            inputs.extend([(x, 3), (x, 5)]);
        }
        for (x, n) in inputs {
            let y = root(x, n);
            assert_eq!(y, root_after(x, n, 4 * NEWTON_STEPS), "root {n} of {x}");
            let expected = if n == 3 { x.cbrt() } else { x.powf(0.2) };
            assert!(
                (y - expected).abs() <= 4.0 * f64::EPSILON * expected,
                "root {n} of {x}: {y} against {expected}"
            );
        }
        assert_eq!(root(0.0, 3), 0.0);
        assert_eq!(root(-1.0, 3), 0.0);
    }
}
