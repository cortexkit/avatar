//! Version 4 robots, whose parts grow from the genome: their solids are
//! sound, they stand where their drawing stands, cover what it covers, and
//! keep the drawing's own details.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use avatar_3d::mesh::{check, Mesh};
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
pub fn genome(i: u64, plain: u64) -> Box<[u8; GENOME_LEN]> {
    let mut genome = random_genome(SEED, i);
    if i >= plain {
        genome[LOPSIDED] = 255;
    }
    genome
}

pub fn untextured(genome: &[u8; GENOME_LEN], version: Version) -> Model {
    build_at(genome, version, BuildOptions::untextured())
}

/// Runs `check` for every number below `count` on all the cores there are
/// and returns what it reports.
pub fn each(count: u64, check: impl Fn(u64) -> Vec<String> + Sync) -> Vec<String> {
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
pub fn assert_none(reports: &[String]) {
    assert!(
        reports.is_empty(),
        "{} reports, among them:\n{}",
        reports.len(),
        reports[..reports.len().min(30)].join("\n")
    );
}

/// The most triangles a robot may have.
const MOST_TRIANGLES: usize = 12_000;

/// Every part of 1,000 random robots and of 300 that are as lopsided as a
/// robot gets is watertight and faces outward, no simpler shape stands in
/// for one the mesh module refused, and no robot is over the triangle limit.
#[test]
fn every_grown_part_is_sound() {
    let reports = each(1_300, |i| {
        let model = untextured(&genome(i, 1_000), Version::V4);
        let mut out = Vec::new();
        for what in &extension(&model).stand_ins {
            out.push(format!("robot {i}: {what}"));
        }
        let triangles = model.triangle_count();
        if triangles > MOST_TRIANGLES {
            let mut parts: Vec<(usize, &str)> = model
                .parts
                .iter()
                .map(|p| (p.mesh.triangles.len(), p.name.as_str()))
                .collect();
            parts.sort_unstable();
            parts.reverse();
            let most = &parts[..parts.len().min(12)];
            out.push(format!("robot {i} has {triangles} triangles: {most:?}"));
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
/// its front, whose triangles face neither left nor right, ends inside its
/// outline at the side where that is least. With it the hull's smaller
/// side; `None` for a round hull, which has no such front.
fn bevel(model: &Model, part: &str) -> Option<[f64; 2]> {
    let mesh = &model.parts.iter().find(|p| p.name == part)?.mesh;
    let mut front = Vec::new();
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|v| mesh.positions[v as usize]);
        let (u, v) = (
            [0, 1, 2].map(|k| b[k] - a[k]),
            [0, 1, 2].map(|k| c[k] - a[k]),
        );
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let long = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if n[2] > 0.7 * long && n[0].abs() < 1e-6 * long {
            front.extend([a, b, c]);
        }
    }
    let most = |points: &[[f64; 3]], k: usize, sign: f64| {
        points
            .iter()
            .map(|p| sign * p[k])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let all = &mesh.positions;
    let side = |k: usize| most(all, k, 1.0) + most(all, k, -1.0);
    let across = most(&front, 0, 1.0) + most(&front, 0, -1.0);
    // A round hull has at most a stray triangle that faces straight ahead.
    let flat = across > 0.4 * side(0);
    let least = [1.0, -1.0]
        .map(|sign| most(all, 0, sign) - most(&front, 0, sign))
        .into_iter()
        .fold(f64::INFINITY, f64::min);
    flat.then_some([least / UNIT, side(0).min(side(1)) / UNIT])
}

pub fn median(values: &mut [f64]) -> f64 {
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

/// How often a closed mesh, whose solids may overlap, goes round a point: 0
/// outside all of them.
pub fn winding(mesh: &Mesh, p: [f64; 3]) -> i32 {
    let mut round = 0;
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|v| mesh.positions[v as usize]);
        // The ray along +x, a hair off the grid the vertices lie on.
        let (y, z) = (p[1] + 1.234_567e-7, p[2] + 2.345_678e-7);
        let side =
            |a: [f64; 3], b: [f64; 3]| (b[1] - a[1]) * (z - a[2]) - (b[2] - a[2]) * (y - a[1]);
        let (sa, sb, sc) = (side(b, c), side(c, a), side(a, b));
        let area = sa + sb + sc;
        let inside = (sa > 0.0 && sb > 0.0 && sc > 0.0) || (sa < 0.0 && sb < 0.0 && sc < 0.0);
        if inside && (sa * a[0] + sb * b[0] + sc * c[0]) / area > p[0] {
            round += if area > 0.0 { 1 } else { -1 };
        }
    }
    round
}

/// Whether two meshes overlap: a vertex, or the middle of an edge or a
/// triangle, of one is inside the other.
fn touch(a: &Mesh, b: &Mesh) -> bool {
    let bounds = |m: &Mesh| {
        m.positions
            .iter()
            .fold(([f64::MAX; 3], [f64::MIN; 3]), |(lo, hi), p| {
                (
                    [0, 1, 2].map(|k: usize| lo[k].min(p[k])),
                    [0, 1, 2].map(|k: usize| hi[k].max(p[k])),
                )
            })
    };
    let ((alo, ahi), (blo, bhi)) = (bounds(a), bounds(b));
    let holds =
        |lo: [f64; 3], hi: [f64; 3], p: [f64; 3]| (0..3).all(|k| p[k] >= lo[k] && p[k] <= hi[k]);
    let into = |m: &Mesh, other: &Mesh, lo: [f64; 3], hi: [f64; 3]| {
        let edges = m.triangles.iter().flat_map(|t| {
            let c = t.map(|v| m.positions[v as usize]);
            let mean =
                |w: [f64; 3]| [0, 1, 2].map(|k| w[0] * c[0][k] + w[1] * c[1][k] + w[2] * c[2][k]);
            [
                mean([0.5, 0.5, 0.0]),
                mean([0.0, 0.5, 0.5]),
                mean([0.5, 0.0, 0.5]),
                mean([1.0 / 3.0; 3]),
            ]
        });
        m.positions
            .iter()
            .copied()
            .chain(edges)
            .any(|p| holds(lo, hi, p) && winding(other, p) != 0)
    };
    (0..3).all(|k| alo[k] <= bhi[k] && blo[k] <= ahi[k])
        && (into(a, b, blo, bhi) || into(b, a, alo, ahi))
}

/// Nothing floats: at rest every part of a robot is joined to the head
/// through parts that run into each other, but for the light under a robot
/// that hovers.
#[test]
fn grown_robots_hold_together() {
    let reports = each(300, |i| {
        let genome = genome(i, 200);
        let model = untextured(&genome, Version::V4);
        let roles = &extension(&model).parts;
        let mut joined = vec![0];
        let mut left: Vec<usize> = (1..model.parts.len())
            .filter(|&p| !matches!(roles[p].role, "ring" | "flame"))
            .collect();
        let mut from = 0;
        while from < joined.len() {
            let host = &model.parts[joined[from]].mesh;
            let (near, far) = left
                .into_iter()
                .partition(|&p: &usize| touch(&model.parts[p].mesh, host));
            joined.extend::<Vec<usize>>(near);
            left = far;
            from += 1;
        }
        left.into_iter()
            .map(|p| {
                let (kind, name) = (roles[p].entry, &model.parts[p].name);
                format!("{name} {kind:?} of robot {i} floats")
            })
            .collect()
    });
    assert_none(&reports);
}
