//! The depth bytes: each one read reshapes some critter, the rest of the
//! range changes nothing, none changes the parts, and none changes the 2D
//! drawing or the idle; the motion bytes change no rest mesh.

use avatar_3d::model::BuildOptions;
use avatar_3d::pixel_critters::{self, Version, FIRST_BYTE, LAST_BYTE, RESERVED, TRAITS};
use avatar_pixel_critters::{render_tree, render_tree_v2, GENOME_LEN};
use avatar_small_robots::MOODS;
use avatar_svg::wild::probe_genome;

use crate::support::corpus;

/// How many probe genomes the read bytes are looked for in.
const SEARCH: u64 = 400;

/// The voxels of the critter a genome builds at version 1.
fn voxels(genome: &[u8; GENOME_LEN]) -> Vec<([i32; 3], usize)> {
    pixel_critters::shape(genome, Version::V1).voxels
}

/// The genomes the tests vary: the corpus rows' genomes, then probes.
fn genomes() -> Vec<Box<[u8; GENOME_LEN]>> {
    let mut out: Vec<Box<[u8; GENOME_LEN]>> = corpus().into_iter().map(|(_, _, g)| g).collect();
    out.extend((0..SEARCH).map(|s| Box::new(probe_genome(s))));
    out
}

/// Each byte the depth traits read changes the voxels of some critter that
/// reads it, and no value of it changes the number of grid parts or model
/// parts.
#[test]
fn each_read_byte_reshapes_some_critter() {
    let genomes = genomes();
    let reads: Vec<Vec<usize>> = genomes
        .iter()
        .map(|g| pixel_critters::shape(g, Version::V1).depth.read)
        .collect();
    for (byte, what) in TRAITS {
        let mut changed = false;
        let mut readers = 0;
        for (genome, read) in genomes.iter().zip(&reads) {
            if !read.contains(&byte) {
                continue;
            }
            readers += 1;
            let model = pixel_critters::build_with(genome, Version::V1, BuildOptions::untextured());
            let base = voxels(genome);
            for value in 0..4_u8 {
                let mut varied = genome.clone();
                varied[byte] = (varied[byte] & !3) | value;
                let other =
                    pixel_critters::build_with(&varied, Version::V1, BuildOptions::untextured());
                assert_eq!(
                    other.parts.len(),
                    model.parts.len(),
                    "byte {byte} changes the part count"
                );
                assert_eq!(
                    pixel_critters::extension(&other).anatomy.len(),
                    pixel_critters::extension(&model).anatomy.len()
                );
                changed |= voxels(&varied) != base;
            }
            if changed && readers >= 3 {
                break;
            }
        }
        assert!(
            changed,
            "byte {byte} ({what}) changed no critter of {readers} that read it"
        );
    }
}

/// Every byte of the range that no trait reads, and the reserved bytes
/// past it, change no critter: all of them flipped at once leave every
/// corpus genome's voxels as they were.
#[test]
fn the_unread_bytes_change_nothing() {
    let listed: Vec<usize> = TRAITS.iter().map(|(b, _)| *b).collect();
    for (_, _, genome) in corpus() {
        let mut varied = genome.clone();
        for byte in (FIRST_BYTE..=LAST_BYTE).chain(RESERVED) {
            if !listed.contains(&byte) {
                varied[byte] ^= 0xff;
            }
        }
        assert_eq!(voxels(&varied), voxels(&genome));
    }
}

/// No depth byte changes the 2D drawing at either version, nor the idle the
/// model carries; the motion bytes change no rest mesh.
#[test]
fn depth_bytes_change_no_drawing_and_motion_bytes_no_mesh() {
    for (_, _, genome) in corpus().into_iter().take(4) {
        let trees = |g: &[u8; GENOME_LEN]| {
            MOODS
                .iter()
                .flat_map(|&m| [render_tree(g, m), render_tree_v2(g, m)])
                .collect::<Vec<_>>()
        };
        let base = trees(&genome);
        for byte in (FIRST_BYTE..=LAST_BYTE).chain(RESERVED) {
            let mut varied = genome.clone();
            varied[byte] ^= 0xff;
            let neutral = [
                render_tree(&varied, MOODS[0]),
                render_tree_v2(&varied, MOODS[0]),
            ];
            assert_eq!(
                neutral[..],
                base[..2],
                "byte {byte} changes the neutral drawing"
            );
        }
        let mut varied = genome.clone();
        for byte in (FIRST_BYTE..=LAST_BYTE).chain(RESERVED) {
            varied[byte] ^= 0xff;
        }
        assert_eq!(trees(&varied), base, "the depth bytes change a drawing");
        let a = pixel_critters::build_with(&genome, Version::V1, BuildOptions::untextured());
        let b = pixel_critters::build_with(&varied, Version::V1, BuildOptions::untextured());
        assert_eq!(a.motion.params, b.motion.params);
        assert_eq!(
            format!("{:?}", a.motion.idle),
            format!("{:?}", b.motion.idle)
        );
        let mut moved = genome.clone();
        for byte in 14_336..=14_345 {
            moved[byte] ^= 0xff;
        }
        let c = pixel_critters::build_with(&moved, Version::V1, BuildOptions::untextured());
        for (p, q) in a.parts.iter().zip(&c.parts) {
            assert_eq!(p.mesh, q.mesh, "the motion bytes change a mesh");
        }
        assert_eq!(a.parts.len(), c.parts.len());
    }
}
