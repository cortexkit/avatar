//! Materials from the 2D colours, with a finish from the version-1 palette
//! recipe and the gloss byte.

use avatar_svg::wild::GENOME_LEN;
use avatar_svg::Rgb;

use crate::model::{Emission, Finish, Material};

/// The palette recipe version 1 draws a genome in, from byte 160 as the 2D
/// type reads it: 0 pastel, 2 vivid, 4 muted or 3 dark. The gloss range is
/// taken from it at both versions, so version 2's curated-palette colours
/// (`Scheme::Tog`), which swap in another recipe for the colours, never
/// change the gloss.
pub fn recipe(genome: &[u8; GENOME_LEN]) -> usize {
    match genome[160] % 8 {
        0..=2 => 0,
        3 | 4 => 2,
        5 | 6 => 4,
        _ => 3,
    }
}

/// The finish every material of the creature takes: Wild's finish for the
/// version-1 recipe at the gloss ([`crate::wild::finish`]).
pub fn finish(genome: &[u8; GENOME_LEN], gloss: f64) -> Finish {
    crate::wild::finish(recipe(genome), gloss)
}

/// The materials as they are made: the body's first, then one for each
/// other part, in part order. Parts never share a material, so the
/// materials' count and order follow the parts whatever colours the
/// creature is drawn in.
pub(super) struct Materials {
    finish: Finish,
    pub list: Vec<Material>,
}

impl Materials {
    /// The materials of a body coloured `body`, finished as `finish`, with
    /// the outline `ink` round it.
    pub fn new(body: Rgb, finish: Finish, ink: Rgb) -> Self {
        Self {
            finish,
            list: vec![Material::new("body", body, finish, Emission::None).with_ink(ink)],
        }
    }

    /// The index of a new material for a part coloured `colour`, with the
    /// line `ink` the 2D strokes round it, if it strokes one.
    pub fn add(&mut self, colour: Rgb, ink: Option<Rgb>) -> usize {
        let mut material = Material::new("part", colour, self.finish, Emission::None);
        material.ink = ink;
        self.list.push(material);
        self.list.len() - 1
    }
}
