//! The dark versions of the identity and background colours, and the OKLab
//! arithmetic they are worked in.
//!
//! The identity colour (`avatar::identity_colour`, the creature's body
//! fill) and the background colour ([`super::palette::background`]) were
//! made for light pages. On a dark page the light background glares, and a
//! dark creature's identity colour all but disappears. [`dark_identity`]
//! and [`dark_background`] give the colours to use on a dark page instead.
//! They read nothing but the light identity colour, so they agree across
//! types and versions exactly as it does.
//!
//! The dark identity colour is worked in OKLCH, the polar form of Björn
//! Ottosson's OKLab: lightness L, chroma C = √(a² + b²) and hue
//! h = atan2(b, a). Equal OKLab lightness looks equally light whatever the
//! hue, which HSL lightness does not: an HSL yellow looks far brighter than
//! an HSL blue at the same lightness. So one lightness bound gives every hue
//! the same contrast against a dark page. The dark background needs none of
//! this: it is so dark that a hue's own brightness hardly shows.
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
/// The HSB brightness of every dark background: its largest channel, as a
/// share of 255.
const DARK_BACKGROUND_BRIGHTNESS: f64 = 0.15;
/// The HSB saturation of every dark background: how far its smallest channel
/// lies below its largest, as a share of the largest.
const DARK_BACKGROUND_SATURATION: f64 = 0.38;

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
/// identity colour (`avatar::identity_colour`'s result).
///
/// It is `identity`'s hue at HSB saturation 38% and brightness 15%: a very
/// dark page with a little of the creature's own colour, equally dark behind
/// every creature. A grey has no hue, and gives the grey whose channels lie
/// halfway between the smallest and largest channel of the other
/// backgrounds. Each channel is rounded to 8 bits, half away from zero.
///
/// A stronger or lighter background was tried and looked wrong on a whole
/// page: a lighter one behind dark creatures, to set them off, reads as a
/// pale haze between the dark cards. A very dark creature therefore blends
/// in a little at its edges, and its face still shows.
///
/// The last two arguments, genome bytes 16,000 and 16,001, pick the light
/// background ([`super::palette::background`]) and do not change this one.
/// They stay because published versions of `cortexkit-avatar` pass them.
pub fn dark_background(identity: Rgb, _b16000: u8, _b16001: u8) -> Rgb {
    let [r, g, b] = [identity.r, identity.g, identity.b].map(f64::from);
    let least = r.min(g).min(b);
    let most = r.max(g).max(b);
    // Moving each channel to the same place between the new smallest and
    // largest channel keeps the hue exactly.
    let channel = |value: f64| {
        let place = if most > least {
            (value - least) / (most - least)
        } else {
            0.5
        };
        let share = DARK_BACKGROUND_BRIGHTNESS * (1.0 - DARK_BACKGROUND_SATURATION * (1.0 - place));
        (share * 255.0).round() as u8
    };
    Rgb {
        r: channel(r),
        g: channel(g),
        b: channel(b),
    }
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

/// A colour in OKLCH.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oklch {
    /// OKLab lightness L: 0 is black and 1 is white.
    pub lightness: f64,
    /// Chroma C = √(a² + b²); 0 for a grey.
    pub chroma: f64,
    /// Hue h = atan2(b, a), in radians from −π to π. A grey's is 0, and
    /// means nothing, because its chroma is 0.
    pub hue: f64,
}

/// An 8-bit sRGB colour in OKLCH. A chroma below [`GREY_CHROMA`] is a
/// grey's, and is returned as 0 with hue 0.
pub fn oklch(colour: Rgb) -> Oklch {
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
pub fn oklab(colour: Rgb) -> [f64; 3] {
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
/// Lightness must be in 0 to 1, and chroma must be nonnegative.
pub fn srgb(colour: Oklch) -> Rgb {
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

    // The dark identity colours below were worked out independently in
    // double precision with library powers, roots and trigonometry. Hues are
    // in degrees here; the code works in radians. None of these colours needs
    // its chroma cut to fit sRGB. The dark backgrounds were worked out by
    // hand: the largest channel becomes 0.15 of 255, 38.25, the smallest
    // 0.62 of that, 23.7, and one between them keeps its place.

    /// rgb(255, 0, 0) is L 0.6280, C 0.2577, h 29.2. Its dark identity
    /// colour is raised to L 0.72 and cut to C 0.13.
    #[test]
    fn pure_red() {
        let red = rgb(255, 0, 0);
        assert_eq!(dark_identity(red), rgb(235, 131, 116));
        assert_eq!(dark_background(red, 0, 0), rgb(38, 24, 24));
    }

    /// rgb(66, 41, 91), the dark recipe's body at hue 270, is L 0.3366,
    /// C 0.0885, h -54.8. Its dark identity colour is raised to L 0.72 and
    /// keeps its chroma. Its red lies halfway between its green and blue, so
    /// its dark background's does too, at 31.0.
    #[test]
    fn a_dark_purple() {
        let purple = rgb(66, 41, 91);
        assert_eq!(dark_identity(purple), rgb(178, 151, 209));
        assert_eq!(dark_background(purple, 0, 0), rgb(31, 24, 38));
    }

    /// rgb(233, 227, 216), the cream recipe's body at hue 40, is L 0.9175,
    /// C 0.0161, h 82.8. Its dark identity colour is lowered to L 0.82 and
    /// keeps its chroma. Its green lies 11/17 of the way from its blue to its
    /// red, which is 33.1 in its dark background.
    #[test]
    fn a_near_white_cream() {
        let cream = rgb(233, 227, 216);
        assert_eq!(dark_identity(cream), rgb(201, 195, 185));
        assert_eq!(dark_background(cream, 0, 0), rgb(38, 33, 24));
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

    /// A grey identity colour gives a grey dark identity colour, and the one
    /// grey background.
    #[test]
    fn greys_stay_grey() {
        for value in 0..=255_u8 {
            let grey = rgb(value, value, value);
            let colour = oklch(grey);
            assert_eq!((colour.chroma, colour.hue), (0.0, 0.0), "{grey:?}");
            let dark = dark_identity(grey);
            assert!(
                dark.r == dark.g && dark.g == dark.b,
                "{grey:?} gives {dark:?}"
            );
            assert_eq!(dark_background(grey, 0, 0), rgb(31, 31, 31), "{grey:?}");
        }
    }

    /// Whatever the identity colour, the dark background is equally dark and
    /// equally coloured, keeps the order of the channels, and does not read
    /// the two genome bytes.
    #[test]
    fn every_dark_background_is_equally_dark() {
        let values: Vec<u8> = (0..=255).step_by(15).collect();
        for &r in &values {
            for &g in &values {
                for &b in &values {
                    if r == g && g == b {
                        continue;
                    }
                    let dark = dark_background(rgb(r, g, b), 0, 0);
                    let from = [r, g, b];
                    let to = [dark.r, dark.g, dark.b];
                    for i in 0..3 {
                        if from[i] == r.max(g).max(b) {
                            assert_eq!(to[i], 38, "{from:?} gives {to:?}");
                        } else if from[i] == r.min(g).min(b) {
                            assert_eq!(to[i], 24, "{from:?} gives {to:?}");
                        } else {
                            assert!((24..=38).contains(&to[i]), "{from:?} gives {to:?}");
                        }
                    }
                    assert_eq!(dark_background(rgb(r, g, b), 200, 131), dark);
                }
            }
        }
    }

    /// For colours across the whole sRGB cube: before rounding, every dark
    /// identity colour's lightness and chroma are within the rule's bounds, and
    /// fitting it to sRGB keeps its lightness and hue and never adds
    /// chroma. The 8-bit colour, read back, is within rounding of them.
    #[test]
    fn every_dark_identity_colour_keeps_its_lightness_and_chroma_bounds() {
        // Reading back an 8-bit colour moves its lightness and chroma by
        // less than this, as half a step of each channel can.
        const ROUNDING: f64 = 0.005;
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
                }
            }
        }
        // Some identity colours, on the edge of sRGB, needed fitting.
        assert!(fitted > 0);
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
