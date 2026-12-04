//! Mirror images of meshes across a vertical plane, exact both ways.

use super::{plus_zero, Mesh, MeshError};

/// A mesh and its mirror image across the plane x = `axis`, as a pair of
/// limbs is built from one: the image has a vertex at (2·axis − x, y, z)
/// for each vertex of the mesh at (x, y, z), mirrored normals and
/// projection coordinates, and each triangle's winding reversed so that it
/// still faces out. Pixel-finish data keeps each corner's place in its
/// quad, and a quad facing left or right faces the other way. Knit
/// coordinates keep their row and perimeter and run round the other way,
/// an angle `a` becoming `1 − a`, so seen from outside each stitch's legs
/// keep their sides.
///
/// The reflection is exact both ways: 2·axis − x of each image vertex gives
/// back the first mesh's x, bit for bit. Where rounding 2·axis − x would
/// lose that, the first mesh's x moves to the nearest value that keeps it,
/// by less than one unit in the last place of 2·axis. An x more than three
/// times the axis's distance from x = 0 beyond the axis on the side away
/// from x = 0, or more than twice it on the side toward x = 0, may have no
/// such value, and is an error.
pub fn mirror_pair(mesh: &Mesh, axis: f64) -> Result<[Mesh; 2], MeshError> {
    if !axis.is_finite() {
        return Err(MeshError::NonFinite);
    }
    let twice = 2.0 * axis;
    let mut first = mesh.clone();
    let mut image = mesh.clone();
    for (p, q) in first.positions.iter_mut().zip(&mut image.positions) {
        let mut x = p[0];
        let mut reflected = twice - x;
        if twice - reflected != x {
            x = twice - reflected;
            reflected = twice - x;
            if twice - reflected != x {
                return Err(MeshError::OutOfRange { parameter: "axis" });
            }
        }
        p[0] = x;
        *q = plus_zero([reflected, p[1], p[2]]);
    }
    for n in &mut image.normals {
        *n = plus_zero([-n[0], n[1], n[2]]);
    }
    for p in &mut image.projection {
        p[0] = twice - p[0] + 0.0;
    }
    for corner in image.pixel_finish.iter_mut().flatten() {
        corner.direction = corner.direction.mirrored();
    }
    for knit in image.knit.iter_mut().flatten() {
        knit.angle = 1.0 - knit.angle;
    }
    for t in &mut image.triangles {
        t.swap(1, 2);
    }
    Ok([first, image])
}
