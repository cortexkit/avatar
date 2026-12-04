//! The pixel finish's colours: a flat colour for each direction a face
//! faced at rest, the front's given and the others stepped along a colour
//! ramp from the material's surface colour, and the outline colour its
//! step lines take.
//!
//! The steps are a port of `rampShade` in the Pixel critters 3D prototype
//! (`voxels.js`), with its constants, and of the colour conversions it
//! calls there (`hexToOklch` and `oklch`). Where the prototype calls a
//! maths library (cube roots, powers, the arctangent, sine and cosine),
//! this uses Newton's method on `+ − × ÷` and comparisons, and the
//! portable [`avatar_svg::wild::math`], so every platform gives the same
//! bytes.

use std::f64::consts::PI;

use avatar_small_robots::Rgb;
use avatar_svg::wild::math;

use crate::mesh::Direction;

/// The width of the pixel finish's step lines, in voxels. Each face that
/// meets a step edge draws a line this wide along it, on its own side.
pub const STEP_LINE: f64 = 0.125;

/// How many steps of the colour ramp each direction's colour lies from the
/// surface colour, in the order of [`Direction::ALL`]: lighter for a
/// positive count, darker for a negative one. The top is half a step
/// lighter, the right side a full step darker, the left side 0.6 of a
/// step, the back 1.3 and the underside 1.8, as a solid lit from the upper
/// left and front. The front takes the material's own front colour, so its
/// count is 0.
pub const DIRECTION_STEPS: [f64; 6] = [0.0, 0.5, -1.0, -0.6, -1.3, -1.8];

/// How far above the outline colour's OKLab lightness the darkest stepped
/// colour stays, so the outline still shows against the sides and back of
/// a dark creature.
pub const FLOOR_ABOVE_OUTLINE: f64 = 0.1;

/// A material's flat colours under the pixel finish: one for each
/// direction a face faced at rest, and the outline colour of its step
/// lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DirectionColours {
    /// Each direction's sRGB colour, in the order of [`Direction::ALL`].
    pub colours: [Rgb; 6],
    /// The sRGB colour of the step lines: the creature's outline colour.
    pub outline: Rgb,
}

impl DirectionColours {
    /// The colours of a material whose front faces show `front` and whose
    /// other faces show `surface`: the front is `front` exactly, and each
    /// other direction is `surface` moved by its [`DIRECTION_STEPS`] count
    /// along the colour ramp (in OKLCH, a step down loses 0.12 of
    /// lightness, gains chroma and turns toward violet; a step up gains
    /// 0.08, loses chroma and turns toward yellow), never darker than
    /// [`FLOOR_ABOVE_OUTLINE`] above `outline`'s lightness. The step lines
    /// take `outline`.
    pub fn stepped(front: Rgb, surface: Rgb, outline: Rgb) -> Self {
        let floor = oklch(outline)[0] + FLOOR_ABOVE_OUTLINE;
        let mut colours = DIRECTION_STEPS.map(|steps| ramp_step(surface, steps, floor));
        colours[Direction::Front.index()] = front;
        Self { colours, outline }
    }

    /// The colour of faces that faced `direction` at rest.
    pub fn colour(&self, direction: Direction) -> Rgb {
        self.colours[direction.index()]
    }
}

/// `colour` moved `steps` steps lighter (positive) or darker (negative)
/// along the colour ramp, a fraction of a step as a fraction of each
/// change. In OKLCH, a step down loses 0.12 of lightness, scales chroma by
/// 1.06 and adds 0.012 (the addition in full from one step on), and turns
/// the hue 12 degrees toward violet (290 degrees); a step up gains 0.08 of
/// lightness (to at most 0.965), scales chroma by 0.86 and turns the hue
/// 10 degrees toward yellow (100 degrees). A darker step never takes the
/// lightness below `floor`, or below the colour's own lightness when that
/// is lower still. Zero steps give `colour` back exactly. This is the
/// prototype's `rampShade`.
fn ramp_step(colour: Rgb, steps: f64, floor: f64) -> Rgb {
    if steps == 0.0 {
        return colour;
    }
    let [l, c, h] = oklch(colour);
    if steps < 0.0 {
        let k = -steps;
        from_oklch(
            floor.min(l).max(l - 0.12 * k),
            c * (1.0 + 0.06 * k) + 0.012 * k.min(1.0),
            towards(h, 290.0, 12.0 * k),
        )
    } else {
        from_oklch(
            (l + 0.08 * steps).min(0.965),
            c * (1.0 - 0.14 * steps),
            towards(h, 100.0, 10.0 * steps),
        )
    }
}

/// Hue `h` in degrees moved toward `target` the shorter way round, by at
/// most `amount` degrees, in `[0, 360)`.
fn towards(h: f64, target: f64, amount: f64) -> f64 {
    let d = ((target - h + 540.0) % 360.0) - 180.0;
    let turn = if d > 0.0 {
        d.min(amount)
    } else if d < 0.0 {
        -(-d).min(amount)
    } else {
        0.0
    };
    (h + turn + 360.0) % 360.0
}

/// An sRGB colour's OKLCH lightness, chroma and hue in degrees.
fn oklch(colour: Rgb) -> [f64; 3] {
    let [r, g, b] = [colour.r, colour.g, colour.b].map(|v| srgb_to_linear(f64::from(v) / 255.0));
    let l = cube_root(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    let m = cube_root(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    let s = cube_root(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    let lightness = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let b = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    let hue = (math::atan2(b, a) * 180.0 / PI + 360.0) % 360.0;
    [lightness, (a * a + b * b).sqrt(), hue]
}

/// The sRGB colour of an OKLCH lightness, chroma and hue in degrees, with
/// lightness held to `[0, 1]`. A colour outside sRGB keeps its lightness
/// and hue and loses chroma until it fits, found by halving the interval
/// 22 times.
fn from_oklch(lightness: f64, chroma: f64, hue: f64) -> Rgb {
    let l = lightness.clamp(0.0, 1.0);
    let c = chroma.max(0.0);
    let angle = hue * PI / 180.0;
    let (cos, sin) = (math::cos(angle), math::sin(angle));
    let fits = |v: [f64; 3]| v.iter().all(|x| *x >= -1e-5 && *x <= 1.0 + 1e-5);
    let mut rgb = oklab_to_linear(l, c * cos, c * sin);
    if !fits(rgb) {
        let (mut lo, mut hi) = (0.0, c);
        for _ in 0..22 {
            let mid = (lo + hi) / 2.0;
            if fits(oklab_to_linear(l, mid * cos, mid * sin)) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        rgb = oklab_to_linear(l, lo * cos, lo * sin);
    }
    let [r, g, b] = rgb.map(|v| (linear_to_srgb(v) * 255.0).round().clamp(0.0, 255.0) as u8);
    Rgb { r, g, b }
}

/// Linear-light red, green and blue of an OKLab colour.
fn oklab_to_linear(lightness: f64, a: f64, b: f64) -> [f64; 3] {
    let l = lightness + 0.3963377774 * a + 0.2158037573 * b;
    let m = lightness - 0.1055613458 * a - 0.0638541728 * b;
    let s = lightness - 0.0894841775 * a - 1.2914855480 * b;
    let (l3, m3, s3) = (l * l * l, m * m * m, s * s * s);
    [
        4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3,
        -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3,
        -0.0041960863 * l3 - 0.7034186147 * m3 + 1.7076147010 * s3,
    ]
}

/// A colour channel's sRGB value, 0 to 1, as linear light.
fn srgb_to_linear(s: f64) -> f64 {
    if s <= 0.04045 {
        s / 12.92
    } else {
        // x^2.4 = x² · (x^(1/5))².
        let x = (s + 0.055) / 1.055;
        let r = root(x, 5);
        x * x * r * r
    }
}

/// Linear light as a colour channel's sRGB value, 0 to 1; light outside
/// `[0, 1]` is held to it first.
fn linear_to_srgb(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.0031308 {
        12.92 * v
    } else {
        // v^(1/2.4) = (v^(1/12))⁵, and v^(1/12) = √√∛v.
        let r = root(v, 3).sqrt().sqrt();
        1.055 * r * r * r * r * r - 0.055
    }
}

/// The cube root of `x`, 0 for `x` of 0 or below.
fn cube_root(x: f64) -> f64 {
    if x > 0.0 {
        root(x, 3)
    } else {
        0.0
    }
}

/// The `n`th root of a positive `x`, by Newton's method from above, where
/// it falls monotonically to the root: from 1, or from `x` when that is
/// larger, since the root of a number above 1 lies below it.
fn root(x: f64, n: u32) -> f64 {
    let mut y: f64 = x.max(1.0);
    for _ in 0..200 {
        let mut p = 1.0;
        for _ in 0..n - 1 {
            p *= y;
        }
        let next = ((f64::from(n) - 1.0) * y + x / p) / f64::from(n);
        if next >= y {
            break;
        }
        y = next;
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Rgb {
        let byte = |i: usize| u8::from_str_radix(&text[i..i + 2], 16).expect("hex digits");
        Rgb {
            r: byte(1),
            g: byte(3),
            b: byte(5),
        }
    }

    /// The colours the prototype's `rampShade` gives for each surface and
    /// outline at each direction's step count, with the floor 0.1 above
    /// the outline's lightness, as Node printed them from `voxels.js`: top,
    /// right, left, back and underside.
    const LEAD: [(&str, &str, [&str; 5]); 8] = [
        (
            "#5aa05a",
            "#1e3320",
            ["#73aa63", "#007e49", "#268d4c", "#007248", "#005e43"],
        ),
        (
            "#3a2b4a",
            "#1e1424",
            ["#463552", "#332852", "#35284e", "#312953", "#312954"],
        ),
        (
            "#f0e0c8",
            "#4a3a2a",
            ["#fbeed7", "#d3b69a", "#dec7ac", "#c8aa8f", "#b8967e"],
        ),
        (
            "#ff2020",
            "#3a0a10",
            ["#ff5432", "#c2003d", "#dc0035", "#af003f", "#91003e"],
        ),
        (
            "#2050e0",
            "#101838",
            ["#0d65e5", "#3400ba", "#2f27cf", "#32009f", "#36008b"],
        ),
        (
            "#000000",
            "#000000",
            ["#000000", "#000000", "#000000", "#000000", "#000000"],
        ),
        (
            "#808080",
            "#202020",
            ["#8c8c8c", "#615d56", "#6d6b67", "#58534c", "#48423d"],
        ),
        (
            "#ffffff",
            "#303030",
            ["#f3f3f3", "#dcd7cf", "#e9e7e2", "#d1cbc3", "#beb7b1"],
        ),
    ];

    /// Every stepped direction is the listed colour for it, byte for byte;
    /// the front is the front colour given, whatever the surface.
    #[test]
    fn the_steps_give_the_prototypes_colours() {
        let front = hex("#123456");
        for (surface, outline, want) in LEAD {
            let set = DirectionColours::stepped(front, hex(surface), hex(outline));
            assert_eq!(set.colour(Direction::Front), front);
            assert_eq!(set.outline, hex(outline));
            let got = [
                Direction::Top,
                Direction::Right,
                Direction::Left,
                Direction::Back,
                Direction::Underside,
            ]
            .map(|d| set.colour(d));
            assert_eq!(got, want.map(hex), "surface {surface}, outline {outline}");
        }
    }

    /// The sides step from the surface colour alone: two materials with
    /// one surface and different fronts differ only on the front.
    #[test]
    fn only_the_front_follows_the_front_colour() {
        let (surface, outline) = (hex("#5aa05a"), hex("#1e3320"));
        let a = DirectionColours::stepped(hex("#ffffff"), surface, outline);
        let b = DirectionColours::stepped(hex("#5aa05a"), surface, outline);
        for d in Direction::ALL {
            assert_eq!(a.colour(d) == b.colour(d), d != Direction::Front, "{d:?}");
        }
    }

    /// On a dark creature the darkest sides stop at the floor above the
    /// outline: their lightness stays at least the floor, give or take the
    /// rounding to bytes, while unfloored they would fall below it.
    #[test]
    fn darker_steps_stop_above_the_outline() {
        let (surface, outline) = (hex("#3a2b4a"), hex("#1e1424"));
        let floor = oklch(outline)[0] + FLOOR_ABOVE_OUTLINE;
        assert!(oklch(surface)[0] - 0.12 * 1.8 < floor - 0.05);
        let set = DirectionColours::stepped(surface, surface, outline);
        for d in [Direction::Back, Direction::Underside, Direction::Right] {
            let l = oklch(set.colour(d))[0];
            assert!(l > floor - 0.01, "{d:?}: {l} under the floor {floor}");
        }
    }

    #[test]
    fn the_roots_and_transfer_functions_are_close_to_the_standard_ones() {
        for x in [1e-9, 0.003, 0.25, 0.5, 0.999, 1.0, 1.0000000000000002, 8.0] {
            let r = cube_root(x);
            assert!((r * r * r - x).abs() <= 4e-16 * x.max(1.0), "{x}: {r}");
        }
        assert_eq!(cube_root(0.0), 0.0);
        assert!((srgb_to_linear(0.5) - 0.214_041_140_5).abs() < 1e-9);
        assert!((linear_to_srgb(0.214_041_140_5) - 0.5).abs() < 1e-9);
        assert!((linear_to_srgb(1.0) - 1.0).abs() < 1e-12);
        for v in 0..=255_u8 {
            let c = Rgb { r: v, g: v, b: v };
            let [l, _, _] = oklch(c);
            assert!((0.0..=1.0 + 1e-9).contains(&l), "{v}: {l}");
        }
        assert_eq!(towards(350.0, 100.0, 30.0), 20.0);
        assert_eq!(towards(95.0, 100.0, 30.0), 100.0);
        assert_eq!(towards(300.0, 290.0, 12.0), 290.0);
    }
}
