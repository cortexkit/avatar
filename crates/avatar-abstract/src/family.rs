//! The families of patterns.

use avatar_svg::wild::GENOME_LEN;

use crate::{
    genes::{self, Genes},
    inks::Inks,
    path::Layer,
};

mod arcs;
mod cells;
mod dots;
mod land;
mod nested;
mod petals;
mod plates;
mod rays;
mod ripples;
mod tiles;
mod waves;
mod weave;

/// Which kind of pattern a genome draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Family {
    Rays,
    Waves,
    Arcs,
    Weave,
    Ripples,
    Dots,
    Plates,
    Land,
    Cells,
    Nested,
    Petals,
    Tiles,
}

impl Family {
    /// Every family, in the order the genome picks them in. The order is
    /// part of version 1.
    pub const ALL: [Family; 12] = [
        Family::Rays,
        Family::Waves,
        Family::Arcs,
        Family::Weave,
        Family::Ripples,
        Family::Dots,
        Family::Plates,
        Family::Land,
        Family::Cells,
        Family::Nested,
        Family::Petals,
        Family::Tiles,
    ];

    pub(crate) fn of_genome(genome: &[u8; GENOME_LEN]) -> Self {
        let [high, low] = [genome[genes::FAMILY], genome[genes::FAMILY + 1]];
        let pick = usize::from(u16::from_be_bytes([high, low]));
        Self::ALL[(pick * Self::ALL.len()) >> 16]
    }

    /// The inks this family prints the genome in.
    pub(crate) fn inks(self, genome: &[u8; GENOME_LEN]) -> Inks {
        Inks::of_genome(genome, self == Family::Land)
    }

    /// The pattern on the ground, first ink first. No line or gap is
    /// thinner than about `least`.
    pub(crate) fn draw(self, genes: Genes, inks: &Inks, least: f64) -> Vec<Layer> {
        match self {
            Family::Rays => rays::draw(genes, inks, least),
            Family::Waves => waves::draw(genes, inks, least),
            Family::Arcs => arcs::draw(genes, inks, least),
            Family::Weave => weave::draw(genes, inks, least),
            Family::Ripples => ripples::draw(genes, inks, least),
            Family::Dots => dots::draw(genes, inks, least),
            Family::Plates => plates::draw(genes, inks, least),
            Family::Land => land::draw(genes, inks, least),
            Family::Cells => cells::draw(genes, inks, least),
            Family::Nested => nested::draw(genes, inks, least),
            Family::Petals => petals::draw(genes, inks, least),
            Family::Tiles => tiles::draw(genes, inks, least),
        }
    }
}
