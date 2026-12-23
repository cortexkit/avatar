//! Where a grown creature wears its face.
//!
//! The face stays where version 5 put it and as large as version 5 drew it,
//! because the eyes are what a creature is recognised by. It only gives way
//! a little where the grown outline leaves less room. On a lopsided
//! creature nothing in the face is bent: the eyes move sideways together, to
//! halfway between the two edges of the body at their height, so they stay
//! level, and the mouth moves to halfway between the edges at its own.

use super::face::{brow_curve, on_curve, BrowForm};
use super::lopsided::Lopsided;
use super::Pt;
use crate::wild::merge::Poly;
use crate::wild::mood::{brow_offsets, Brows};
use crate::wild::{shape as wild, FacePlacement};

/// The eyes must clear the outline by this many of their radii, as in the
/// face search of the earlier versions.
const CLEAR: f64 = 1.22;

/// How a version 5 face maps onto the grown body.
pub(super) struct Wanted {
    /// Version 5's face, moved to the grown body's scale and height.
    pub(super) face: FacePlacement,
    /// The grown creature's height.
    pub(super) height: f64,
    /// The creature's mouth size, across and down.
    pub(super) mouth: (f64, f64),
}

/// Whether a mouth of size `mouth` fits inside `poly` below eyes of radius
/// `r` at height `y`, centred on `x`. It tests the points the earlier
/// versions' search tests.
fn mouth_fits(poly: &Poly, x: f64, y: f64, r: f64, mouth: (f64, f64)) -> bool {
    let line = y + r * 2.71;
    let half = r * 0.8 * mouth.0;
    let deep = r * 0.62 * mouth.1;
    poly.sdf(x - half, line) < -1.0
        && poly.sdf(x + half, line) < -1.0
        && poly.sdf(x, line + deep) < -1.0
}

/// The face on the even body `outline`, near where version 5 has it, or
/// `None` when no place near there holds one.
pub(super) fn on_even_body(outline: &[Pt], wanted: &Wanted) -> Option<FacePlacement> {
    let poly = Poly::new(outline, 1);
    let old = wanted.face;
    let mut best: Option<(f64, FacePlacement)> = None;
    for step in 0..=8 {
        // 0, then a little up and a little down, further each time.
        let away = f64::from((step + 1) / 2) * if step % 2 == 0 { 1.0 } else { -1.0 };
        let y = old.eye_y + 0.015 * wanted.height * away;
        for apart in [1.0, 0.93, 1.07, 0.86] {
            let ex = old.ipd * apart;
            let depth = -poly.sdf(ex, y);
            let r = (depth / CLEAR).min(old.r).min(ex / 1.45);
            if r <= 0.0 {
                continue;
            }
            let score = r * (1.0 - 0.012 * away.abs()) * (1.0 - 0.25 * (apart - 1.0).abs());
            if best.as_ref().is_some_and(|(s, _)| score <= *s) {
                continue;
            }
            if old.mouth_fits && !mouth_fits(&poly, 0.0, y, r, wanted.mouth) {
                continue;
            }
            let half_w = old.half_w * apart;
            best = Some((
                score,
                FacePlacement {
                    fx: 0.0,
                    eye_y: y,
                    half_w,
                    ipd: ex,
                    r,
                    mouth_fits: old.mouth_fits,
                },
            ));
        }
    }
    best.map(|(_, p)| p)
}

/// The middle of the body at height `y`: half way between the two edges of
/// the stretch that holds the bent axis point `x`.
fn middle(outline: &[Pt], x: f64, y: f64) -> f64 {
    wild::extents_at(outline, y)
        .into_iter()
        .find(|&(l, r)| l <= x && x <= r)
        .map_or(x, |(l, r)| (l + r) / 2.0)
}

/// The face `even` moved onto the bent body `outline`, and how far to the
/// right of the eyes' middle the brows and the mouth sit.
///
/// The eyes go to the middle of the body as drawn. Where a limb or a horn
/// is part of the outline at their height, that middle can lie where they
/// don't fit, and they then go towards the point the bend takes the axis to.
/// Where there is still less room than on the even body, they move a little
/// up, down or together before they get smaller.
pub(super) fn on_bent_body(
    outline: &[Pt],
    even: FacePlacement,
    lopsided: &Lopsided,
) -> (FacePlacement, [f64; 2]) {
    let poly = Poly::new(outline, 1);
    let largest = even.r * lopsided.scale;
    let mut best: Option<(f64, FacePlacement)> = None;
    'search: for down in [0.0, -0.4, 0.4, -0.8, 0.8] {
        let (axis, y) = lopsided.bend_axis(even.eye_y + down * even.r);
        let wanted = middle(outline, axis, y);
        for share in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let fx = wanted + (axis - wanted) * share;
            for apart in [1.0, 0.92, 0.84] {
                let ipd = even.ipd * lopsided.scale * apart;
                let depth = -poly.sdf(fx - ipd, y).max(poly.sdf(fx + ipd, y));
                let r = (depth / 1.12).min(largest).min(ipd / 1.45);
                let away = f64::abs(down) + 0.5 * share + (1.0 - apart);
                let score = r * (1.0 - 0.06 * away);
                if r > 0.0 && best.as_ref().is_none_or(|(s, _)| score > *s) {
                    let face = FacePlacement {
                        fx,
                        eye_y: y,
                        ipd,
                        r,
                        half_w: even.half_w * lopsided.scale,
                        ..even
                    };
                    best = Some((score, face));
                }
                if away == 0.0 && r >= largest {
                    break 'search;
                }
            }
        }
    }
    let face = best.map_or(even, |(_, f)| f);
    let shift = |below: f64, most: f64| {
        let y = face.eye_y + below * face.r;
        let dx = middle(outline, lopsided.axis_at(y), y) - face.fx;
        dx.clamp(-most * face.r, most * face.r)
    };
    (face, [shift(-1.8, 0.7), shift(1.9, 0.55)])
}

/// Whether brows of `kind` are drawn: each must show on the body `outline`
/// as one piece at least half its length, the pair being `dx` to the right
/// of the eyes' middle. The body hides what of a brow lies beyond its edge,
/// and what is left of one that spans a gap or sticks far out are specks of
/// ink. One brow without the other would look lost.
pub(super) fn brows_show(
    outline: &[Pt],
    face: FacePlacement,
    dx: f64,
    form: &BrowForm,
    kind: Brows,
) -> bool {
    const POINTS: usize = 13;
    let poly = Poly::new(outline, 1);
    let offsets = brow_offsets(kind, face.r).unwrap_or_default();
    [-1.0, 1.0].iter().all(|side| {
        let eye = (face.fx + dx + side * face.ipd, face.eye_y);
        let [from, top, to] = brow_curve(form, offsets, eye, face.r, *side);
        let depths: Vec<f64> = (0..POINTS)
            .map(|k| {
                let t = k as f64 / (POINTS - 1) as f64;
                let p = on_curve(from, top, to, t);
                -poly.sdf(p.0, p.1)
            })
            .collect();
        let well_on = depths.iter().filter(|&&d| d > 1.5).count();
        let pieces = usize::from(depths[0] > 0.0)
            + depths
                .windows(2)
                .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
                .count();
        pieces == 1 && 2 * well_on >= POINTS
    })
}
