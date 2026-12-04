//! The depth bytes move the 3D creature in depth only, each as its trait
//! says.

use avatar_3d::model::{mesh_bytes, BuildOptions, Model};
use avatar_3d::wild::{FIRST_DEPTH_BYTE, LAST_DEPTH_BYTE};
use avatar_svg::wild::{probe_genome, render_tree, Generation, GENOME_LEN};
use avatar_svg::Mood;

use crate::meshes::corpus;
use crate::support::model;

/// The probe genome with three layered limb pairs, for the tilt bytes of
/// pairs 0 to 2 and the limb thickness byte.
const LAYERED_SEED: u64 = 0;

/// The probe genome with four layered limb pairs, for the tilt byte of
/// pairs 3 on.
const FOUR_PAIRS_SEED: u64 = 6;

fn with(genome: &[u8; GENOME_LEN], byte: usize, value: u8) -> Box<[u8; GENOME_LEN]> {
    let mut out = Box::new(*genome);
    out[byte] = value;
    out
}

fn digest(model: &Model) -> Vec<u8> {
    mesh_bytes(model).expect("a built model is finite")
}

#[test]
fn the_2d_drawing_ignores_the_depth_bytes() {
    for (id, genome) in corpus() {
        let tree = render_tree(&genome, Mood::Neutral, Generation::V3);
        for value in [0, 255] {
            let mut changed = Box::new(*genome);
            changed[FIRST_DEPTH_BYTE..=LAST_DEPTH_BYTE].fill(value);
            assert_eq!(
                render_tree(&changed, Mood::Neutral, Generation::V3),
                tree,
                "{id}"
            );
        }
    }
}

/// Bytes 6160 to 6167 each change the mesh between 0 and 255 on a genome
/// they apply to.
#[test]
fn each_geometry_byte_moves_the_mesh() {
    let (_, any) = corpus().into_iter().next().expect("a corpus genome");
    let layered = Box::new(probe_genome(LAYERED_SEED));
    let four = Box::new(probe_genome(FOUR_PAIRS_SEED));
    for byte in FIRST_DEPTH_BYTE..=FIRST_DEPTH_BYTE + 7 {
        let genome = match byte - FIRST_DEPTH_BYTE {
            2..=4 | 6 => &layered,
            5 => &four,
            _ => &any,
        };
        let low = model(&with(genome, byte, 0), BuildOptions::untextured());
        let high = model(&with(genome, byte, 255), BuildOptions::untextured());
        assert_ne!(digest(&low), digest(&high), "byte {byte}");
    }
}

/// Byte 6168 changes only the materials' finish; bytes 6169 to 6175
/// change nothing.
#[test]
fn the_gloss_byte_moves_only_the_finish_and_the_rest_nothing() {
    for (id, genome) in corpus().into_iter().take(4) {
        let base = model(
            &with(&genome, FIRST_DEPTH_BYTE + 8, 0),
            BuildOptions::untextured(),
        );
        let glossy = model(
            &with(&genome, FIRST_DEPTH_BYTE + 8, 255),
            BuildOptions::untextured(),
        );
        assert_eq!(digest(&base), digest(&glossy), "{id}");
        assert_eq!(base.materials.len(), glossy.materials.len(), "{id}");
        for (a, b) in base.materials.iter().zip(&glossy.materials) {
            assert_eq!(
                (a.name, a.base, a.emission),
                (b.name, b.base, b.emission),
                "{id}"
            );
            assert_ne!(a.finish, b.finish, "{id}");
        }
        for byte in FIRST_DEPTH_BYTE + 9..=LAST_DEPTH_BYTE {
            let reference = model(&with(&genome, byte, 0), BuildOptions::untextured());
            let changed = model(&with(&genome, byte, 255), BuildOptions::untextured());
            assert_eq!(digest(&reference), digest(&changed), "{id} byte {byte}");
            assert_eq!(reference.materials, changed.materials, "{id} byte {byte}");
        }
    }
}
