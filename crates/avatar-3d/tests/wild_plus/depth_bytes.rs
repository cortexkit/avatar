//! The depth bytes, 6160 to 6175: each byte the 3D creature reads changes
//! what it is meant to, the reserved ones change nothing, none changes the
//! 2D drawing, the idle motion or which parts the creature has, and the
//! motion bytes change no rest mesh.

use avatar_3d::model::{mesh_bytes, BuildOptions, Model};
use avatar_3d::wild_plus::{self, FIRST_DEPTH_BYTE, LAST_DEPTH_BYTE};
use avatar_small_robots::MOODS;
use avatar_svg::wild::{probe_genome, GENOME_LEN};
use avatar_wild_plus::Version;
use sha2::{Digest, Sha256};

use crate::pinned::{material_bytes, rig_bytes};
use crate::support::{corpus, with_scheme};

/// The bytes the depth traits read, as offsets from the first.
const READ: std::ops::RangeInclusive<usize> = 0..=10;

/// The gloss byte's offset from the first.
const GLOSS: usize = 8;

/// How many probe genomes, from seed 0, are built beside the corpus.
const SEEDS: u64 = 8;

fn build(genome: &[u8; GENOME_LEN], version: Version) -> Model {
    wild_plus::build_with(genome, version, BuildOptions::untextured()).expect("the genomes build")
}

/// The corpus genomes of the version-1 rows, then the first probe
/// genomes, each with the version it is built at: the probes at version 1
/// and at version 2 with bit 0 of byte 16,002 set.
fn genomes() -> Vec<(String, Box<[u8; GENOME_LEN]>, Version)> {
    let mut out: Vec<_> = corpus()
        .into_iter()
        .filter(|(_, v, _)| *v == Version::V1)
        .map(|(id, v, g)| (id, g, v))
        .collect();
    for seed in 0..SEEDS {
        let genome = probe_genome(seed);
        out.push((format!("probe {seed}"), Box::new(genome), Version::V1));
        out.push((
            format!("probe {seed} tog"),
            with_scheme(&genome, true),
            Version::V2,
        ));
    }
    out
}

fn with(genome: &[u8; GENOME_LEN], bytes: &[usize], value: u8) -> Box<[u8; GENOME_LEN]> {
    let mut out = Box::new(*genome);
    for &b in bytes {
        out[b] = value;
    }
    out
}

/// The parts' names, in order: which parts the creature has.
fn names(model: &Model) -> Vec<String> {
    model.parts.iter().map(|p| p.name.clone()).collect()
}

/// The 2D type reads none of the depth bytes, at either version, in any
/// mood.
#[test]
fn the_depth_bytes_change_no_2d_drawing() {
    let all: Vec<usize> = (FIRST_DEPTH_BYTE..=LAST_DEPTH_BYTE).collect();
    for (id, genome, _) in genomes() {
        let (low, high) = (with(&genome, &all, 0), with(&genome, &all, 255));
        for &mood in &MOODS {
            assert_eq!(
                avatar_wild_plus::render_tree(&low, mood, None),
                avatar_wild_plus::render_tree(&high, mood, None),
                "{id}"
            );
            assert_eq!(
                avatar_wild_plus::render_tree_v2(&low, mood, None),
                avatar_wild_plus::render_tree_v2(&high, mood, None),
                "{id}"
            );
        }
    }
}

/// Each depth byte but the gloss's changes some creature's meshes between
/// 0 and 255; the gloss byte changes the materials' digest
/// ([`material_bytes`]) and no mesh; the reserved bytes change no mesh,
/// rig or material; and no byte adds or removes a part or a bone, changes
/// a colour or a material but by gloss, or changes an idle value: the
/// motion parameters the idle layer reads from the motion bytes, and its
/// breathing, weight-shift and glance bones and amplitudes.
#[test]
fn each_depth_byte_changes_its_own_output() {
    let genomes = genomes();
    let failures = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for offset in 0..=(LAST_DEPTH_BYTE - FIRST_DEPTH_BYTE) {
            let (genomes, failures) = (&genomes, &failures);
            scope.spawn(move || {
                if let Err(e) = check_byte(genomes, offset) {
                    failures.lock().expect("no test thread panics").push(e);
                }
            });
        }
    });
    let failures = failures.into_inner().expect("no test thread panics");
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The checks of [`each_depth_byte_changes_its_own_output`] for the byte
/// `offset` past the first, or the first that fails.
fn check_byte(
    genomes: &[(String, Box<[u8; GENOME_LEN]>, Version)],
    offset: usize,
) -> Result<(), String> {
    let byte = FIRST_DEPTH_BYTE + offset;
    let fail = |what: String| Err(format!("byte {byte}: {what}"));
    let mut meshes_changed = false;
    for (id, genome, version) in genomes {
        let (a, b) = (
            build(&with(genome, &[byte], 0), *version),
            build(&with(genome, &[byte], 255), *version),
        );
        if names(&a) != names(&b) || a.bones.len() != b.bones.len() {
            return fail(format!("changes {id}'s parts or bones"));
        }
        if a.motion.params != b.motion.params || a.motion.idle != b.motion.idle {
            return fail(format!(
                "changes {id}'s idle: {:?} {:?} against {:?} {:?}",
                a.motion.params, a.motion.idle, b.motion.params, b.motion.idle
            ));
        }
        let mesh_differs = mesh_bytes(&a).ok() != mesh_bytes(&b).ok();
        let materials_differ = material_bytes(&a) != material_bytes(&b);
        if a.materials
            .iter()
            .zip(&b.materials)
            .any(|(p, q)| (p.name, p.base) != (q.name, q.base))
        {
            return fail(format!("changes {id}'s colours"));
        }
        if offset == GLOSS {
            if mesh_differs || !materials_differ {
                return fail(format!(
                    "the gloss changes {id}'s meshes or leaves its materials"
                ));
            }
        } else if materials_differ {
            return fail(format!("changes {id}'s materials"));
        }
        if !READ.contains(&offset) && (mesh_differs || rig_bytes(&a) != rig_bytes(&b)) {
            return fail(format!("is reserved but changes {id}"));
        }
        meshes_changed |= mesh_differs;
    }
    if READ.contains(&offset) && offset != GLOSS && !meshes_changed {
        return fail("changes no creature's meshes".into());
    }
    Ok(())
}

/// A digest of everything a model holds, its texture pixels included.
fn everything(model: &Model) -> Vec<u8> {
    Sha256::digest(format!("{model:?}").as_bytes()).to_vec()
}

/// The reserved bytes change no output at all: the whole model built with
/// every texture drawn, its pixels, motion and extension included, is the
/// same with each reserved byte at 0 and at 255.
#[test]
fn the_reserved_bytes_change_nothing() {
    for (id, genome, version) in genomes().into_iter().step_by(3).take(5) {
        let options = BuildOptions::default().with_texture_px(64);
        let reference = wild_plus::build_with(&genome, version, options).expect("it builds");
        for offset in (0..=(LAST_DEPTH_BYTE - FIRST_DEPTH_BYTE)).filter(|o| !READ.contains(o)) {
            let byte = FIRST_DEPTH_BYTE + offset;
            for value in [0, 255] {
                let changed =
                    wild_plus::build_with(&with(&genome, &[byte], value), version, options)
                        .expect("it builds");
                assert_eq!(
                    everything(&reference),
                    everything(&changed),
                    "{id} byte {byte} at {value}"
                );
            }
        }
    }
}

/// The motion bytes, 14336 to 14345, change no rest mesh.
#[test]
fn the_motion_bytes_change_no_rest_mesh() {
    let motion: Vec<usize> = (14_336..=14_345).collect();
    for (id, genome, version) in genomes().into_iter().step_by(3).take(6) {
        let a = build(&with(&genome, &motion, 0), version);
        let b = build(&with(&genome, &motion, 255), version);
        assert_eq!(mesh_bytes(&a).ok(), mesh_bytes(&b).ok(), "{id}");
    }
}
