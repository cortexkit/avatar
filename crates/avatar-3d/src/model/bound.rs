//! A box that holds the reach box ([`super::Model::reach`]) without posing
//! the model: worked out from the rest skeleton, the rest vertices and the
//! largest turn, offset and scale the motion can give each bone, in under
//! a millisecond (at most 0.94 ms for any corpus creature or probe genome
//! of any type, measured on the build server) where the reach box takes
//! from tens to over a hundred milliseconds. It is proven to hold the
//! reach box but loose, a few model units larger on each side, as it lets
//! every bone turn its whole allowed angle about any axis; the stage reads
//! it only to size a plaza creature's layers.
//!
//! # Why it holds every sampled pose
//!
//! Each bone's local transform is its rest offset from its parent, then
//! its slot's translation `t`, rotation `R` and scale `S`
//! (`crate::motion::actor`). For the motions the reach box samples (from
//! rest in a mood: its posture blended with at most one other mood's, at
//! most one status loop, at most one reaction, idle off, then the floor
//! rule) this module bounds, per bone, the rotation angle `θ`, the least
//! and greatest value of each component of the translation, and the range
//! `[lo, hi]` of the scale factors:
//!
//! - a posture scales each mood's Euler angles, translation and scale
//!   offsets by its weight, the weights being from 0 to 1 and summing to
//!   1, so it adds at most the largest mood's angles, a translation within
//!   the moods' own, and scale factors `1 + x` whose magnitudes `|x|` add
//!   up to at most `A`, the largest mood's sum of scale offsets;
//! - an additive track adds at most its curve's range
//!   ([`crate::motion::Track::range`]) times a weight from 0 to 1;
//!   rotations compose, so their angles add (the angle of an XYZ Euler
//!   rotation is at most the sum of its three angles), and scale factors
//!   `1 + x` multiply, their magnitudes `|x|` adding up to at most the sum
//!   `A` of the tracks' ranges;
//! - a set track blends toward its target, which keeps the angle within
//!   the larger of the two while both are below a quarter turn, each
//!   translation component within both ranges and the scale within both
//!   ranges;
//! - the small robots' floor rule turns an arm forward by at most 0.6 of
//!   a half turn, sets the exhaust's scale from 0 to the largest thrust and
//!   raises the root by however far the rest goes below the floor; a
//!   planted creature's holds the trunk's scale within its squash cap,
//!   turns a limb chain's root by at most
//!   [`crate::motion::planted::CHAIN_TURN`] degrees, or sets the chain to
//!   rest, and blends every bone toward rest, which never takes a bound
//!   past its limit. A chain is turned only when one of its vertices goes
//!   more than [`crate::motion::planted::FLOOR_GIVE`] below the floor, so
//!   the turn is allowed only for the chains whose vertices the box,
//!   worked out with the turns allowed so far, lets go that low; the
//!   chains are checked again until none is added, and by induction over
//!   the order the rule corrects them in, no other chain is ever turned.
//!
//! Scale factors `1 + x` whose magnitudes `|x|` add up to at most `A`
//! multiply to at least `1 − A`, as `(1 − a)·(1 − b) ≥ 1 − a − b` for `a`
//! and `b` from 0 to 1, and while `A < 1` to at most `1 / (1 − A)`, as
//! `1 + |x| ≤ 1 / (1 − |x|)` and, by the same step, the product of those
//! is at most `1 / (1 − A)`. At `A = 1` exactly, as when a mood shrinks a
//! part to nothing, `1 / (1 − A)` has no value; as `1 + |x| ≤ exp(|x|)`,
//! the factors then multiply to at most `exp(1)`, below [`E_ABOVE`], which
//! bounds them instead.
//!
//! Above 1, as when a mood grows a part to more than twice its size, the
//! factors are taken by sign: each is from `1 − s·w` to `1 + g·w`, `s`
//! and `g` its offset's largest shrink and growth (how far below and above
//! 0 its components go). By the first step they multiply to at least
//! `1 − S`, `S` the largest mood's or clip's sum of shrinks; when `S` is
//! above 1 a factor could go below 0, and the box is not worked out. One
//! mood's or clip's factors at weight `w` multiply to at most `G(w) =
//! Π (1 + g·w)`, a polynomial in `w` with no negative coefficient, so
//! convex: from `G(0) = 1` to `G(1) = Γ` it stays below its chord
//! `1 + (Γ − 1)·w`. A loop or reaction then gives at most `Γ`, the
//! largest clip's; a posture, of two moods weighted `w` and `1 − w`, at
//! most `(1 + c·w)·(1 + c·(1 − w)) ≤ (1 + c / 2)²`, `c` the largest
//! mood's `Γ` less 1, as two factors with a fixed sum multiply to the
//! most when they are equal. At a sum of 1 or less, the bounds from the
//! magnitudes are the ones used.
//!
//! Down the skeleton, with `P` a bone's posed joint, `j` its rest joint,
//! `L` the linear part of its model-space matrix and `o` its rest offset
//! from its parent `p`:
//!
//! - `P − j` lies within the root's translation range, per axis, plus a
//!   ball of radius `e`, with `e = 0` at the root and `e_p + δ_p·|o| +
//!   Λ_p·|t|` below it, `|t|` the length of the bone's largest translation
//!   component magnitudes;
//! - `‖L − I‖ ≤ δ`, with `δ = d` at the root and `δ_p·n + d` below it,
//!   where `n = max(hi, −lo)` bounds `‖R·S‖` and `d = max(1 − lo, hi − 1)
//!   + min(θ, 2)` bounds `‖R·S − I‖`;
//! - `‖L‖ ≤ Λ`, with `Λ = n` at the root and `Λ_p·n` below it.
//!
//! A vertex at rest at `y` that bone `b` carries rigidly is posed at
//! `P_b + L_b·(y − j_b)`, which on each axis lies within the root's
//! translation range plus `e_b + δ_b·|y − j_b|` of `y`; a skinned one,
//! posed at `Σ w_k·(P_k + L_k·(y − j_k))`, within `Σ w_k` times that
//! root range plus `Σ |w_k|·(e_k + δ_k·|y − j_k|) + |Σ w_k − 1|·|y|`. The
//! box holds every vertex grown by that distance, which holds it in every
//! pose the reach box samples. A planted creature's root keeps its height;
//! a small robot's rises by at most how far the box goes below the floor,
//! so its top grows by that.

use super::camera::Bounds;
use super::{Model, Skin};
use crate::motion::math::{DEG, V3};
use crate::motion::planted::{CHAIN_TURN, FLOOR_GIVE};
use crate::motion::{Clip, FloorRule, Mode, TrackPath};

/// What a bone's slot can hold: the largest rotation angle in radians,
/// the least and the greatest value of each translation component (the
/// least at most 0, the greatest at least 0), and the range of every scale
/// factor.
#[derive(Clone, Copy, Debug)]
struct Limit {
    angle: f64,
    shift: [V3; 2],
    lo: f64,
    hi: f64,
}

impl Limit {
    const REST: Self = Self {
        angle: 0.0,
        shift: [[0.0; 3]; 2],
        lo: 1.0,
        hi: 1.0,
    };

    /// Multiplies the scale range by a layer's scale factors `1 + v·w`, `w`
    /// from 0 to 1, whose offsets' magnitudes add up to `layer.scale`: by
    /// `1 − sum` to `1 / (1 − sum)`, or to [`E_ABOVE`] when the sum is
    /// exactly 1. Above 1, by sign: by `1 − layer.shrink` to `layer.grow`,
    /// or for a posture, `blended` from two moods whose weights sum to 1,
    /// to `((1 + layer.grow) / 2)²`; see the module documentation. `None`
    /// when the shrinks add up to more than 1, as a factor could then go
    /// below 0.
    fn scaled(&mut self, layer: &Layer, blended: bool) -> Option<()> {
        let sum = layer.scale;
        if sum > 1.0 {
            if layer.shrink > 1.0 {
                return None;
            }
            self.lo *= 1.0 - layer.shrink;
            self.hi *= if blended {
                let half = 0.5 * (1.0 + layer.grow);
                half * half
            } else {
                layer.grow
            };
            return Some(());
        }
        self.lo *= 1.0 - sum;
        if sum == 1.0 {
            self.hi *= E_ABOVE;
        } else {
            self.hi /= 1.0 - sum;
        }
        Some(())
    }
}

/// A number above `exp(1)` (2.718…), which bounds the product of scale
/// factors `1 + x` whose magnitudes `|x|` add up to 1, as each is at most
/// `exp(|x|)`. Written out, so no maths library rounds it.
const E_ABOVE: f64 = 2.72;

/// What one layer gives a bone at most: the sum of its rotations' angles,
/// the least and the greatest sum of its translations per component (the
/// least at most 0, the greatest at least 0, as a weight of 0 gives none),
/// the sum of its scale offsets' largest magnitudes, and by sign, the sum
/// of their largest shrinks (how far below 0 they go) and the product of
/// `1 +` their largest growths (how far above 0 they go).
#[derive(Clone, Copy, Debug)]
struct Layer {
    angle: f64,
    shift: [V3; 2],
    scale: f64,
    shrink: f64,
    grow: f64,
}

impl Default for Layer {
    /// A layer that gives nothing.
    fn default() -> Self {
        Self {
            angle: 0.0,
            shift: [[0.0; 3]; 2],
            scale: 0.0,
            shrink: 0.0,
            grow: 1.0,
        }
    }
}

impl Layer {
    /// The larger of two layers' limits, one by one.
    fn max(self, other: Self) -> Self {
        let [lo, hi] = self.shift;
        let [other_lo, other_hi] = other.shift;
        Self {
            angle: self.angle.max(other.angle),
            shift: [
                [0, 1, 2].map(|k| lo[k].min(other_lo[k])),
                [0, 1, 2].map(|k| hi[k].max(other_hi[k])),
            ],
            scale: self.scale.max(other.scale),
            shrink: self.shrink.max(other.shrink),
            grow: self.grow.max(other.grow),
        }
    }

    /// Takes in, by sign, a scale offset whose components lie from `lo`
    /// to `hi`: its largest shrink and its largest growth.
    fn signed_scale(&mut self, [lo, hi]: [V3; 2]) {
        let most = |v: V3| v[0].max(v[1]).max(v[2]).max(0.0);
        self.shrink += most(lo.map(|v| -v));
        self.grow *= 1.0 + most(hi);
    }
}

/// The largest magnitude of each component of a range.
fn magnitude([lo, hi]: [V3; 2]) -> V3 {
    [0, 1, 2].map(|k| lo[k].abs().max(hi[k].abs()))
}

/// What one clip's tracks of `mode` give each bone at most, each scaled by
/// a weight from 0 to 1.
fn clip_layers(clip: &Clip, mode: Mode, bones: usize) -> Vec<Layer> {
    let mut out = vec![Layer::default(); bones];
    for track in clip.tracks.iter().filter(|t| t.mode == mode) {
        let range = track.range(clip.looping, clip.duration);
        let m = magnitude(range);
        let layer = &mut out[track.bone];
        match track.path {
            TrackPath::Rotation => layer.angle += m[0] + m[1] + m[2],
            TrackPath::Translation => {
                for k in 0..3 {
                    layer.shift[0][k] += range[0][k].min(0.0);
                    layer.shift[1][k] += range[1][k].max(0.0);
                }
            }
            TrackPath::Scale => {
                layer.scale += m[0].max(m[1]).max(m[2]);
                layer.signed_scale(range);
            }
        }
    }
    out
}

/// The largest of each bone's layers over `clips`: what any one of them
/// gives it at most.
fn largest(clips: &[Clip], mode: Mode, bones: usize) -> Vec<Layer> {
    let mut out = vec![Layer::default(); bones];
    for clip in clips {
        for (o, c) in out.iter_mut().zip(clip_layers(clip, mode, bones)) {
            *o = o.max(c);
        }
    }
    out
}

fn length(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Each bone's slot limits over the motions the reach box samples, but
/// for the planted floor rule's chain turns, which [`bound`] allows; see
/// the module documentation. `None` when a scale could go below 0.
fn slot_limits(model: &Model) -> Option<Vec<Limit>> {
    let n = model.bones.len();
    let motion = &model.motion;

    // The postures, blended by weights from 0 to 1 that sum to 1.
    let mut posture = vec![Layer::default(); n];
    for mood in &motion.moods {
        let mut layers = vec![Layer::default(); n];
        let mut shift = vec![[0.0_f64; 3]; n];
        for o in &mood.offsets {
            let layer = &mut layers[o.bone];
            layer.angle += o.rotation[0].abs() + o.rotation[1].abs() + o.rotation[2].abs();
            layer.scale += o.scale[0].abs().max(o.scale[1].abs()).max(o.scale[2].abs());
            layer.signed_scale([o.scale, o.scale]);
            for k in 0..3 {
                shift[o.bone][k] += o.translation[k];
            }
        }
        for b in 0..n {
            layers[b].shift = [shift[b].map(|v| v.min(0.0)), shift[b].map(|v| v.max(0.0))];
            posture[b] = posture[b].max(layers[b]);
        }
    }
    let loops = largest(&motion.loops, Mode::Add, n);
    let added = largest(&motion.reactions, Mode::Add, n);
    let mut limits = vec![Limit::REST; n];
    for (b, limit) in limits.iter_mut().enumerate() {
        // Only the posture blends two moods.
        for (layer, blended) in [(posture[b], true), (loops[b], false), (added[b], false)] {
            limit.angle += layer.angle;
            for k in 0..3 {
                limit.shift[0][k] += layer.shift[0][k];
                limit.shift[1][k] += layer.shift[1][k];
            }
            limit.scaled(&layer, blended)?;
        }
    }

    // Set tracks blend toward their targets.
    let quarter = 0.5 * std::f64::consts::PI;
    for clip in &motion.reactions {
        for track in clip.tracks.iter().filter(|t| t.mode == Mode::Set) {
            let range = track.range(clip.looping, clip.duration);
            let m = magnitude(range);
            let limit = &mut limits[track.bone];
            match track.path {
                TrackPath::Rotation => {
                    let target = m[0] + m[1] + m[2];
                    limit.angle = if limit.angle < quarter && target < quarter {
                        limit.angle.max(target)
                    } else {
                        std::f64::consts::PI
                    };
                }
                TrackPath::Translation => {
                    for k in 0..3 {
                        limit.shift[0][k] = limit.shift[0][k].min(range[0][k]);
                        limit.shift[1][k] = limit.shift[1][k].max(range[1][k]);
                    }
                }
                TrackPath::Scale => {
                    let s = m[0].max(m[1]).max(m[2]);
                    limit.lo = limit.lo.min(1.0 - s);
                    limit.hi = limit.hi.max(1.0 + s);
                }
            }
        }
    }

    match &motion.floor {
        FloorRule::Lift => {
            for arm in &motion.arms {
                limits[arm.upper].angle += 0.6 * std::f64::consts::PI;
            }
            if let Some(bone) = motion.exhaust {
                let thrust = motion.moods.iter().map(|m| m.thrust).fold(0.0, f64::max);
                limits[bone].lo = limits[bone].lo.min(0.0);
                limits[bone].hi = limits[bone].hi.max(thrust);
            }
        }
        FloorRule::Planted(rule) => {
            let body = &mut limits[rule.body];
            body.lo = body.lo.clamp(1.0 - rule.squash, 1.0 + rule.squash);
            body.hi = body.hi.clamp(1.0 - rule.squash, 1.0 + rule.squash);
        }
    }
    Some(limits)
}

/// How far each bone's posed joint and linear part may stray from rest;
/// see the module documentation.
struct Strays {
    /// The least and the greatest root translation on each axis, which
    /// every bone's posed joint carries unturned.
    root: [V3; 2],
    /// Per bone: `e`, `δ` and `Λ`.
    joint: Vec<f64>,
    linear: Vec<f64>,
}

/// The strays of a skeleton whose slots hold at most `limits`. `None`
/// when a bone's parent does not come before it.
fn strays(model: &Model, limits: &[Limit]) -> Option<Strays> {
    let bones = &model.bones;
    let mut out = Strays {
        root: [[0.0; 3]; 2],
        joint: vec![0.0; bones.len()],
        linear: vec![0.0; bones.len()],
    };
    let mut size = vec![0.0; bones.len()];
    for (b, bone) in bones.iter().enumerate() {
        let l = limits[b];
        let n = l.hi.max(-l.lo);
        let d = (1.0 - l.lo).max(l.hi - 1.0) + l.angle.min(std::f64::consts::PI).min(2.0);
        match bone.parent {
            None if b == 0 => {
                out.root = l.shift;
                out.linear[b] = d;
                size[b] = n;
            }
            Some(p) if p < b => {
                let o = length([0, 1, 2].map(|k| bone.joint[k] - bones[p].joint[k]));
                let shift = length(magnitude(l.shift));
                out.joint[b] = out.joint[p] + out.linear[p] * o + size[p] * shift;
                out.linear[b] = out.linear[p] * n + d;
                size[b] = size[p] * n;
            }
            _ => return None,
        }
    }
    Some(out)
}

/// Each vertex's rest position, how far it may stray down and up each axis
/// (as offsets from its rest position, the first at most 0), and whether
/// a given bone moves it: what [`bound`] grows its box by and checks the
/// chains with.
fn vertices(model: &Model, s: &Strays, mut each: impl FnMut(V3, [V3; 2], &dyn Fn(usize) -> bool)) {
    let bones = &model.bones;
    let away = |b: usize, y: [f64; 3]| {
        let j = bones[b].joint;
        s.joint[b] + s.linear[b] * length([y[0] - j[0], y[1] - j[1], y[2] - j[2]])
    };
    for part in &model.parts {
        for (i, y) in part.mesh.positions.iter().enumerate() {
            match &part.skin {
                Skin::Rigid { bone } => {
                    let r = away(*bone, *y);
                    let [lo, hi] = s.root;
                    each(*y, [lo.map(|v| v - r), hi.map(|v| v + r)], &|b| b == *bone);
                }
                Skin::Skinned { joints, weights } => {
                    let (js, ws) = (joints[i], weights[i]);
                    let (mut r, mut sum) = (0.0, 0.0);
                    for k in 0..4 {
                        if ws[k] != 0.0 {
                            r += ws[k].abs() * away(js[k] as usize, *y);
                            sum += ws[k];
                        }
                    }
                    let r = r + (sum - 1.0).abs() * length(*y);
                    // The root's translation, carried by weights summing to
                    // `sum`.
                    let [lo, hi] = s.root;
                    let carried = |k: usize| {
                        let (a, b) = (sum * lo[k], sum * hi[k]);
                        (a.min(b), a.max(b))
                    };
                    let moved = |b: usize| (0..4).any(|k| ws[k] != 0.0 && js[k] as usize == b);
                    each(
                        *y,
                        [
                            [0, 1, 2].map(|k| carried(k).0 - r),
                            [0, 1, 2].map(|k| carried(k).1 + r),
                        ],
                        &moved,
                    );
                }
            }
        }
    }
}

/// The box; see the module documentation. `None` when the skeleton is not
/// in parent-first order, a scale could go below 0, or a value is
/// not finite, when [`super::Model::bound`] falls back to the reach box.
pub(super) fn bound(model: &Model) -> Option<Bounds> {
    let base = slot_limits(model)?;
    let chains = match &model.motion.floor {
        FloorRule::Planted(rule) => rule.chains.as_slice(),
        FloorRule::Lift => &[],
    };
    // The chains whose turn the box allows, found again until none is
    // added.
    let mut turned = vec![false; chains.len()];
    let (mut lo, mut hi) = loop {
        let mut limits = base.clone();
        for (chain, _) in chains.iter().zip(&turned).filter(|(_, t)| **t) {
            limits[chain.bones[0]].angle += CHAIN_TURN * DEG;
        }
        let s = strays(model, &limits)?;
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        let mut lowest = vec![f64::INFINITY; chains.len()];
        vertices(model, &s, |y, [down, up], moved| {
            for k in 0..3 {
                lo[k] = lo[k].min(y[k] + down[k]);
                hi[k] = hi[k].max(y[k] + up[k]);
            }
            for (c, chain) in chains.iter().enumerate() {
                if !turned[c] && chain.bones.iter().any(|b| moved(*b)) {
                    lowest[c] = lowest[c].min(y[1] + down[1]);
                }
            }
        });
        let mut added = false;
        for (c, low) in lowest.iter().enumerate() {
            // Within the rounding room below, as the rule's own check is
            // made on posed vertices.
            if !turned[c] && *low < -FLOOR_GIVE + 1e-9 {
                turned[c] = true;
                added = true;
            }
        }
        if !added {
            break (lo, hi);
        }
    };
    if matches!(model.motion.floor, FloorRule::Lift) {
        hi[1] += (-lo[1]).max(0.0);
    }
    // Room for rounding, in this sum and in posing: far more than either.
    let slack = 1e-9 * (1.0 + lo.iter().chain(&hi).fold(0.0_f64, |a, v| a.max(v.abs())));
    lo = lo.map(|v| v - slack);
    hi = hi.map(|v| v + slack);
    let finite = lo.iter().chain(&hi).all(|v| v.is_finite());
    (finite && (0..3).all(|k| lo[k] <= hi[k])).then_some(Bounds { lo, hi })
}

#[cfg(test)]
mod tests;
