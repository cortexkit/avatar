//! The grown masses of the body: the head, and the torso, segments, lobes,
//! neck, tentacles or legs its plan puts under it.
//!
//! Broad genes multiply the sizes version 3 gives a mass, with enough reach
//! that a head on a torso can be a tadpole, a bear or a bowling pin. No mass
//! grows past about one and a quarter times its version 3 size in either
//! direction, or a small lobe becomes a wing and the creature another one.
//! The head also gets a few features down its side, a cheek or a temple, and
//! a top that falls round.

use super::{Features, Grow};
use crate::geom::{bbox_of, clamp, lerp, max, min, smooth01, span_through, P};
use crate::grow::genes::{HEAD, TRUNK};

/// Genes for features down the side of the head.
const HEAD_KNOTS: usize = 9;

/// The factors version 4 multiplies version 3's sizes by. [`Self::PLAIN`],
/// every factor 1, leaves them as they are.
#[derive(Clone, Copy)]
pub struct Masses {
    /// The head's width over its height.
    pub head_ratio: f64,
    /// Everything under the head: its height, its width.
    pub under_h: f64,
    pub under_w: f64,
    /// The widths of a torso or trunk from its shoulders to its base.
    pub shoulders: f64,
    pub chest: f64,
    pub belly: f64,
    pub hips: f64,
    pub base: f64,
    pub neck_len: f64,
    /// The neck's width near the head, in its middle and at its foot.
    pub neck: [f64; 3],
    /// Each segment's, lobe's or tentacle's size, then how flat it is.
    pub size: [f64; 3],
    pub flat: [f64; 3],
    /// How far a lobe stands out.
    pub out: [f64; 3],
}

impl Masses {
    pub const PLAIN: Masses = Masses {
        head_ratio: 1.0,
        under_h: 1.0,
        under_w: 1.0,
        shoulders: 1.0,
        chest: 1.0,
        belly: 1.0,
        hips: 1.0,
        base: 1.0,
        neck_len: 1.0,
        neck: [1.0; 3],
        size: [1.0; 3],
        flat: [1.0; 3],
        out: [1.0; 3],
    };

    pub fn of(g: Option<&Grow>) -> Self {
        let Some(g) = g else {
            return Self::PLAIN;
        };
        let t = TRUNK;
        let three = |at: usize, lo: f64, hi: f64| -> [f64; 3] {
            std::array::from_fn(|i| g.broad(at + i, lo, hi))
        };
        Self {
            head_ratio: g.broad(HEAD + 3, 0.84, 1.18),
            under_h: g.held(g.broad(t, 0.68, 1.3)),
            under_w: g.held(g.broad(t + 1, 0.68, 1.27)),
            shoulders: g.broad(t + 2, 0.6, 1.27),
            chest: g.broad(t + 3, 0.72, 1.24),
            belly: g.broad(t + 4, 0.76, 1.25),
            hips: g.broad(t + 5, 0.72, 1.27),
            base: g.broad(t + 6, 0.9, 1.08),
            neck_len: g.held(g.broad(t + 7, 0.6, 1.35)),
            neck: three(t + 8, 0.7, 1.35),
            size: three(t + 11, 0.72, 1.25),
            flat: three(t + 14, 0.76, 1.25),
            out: three(t + 17, 0.88, 1.08),
        }
    }
}

/// The three broad widths of a head and the features down its side.
struct HeadForm {
    crown: f64,
    middle: f64,
    base: f64,
    features: Features,
}

impl HeadForm {
    fn read(g: &Grow) -> Self {
        let middle = g.broad(HEAD + 1, 0.84, 1.13);
        // A crown wider than what is under it reads as a lamp or a mushroom,
        // so the crown spreads less than it narrows, and never much past the
        // middle.
        let crown = min(g.broad(HEAD, 0.87, 1.12), middle + 0.1);
        let base = g.broad(HEAD + 2, 0.75, 1.22);
        Self {
            crown,
            middle,
            base,
            features: g.features(HEAD + 8, HEAD_KNOTS, 0.15),
        }
    }

    /// The factor on the head's width at the share `t` of its height, from 0
    /// at the crown to 1 at the base.
    fn at(&self, t: f64) -> f64 {
        let top = 1.0 - smooth01(t / 0.55);
        let low = smooth01((t - 0.45) / 0.55);
        let broad = self.crown * top + self.base * low + self.middle * (1.0 - top - low);
        clamp(broad * (1.0 + self.features.at(t)), 0.76, 1.16)
    }
}

/// The value at `t`, from 0 to 1, of a smooth curve through evenly spaced
/// knots.
pub fn along(knots: &[f64], t: f64) -> f64 {
    let last = knots.len() - 1;
    let u = clamp(t, 0.0, 1.0) * last as f64;
    let i = (u.floor() as usize).min(last - 1);
    lerp(knots[i], knots[i + 1], smooth01(u - i as f64))
}

/// Grows version 3's finished head, a polygon that is its own mirror image:
/// its width over its height changes by the factor `ratio`, and each height
/// gets a width of its own.
pub fn grow_head(g: &Grow, ratio: f64, head: &mut [P]) {
    let form = HeadForm::read(g);
    let wide = ratio.sqrt();
    for p in head.iter_mut() {
        *p = [p[0] * wide, p[1] / wide];
    }
    let bx = bbox_of(head);
    let h = max(bx[3] - bx[1], 1e-9);
    // How much of the face lies at a height: a guarded head keeps its width
    // there.
    let eyes = g.picks.eye_line;
    let face = |t: f64| {
        if g.guard {
            smooth01((t - eyes + 0.34) / 0.14) * (1.0 - smooth01((t - eyes - 0.34) / 0.14))
        } else {
            0.0
        }
    };
    // The head's narrowest half-width from a height down to its middle.
    let widths: Vec<f64> = (0..=20)
        .map(|i| {
            let y = bx[1] + 0.025 * f64::from(i) * h;
            span_through(head, y, 0.0).map_or(f64::INFINITY, |s| s[1])
        })
        .collect();
    let waist = |t: f64| {
        let from = (clamp(t / 0.025, 0.0, 20.0)).ceil() as usize;
        widths[from..].iter().fold(f64::INFINITY, |w, &v| min(w, v))
    };
    for p in head.iter_mut() {
        let t = (p[1] - bx[1]) / h;
        let f = form.at(t);
        // Lumps stand out already. A place that is narrow for this head is
        // not made much narrower, nor its widest place much wider, or a
        // small cheek becomes a wing.
        let share = p[0].abs() / bx[2];
        let k = if f < 1.0 {
            smooth01((share - 0.3) / 0.55)
        } else {
            1.0 - 0.55 * smooth01((share - 0.7) / 0.25)
        };
        // A crown that hangs over what is under it already spreads no
        // further, or it reads as a cap.
        let over = t < 0.4 && p[0].abs() > 1.04 * waist(t);
        let f = if over { min(f, 1.0) } else { f };
        let f = lerp(1.0, f, k);
        p[0] *= if f < 1.0 { lerp(f, 1.0, face(t)) } else { f };
    }
    round_top(head);
}

/// The half-width of a head's crown: its widest place in the upper quarter
/// of its height.
pub fn crown_width(head: &[P]) -> f64 {
    let bx = bbox_of(head);
    let low = lerp(bx[1], bx[3], 0.25);
    head.iter()
        .filter(|p| p[1] <= low)
        .fold(0.0, |w, p| max(w, p[0]))
}

/// The height of a head's top on its axis and its half-width a little below
/// that, or `None` for a head with a hollow there, whose two sides stand up
/// as ears.
fn dome(head: &[P]) -> Option<(f64, f64)> {
    let bx = bbox_of(head);
    let h = bx[3] - bx[1];
    let w = span_through(head, bx[1] + 0.14 * h, 0.0)?[1];
    let middle = head
        .iter()
        .filter(|p| p[0].abs() < 0.12 * w)
        .fold(f64::INFINITY, |y, p| min(y, p[1]));
    (w > 0.0 && middle <= bx[1] + 0.035 * h).then_some((middle, w))
}

/// Whether the top of a head is round, not hollow between two ears.
pub fn is_domed(head: &[P]) -> bool {
    dome(head).is_some()
}

/// Lowers the corners of a flat top until it falls round from its middle: a
/// head cut off flat reads as a block or a felled tree, all the more once it
/// leans. A top that already falls away keeps its form, and so does one with
/// a hollow in its middle.
fn round_top(head: &mut [P]) {
    let Some((middle, w)) = dome(head) else {
        return;
    };
    let bx = bbox_of(head);
    // How far a round top falls up to that half-width.
    let fall = min(0.23 * (bx[3] - bx[1]), 0.62 * w);
    for p in head.iter_mut() {
        let u = p[0].abs() / w;
        if u <= 1.3 {
            // A corner comes in as it comes down: lowered alone it makes a
            // brim beside the eyes.
            let down = max(middle + fall * u * u - p[1], 0.0);
            p[0] *= 1.0 - 0.2 * min(down / fall, 1.0);
            p[1] += down;
        }
    }
}

/// The neck as a closed polygon, its own mirror image: from `top` down to
/// `foot`, `wt` and `wb` its half-widths there in version 3, with its own
/// widths near the head, in the middle and at the foot.
pub fn neck_poly(m: &Masses, top: f64, foot: f64, wt: f64, wb: f64) -> Vec<P> {
    const STEPS: usize = 12;
    let right: Vec<P> = (0..=STEPS)
        .map(|i| {
            let t = i as f64 / STEPS as f64;
            [lerp(wt, wb, t) * along(&m.neck, t), lerp(top, foot, t)]
        })
        .collect();
    let mut poly = right.clone();
    poly.extend(right.iter().rev().map(|p| [-p[0], p[1]]));
    poly
}
