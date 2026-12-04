//! The depth bytes: each one read reshapes some critter's mesh, the rest
//! of the range changes nothing at all, none changes the parts, and none
//! changes the 2D drawing or the idle; the motion bytes change no rest
//! mesh.

use avatar_3d::model::{mesh_bytes, BuildOptions, Model};
use avatar_3d::pixel_critters::{self, Version, FIRST_BYTE, LAST_BYTE, RESERVED, TRAITS};
use avatar_pixel_critters::{render_tree, render_tree_v2, GENOME_LEN};
use avatar_small_robots::MOODS;
use avatar_svg::wild::probe_genome;
use sha2::{Digest, Sha256};

use crate::support::{corpus, with_scheme};

/// How many probe genomes the read bytes are looked for in.
const SEARCH: u64 = 400;

/// How many probe genomes, from seed 0, the unread bytes are flipped in
/// beside the corpus, each at version 1 and at version 2 with bit 0 of
/// byte 16,002 set.
const UNREAD_PROBES: u64 = 8;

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

/// Every byte of the range that no trait reads, and the reserved bytes
/// past it.
fn unread() -> Vec<usize> {
    let listed: Vec<usize> = TRAITS.iter().map(|(b, _)| *b).collect();
    (FIRST_BYTE..=LAST_BYTE)
        .chain(RESERVED)
        .filter(|b| !listed.contains(b))
        .collect()
}

/// `genome` with each of `bytes` changed by `change`.
fn varied(
    genome: &[u8; GENOME_LEN],
    bytes: &[usize],
    change: impl Fn(u8) -> u8,
) -> Box<[u8; GENOME_LEN]> {
    let mut out = Box::new(*genome);
    for &b in bytes {
        out[b] = change(out[b]);
    }
    out
}

/// The three ways the tests change a set of bytes: all to 0, all to 255,
/// and each flipped.
const CHANGES: [fn(u8) -> u8; 3] = [zero, full, flip];

fn zero(_: u8) -> u8 {
    0
}

fn full(_: u8) -> u8 {
    255
}

fn flip(v: u8) -> u8 {
    v ^ 0xff
}

/// Each byte the depth traits read changes the mesh of some critter that
/// reads it, and no value of it changes the number of grid parts or model
/// parts, the names of the model parts, or the idle the model carries.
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
            let names = |m: &Model| m.parts.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
            for value in 0..4_u8 {
                let varied = varied(genome, &[byte], |v| (v & !3) | value);
                let other =
                    pixel_critters::build_with(&varied, Version::V1, BuildOptions::untextured());
                assert_eq!(
                    other.parts.len(),
                    model.parts.len(),
                    "byte {byte} changes the part count"
                );
                assert_eq!(
                    names(&other),
                    names(&model),
                    "byte {byte} changes the parts"
                );
                assert_eq!(
                    pixel_critters::extension(&other).anatomy.len(),
                    pixel_critters::extension(&model).anatomy.len()
                );
                assert_eq!(
                    (&other.motion.params, &other.motion.idle),
                    (&model.motion.params, &model.motion.idle),
                    "byte {byte} changes the idle"
                );
                changed |= mesh_bytes(&other).ok() != mesh_bytes(&model).ok();
            }
            if changed && readers >= 3 {
                break;
            }
        }
        assert!(
            changed,
            "byte {byte} ({what}) changed no mesh of {readers} critters that read it"
        );
    }
}

/// A digest of everything a model holds: meshes, materials, bones,
/// anchors, textures with their pixels, motion and the extension.
fn everything(model: &Model) -> Vec<u8> {
    Sha256::digest(format!("{model:?}").as_bytes()).to_vec()
}

/// Every byte of the range that no trait reads, and the reserved bytes
/// past it, change no output at all: with all of them set to 0, all set to
/// 255 or each flipped, the whole model, built with every mood's faces
/// drawn, is the same as before, for every corpus row at its version and
/// for the first probes at version 1 and at version 2 with the bit set.
#[test]
fn the_unread_bytes_change_nothing() {
    let unread = unread();
    let mut cases: Vec<(String, Box<[u8; GENOME_LEN]>, Version)> = corpus()
        .into_iter()
        .map(|(id, version, genome)| (id, genome, version))
        .collect();
    for seed in 0..UNREAD_PROBES {
        let genome = probe_genome(seed);
        cases.push((format!("probe/{seed}"), Box::new(genome), Version::V1));
        cases.push((
            format!("probe/{seed}/tog"),
            with_scheme(&genome, true),
            Version::V2,
        ));
    }
    let options = BuildOptions::default().with_texture_px(64);
    for (label, genome, version) in cases {
        let reference = everything(&pixel_critters::build_with(&genome, version, options));
        for (k, change) in CHANGES.iter().enumerate() {
            let other = varied(&genome, &unread, change);
            assert_eq!(
                everything(&pixel_critters::build_with(&other, version, options)),
                reference,
                "{label}: change {k} of the unread bytes changes the model"
            );
        }
        // The voxels alone, as a second look that names what moved.
        if version == Version::V1 {
            assert_eq!(
                voxels(&varied(&genome, &unread, flip)),
                voxels(&genome),
                "{label}"
            );
        }
    }
}

/// No depth byte changes the 2D drawing at either version, nor the idle the
/// model carries; the motion bytes change no rest mesh.
#[test]
fn depth_bytes_change_no_drawing_and_motion_bytes_no_mesh() {
    let all: Vec<usize> = (FIRST_BYTE..=LAST_BYTE).chain(RESERVED).collect();
    for (_, _, genome) in corpus().into_iter().take(4) {
        let trees = |g: &[u8; GENOME_LEN]| {
            MOODS
                .iter()
                .flat_map(|&m| [render_tree(g, m), render_tree_v2(g, m)])
                .collect::<Vec<_>>()
        };
        let base = trees(&genome);
        for &byte in &all {
            let varied = varied(&genome, &[byte], flip);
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
        let a = pixel_critters::build_with(&genome, Version::V1, BuildOptions::untextured());
        for (k, change) in CHANGES.iter().enumerate() {
            let varied = varied(&genome, &all, change);
            assert_eq!(
                trees(&varied),
                base,
                "change {k} of the depth bytes changes a drawing"
            );
            let b = pixel_critters::build_with(&varied, Version::V1, BuildOptions::untextured());
            assert_eq!(a.motion.params, b.motion.params);
            assert_eq!(
                format!("{:?}", a.motion.idle),
                format!("{:?}", b.motion.idle)
            );
        }
        let moved = varied(&genome, &(14_336..=14_345).collect::<Vec<_>>(), flip);
        let c = pixel_critters::build_with(&moved, Version::V1, BuildOptions::untextured());
        for (p, q) in a.parts.iter().zip(&c.parts) {
            assert_eq!(p.mesh, q.mesh, "the motion bytes change a mesh");
        }
        assert_eq!(a.parts.len(), c.parts.len());
    }
}
