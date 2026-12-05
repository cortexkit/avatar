//! Avatar creatures in 3D as plain data, for a renderer to draw.
//!
//! Nothing here touches a GPU. Every result is plain data: f64 vertex
//! attributes, u32 triangle indices and flags, so a renderer in any language
//! can take over the drawing alone. Geometry uses only the operations IEEE 754
//! makes exact on every platform (`+ - * /`, `sqrt`, comparisons, `round`) and
//! the portable sine and cosine of [`avatar_svg::wild::math`], so the same
//! inputs give the same bytes everywhere.
//!
//! [`mesh`] makes the solids the creatures are built from; [`model`] is the
//! one creature model every type builds and every renderer draws;
//! [`robot`] builds the small robots, [`wild`] the Wild creatures,
//! [`wild_plus`] the Wild++ creatures, [`pixel_critters`] the Pixel
//! critters, [`sprouts`] the Sprouts and [`knitted_toys`] the Knitted toys
//! from their 2D types, [`inflated`] holds the steps every type whose body
//! is inflated from a 2D outline shares, and [`motion`] poses a model.

mod gesture;
pub mod inflated;
pub mod knitted_toys;
pub mod mesh;
pub mod model;
pub mod motion;
pub mod pixel_critters;
pub mod robot;
pub mod sprouts;
pub mod wild;
pub mod wild_plus;
