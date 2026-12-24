//! Materials: each part's 2D fill with the finish of what it is: a
//! soft-vinyl finish for the body and everything woody or fleshy, and
//! softer finishes for leaves and petals.

use avatar_sprouts::layout::Colours;
use avatar_svg::Rgb;

use crate::model::{Emission, Finish, Material};

/// What a part's surface is, which picks its finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Look {
    /// The body, its welded masses, the stems, roots, thorns, fruit and
    /// coat: soft vinyl.
    Vinyl,
    /// Leaves: a softer, broader highlight.
    Leaf,
    /// Petals: matte, with a shallow shadow side.
    Petal,
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// The finish of a `look` at `gloss` (0 to 1, the depth trait).
pub fn finish(look: Look, gloss: f64) -> Finish {
    match look {
        Look::Vinyl => Finish::from_values(
            "vinyl",
            lerp(0.12, 0.2, gloss),
            lerp(28.0, 40.0, gloss),
            0.3,
            0.0,
            0.45,
        ),
        Look::Leaf => Finish::from_values(
            "leaf",
            lerp(0.06, 0.12, gloss),
            lerp(18.0, 28.0, gloss),
            0.25,
            0.0,
            0.4,
        ),
        Look::Petal => Finish::from_values("petal", 0.04, 16.0, 0.2, 0.0, 0.35),
    }
}

/// The materials as they are made: the body's first, then one for each
/// other part, in part order, so the materials' count and order follow the
/// parts whatever colours the creature is drawn in.
pub(super) struct Materials {
    gloss: f64,
    colours: Colours,
    pub list: Vec<Material>,
}

impl Materials {
    /// The materials of a body drawn in `colours` at `gloss`.
    pub fn new(colours: &Colours, gloss: f64) -> Self {
        let body = Material::new(
            "body",
            colours.body,
            finish(Look::Vinyl, gloss),
            Emission::None,
        );
        Self {
            gloss,
            colours: *colours,
            list: vec![body.with_ink(colours.outline)],
        }
    }

    /// The index of a new material for a part coloured `colour` with
    /// `look`, its border in the colour the 2D strokes round that fill.
    pub fn add(&mut self, colour: Rgb, look: Look) -> usize {
        let finish = finish(look, self.gloss);
        self.list.push(
            Material::new("part", colour, finish, Emission::None)
                .with_ink(self.colours.stroke_round(colour)),
        );
        self.list.len() - 1
    }
}
