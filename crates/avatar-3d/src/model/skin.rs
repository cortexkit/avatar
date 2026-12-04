//! How a part follows the skeleton, and where its vertices lie in a pose.

use crate::motion::math::{m_apply, M4};

/// The most bones one vertex of a skinned part blends.
pub const INFLUENCES: usize = 4;

/// How far the weights of a vertex [`strongest`] keeps may sum from one.
pub const WEIGHT_SUM_TOLERANCE: f64 = 1e-12;

/// How a part follows the skeleton.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Skin {
    /// Every vertex follows one bone.
    Rigid {
        /// Index into [`super::Model::bones`].
        bone: usize,
    },
    /// Each vertex blends up to [`INFLUENCES`] bones. Every slot names a
    /// bone of the model: an unused slot holds bone 0 with weight 0, so a
    /// renderer may look a slot's bone up before it weighs it.
    Skinned {
        /// Bone indices, one set per vertex.
        joints: Vec<[u32; 4]>,
        /// Weights summing to one, one set per vertex.
        weights: Vec<[f64; 4]>,
    },
}

impl Skin {
    /// A skinned part's skin from the bones that pull on each of its
    /// vertices: `influences` lists, per vertex in vertex order, (bone
    /// index, weight) pairs, and `positions` gives each vertex's rest
    /// position. Each vertex keeps its four strongest bones
    /// ([`strongest`]). A vertex at the same rest position as an earlier
    /// one, bit for bit, as the copies along a seam or crease are, takes
    /// that vertex's bones and weights, so the copies never part in a
    /// pose.
    ///
    /// # Panics
    ///
    /// Panics when `positions` and `influences` differ in length, and as
    /// [`strongest`] does for a vertex's influences.
    pub fn blended(positions: &[[f64; 3]], influences: &[Vec<(usize, f64)>]) -> Self {
        assert_eq!(
            positions.len(),
            influences.len(),
            "one list of influences per vertex"
        );
        let mut first = std::collections::HashMap::new();
        let mut joints = Vec::with_capacity(positions.len());
        let mut weights = Vec::with_capacity(positions.len());
        for (i, (p, pulls)) in positions.iter().zip(influences).enumerate() {
            let (j, w) = match first.entry(p.map(f64::to_bits)) {
                std::collections::hash_map::Entry::Occupied(e) => {
                    let earlier: usize = *e.get();
                    (joints[earlier], weights[earlier])
                }
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(i);
                    strongest(pulls)
                }
            };
            joints.push(j);
            weights.push(w);
        }
        Self::Skinned { joints, weights }
    }

    /// Where vertex `index` of a part with this skin, at rest position
    /// `rest`, lies in a pose, on the CPU in f64. `skins` holds each bone's
    /// skin matrix `M_j · R_j⁻¹` (its pose matrix times its inverse rest
    /// matrix), in bone order. A rigid part's vertex is carried by its
    /// bone's matrix; a skinned vertex is `Σ w_k · (S_{j_k} · v)` over its
    /// four slots in slot order, each slot's bone carrying the vertex
    /// before its weight scales it, an unused slot included.
    ///
    /// # Panics
    ///
    /// Panics when the skin names a bone past the end of `skins`, or a
    /// skinned part has no vertex `index`.
    pub fn pose(&self, index: usize, rest: [f64; 3], skins: &[M4]) -> [f64; 3] {
        match self {
            Self::Rigid { bone } => m_apply(&skins[*bone], rest),
            Self::Skinned { joints, weights } => {
                let mut p = [0.0; 3];
                for (j, w) in joints[index].iter().zip(&weights[index]) {
                    let q = m_apply(&skins[*j as usize], rest);
                    for k in 0..3 {
                        p[k] += w * q[k];
                    }
                }
                p
            }
        }
    }
}

/// One vertex's [`INFLUENCES`] strongest bones from (bone index, weight)
/// pairs, as a skinned part stores them. A pair whose weight is not
/// greater than zero pulls nothing and is left out, and the weights of
/// one bone are added together. Of what remains, the four largest are
/// kept, a tie going to the lower bone index, largest first, and divided
/// by their sum, so they sum to one within [`WEIGHT_SUM_TOLERANCE`].
/// Unused slots hold bone 0 with weight 0.
///
/// # Panics
///
/// Panics when no weight is greater than zero, when a weight is not
/// finite, or when a bone index does not fit in a u32.
pub fn strongest(influences: &[(usize, f64)]) -> ([u32; 4], [f64; 4]) {
    assert!(
        influences.iter().all(|(_, w)| w.is_finite()),
        "every influence's weight is finite: {influences:?}"
    );
    let mut pulls: Vec<(usize, f64)> = influences
        .iter()
        .copied()
        .filter(|(_, w)| *w > 0.0)
        .collect();
    assert!(
        !pulls.is_empty(),
        "a skinned vertex follows at least one bone: {influences:?}"
    );
    // One entry per bone, in bone order, so the sums do not depend on the
    // order the pairs came in but for pairs of one bone.
    pulls.sort_by_key(|(bone, _)| *bone);
    let mut merged: Vec<(usize, f64)> = Vec::with_capacity(pulls.len());
    for (bone, w) in pulls {
        match merged.last_mut() {
            Some(last) if last.0 == bone => last.1 += w,
            _ => merged.push((bone, w)),
        }
    }
    merged.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    merged.truncate(INFLUENCES);
    let sum: f64 = merged.iter().map(|(_, w)| w).sum();
    let mut joints = [0; 4];
    let mut weights = [0.0; 4];
    for (k, (bone, w)) in merged.into_iter().enumerate() {
        joints[k] = u32::try_from(bone).expect("a bone index fits in a u32");
        weights[k] = w / sum;
    }
    (joints, weights)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A skin matrix that turns by a quarter turn about y and moves by
    /// `t`, so every bone carries a point somewhere different.
    fn carry(t: [f64; 3], turn: bool) -> M4 {
        let mut m = [0.0; 16];
        if turn {
            m[2] = -1.0;
            m[5] = 1.0;
            m[8] = 1.0;
        } else {
            m[0] = 1.0;
            m[5] = 1.0;
            m[10] = 1.0;
        }
        m[12..15].copy_from_slice(&t);
        m[15] = 1.0;
        m
    }

    #[test]
    fn a_vertex_pulled_by_six_bones_keeps_the_four_strongest() {
        // Bone 5 and bone 2 tie at 0.2; bone 1 is given in two pairs that
        // add up to the strongest pull; bone 7's pull is zero and bone 8's
        // negative, so neither counts.
        let pulls = [
            (5, 0.2),
            (3, 0.05),
            (1, 0.25),
            (2, 0.2),
            (4, 0.1),
            (1, 0.15),
            (7, 0.0),
            (8, -0.3),
            (6, 0.15),
        ];
        let (joints, weights) = strongest(&pulls);
        assert_eq!(joints, [1, 2, 5, 6]);
        let sum: f64 = weights.iter().sum();
        assert!((sum - 1.0).abs() <= WEIGHT_SUM_TOLERANCE, "sum {sum}");
        let kept = 0.4 + 0.2 + 0.2 + 0.15;
        for (w, want) in weights.iter().zip([0.4, 0.2, 0.2, 0.15]) {
            assert!((w - want / kept).abs() < 1e-15, "{weights:?}");
        }
        // The order the pairs come in does not matter.
        let mut reversed = pulls;
        reversed.reverse();
        assert_eq!(strongest(&reversed).0, joints);
    }

    #[test]
    fn a_vertex_of_two_bones_leaves_its_unused_slots_on_bone_zero() {
        let (joints, weights) = strongest(&[(4, 1.0), (9, 3.0)]);
        assert_eq!(joints, [9, 4, 0, 0]);
        assert_eq!(weights, [0.75, 0.25, 0.0, 0.0]);
    }

    #[test]
    #[should_panic(expected = "at least one bone")]
    fn a_vertex_with_no_pull_is_refused() {
        let _ = strongest(&[(3, 0.0)]);
    }

    #[test]
    fn copies_at_one_rest_position_take_the_first_copys_weights() {
        let positions = [[0.5, 1.0, 0.0], [0.1, 0.2, 0.3], [0.5, 1.0, 0.0]];
        let influences = vec![
            vec![(1, 0.5), (2, 0.5)],
            vec![(3, 1.0)],
            // A seam copy whose weights came out slightly differently.
            vec![(1, 0.5000001), (2, 0.4999999)],
        ];
        let Skin::Skinned { joints, weights } = Skin::blended(&positions, &influences) else {
            panic!("a blended skin is skinned");
        };
        assert_eq!(joints[2], joints[0]);
        assert_eq!(weights[2].map(f64::to_bits), weights[0].map(f64::to_bits));
        assert_eq!(joints[1], [3, 0, 0, 0]);
    }

    /// Posing a vertex of six pulls, of which four are kept, and a vertex
    /// with unused slots gives `Σ w_j · S_j · v` over the bones each keeps,
    /// worked out here bone by bone.
    #[test]
    fn posing_on_the_cpu_follows_the_skinning_formula() {
        let skins: Vec<M4> = (0..7)
            .map(|b| {
                let f = b as f64;
                carry([0.1 * f, -0.05 * f, 0.02 * f * f], b % 2 == 1)
            })
            .collect();
        let rest = [[0.3, 0.7, -0.2], [-0.4, 0.1, 0.6]];
        let influences = vec![
            vec![(6, 0.1), (1, 0.3), (2, 0.05), (3, 0.25), (4, 0.2), (5, 0.1)],
            vec![(2, 0.6), (5, 0.4)],
        ];
        let skin = Skin::blended(&rest, &influences);
        let Skin::Skinned { joints, weights } = &skin else {
            panic!("a blended skin is skinned");
        };
        assert_eq!(joints[0], [1, 3, 4, 5]);
        assert_eq!(joints[1], [2, 5, 0, 0]);
        for (v, p) in rest.iter().enumerate() {
            let mut want = [0.0; 3];
            for (j, w) in joints[v].iter().zip(&weights[v]) {
                if *w == 0.0 {
                    continue;
                }
                let s = &skins[*j as usize];
                for k in 0..3 {
                    let carried = s[k] * p[0] + s[4 + k] * p[1] + s[8 + k] * p[2] + s[12 + k];
                    want[k] += w * carried;
                }
            }
            let got = skin.pose(v, *p, &skins);
            for k in 0..3 {
                assert!(
                    (got[k] - want[k]).abs() < 1e-12,
                    "vertex {v}: {got:?} {want:?}"
                );
            }
        }
        // A rigid part's vertex follows its one bone.
        let rigid = Skin::Rigid { bone: 3 };
        assert_eq!(rigid.pose(0, rest[0], &skins), m_apply(&skins[3], rest[0]));
    }
}
