//! Materials from the 2D colours, with a finish from the palette recipe and
//! the gloss byte.

use avatar_svg::wild::layout::{Layout, Topology};

use crate::model::{Emission, Finish, Material};

/// The finish range of each palette recipe, by recipe index: highlight
/// strength and sharpness at gloss 0 and at gloss 1, then the grazing
/// darkening and the shadow depth. They run from soft vinyl to matte,
/// starting from the small robots' vinyl (strength 0.12 to 0.2, sharpness
/// 28 to 40, grazing 0.3, shadow 0.45): the pastel and cream recipes are a
/// softer vinyl, the saturated toy recipe a glossier one, the dark recipe
/// a satin and the earthy recipe nearly matte.
pub const GLOSS: [([f64; 2], [f64; 2], f64, f64); 6] = [
    // pastel analogous
    ([0.08, 0.16], [24.0, 36.0], 0.25, 0.4),
    // pastel complement
    ([0.08, 0.16], [24.0, 36.0], 0.25, 0.4),
    // toy saturated
    ([0.14, 0.24], [30.0, 44.0], 0.3, 0.45),
    // dark gravitas
    ([0.1, 0.18], [26.0, 38.0], 0.3, 0.4),
    // muted earthy
    ([0.03, 0.08], [12.0, 20.0], 0.35, 0.45),
    // cream + accents
    ([0.1, 0.18], [26.0, 38.0], 0.28, 0.42),
];

/// The finish of palette recipe `recipe` at `gloss` (0 to 1), from
/// [`GLOSS`]; a recipe past the table takes the robots' vinyl.
pub fn finish(recipe: usize, gloss: f64) -> Finish {
    let lerp = |[a, b]: [f64; 2]| a + (b - a) * gloss;
    match GLOSS.get(recipe) {
        Some(&(specular, shininess, edge, dark)) => {
            Finish::from_values("wild", lerp(specular), lerp(shininess), edge, 0.0, dark)
        }
        None => Finish::new("vinyl", gloss).expect("vinyl is a preset"),
    }
}

/// The materials: the body's first, then one per distinct layered limb
/// fill in limb order, and for each limb of the layout the index of its
/// material (the body's for a welded limb).
pub(super) fn materials(layout: &Layout, gloss: f64) -> (Vec<Material>, Vec<usize>) {
    let finish = finish(layout.recipe(), gloss);
    // The 2D strokes the body and every layered limb in one outline colour.
    let ink = layout.colours().outline.color;
    let material = |name, colour| Material::new(name, colour, finish, Emission::None).with_ink(ink);
    let mut list = vec![material("body", layout.colours().body.color)];
    let name = if layout.topology() == Topology::LayeredAccent {
        "accent"
    } else {
        "limb"
    };
    let mut of_limb = Vec::new();
    for limb in layout.limbs() {
        if limb.welded {
            of_limb.push(0);
            continue;
        }
        let colour = limb.fill.color;
        let index = match list.iter().skip(1).position(|m| m.base == colour) {
            Some(i) => i + 1,
            None => {
                list.push(material(name, colour));
                list.len() - 1
            }
        };
        of_limb.push(index);
    }
    (list, of_limb)
}
