//! One creature of any type in 3D, built from its genome alone.

use avatar::Mood;
use avatar_3d::model::{BuildOptions, Model, MoodSet};
use avatar_3d::{knitted_toys, pixel_critters, robot, sprouts, wild, wild_plus};
use avatar_svg::wild::Generation;

use crate::GENOME_LEN;

/// The textures' edge in pixels, the largest there is: a page shows one
/// creature large.
pub const TEXTURE_PX: u32 = 512;

/// The size a Knitted toy's faces are drawn for, as large as a page is
/// likely to show one, so that every stitch line is there.
const KNIT_DETAIL_PX: u32 = 480;

/// The types that exist in 3D, each built at its newest version.
#[derive(Clone, Copy)]
pub enum Kind {
    Wild,
    WildPlus,
    Sprouts,
    PixelCritters,
    KnittedToys,
    SmallRobots,
}

/// Whether the type exists in 3D. Drawn heads, folded paper and
/// abstract are drawings only.
pub fn has_3d(avatar_type: &str) -> bool {
    kind(avatar_type).is_some()
}

pub fn kind(avatar_type: &str) -> Option<Kind> {
    Some(match avatar_type {
        "creature.wild" => Kind::Wild,
        "creature.wild-plus" => Kind::WildPlus,
        "creature.sprouts" => Kind::Sprouts,
        "creature.pixel-critters" => Kind::PixelCritters,
        "creature.knitted-toys" => Kind::KnittedToys,
        "creature.small-robots" => Kind::SmallRobots,
        _ => return None,
    })
}

type Layers = Vec<(usize, Vec<u8>)>;

/// The creature with the textures of its face in `mood`.
pub fn build(kind: Kind, genome: &[u8; GENOME_LEN], mood: Mood) -> Result<Model, String> {
    let options = BuildOptions::default()
        .with_texture_px(TEXTURE_PX)
        .with_moods(MoodSet::NONE.with(mood));
    match kind {
        Kind::Wild => wild::build_with(genome, Generation::V6, options).map_err(|e| e.to_string()),
        Kind::WildPlus => wild_plus::build_with(genome, avatar_wild_plus::Version::V4, options)
            .map_err(|e| e.to_string()),
        Kind::Sprouts => sprouts::build_with(genome, avatar_sprouts::Version::V4, options)
            .map_err(|e| e.to_string()),
        Kind::PixelCritters => Ok(pixel_critters::build_with(
            genome,
            pixel_critters::Version::V4,
            options,
        )),
        Kind::KnittedToys => knitted_toys::build_detail(
            genome,
            avatar_knitted_toys::layout::Version::V4,
            options,
            KNIT_DETAIL_PX,
        )
        .map_err(|e| e.to_string()),
        Kind::SmallRobots => Ok(robot::build_at(genome, robot::Version::V4, options)),
    }
}

/// The textures of the face in `mood`, each with its place in the model.
pub fn face_set(kind: Kind, genome: &[u8; GENOME_LEN], mood: Mood) -> Layers {
    let px = TEXTURE_PX;
    match kind {
        Kind::Wild => wild::face_set(genome, Generation::V6, mood, px).unwrap_or_default(),
        Kind::WildPlus => {
            wild_plus::face_set(genome, avatar_wild_plus::Version::V4, mood, px).unwrap_or_default()
        }
        Kind::Sprouts => sprouts::face_set(genome, avatar_sprouts::Version::V4, mood, px),
        Kind::PixelCritters => {
            pixel_critters::face_set(genome, pixel_critters::Version::V4, mood, px)
        }
        Kind::KnittedToys => knitted_toys::face_set(
            genome,
            avatar_knitted_toys::layout::Version::V4,
            mood,
            px,
            KNIT_DETAIL_PX,
        ),
        Kind::SmallRobots => robot::face_set_at(genome, robot::Version::V4, mood, px),
    }
}

/// The textures of the face in `mood` with its mouth half and fully open,
/// each with its place after the model's own textures; none for a face
/// without a mouth.
pub fn talking_faces(kind: Kind, genome: &[u8; GENOME_LEN], mood: Mood) -> Layers {
    let px = TEXTURE_PX;
    match kind {
        Kind::Wild => wild::talking_faces(genome, Generation::V6, mood, px).unwrap_or_default(),
        Kind::WildPlus => wild_plus::talking_faces(genome, avatar_wild_plus::Version::V4, mood, px)
            .unwrap_or_default(),
        Kind::Sprouts => sprouts::talking_faces(genome, avatar_sprouts::Version::V4, mood, px),
        Kind::PixelCritters => {
            pixel_critters::talking_faces(genome, pixel_critters::Version::V4, mood, px)
        }
        Kind::KnittedToys => knitted_toys::talking_faces(
            genome,
            avatar_knitted_toys::layout::Version::V4,
            mood,
            px,
            KNIT_DETAIL_PX,
        ),
        Kind::SmallRobots => robot::talking_faces_at(genome, robot::Version::V4, mood, px),
    }
}
