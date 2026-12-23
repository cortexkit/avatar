//! The grown belly patch and blush.
//!
//! Version 5's belly follows the body's own width and always looks the same
//! on it, with a flat cut at its lower end. A grown belly starts from that
//! patch, so that it sits where version 5's does, and takes an outline of
//! its own from eight knots down each side: an egg, a pear, a bean, a
//! shield. It has the same knots left and right, because an uneven patch on
//! an even body looks like a slip of the pen. The blush has its own size,
//! place and tilt.

use std::f64::consts::{FRAC_PI_2, PI};

use super::genes::{Genes, BELLY, BLUSH};
use super::trunk::{half_width_at, radius_at, soften};
use super::Pt;
use crate::wild::shape::bbox;
use crate::wild::{math, FacePlacement, GENOME_LEN};

/// Knots down one side of the belly.
const KNOTS: usize = 8;
/// Points down one side of the belly.
const POINTS: usize = 32;

/// Grows the belly from version 5's patch `patch` on the even body `body`.
/// Bytes 0 and 1 of the region are its size across and down, 2 its place,
/// and 3 to 10 the knots from top to bottom.
pub(super) fn belly(bytes: &[u8; GENOME_LEN], patch: &[Pt], body: &[Pt]) -> Vec<Pt> {
    let g = Genes::new(bytes, BELLY);
    let (_, top, half, bottom) = bbox(patch);
    let (_, _, _, ground) = bbox(body);
    let tall = bottom - top;
    let middle = (top + bottom) / 2.0;
    let centred: Vec<Pt> = patch.iter().map(|p| (p.0, p.1 - middle)).collect();
    // The patch's reach from its middle at even angles, from straight up
    // round the right to straight down, with its corners rounded off.
    let mut reach: Vec<f64> = (0..=POINTS)
        .map(|i| {
            let angle = PI * i as f64 / POINTS as f64 - FRAC_PI_2;
            radius_at(&centred, angle).unwrap_or(0.4 * half.min(tall))
        })
        .collect();
    for _ in 0..12 {
        soften(&mut reach);
    }
    let knots: [f64; KNOTS] = std::array::from_fn(|k| {
        let v = g.centred(3 + k);
        0.36 * v * v.abs()
    });
    let size = (g.lin(0, 0.78, 1.28), g.lin(1, 0.78, 1.22));
    let shift = 0.1 * tall * g.centred(2);
    let mut right: Vec<Pt> = (0..=POINTS)
        .map(|i| {
            let share = i as f64 / POINTS as f64;
            let angle = PI * share - FRAC_PI_2;
            // Each knot's pull, falling off to nothing two and a half
            // knots away.
            let at = share * KNOTS as f64 - 0.5;
            let pull: f64 = knots
                .iter()
                .enumerate()
                .map(|(k, v)| {
                    let d = (at - k as f64) / 2.5;
                    if d.abs() < 1.0 {
                        let w = 1.0 - d * d;
                        0.75 * v * w * w
                    } else {
                        0.0
                    }
                })
                .sum();
            let r = reach[i] * (1.0 + pull);
            let y = middle + shift + math::sin(angle) * r * size.1;
            (math::cos(angle) * r * size.0, y)
        })
        .collect();
    // It stays on the body, clear of its edge: a patch that is too low moves
    // up, and one that is too wide gets narrower as a whole, so that no edge
    // of it is cut straight.
    let low = right.iter().fold(f64::MIN, |m, p| m.max(p.1));
    let lift = (low - (ground - 0.05 * (ground - bbox(body).1))).max(0.0);
    let mut narrower = 1.0_f64;
    for p in &mut right {
        p.1 -= lift;
        let room = half_width_at(body, p.1).unwrap_or(0.0);
        narrower = narrower.min(0.86 * room / p.0.max(1e-6));
    }
    for p in &mut right {
        let room = half_width_at(body, p.1).unwrap_or(0.0);
        p.0 = (p.0 * narrower.max(0.55)).clamp(0.0, 0.86 * room);
    }
    right[0].0 = 0.0;
    right[POINTS].0 = 0.0;
    super::trunk::close(&right)
}

/// One blush spot: an ellipse, tilted.
#[derive(Clone, Copy, Debug)]
pub struct Blush {
    pub centre: Pt,
    /// The radii across and down.
    pub radii: (f64, f64),
    /// In degrees, clockwise.
    pub tilt: f64,
}

/// The two blush spots of the face `face`, left then right. Bytes 0 and 1 of
/// the region are the size across and down, 2 and 3 the place and 4 the
/// tilt.
pub(super) fn blush(bytes: &[u8; GENOME_LEN], face: FacePlacement) -> [Blush; 2] {
    let g = Genes::new(bytes, BLUSH);
    let r = face.r;
    let radii = (r * g.lin(0, 0.6, 1.06), r * g.lin(1, 0.36, 0.66));
    let out = face.ipd * 1.28 + r * 0.22 * g.centred(2);
    let down = r * (1.3 + 0.22 * g.centred(3));
    let tilt = 22.0 * g.centred(4);
    [-1.0, 1.0].map(|side| Blush {
        centre: (face.fx + side * out, face.eye_y + down),
        radii,
        tilt: side * tilt,
    })
}
