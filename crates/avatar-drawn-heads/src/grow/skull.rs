//! The grown skull: the kind's outline, moved by broad genes, then by a
//! knot at each of twelve fixed places down one side, mirrored.
//!
//! The kind keeps its six control heights (crown, cranium, cheek, jaw, chin
//! and base), so a grown head is still recognisably oval, square or pear.
//! Broad genes reach far, about 20% each way, and make heads differ at 48
//! px: a wide brow, a narrow jaw, a long or a square chin. Knots reach 5% of
//! the half-width, so that they give the outline its own small turns at full
//! size without denting it. The chin is one curve that runs from pointed
//! through round to square, and now and then has a cleft. However narrow it
//! is, it grows out of the line of the jaw.

use super::Grow;
use crate::genes::grown::SKULL;
use crate::geom::{clamp, hyp, lerp, max, min, pt, segments, step, Pt, Seg};

/// The fine gene that moves where the pen presses hardest round the outline.
pub const HEAVY: usize = SKULL + 9;
/// Six knots of the pen's pressure round the outline, from the crown.
const PEN: usize = SKULL + 30;
/// The first of the twelve knots down the side.
const KNOTS: usize = SKULL + 16;
/// How far a knot moves the outline, as a share of the half-width.
const KNOT_REACH: f64 = 0.05;

/// How much heavier (positive) or lighter the pen draws the outline at six
/// places round it, from the crown clockwise: a hand-drawn line swells and
/// thins as it goes.
pub fn pen_knots(gr: &Grow) -> [f64; 6] {
    let k = gr.knots(PEN, 6);
    std::array::from_fn(|i| 0.3 * k[i])
}

/// The skull's broad genes, each as the factor or shift it applies.
pub struct Broad {
    pub cranium: f64,
    pub cheek: f64,
    pub jaw: f64,
    /// How far the jaw's corner moves down (positive) or up, as a share of
    /// the head's height.
    jaw_y: f64,
    /// Where the chin's corner lies between the jaw and the base: up near the
    /// jaw for a pointed chin, down near the base for a square one.
    chin_low: f64,
    pub chin: f64,
    /// Height over width.
    pub long: f64,
    /// How full the top of the skull is, from -1 to 1: at 0 and below the
    /// kind's own top, above 0 fuller, its shoulders out and up.
    pub dome: f64,
}

impl Broad {
    pub fn read(gr: &Grow) -> Self {
        let o = SKULL;
        Self {
            cranium: 1.0 + 0.2 * gr.signed(o),
            cheek: 1.0 + 0.2 * gr.signed(o + 1),
            jaw: 1.0 + 0.2 * gr.signed(o + 2),
            jaw_y: 0.07 * gr.signed(o + 3),
            chin_low: 0.3 * gr.signed(o + 4),
            long: 1.0 + 0.22 * gr.signed(o + 5),
            chin: 1.0 + 0.25 * gr.signed(o + 6),
            dome: gr.signed(o + 8),
        }
    }

    /// The heights of the jaw's and the chin's corners, as shares of the
    /// head's height from its top, given the cheek's height `yk` and the
    /// heights version 3 gives the two corners.
    pub fn lower(&self, yk: f64, yj: f64, yn: f64) -> (f64, f64) {
        let jaw = clamp(yj + self.jaw_y, yk + 0.1, yn - 0.06);
        let share = (yn - yj) / (1.0 - yj);
        let chin = lerp(jaw, 1.0, clamp(share + self.chin_low, 0.4, 0.97));
        (jaw, chin)
    }
}

/// A point of a stretch at `t`, and the direction the curve runs there.
fn along(s: &Seg, t: f64) -> (Pt, (f64, f64)) {
    let u = 1.0 - t;
    let a = u * u * u;
    let b = 3.0 * u * u * t;
    let c = 3.0 * u * t * t;
    let d = t * t * t;
    let p = pt(
        a * s.p.x + b * s.c1.0 + c * s.c2.0 + d * s.q.x,
        a * s.p.y + b * s.c1.1 + c * s.c2.1 + d * s.q.y,
    );
    let da = 3.0 * u * u;
    let db = 6.0 * u * t;
    let dc = 3.0 * t * t;
    let dx = da * (s.c1.0 - s.p.x) + db * (s.c2.0 - s.c1.0) + dc * (s.q.x - s.c2.0);
    let dy = da * (s.c1.1 - s.p.y) + db * (s.c2.1 - s.c1.1) + dc * (s.q.y - s.c2.1);
    let l = max(hyp(dx, dy), 1e-9);
    (p, (dx / l, dy / l))
}

/// The least half-width of a chin at its corner, given the jaw's half-width
/// `jw` and the heights of the two corners (shares of the head's height from
/// its top): a little outside the straight line from the jaw to the base of
/// the chin. A narrower chin would hang under the jaw as a drip.
pub fn least_chin(jw: f64, yj: f64, yn: f64) -> f64 {
    1.12 * jw * (1.0 - yn) / (1.0 - yj)
}

/// Moves the points between the jaw and the base of the chin out until the
/// line through them never turns inwards. `right` runs from the crown to the
/// chin's lower half, and its last three points lie below the jaw. A pointed
/// chin then grows out of the jaw's own line instead of hanging from it. A
/// broad chin may still stand a little proud of the jaw, as a strong chin
/// does.
fn full_chin(right: &mut [Pt], w: f64) {
    let n = right.len();
    let proud = 0.02 * w * step(0.34, 0.5, right[n - 2].x / w);
    for _ in 0..4 {
        for i in [n - 2, n - 3, n - 1] {
            let a = right[i - 1];
            let b = right.get(i + 1).copied().unwrap_or(pt(0.0, 0.0));
            let l = max(hyp(b.x - a.x, b.y - a.y), 1e-9);
            let d = ((b.x - a.x) / l, (b.y - a.y) / l);
            let p = right[i];
            // How far outside the chord from `a` to `b` the point lies.
            let out = (p.x - a.x) * d.1 - (p.y - a.y) * d.0;
            let more = 0.02 * l - proud - out;
            if more > 0.0 {
                right[i] = pt(p.x + d.1 * more, p.y - d.0 * more);
            }
        }
    }
}

/// The grown outline of a head whose right half runs through `half`, from
/// the crown to the base of the chin: `w` is its half-width and `h` its
/// height. On a `bare` crown the knots near the top hardly move, so that the
/// skull stays round where no hair covers it.
pub fn grow_outline(gr: &Grow, half: &[Pt; 7], w: f64, h: f64, bare: bool) -> Vec<Pt> {
    let mut pts = half.to_vec();
    pts.extend(half[1..6].iter().rev().map(|p| pt(-p.x, p.y)));
    let segs = segments(&pts, true);
    let knots = gr.knots(KNOTS, 12);
    // Two knots on each stretch down the right side, at its start and its
    // middle: the crown, the cranium's shoulder, the cranium, the cheek,
    // the jaw, the chin's corner and the halves between them.
    let mut right = Vec::with_capacity(13);
    for (i, &k) in knots.iter().enumerate() {
        let (p, dir) = along(&segs[i / 2], if i % 2 == 0 { 0.0 } else { 0.5 });
        let mut reach = k * KNOT_REACH * w;
        if bare && i < 4 {
            reach = clamp(reach, -0.012 * w, 0.02 * w);
        }
        // Nor does a bare crown come to a peak: a bare skull pushed up at
        // its very top reads as a lemon or a bullet.
        if bare && i == 0 {
            reach = min(reach, 0.01 * w);
        }
        // The outward side of a curve that runs clockwise.
        let n = (dir.1, -dir.0);
        if i == 0 {
            right.push(pt(0.0, p.y - reach));
        } else {
            right.push(pt(p.x + n.0 * reach, p.y + n.1 * reach));
        }
    }
    full_chin(&mut right, w);
    // A cleft: the middle of the base of the chin rises a little above the
    // two rounds beside it. Only the top fifth of the gene's range has one.
    let cleft = max(0.0, (gr.unit(SKULL + 7) - 0.8) / 0.2) * 0.03 * h;
    let mut out = right.clone();
    out.push(pt(0.0, -cleft));
    out.extend(right[1..].iter().rev().map(|p| pt(-p.x, p.y)));
    out
}
