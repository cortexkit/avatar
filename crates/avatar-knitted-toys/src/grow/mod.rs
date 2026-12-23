//! Version 4: the same toy as version 3, grown from far more of its genome.
//!
//! Version 3 picks most parts from lists and draws each the same every time.
//! Version 4 keeps every choice version 3 makes, every colour and every
//! mood, and reads bytes 2,048 to 3,071 ([`genes`]) to grow the parts
//! instead, in three ways:
//!
//! * **Fine genes.** An amount version 3 reads from a few bits moves in
//!   steps. A new byte moves it by up to half a step either way, so the
//!   steps disappear and the proportions stay.
//! * **Grown curves.** A shape that was a formula of a few numbers gets
//!   knots at fixed places along it, one byte each, smoothed against their
//!   neighbours, and a few broad genes with a longer reach.
//! * **Kinds as places on a scale.** Where kinds differ only in proportion,
//!   genes move the numbers away from the kind's own.
//!
//! A toy may also be lopsided ([`lopsided`]), most a little or not at all.
//!
//! Every shape is worked out when the toy is decoded and built; the drawing
//! code only draws it.

pub mod face;
pub mod genes;
pub mod kept;
pub mod limbs;
pub mod lopsided;
pub mod piece;
pub mod settle;
pub mod sewn;
#[cfg(test)]
mod tests;
pub mod tubes;
pub mod yarn;

use avatar_svg::wild::GENOME_LEN;

use crate::decode::Traits;
use crate::geom::max;
use genes::Genes;
use limbs::Limbs;
use lopsided::Lopsided;
use piece::PieceForm;
use sewn::Sewn;

/// What version 4's genes make of a toy's traits.
#[derive(Clone, Debug)]
pub struct Grown {
    /// The piece that carries the face: a one-piece toy, or a head.
    pub main: PieceForm,
    /// The body of a two-piece toy.
    pub body: PieceForm,
    /// How the toy is bent, or `None` for one that is its own mirror image.
    pub lopsided: Option<Lopsided>,
    /// The ears, horns, arms, legs, feet and the tail.
    pub limbs: Limbs,
    /// The snout and the patches.
    pub sewn: Sewn,
    pub yarn: yarn::YarnForm,
    /// How the main piece's rounds are worked, then the body's.
    pub rounds: [yarn::Rounds; 2],
    pub face: face::FaceForm,
}

/// Reads version 4's genes for a toy whose traits `t` were decoded with
/// their fine genes, and gives the traits their grown forms.
pub fn grow(bytes: &[u8; GENOME_LEN], t: &mut Traits) {
    let region = |at: usize| Genes::new(bytes, at);
    let mut main = PieceForm::read(region(genes::MAIN));
    let mut body = PieceForm::read(region(genes::BODY));
    if t.legs.kind == "legs" {
        if t.stacked { &mut body } else { &mut main }.stand();
    }
    main.apply(&mut t.main);
    if t.stacked {
        // A head taller than it is wide, with the seam round its lower edge,
        // reads as a finger.
        t.main.aspect = max(t.main.aspect, 1.0);
        t.main.a = t.main.aspect * (t.main.b_t + t.main.b_b) / 2.0;
    }
    if let Some(p) = &mut t.body_p {
        body.apply(p);
    }
    t.grown = Some(Box::new(Grown {
        main,
        body,
        lopsided: Lopsided::read(region(genes::LOPSIDED), t.eyes.mount != "face"),
        limbs: limbs::read(bytes, t),
        sewn: sewn::read(bytes),
        yarn: yarn::read(bytes),
        rounds: [0, 24].map(|i| yarn::Rounds::read(region(genes::ROUNDS + i))),
        face: face::read(bytes),
    }));
}
