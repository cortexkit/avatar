//! The `creature.folded-paper` avatar type: a small animal, cut from flat
//! paper planes and lit from the upper left.
//!
//! [`render_tree`] draws a stored genome in one mood. [`decode`] describes
//! the animal the genome selects without drawing it.
//!
//! [`scene`] lays out the planes in a 256-unit square. [`colour`] gives each
//! [`tone::Tone`] its colour. The renderer writes the planes as a render tree.

mod animal;
mod body;
pub mod colour;
mod data;
mod decode;
mod ears;
mod genes;
mod geom;
mod head;
mod marks;
mod mood;
mod render;
pub mod scene;
mod skull;
mod tabs;
pub mod tone;

use avatar_svg::{Mood, RenderTree, Rgb};

pub use avatar_svg::wild::GENOME_LEN;

/// The type name a stored row carries.
pub const TYPE: &str = "creature.folded-paper";

/// Mood names used in the corpus and comparison tools.
pub const MOODS: [(&str, Mood); 7] = [
    ("neutral", Mood::Neutral),
    ("working", Mood::Working),
    ("happy", Mood::Happy),
    ("waiting", Mood::Waiting),
    ("blocked", Mood::Blocked),
    ("sad", Mood::Sad),
    ("sleepy", Mood::Sleepy),
];

/// Draws one genome in one mood on the 240-unit canvas with no background.
///
/// The image size does not change the tree.
pub fn render_tree(genome: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    let palette = colour::Palette::of_genome(genome);
    render::tree(&scene::scene(genome, mood, &palette), &palette)
}

/// The discrete traits of a version 1 folded paper animal.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FoldedPaper {
    /// The animal's name in the version 1 list.
    pub animal: &'static str,
    /// The index of the head kind for this animal, counted from zero.
    pub head: usize,
    /// The index of the body pose for this animal, counted from zero.
    pub body: usize,
    /// The marking drawn on the animal, or `none`.
    pub marking: &'static str,
    /// The coat pattern drawn on the animal, or `none`.
    pub coat: &'static str,
    /// The rare trait, if the genome selects one.
    pub rare: Option<&'static str>,
    /// The identity colour before the fur lightness limit changes it.
    pub body_rgb: Rgb,
}

/// Decodes a genome into the discrete traits of the animal version 1 draws.
pub fn decode(genome: &[u8; GENOME_LEN]) -> FoldedPaper {
    decode::description(genome)
}
