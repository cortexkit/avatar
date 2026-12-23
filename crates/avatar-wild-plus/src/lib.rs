//! The `creature.wild-plus` avatar type.
//!
//! A stored 16,384-byte genome becomes the render tree that draws a
//! `creature.wild-plus` creature: the wild body as the head, a body plan that
//! adds more masses (a torso, segments, lobes, a long neck, tentacles or
//! legs) welded into one mirror-symmetric silhouette, limbs of many kinds, a
//! crest, a tail and feet, a coat on the outline, a hide pattern, a belly, a
//! face and a mood. Bytes 0..255 keep the meaning the wild type gives them;
//! everything new is read from byte 1024 onward.
//!
//! This began as a port of a JavaScript design ("the reference" in this
//! crate's comments), which lives in the authors' private experiments
//! repository. The port followed the reference's arithmetic in the same
//! order, so its discrete choices matched exactly and its drawings matched
//! to the pixel tolerance of the comparison in `scripts/fidelity/`. Version 1
//! was then refined in Rust after the port, while no stored creature used it
//! yet, so that every random genome draws a creature that reads as one:
//! rules that made parts read as clothing or objects, faces too small to
//! read, or parts drawn in the wrong order were changed. Version 1 therefore
//! no longer matches the reference exactly, and the fidelity harness in
//! `scripts/fidelity/` describes the port, not the current drawing. Comments
//! that compare a rule with the reference describe the port.
//!
//! Masses are composed in "model space", the unit-less ring coordinates of
//! the wild body (x right, y down, the head's ring centre at the origin).
//! The finished creature is fitted into the 240-unit frame of the canvas,
//! and everything after the fit works in frame units.
//!
//! Geometry uses `f64` with only basic arithmetic, `sqrt` and the shared
//! polynomial sine and cosine of `avatar_svg::wild::math`, so every platform
//! draws the same tree.
//!
//! # Versions
//!
//! Version 1 ([`render_tree`]) draws every creature in today's colours,
//! built from wild's colour recipes. Version 2 ([`render_tree_v2`]) draws
//! exactly what version 1 draws, except that bit 0 of byte 16,002 picks the
//! colours: today's (0), or the TOG colours (1) that `avatar_svg::wild::tog`
//! describes, with the body taken from the classic creature's palette
//! table. Version 3 ([`render_tree_v3`]) draws what version 2 draws in
//! every mood but Blocked, which reads as worried waiting rather than anger.
//! Version 4 ([`render_tree_v4`]) keeps version 3's choices, colours and
//! moods, and grows the shapes of the body and its parts from more of the
//! genome (the `grow` module).
//! A stored row names its version, and each version keeps drawing what it
//! drew when it shipped.

mod anatomy;
mod body;
mod coat;
mod creature;
mod draw;
mod face;
mod face_draw;
mod genes;
mod geom;
mod grow;
mod ink;
pub mod layout;
mod mood;
mod palette;
mod parts;
mod render;
mod surface;

use avatar_svg::wild::tog::TogColour;
use avatar_svg::wild::{Scheme, GENOME_LEN};
use avatar_svg::{Mood, RenderTree, Rgb};

pub use anatomy::{CRESTS, TAILS};
pub use body::PLANS;
pub use coat::COATS;
pub use face::{EYE_PLANS, EYE_STYLES, MOUTH_PLANS};
pub use layout::Layout;
pub use mood::Version;
pub use palette::SCHEMES;
pub use parts::LIMB_KINDS;
pub use surface::SURFACES;

/// The discrete choices one genome decodes to: what the creature is made
/// of, before it is drawn in a mood.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Creature {
    /// The body plan, one of [`PLANS`].
    pub plan: &'static str,
    /// The anatomy in the order it was built: one note for the body plan's
    /// masses, the limb kinds (`"2 pairs of horn, antenna"`), a crest
    /// (`"comb crest"`), arms, a tail and feet.
    pub anatomy: Vec<String>,
    /// The coat on the outline, one of [`COATS`].
    pub coat: &'static str,
    /// The hide pattern, one of [`SURFACES`].
    pub surface: &'static str,
    /// The second pattern a pebbled hide carries, one of [`SURFACES`].
    pub surface_second: &'static str,
    /// The patterns drawn, then the belly's kind where it has one.
    pub surface_notes: Vec<String>,
    /// The wild palette recipe: 0 pastel, 2 vivid, 3 dark, 4 muted.
    pub recipe: u32,
    /// The colour scheme index into [`SCHEMES`].
    pub scheme: usize,
    /// Where the eyes are, one of [`EYE_PLANS`].
    pub eye_plan: &'static str,
    /// How the eyes are drawn, one of [`EYE_STYLES`].
    pub eye_style: &'static str,
    /// The mouth plan, one of [`MOUTH_PLANS`].
    pub mouth: &'static str,
    /// The nose: 0 none, 1 dot, 2 triangle, 3 oval, 4 nostrils, 5 ball.
    pub nose: usize,
    /// The resolved body colour.
    pub body: Rgb,
}

/// Decodes a genome into the creature version 1 draws.
pub fn decode(bytes: &[u8; GENOME_LEN]) -> Creature {
    let c = creature::creature(bytes, None, Version::V1);
    Creature {
        plan: PLANS[c.b.plan],
        anatomy: c.b.notes.clone(),
        coat: COATS[c.coat_kind],
        surface: SURFACES[c.surface.kind],
        surface_second: SURFACES[c.surface.second],
        surface_notes: c.surface.notes.clone(),
        recipe: c.w.recipe,
        scheme: c.p.scheme,
        eye_plan: EYE_PLANS[c.face.eye_plan],
        eye_style: EYE_STYLES[c.face.style],
        mouth: MOUTH_PLANS[c.face.mouth_plan],
        nose: c.face.nose,
        body: c.p.body,
    }
}

/// Draws one genome in one mood on the 240-unit canvas with no background,
/// as version 1 draws it: in today's colours, whatever bytes 16,000 to
/// 16,002 hold.
///
/// `detail_px` is the size the drawing will be shown at. This type draws the
/// same tree at every size, so it is accepted for a uniform generator
/// signature and otherwise ignored. The ground shadow is the only primitive
/// with `Role::GroundShadow`.
pub fn render_tree(bytes: &[u8; GENOME_LEN], mood: Mood, detail_px: Option<u32>) -> RenderTree {
    let _ = detail_px;
    render::render(&built(bytes, Version::V1), mood)
}

/// Draws one genome in one mood as version 2 draws it: the creature
/// [`render_tree`] draws, in the colours bit 0 of byte 16,002 picks
/// ([`Scheme::of_genome`]), and waiting with its own resting mouth.
///
/// When the bit is 0, the colours are today's. When it is 1, they are the
/// TOG colours: the body from the classic creature's palette table, and the
/// other colours from that body's hue and the wild colour recipe nearest it
/// (`avatar_svg::wild::tog` describes the rules). The cheeks are then made
/// from the body colour and drawn see-through. No other bit of bytes 16,000
/// to 16,002 changes the tree.
///
/// In every mood but Waiting, the drawing is version 1's in those colours,
/// so with the bit at 0 it is the version 1 tree. Version 1's Waiting opens
/// the mouth in a small oval o; version 2's keeps the mouth the creature
/// draws in the neutral mood, with Waiting's eyes, brows and posture. The
/// arguments mean what they mean for [`render_tree`].
pub fn render_tree_v2(bytes: &[u8; GENOME_LEN], mood: Mood, detail_px: Option<u32>) -> RenderTree {
    let _ = detail_px;
    render::render(&built(bytes, Version::V2), mood)
}

/// Draws one genome in one mood as version 3 draws it: version 2's tree in
/// every mood but Blocked, in the same colours.
///
/// Versions 1 and 2 draw Blocked as anger: knit brows, lids tilted down
/// toward the nose, a grimace and a fume over the head. Version 3 draws it
/// as worried waiting: brows whose inner ends rise, a little less than
/// Sad's, lids lowered about a third and tilted down toward the outside, a
/// small flat mouth, eyes glancing aside, and no fume. The posture is
/// version 2's. The arguments mean what they mean for [`render_tree`].
pub fn render_tree_v3(bytes: &[u8; GENOME_LEN], mood: Mood, detail_px: Option<u32>) -> RenderTree {
    let _ = detail_px;
    render::render(&built(bytes, Version::V3), mood)
}

/// Draws one genome in one mood as version 4 draws it: version 3's creature,
/// grown from more of its genome.
///
/// Every choice version 3 makes stays: the plan, the kinds and number of
/// limbs, eyes and marks, the colours, and what each mood does. The shapes
/// are its own, from genes in bytes 3,072 to 4,095, and some creatures are
/// lopsided. The arguments mean what they mean for [`render_tree`].
pub fn render_tree_v4(bytes: &[u8; GENOME_LEN], mood: Mood, detail_px: Option<u32>) -> RenderTree {
    let _ = detail_px;
    render::render(&built(bytes, Version::V4), mood)
}

/// The creature `version` builds from `bytes`: version 1 in today's
/// colours, later versions in the colours bit 0 of byte 16,002 picks.
fn built(bytes: &[u8; GENOME_LEN], version: Version) -> creature::Built {
    let tog = match (version, Scheme::of_genome(bytes)) {
        (Version::V1, _) | (_, Scheme::Today) => None,
        (Version::V2 | Version::V3 | Version::V4, Scheme::Tog) => {
            Some(TogColour::from_hue_bytes(bytes[161], bytes[162]))
        }
    };
    match version {
        Version::V4 => grow::grown(bytes, tog),
        _ => creature::creature(bytes, tog, version),
    }
}

#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod tests;
