//! Version 4's parts: solids of the finished geometry the 2D type hands out
//! ([`avatar_small_robots::layout::GrownLayout`]).
//!
//! The earlier versions' robots repeat, because the builder makes each kind
//! of part from its kind and size alone. Here a part's lines, outlines and
//! profiles come from the 2D drawing's own functions, so a robot in 3D has
//! the hands, wheels and masts of its drawing and no one else's. The
//! builder adds only depth, and never works a shape out from a gene.
//!
//! A bone carries one mesh for each material, whatever details are on it:
//! the bolt at a joint, the bands round an arm and the lugs on a tyre are
//! merged into the part they belong to, so a richer robot takes hardly more
//! draw calls than a plain one.

mod anchor;
pub(super) mod fittings;
pub(super) mod gear;
pub(super) mod headroom;
pub(super) mod limbs;
pub(super) mod shapes;
pub(super) mod taper;
