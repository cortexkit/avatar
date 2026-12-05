//! Procedural palette recipes instead of lookup tables.
//!
//! Each recipe maps a seat's base hue to a full color set (body, outline,
//! belly, part accent, blush). The palette region selects the recipe and hue.

/// Resolved colors for one creature.
#[derive(Clone, Debug)]
pub struct Colors {
    pub body: String,
    pub outline: String,
    pub belly: String,
    pub part: String,
    pub blush: String,
    /// LINE ink: mouth strokes, brows, closed-eye arcs. Flips light on dark
    /// bodies so line-work keeps contrast.
    pub ink: String,
    /// Pupil fill — always dark. Pupils are not line-work: a light "pupil"
    /// on a dark body reads as a blank ghost orb.
    pub pupil: String,
    /// Light sclera backing drawn behind pupils on dark bodies only; None
    /// on light bodies where the body itself is the backdrop.
    pub sclera: Option<String>,
    pub name: &'static str,
}

fn hsl(h: f64, s: f64, l: f64) -> String {
    format!("hsl({:.0} {:.0}% {:.0}%)", h.rem_euclid(360.0), s, l)
}

/// Voronoi mottle fills (light, dark) keyed to the recipe: same-hue shade
/// steps of the body color, translucent so the body tone stays dominant.
/// A fixed black/white overlay read as cracked glass — mottle must
/// belong to the creature's own palette.
pub fn mottle(recipe: usize, h: f64) -> (String, String) {
    let a = |hh: f64, s: f64, l: f64, alpha: f64| {
        format!("hsl({:.0} {s:.0}% {l:.0}% / {alpha})", hh.rem_euclid(360.0))
    };
    match recipe {
        0 => (a(h, 70.0, 90.0, 0.55), a(h + 10.0, 55.0, 68.0, 0.35)),
        1 => (a(h, 66.0, 90.0, 0.55), a(h + 12.0, 52.0, 70.0, 0.35)),
        2 => (a(h, 82.0, 76.0, 0.5), a(h + 14.0, 70.0, 52.0, 0.35)),
        3 => (a(h, 42.0, 38.0, 0.5), a(h - 8.0, 40.0, 18.0, 0.45)),
        4 => (a(h, 28.0, 72.0, 0.5), a(h - 12.0, 26.0, 50.0, 0.35)),
        _ => (a(h, 30.0, 94.0, 0.55), a(h + 8.0, 26.0, 76.0, 0.35)),
    }
}

/// Belly-patch fill: OPAQUE by design — the translucent bellies let the
/// voronoi mottle bleed through, and an opaque belly is immune to whatever
/// pattern lives on the hide. `variant` is genome-driven:
/// 0 = classic near-white, 1 = lighter same-hue tone, 2 = warm cream,
/// 3 = soft accent tint. The dark recipe keeps its luminous register.
pub fn belly_fill(recipe: usize, h: f64, variant: u8) -> String {
    // Every variant stays anchored to the creature's own hue. A fixed warm
    // hue read as a foreign patch on cool bodies — a near-white cream blob
    // on a green creature looks like a hole punched in it — so
    // "warm" is now a bounded shift of the body hue rather than a constant.
    let warm = h + warm_shift(h);
    if recipe == 3 {
        return match variant % 4 {
            0 => hsl(h + 6.0, 45.0, 48.0),
            1 => hsl(h, 40.0, 38.0),
            2 => hsl(warm, 30.0, 55.0),
            _ => hsl(h + 24.0, 42.0, 50.0),
        };
    }
    let (s, l): (f64, f64) = match recipe {
        0 => (66.0, 82.0),
        1 => (62.0, 83.0),
        2 => (78.0, 64.0),
        4 => (24.0, 62.0),
        _ => (28.0, 88.0),
    };
    // Lightness is a LIFT of the body tone, never an absolute near-white.
    // A fixed 93% lightness is a gentle highlight on a pale body and a stark
    // hole on a mid-tone one (seed 5033: white patch on mid-green read as a
    // puncture). Relative lift keeps the belly reading as the creature's own
    // underside at every body value.
    // Saturation stays near the body's too. Lightness alone was not enough:
    // a strongly desaturated patch reads as grey-white however modest its
    // lift, which is the other half of why a belly can look like a hole
    // rather than an underside.
    match variant % 4 {
        0 => hsl(h, s * 0.66, (l + 13.0).min(94.0)),
        1 => hsl(h, s * 0.82, (l + 9.0).min(94.0)),
        2 => hsl(warm, s * 0.6, (l + 11.0).min(94.0)),
        _ => hsl(h + 28.0, s * 0.62, (l + 8.0).min(92.0)),
    }
}

/// Bounded hue nudge toward warm (45 deg), along the shorter arc and capped
/// at 30 deg. Warmth becomes a family resemblance instead of a jump to a
/// hue the creature does not otherwise wear.
fn warm_shift(h: f64) -> f64 {
    let delta = (45.0 - h.rem_euclid(360.0) + 540.0).rem_euclid(360.0) - 180.0;
    delta.clamp(-30.0, 30.0)
}

/// Tone variant of the body color: same hue, one shade step lighter
/// (`dir` > 0) or darker (`dir` < 0). Extremity layer-color experiment B:
/// variation without leaving the creature's own color.
pub fn tone(recipe: usize, h: f64, dir: i32) -> String {
    let (s, l) = match recipe {
        0 => (66.0, 82.0),
        1 => (62.0, 83.0),
        2 => (78.0, 64.0),
        3 => (38.0, 26.0),
        4 => (24.0, 62.0),
        _ => (28.0, 88.0),
    };
    let dl: f64 = if dir > 0 { 9.0 } else { -11.0 };
    hsl(
        h,
        (s - dl.abs() * 0.3).max(12.0),
        (l + dl).clamp(10.0, 94.0),
    )
}

/// Wild's colours in the TOG scheme for one creature: the colours of the
/// recipe nearest the TOG body at the TOG hue, with the body and the part
/// accent taken from the palette table entry and the cheeks made from the
/// body. See [`super::tog`].
pub fn resolve_tog(tog: &super::tog::TogColour) -> Colors {
    use super::tog::{cheek, CHEEK_ALPHA};
    let hex = |c: crate::Rgb| format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b);
    let [h, s, l] = cheek(tog.hue, tog.saturation, tog.lightness);
    Colors {
        body: hex(tog.body),
        part: hex(tog.part),
        blush: format!("hsl({h:.0} {s:.0}% {l:.0}% / {CHEEK_ALPHA})"),
        ..resolve(usize::from(tog.recipe), tog.hue)
    }
}

/// The turns, in degrees, from the identity hue that a matching background
/// can sit at, in the order byte 16,000 picks them.
const MATCHING_TURNS: [f64; 5] = [120.0, 150.0, 180.0, 210.0, 240.0];

/// The colour an app draws behind a creature: a light tint, at 65%
/// saturation and 92% lightness, whose hue follows `identity`, the colour
/// that identifies the creature (`avatar::identity_colour`).
///
/// Let H be the hue [`super::tog::rgb_to_hsl`] gives for `identity`,
/// unrounded; a grey's is 0. Byte 16,001 of the genome, modulo 3, picks the
/// background's hue:
///
/// - 0, its own colour: H;
/// - 1, the opposite colour: H + 180 degrees;
/// - 2, a matching colour: H turned by 120, 150, 180, 210 or 240 degrees,
///   which byte 16,000 modulo 5 picks in that order.
///
/// Byte 16,000 plays no part in the other two choices. The colour is built
/// the way every colour here is: the CSS `hsl()` string, with the hue
/// brought into 0 to 360 and printed to whole degrees, converted to 8-bit
/// RGB by [`super::render::css_rgb`].
pub fn background(identity: crate::Rgb, b16000: u8, b16001: u8) -> crate::Rgb {
    let [hue, _, _] = super::tog::rgb_to_hsl(identity);
    let hue = match b16001 % 3 {
        0 => hue,
        1 => hue + 180.0,
        _ => hue + MATCHING_TURNS[usize::from(b16000 % 5)],
    };
    super::render::css_rgb(&hsl(hue, 65.0, 92.0))
}

// The identity and background colours for a dark page, made from the light
// ones in OKLCH. They live beside the OKLab arithmetic they are worked in;
// each one's documentation states its rule.
pub use super::oklab::{dark_background, dark_identity};

/// recipe index x base hue -> colors.
pub fn resolve(recipe: usize, h: f64) -> Colors {
    match recipe {
        // Pastel analogous: soft body, +28deg part accent, gentle outline.
        0 => Colors {
            name: "pastel analogous",
            body: hsl(h, 66.0, 82.0),
            outline: hsl(h, 42.0, 38.0),
            belly: "rgba(255,255,255,0.45)".into(),
            part: hsl(h + 28.0, 55.0, 62.0),
            blush: hsl(h + 8.0, 75.0, 72.0),
            ink: "#241f26".into(),
            pupil: "#241f26".into(),
            sclera: None,
        },
        // Pastel + complementary accent: parts pop against the body.
        1 => Colors {
            name: "pastel complement",
            body: hsl(h, 62.0, 83.0),
            outline: hsl(h, 40.0, 36.0),
            belly: "rgba(255,255,255,0.45)".into(),
            part: hsl(h + 180.0, 52.0, 58.0),
            blush: hsl(h + 170.0, 60.0, 74.0),
            ink: "#241f26".into(),
            pupil: "#241f26".into(),
            sclera: None,
        },
        // Toy-saturated: candy chroma, white belly, darker same-hue outline.
        2 => Colors {
            name: "toy saturated",
            body: hsl(h, 78.0, 64.0),
            outline: hsl(h, 62.0, 30.0),
            belly: "rgba(255,255,255,0.6)".into(),
            part: hsl(h + 40.0, 80.0, 55.0),
            blush: hsl(h - 12.0, 85.0, 70.0),
            ink: "#241f26".into(),
            pupil: "#241f26".into(),
            sclera: None,
        },
        // Dark gravitas band: deep body, luminous belly, ink flips light.
        3 => Colors {
            name: "dark gravitas",
            body: hsl(h, 38.0, 26.0),
            outline: hsl(h, 30.0, 14.0),
            belly: format!("hsl({:.0} 45% 42% / 0.55)", (h + 6.0).rem_euclid(360.0)),
            part: hsl(h + 24.0, 45.0, 44.0),
            blush: format!("hsl({:.0} 60% 55% / 0.4)", (h + 14.0).rem_euclid(360.0)),
            ink: "#f4eee6".into(),
            pupil: hsl(h, 32.0, 12.0),
            sclera: Some("#f6f1e9".into()),
        },
        // Muted earthy: desaturated ugly-cute swamp band.
        4 => Colors {
            name: "muted earthy",
            body: hsl(h, 24.0, 62.0),
            outline: hsl(h, 26.0, 30.0),
            belly: "rgba(250,246,235,0.5)".into(),
            part: hsl(h - 26.0, 30.0, 48.0),
            blush: hsl(h + 20.0, 35.0, 58.0),
            ink: "#2b2622".into(),
            pupil: "#2b2622".into(),
            sclera: None,
        },
        // Cream body + colorful parts: identity moves to the accents.
        _ => Colors {
            name: "cream + accents",
            body: hsl(h, 28.0, 88.0),
            outline: hsl(h, 24.0, 42.0),
            belly: "rgba(255,255,255,0.55)".into(),
            part: hsl(h + 140.0, 62.0, 55.0),
            blush: hsl(h + 150.0, 70.0, 74.0),
            ink: "#241f26".into(),
            pupil: "#241f26".into(),
            sclera: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::background;
    use crate::Rgb;

    fn rgb(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }

    /// Byte 16,001 values that pick each choice, modulo 3, including values
    /// of 128 and above.
    const OWN: [u8; 4] = [0, 129, 252, 255];
    const OPPOSITE: [u8; 3] = [1, 130, 253];
    const MATCHING: [u8; 4] = [2, 128, 200, 254];

    /// Byte 16,000 values that pick turn `index` (0 to 4), modulo 5,
    /// including values of 128 and above.
    fn turn_bytes(index: u8) -> [u8; 3] {
        [index, 130 + index, 250 + index]
    }

    /// Checks every choice for one identity colour against hand-computed
    /// RGBs: `own`, `opposite`, then `matching`, one per turn of 120, 150,
    /// 180, 210 and 240 degrees.
    fn check(identity: Rgb, own: Rgb, opposite: Rgb, matching: [Rgb; 5]) {
        for b16001 in OWN {
            // Byte 16,000 plays no part in this choice.
            for b16000 in [0, 3, 128, 255] {
                assert_eq!(
                    background(identity, b16000, b16001),
                    own,
                    "{identity:?} own, bytes {b16000} and {b16001}"
                );
            }
        }
        for b16001 in OPPOSITE {
            for b16000 in [0, 3, 128, 255] {
                assert_eq!(
                    background(identity, b16000, b16001),
                    opposite,
                    "{identity:?} opposite, bytes {b16000} and {b16001}"
                );
            }
        }
        for (index, expected) in (0_u8..).zip(matching) {
            for b16001 in MATCHING {
                for b16000 in turn_bytes(index) {
                    assert_eq!(
                        background(identity, b16000, b16001),
                        expected,
                        "{identity:?} matching turn {index}, bytes {b16000} and {b16001}"
                    );
                }
            }
        }
    }

    // At 65% saturation and 92% lightness the CSS conversion gives a chroma
    // of (1 - |2 * 0.92 - 1|) * 0.65 = 0.104. The largest channel is
    // 0.92 + 0.052 = 0.972 of 255, 247.86, so 248; the smallest is 0.868 of
    // 255, 221.34, so 221. The middle channel is 221.34 plus
    // 255 * 0.104 * (1 - |(h / 60) mod 2 - 1|) at whole-degree hue h.

    /// A grey has hue 0, so own is hue 0, opposite is 180, and the turns
    /// give 120, 150, 180, 210 and 240. At a multiple of 60 the middle
    /// channel is the smallest (221) or the largest (248); at 150 and 210 it
    /// is 221.34 + 13.26 = 234.6, so 235.
    #[test]
    fn a_grey_takes_hue_0() {
        check(
            rgb(128, 128, 128),
            rgb(248, 221, 221),
            rgb(221, 248, 248),
            [
                rgb(221, 248, 221),
                rgb(221, 248, 235),
                rgb(221, 248, 248),
                rgb(221, 235, 248),
                rgb(221, 221, 248),
            ],
        );
    }

    /// rgb(0, 110, 214) has blue largest, so its hue is
    /// 60 * ((0 - 110) / 214 + 4) = 209.159 degrees, unrounded. Each sum is
    /// brought into 0 to 360 before it is printed to whole degrees:
    ///
    /// - own: 209, middle (green) 221.34 + 26.52 * (1 - 0.4833) = 235.04;
    /// - opposite and the 180 turn: 389.159 is 29, middle (green)
    ///   221.34 + 26.52 * 0.4833 = 234.16;
    /// - 120: 329, middle (blue) 221.34 + 26.52 * 0.5167 = 235.04;
    /// - 150: 359, middle (blue) 221.34 + 26.52 * 0.0167 = 221.78;
    /// - 210: 419.159 is 59, middle (green) 221.34 + 26.52 * 0.9833 = 247.42;
    /// - 240: 449.159 is 89, middle (red) 221.34 + 26.52 * 0.5167 = 235.04.
    #[test]
    fn an_unrounded_hue_is_turned_then_printed_to_whole_degrees() {
        check(
            rgb(0, 110, 214),
            rgb(221, 235, 248),
            rgb(248, 234, 221),
            [
                rgb(248, 221, 235),
                rgb(248, 221, 222),
                rgb(248, 234, 221),
                rgb(248, 247, 221),
                rgb(235, 248, 221),
            ],
        );
    }

    /// rgb(255, 0, 2) has hue 360 - 60 * 2 / 255 = 359.53 degrees. Own
    /// prints as 360, the same colour as 0. Opposite is 179.53, which prints
    /// as 180, rgb(221, 248, 248); cutting it to 179 would give
    /// rgb(221, 248, 247). The turns print as 120, 150, 180, 210 and 240,
    /// like a grey's.
    #[test]
    fn a_hue_near_360_rounds_to_the_nearest_degree() {
        check(
            rgb(255, 0, 2),
            rgb(248, 221, 221),
            rgb(221, 248, 248),
            [
                rgb(221, 248, 221),
                rgb(221, 248, 235),
                rgb(221, 248, 248),
                rgb(221, 235, 248),
                rgb(221, 221, 248),
            ],
        );
    }
}
