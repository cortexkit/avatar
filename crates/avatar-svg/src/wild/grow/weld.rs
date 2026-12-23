//! Growing the limbs of a creature whose limbs are part of its body.
//!
//! Version 5 traces the silhouette of such a creature on a coarse grid,
//! about 8 canvas units to a cell. The grid rounds the body off, swallows
//! thin spikes and leaves lumps of its own, and all of that is how people
//! know the creature. Tracing the grown shapes again, on any grid, would
//! bring other spikes and lose other lumps. So the version 5 silhouette
//! itself is reshaped: every point of it that lies on a limb moves with the
//! limb, as skin moves with a bone, and what the grid made of the body is
//! carried along.

use super::limbs::{LimbForm, Spine};
use super::trunk::{close, smooth, soften};
use super::Pt;
use crate::wild::math;
use crate::wild::merge::Poly;
use crate::wild::shape::{extremity_spine, Extremity};

/// One limb pair of a welded creature.
pub(super) struct Bone<'a> {
    pub(super) limb: &'a Extremity,
    pub(super) form: &'a LimbForm,
    /// How far from the ring's middle version 5 starts it.
    pub(super) root: f64,
}

/// One limb's middle line as version 5 has it, and as its form bends it.
struct Line {
    old: Vec<Pt>,
    new: Vec<Pt>,
    /// Version 5's half-width at each point.
    widths: Vec<f64>,
}

/// Where a point lies on a limb.
struct OnLimb {
    /// The place along the limb, in points of its line.
    at: f64,
    /// How far to the side of the line, and how far past its end.
    side: f64,
    past: f64,
    /// The distance to the line.
    away: f64,
}

fn lerp(a: Pt, b: Pt, t: f64) -> Pt {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// The direction of the line `pts` at `at`, eased between its points.
fn direction(pts: &[Pt], at: f64) -> Pt {
    let last = pts.len() - 1;
    let part = |i: usize| {
        let i = i.clamp(1, last);
        (pts[i].0 - pts[i - 1].0, pts[i].1 - pts[i - 1].1)
    };
    // The direction half way along each stretch is the stretch's own.
    let at = (at + 0.5).max(0.0);
    let i = at as usize;
    let d = lerp(part(i), part(i + 1), at - i as f64);
    let l = (d.0 * d.0 + d.1 * d.1).sqrt().max(1e-12);
    (d.0 / l, d.1 / l)
}

/// The point of the line `pts` at `at`.
fn point(pts: &[Pt], at: f64) -> Pt {
    let i = (at as usize).min(pts.len() - 2);
    lerp(pts[i], pts[i + 1], at - i as f64)
}

/// How much of a limb's form a welded limb takes. Its silhouette has no
/// line where the limb ends and the body begins, so a neck or a strong bend
/// there looks like a hook on the body rather than like a limb of its own.
const SHARE: f64 = 0.55;

impl Line {
    /// The line of `bone`, mirrored for the left copy.
    fn of(bone: &Bone, mean_r: f64, mirrored: bool) -> Self {
        let spine = extremity_spine(bone.limb, bone.root, mean_r, false);
        let flip = |p: &Pt| if mirrored { (-p.0, p.1) } else { *p };
        let steps = spine.spine.len() - 1;
        let step = bone.limb.len * mean_r / steps as f64;
        let mut p = spine.spine[0];
        let mut new = vec![p];
        for i in 0..steps {
            let t = (i as f64 + 0.5) / steps as f64;
            let dir = bone.limb.theta + bone.limb.curl * t + SHARE * bone.form.turn(t);
            p = (p.0 + math::cos(dir) * step, p.1 + math::sin(dir) * step);
            new.push(p);
        }
        Self {
            old: spine.spine.iter().map(flip).collect(),
            new: new.iter().map(flip).collect(),
            widths: spine.half_widths,
        }
    }

    fn locate(&self, q: Pt) -> OnLimb {
        let last = self.old.len() - 1;
        let mut best = OnLimb {
            at: 0.0,
            side: 0.0,
            past: 0.0,
            away: f64::MAX,
        };
        for i in 0..last {
            let (a, b) = (self.old[i], self.old[i + 1]);
            let e = (b.0 - a.0, b.1 - a.1);
            let l2 = (e.0 * e.0 + e.1 * e.1).max(1e-12);
            let t = ((q.0 - a.0) * e.0 + (q.1 - a.1) * e.1) / l2;
            let t = t.clamp(0.0, 1.0);
            let p = lerp(a, b, t);
            let away = ((q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1)).sqrt();
            if away < best.away {
                let at = i as f64 + t;
                let d = direction(&self.old, at);
                best = OnLimb {
                    at,
                    side: d.0 * (q.1 - p.1) - d.1 * (q.0 - p.0),
                    past: d.0 * (q.0 - p.0) + d.1 * (q.1 - p.1),
                    away,
                };
            }
        }
        best
    }

    /// Where the limb's form takes the point of version 5's limb at `on`.
    fn moved(&self, on: &OnLimb, form: &LimbForm) -> Pt {
        let last = (self.old.len() - 1) as f64;
        let t = on.at / last;
        let wide = 1.0 + SHARE * (form.width(t) - 1.0);
        let width = self.widths[(on.at as usize).min(self.widths.len() - 1)];
        let (mut side, mut past) = (on.side * wide, on.past);
        // The tip: from two thirds of the way down, a pointed one draws its
        // sides together and grows on past its end. A forked one stays
        // round: prongs a few points wide would look torn off the skin.
        let s = smooth((t + 0.3 * on.past.max(0.0) / width.max(1e-9) - 0.6) / 0.6);
        let sharp = 1.0 - form.round();
        side *= 1.0 - 0.45 * sharp * s;
        past += sharp * s * width * (0.25 + 0.65 * form.long);
        if on.past > 0.0 {
            past += on.past * (wide - 1.0) * 0.7;
        }

        let p = point(&self.new, on.at);
        let d = direction(&self.new, on.at);
        (p.0 + d.0 * past - d.1 * side, p.1 + d.1 * past + d.0 * side)
    }
}

/// The middle line of the right copy of `bone`'s limb as its form bends it,
/// with the half-width it gives the skin there, in ring coordinates; `carry`
/// then moves each point as the rest of the body's growth does. Unlike the
/// line of a limb that is a shape of its own, it ends where the limb's skin
/// begins to close, with the width it has there.
pub(super) fn spine(bone: &Bone, mean_r: f64, carry: impl Fn(Pt) -> Pt) -> Spine {
    let line = Line::of(bone, mean_r, false);
    let mut out = Spine::default();
    for (k, &w) in line.widths.iter().enumerate() {
        let edge = |side: f64| {
            let on = OnLimb {
                at: k as f64,
                side,
                past: 0.0,
                away: side.abs(),
            };
            carry(line.moved(&on, bone.form))
        };
        out.between(edge(w), edge(-w));
    }
    out
}

/// The right half `right` of version 5's welded silhouette with its limbs
/// grown to their forms, in ring coordinates. `trunk` is the right half of
/// the ring the limbs are welded to: only what stands out from it moves.
pub(super) fn grow_limbs(right: &[Pt], trunk: &[Pt], bones: &[Bone], mean_r: f64) -> Vec<Pt> {
    let lines: Vec<(Line, &LimbForm)> = bones
        .iter()
        .flat_map(|b| [false, true].map(|m| (Line::of(b, mean_r, m), b.form)))
        .collect();
    let body = Poly::new(&close(trunk), 1);
    let fine = refine(right);
    let last = fine.len() - 1;
    // How far each point moves across and down.
    let (mut across, mut down): (Vec<f64>, Vec<f64>) = fine
        .iter()
        .map(|&q| {
            let out_of_trunk = smooth(body.sdf(q.0, q.1) / (0.22 * mean_r));
            if out_of_trunk == 0.0 {
                return (0.0, 0.0);
            }
            // A point near several limbs moves with all of them, most with
            // the nearest.
            let (mut dx, mut dy, mut total) = (0.0, 0.0, 0.0);
            for (line, form) in &lines {
                let on = line.locate(q);
                let near = 1.0 / (on.away * on.away + 1e-4 * mean_r * mean_r);
                let near = near * near;
                let skin = line.widths[on.at as usize] + 0.3 * mean_r;
                let holds = smooth((skin - on.away) / (0.2 * mean_r));
                let p = line.moved(&on, form);
                dx += near * holds * (p.0 - q.0);
                dy += near * holds * (p.1 - q.1);
                total += near;
            }
            let share = out_of_trunk / total.max(1e-12);
            (dx * share, dy * share)
        })
        .unzip();
    // Neighbours move together, so that the skin's own small shapes stay as
    // they are and no new ones come where a limb meets the body.
    for _ in 0..3 {
        soften(&mut across);
        soften(&mut down);
    }
    let mut out: Vec<Pt> = fine
        .iter()
        .zip(across.iter().zip(&down))
        .map(|(q, (dx, dy))| (q.0 + dx, q.1 + dy))
        .collect();
    out[0].0 = 0.0;
    out[last].0 = 0.0;
    out
}

/// The line `right` with a point more in the middle of every stretch, on a
/// smooth curve through its points. The line's ends lie on the axis, and the
/// curve goes on into its mirror image there.
fn refine(right: &[Pt]) -> Vec<Pt> {
    let n = right.len();
    let mirror = |p: Pt| (-p.0, p.1);
    let mut out = Vec::with_capacity(2 * n);
    for i in 0..n - 1 {
        let a = if i == 0 {
            mirror(right[1])
        } else {
            right[i - 1]
        };
        let (b, c) = (right[i], right[i + 1]);
        let d = if i + 2 == n {
            mirror(right[n - 2])
        } else {
            right[i + 2]
        };
        out.push(b);
        out.push((
            0.5625 * (b.0 + c.0) - 0.0625 * (a.0 + d.0),
            0.5625 * (b.1 + c.1) - 0.0625 * (a.1 + d.1),
        ));
    }
    out.push(right[n - 1]);
    out
}
