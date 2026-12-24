//! The shadow a creature's 2D drawing lays on the ground, in model units.

use avatar_small_robots::Rgb;
use avatar_svg::wild::layout::GroundShadow as Drawn;

/// The ground shadow of a creature's neutral 2D drawing: one ellipse of one
/// colour, seen level from the front as the drawing shows it. A renderer
/// makes a disc on the floor of it, as wide as the ellipse and as deep as
/// the creature needs, that never looks flatter than the ellipse.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GroundShadow {
    /// The ellipse's middle, x and y in the front plane. The drawings put
    /// it a little below the feet, so y is under the floor.
    pub centre: [f64; 2],
    /// Its radii across and up.
    pub radii: [f64; 2],
    /// Its sRGB colour.
    pub colour: Rgb,
    /// Its opacity under the creature at rest: everywhere, or at its middle
    /// when it is `soft`.
    pub opacity: f64,
    /// Whether its opacity falls from the middle to nothing at the rim, in
    /// proportion to the share of the radius, instead of ending at a hard
    /// edge.
    pub soft: bool,
}

impl GroundShadow {
    /// The shadow `drawn`, in drawing units, of a creature built at `scale`
    /// model units a drawing unit, whose drawing stands on the point
    /// `feet`: its axis across and the line its feet touch. A 3D body may be
    /// cut flat a little above that line, and its shadow then lies as far
    /// under the cut as the drawing's lies under its feet.
    pub(crate) fn new(drawn: Drawn, scale: f64, feet: [f64; 2]) -> Self {
        Self {
            centre: [
                scale * (drawn.centre.0 - feet[0]),
                scale * (feet[1] - drawn.centre.1),
            ],
            radii: [scale * drawn.radii.0, scale * drawn.radii.1],
            colour: drawn.colour,
            opacity: drawn.opacity,
            soft: drawn.soft,
        }
    }
}
