//! Measures how much of its genome a type really draws from, and how alike
//! its creatures are.
//!
//! ```text
//! cargo run --release -p avatar-vectors --example genome_use -- \
//!     --type creature.sprouts --version 3 [--genomes 8] [--crowd 600] \
//!     [--set BYTE=VALUE]... [--bytes]
//! ```
//!
//! It prints two measurements of the neutral drawing:
//!
//! * **Bits.** Every bit of a genome is flipped alone. A flip counts as
//!   *used* when it changes the render tree, as *visible* when it changes at
//!   least 3 pixels at 48 px (a colour channel by more than a tenth of full
//!   scale), and as *outline* when it moves at least 3 pixels at 48 px across
//!   the drawing's edge. The least, median and most over the genomes are
//!   printed. A choice from a list counts only the bits that cross into
//!   another entry, so a type that picks its parts scores low.
//! * **Near twins.** Of a crowd of random creatures, the share that have
//!   another with nearly the same outline at 48 px: the two outlines differ
//!   by less than a tenth of the area they cover together.
//!
//! `--bytes` also lists, for the first genome, every byte that is used and
//! how many of its bits are used, visible and outline, to find the bytes
//! that do too little. Genomes come from BLAKE3 as in `random_sheet`, so the
//! same arguments measure the same creatures on every machine.

use std::{
    process,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    thread,
};

use avatar::{render_image, render_tree_for_bytes, Alpha, GroundShadow, ImageOptions, Mood};

const USAGE: &str = "usage: genome_use --type TYPE --version N [--genomes N] [--crowd N] \
                     [--set BYTE=VALUE]... [--bytes]";
const GENOME_LEN: usize = 16_384;
/// The size at which a change has to be seen: an avatar in a dock or a list.
const PX: u32 = 48;
/// A channel this far off is a change a person can see.
const SEEN: u8 = 25;
/// Pixels that have to change before a flip counts.
const PIXELS: usize = 3;
/// Genomes are first scrambled in blocks of this many bytes: a block that
/// changes nothing is not read, and its bits are skipped.
const BLOCK: usize = 64;

const OPTIONS: ImageOptions = ImageOptions {
    ground_shadow: GroundShadow::Drop,
    alpha: Alpha::Premultiplied,
};

struct Args {
    avatar_type: String,
    version: u32,
    genomes: u64,
    crowd: u64,
    set: Vec<(usize, u8)>,
    bytes: bool,
}

/// The bits of one byte that are used, visible and in the outline.
type Counts = [usize; 3];

fn main() {
    let args = parse_args();
    if args.genomes > 0 {
        let mut totals: Vec<Counts> = Vec::new();
        for index in 0..args.genomes {
            let per_byte = bits(&args, genome(&args, 1, index));
            if args.bytes && index == 0 {
                println!("byte\tused\tvisible\toutline");
                for (byte, c) in &per_byte {
                    println!("{byte}\t{}\t{}\t{}", c[0], c[1], c[2]);
                }
            }
            totals.push([0, 1, 2].map(|k| per_byte.iter().map(|(_, c)| c[k]).sum()));
        }
        println!("bits over {} genomes (least, median, most):", args.genomes);
        for (k, name) in ["used", "visible at 48 px", "outline at 48 px"]
            .iter()
            .enumerate()
        {
            let mut all: Vec<usize> = totals.iter().map(|t| t[k]).collect();
            all.sort_unstable();
            println!(
                "  {name}: {}, {}, {}",
                all[0],
                all[all.len() / 2],
                all[all.len() - 1]
            );
        }
    }
    if args.crowd > 1 {
        twins(&args);
    }
}

/// Flips every bit the drawing may read and counts what each flip changes.
fn bits(args: &Args, genome: Vec<u8>) -> Vec<(usize, Counts)> {
    let tree = |bytes: &[u8]| {
        render_tree_for_bytes(bytes, &args.avatar_type, args.version, Mood::Neutral)
            .unwrap_or_else(|error| fail(&error.to_string()))
    };
    let base = tree(&genome);
    let picture = image(args, &genome);
    let read: Vec<usize> = (0..GENOME_LEN / BLOCK)
        .filter(|block| {
            [0x5a_u8, 0xff, 0x33, 0x81].iter().any(|mask| {
                let mut bytes = genome.clone();
                for (i, byte) in bytes[block * BLOCK..(block + 1) * BLOCK]
                    .iter_mut()
                    .enumerate()
                {
                    *byte ^= mask.rotate_left(i as u32 % 8) | 1;
                }
                tree(&bytes) != base
            })
        })
        .flat_map(|block| block * BLOCK..(block + 1) * BLOCK)
        .collect();
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..thread::available_parallelism().map_or(1, usize::from) {
            scope.spawn(|| {
                let mut bytes = genome.clone();
                while let Some(&byte) = read.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut counts = [0; 3];
                    for bit in 0..8 {
                        bytes[byte] ^= 1 << bit;
                        if tree(&bytes) != base {
                            let changed = image(args, &bytes);
                            let pixels = || {
                                changed
                                    .as_chunks::<4>()
                                    .0
                                    .iter()
                                    .zip(picture.as_chunks::<4>().0)
                            };
                            let seen = pixels()
                                .filter(|(a, b)| {
                                    a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > SEEN)
                                })
                                .count();
                            let edge = pixels().filter(|(a, b)| (a[3] > 127) != (b[3] > 127));
                            counts[0] += 1;
                            counts[1] += usize::from(seen >= PIXELS);
                            counts[2] += usize::from(edge.count() >= PIXELS);
                        }
                        bytes[byte] ^= 1 << bit;
                    }
                    if counts[0] > 0 {
                        found
                            .lock()
                            .expect("no thread panicked")
                            .push((byte, counts));
                    }
                }
            });
        }
    });
    let mut found = found.into_inner().expect("no thread panicked");
    found.sort_unstable();
    found
}

/// Compares the outlines of a crowd of random creatures with each other.
fn twins(args: &Args) {
    let masks: Vec<Vec<u64>> = (0..args.crowd)
        .map(|index| {
            let pixels = image(args, &genome(args, 2, index));
            let mut mask = vec![0_u64; (PX * PX).div_ceil(64) as usize];
            for (i, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
                if pixel[3] > 127 {
                    mask[i / 64] |= 1 << (i % 64);
                }
            }
            mask
        })
        .collect();
    let mut nearest: Vec<f64> = (0..masks.len())
        .map(|a| {
            (0..masks.len())
                .filter(|&b| b != a)
                .map(|b| {
                    let (mut both, mut either) = (0, 0);
                    for (x, y) in masks[a].iter().zip(&masks[b]) {
                        both += (x & y).count_ones();
                        either += (x | y).count_ones();
                    }
                    1.0 - f64::from(both) / f64::from(either.max(1))
                })
                .fold(1.0, f64::min)
        })
        .collect();
    nearest.sort_by(f64::total_cmp);
    let n = nearest.len();
    let near = nearest.iter().filter(|&&d| d < 0.10).count();
    println!(
        "outline distance to the nearest of {n} creatures: median {:.3}, closest tenth {:.3}",
        nearest[n / 2],
        nearest[n / 10]
    );
    println!(
        "creatures with a near twin: {near} of {n} ({:.1}%)",
        100.0 * near as f64 / n as f64
    );
}

fn image(args: &Args, bytes: &[u8]) -> Vec<u8> {
    render_image(
        bytes,
        &args.avatar_type,
        args.version,
        Mood::Neutral,
        PX,
        &OPTIONS,
    )
    .unwrap_or_else(|error| fail(&error.to_string()))
    .pixels
}

/// Genome `index` of `seed`, the one `random_sheet` draws, with the `--set`
/// bytes overwritten.
fn genome(args: &Args, seed: u64, index: u64) -> Vec<u8> {
    let mut key = [0_u8; 32];
    key[..8].copy_from_slice(&seed.to_le_bytes());
    key[8..16].copy_from_slice(&index.to_le_bytes());
    let mut hasher = blake3::Hasher::new_keyed(&key);
    hasher.update(b"avatar random_sheet genome");
    let mut bytes = vec![0; GENOME_LEN];
    hasher.finalize_xof().fill(&mut bytes);
    for &(byte, value) in &args.set {
        *bytes
            .get_mut(byte)
            .unwrap_or_else(|| fail(&format!("--set: a genome has no byte {byte}"))) = value;
    }
    bytes
}

fn parse_args() -> Args {
    let mut args = Args {
        avatar_type: String::new(),
        version: 0,
        genomes: 8,
        crowd: 600,
        set: Vec::new(),
        bytes: false,
    };
    let mut words = std::env::args().skip(1);
    while let Some(flag) = words.next() {
        if flag == "--bytes" {
            args.bytes = true;
            continue;
        }
        let value = words
            .next()
            .unwrap_or_else(|| fail(&format!("{flag} needs a value\n{USAGE}")));
        match flag.as_str() {
            "--type" => args.avatar_type = value,
            "--version" => args.version = number(&flag, &value),
            "--genomes" => args.genomes = number(&flag, &value),
            "--crowd" => args.crowd = number(&flag, &value),
            "--set" => {
                let (byte, to) = value
                    .split_once('=')
                    .unwrap_or_else(|| fail(&format!("--set {value:?} is not BYTE=VALUE")));
                args.set.push((number(&flag, byte), number(&flag, to)));
            }
            _ => fail(&format!("unknown argument {flag:?}\n{USAGE}")),
        }
    }
    if args.avatar_type.is_empty() || args.version == 0 {
        fail(USAGE);
    }
    args
}

fn number<T: std::str::FromStr>(flag: &str, value: &str) -> T {
    value
        .parse()
        .unwrap_or_else(|_| fail(&format!("{flag}: {value:?} is not a whole number in range")))
}

fn fail(message: &str) -> ! {
    eprintln!("genome_use: {message}");
    process::exit(1)
}
