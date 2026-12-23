//! The `creature.drawn-heads` avatar type: a flat, front-facing head drawn in
//! ink, with ears, a neck, eyes with lids, brows, a nose, a mouth, hair,
//! often facial hair, and the lines and spots a face collects with age.
//!
//! This began as a port of a JavaScript design ("the reference" in this
//! crate's comments), which lives in the authors' private experiments
//! repository. Every gene is read where the reference reads it, every value
//! is computed in the reference's operation order, and the render tree holds
//! the same elements in the same painter's order, written to the same
//! precision as the reference's SVG. Version 1 was then refined in Rust
//! after the port, so that random genomes stop drawing parts that read as
//! clothing (a hood of long hair, earmuffs of side hair, a bib of beard) or
//! a box of a bald head, and it no longer matches the reference exactly. The
//! fidelity harness in `scripts/fidelity/` describes the port as it was, not
//! the current drawing. Generation uses only `+ - * /`, `sqrt`, rounding
//! and the shared sine polynomial in [`avatar_svg::wild::math`], so it gives
//! the same tree on every platform.
//!
//! The head reads the same stored 16,384-byte genome as `creature.wild`. Its
//! body colour is the wild body colour (bytes 160 to 162); every other gene
//! is read from byte 1024 on. The reference draws no ground shadow, so no
//! primitive carries [`avatar_svg::Role::GroundShadow`].
//!
//! # Versions
//!
//! Version 1 ([`render_tree`]) draws every head in today's colours, built
//! from wild's colour recipes. Version 2 ([`render_tree_v2`]) draws what
//! version 1 draws, except in two ways. Bit 0 of byte 16,002 picks the
//! colours: today's (0), or the TOG colours (1) that `avatar_svg::wild::tog`
//! describes, with the body colour from the classic creature's palette
//! table worn as skin or as hair. And a head whose temper waits with a
//! small round o keeps its resting mouth instead. Version 3
//! ([`render_tree_v3`]) draws what version 2 draws in every mood but
//! Blocked, which reads as worried waiting rather than anger. Version 4
//! ([`render_tree_v4`]) draws the head version 3 draws, with its parts grown
//! from far more of the genome (bytes 2048 to 3071), and may draw it
//! lopsided, most often only a little. [`decode`] describes the version 1
//! head. A stored row names its version, and each
//! version keeps drawing what it drew when it shipped.

mod beard;
mod creature;
mod face;
mod genes;
mod geom;
mod grow;
mod hair;
mod head;
mod lines;
mod mood;
mod palette;
mod render;

use avatar_svg::wild::tog::TogColour;
use avatar_svg::wild::Scheme;
use avatar_svg::{Mood, RenderTree};

use crate::mood::Version;

pub use avatar_svg::wild::GENOME_LEN;
pub use beard::{Beard, BeardKind};
pub use creature::{decode, Creature, Fit};
pub use face::{Brows, Eyes, Mouth, Nose};
pub use hair::{Hair, HairStyle};
pub use head::{Ears, FaceLayout, Head, Neck};
pub use mood::{mood_name, Marks, Temper, MOODS};
pub use palette::Palette;

/// The type name a stored row carries.
pub const CREATURE_TYPE: &str = "creature.drawn-heads";

/// Draws one genome in one mood on the 240-unit canvas with no background,
/// as version 1 draws it: in today's colours, whatever bytes 16,000 to
/// 16,002 hold.
///
/// `detail_px` is the size in pixels the image will be shown at. Lines are
/// kept about a pixel wide, so they are heavier in frame units at small
/// sizes, and fine detail is left out below 96 px and 56 px. `None` draws
/// what the reference draws at 256 px.
pub fn render_tree(genome: &[u8; GENOME_LEN], mood: Mood, detail_px: Option<u32>) -> RenderTree {
    render::render(&decode(genome), mood, detail_px)
}

/// Draws one genome in one mood as version 2 draws it: the head
/// [`render_tree`] draws, at every detail size, in the colours bit 0 of byte
/// 16,002 picks ([`Scheme::of_genome`]), and waiting with its resting mouth
/// where version 1 opens it in a small o.
///
/// When the bit is 0, the colours are today's. When it is 1, they are the
/// TOG colours: the body colour is the one the classic creature's palette
/// table pairs with the genome's hue bytes, the head takes the wild colour
/// recipe nearest it, and it wears that body colour's hue, saturation and
/// lightness wherever version 1 wears the body colour, as skin or as hair
/// (`avatar_svg::wild::tog` describes the rules). As in version 1, a head
/// whose recipe is the dark one trades a sparse hair style for a fuller
/// one. No other bit of bytes 16,000 to 16,002 changes the tree.
///
/// In every mood but Waiting, the drawing is version 1's in those colours,
/// so with the bit at 0 it is the version 1 tree. One of the four mouths a
/// head's temper can wait with is a small o; at version 2 that head keeps
/// the mouth it draws in the neutral mood, with Waiting's eyes, brows and
/// tilt. The other three are drawn as version 1 draws them. The arguments
/// mean what they mean for [`render_tree`].
pub fn render_tree_v2(genome: &[u8; GENOME_LEN], mood: Mood, detail_px: Option<u32>) -> RenderTree {
    render_at(genome, mood, detail_px, Version::V2)
}

/// Draws one genome in one mood as version 3 draws it: version 2's tree in
/// every mood but Blocked, at every detail size and in the same colours.
///
/// Versions 1 and 2 draw Blocked as anger: knit brows pinched together,
/// lids slanting down to the nose, a grimace, a zigzag or a hard frown, a
/// flushed face, an anger mark and steam. Version 3 draws it as worried
/// waiting: lids lowered about a third with their outer ends a little
/// lower, brows raised at their inner ends, milder than Sad's, eyes
/// glancing aside and a small flat mouth, with no mark, steam or flush. The
/// head is held as version 2 holds it. The arguments mean what they mean
/// for [`render_tree`].
pub fn render_tree_v3(genome: &[u8; GENOME_LEN], mood: Mood, detail_px: Option<u32>) -> RenderTree {
    render_at(genome, mood, detail_px, Version::V3)
}

/// Draws one genome in one mood as version 4 draws it: the head version 3
/// draws, in the same colours and moods, with the same kinds of parts and
/// as many of each, grown from far more of the genome.
///
/// Version 3 draws most parts the same each time it picks them. Version 4
/// also reads bytes 2048 to 2911: the skull's outline gets broad genes and
/// a knot at each of twelve places down its side; the hair a volume profile,
/// a hairline and locks of its own; the ears, the neck, the beard, the nose
/// and the lines of age their own shapes; and the amounts version 3 reads in
/// steps move smoothly. Many heads differ a little between left and right,
/// and a few are plainly lopsided ([`avatar_svg::wild::lopsided`]): the head
/// leans, swells or rises on one side, its hair, ears and beard follow, and
/// its face stays level in the middle of it. Bytes 6144
/// to 6175, 12288 to 12479, 16000 and 16001 do not change the tree. The
/// arguments mean what they mean for [`render_tree`].
pub fn render_tree_v4(genome: &[u8; GENOME_LEN], mood: Mood, detail_px: Option<u32>) -> RenderTree {
    render_at(genome, mood, detail_px, Version::V4)
}

/// Draws one genome in one mood at version 2 or later, in the colours bit 0
/// of byte 16,002 picks.
fn render_at(
    genome: &[u8; GENOME_LEN],
    mood: Mood,
    detail_px: Option<u32>,
    version: Version,
) -> RenderTree {
    let tog = match Scheme::of_genome(genome) {
        Scheme::Today => None,
        Scheme::Tog => Some(TogColour::from_hue_bytes(genome[161], genome[162])),
    };
    render::render(&creature::decode_in(genome, tog, version), mood, detail_px)
}

impl Creature {
    /// Draws this head in one mood; see [`render_tree`].
    pub fn render(&self, mood: Mood, detail_px: Option<u32>) -> RenderTree {
        render::render(self, mood, detail_px)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use avatar_svg::{serialize_tree, Role};

    /// Genomes that reach many branches: a few fixed byte patterns and a
    /// simple deterministic sequence.
    fn genomes() -> Vec<[u8; GENOME_LEN]> {
        let mut out = Vec::new();
        for fill in [0u8, 0x55, 0xaa, 0xff] {
            out.push([fill; GENOME_LEN]);
        }
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        for _ in 0..24 {
            let mut g = [0u8; GENOME_LEN];
            for b in g.iter_mut() {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                *b = (state >> 56) as u8;
            }
            out.push(g);
        }
        out
    }

    #[test]
    fn the_reference_draws_no_ground_shadow_so_no_primitive_has_that_role() {
        for genome in genomes() {
            for mood in MOODS {
                let tree = render_tree(&genome, mood, None);
                assert!(!tree.primitives.is_empty());
                assert!(tree
                    .primitives
                    .iter()
                    .all(|p| p.role != Some(Role::GroundShadow)));
            }
        }
    }

    /// A head whose temper waits with the small round o waits at version 2
    /// with its resting mouth, the one its neutral pose has; a head that
    /// waits with one of the three closed mouths keeps it. Every other part
    /// of every pose, and the head's fit in the frame, is version 1's.
    #[test]
    fn version_2_waits_with_the_resting_mouth_in_place_of_the_o() {
        use crate::face::MouthForm;
        use crate::mood::{Pose, Version};
        let mut rounded = 0;
        for genome in genomes() {
            let v1 = creature::decode_in(&genome, None, Version::V1);
            let v2 = creature::decode_in(&genome, None, Version::V2);
            assert_eq!(format!("{:?}", v2.fit), format!("{:?}", v1.fit));
            for mood in MOODS {
                let p1 = v1.pose(mood);
                let mouth = if mood == Mood::Waiting && p1.mouth.form == MouthForm::O {
                    rounded += 1;
                    v2.pose(Mood::Neutral).mouth
                } else {
                    p1.mouth
                };
                let expected = Pose {
                    mouth,
                    ..p1.clone()
                };
                assert_eq!(
                    format!("{:?}", v2.pose(mood)),
                    format!("{expected:?}"),
                    "{mood:?}"
                );
            }
        }
        assert!(rounded > 0, "no genome waits with the o");
    }

    #[test]
    fn no_detail_size_draws_what_256_px_draws() {
        for genome in genomes().iter().take(6) {
            for mood in MOODS {
                assert_eq!(
                    render_tree(genome, mood, None),
                    render_tree(genome, mood, Some(256))
                );
            }
        }
    }

    #[test]
    fn small_sizes_leave_detail_out() {
        // Below 96 px strands, age lines and freckles go; below 56 px glints
        // and curls go too. A smaller drawing never has more primitives.
        for genome in genomes() {
            for mood in MOODS {
                let large = render_tree(&genome, mood, Some(256)).primitives.len();
                let middle = render_tree(&genome, mood, Some(96)).primitives.len();
                let small = render_tree(&genome, mood, Some(48)).primitives.len();
                assert!(
                    large >= middle && middle >= small,
                    "{large} {middle} {small}"
                );
            }
        }
    }

    #[test]
    fn every_tree_serializes() {
        for genome in genomes() {
            for mood in MOODS {
                let svg = serialize_tree(&render_tree(&genome, mood, None));
                assert!(svg.starts_with(b"<svg"));
            }
        }
    }
}
