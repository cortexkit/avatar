//! Posing helpers the 3D Sprouts and Knitted toys motion tests share: skin
//! matrices, posed vertices and bones' local transforms, worked out
//! independently of the actor's own floor rule.

// Each test binary uses only part of this module.
#![allow(dead_code)]

use avatar_3d::model::Model;
use avatar_3d::motion::math::{M4, V3};
use avatar_3d::motion::{Actor, Pose};
use avatar_small_robots::Mood;

/// Each bone's skin matrix in `pose`: its pose matrix times its inverse
/// rest matrix, a translation to its joint.
pub fn skins(model: &Model, pose: &Pose) -> Vec<M4> {
    pose.bones
        .iter()
        .zip(&model.bones)
        .map(|(m, b)| {
            let mut s = *m;
            let j = b.joint;
            for r in 0..3 {
                s[12 + r] -= m[r] * j[0] + m[4 + r] * j[1] + m[8 + r] * j[2];
            }
            s
        })
        .collect()
}

pub fn length(v: V3) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Column `k` of a matrix's linear part.
pub fn column(m: &M4, k: usize) -> V3 {
    [m[4 * k], m[4 * k + 1], m[4 * k + 2]]
}

/// A point carried by a matrix.
pub fn apply(m: &M4, p: V3) -> V3 {
    [0, 1, 2].map(|r| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r])
}

/// A direction carried by a matrix's linear part.
pub fn apply_vector(m: &M4, v: V3) -> V3 {
    [0, 1, 2].map(|r| m[r] * v[0] + m[4 + r] * v[1] + m[8 + r] * v[2])
}

/// The inverse of an affine matrix whose linear part is invertible.
pub fn inverse(m: &M4) -> M4 {
    let a = |r: usize, c: usize| m[4 * c + r];
    let det = a(0, 0) * (a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1))
        - a(0, 1) * (a(1, 0) * a(2, 2) - a(1, 2) * a(2, 0))
        + a(0, 2) * (a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0));
    let cof = |r: usize, c: usize| {
        let (r0, r1) = ((r + 1) % 3, (r + 2) % 3);
        let (c0, c1) = ((c + 1) % 3, (c + 2) % 3);
        a(r0, c0) * a(r1, c1) - a(r0, c1) * a(r1, c0)
    };
    let mut inv = [0.0; 16];
    for r in 0..3 {
        for c in 0..3 {
            inv[4 * c + r] = cof(c, r) / det;
        }
    }
    for r in 0..3 {
        inv[12 + r] = -(0..3).map(|c| inv[4 * c + r] * m[12 + c]).sum::<f64>();
    }
    inv[15] = 1.0;
    inv
}

pub fn mul(a: &M4, b: &M4) -> M4 {
    let mut out = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[4 * c + r] = (0..4).map(|k| a[4 * k + r] * b[4 * c + k]).sum();
        }
    }
    out
}

/// A bone's local transform in `pose`.
pub fn local(model: &Model, pose: &Pose, bone: usize) -> M4 {
    match model.bones[bone].parent {
        Some(p) => mul(&inverse(&pose.bones[p]), &pose.bones[bone]),
        None => pose.bones[bone],
    }
}

/// The posed position of vertex `v` of part `part`.
pub fn posed(model: &Model, skins: &[M4], part: usize, v: usize) -> V3 {
    let p = &model.parts[part];
    p.skin.pose(v, p.mesh.positions[v], skins)
}

/// The lowest posed vertex of the parts `parts` of `model`.
pub fn lowest(model: &Model, skins: &[M4], parts: impl Iterator<Item = usize>) -> f64 {
    parts
        .flat_map(|i| (0..model.parts[i].mesh.positions.len()).map(move |v| (i, v)))
        .map(|(i, v)| posed(model, skins, i, v)[1])
        .fold(f64::INFINITY, f64::min)
}

/// The pose of `model` held in `mood`, with the idle off.
pub fn held(model: &Model, mood: Mood) -> Pose {
    Actor::new(model, mood).without_idle().evaluate(0.0)
}

/// Whether a bone's matrix is its rest matrix, a translation to its joint.
pub fn at_rest(model: &Model, pose: &Pose, bone: usize) -> bool {
    let m = &pose.bones[bone];
    let j = model.bones[bone].joint;
    let want = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, j[0], j[1], j[2], 1.0,
    ];
    m.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-12)
}

/// The box of every posed vertex of `model` in `pose`.
pub fn posed_box(model: &Model, pose: &Pose) -> ([f64; 3], [f64; 3]) {
    let skins = skins(model, pose);
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for (i, part) in model.parts.iter().enumerate() {
        for v in 0..part.mesh.positions.len() {
            let p = posed(model, &skins, i, v);
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    (lo, hi)
}
