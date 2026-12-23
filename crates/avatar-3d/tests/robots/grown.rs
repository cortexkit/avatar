//! Version 4 robots, whose parts grow from the genome: their solids are
//! sound, they stand where their drawing stands, cover what it covers, and
//! keep the drawing's own details.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use avatar_3d::mesh::check;
use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::robot::mapping::{entry, Kind, Solid};
use avatar_3d::robot::{build_at, extension, Version, UNIT};
use avatar_small_robots::GENOME_LEN;

use crate::builder::sound;
use crate::cases::random_genome;

/// The seed of the random robots here.
const SEED: u64 = 23;
/// The byte of the genome that says how lopsided a robot is.
const LOPSIDED: usize = 2560;

/// Robot `i` of this module: the first `plain` are as their genomes say, and
/// those after them are as lopsided as a robot gets.
fn genome(i: u64, plain: u64) -> Box<[u8; GENOME_LEN]> {
    let mut genome = random_genome(SEED, i);
    if i >= plain {
        genome[LOPSIDED] = 255;
    }
    genome
}

fn untextured(genome: &[u8; GENOME_LEN], version: Version) -> Model {
    build_at(genome, version, BuildOptions::untextured())
}

/// Runs `check` for every number below `count` on all the cores there are
/// and returns what it reports.
fn each(count: u64, check: impl Fn(u64) -> Vec<String> + Sync) -> Vec<String> {
    let next = AtomicU64::new(0);
    let found = Mutex::new(Vec::new());
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..cores {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= count {
                    break;
                }
                let reports = check(i);
                found.lock().expect("no check panics").extend(reports);
            });
        }
    });
    let mut found = found.into_inner().expect("no check panics");
    found.sort();
    found
}

/// Fails with how many reports there are and the first few.
fn assert_none(reports: &[String]) {
    assert!(
        reports.is_empty(),
        "{} reports, among them:\n{}",
        reports.len(),
        reports[..reports.len().min(30)].join("\n")
    );
}

/// Every part of 1,000 random robots and of 300 that are as lopsided as a
/// robot gets is watertight and faces outward, and no simpler shape stands
/// in for one the mesh module refused.
#[test]
fn every_grown_part_is_sound() {
    let reports = each(1_300, |i| {
        let model = untextured(&genome(i, 1_000), Version::V4);
        let mut out = Vec::new();
        for what in &extension(&model).stand_ins {
            out.push(format!("robot {i}: {what}"));
        }
        if out.is_empty() {
            sound(&format!("robot {i}"), &model);
        }
        for (at, part) in model.parts.iter().enumerate() {
            for found in [check::watertight(&part.mesh), check::outward(&part.mesh)] {
                if let Err(e) = found {
                    let entry = extension(&model).parts[at].entry;
                    out.push(format!("{} ({entry:?}) of robot {i}: {e}", part.name));
                }
            }
        }
        out
    });
    assert_none(&reports);
}

/// How wide the rounded edge of a hull extruded from its outline is: how far
/// its flat front ends inside its outline, at the side where that is least.
/// With it the hull's smaller side; `None` for a round hull, whose front is
/// not flat.
fn bevel(model: &Model, part: &str) -> Option<[f64; 2]> {
    let mesh = &model.parts.iter().find(|p| p.name == part)?.mesh;
    let front = mesh.positions.iter().map(|p| p[2]).fold(0.0, f64::max);
    let cap: Vec<_> = mesh
        .positions
        .iter()
        .filter(|p| front - p[2] < 1e-9)
        .collect();
    let round = cap.len() < 8;
    let most = |points: &mut dyn Iterator<Item = &[f64; 3]>, k: usize, sign: f64| {
        points
            .map(|p| sign * p[k])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let least = [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0)]
        .into_iter()
        .map(|(k, sign)| {
            most(&mut mesh.positions.iter(), k, sign) - most(&mut cap.iter().copied(), k, sign)
        })
        .fold(f64::INFINITY, f64::min);
    let side = |k: usize| {
        most(&mut mesh.positions.iter(), k, 1.0) + most(&mut mesh.positions.iter(), k, -1.0)
    };
    (!round).then_some([least / UNIT, side(0).min(side(1)) / UNIT])
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// The rounded edges of the flat hulls of 600 robots are on the median at
/// least 0.8 times as wide as version 3's, and every flat hull has one at
/// least a hundredth of its smaller side wide.
#[test]
fn grown_flat_hulls_keep_their_rounded_edges() {
    let all = Mutex::new((Vec::new(), Vec::new(), Vec::new()));
    let bare = each(600, |i| {
        let genome = genome(i, 600);
        let (before, after) = (
            untextured(&genome, Version::V3),
            untextured(&genome, Version::V4),
        );
        let mut bare = Vec::new();
        for part in ["head", "chassis", "pelvis"] {
            let mut all = all.lock().expect("no check panics");
            if let Some([b, _]) = bevel(&before, part) {
                all.0.push(b);
            }
            if let Some([b, side]) = bevel(&after, part) {
                all.1.push(b);
                all.2.push((b / side, i, part));
                if b < 0.01 * side {
                    bare.push(format!("the {part} of robot {i} has an edge of {b:.2}"));
                }
            }
        }
        bare
    });
    let (mut before, mut after, mut list) = all.into_inner().expect("no check panics");
    let (was, is) = (median(&mut before), median(&mut after));
    list.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!(
        "bevels: version 3 median {was:.2} of {}, version 4 median {is:.2} of {}; least by size {:.4?}",
        before.len(),
        after.len(),
        &list[..6]
    );
    assert_none(&bare);
    assert!(
        is >= 0.8 * was,
        "the median edge is {is}, version 3's {was}"
    );
}

/// Every round hull of 1,000 random robots and 300 as lopsided as a robot
/// gets is a round solid, but for the few whose outline has a deep dip
/// between two shoulders, where no round solid fits: at most one in fifty.
#[test]
fn grown_round_hulls_stay_round() {
    let (round, flat) = (AtomicU64::new(0), AtomicU64::new(0));
    each(1_300, |i| {
        let model = untextured(&genome(i, 1_000), Version::V4);
        for part in &extension(&model).parts {
            let (field, kind) = part.entry;
            let lathed = entry(field, kind).is_some_and(|e| {
                let solid = Solid::Lathe;
                matches!(e.kind, Kind::Drawable { solid: s, .. } if s == solid)
            });
            if part.role == field && lathed && ["head", "chassis", "pelvis"].contains(&field) {
                round.fetch_add(1, Ordering::Relaxed);
                if bevel(&model, field).is_some() {
                    flat.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        Vec::new()
    });
    let (round, flat) = (round.into_inner(), flat.into_inner());
    println!("{flat} of {round} round hulls are extruded instead");
    assert!(round > 600 && 50 * flat <= round, "{flat} of {round}");
}
