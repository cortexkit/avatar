//! The pixel finish's per-vertex data. A mesh made of flat quads that each
//! face along one model axis, such as a voxel model's exposed faces, can
//! carry for every vertex which way its quad faced at rest, where the
//! vertex lies in its quad in voxels, and which of the quad's edges are
//! steps, so a renderer can colour each face by its rest direction and
//! draw lines along the steps without looking at the posed geometry.

/// One of the six directions an axis-aligned face can face at rest, in
/// model space: the front faces +z, the top +y and the right +x, as seen
/// from the front.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// +z, toward the viewer of the front.
    Front,
    /// +y.
    Top,
    /// +x, the viewer's right.
    Right,
    /// −x, the viewer's left.
    Left,
    /// −z.
    Back,
    /// −y.
    Underside,
}

impl Direction {
    /// Every direction, in the order sets of per-direction colours list
    /// them ([`crate::model::DirectionColours`]).
    pub const ALL: [Self; 6] = [
        Self::Front,
        Self::Top,
        Self::Right,
        Self::Left,
        Self::Back,
        Self::Underside,
    ];

    /// This direction's place in [`Self::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// The outward unit normal of a face facing this way.
    pub fn normal(self) -> [f64; 3] {
        match self {
            Self::Front => [0.0, 0.0, 1.0],
            Self::Top => [0.0, 1.0, 0.0],
            Self::Right => [1.0, 0.0, 0.0],
            Self::Left => [-1.0, 0.0, 0.0],
            Self::Back => [0.0, 0.0, -1.0],
            Self::Underside => [0.0, -1.0, 0.0],
        }
    }

    /// The way a face facing this way faces in its mirror image across a
    /// plane of constant x, as [`crate::mesh::mirror_pair`] makes it: left
    /// and right swap, and every other direction stays.
    pub fn mirrored(self) -> Self {
        match self {
            Self::Right => Self::Left,
            Self::Left => Self::Right,
            other => other,
        }
    }
}

/// The pixel finish's data at one vertex, a corner of a flat quad.
///
/// Every vertex of the quad carries the quad's own direction, extent and
/// steps, so a vertex belongs to one quad only. The quad's in-plane axes u
/// and v are the two model axes its plane holds, in the order its builder
/// picks; distances along them are in voxels, from the quad's corner at
/// the low end of both. `at` is this vertex's (u, v), from 0 to `extent`
/// on each axis, so a renderer interpolating it across the quad knows how
/// far each point lies from each of the four edges.
///
/// An edge is a step where the quad meets, across that edge, a face of
/// another direction or nothing: the edge of a convex or a concave corner,
/// or the rim of the surface. It is not a step where the face across it
/// lies in the same plane and faces the same way, whether or not the
/// builder merged the two into one quad. A builder never lets an edge be a
/// step over part of its length only: it splits the quad where that would
/// change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct QuadCorner {
    /// The way the quad faced at rest.
    pub direction: Direction,
    /// This vertex's place in its quad, in voxels along u and v.
    pub at: [u32; 2],
    /// The quad's extent in voxels along u and v.
    pub extent: [u32; 2],
    /// Which of the quad's edges are steps, in the order of
    /// [`Self::edge_distances`]: where u is 0, where u is its extent, where
    /// v is 0 and where v is its extent.
    pub steps: [bool; 4],
}

impl QuadCorner {
    /// This vertex's distance in voxels from each of its quad's four
    /// edges, in the order of [`Self::steps`]: `[u, extent_u − u, v,
    /// extent_v − v]`. Interpolated linearly across the quad they give each
    /// point's distance from each edge. `None` when `at` lies beyond the
    /// extent.
    pub fn edge_distances(&self) -> Option<[u32; 4]> {
        let [u, v] = self.at;
        let [w, h] = self.extent;
        Some([u, w.checked_sub(u)?, v, h.checked_sub(v)?])
    }

    /// The steps as bits: bit k is set when edge k is a step.
    pub fn step_bits(&self) -> u32 {
        self.steps
            .iter()
            .enumerate()
            .map(|(k, step)| u32::from(*step) << k)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions_list_in_order_and_mirror_across_x() {
        for (i, d) in Direction::ALL.into_iter().enumerate() {
            assert_eq!(d.index(), i);
            let n = d.normal();
            let m = d.mirrored().normal();
            assert_eq!(m, [-n[0] + 0.0, n[1], n[2]], "{d:?}");
        }
    }

    #[test]
    fn a_corner_knows_its_distance_from_each_edge() {
        let corner = QuadCorner {
            direction: Direction::Front,
            at: [3, 0],
            extent: [3, 2],
            steps: [true, false, false, true],
        };
        assert_eq!(corner.edge_distances(), Some([3, 0, 0, 2]));
        assert_eq!(corner.step_bits(), 0b1001);
        let beyond = QuadCorner {
            at: [4, 0],
            ..corner
        };
        assert_eq!(beyond.edge_distances(), None);
    }
}
