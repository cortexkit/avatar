//! The way a flat, axis-aligned face faces at rest: the pixel finish's
//! per-vertex data. A mesh made of flat quads that each face along one
//! model axis, such as a voxel model's exposed faces, can carry it for
//! every vertex, so a renderer can colour each face by its rest direction
//! without looking at the posed geometry.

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
}
