//! Tests through the C API: every exported function, called as a C host
//! calls it, on stages over the stage crate's fake renderer, which needs no
//! GPU. Robots build inline (`BuildMode::Inline`), inside the render call
//! that first needs them, so what each frame shows never depends on wall
//! time or thread scheduling. Tests that need a GPU adapter are ignored.

mod commands;
mod create;
mod errors;
mod panics;
mod reads;
mod render;
mod support;
mod values;
