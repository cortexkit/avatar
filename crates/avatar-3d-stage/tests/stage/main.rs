//! Tests of the stage's scene core through the fake renderer. None needs a
//! GPU; creatures are built once per genome with stand-in pixels, or by
//! the stage's own builder where a test checks the pixels, and held or
//! counted by a test builder.

mod camera;
mod cast;
mod clock;
mod edges;
mod events;
mod faces;
mod fitted;
mod framing;
mod held;
mod knit_tiers;
mod memory;
mod outcomes;
mod pause;
mod picture;
mod plants_toys;
mod plaza;
mod rest;
mod speaking;
mod species;
mod stats;
mod support;
mod threads;
mod turn_in;
mod wild;
