//! The pins of what a model takes from its 2D drawing besides its shape:
//! its border's width, the colour of the border round each material's
//! parts and its ground shadow. Every type's pins example writes them to a
//! file of their own, and its tests check them.

// Each example and its tests use only part of this module.
#![allow(dead_code)]

use avatar_3d::model::{GroundShadow, Model};
use avatar_small_robots::Rgb;

/// The pins file's name in a type's folder under `vectors/`.
pub const FILE: &str = "drawn.tsv";

/// The pins file's comment lines: `what` says which models it has, and
/// `example` is the pins example that writes it.
pub fn header(what: &str, example: &str) -> String {
    format!(
        "# What the 3D models of {what} take from their 2D drawings besides\n\
# their shapes, one line per model: its label; its border's width; its\n\
# ground shadow's middle x and y, radii across and up, sRGB colour,\n\
# opacity and edge; then each material's name and the sRGB colour of the\n\
# border round its parts. Lengths are in model units, each number the 16\n\
# hex digits of its IEEE 754 binary64 bits, and - stands for none. Written\n\
# only by `cargo run -p cortexkit-avatar-3d --example {example} -- --write`."
    )
}

fn bits(v: f64) -> String {
    format!("{:016x}", (v + 0.0).to_bits())
}

fn hex(c: Rgb) -> String {
    format!("{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

fn shadow(s: &GroundShadow) -> String {
    let [x, y] = s.centre.map(bits);
    let [rx, ry] = s.radii.map(bits);
    let edge = if s.soft { "soft" } else { "hard" };
    let (colour, opacity) = (hex(s.colour), bits(s.opacity));
    format!("{x} {y} {rx} {ry} {colour} {opacity} {edge}")
}

/// The pins file's lines without its comments, for each labelled model.
pub fn lines<'a>(built: impl IntoIterator<Item = (&'a str, &'a Model)>) -> Vec<String> {
    let or_none = |s: Option<String>| s.unwrap_or_else(|| "-".to_owned());
    built
        .into_iter()
        .map(|(label, model)| {
            let inks: Vec<String> = model
                .materials
                .iter()
                .map(|m| format!("{}={}", m.name, or_none(m.ink.map(hex))))
                .collect();
            format!(
                "drawn/{label}\t{}\t{}\t{}",
                or_none(model.border.map(bits)),
                or_none(model.ground_shadow.as_ref().map(shadow)),
                inks.join(" ")
            )
        })
        .collect()
}

/// Asserts that `model`'s ground shadow is the ellipse its 2D tree draws,
/// or that neither has one: as wide and as high at the model's scale, and
/// as far to the side of its axis.
pub fn assert_shadow_is_the_trees(label: &str, model: &Model) {
    let picture = model.picture().expect("a built model has its picture");
    let (Some(shadow), Some([x, _, rx, ry])) = (model.ground_shadow, picture.shadow) else {
        assert_eq!(
            model.ground_shadow.is_some(),
            picture.shadow.is_some(),
            "{label}: one of the model and the tree has a ground shadow"
        );
        return;
    };
    let want = [x - picture.origin[0], rx, ry].map(|v| v * picture.scale);
    let got = [shadow.centre[0], shadow.radii[0], shadow.radii[1]];
    // The drawings write coordinates to the tenth of a unit and the scale
    // of the whole to the thousandth.
    let slack = 0.1 * picture.scale;
    assert!(
        got.iter().zip(want).all(|(g, w)| (g - w).abs() <= slack),
        "{label}: the shadow's x and radii are {got:?}, the tree's {want:?}"
    );
}
