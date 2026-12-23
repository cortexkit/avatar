//! The `creature.sprouts` avatar type.
//!
//! A sprout is a small plant creature: a body that is a plant organ (a
//! bulb, a seed, a tuber, a gourd, a cactus column and so on) with a face on
//! it, shoots that grow out of it, and roots it stands on. The body takes
//! the colour `creature.wild` gives the same genome; every other gene is
//! read from byte 1,024 on.
//!
//! Shoots grow from an L-system whose rules the genome writes, and a turtle
//! turns the grown strings into stems, leaves, flowers, fruit, thorns and
//! tendrils. Each mood draws the same grown plant in another posture: it
//! wilts, perks up, opens or closes its flowers, folds its leaves for the
//! night, bristles.
//!
//! This began as a port of a JavaScript design ("the reference" in this
//! crate's comments), which lives in the authors' private experiments
//! repository. Version 1 was then refined in Rust, after the port, so that
//! every genome draws a readable creature: it no longer matches the
//! reference exactly. The fidelity harness in `scripts/fidelity/` compares
//! the reference with the port as it was first written, not with the
//! current drawing. Generation uses `f64` arithmetic, square roots and
//! rounding only, with sine and cosine from `avatar_svg::wild::math`, in
//! the reference's operation order where the two still agree: the discrete
//! choices that depend on geometry come out the same on every platform.
//!
//! [`render_tree`] draws a genome in one mood. It draws the same tree at
//! every output size: the reference changes nothing but the size of its
//! picture.
//!
//! # Versions
//!
//! Version 1 ([`render_tree`]) draws every creature in today's colours,
//! built from wild's colour recipes. Version 2 ([`render_tree_v2`]) draws
//! what version 1 draws, except in two ways. Bit 0 of byte 16,002 picks the
//! colours: today's (0), or the TOG colours (1) that `avatar_svg::wild::tog`
//! describes, with the body taken from the classic creature's palette
//! table. And a waiting sprout keeps its own resting mouth where version 1
//! opens it in a small o. Version 3 ([`render_tree_v3`]) draws what version
//! 2 draws in every mood but Blocked, which reads as stuck and waiting on
//! something rather than as anger. Version 4 ([`render_tree_v4`]) grows the
//! sprout version 3 draws from far more of its genome. A stored row names
//! its version, and each
//! version keeps drawing what it drew when it shipped.

mod body;
mod creature;
mod face;
mod geometry;
mod grow;
mod growth;
pub mod layout;
mod limits;
mod maths;
mod mood;
mod organs;
mod palette;
mod reader;
mod render;
mod roots;
mod skin;

use crate::mood::Version as Drawn;
use avatar_svg::wild::tog::TogColour;
use avatar_svg::wild::Scheme;
use avatar_svg::{Mood, RenderTree, Rgb};

pub use crate::body::BODY_KINDS;
pub use crate::layout::Version;
pub use crate::reader::GENOME_LEN;

/// The creature type this crate draws.
pub const TYPE: &str = "creature.sprouts";

/// Draws a genome in one mood, on the 240-unit canvas with no background,
/// as version 1 draws it: in today's colours, whatever bytes 16,000 to
/// 16,002 hold.
///
/// This is the generator itself, with no type or version routing.
pub fn render_tree(genome: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    let creature = creature::creature(genome, None, Drawn::V1);
    render::render(&creature, mood_index(mood))
}

/// Draws a genome in one mood as version 2 draws it: the creature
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
/// the mouth in a small o; version 2's keeps the mouth the sprout draws in
/// the neutral mood, with Waiting's eyes, brows and posture. The arguments
/// mean what they mean for [`render_tree`].
pub fn render_tree_v2(genome: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    render_at(genome, mood, Drawn::V2)
}

/// Draws a genome in one mood as version 3 draws it: version 2's tree in
/// every mood but Blocked, in the same colours.
///
/// Versions 1 and 2 draw Blocked as anger: knit brows, gritted teeth, lids
/// tilted down toward the nose, and a plant that spreads and bristles.
/// Version 3 draws it as waiting on something: worried brows, the lids
/// lowered about a third and tilted down toward the outside, a small flat
/// pressed mouth, eyes glancing aside, and a calm plant that sags a little.
/// The arguments mean what they mean for [`render_tree`].
pub fn render_tree_v3(genome: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    render_at(genome, mood, Drawn::V3)
}

/// Draws a genome in one mood as version 4 draws it: the sprout version 3
/// draws, in the same colours and with the same moods, grown from far more
/// of its genome.
///
/// Version 3 draws every leaf of a plant alike, and picks its body, stems
/// and roots from a few numbers. Version 4 keeps every choice version 3
/// makes and also reads bytes 2,048 to 3,071: the body's outline has its own
/// curve, every leaf, stem, root, petal and thorn its own shape, and the
/// marks on the skin their own course. Bytes 2,048 and 2,051 say how
/// lopsided the sprout is (`avatar_svg::wild::lopsided`); at strength 0 its
/// body is exactly its own mirror image. The arguments mean what they mean
/// for [`render_tree`].
pub fn render_tree_v4(genome: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    render_at(genome, mood, Drawn::V4)
}

/// Draws a genome in one mood at version 2 or later, in the colours bit 0
/// of byte 16,002 picks.
fn render_at(genome: &[u8; GENOME_LEN], mood: Mood, version: Drawn) -> RenderTree {
    let tog = match Scheme::of_genome(genome) {
        Scheme::Today => None,
        Scheme::Tog => Some(TogColour::from_hue_bytes(genome[161], genome[162])),
    };
    let creature = creature::creature(genome, tog, version);
    render::render(&creature, mood_index(mood))
}

fn mood_index(mood: Mood) -> usize {
    match mood {
        Mood::Neutral => 0,
        Mood::Working => 1,
        Mood::Happy => 2,
        Mood::Waiting => 3,
        Mood::Blocked => 4,
        Mood::Sad => 5,
        Mood::Sleepy => 6,
    }
}

/// What the plant's shoots bear, over all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bears {
    pub leaves: bool,
    pub flowers: bool,
    pub fruit: bool,
    pub thorns: bool,
    pub tendrils: bool,
}

/// The discrete traits a genome decodes to, named as the reference names
/// them.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Sprout {
    /// The body kind, one of `bulb`, `seed`, `tuber`, `gourd`, `pumpkin`,
    /// `cone`, `column`, `taproot`, `pod`, `rosette`, `berry` and `bush`.
    pub body: &'static str,
    /// creature.wild's palette recipe: 0 pastel, 2 vivid, 3 dark, 4 muted.
    pub recipe: u8,
    /// The family of greens the leaves are drawn in.
    pub foliage: &'static str,
    /// The body colour, as creature.wild gives it.
    pub body_rgb: Rgb,
    /// The shoots, by place: `apex` (a stem on top that continues the
    /// body), `stalk` (the stalk a fruit hung from), `ear` or `arm` (a
    /// mirrored pair), and `tail`.
    pub shoots: Vec<&'static str>,
    pub bears: Bears,
    /// How many lobes ring a rosette.
    pub lobes: Option<u32>,
    pub leaf_form: Option<&'static str>,
    pub flower_form: Option<&'static str>,
    pub fruit_form: Option<&'static str>,
    pub roots: &'static str,
    pub coat: &'static str,
    pub skin: &'static str,
    /// `two`, `one` or `three` eyes.
    pub eye_plan: &'static str,
    pub eye_style: &'static str,
    pub mouth: &'static str,
}

/// Decodes a genome into the discrete traits of the creature version 1
/// draws.
pub fn decode(genome: &[u8; GENOME_LEN]) -> Sprout {
    let c = creature::creature(genome, None, Drawn::V1);
    Sprout {
        body: c.b.kind.name(),
        recipe: c.p.recipe,
        foliage: palette::FOLIAGE[c.p.foliage],
        body_rgb: c.p.body,
        shoots: c.s.iter().map(|s| s.name.name()).collect(),
        bears: Bears {
            leaves: c.has.l,
            flowers: c.has.u,
            fruit: c.has.k,
            thorns: c.has.t,
            tendrils: c.has.c,
        },
        lobes: c.lobes.as_ref().map(|x| x.n),
        leaf_form: c.o.leaf.map(|l| l.form.name),
        flower_form: c.o.flower.map(|f| f.form),
        fruit_form: c.o.fruit.map(|f| f.form),
        roots: roots::ROOT_LAYOUTS[c.rt.layout],
        coat: c.k.kind,
        skin: c.skin.kind,
        eye_plan: c.f.plan,
        eye_style: c.f.style,
        mouth: c.f.mouth,
    }
}

impl Sprout {
    /// Whether one of the shoots grows at `place`.
    pub fn grows(&self, place: &str) -> bool {
        self.shoots.contains(&place)
    }
}
