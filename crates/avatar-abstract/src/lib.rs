//! The `creature.abstract` avatar type: a round print with an abstract
//! pattern and no face, for people who don't want a creature.
//!
//! The genome picks one of twelve families of patterns ([`Family`]), three
//! to five inks, and every length, count and turn in the pattern. The print
//! always contains the identity colour every other type draws the same
//! genome in. A mood changes the outline of the print, never its pattern or
//! its inks.

mod contour;
mod disc;
mod family;
mod genes;
mod inks;
mod path;
mod render;
#[cfg(test)]
mod tests;

use avatar_svg::{Mood, RenderTree, Rgb};

pub use avatar_svg::wild::GENOME_LEN;
pub use family::Family;

/// The type name a stored row carries.
pub const TYPE: &str = "creature.abstract";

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
/// `detail_px` is the size in pixels the picture is meant for; a small one
/// draws fewer and thicker elements. 0 draws full detail.
pub fn render_tree(genome: &[u8; GENOME_LEN], mood: Mood, detail_px: u32) -> RenderTree {
    let genes = genes::Genes(genome);
    let family = Family::of_genome(genome);
    let inks = family.inks(genome);
    let layers = family.draw(genes, &inks, render::least(detail_px));
    render::tree(&layers, &inks, mood)
}

/// The discrete traits of a version 1 pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Pattern {
    pub family: Family,
    /// The colour of the disc behind the pattern.
    pub ground: Rgb,
    /// The identity colour: the ground, or the first ink on it.
    pub identity: Rgb,
}

/// Decodes a genome into the discrete traits of the pattern version 1 draws.
pub fn decode(genome: &[u8; GENOME_LEN]) -> Pattern {
    let family = Family::of_genome(genome);
    let inks = family.inks(genome);
    Pattern {
        family,
        ground: inks.ground,
        identity: inks.identity,
    }
}
