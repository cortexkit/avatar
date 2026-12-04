//! Where the body is cut flat to stand on the floor.

use avatar_svg::wild::Layout;

use crate::inflated::ground_cut_of;

/// The canvas y of the ground cut of the creature `layout` describes: its
/// outline's ground cut ([`ground_cut_of`]).
pub fn ground_cut(layout: &Layout) -> f64 {
    ground_cut_of(layout.outline())
}
