//! The depth bytes, 6160 to 6175: each byte the 3D creature reads changes
//! what it is meant to, the reserved ones change nothing, none changes the
//! 2D drawing or which parts the creature has, and the motion bytes change
//! no rest mesh.

use avatar_3d::model::{mesh_bytes, BuildOptions, Model};
use avatar_3d::wild_plus::{self, FIRST_DEPTH_BYTE, LAST_DEPTH_BYTE};
use avatar_svg::wild::GENOME_LEN;
use avatar_svg::Mood;
use avatar_wild_plus::Version;

use crate::support::corpus;

/// The bytes the depth traits read, as offsets from the first.
const READ: std::ops::RangeInclusive<usize> = 0..=10;

/// The gloss byte's offset from the first.
const GLOSS: usize = 8;

fn build(genome: &[u8; GENOME_LEN], version: Version) -> Model {
    wild_plus::build_with(genome, version, BuildOptions::untextured()).expect("the corpus builds")
}

/// The corpus genomes of the version-1 rows.
fn genomes() -> Vec<(String, Box<[u8; GENOME_LEN]>)> {
    corpus()
        .into_iter()
        .filter(|(_, v, _)| *v == Version::V1)
        .map(|(id, _, g)| (id, g))
        .collect()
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

/// The 2D type reads none of the depth bytes, at either version.
#[test]
fn the_depth_bytes_change_no_2d_drawing() {
    let all: Vec<usize> = (FIRST_DEPTH_BYTE..=LAST_DEPTH_BYTE).collect();
    for (id, genome) in genomes() {
        let (low, high) = (with(&genome, &all, 0), with(&genome, &all, 255));
        for mood in [Mood::Neutral, Mood::Happy, Mood::Waiting] {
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

/// Each depth byte but the gloss's changes some corpus creature's meshes
/// between 0 and 255; the gloss byte changes the materials' finish alone;
/// the reserved bytes change nothing; and no byte adds or removes a part.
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
fn check_byte(genomes: &[(String, Box<[u8; GENOME_LEN]>)], offset: usize) -> Result<(), String> {
    let byte = FIRST_DEPTH_BYTE + offset;
    let fail = |what: String| Err(format!("byte {byte}: {what}"));
    let mut meshes_changed = false;
    for (id, genome) in genomes {
        let (a, b) = (
            build(&with(genome, &[byte], 0), Version::V1),
            build(&with(genome, &[byte], 255), Version::V1),
        );
        if names(&a) != names(&b) || a.bones.len() != b.bones.len() {
            return fail(format!("changes {id}'s parts or bones"));
        }
        let mesh_differs = mesh_bytes(&a).ok() != mesh_bytes(&b).ok();
        let finish_differs = a
            .materials
            .iter()
            .zip(&b.materials)
            .any(|(p, q)| p.finish != q.finish);
        if a.materials
            .iter()
            .zip(&b.materials)
            .any(|(p, q)| p.base != q.base)
        {
            return fail(format!("changes {id}'s colours"));
        }
        if offset == GLOSS {
            if mesh_differs || !finish_differs {
                return fail(format!(
                    "the gloss changes {id}'s meshes or leaves its finish"
                ));
            }
        } else if finish_differs {
            return fail(format!("changes {id}'s finish"));
        }
        if !READ.contains(&offset)
            && (mesh_differs || format!("{:?}", a.bones) != format!("{:?}", b.bones))
        {
            return fail(format!("is reserved but changes {id}"));
        }
        meshes_changed |= mesh_differs;
    }
    if READ.contains(&offset) && offset != GLOSS && !meshes_changed {
        return fail("changes no corpus creature's meshes".into());
    }
    Ok(())
}

/// The motion bytes, 14336 to 14345, change no rest mesh.
#[test]
fn the_motion_bytes_change_no_rest_mesh() {
    let motion: Vec<usize> = (14_336..=14_345).collect();
    for (id, genome) in genomes().into_iter().take(4) {
        let a = build(&with(&genome, &motion, 0), Version::V1);
        let b = build(&with(&genome, &motion, 255), Version::V1);
        assert_eq!(mesh_bytes(&a).ok(), mesh_bytes(&b).ok(), "{id}");
    }
}
