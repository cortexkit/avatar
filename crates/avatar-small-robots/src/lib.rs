//! The `creature.small-robots` avatar type.
//!
//! Every genome becomes a little machine: a painted hull that carries the
//! face, often a small chassis under it, running gear, arms that end in a
//! tool, and the antennae, bolts, panels, rivets and lights a small working
//! machine has. The hull takes the body colour the genome's `creature.wild`
//! has. Each mood poses the same machine again.
//!
//! This began as a port of a JavaScript design ("the reference" in this
//! crate's comments), which lives in the authors' private experiments
//! repository. The port read the same genes, built the same parts and drew
//! the same shapes. Version 1 was then refined in Rust after the port, so it
//! no longer matches the reference exactly: a few of its rules were changed
//! so that no genome draws a part that reads as clothing or a household
//! object, or a face that does not read. The fidelity harness in
//! `scripts/fidelity/` compares drawings with the reference, so it describes
//! the port, not the current drawing.
//!
//! Generation uses only arithmetic, `sqrt`, `floor` and rounding, with sine
//! and cosine from `avatar_svg::wild::math`, so every platform draws the
//! same tree.
//!
//! # Versions
//!
//! Version 1 ([`render_tree`]) paints every robot in today's colours, built
//! from wild's colour recipes. Version 2 ([`render_tree_v2`]) draws what
//! version 1 draws, except in two ways. Bit 0 of byte 16,002 picks the
//! colours: today's (0), or the TOG colours (1) that `avatar_svg::wild::tog`
//! describes, with the hull painted the body colour from the classic
//! creature's palette table and the cheeks made from it. And a waiting robot
//! keeps its resting mouth where version 1 opens it in a small o. Version 3
//! ([`render_tree_v3`]) draws what version 2 draws in every mood but
//! Blocked, which reads as worried waiting rather than anger.
//! [`decode`], and the [`layout::Layout`] built from what it returns,
//! describe the version 1 robot; [`decode_v2`] describes the version 2 one
//! and [`decode_v3`] the version 3 one.
//! A stored row names its version, and each version keeps drawing what it
//! drew when it shipped.
//!
//! # Layout and layers
//!
//! [`layout::Layout::new`] reads the fitted parts of a decoded [`Creature`]
//! without applying the 240-unit picture fit. The layout gives rest geometry
//! and the resolved mood poses in robot units, with negative y pointing up.
//! [`Creature::face_layer`], [`Creature::stalk_eye_layer`],
//! [`Creature::head_marks`], [`Creature::chassis_marks`] and
//! [`Creature::chest_layer`] draw separate,
//! transparent trees. Each layer gives the origin of its square canvas in
//! the original drawing frame, so it can be projected back without scaling.
//!
//! ```
//! use avatar_small_robots::{decode, render_tree, Mood, GENOME_LEN};
//!
//! let genome = [7_u8; GENOME_LEN];
//! let robot = decode(&genome);
//! assert_eq!(robot.plan, "pod");
//! let tree = render_tree(&genome, Mood::Happy, None);
//! assert_eq!(tree.canvas, 240);
//! assert!(!tree.primitives.is_empty());
//! ```

mod arms;
mod body;
mod draw;
mod face;
mod face_draw;
mod gear;
mod geom;
mod grow;
mod hull;
mod kit;
pub mod layout;
mod marks;
mod mood;
mod parts;
mod robot;
#[cfg(test)]
mod tests;

pub use avatar_svg::{Mood, RenderTree, Rgb};
pub use face::{MouthKind, Tech};
pub use mood::{mood_name, MOODS};

use avatar_svg::wild::tog::TogColour;
use avatar_svg::wild::Scheme;

use crate::mood::Version;

/// The length of the stored genome this type reads: the same 16,384 bytes
/// `creature.wild` reads.
pub const GENOME_LEN: usize = 16_384;

/// The size, in pixels, whose detail [`render_tree`] draws when it is not
/// told a size.
pub const FULL_DETAIL_PX: u32 = 256;

/// What a genome builds: the robot's discrete traits, named as the
/// reference names them, and everything needed to draw it.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Creature {
    /// The assembly plan: `pod`, `chibi`, `neck` or `stack`.
    pub plan: &'static str,
    /// The shape of the head's hull.
    pub hull: &'static str,
    /// The shape of the chassis, for every plan but a pod.
    pub chassis: Option<&'static str>,
    /// How the head is joined to the chassis, for every plan but a pod.
    pub neck: Option<&'static str>,
    /// The face unit. A screen the head has no room for becomes two lenses.
    pub face: Tech,
    /// For a screen: whether it is a pale panel, and the shape of its eyes.
    pub screen: Option<(bool, &'static str)>,
    /// What carries the mouth.
    pub mouth: MouthKind,
    /// What stands on top of the head.
    pub top: &'static str,
    /// What is bolted to the sides of the head.
    pub side: &'static str,
    /// How the arms are built.
    pub arms: &'static str,
    /// The tool on the right arm, and on the left one.
    pub hand: &'static str,
    pub hand_left: &'static str,
    /// The running gear.
    pub gear: &'static str,
    /// What is set into the chassis, or into a pod's hull.
    pub chest: &'static str,
    /// What trails behind: `none`, `cable` or `pipe`.
    pub back: &'static str,
    /// The metal of the limbs and fittings.
    pub metal: &'static str,
    /// Which of creature.wild's palette recipes the body colour comes from:
    /// 0 pastel, 2 vivid, 3 dark, 4 muted.
    pub palette_recipe: u8,
    /// The body colour, exactly as creature.wild resolves it.
    pub body: Rgb,
    robot: robot::Robot,
}

/// Builds the robot a stored genome describes, as version 1 draws it: in
/// today's colours, whatever bytes 16,000 to 16,002 hold.
pub fn decode(genome: &[u8; GENOME_LEN]) -> Creature {
    decode_in(genome, None, Version::V1)
}

/// Builds the robot a stored genome describes as version 2 draws it: the
/// robot [`decode`] builds, in the colours bit 0 of byte 16,002 picks
/// ([`Scheme::of_genome`]): today's when the bit is 0, the TOG colours
/// (`avatar_svg::wild::tog` gives their rules) when it is 1, and waiting
/// with its resting mouth where version 1 opens it in a small o. Its
/// [`Creature::render_tree`] is the tree [`render_tree_v2`] draws, so a 3D
/// build of version 2 reads its parts and colours from it.
pub fn decode_v2(genome: &[u8; GENOME_LEN]) -> Creature {
    decode_in(genome, picked_tog(genome), Version::V2)
}

/// Builds the robot a stored genome describes as version 3 draws it: the
/// robot [`decode_v2`] builds, blocked as worried waiting rather than anger
/// ([`render_tree_v3`] describes it). Its [`Creature::render_tree`] is the
/// tree [`render_tree_v3`] draws.
pub fn decode_v3(genome: &[u8; GENOME_LEN]) -> Creature {
    decode_in(genome, picked_tog(genome), Version::V3)
}

/// Builds the robot a stored genome describes as version 4 draws it: the
/// robot [`decode_v3`] builds, with the same parts, counts and colours,
/// grown from more of the genome ([`render_tree_v4`] describes how). Its
/// [`Creature::render_tree`] is the tree [`render_tree_v4`] draws.
pub fn decode_v4(genome: &[u8; GENOME_LEN]) -> Creature {
    decode_in(genome, picked_tog(genome), Version::V4)
}

/// The TOG colours bit 0 of byte 16,002 picks, or `None` for today's.
fn picked_tog(genome: &[u8; GENOME_LEN]) -> Option<TogColour> {
    match Scheme::of_genome(genome) {
        Scheme::Today => None,
        Scheme::Tog => Some(TogColour::from_hue_bytes(genome[161], genome[162])),
    }
}

/// Builds the robot a stored genome describes, painted in the TOG colours
/// `tog` when it is set and in today's colours when it is `None`, with the
/// moods of `version`.
fn decode_in(genome: &[u8; GENOME_LEN], tog: Option<TogColour>, version: Version) -> Creature {
    let c = robot::creature(genome, tog, version);
    Creature {
        plan: c.plan,
        hull: c.head.kind,
        chassis: c.body_kind,
        neck: c.neck.as_ref().map(|n| n.kind),
        face: c.f.tech,
        screen: c.f.screen.as_ref().map(|_| (c.f.lcd, c.f.eye_style)),
        mouth: c.f.mouth.kind,
        top: c.top,
        side: c.side,
        arms: c.arms.style,
        hand: c.arms.hand,
        hand_left: c.arms.hand_l,
        gear: c.gear.kind,
        chest: c.chest.kind,
        back: c.back,
        metal: kit::METAL_NAMES[c.p.metal_kind],
        palette_recipe: c.p.recipe,
        body: c.p.body,
        robot: c,
    }
}

impl Creature {
    /// Draws the robot in `mood`. `detail_px` is the width in pixels the
    /// tree will be drawn at: smaller drawings leave out fine detail and
    /// keep lines about a pixel wide, as the reference does. `None` draws
    /// the detail of a [`FULL_DETAIL_PX`] drawing.
    pub fn render_tree(&self, mood: Mood, detail_px: Option<u32>) -> RenderTree {
        // The reference treats a size of 0 as its own 240-unit frame.
        let size = match detail_px {
            None => FULL_DETAIL_PX,
            Some(0) => 240,
            Some(n) => n,
        };
        robot::render(&self.robot, mood, f64::from(size))
    }
}

/// Draws the robot a stored genome describes in `mood`, at the detail of a
/// drawing `detail_px` pixels wide (see [`Creature::render_tree`]), as
/// version 1 draws it: in today's colours, whatever bytes 16,000 to 16,002
/// hold.
pub fn render_tree(genome: &[u8; GENOME_LEN], mood: Mood, detail_px: Option<u32>) -> RenderTree {
    decode(genome).render_tree(mood, detail_px)
}

/// Draws the robot a stored genome describes in `mood` as version 2 draws
/// it: the robot [`render_tree`] draws, at every detail size, in the colours
/// bit 0 of byte 16,002 picks ([`Scheme::of_genome`]), and waiting with its
/// resting mouth.
///
/// When the bit is 0, the colours are today's. When it is 1, they are the
/// TOG colours: the hull's paint is the body colour from the classic
/// creature's palette table, its shades and the colours made from the paint
/// follow that body's hue, saturation and lightness and the wild colour
/// recipe nearest it, and the cheeks are made from the body colour and drawn
/// more see-through (`avatar_svg::wild::tog` describes the rules). No other
/// bit of bytes 16,000 to 16,002 changes the tree.
///
/// In every mood but Waiting, the drawing is version 1's in those colours,
/// so with the bit at 0 it is the version 1 tree. A waiting robot whose
/// temper does not pick the closed arc opens its mouth in a small o at
/// version 1; at version 2 it keeps the mouth it draws in the neutral mood,
/// with Waiting's eyes, brows and pose. The arguments mean what they mean
/// for [`render_tree`].
pub fn render_tree_v2(genome: &[u8; GENOME_LEN], mood: Mood, detail_px: Option<u32>) -> RenderTree {
    decode_v2(genome).render_tree(mood, detail_px)
}

/// Draws the robot a stored genome describes in `mood` as version 3 draws
/// it: version 2's tree in every mood but Blocked, at every detail size and
/// in the same colours.
///
/// Versions 1 and 2 draw Blocked as anger: knit brows, chevron or glaring
/// eyes, a zigzag or grimace, clenched fists or a shrug, red error lights
/// with rays, an anger mark and steam. Version 3 draws it as worried
/// waiting: lids lowered about a third with their outer ends a little
/// lower, brows raised at their inner ends, milder than Sad's, a small flat
/// mouth, eyes glancing aside, arms at rest, amber lights and no mark,
/// steam or rays, on a robot that sags a little. The arguments mean what
/// they mean for [`render_tree`].
pub fn render_tree_v3(genome: &[u8; GENOME_LEN], mood: Mood, detail_px: Option<u32>) -> RenderTree {
    decode_v3(genome).render_tree(mood, detail_px)
}

/// Draws the robot a stored genome describes in `mood` as version 4 draws
/// it: version 3's robot, with every part version 3 picks, in the same
/// colours and moods, grown from more of the genome.
///
/// Version 3 reads fewer than two hundred bits, so its parts repeat. Version
/// 4 keeps every choice version 3 makes and shapes each part with genes of
/// its own, read from bytes 2,048 to 3,071: the outlines of the hulls, the
/// necks, arms, hands and running gear, the fittings on top, at the sides
/// and behind, the housings round the eyes, and the panels of the hull.
/// Many robots differ a little between left and right, and a few are plainly
/// lopsided ([`avatar_svg::wild::lopsided`]). The arguments mean what they
/// mean for [`render_tree`].
pub fn render_tree_v4(genome: &[u8; GENOME_LEN], mood: Mood, detail_px: Option<u32>) -> RenderTree {
    decode_v4(genome).render_tree(mood, detail_px)
}
