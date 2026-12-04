//! The cast a host asks for: one row per creature, and how a batch of rows
//! is checked before it reaches the scene.

use std::collections::HashSet;
use std::sync::Arc;

use avatar_3d::robot::Version as RobotVersion;
use avatar_small_robots::GENOME_LEN;
use avatar_svg::wild::Generation;

/// The small robots, one of the two creature types the stage draws in 3D.
/// A stored row names its type with this string, the same one
/// `cortexkit-avatar` uses to draw the robot in 2D.
pub const SMALL_ROBOTS: &str = "creature.small-robots";

/// The version of [`SMALL_ROBOTS`] [`CreatureSpec::small_robot`] stores:
/// version 1, today's colours. The stage draws versions 1 and 2, version 2
/// being the same robot in the colours bit 0 of byte 16,002 picks; a row
/// of a later version is refused as an unknown version until 3D supports
/// it.
pub const SMALL_ROBOTS_VERSION: u32 = 1;

/// The versions of [`SMALL_ROBOTS`] the stage draws in 3D, each with the
/// 3D robot version that draws it. This is the one list of them, so a
/// later version that changes only colours joins by an entry here.
const ROBOT_VERSIONS: [(u32, RobotVersion); 2] = [(1, RobotVersion::V1), (2, RobotVersion::V2)];

/// The Wild creatures, the other creature type the stage draws in 3D: the
/// shipped 2D type of that name, which `cortexkit-avatar` draws in 2D.
pub const WILD: &str = "creature.wild";

/// The versions of [`WILD`] the stage draws in 3D, each with the 2D
/// generation that draws it: version 3, and version 4, the same creature in
/// the colours bit 0 of byte 16,002 picks. This is the one list of them, so
/// a later Wild version that changes only colours joins by an entry here.
/// Rows at Wild versions 1 and 2, whose creatures are not mirror-symmetric,
/// are refused as unknown versions, and the host keeps their 2D picture.
const WILD_GENERATIONS: [(u32, Generation); 2] = [(3, Generation::V3), (4, Generation::V4)];

// Both types store genomes of one length, so one genome type holds either.
const _: () = assert!(avatar_svg::wild::GENOME_LEN == GENOME_LEN);

/// A creature type and version the stage draws, as its builder needs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// [`SMALL_ROBOTS`] at a version the stage draws, drawn as this 3D
    /// robot version.
    SmallRobot(RobotVersion),
    /// [`WILD`] at a version the stage draws, drawn at this generation.
    Wild(Generation),
}

/// What a row of `avatar_type` at `avatar_version` is drawn as; `None` for
/// a type or version the stage does not draw.
pub(crate) fn kind(avatar_type: &str, avatar_version: u32) -> Option<Kind> {
    match avatar_type {
        SMALL_ROBOTS => ROBOT_VERSIONS
            .iter()
            .find(|(version, _)| *version == avatar_version)
            .map(|(_, robot)| Kind::SmallRobot(*robot)),
        WILD => WILD_GENERATIONS
            .iter()
            .find(|(version, _)| *version == avatar_version)
            .map(|(_, generation)| Kind::Wild(*generation)),
        _ => None,
    }
}

/// One creature as a host stores it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreatureSpec {
    /// The caller's name for the creature, such as an agent's id. Commands
    /// and events name creatures by it.
    pub key: String,
    /// The stored genome: [`GENOME_LEN`] (16,384) bytes for both
    /// [`SMALL_ROBOTS`] and [`WILD`].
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
}

/// Why a row of [`crate::Stage::set_creatures`] was skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkipReason {
    /// The type is neither [`SMALL_ROBOTS`] nor [`WILD`]. Checked first, so
    /// a row of an unknown type is reported as this whatever its version
    /// and genome.
    UnknownType,
    /// The type is known but the stage does not draw this version of it:
    /// any but versions 1 and 2 of the small robots, and any but versions 3
    /// and 4 of the Wild creatures.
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
    /// One of the types the stage draws, [`SMALL_ROBOTS`] or [`WILD`], as
    /// the stage's own name for it.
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

/// The stage's own name for a type it draws: [`SMALL_ROBOTS`] or [`WILD`].
fn own_name(avatar_type: &str) -> Option<&'static str> {
    [SMALL_ROBOTS, WILD].into_iter().find(|t| *t == avatar_type)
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
        assert_eq!(GENOME_LEN, 16_384);
    }

    #[test]
    fn wild_rows_are_checked_for_type_then_version_then_length() {
        let mut row = CreatureSpec::wild("a", vec![1; GENOME_LEN - 1], 1);
        assert_eq!(refusal(&row), Some(SkipReason::UnknownVersion));
        row.avatar_version = 2;
        assert_eq!(refusal(&row), Some(SkipReason::UnknownVersion));
        row.avatar_version = 5;
        assert_eq!(refusal(&row), Some(SkipReason::UnknownVersion));
        row.avatar_version = 3;
        assert_eq!(refusal(&row), Some(SkipReason::GenomeLength));
        row.genome.push(1);
        assert_eq!(refusal(&row), None);
        row.avatar_version = 4;
        assert_eq!(refusal(&row), None);
        assert_eq!(kind(WILD, 3), Some(Kind::Wild(Generation::V3)));
        assert_eq!(kind(WILD, 4), Some(Kind::Wild(Generation::V4)));
    }

    #[test]
    fn rows_are_checked_for_type_then_version_then_length() {
        let mut row = robot("a", 1);
        row.avatar_type = "creature.sprouts".into();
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
        bad.avatar_version = 3;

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
        assert_eq!(kind(WILD, SMALL_ROBOTS_VERSION), None);
        assert_eq!(kind(SMALL_ROBOTS, 3), None);
        assert_eq!(kind("creature.sprouts", 1), None);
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
