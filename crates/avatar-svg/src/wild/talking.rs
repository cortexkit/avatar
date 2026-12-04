//! The mouth a wild face draws while it talks: three openings beyond the
//! resting mouth, for a 3D creature that speaks. The 2D drawing never shows
//! them, so the browser lab does not mirror this file.

use crate::{Primitive, StrokeCap, StrokeJoin};

use super::{body::BodyParams, face::mouth_frame, face::MouthKind, render};

/// How many talking openings a face has beyond its resting mouth. Opening
/// 0 is the mouth the mood draws; openings 1 to `TALK_STEPS` are
/// [`talking_mouth`]'s steps, each more open than the one before.
pub const TALK_STEPS: u8 = 3;

/// The widest a talking mouth reaches either side of the face axis, in eye
/// radii before the creature's mouth scale. The placement search tested
/// 0.8 radii; the gap keeps the rounded drawing coordinates inside it.
const TALK_HALF_MAX: f64 = 0.76;

/// The mouth of `kind` opened for talking step `step` (1 to [`TALK_STEPS`];
/// 0 draws as 1 and anything above as the last), in the frame [`mouth`]
/// draws in, so the caller applies the same scale and mask to it.
///
/// A round o mouth stays round and grows wider and deeper. Every other
/// form, open or closed, becomes the open mouth [`MouthKind::OpenHappy`]
/// draws: a dark shape with a straight upper edge, a rounded lower edge and
/// a tongue. It starts from the form's own half-width (at most 0.76 eye
/// radii) and opening (a closed form has none) and opens further at each
/// step, at least as wide and strictly deeper, so each step covers more of
/// the face than the one before.
///
/// The upper edge, and the top of a round o, lie 0.05 eye radii above the
/// line every resting mouth is drawn about, so speaking never moves the
/// mouth away from where it rests. Every point of the shape lies within
/// 0.76 eye radii of `cx` and at most 1.19 eye radii below that line, inside
/// the region the face placement search tested for the mouth.
pub fn talking_mouth(
    kind: MouthKind,
    bp: &BodyParams,
    cx: f64,
    cy: f64,
    step: u8,
    accent: &str,
) -> Vec<Primitive> {
    let (r, my) = mouth_frame(bp, cy);
    let a = f64::from(step.clamp(1, TALK_STEPS)) / f64::from(TALK_STEPS);
    let lerp = |from: f64, to: f64| from + (to - from) * a;
    let top = my - r * 0.05;
    // The resting form's half-width, and how far below `top` its open shape
    // reaches; of the forms that become the open shape, only the open happy
    // mouth is open at rest.
    let (own_half, own_depth): (f64, f64) = match kind {
        MouthKind::OMouth => {
            let (rx, ry) = (r * lerp(0.3, 0.48), r * lerp(0.38, 0.62));
            return vec![render::filled(
                render::ellipse(cx, top + ry, rx, ry),
                "#4a2f33",
                1.0,
                Some(render::stroke(
                    accent,
                    1.8,
                    StrokeCap::Butt,
                    StrokeJoin::Miter,
                )),
                "wild-mouth-talk-o",
            )];
        }
        MouthKind::Arc => (0.5, 0.0),
        MouthKind::CatW => (0.8, 0.0),
        MouthKind::OpenHappy => (0.7, 0.55),
        MouthKind::Snaggle => (0.72, 0.0),
        MouthKind::Flat => (0.55, 0.0),
        MouthKind::Fangs => (0.6, 0.0),
        MouthKind::DownArc => (0.55, 0.0),
    };
    let own_half = own_half.min(TALK_HALF_MAX);
    let half = r * lerp(own_half, own_half.max(0.7));
    let depth = r * lerp(own_depth, 1.0);
    // The tongue keeps the open happy mouth's proportions: half as wide as
    // the mouth, its upper edge two thirds of the way down, and its lowest
    // point just above the mouth's own.
    let (start, end) = ((cx - half, top), (cx + half, top));
    let tongue_top = top + depth * (2.0 / 3.0);
    let (tongue_start, tongue_end) = ((cx - half * 0.5, tongue_top), (cx + half * 0.5, tongue_top));
    vec![
        render::filled(
            render::path(
                vec![
                    render::move_to(start.0, start.1),
                    render::quadratic_to(start, (cx, top + depth * 2.0), end),
                ],
                true,
            ),
            "#4a2f33",
            1.0,
            Some(render::stroke(
                accent,
                2.0,
                StrokeCap::Butt,
                StrokeJoin::Miter,
            )),
            "wild-mouth-talk",
        ),
        render::filled(
            render::path(
                vec![
                    render::move_to(tongue_start.0, tongue_start.1),
                    render::quadratic_to(tongue_start, (cx, top + depth * 1.2), tongue_end),
                ],
                true,
            ),
            "#e88a93",
            1.0,
            None,
            "wild-mouth-tongue",
        ),
    ]
}
