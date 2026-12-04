//! The knit finish's per-vertex data: where each vertex lies in its part's
//! knitting.

/// Where a vertex lies in the knitting of a crocheted part, which is
/// worked in rounds, one row of stitches each: from a piece's crown, from
/// a tube's tip, or from a flat circle's middle out.
///
/// A round's start and end meet where the angle is 0 and 1, which a
/// renderer reads as the same place. A triangle may span that join, its
/// corners' angles on both sides of it: a renderer takes a triangle whose
/// corners' angles spread over more than half a turn to cross the join,
/// and reads the angles under half a turn one turn further on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KnitCoord {
    /// The vertex's place round its round, in turns from 0 to 1; on a flat
    /// circle, round the circle's middle.
    pub angle: f64,
    /// Its place along the part in rows from where the knitting starts:
    /// row k covers `k ≤ row < k + 1`. A row is the 3D's row height
    /// ([`crate::model::ROW_SCALE`] of the 2D's yarn weight) long along the
    /// surface.
    pub row: f64,
    /// The length of its round, in row heights.
    pub perimeter: f64,
}

impl KnitCoord {
    /// The coordinate's values in the order [`crate::mesh::Mesh::canonical_bytes`]
    /// writes them: angle, row and perimeter.
    pub fn values(&self) -> [f64; 3] {
        [self.angle, self.row, self.perimeter]
    }
}
