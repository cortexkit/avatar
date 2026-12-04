//! A Wild creature's skinned parts as a tap sees them: groups of triangles,
//! each with a box that holds every one of its vertices as a pose blends
//! it.
//!
//! A Wild body is one skinned part, so the robots' rule (each part's rest
//! box moved by every bone that weighs on it) would swell it past its
//! silhouette whenever a limb turns. Instead each triangle goes to the bone
//! its vertices' weights favour most and to a cell of the part's front, and
//! each such group is tested against its own box. Every frame publishes a
//! cheap box per group that holds its exact box ([`Group::coarse`]); a tap
//! that lands in one poses that group's vertices with their full blend
//! ([`Group::exact`]) and tests the box round them, so a tap gives the
//! answer exact posing gives without every frame posing every vertex.

use std::collections::{BTreeMap, HashSet};

use avatar_3d::mesh::Mesh;
use avatar_3d::motion::math::{m_apply, M4};

use super::Bounds;

/// The cells across the larger of a Wild part's rest width and height its
/// triangle groups are split into. Measured in the mixed plaza of 42 (the
/// stage's GPU tests), with one cell the group of a round body's trunk
/// bone is one box, whose corners claim about 1.6 times the body's
/// silhouette; with three, some creatures with thin or slanted parts still
/// claim up to 1.6 times; with six, every one of the 21 Wild creatures
/// there claims at most about 1.45 times, at rest and at its reactions'
/// peaks.
pub(super) const TAP_CELLS: f64 = 6.0;

/// A skinned vertex's joints, weights and rest position.
type Weighted = ([u32; 4], [f64; 4], [f64; 3]);

/// The triangles of a Wild creature's skinned part that one bone's weights
/// favour most and whose rest centres lie in one cell of the part's front.
#[derive(Debug)]
pub(super) struct Group {
    /// Each bone some vertex of the group gives a weight to, with the
    /// centre and half extent of the box round the rest positions of the
    /// vertices that do.
    bones: Vec<(usize, [f64; 3], [f64; 3])>,
    /// The group's vertices, each once.
    vertices: Vec<Weighted>,
    /// The vertices whose weights are not all at least 0 or do not add up
    /// to 1, which the bones' boxes do not hold: indices into `vertices`.
    loose: Vec<usize>,
}

impl Group {
    /// The groups of a skinned part. Each triangle goes to the bone its
    /// three vertices' weights add up to the most for, a tie going to the
    /// lower bone index, and to the square cell, a [`TAP_CELLS`]-th of the
    /// larger of the part's rest width and height across, that its rest
    /// centre's x and y lie in.
    pub fn of(mesh: &Mesh, joints: &[[u32; 4]], weights: &[[f64; 4]]) -> Vec<Self> {
        let mut rest = Bounds::EMPTY;
        for p in &mesh.positions {
            rest.hold(*p);
        }
        let size = (rest.hi[0] - rest.lo[0]).max(rest.hi[1] - rest.lo[1]) / TAP_CELLS;
        let mut groups: BTreeMap<(u32, [i64; 2]), Vec<u32>> = BTreeMap::new();
        let mut sums: Vec<(u32, f64)> = Vec::with_capacity(12);
        for tri in &mesh.triangles {
            sums.clear();
            for &v in tri {
                for (j, w) in joints[v as usize].iter().zip(&weights[v as usize]) {
                    if *w == 0.0 {
                        continue;
                    }
                    match sums.iter_mut().find(|(b, _)| b == j) {
                        Some((_, sum)) => *sum += w,
                        None => sums.push((*j, *w)),
                    }
                }
            }
            let Some(&(dominant, _)) = sums
                .iter()
                .min_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)))
            else {
                continue;
            };
            let cell = [0, 1].map(|k| {
                let centre = tri
                    .iter()
                    .map(|v| mesh.positions[*v as usize][k])
                    .sum::<f64>()
                    / 3.0;
                if size > 0.0 {
                    ((centre - rest.lo[k]) / size).floor() as i64
                } else {
                    0
                }
            });
            groups.entry((dominant, cell)).or_default().extend(tri);
        }
        groups
            .into_values()
            .map(|mut indices| {
                indices.sort_unstable();
                indices.dedup();
                Self::new(indices.iter().map(|&i| {
                    let i = i as usize;
                    (joints[i], weights[i], mesh.positions[i])
                }))
            })
            .collect()
    }

    /// A group of these vertices. Copies of one vertex along a seam, with
    /// the same joints, weights and position, are kept once.
    fn new(vertices: impl Iterator<Item = Weighted>) -> Self {
        let mut seen = HashSet::new();
        let mut kept = Vec::new();
        let mut boxes: Vec<(usize, Bounds)> = Vec::new();
        let mut loose = Vec::new();
        for (js, ws, v) in vertices {
            if !seen.insert((js, ws.map(f64::to_bits), v.map(f64::to_bits))) {
                continue;
            }
            let convex =
                ws.iter().all(|w| *w >= 0.0) && (ws[0] + ws[1] + ws[2] + ws[3] - 1.0).abs() < 1e-12;
            if convex {
                for (j, w) in js.iter().zip(&ws) {
                    if *w == 0.0 {
                        continue;
                    }
                    let bone = *j as usize;
                    match boxes.iter_mut().find(|(b, _)| *b == bone) {
                        Some((_, b)) => b.hold(v),
                        None => {
                            let mut b = Bounds::EMPTY;
                            b.hold(v);
                            boxes.push((bone, b));
                        }
                    }
                }
            } else {
                loose.push(kept.len());
            }
            kept.push((js, ws, v));
        }
        let bones = boxes
            .into_iter()
            .map(|(bone, b)| {
                let centre = [0, 1, 2].map(|k| 0.5 * (b.lo[k] + b.hi[k]));
                let half = [0, 1, 2].map(|k| 0.5 * (b.hi[k] - b.lo[k]));
                (bone, centre, half)
            })
            .collect();
        Self {
            bones,
            vertices: kept,
            loose,
        }
    }

    /// Where a vertex lies in a pose with skin matrices `skins`: the sum
    /// of its weights times the points its bones carry it to, as
    /// [`avatar_3d::model::Skin::pose`] places it.
    fn pose((joints, weights, v): &Weighted, skins: &[M4]) -> [f64; 3] {
        let mut p = [0.0; 3];
        for (j, w) in joints.iter().zip(weights) {
            let q = m_apply(&skins[*j as usize], *v);
            for k in 0..3 {
                p[k] += w * q[k];
            }
        }
        p
    }

    /// The box round every vertex of the group as posed with its full
    /// blend, in a pose with skin matrices `skins`.
    pub fn exact(&self, skins: &[M4]) -> Bounds {
        let mut bounds = Bounds::EMPTY;
        for vertex in &self.vertices {
            bounds.hold(Self::pose(vertex, skins));
        }
        bounds
    }

    /// A box that holds [`Self::exact`], worked out without posing each
    /// vertex: the box round the boxes of each bone's vertices carried by
    /// that bone, and the loose vertices posed. A vertex whose weights are
    /// at least 0 and add up to 1, as the four strongest a model's skin
    /// keeps do, lies among the points its bones carry it to, each in its
    /// bone's carried box. The box is widened by far more than the rounding
    /// of posing a vertex, so it holds the exact box to the last bit.
    pub fn coarse(&self, skins: &[M4]) -> Bounds {
        let mut bounds = Bounds::EMPTY;
        for (bone, centre, half) in &self.bones {
            let m = &skins[*bone];
            let c = m_apply(m, *centre);
            for k in 0..3 {
                let extent =
                    m[k].abs() * half[0] + m[4 + k].abs() * half[1] + m[8 + k].abs() * half[2];
                bounds.lo[k] = bounds.lo[k].min(c[k] - extent);
                bounds.hi[k] = bounds.hi[k].max(c[k] + extent);
            }
        }
        for &i in &self.loose {
            bounds.hold(Self::pose(&self.vertices[i], skins));
        }
        for k in 0..3 {
            let slack = 1e-9 * (1.0 + bounds.lo[k].abs().max(bounds.hi[k].abs()));
            bounds.lo[k] -= slack;
            bounds.hi[k] += slack;
        }
        bounds
    }
}
