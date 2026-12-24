//! Works out which genome bytes each type reads and writes them to
//! `src/reads.bin`: one bit per byte, lowest bit first, for each type in the
//! order of `avatar::types()`, at the type's newest version.
//!
//! ```text
//! cargo run --release --example reads
//! ```
//!
//! A byte counts as read when changing it changes the drawing of at least
//! one of [`GENOMES`] random genomes, or when the type's 3D figure takes its
//! depth from it ([`depth_bytes`]). A byte that only a rare creature reads
//! can be missed, never one that is not read counted.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use avatar::{render_tree_for_bytes, Mood};

const GENOME_LEN: usize = 16_384;
const GENOMES: u64 = 48;
/// Bytes are first scrambled in blocks of this many: a block that changes
/// nothing for a genome is skipped.
const BLOCK: usize = 64;

fn main() {
    let mut out = Vec::new();
    for info in avatar::types() {
        let read = Mutex::new([false; GENOME_LEN]);
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()) {
                scope.spawn(|| loop {
                    let index = next.fetch_add(1, Ordering::Relaxed) as u64;
                    if index >= GENOMES {
                        break;
                    }
                    let version = *info.versions.last().expect("a version");
                    one_genome(info.wire, version, index, &read);
                });
            }
        });
        let mut read = read.into_inner().unwrap();
        for byte in depth_bytes(info.wire) {
            read[byte] = true;
        }
        println!(
            "{}: {} bytes",
            info.wire,
            read.iter().filter(|r| **r).count()
        );
        out.extend(read.chunks(8).map(|bits| {
            bits.iter()
                .enumerate()
                .fold(0_u8, |byte, (i, r)| byte | u8::from(*r) << i)
        }));
    }
    std::fs::write("src/reads.bin", out).expect("write src/reads.bin");
}

fn one_genome(wire: &str, version: u32, index: u64, read: &Mutex<[bool; GENOME_LEN]>) {
    let mut genome = random(index);
    let tree = |g: &[u8]| render_tree_for_bytes(g, wire, version, Mood::Neutral).expect("a tree");
    let base = tree(&genome);
    for start in (0..GENOME_LEN).step_by(BLOCK) {
        let whole = genome.clone();
        let mut differs = false;
        for mask in [0xFF_u8, 0x5A, 0x81] {
            for byte in &mut genome[start..start + BLOCK] {
                *byte ^= mask;
            }
            differs |= tree(&genome) != base;
            genome.copy_from_slice(&whole);
        }
        if !differs {
            continue;
        }
        for i in start..start + BLOCK {
            if read.lock().unwrap()[i] {
                continue;
            }
            for mask in [0xFF_u8, 0x80, 0x01, 0x55, 0x10] {
                genome[i] ^= mask;
                let changed = tree(&genome) != base;
                genome[i] ^= mask;
                if changed {
                    read.lock().unwrap()[i] = true;
                    break;
                }
            }
        }
    }
}

/// The bytes a type's 3D figure takes its depth from, which no drawing
/// reads. Each range is the one its `depth.rs` in `crates/avatar-3d` names.
fn depth_bytes(wire: &str) -> Vec<usize> {
    match wire {
        "creature.wild" => (6160..=6175).collect(),
        "creature.wild-plus" => (6160..=6170).collect(),
        "creature.pixel-critters" => (12_288..=12_479)
            .filter(|b| ![12_386, 12_448].contains(b))
            .collect(),
        "creature.sprouts" => (6144..=6167).collect(),
        "creature.knitted-toys" => (6144..=6164)
            .filter(|b| ![6150, 6162].contains(b))
            .collect(),
        "creature.small-robots" => (6144..=6153).collect(),
        _ => Vec::new(),
    }
}

/// The same genomes on every machine, from the SplitMix64 generator.
fn random(index: u64) -> Vec<u8> {
    let mut state = index.wrapping_mul(0xD134_2543_DE82_EF95) ^ 0x6A09_E667_F3BC_C909;
    let mut next = move || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    (0..GENOME_LEN / 8)
        .flat_map(|_| next().to_le_bytes())
        .collect()
}
