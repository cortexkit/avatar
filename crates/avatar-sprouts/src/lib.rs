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
//! exactly what version 1 draws, except that bit 0 of byte 16,002 picks the
//! colours: today's (0), or the TOG colours (1) that `avatar_svg::wild::tog`
//! describes, with the body taken from the classic creature's palette
//! table. A stored row names its version, and each version keeps drawing
//! what it drew when it shipped.

mod body;
mod creature;
mod face;
mod geometry;
mod growth;
mod limits;
mod maths;
mod mood;
mod organs;
mod palette;
mod reader;
mod render;
mod roots;
mod skin;

use avatar_svg::wild::tog::TogColour;
use avatar_svg::wild::Scheme;
use avatar_svg::{Mood, RenderTree, Rgb};

pub use crate::reader::GENOME_LEN;

/// The creature type this crate draws.
pub const TYPE: &str = "creature.sprouts";

/// Draws a genome in one mood, on the 240-unit canvas with no background,
/// as version 1 draws it: in today's colours, whatever bytes 16,000 to
/// 16,002 hold.
///
/// This is the generator itself, with no type or version routing.
pub fn render_tree(genome: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    let creature = creature::creature(genome, version_1_tog(genome));
    render::render(&creature, mood_index(mood))
}

/// Draws a genome in one mood as version 2 draws it: exactly the creature
/// [`render_tree`] draws, in the colours bit 0 of byte 16,002 picks
/// ([`Scheme::of_genome`]).
///
/// When the bit is 0, the colours are today's, and the tree is the version
/// 1 tree. When it is 1, they are the TOG colours: the body from the classic
/// creature's palette table, and the other colours from that body's hue and
/// the wild colour recipe nearest it (`avatar_svg::wild::tog` describes the
/// rules). The cheeks are then made from the body colour and drawn
/// see-through. No other bit of bytes 16,000 to 16,002 changes the tree. The
/// arguments mean what they mean for [`render_tree`].
pub fn render_tree_v2(genome: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    let tog = match Scheme::of_genome(genome) {
        Scheme::Today => None,
        Scheme::Tog => Some(TogColour::from_hue_bytes(genome[161], genome[162])),
    };
    let creature = creature::creature(genome, tog);
    render::render(&creature, mood_index(mood))
}

/// The TOG colours version 1 draws in: none, so today's colours. With the
/// `experimental-colour-schemes` feature, the colour-scheme preview can ask
/// for the TOG colours instead, through its per-thread setting (see
/// `avatar_svg::colour_scheme`).
#[cfg(feature = "experimental-colour-schemes")]
fn version_1_tog(genome: &[u8; GENOME_LEN]) -> Option<TogColour> {
    avatar_svg::colour_scheme::tog_colour(genome[161], genome[162])
}

/// The TOG colours version 1 draws in: none, so today's colours.
#[cfg(not(feature = "experimental-colour-schemes"))]
fn version_1_tog(_genome: &[u8; GENOME_LEN]) -> Option<TogColour> {
    None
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
    let c = creature::creature(genome, version_1_tog(genome));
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
