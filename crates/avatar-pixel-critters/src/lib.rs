//! The `creature.pixel-critters` avatar type.
//!
//! A stored genome becomes a small pixel-art creature on a 24 × 24 grid,
//! like a sprite from a handheld game. The body takes the colour
//! creature.wild gives the same genome (bytes 160 to 162, read exactly as
//! wild reads them); everything else is read from byte 1024 on, bit by bit.
//!
//! This is a port of a JavaScript design ("the reference" in this crate's
//! comments), which lives in the authors' private experiments repository.
//! Version 1 was refined in Rust after the port, so that every genome reads
//! as a creature rather than as one wearing or carrying something, and it no
//! longer matches the reference exactly. The fidelity harness in
//! `scripts/fidelity/` compared the two drawing by drawing: it describes the
//! port, not the current drawing.
//!
//! How a creature is made:
//! 1. A ramp of colours is built round the body colour.
//! 2. The body is one or two lobes whose size, proportions and corners the
//!    genome sets, each rebuilt so its runs of cells change length steadily.
//! 3. Anatomy fills slots: ears, horns or antennae on top, arms or wings at
//!    the sides, legs below, a tail, a coat round the edge.
//! 4. The parts are stacked back to front; a cell is outline where it
//!    touches empty space or a part further back, and the rest is shaded from
//!    the upper left.
//! 5. A face (eyes, lids, brows, mouth) is drawn for each mood with a posture.
//! 6. The creature is fitted into a 24 × 24 frame, and its cells are merged
//!    into rectangles, one group per part.
//!
//! The generator uses only arithmetic, square roots, floor and rounding, so
//! every platform draws the same cells. The tree is a pixel grid
//! ([`RenderTree::pixel_grid`]): a rasterizer draws each cell as whole
//! pixels. The creature draws no ground shadow, so no primitive carries
//! [`avatar_svg::Role::GroundShadow`].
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
//! Version 4 ([`render_tree_v4`]) draws version 3's creature grown: the same
//! kinds and counts of parts in the same colours and poses, with outlines,
//! limbs, markings, shading and small face details of its own, from bytes
//! 2,048 to 3,071, and in about one creature of four a visibly lopsided body.
//! A stored row names its version, and each version keeps drawing what it
//! drew when it shipped.
//!
//! # The grid view
//!
//! [`Creature::grid`] gives a decoded creature at rest as the cells of its
//! neutral sprite, with the part each cell belongs to, every part's whole
//! mask, each mood's pose and each mood's face drawn on its own ([`Grid`]):
//! what a 3D creature is built from. It changes nothing the trees draw.
//! [`decode_v2`] reads the creature version 2 draws, for its grid, and
//! [`decode_v3`] and [`decode_v4`] the creatures versions 3 and 4 draw.
//!
//! ```
//! use avatar_pixel_critters::{render_tree, GENOME_LEN};
//! use avatar_svg::Mood;
//!
//! let tree = render_tree(&[7; GENOME_LEN], Mood::Happy);
//! assert_eq!(tree.pixel_grid, Some(24));
//! assert!(!tree.primitives.is_empty());
//! ```

mod body;
mod compose;
mod face;
mod fit;
mod genes;
mod grid;
mod grow;
mod palette;
mod pattern;
mod render;
mod sprite;
mod view;

use avatar_svg::wild::tog::TogColour;
use avatar_svg::wild::Scheme;
use avatar_svg::{Mood, RenderTree};

pub use genes::{
    Belly, BlockedFace, BodyGenes, BrowGene, Cheeks, CoatGenes, CoatKind, EarDetail, EyePlan,
    EyeStyle, FaceGenes, Genes, LegGenes, LegKind, LidGene, Marks, MouthKind, Muzzle, PatternGenes,
    Plan, Quirk, SideGenes, SideKind, TailGenes, TailKind, Temper, TopGenes, TopKind, WingKind,
};
pub use grid::Corner;
pub use palette::Palette;
pub use render::placed_svg;
pub use sprite::{Car, Pose};
pub use view::{
    Cell, CellRole, FaceCell, FaceFeature, FaceLayer, Grid, GridPart, Level, PartKind, Ramp, Side,
    Slot, TALK_STEPS,
};

/// The avatar type this crate draws.
pub const TYPE: &str = "creature.pixel-critters";
/// The version [`render_tree`] draws. [`render_tree_v2`] draws version 2.
pub const VERSION: u32 = 1;
/// The length of a stored genome.
pub const GENOME_LEN: usize = 16_384;
/// Cells across the finished sprite, and across the tree's pixel grid.
pub const GRID_CELLS: u32 = grid::N as u32;

/// A decoded creature: its genes and its colours.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Creature {
    pub genes: Genes,
    pub palette: Palette,
    bytes: Vec<u8>,
    /// Whether Blocked is drawn as worried waiting, as version 3 draws it,
    /// rather than as anger.
    blocked_waits: bool,
    /// What version 4 grows; `None` in every other version.
    grown: Option<Box<grow::Grown>>,
}

/// How the neutral sprite draws its eyes and mouth, which a small or dark
/// face can change from what the genes ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawnFace {
    /// The eye plan as laid out: one with no room for its eyes is drawn as
    /// `Close`.
    pub eye_plan: EyePlan,
    /// The kind of eye drawn.
    pub eye_kind: EyeStyle,
    /// The kind of mouth drawn.
    pub mouth: MouthKind,
}

/// Reads a genome's genes and colours, as version 1 draws them: in today's
/// colours, whatever bytes 16,000 to 16,002 hold.
pub fn decode(genome: &[u8; GENOME_LEN]) -> Creature {
    decode_in(genome, None, false)
}

/// Reads a genome's genes and colours, as version 2 draws them: in the
/// colours bit 0 of byte 16,002 picks ([`render_tree_v2`] describes them).
/// With the bit clear the creature is the one [`decode`] reads.
pub fn decode_v2(genome: &[u8; GENOME_LEN]) -> Creature {
    decode_in(genome, picked_tog(genome), false)
}

/// Reads a genome's genes and colours, as version 3 draws them: the
/// creature [`decode_v2`] reads, drawing Blocked as worried waiting
/// ([`render_tree_v3`] describes it).
pub fn decode_v3(genome: &[u8; GENOME_LEN]) -> Creature {
    decode_in(genome, picked_tog(genome), true)
}

/// The TOG colours bit 0 of byte 16,002 picks, or `None` for today's.
fn picked_tog(genome: &[u8; GENOME_LEN]) -> Option<TogColour> {
    match Scheme::of_genome(genome) {
        Scheme::Today => None,
        Scheme::Tog => Some(TogColour::from_hue_bytes(genome[161], genome[162])),
    }
}

/// Reads a genome's genes and colours, with the palette built round the TOG
/// colours `tog` when it is set and round today's colours when it is `None`,
/// drawing Blocked as worried waiting when `blocked_waits` is set.
fn decode_in(genome: &[u8; GENOME_LEN], tog: Option<TogColour>, blocked_waits: bool) -> Creature {
    let mut reader = genes::Reader::new(genome);
    let palette = palette::build_palette(&mut reader, tog);
    let genes = genes::read_genes(&mut reader);
    Creature {
        genes,
        palette,
        bytes: genome.to_vec(),
        blocked_waits,
        grown: None,
    }
}

/// Reads a genome's genes and colours, as version 4 draws them: the creature
/// [`decode_v3`] reads, grown from bytes 2,048 to 3,071
/// ([`render_tree_v4`] describes it).
pub fn decode_v4(genome: &[u8; GENOME_LEN]) -> Creature {
    let mut creature = decode_v3(genome);
    let mut grown = Box::new(grow::Grown::read(genome, creature.picks(), &creature.genes));
    let settled = {
        let mut memo = creature.memo();
        memo.grown = Some(&grown);
        grow::frame::settle(&mut memo)
    };
    grown.settled = Some(settled);
    creature.grown = Some(grown);
    creature
}

impl Creature {
    fn memo(&self) -> sprite::Memo<'_> {
        sprite::Memo {
            genes: &self.genes,
            palette: &self.palette,
            bytes: &self.bytes,
            blocked_waits: self.blocked_waits,
            f0: None,
            l0: None,
            marks0: Vec::new(),
            anger: None,
            grown: self.grown.as_deref(),
            calm: grow::frame::Calm::default(),
        }
    }

    /// What the creature's body and face settle on at rest.
    fn picks(&self) -> grow::Picks {
        let mut memo = self.memo();
        let (lim, _, built) = fit::at_rest(&mut memo);
        let built =
            built.unwrap_or_else(|| sprite::build_sprite(&mut memo, Mood::Neutral, lim, None, 0));
        let shows = |group: &str| built.ctx.face.iter().any(|e| e.group == group);
        let marks = built.markings();
        grow::Picks {
            lim,
            cheeks: shows("cheeks"),
            brows: shows("brows"),
            roots: body::roots(&built.ctx),
            marks: marks.get(marks.len() / 2).copied(),
            knobs: built.ctx.parts.iter().any(|p| p.name == "horn-r"),
            layout: memo.l0.expect("the neutral sprite was built"),
            face: memo.f0.expect("the neutral sprite was built"),
        }
    }

    /// The creature in one mood as a render tree.
    pub fn render_tree(&self, mood: Mood) -> RenderTree {
        let mut memo = self.memo();
        let fit = fit::fit(&mut memo, Some(mood));
        let sprite = render::finish(&mut memo, &fit, mood);
        render::tree_of(&sprite, &self.palette)
    }

    /// How the neutral sprite draws its eyes and mouth.
    pub fn drawn_face(&self) -> DrawnFace {
        let mut memo = self.memo();
        let fit = fit::fit(&mut memo, Some(Mood::Neutral));
        let sprite = render::finish(&mut memo, &fit, Mood::Neutral);
        let face = &sprite.built.ctx.f;
        DrawnFace {
            eye_plan: face.plan,
            eye_kind: face.kind,
            mouth: face.mouth.kind,
        }
    }

    /// The creature at rest as a grid of cells, for building it in 3D: the
    /// neutral sprite's cells with their parts, every part's whole mask,
    /// each mood's pose, and each mood's face drawn on its own.
    pub fn grid(&self) -> Grid {
        let mut memo = self.memo();
        let fit = fit::fit(&mut memo, None);
        let sprite = render::finish(&mut memo, &fit, Mood::Neutral);
        Grid::new(self, &fit, sprite)
    }
}

/// Draws a stored genome in one mood, as version 1 draws it: in today's
/// colours, whatever bytes 16,000 to 16,002 hold.
pub fn render_tree(genome: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    decode(genome).render_tree(mood)
}

/// Draws a stored genome in one mood as version 2 draws it: exactly the
/// creature [`render_tree`] draws, in the colours bit 0 of byte 16,002 picks
/// ([`Scheme::of_genome`]).
///
/// When the bit is 0, the colours are today's, and the tree is the version
/// 1 tree. When it is 1, they are the TOG colours: the body from the classic
/// creature's palette table, and the colours built round the body from that
/// body's hue, saturation and lightness and the wild colour recipe nearest
/// it (`avatar_svg::wild::tog` describes the rules). The cheeks are then
/// made from the body colour and mixed into the body cells they sit on. No
/// other bit of bytes 16,000 to 16,002 changes the tree. The arguments mean
/// what they mean for [`render_tree`].
pub fn render_tree_v2(genome: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    decode_v2(genome).render_tree(mood)
}

/// Draws a stored genome in one mood as version 3 draws it: version 2's
/// tree in every mood but Blocked, in the same colours.
///
/// Versions 1 and 2 draw Blocked as anger: an anger mark beside the head,
/// lids and brows slanting down to the nose, gritted teeth, a pout, a frown
/// or squeezed eyes, a body puffed a column wider, arms crossed, ears laid
/// back, a bristling tail and spread wings. Version 3 draws it as worried
/// waiting: lids lowered about a third and a row lower at the outside,
/// brows that follow them so their inner ends sit higher, a small flat
/// mouth, eyes glancing aside, no mark, and the creature standing at rest
/// with its arms hanging. The arguments mean what they mean for
/// [`render_tree`].
pub fn render_tree_v3(genome: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    decode_v3(genome).render_tree(mood)
}

/// Draws a stored genome in one mood as version 4 draws it: the creature
/// [`render_tree_v3`] draws, in the same colours and the same poses, with
/// the shapes of its body and its parts grown from bytes 2,048 to 3,071
/// instead of taken from a few numbers.
///
/// Every kind of part, how many there are, and the kind and size of the eyes
/// stay version 3's. The body's outline walks a cell in or out from row to
/// row; horns, long ears, antennae, arms, legs and tails are walks over cells
/// whose every step the genome gives, and short ears have proportions of
/// their own; markings are patches of a map; and about one creature in four
/// is visibly lopsided. The arguments mean what they mean for [`render_tree`].
pub fn render_tree_v4(genome: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
    decode_v4(genome).render_tree(mood)
}
