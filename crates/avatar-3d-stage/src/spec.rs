//! The cast a host asks for: one row per creature, and how a batch of rows
//! is checked before it reaches the scene.

use std::collections::HashSet;
use std::sync::Arc;

use avatar_3d::pixel_critters::Version as PixelVersion;
use avatar_3d::robot::Version as RobotVersion;
use avatar_knitted_toys::layout::Version as KnittedToysVersion;
use avatar_small_robots::GENOME_LEN;
use avatar_sprouts::Version as SproutsVersion;
use avatar_svg::wild::Generation;
use avatar_wild_plus::Version as WildPlusVersion;

/// The small robots, one of the six creature types the stage draws in 3D.
/// A stored row names its type with this string, the same one
/// `cortexkit-avatar` uses to draw the robot in 2D.
pub const SMALL_ROBOTS: &str = "creature.small-robots";

/// The version of [`SMALL_ROBOTS`] [`CreatureSpec::small_robot`] stores:
/// version 1, today's colours. The stage draws versions 1 to 4, version 2
/// being the same robot in the colours bit 0 of byte 16,002 picks, version 3
/// version 2's robot blocked as worried waiting rather than anger, and
/// version 4 version 3's robot with every part grown from the genome; a row
/// of a later version is refused as an unknown version until 3D supports
/// it.
pub const SMALL_ROBOTS_VERSION: u32 = 1;

/// The versions of [`SMALL_ROBOTS`] the stage draws in 3D, each with the
/// 3D robot version that draws it. This is the one list of them, so a
/// later version joins by an entry here.
const ROBOT_VERSIONS: [(u32, RobotVersion); 4] = [
    (1, RobotVersion::V1),
    (2, RobotVersion::V2),
    (3, RobotVersion::V3),
    (4, RobotVersion::V4),
];

/// The Wild creatures, a creature type the stage draws in 3D: the shipped
/// 2D type of that name, which `cortexkit-avatar` draws in 2D.
pub const WILD: &str = "creature.wild";

/// The versions of [`WILD`] the stage draws in 3D, each with the 2D
/// generation that draws it: version 3; version 4, the same creature in the
/// colours bit 0 of byte 16,002 picks; version 5, version 4's creature
/// blocked as worried waiting rather than anger; and version 6, version 5's
/// creature with every part grown from the genome and some creatures
/// lopsided. This is the one list of them, so a later Wild version joins by
/// an entry here. Rows at Wild versions 1 and 2, which can draw a face
/// beside the middle of a lopsided body, are refused as unknown versions,
/// and the host keeps their 2D picture.
const WILD_GENERATIONS: [(u32, Generation); 4] = [
    (3, Generation::V3),
    (4, Generation::V4),
    (5, Generation::V5),
    (6, Generation::V6),
];

/// The Wild++ creatures, a creature type the stage draws in 3D: the shipped
/// 2D type of that name, which `cortexkit-avatar` draws in 2D.
pub const WILD_PLUS: &str = "creature.wild-plus";

/// The versions of [`WILD_PLUS`] the stage draws in 3D, each with the 2D
/// version whose layout the 3D creature is built from: version 1; version
/// 2, the same creature in the colours bit 0 of byte 16,002 picks; version
/// 3, version 2's creature blocked as worried waiting rather than anger; and
/// version 4, version 3's creature with every part grown from the genome and
/// some creatures lopsided. This is the one list of them.
const WILD_PLUS_VERSIONS: [(u32, WildPlusVersion); 4] = [
    (1, WildPlusVersion::V1),
    (2, WildPlusVersion::V2),
    (3, WildPlusVersion::V3),
    (4, WildPlusVersion::V4),
];

/// The Pixel critters, a creature type the stage draws in 3D: the shipped
/// 2D type of that name, which `cortexkit-avatar` draws in 2D.
pub const PIXEL_CRITTERS: &str = "creature.pixel-critters";

/// The versions of [`PIXEL_CRITTERS`] the stage draws in 3D, each with the
/// version whose grid the 3D critter is built from: version 1; version 2,
/// the same critter in the colours bit 0 of byte 16,002 picks; version 3,
/// version 2's critter blocked as worried waiting rather than anger; and
/// version 4, version 3's critter with every part grown from the genome.
/// This is the one list of them.
const PIXEL_CRITTERS_VERSIONS: [(u32, PixelVersion); 4] = [
    (1, PixelVersion::V1),
    (2, PixelVersion::V2),
    (3, PixelVersion::V3),
    (4, PixelVersion::V4),
];

/// The Sprouts, a creature type the stage draws in 3D: the shipped 2D type
/// of that name, which `cortexkit-avatar` draws in 2D.
pub const SPROUTS: &str = "creature.sprouts";

/// The versions of [`SPROUTS`] the stage draws in 3D, each with the 2D
/// version whose layout the 3D creature is built from: version 1; version
/// 2, the same creature in the colours bit 0 of byte 16,002 picks, whose
/// Waiting face keeps its resting mouth; version 3, version 2's creature
/// blocked as worried waiting rather than anger; and version 4, version 3's
/// creature with every part grown from the genome and some creatures
/// lopsided. This is the one list of them.
const SPROUTS_VERSIONS: [(u32, SproutsVersion); 4] = [
    (1, SproutsVersion::V1),
    (2, SproutsVersion::V2),
    (3, SproutsVersion::V3),
    (4, SproutsVersion::V4),
];

/// The Knitted toys, a creature type the stage draws in 3D: the shipped 2D
/// type of that name, which `cortexkit-avatar` draws in 2D.
pub const KNITTED_TOYS: &str = "creature.knitted-toys";

/// The versions of [`KNITTED_TOYS`] the stage draws in 3D, each with the
/// 2D version whose layout the 3D toy is built from: version 1; version 2,
/// the same toy in the colours bit 0 of byte 16,002 picks; version 3,
/// version 2's toy blocked as worried waiting rather than anger; and version
/// 4, version 3's toy with every part grown from the genome and some toys
/// lopsided. This is the one list of them.
const KNITTED_TOYS_VERSIONS: [(u32, KnittedToysVersion); 4] = [
    (1, KnittedToysVersion::V1),
    (2, KnittedToysVersion::V2),
    (3, KnittedToysVersion::V3),
    (4, KnittedToysVersion::V4),
];

// Every type stores genomes of one length, so one genome type holds any.
const _: () = assert!(avatar_svg::wild::GENOME_LEN == GENOME_LEN);
const _: () = assert!(avatar_pixel_critters::GENOME_LEN == GENOME_LEN);
const _: () = assert!(avatar_sprouts::GENOME_LEN == GENOME_LEN);
const _: () = assert!(avatar_3d::knitted_toys::GENOME_LEN == GENOME_LEN);

/// A creature type and version the stage draws, as its builder needs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// [`SMALL_ROBOTS`] at a version the stage draws, drawn as this 3D
    /// robot version.
    SmallRobot(RobotVersion),
    /// [`WILD`] at a version the stage draws, drawn at this generation.
    Wild(Generation),
    /// [`WILD_PLUS`] at a version the stage draws, built from the layout
    /// of this version.
    WildPlus(WildPlusVersion),
    /// [`PIXEL_CRITTERS`] at a version the stage draws, built from the grid
    /// of this version.
    PixelCritters(PixelVersion),
    /// [`SPROUTS`] at a version the stage draws, built from the layout of
    /// this version.
    Sprouts(SproutsVersion),
    /// [`KNITTED_TOYS`] at a version the stage draws, built from the layout
    /// of this version.
    KnittedToys(KnittedToysVersion),
}

/// What a row of `avatar_type` at `avatar_version` is drawn as; `None` for
/// a type or version the stage does not draw.
pub(crate) fn kind(avatar_type: &str, avatar_version: u32) -> Option<Kind> {
    fn find<V: Copy>(versions: &[(u32, V)], avatar_version: u32) -> Option<V> {
        versions
            .iter()
            .find(|(version, _)| *version == avatar_version)
            .map(|(_, v)| *v)
    }
    match avatar_type {
        SMALL_ROBOTS => find(&ROBOT_VERSIONS, avatar_version).map(Kind::SmallRobot),
        WILD => find(&WILD_GENERATIONS, avatar_version).map(Kind::Wild),
        WILD_PLUS => find(&WILD_PLUS_VERSIONS, avatar_version).map(Kind::WildPlus),
        PIXEL_CRITTERS => find(&PIXEL_CRITTERS_VERSIONS, avatar_version).map(Kind::PixelCritters),
        SPROUTS => find(&SPROUTS_VERSIONS, avatar_version).map(Kind::Sprouts),
        KNITTED_TOYS => find(&KNITTED_TOYS_VERSIONS, avatar_version).map(Kind::KnittedToys),
        _ => None,
    }
}

/// One creature as a host stores it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreatureSpec {
    /// The caller's name for the creature, such as an agent's id. Commands
    /// and events name creatures by it.
    pub key: String,
    /// The stored genome: [`GENOME_LEN`] (16,384) bytes for every type the
    /// stage draws.
    pub genome: Vec<u8>,
    /// The stored creature type.
    pub avatar_type: String,
    /// The stored generation version of that type.
    pub avatar_version: u32,
}

impl CreatureSpec {
    /// A small robot at the version the stage draws.
    pub fn small_robot(key: impl Into<String>, genome: impl Into<Vec<u8>>) -> Self {
        Self {
            key: key.into(),
            genome: genome.into(),
            avatar_type: SMALL_ROBOTS.to_owned(),
            avatar_version: SMALL_ROBOTS_VERSION,
        }
    }

    /// A Wild creature stored at `avatar_version`.
    pub fn wild(key: impl Into<String>, genome: impl Into<Vec<u8>>, avatar_version: u32) -> Self {
        Self {
            key: key.into(),
            genome: genome.into(),
            avatar_type: WILD.to_owned(),
            avatar_version,
        }
    }

    /// A Wild++ creature stored at `avatar_version`.
    pub fn wild_plus(
        key: impl Into<String>,
        genome: impl Into<Vec<u8>>,
        avatar_version: u32,
    ) -> Self {
        Self {
            key: key.into(),
            genome: genome.into(),
            avatar_type: WILD_PLUS.to_owned(),
            avatar_version,
        }
    }

    /// A Pixel critter stored at `avatar_version`.
    pub fn pixel_critter(
        key: impl Into<String>,
        genome: impl Into<Vec<u8>>,
        avatar_version: u32,
    ) -> Self {
        Self {
            key: key.into(),
            genome: genome.into(),
            avatar_type: PIXEL_CRITTERS.to_owned(),
            avatar_version,
        }
    }

    /// A Sprout stored at `avatar_version`.
    pub fn sprout(key: impl Into<String>, genome: impl Into<Vec<u8>>, avatar_version: u32) -> Self {
        Self {
            key: key.into(),
            genome: genome.into(),
            avatar_type: SPROUTS.to_owned(),
            avatar_version,
        }
    }

    /// A Knitted toy stored at `avatar_version`.
    pub fn knitted_toy(
        key: impl Into<String>,
        genome: impl Into<Vec<u8>>,
        avatar_version: u32,
    ) -> Self {
        Self {
            key: key.into(),
            genome: genome.into(),
            avatar_type: KNITTED_TOYS.to_owned(),
            avatar_version,
        }
    }
}

/// Why a row of [`crate::Stage::set_creatures`] was skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkipReason {
    /// The type is none of [`SMALL_ROBOTS`], [`WILD`], [`WILD_PLUS`],
    /// [`PIXEL_CRITTERS`], [`SPROUTS`] and [`KNITTED_TOYS`]. Checked first,
    /// so a row of an unknown type is reported as this whatever its version
    /// and genome.
    UnknownType,
    /// The type is known but the stage does not draw this version of it:
    /// any but versions 3 to 6 of the Wild creatures and any but versions 1
    /// to 4 of every other type.
    UnknownVersion,
    /// The genome is not [`GENOME_LEN`] (16,384) bytes long.
    GenomeLength,
    /// An earlier valid row of the same batch has the same key.
    DuplicateKey,
}

/// An accepted row: its key, its type and version, which pick the builder
/// that draws it, and its genome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Accepted {
    pub key: String,
    /// One of the types the stage draws, [`SMALL_ROBOTS`], [`WILD`],
    /// [`WILD_PLUS`], [`PIXEL_CRITTERS`], [`SPROUTS`] or [`KNITTED_TOYS`],
    /// as the stage's own name for it.
    pub avatar_type: &'static str,
    pub avatar_version: u32,
    pub genome: Arc<[u8; GENOME_LEN]>,
}

/// A checked batch: the new cast in batch order, and every skipped row with
/// its reason, in batch order.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cast {
    pub rows: Vec<Accepted>,
    pub skipped: Vec<(String, SkipReason)>,
}

/// Why one row cannot be drawn, checking its type, then its version, then
/// its genome's length: the order `cortexkit-avatar` checks a row in, so an
/// unknown type is never reported as a malformed genome.
pub(crate) fn refusal(spec: &CreatureSpec) -> Option<SkipReason> {
    if own_name(&spec.avatar_type).is_none() {
        Some(SkipReason::UnknownType)
    } else if kind(&spec.avatar_type, spec.avatar_version).is_none() {
        Some(SkipReason::UnknownVersion)
    } else if spec.genome.len() != GENOME_LEN {
        Some(SkipReason::GenomeLength)
    } else {
        None
    }
}

/// The stage's own name for a type it draws: [`SMALL_ROBOTS`], [`WILD`],
/// [`WILD_PLUS`], [`PIXEL_CRITTERS`], [`SPROUTS`] or [`KNITTED_TOYS`].
fn own_name(avatar_type: &str) -> Option<&'static str> {
    [
        SMALL_ROBOTS,
        WILD,
        WILD_PLUS,
        PIXEL_CRITTERS,
        SPROUTS,
        KNITTED_TOYS,
    ]
    .into_iter()
    .find(|t| *t == avatar_type)
}

/// Checks a batch in order. The new cast is the first valid row of each
/// key; a later valid row of a key is a duplicate, and an invalid row is
/// skipped for its own reason whether or not its key also has a valid row.
pub(crate) fn check(specs: &[CreatureSpec]) -> Cast {
    let mut cast = Cast::default();
    let mut seen = HashSet::new();
    for spec in specs {
        if let Some(reason) = refusal(spec) {
            cast.skipped.push((spec.key.clone(), reason));
        } else if !seen.insert(spec.key.as_str()) {
            cast.skipped
                .push((spec.key.clone(), SkipReason::DuplicateKey));
        } else {
            // Copied once, straight into the shared allocation with no
            // zeroed buffer first: this runs on the host's thread, inside a
            // command that has to return at once.
            let genome: Arc<[u8; GENOME_LEN]> = Arc::<[u8]>::from(spec.genome.as_slice())
                .try_into()
                .expect("the length was checked");
            cast.rows.push(Accepted {
                key: spec.key.clone(),
                avatar_type: own_name(&spec.avatar_type).expect("the type was checked"),
                avatar_version: spec.avatar_version,
                genome,
            });
        }
    }
    cast
}

#[cfg(test)]
mod tests {
    use super::*;

    fn robot(key: &str, fill: u8) -> CreatureSpec {
        CreatureSpec::small_robot(key, vec![fill; GENOME_LEN])
    }

    fn keys(cast: &Cast) -> Vec<(&str, u8)> {
        cast.rows
            .iter()
            .map(|r| (r.key.as_str(), r.genome[0]))
            .collect()
    }

    #[test]
    fn the_accepted_type_and_version_are_the_dispatch_ones() {
        assert_eq!(SMALL_ROBOTS, avatar::SMALL_ROBOTS);
        assert_eq!(WILD, avatar::WILD);
        assert_eq!(WILD_PLUS, avatar::WILD_PLUS);
        assert_eq!(PIXEL_CRITTERS, avatar::PIXEL_CRITTERS);
        assert_eq!(SPROUTS, avatar::SPROUTS);
        assert_eq!(KNITTED_TOYS, avatar::KNITTED_TOYS);
        assert_eq!(GENOME_LEN, 16_384);
    }

    #[test]
    fn wild_plus_and_pixel_critter_rows_are_checked_for_type_then_version_then_length() {
        let types: [(&str, &[Kind]); 2] = [
            (
                WILD_PLUS,
                &[
                    Kind::WildPlus(WildPlusVersion::V1),
                    Kind::WildPlus(WildPlusVersion::V2),
                    Kind::WildPlus(WildPlusVersion::V3),
                    Kind::WildPlus(WildPlusVersion::V4),
                ],
            ),
            (
                PIXEL_CRITTERS,
                &[
                    Kind::PixelCritters(PixelVersion::V1),
                    Kind::PixelCritters(PixelVersion::V2),
                    Kind::PixelCritters(PixelVersion::V3),
                    Kind::PixelCritters(PixelVersion::V4),
                ],
            ),
        ];
        for (avatar_type, at) in types {
            let last = at.len() as u32;
            let mut row = CreatureSpec {
                key: "a".into(),
                genome: vec![1; GENOME_LEN - 1],
                avatar_type: "creature.wild-plus-plus".into(),
                avatar_version: 0,
            };
            assert_eq!(refusal(&row), Some(SkipReason::UnknownType));
            row.avatar_type = avatar_type.into();
            for version in [0, last + 1, last + 2] {
                row.avatar_version = version;
                assert_eq!(
                    refusal(&row),
                    Some(SkipReason::UnknownVersion),
                    "{avatar_type} {version}"
                );
            }
            for version in 1..=last {
                row.avatar_version = version;
                assert_eq!(refusal(&row), Some(SkipReason::GenomeLength));
            }
            row.genome.push(1);
            for version in 1..=last {
                row.avatar_version = version;
                assert_eq!(refusal(&row), None, "{avatar_type} {version}");
            }
            row.genome.push(1);
            assert_eq!(refusal(&row), Some(SkipReason::GenomeLength));
            for (version, at) in (1..).zip(at) {
                assert_eq!(kind(avatar_type, version), Some(*at));
            }
            assert_eq!(kind(avatar_type, last + 1), None);
        }
        let built = |row: CreatureSpec| {
            let cast = check(&[row]);
            assert!(cast.skipped.is_empty());
            (cast.rows[0].avatar_type, cast.rows[0].avatar_version)
        };
        assert_eq!(
            built(CreatureSpec::wild_plus("a", vec![0; GENOME_LEN], 2)),
            (WILD_PLUS, 2)
        );
        assert_eq!(
            built(CreatureSpec::pixel_critter("a", vec![0; GENOME_LEN], 1)),
            (PIXEL_CRITTERS, 1)
        );
    }

    #[test]
    fn sprout_and_knitted_toy_rows_are_checked_for_type_then_version_then_length() {
        for (avatar_type, at) in [
            (
                SPROUTS,
                vec![
                    Kind::Sprouts(SproutsVersion::V1),
                    Kind::Sprouts(SproutsVersion::V2),
                    Kind::Sprouts(SproutsVersion::V3),
                    Kind::Sprouts(SproutsVersion::V4),
                ],
            ),
            (
                KNITTED_TOYS,
                vec![
                    Kind::KnittedToys(KnittedToysVersion::V1),
                    Kind::KnittedToys(KnittedToysVersion::V2),
                    Kind::KnittedToys(KnittedToysVersion::V3),
                    Kind::KnittedToys(KnittedToysVersion::V4),
                ],
            ),
        ] {
            let last = at.len() as u32;
            let mut row = CreatureSpec {
                key: "a".into(),
                genome: vec![1; GENOME_LEN - 1],
                avatar_type: format!("{avatar_type}-3d"),
                avatar_version: 0,
            };
            assert_eq!(refusal(&row), Some(SkipReason::UnknownType));
            row.avatar_type = avatar_type.into();
            for version in [0, last + 1, last + 2] {
                row.avatar_version = version;
                assert_eq!(
                    refusal(&row),
                    Some(SkipReason::UnknownVersion),
                    "{avatar_type} {version}"
                );
            }
            for version in 1..=last {
                row.avatar_version = version;
                assert_eq!(refusal(&row), Some(SkipReason::GenomeLength));
            }
            row.genome.push(1);
            for version in 1..=last {
                row.avatar_version = version;
                assert_eq!(refusal(&row), None, "{avatar_type} {version}");
            }
            row.genome.push(1);
            assert_eq!(refusal(&row), Some(SkipReason::GenomeLength));
            for (version, at) in (1..).zip(at) {
                assert_eq!(kind(avatar_type, version), Some(at));
            }
            assert_eq!(kind(avatar_type, last + 1), None);
        }
        let built = |row: CreatureSpec| {
            let cast = check(&[row]);
            assert!(cast.skipped.is_empty());
            (cast.rows[0].avatar_type, cast.rows[0].avatar_version)
        };
        assert_eq!(
            built(CreatureSpec::sprout("a", vec![0; GENOME_LEN], 2)),
            (SPROUTS, 2)
        );
        assert_eq!(
            built(CreatureSpec::knitted_toy("a", vec![0; GENOME_LEN], 1)),
            (KNITTED_TOYS, 1)
        );
    }

    #[test]
    fn wild_rows_are_checked_for_type_then_version_then_length() {
        let mut row = CreatureSpec::wild("a", vec![1; GENOME_LEN - 1], 1);
        assert_eq!(refusal(&row), Some(SkipReason::UnknownVersion));
        row.avatar_version = 2;
        assert_eq!(refusal(&row), Some(SkipReason::UnknownVersion));
        row.avatar_version = 7;
        assert_eq!(refusal(&row), Some(SkipReason::UnknownVersion));
        row.avatar_version = 3;
        assert_eq!(refusal(&row), Some(SkipReason::GenomeLength));
        row.genome.push(1);
        assert_eq!(refusal(&row), None);
        row.avatar_version = 4;
        assert_eq!(refusal(&row), None);
        row.avatar_version = 5;
        assert_eq!(refusal(&row), None);
        row.avatar_version = 6;
        assert_eq!(refusal(&row), None);
        assert_eq!(kind(WILD, 3), Some(Kind::Wild(Generation::V3)));
        assert_eq!(kind(WILD, 4), Some(Kind::Wild(Generation::V4)));
        assert_eq!(kind(WILD, 5), Some(Kind::Wild(Generation::V5)));
        assert_eq!(kind(WILD, 6), Some(Kind::Wild(Generation::V6)));
        assert_eq!(kind(WILD, 7), None);
    }

    #[test]
    fn rows_are_checked_for_type_then_version_then_length() {
        let mut row = robot("a", 1);
        row.avatar_type = "creature.drawn-heads".into();
        row.avatar_version = 9;
        row.genome.pop();
        assert_eq!(refusal(&row), Some(SkipReason::UnknownType));
        row.avatar_type = SMALL_ROBOTS.into();
        assert_eq!(refusal(&row), Some(SkipReason::UnknownVersion));
        row.avatar_version = 1;
        assert_eq!(refusal(&row), Some(SkipReason::GenomeLength));
        row.genome.push(1);
        assert_eq!(refusal(&row), None);
        row.avatar_version = 2;
        assert_eq!(refusal(&row), None);
        row.avatar_version = 3;
        assert_eq!(refusal(&row), None);
        row.avatar_version = 4;
        assert_eq!(refusal(&row), None);
        row.avatar_version = 5;
        assert_eq!(refusal(&row), Some(SkipReason::UnknownVersion));
    }

    #[test]
    fn an_unknown_type_with_a_short_genome_is_an_unknown_type() {
        let row = CreatureSpec {
            key: "a".into(),
            genome: vec![0; 100],
            avatar_type: "creature.unknown".into(),
            avatar_version: 1,
        };
        let cast = check(&[row]);
        assert!(cast.rows.is_empty());
        assert_eq!(cast.skipped, [("a".to_owned(), SkipReason::UnknownType)]);
    }

    #[test]
    fn each_key_keeps_its_first_valid_row_and_reports_the_other_once() {
        let mut bad = robot("a", 2);
        bad.avatar_version = 5;

        // A valid row, then a duplicate.
        let cast = check(&[robot("a", 1), robot("a", 2)]);
        assert_eq!(keys(&cast), [("a", 1)]);
        assert_eq!(cast.skipped, [("a".to_owned(), SkipReason::DuplicateKey)]);

        // An invalid row, then a valid one: the valid one is no duplicate.
        let cast = check(&[bad.clone(), robot("a", 1)]);
        assert_eq!(keys(&cast), [("a", 1)]);
        assert_eq!(cast.skipped, [("a".to_owned(), SkipReason::UnknownVersion)]);

        // A valid row, then an invalid one, reported for its own reason.
        let cast = check(&[robot("a", 1), bad]);
        assert_eq!(keys(&cast), [("a", 1)]);
        assert_eq!(cast.skipped, [("a".to_owned(), SkipReason::UnknownVersion)]);
    }

    #[test]
    fn the_cast_keeps_batch_order() {
        let cast = check(&[robot("c", 3), robot("a", 1), robot("b", 2)]);
        assert_eq!(keys(&cast), [("c", 3), ("a", 1), ("b", 2)]);
        assert!(cast.skipped.is_empty());
    }

    #[test]
    fn an_accepted_row_keeps_its_type_and_version() {
        let cast = check(&[
            robot("a", 1),
            CreatureSpec::wild("b", vec![2; GENOME_LEN], 3),
        ]);
        let kinds: Vec<_> = cast
            .rows
            .iter()
            .map(|r| (r.avatar_type, r.avatar_version))
            .collect();
        assert_eq!(kinds, [(SMALL_ROBOTS, SMALL_ROBOTS_VERSION), (WILD, 3)]);
        assert_eq!(
            kind(SMALL_ROBOTS, SMALL_ROBOTS_VERSION),
            Some(Kind::SmallRobot(RobotVersion::V1))
        );
        assert_eq!(
            kind(SMALL_ROBOTS, 2),
            Some(Kind::SmallRobot(RobotVersion::V2))
        );
        assert_eq!(
            kind(SMALL_ROBOTS, 3),
            Some(Kind::SmallRobot(RobotVersion::V3))
        );
        assert_eq!(
            kind(SMALL_ROBOTS, 4),
            Some(Kind::SmallRobot(RobotVersion::V4))
        );
        assert_eq!(kind(WILD, SMALL_ROBOTS_VERSION), None);
        assert_eq!(kind(SMALL_ROBOTS, 5), None);
        assert_eq!(kind("creature.drawn-heads", 1), None);
    }

    #[test]
    fn each_key_keeps_its_first_valid_row_whatever_its_type() {
        let wild = |key: &str, fill: u8, version: u32| {
            CreatureSpec::wild(key, vec![fill; GENOME_LEN], version)
        };
        // A Wild row, then a robot row of the same key: the robot is the
        // duplicate.
        let cast = check(&[wild("a", 1, 3), robot("a", 2)]);
        assert_eq!(keys(&cast), [("a", 1)]);
        assert_eq!(cast.rows[0].avatar_type, WILD);
        assert_eq!(cast.skipped, [("a".to_owned(), SkipReason::DuplicateKey)]);

        // A Wild row the stage does not draw, then a robot row: the robot
        // is the key's first valid row.
        let cast = check(&[wild("a", 1, 2), robot("a", 2)]);
        assert_eq!(keys(&cast), [("a", 2)]);
        assert_eq!(cast.rows[0].avatar_type, SMALL_ROBOTS);
        assert_eq!(cast.skipped, [("a".to_owned(), SkipReason::UnknownVersion)]);

        // A robot row, then a Wild row of the same key, reported as a
        // duplicate even though it is another type.
        let cast = check(&[robot("a", 2), wild("a", 1, 3), wild("a", 1, 1)]);
        assert_eq!(keys(&cast), [("a", 2)]);
        assert_eq!(
            cast.skipped,
            [
                ("a".to_owned(), SkipReason::DuplicateKey),
                ("a".to_owned(), SkipReason::UnknownVersion)
            ]
        );
    }
}
