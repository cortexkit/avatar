//! Shared pieces for the types whose bodies are inflated from a 2D
//! outline: Wild and Wild++ creatures today, and the types after them that
//! are built the same way.
//!
//! Each piece works in canvas units (x across, y down, z toward the
//! viewer) and knows nothing of any one type: the type passes in its
//! outline, trunk, welded parts and flattening region, its tubes, its
//! drawings and its hand priority, and moves the results to model space
//! itself.
//!
//! - [`inflate_body`] inflates an outline about its trunk, with a depth
//!   floor, a height cap that holds welded parts to their width
//!   ([`scale`]), and a flattening band under a region the type passes in.
//! - [`sweep`] sweeps a tube along a spine and tilts it about its root.
//! - [`sweep_about`], [`thin_spine`] and [`joined`] build a limb whose
//!   tip and root have shapes of their own, a fork among them.
//! - [`Bend`] bends a finished even creature as its 2D bends its drawing, and
//!   [`Carry`] moves a part the 2D moves as one piece, for lopsided
//!   creatures; [`mend`] takes out the folds left in a finished mesh.
//! - [`clip_floor`] cuts a solid where it reaches below the floor, and
//!   [`ground_cut_of`] finds where a body's outline is cut to stand on it.
//! - [`bind`], [`face_set`] and [`talking_faces`] bind and draw a body's
//!   face, front-surface and hide textures from a type's [`Layers`].
//! - [`choose_hand`] and [`anchors`] pick each side's reaction hand from a
//!   priority list the type passes in, and place the anchors.
//! - `front` gives how far a mesh reaches toward the viewer at a plane
//!   point, for laying parts on a body's front or tucking them behind it.
//! - `islands` finds the bits of an inflated mesh that come apart from the
//!   rest of it, so a type can leave out those that touch nothing.

mod bend;
mod body;
pub(crate) mod edges;
mod floor;
pub(crate) mod front;
mod hands;
pub(crate) mod islands;
pub mod scale;
mod textures;
mod tube;

pub(crate) use body::inflate_uneven;

pub use bend::{mend, Bend, Carry};
pub use body::{front_z, half_width, inflate_body, thickness, Body, BodySpec, Silhouette, Welded};
pub use floor::{clip_floor, ground_cut_of, CUT_FALLBACK, CUT_SPAN, FLOOR_SNAP};
pub use hands::{
    anchors, anchors_under, choose_hand, faceless_face, HandCandidate, HandSide, HEAD_TOP_CLEARANCE,
};
pub use textures::{
    bind, bind_with, face_set, overlaps, tag_textured_front, talking_faces, Layers,
};
pub use tube::{joined, sweep, sweep_about, thin_spine, tilt, Hinge, Sweep, Swept};

pub(crate) use edges::Edges;
pub(crate) use scale::smoothstep;
pub(crate) use tube::thinned;
