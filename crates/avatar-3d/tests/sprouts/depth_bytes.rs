//! The genome regions: the depth bytes 6144 to 6167 change neither the 2D
//! drawing nor the motion, the motion bytes 14336 to 14345 change neither
//! the rest geometry nor the materials, and the depth bytes reshape the
//! creature without adding or removing a part.

use avatar_3d::model::BuildOptions;
use avatar_3d::motion::MotionParams;
use avatar_3d::sprouts::{self, FIRST_DEPTH_BYTE, LAST_DEPTH_BYTE};
use avatar_sprouts::layout::Version;
use avatar_sprouts::GENOME_LEN;
use avatar_svg::wild::probe_genome;
use avatar_svg::Mood;

/// The motion bytes.
const MOTION: std::ops::RangeInclusive<usize> = 14_336..=14_345;

/// The genomes the regions are checked on.
const SEEDS: std::ops::Range<u64> = 0..12;

/// `genome` with every byte of `range` replaced by a pattern from `salt`.
fn scrambled(
    genome: &[u8; GENOME_LEN],
    range: std::ops::RangeInclusive<usize>,
    salt: u8,
) -> Box<[u8; GENOME_LEN]> {
    let mut out = Box::new(*genome);
    for (k, i) in range.enumerate() {
        out[i] ^= salt
            .wrapping_mul(31)
            .wrapping_add((k as u8).wrapping_mul(17))
            | 1;
    }
    out
}

#[test]
fn the_depth_bytes_change_neither_the_2d_tree_nor_the_motion() {
    for seed in SEEDS {
        for tog in [false, true] {
            let mut genome = probe_genome(seed);
            genome[16_002] = (genome[16_002] & !1) | u8::from(tog);
            let other = scrambled(&genome, FIRST_DEPTH_BYTE..=LAST_DEPTH_BYTE, seed as u8);
            for mood in avatar_small_robots::MOODS {
                assert_eq!(
                    avatar_sprouts::render_tree(&genome, mood),
                    avatar_sprouts::render_tree(&other, mood),
                    "seed {seed}"
                );
                assert_eq!(
                    avatar_sprouts::render_tree_v2(&genome, mood),
                    avatar_sprouts::render_tree_v2(&other, mood),
                    "seed {seed}"
                );
            }
            assert_eq!(
                format!("{:?}", MotionParams::new(&genome)),
                format!("{:?}", MotionParams::new(&other)),
                "seed {seed}"
            );
            let a = sprouts::build_with(&genome, Version::V1, BuildOptions::untextured())
                .expect("builds");
            let b = sprouts::build_with(&other, Version::V1, BuildOptions::untextured())
                .expect("builds");
            assert_eq!(
                format!("{:?}", a.motion.params),
                format!("{:?}", b.motion.params),
                "seed {seed}"
            );
            // The same parts, by name: the depth reshapes, never adds.
            let names = |m: &avatar_3d::model::Model| {
                m.parts.iter().map(|p| p.name.clone()).collect::<Vec<_>>()
            };
            assert_eq!(names(&a), names(&b), "seed {seed}");
        }
    }
}

#[test]
fn the_motion_bytes_change_neither_the_rest_geometry_nor_the_materials() {
    for seed in SEEDS {
        let genome = probe_genome(seed);
        let other = scrambled(&genome, MOTION, seed as u8);
        for version in [Version::V1, Version::V2] {
            let a =
                sprouts::build_with(&genome, version, BuildOptions::untextured()).expect("builds");
            let b =
                sprouts::build_with(&other, version, BuildOptions::untextured()).expect("builds");
            assert_eq!(a.parts.len(), b.parts.len(), "seed {seed}");
            for (p, q) in a.parts.iter().zip(&b.parts) {
                assert!(
                    p.mesh == q.mesh && p.skin == q.skin,
                    "seed {seed} {}",
                    p.name
                );
            }
            assert_eq!(a.bones, b.bones, "seed {seed}");
            assert_eq!(a.materials, b.materials, "seed {seed}");
        }
    }
}

/// Some depth byte reshapes some creature: the bytes are read.
#[test]
fn the_depth_bytes_reshape_the_creature() {
    let genome = probe_genome(3);
    let other = scrambled(&genome, FIRST_DEPTH_BYTE..=LAST_DEPTH_BYTE, 9);
    let a = sprouts::build_with(&genome, Version::V1, BuildOptions::untextured()).expect("builds");
    let b = sprouts::build_with(&other, Version::V1, BuildOptions::untextured()).expect("builds");
    assert_ne!(a.parts[0].mesh, b.parts[0].mesh);
    let _ = Mood::Neutral;
}
