//! Checks of inflation: hand-made regions that exercise holes, loops,
//! pinches, bases, caps and mirroring, and the inflated bodies and limb
//! tubes of the Wild corpus and probe genomes.

use super::super::check;
use super::super::{
    inflate, spine_tube, unit_circle, Inflation, Mesh, MeshError, Region, Solid, SpineTube,
};

#[path = "../../../examples/wild_pins/meshes.rs"]
mod meshes;

/// `n` points round a circle of `radius` about `centre`, counter-clockwise
/// with x right and y up, starting at angle 0 (+x).
fn circle(centre: [f64; 2], radius: f64, n: u32) -> Vec<[f64; 2]> {
    unit_circle(n as usize)
        .iter()
        .map(|&[sin, cos]| [centre[0] + radius * cos, centre[1] + radius * sin])
        .collect()
}

/// The area a ring encloses, positive counter-clockwise (x right, y up).
fn area(ring: &[[f64; 2]]) -> f64 {
    (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// `ring` wound counter-clockwise.
fn counter_clockwise(mut ring: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    if area(&ring) < 0.0 {
        ring.reverse();
    }
    ring
}

fn spec(cell: f64, front: f64, back: f64) -> Inflation<'static> {
    Inflation {
        cell,
        front,
        back,
        base: None,
        axis: None,
        cap: None,
    }
}

/// Watertight, outward and well shaped, with every failure named.
fn assert_sound(name: &str, mesh: &Mesh) {
    for (what, result) in [
        ("watertight", check::watertight(mesh)),
        ("outward", check::outward(mesh)),
        ("well shaped", check::well_shaped(mesh)),
    ] {
        if let Err(e) = result {
            panic!("{name} is not {what}: {e}");
        }
    }
}

/// V − E + F of the welded mesh: 2 for a closed surface with no hole
/// through it, 0 with one.
fn euler(mesh: &Mesh) -> i64 {
    let ids = check::weld(mesh);
    let mut edges = std::collections::HashSet::new();
    let mut points = std::collections::HashSet::new();
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| ids[i as usize]);
        for (p, q) in [(a, b), (b, c), (c, a)] {
            edges.insert((p.min(q), p.max(q)));
            points.insert(p);
        }
    }
    points.len() as i64 - edges.len() as i64 + mesh.triangles.len() as i64
}

/// How many triangles lie over `p` seen along z.
fn cover(mesh: &Mesh, p: [f64; 2]) -> usize {
    mesh.triangles
        .iter()
        .filter(|t| {
            let [a, b, c] = t.map(|i| {
                let q = mesh.positions[i as usize];
                [q[0], q[1]]
            });
            let side = |u: [f64; 2], v: [f64; 2]| {
                (v[0] - u[0]) * (p[1] - u[1]) - (v[1] - u[1]) * (p[0] - u[0])
            };
            let s = [side(a, b), side(b, c), side(c, a)];
            s.iter().all(|v| *v > 0.0) || s.iter().all(|v| *v < 0.0)
        })
        .count()
}

/// The disc fixture: radius 60 about the origin, 20 cells across its
/// radius, symmetric about x = 0.
fn disc() -> (Region, Inflation<'static>) {
    let region = Region::new(&[circle([0.0, 0.0], 60.0, 128)]).unwrap();
    let spec = Inflation {
        axis: Some(0.0),
        ..spec(3.0, 48.0, 45.0)
    };
    (region, spec)
}

#[test]
fn a_disc_inflates_to_a_sound_smooth_mirror_exact_solid() {
    let (region, spec) = disc();
    let solid = inflate(&region, &spec).unwrap();
    let mesh = &solid.mesh;
    assert_sound("disc", mesh);
    check::mirror_exact(mesh, 0.0).unwrap();
    let interior = check::smooth_inflated(&solid, &region, &spec).unwrap();
    let front = mesh.textured_front.iter().filter(|f| **f).count();
    assert!(
        2 * interior >= front,
        "{interior} interior triangles of {} on the front",
        front
    );
    assert_eq!(euler(mesh), 2);
    assert!(solid.rough.iter().all(|r| !r), "a disc has no pinch");
    // Its depth at the middle is the front and back depth.
    let top = mesh.positions.iter().map(|p| p[2]).fold(0.0, f64::max);
    let bottom = mesh.positions.iter().map(|p| p[2]).fold(0.0, f64::min);
    assert!((top - 48.0).abs() < 0.5 && (bottom + 45.0).abs() < 0.5, "{top} {bottom}");
}

#[test]
fn a_base_cuts_the_solid_flat_with_split_rim_vertices() {
    let (region, disc) = disc();
    let spec = Inflation {
        base: Some(40.0),
        ..disc
    };
    let solid = inflate(&region, &spec).unwrap();
    let mesh = &solid.mesh;
    assert_sound("disc on a base", mesh);
    check::mirror_exact(mesh, 0.0).unwrap();
    check::smooth_inflated(&solid, &region, &spec).unwrap();
    assert_eq!(euler(mesh), 2);
    assert!(mesh.positions.iter().all(|p| p[1] <= 40.0));
    // The base is flat and faces down out of the solid (+y), and each rim
    // vertex has a copy on the wall, which faces sideways.
    let on_base: Vec<usize> = (0..mesh.positions.len())
        .filter(|v| mesh.positions[*v][1] == 40.0)
        .collect();
    let base_faces = mesh
        .triangles
        .iter()
        .filter(|t| t.iter().all(|v| mesh.positions[*v as usize][1] == 40.0))
        .count();
    assert!(base_faces > 100, "{base_faces} base triangles");
    let wall = on_base
        .iter()
        .filter(|v| mesh.normals[**v] != [0.0, 1.0, 0.0])
        .count();
    assert!(wall > 20, "{wall} rim vertices on the wall");
    for v in on_base {
        let n = mesh.normals[v];
        assert!(n == [0.0, 1.0, 0.0] || n[1] == 0.0, "vertex {v} normal {n:?}");
    }
}

#[test]
fn a_cutout_ring_makes_a_hole_through_the_solid() {
    let outer = circle([0.0, 0.0], 60.0, 128);
    let mut inner = circle([0.0, 0.0], 20.0, 64);
    inner.reverse();
    let region = Region::new(&[outer, inner]).unwrap();
    assert_eq!(region.winding([0.0, 0.0]), 0);
    let spec = Inflation {
        axis: Some(0.0),
        ..spec(3.0, 30.0, 30.0)
    };
    let solid = inflate(&region, &spec).unwrap();
    assert_sound("ring", &solid.mesh);
    check::mirror_exact(&solid.mesh, 0.0).unwrap();
    check::smooth_inflated(&solid, &region, &spec).unwrap();
    assert_eq!(euler(&solid.mesh), 0, "one hole through");
    assert_eq!(cover(&solid.mesh, [0.0, 0.0]), 0);
    assert_eq!(cover(&solid.mesh, [40.3, 0.7]), 2, "front and back");
}

/// A ring that goes round twice, r = 50 + 15·cos(θ/2) for θ from 0 to 4π,
/// crossing itself once on the axis: the middle winds round twice.
fn double_loop() -> Vec<[f64; 2]> {
    let n = 256;
    let half = unit_circle(n);
    let full = unit_circle(n / 2);
    (0..n)
        .map(|k| {
            let r = 50.0 + 15.0 * half[k][1];
            let [sin, cos] = full[k % (n / 2)];
            [r * sin, r * cos]
        })
        .collect()
}

#[test]
fn a_loop_winding_round_twice_stays_filled() {
    let region = Region::new(&[double_loop()]).unwrap();
    assert_eq!(region.winding([0.0, 0.0]).abs(), 2);
    let spec = Inflation {
        axis: Some(0.0),
        ..spec(3.0, 40.0, 40.0)
    };
    let solid = inflate(&region, &spec).unwrap();
    assert_sound("double loop", &solid.mesh);
    check::mirror_exact(&solid.mesh, 0.0).unwrap();
    check::smooth_inflated(&solid, &region, &spec).unwrap();
    assert_eq!(euler(&solid.mesh), 2, "no hole");
    assert_eq!(cover(&solid.mesh, [0.37, 0.41]), 2, "front and back");
}

/// Two discs touching at (1, 1), the middle of a cell on a 2-unit grid,
/// joined the long way round by an arc band, so that a hole lies between
/// them and the band with the touching point on its edge.
fn lobes() -> Region {
    let r = 200.0_f64.sqrt();
    let a = circle([-9.0, -9.0], r, 64);
    let b = circle([11.0, 11.0], r, 64);
    let centre = [11.0, -9.0];
    let n = 64;
    let turn = unit_circle(n);
    let at = |k: usize, radius: f64| {
        let [sin, cos] = turn[k % n];
        [centre[0] + radius * cos, centre[1] + radius * sin]
    };
    // From the direction of the first disc (−x) the long way round to the
    // second (+y).
    let arc: Vec<usize> = (n / 2..=n + n / 4).collect();
    let mut band: Vec<[f64; 2]> = arc.iter().map(|k| at(*k, 25.0)).collect();
    band.extend(arc.iter().rev().map(|k| at(*k, 15.0)));
    Region::new(&[
        counter_clockwise(a),
        counter_clockwise(b),
        counter_clockwise(band),
    ])
    .unwrap()
}

#[test]
fn lobes_meeting_in_one_cell_stay_manifold_and_keep_their_hole() {
    let region = lobes();
    assert!(region.contains([0.0, 0.0]) && region.contains([2.0, 2.0]));
    assert!(!region.contains([2.0, 0.0]) && !region.contains([0.0, 2.0]));
    assert!(!region.contains([11.0, -9.0]));
    let spec = spec(2.0, 12.0, 12.0);
    let (solid, creases) = super::inflate_creased(&region, &spec).unwrap();
    let mesh = &solid.mesh;
    assert_sound("lobes", mesh);
    check::smooth_inflated(&solid, &region, &spec).unwrap();
    // The pinch cell has a vertex for each piece of its surface, at
    // different places.
    let pinched: Vec<[f64; 3]> = (0..mesh.positions.len())
        .filter(|v| creases[*v] == super::nets::Crease::Pinch)
        .map(|v| mesh.positions[v])
        .collect();
    assert!(pinched.len() >= 2, "{pinched:?}");
    assert!(pinched
        .iter()
        .all(|p| (0.0..=2.0).contains(&p[0]) && (0.0..=2.0).contains(&p[1])));
    let distinct: std::collections::HashSet<_> =
        pinched.iter().map(|p| p.map(f64::to_bits)).collect();
    assert_eq!(distinct.len(), pinched.len());
    assert_eq!(cover(mesh, [11.0, -9.0]), 0, "the hole stays open");
    assert_eq!(cover(mesh, [-9.3, -8.7]), 2);
    assert_eq!(cover(mesh, [11.3, 10.7]), 2);
}

#[test]
fn a_cap_holds_every_vertex_and_an_uneven_cap_keeps_the_mirror() {
    let ellipse: Vec<[f64; 2]> = circle([0.0, 0.0], 1.0, 128)
        .iter()
        .map(|p| [50.0 * p[0], 40.0 * p[1]])
        .collect();
    let region = Region::new(&[ellipse]).unwrap();
    let cap = |p: [f64; 2]| [22.0 + 0.15 * p[0] + 0.002 * p[1] * p[1], 30.0 - 0.1 * p[0]];
    let spec = Inflation {
        axis: Some(0.0),
        base: Some(30.0),
        cap: Some(&cap),
        ..spec(3.0, 40.0, 38.0)
    };
    let solid = inflate(&region, &spec).unwrap();
    let mesh = &solid.mesh;
    assert_sound("capped", mesh);
    check::mirror_exact(mesh, 0.0).unwrap();
    check::within_cap(mesh, &cap).unwrap();
    let top = mesh.positions.iter().map(|p| p[2]).fold(0.0, f64::max);
    assert!(top < 30.0, "the cap holds the front down: {top}");
    // Without the cap, the field reaches its full depth.
    let free = inflate(&region, &Inflation { cap: None, ..spec }).unwrap();
    let top = free.mesh.positions.iter().map(|p| p[2]).fold(0.0, f64::max);
    assert!(top > 39.0, "{top}");
}

#[test]
fn a_lopsided_region_inflates_without_an_axis() {
    // An egg, wider at the bottom, cut flat near it.
    let egg: Vec<[f64; 2]> = circle([0.0, 0.0], 1.0, 128)
        .iter()
        .map(|p| {
            let k = 1.0 + 0.25 * p[1];
            [40.0 * k * p[0] + 7.0, 55.0 * p[1]]
        })
        .collect();
    let region = Region::new(&[egg]).unwrap();
    let spec = Inflation {
        base: Some(50.0),
        ..spec(2.5, 30.0, 27.0)
    };
    let solid = inflate(&region, &spec).unwrap();
    assert_sound("egg", &solid.mesh);
    check::smooth_inflated(&solid, &region, &spec).unwrap();
    assert_eq!(euler(&solid.mesh), 2);
}

#[test]
fn an_axis_left_of_zero_mirrors_exactly() {
    let region = Region::new(&[circle([-80.0, 10.0], 30.0, 96)]).unwrap();
    let spec = Inflation {
        axis: Some(-80.0),
        base: Some(30.0),
        ..spec(2.0, 25.0, 25.0)
    };
    let solid = inflate(&region, &spec).unwrap();
    assert_sound("left disc", &solid.mesh);
    check::mirror_exact(&solid.mesh, -80.0).unwrap();
    check::smooth_inflated(&solid, &region, &spec).unwrap();
}

#[test]
fn inflation_rejects_inputs_outside_its_domain() {
    let (region, disc) = disc();
    let error = |change: &dyn Fn(&mut Inflation)| {
        let mut spec = disc;
        change(&mut spec);
        inflate(&region, &spec).err()
    };
    let parameter = |parameter| Some(MeshError::OutOfRange { parameter });
    assert_eq!(error(&|s| s.cell = 0.0), parameter("cell"));
    assert_eq!(error(&|s| s.cell = 1e-4), parameter("cell"));
    assert_eq!(error(&|s| s.front = -1.0), parameter("front"));
    assert_eq!(error(&|s| s.back = f64::NAN), Some(MeshError::NonFinite));
    assert_eq!(error(&|s| s.base = Some(-70.0)), Some(MeshError::ZeroArea));
    let flat = |_: [f64; 2]| [0.0, 1.0];
    let mut spec = disc;
    spec.cap = Some(&flat);
    assert_eq!(inflate(&region, &spec).err(), parameter("cap"));
    assert_eq!(
        Region::new(&[vec![[0.0, 0.0], [1.0, 0.0]]]).err(),
        Some(MeshError::TooFewPoints { needed: 3 })
    );
    assert_eq!(
        Region::new(&[vec![[0.0, 0.0], [1.0, f64::NAN], [0.0, 1.0]]]).err(),
        Some(MeshError::NonFinite)
    );
    // A region too small for its grid has no inside node.
    let speck = Region::new(&[circle([0.5, 0.5], 0.1, 8)]).unwrap();
    assert_eq!(
        inflate(&speck, &spec_free(1.0)).err(),
        Some(MeshError::ZeroArea)
    );
}

fn spec_free(cell: f64) -> Inflation<'static> {
    spec(cell, 1.0, 1.0)
}

/// Every check, each failure named, over every pinned body, held down by
/// the stand-in cap; and how many triangles each has at a pinch or notch
/// crease, which the smoothness check leaves out.
#[test]
fn the_wild_corpus_and_probe_bodies_are_sound() {
    let mut failures = Vec::new();
    for (label, layout) in meshes::layouts() {
        let meshes::Body { region, spec, cap } = meshes::body_parts(&layout);
        let at = |p: [f64; 2]| cap.at(p);
        let spec = Inflation {
            cap: Some(&at),
            ..spec
        };
        let (solid, creases) = match super::inflate_creased(&region, &spec) {
            Ok(built) => built,
            Err(e) => {
                failures.push(format!("{label}: {e}"));
                continue;
            }
        };
        let mesh = &solid.mesh;
        assert_eq!(solid, meshes::body(&layout).unwrap(), "{label}: the pinned recipe");
        let axis = spec.axis.expect("bodies are symmetric");
        for (what, result) in [
            ("watertight", check::watertight(mesh)),
            ("outward", check::outward(mesh)),
            ("well shaped", check::well_shaped(mesh)),
            ("mirror-exact", check::mirror_exact(mesh, axis)),
            ("within its cap", check::within_cap(mesh, &at)),
            (
                "smooth",
                check::smooth_inflated(&solid, &region, &spec).map(|_| ()),
            ),
        ] {
            if let Err(e) = result {
                failures.push(format!("{label} is not {what}: {e}"));
            }
        }
        let touching = |kind: super::nets::Crease| {
            mesh.triangles
                .iter()
                .filter(|t| t.iter().any(|v| creases[*v as usize] == kind))
                .count()
        };
        eprintln!(
            "{label}\ttriangles {}\tpinch-crease triangles {}\tnotch-crease triangles {}\tthin-crease triangles {}",
            mesh.triangles.len(),
            touching(super::nets::Crease::Pinch),
            touching(super::nets::Crease::Notch),
            touching(super::nets::Crease::Thin)
        );
        eprintln!("{label}\tsharp-crease triangles {}", touching(super::nets::Crease::Sharp));
        let flagged = mesh
            .triangles
            .iter()
            .filter(|t| t.iter().any(|v| solid.rough[*v as usize]))
            .count();
        eprintln!("{label}\tflagged share {:.4}", flagged as f64 / mesh.triangles.len() as f64);
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Every check over every pinned limb tube and its mirrored pair.
#[test]
fn the_wild_corpus_and_probe_limb_tubes_are_sound() {
    let mut failures = Vec::new();
    let mut count = 0;
    for (label, layout) in meshes::layouts() {
        for (pair, tubes) in meshes::tubes(&layout) {
            let [right, left] = match tubes {
                Ok(tubes) => tubes,
                Err(e) => {
                    failures.push(format!("{label}/{pair}: {e}"));
                    continue;
                }
            };
            count += 1;
            for (side, solid) in [("R", &right), ("L", &left)] {
                for (what, result) in [
                    ("watertight", check::watertight(&solid.mesh)),
                    ("outward", check::outward(&solid.mesh)),
                    ("well shaped", check::well_shaped(&solid.mesh)),
                    ("smooth", check::smooth_tube(solid)),
                ] {
                    if let Err(e) = result {
                        failures.push(format!("{label}/{pair}.{side} is not {what}: {e}"));
                    }
                }
            }
            if let Err(e) = check::mirror_pair_exact(&right.mesh, &left.mesh, layout.axis_x()) {
                failures.push(format!("{label}/{pair} is not a mirrored pair: {e}"));
            }
        }
    }
    assert!(count > 20, "only {count} layered pairs");
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn the_wild_meshes_match_their_pins() {
    let lines = meshes::pin_lines();
    assert_eq!(
        lines,
        meshes::committed(),
        "rewrite with cargo run -p cortexkit-avatar-3d --example wild_pins -- --write"
    );
}

#[test]
fn a_spine_tube_is_closed_and_smooth_and_its_mirror_exact() {
    let spine: Vec<[f64; 2]> = (0..15)
        .map(|i| {
            let t = f64::from(i) / 14.0;
            [130.0 + 40.0 * t, 100.0 + 30.0 * t * t]
        })
        .collect();
    let widths: Vec<f64> = (0..15).map(|i| 9.0 - 0.4 * f64::from(i)).collect();
    let tube = spine_tube(&SpineTube {
        spine: &spine,
        half_widths: &widths,
        thickness: 0.62,
        segments: 16,
    })
    .unwrap();
    assert_sound("tube", &tube.mesh);
    check::smooth_tube(&tube).unwrap();
    assert_eq!(euler(&tube.mesh), 2);
    let [right, left] = super::super::mirror_pair(&tube.mesh, 120.0).unwrap();
    check::mirror_pair_exact(&right, &left, 120.0).unwrap();
    assert_sound("mirrored tube", &left);
    let solid = Solid {
        mesh: left,
        rough: tube.rough.clone(),
    };
    check::smooth_tube(&solid).unwrap();
    // The tip reaches one last half-width past the spine's end.
    let reach = tube
        .mesh
        .positions
        .iter()
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(reach > 170.0 && reach < 170.0 + 9.0, "{reach}");
}

#[test]
fn spine_tubes_reject_inputs_outside_their_domain() {
    let spine = [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]];
    let widths = [0.2, 0.2, 0.1];
    let tube = |spine: &[[f64; 2]], widths: &[f64], segments| {
        spine_tube(&SpineTube {
            spine,
            half_widths: widths,
            thickness: 0.8,
            segments,
        })
        .err()
    };
    assert_eq!(tube(&spine, &widths, 16), None);
    assert_eq!(
        tube(&spine, &widths, 6),
        Some(MeshError::OutOfRange {
            parameter: "segments"
        })
    );
    assert_eq!(
        tube(&spine[..1], &widths[..1], 16),
        Some(MeshError::TooFewPoints { needed: 2 })
    );
    assert_eq!(
        tube(&[[0.0, 0.0], [0.0, 0.0], [1.0, 0.0]], &widths, 16),
        Some(MeshError::RepeatedPoint { index: 1 })
    );
    assert_eq!(
        tube(&[[0.0, 0.0], [1.0, 0.0], [0.0, 0.1]], &widths, 16),
        Some(MeshError::PathTooSharp { index: 1 })
    );
    // Too wide for its bend: the inner side folds back.
    assert!(matches!(
        tube(&[[0.0, 0.0], [1.0, 0.0], [1.5, 0.8]], &[2.0, 2.0, 2.0], 16),
        Some(MeshError::PathTooSharp { .. })
    ));
    assert_eq!(
        tube(&spine, &[0.2, 0.0, 0.1], 16),
        Some(MeshError::OutOfRange {
            parameter: "half_widths"
        })
    );
}

#[test]
#[ignore]
fn debug_settling() {
    for (label, layout) in meshes::layouts().into_iter().take(3) {
        let region = meshes::body_region(&layout);
        let spec = meshes::body_parts(&layout).spec;
        let field = super::field::Field::new(&region, spec.cell, spec.axis, spec.base).unwrap();
        let shape = super::Shape { field, front: spec.front, back: spec.back, axis: spec.axis, cap: None };
        let half = super::nets::surface_nets(&shape, spec.base).unwrap();
        let mut stats = [[0usize; 4]; 2];
        for (v, p) in half.positions.iter().enumerate() {
            if half.normals[v] == [0.0, 1.0, 0.0] { continue; }
            let (g, grad) = shape.surface(*p).unwrap();
            let dist = g.abs() / super::super::dot3(grad, grad).sqrt();
            let side = usize::from(p[2] < 0.0);
            stats[side][0] += 1;
            if dist > 0.01 { stats[side][1] += 1; }
            if dist > 0.3 { stats[side][2] += 1; }
            if dist > 1.0 { stats[side][3] += 1; }
        }
        eprintln!("{label}: front [all, >0.01, >0.3, >1] {:?} back {:?}", stats[0], stats[1]);
    }
}

#[test]
#[ignore]
fn debug_faces() {
    use super::super::{cross3, dot3, sub3, unit3};
    let want = std::env::var("DEBUG_LABEL").unwrap_or_default();
    for (label, layout) in meshes::layouts().into_iter().filter(|(l, _)| l.ends_with(&want)).take(1) {
        let region = meshes::body_region(&layout);
        let spec = meshes::body_parts(&layout).spec;
        let solid = meshes::body(&layout).unwrap();
        eprintln!("base {:?}", spec.base);
        let mesh = &solid.mesh;
        let mut worst: Vec<(f64, usize)> = Vec::new();
        let mut hist = [[0usize; 4]; 2];
        for (t, c) in mesh.triangles.iter().enumerate() {
            let [a, b, d] = c.map(|i| mesh.positions[i as usize]);
            if c.iter().any(|v| mesh.positions[*v as usize][1] == spec.base.unwrap()) { continue; }
            let f = unit3(cross3(sub3(b, a), sub3(d, a)));
            let m = unit3(c.iter().fold([0.0; 3], |s, v| super::super::add3(s, mesh.normals[*v as usize])));
            let cos = dot3(f, m);
            let side = usize::from(a[2] + b[2] + d[2] < 0.0);
            let bucket = if cos > 0.985 { 0 } else if cos > 0.94 { 1 } else if cos > 0.9 { 2 } else { 3 };
            hist[side][bucket] += 1;
            worst.push((cos, t));
        }
        worst.sort_by(|a, b| a.0.total_cmp(&b.0));
        eprintln!("{label}: cos histogram (>10deg..) front {:?} back {:?}", hist[0], hist[1]);
        for &(cos, t) in worst.iter().take(4) {
            let c = mesh.triangles[t];
            let [a, b, d] = c.map(|i| mesh.positions[i as usize]);
            let f = unit3(cross3(sub3(b, a), sub3(d, a)));
            eprintln!("tri {t} cos {cos:.3} face {:?}", f.map(|v| (v * 1000.0).round() / 1000.0));
            for v in c {
                let p = mesh.positions[v as usize];
                let n = mesh.normals[v as usize];
                let field = super::field::Field::new(&region, spec.cell, spec.axis, spec.base).unwrap();
                let shape = super::Shape { field, front: spec.front, back: spec.back, axis: spec.axis, cap: None };
                let (g, grad) = shape.surface(p).unwrap();
                let a = unit3(grad);
                eprintln!("   v{v} p {:?} n {:?} analytic {:?} G {:.2e} rough {}", p.map(|x| (x * 1000.0).round() / 1000.0), n.map(|x| (x * 1000.0).round() / 1000.0), a.map(|x| (x * 1000.0).round() / 1000.0), g, solid.rough[v as usize]);
            }
        }
    }
}

#[test]
#[ignore]
fn debug_field() {
    let want = std::env::var("DEBUG_LABEL").unwrap_or_default();
    let at: Vec<f64> = std::env::var("DEBUG_AT").unwrap_or_default().split(',').filter_map(|s| s.parse().ok()).collect();
    for (label, layout) in meshes::layouts().into_iter().filter(|(l, _)| l.ends_with(&want)).take(1) {
        let region = meshes::body_region(&layout);
        let spec = meshes::body_parts(&layout).spec;
        let field = super::field::Field::new(&region, spec.cell, spec.axis, spec.base).unwrap();
        eprintln!("{label} base {:?} front {} cell {}", spec.base, spec.front, spec.cell);
        let (i0, _) = field.xs.locate(at[0]);
        let (j0, _) = field.ys.locate(at[1]);
        for j in j0 - 4..=j0 + 4 {
            let row: Vec<String> = (i0 - 4..=i0 + 4).map(|i| {
                let inside = region.contains([field.xs.at(i), field.ys.at(j)]);
                format!("{}{:+.3}", if inside { "*" } else { " " }, field.node(i, j))
            }).collect();
            eprintln!("y {:7.2}: {}", field.ys.at(j), row.join(" "));
        }
        eprintln!("x: {:?}", (i0 - 4..=i0 + 4).map(|i| field.xs.at(i)).collect::<Vec<_>>());
        let near: Vec<[f64; 2]> = region.rings()[0].iter().copied().filter(|p| (p[0] - at[0]).abs() < 20.0 && (p[1] - at[1]).abs() < 20.0).collect();
        eprintln!("outline near: {near:?}");
    }
}

#[test]
#[ignore]
fn debug_counts() {
    use super::super::{add3, cross3, dot3, sub3, unit3};
    let mut total = [0usize; 4];
    let mut bodies = 0;
    for (label, layout) in meshes::layouts() {
        let region = meshes::body_region(&layout);
        let spec = meshes::body_parts(&layout).spec;
        let solid = meshes::body(&layout).unwrap();
        let mesh = &solid.mesh;
        let base = spec.base.unwrap();
        let mut n20 = 0;
        let mut tris = 0;
        for c in &mesh.triangles {
            if c.iter().any(|v| mesh.positions[*v as usize][1] == base || solid.rough[*v as usize]) { continue; }
            let [a, b, d] = c.map(|i| mesh.positions[i as usize]);
            let f = unit3(cross3(sub3(b, a), sub3(d, a)));
            let m = unit3(c.iter().fold([0.0; 3], |s, v| add3(s, mesh.normals[*v as usize])));
            tris += 1;
            if dot3(f, m) < 0.9396926207859084 { n20 += 1; }
        }
        let interior = check::smooth_inflated(&solid, &region, &spec);
        let bad30 = interior.as_ref().err().map(|e| e.contains("interior")).unwrap_or(false);
        total[0] += n20; total[1] += tris; total[2] += usize::from(bad30); 
        if n20 > 0 { bodies += 1; }
        eprintln!("{label}: triangles {} over20 {n20} interior30 {bad30} pinch {}", mesh.triangles.len(), solid.rough.iter().filter(|r| **r).count());
    }
    eprintln!("TOTAL over20 {} of {} in {bodies} bodies; interior30 bodies {}", total[0], total[1], total[2]);
}

#[test]
#[ignore]
fn debug_cap() {
    let want = std::env::var("DEBUG_LABEL").unwrap_or_default();
    let at: Vec<f64> = std::env::var("DEBUG_AT").unwrap_or_default().split(',').filter_map(|s| s.parse().ok()).collect();
    for (label, layout) in meshes::layouts().into_iter().filter(|(l, _)| l.ends_with(&want)).take(1) {
        let region = meshes::body_region(&layout);
        let spec = meshes::body_parts(&layout).spec;
        let cap = meshes::body_parts(&layout).cap;
        let field = super::field::Field::new(&region, spec.cell, spec.axis, spec.base).unwrap();
        for dy in [-4.0, -2.0, 0.0, 2.0, 4.0] {
            let row: Vec<String> = [-4.0, -2.0, 0.0, 2.0, 4.0].iter().map(|dx| {
                let p = [at[0] + dx, at[1] + dy];
                let (h, _) = field.sample(p[0], p[1]);
                format!("{}cap {:5.2} field {:5.2} d {:5.2}", if region.contains(p) {"*"} else {" "}, cap.at(p)[0], spec.front * h.max(0.0).sqrt(), region.distance_to_outline(p))
            }).collect();
            eprintln!("{label} y {:6.1}: {}", at[1] + dy, row.join(" | "));
        }
    }
}

#[test]
#[ignore]
fn debug_triangles() {
    let want = std::env::var("DEBUG_LABEL").unwrap_or_default();
    let ids: Vec<usize> = std::env::var("DEBUG_TRIS").unwrap_or_default().split(',').filter_map(|s| s.parse().ok()).collect();
    for (label, layout) in meshes::layouts().into_iter().filter(|(l, _)| l.ends_with(&want)).take(1) {
        let solid = meshes::body(&layout).unwrap();
        let mesh = &solid.mesh;
        let spec = meshes::body_parts(&layout).spec;
        let region = meshes::body_region(&layout);
        for t in &ids {
            let c = mesh.triangles[*t];
            eprintln!("{label} tri {t}");
            for v in c {
                let p = mesh.positions[v as usize];
                eprintln!("   v{v} p {:?} n {:?} dist {:.2} base-gap {:.2}", p.map(|x| (x * 1000.0).round() / 1000.0), mesh.normals[v as usize].map(|x| (x * 1000.0).round() / 1000.0), region.distance_to_outline([p[0], p[1]]), spec.base.unwrap() - p[1]);
            }
        }
    }
}

#[test]
#[ignore]
fn debug_classify() {
    use super::super::{add3, cross3, dot3, sub3, unit3};
    let mut tally = std::collections::BTreeMap::new();
    for (label, layout) in meshes::layouts() {
        let meshes::Body { region, spec, cap: _ } = meshes::body_parts(&layout);
        let solid = meshes::body(&layout).unwrap();
        let field = super::field::Field::new(&region, spec.cell, spec.axis, spec.base).unwrap();
        let (nx, ny) = (field.xs.n, field.ys.n);
        let morph = |set: &[bool], all: bool, r: isize| -> Vec<bool> {
            (0..nx * ny).map(|n| {
                let (i, j) = ((n % nx) as isize, (n / nx) as isize);
                let mut near = (-r..=r).flat_map(|dj| (-r..=r).map(move |di| (di, dj)));
                let at = |(di, dj): (isize, isize)| set[field.ys.real(j + dj) * nx + field.xs.real(i + di)];
                if all { near.all(at) } else { near.any(at) }
            }).collect()
        };
        let inside = field.inside.clone();
        let opened = morph(&morph(&inside, true, 1), false, 1);
        let thin: Vec<bool> = inside.iter().zip(&opened).map(|(a, b)| *a && !b).collect();
        let closed2 = morph(&morph(&inside, false, 2), true, 2);
        let notch2: Vec<bool> = inside.iter().zip(&closed2).map(|(a, b)| !*a && *b).collect();
        let mesh = &solid.mesh;
        let base = spec.base.unwrap();
        for c in &mesh.triangles {
            if c.iter().any(|v| mesh.positions[*v as usize][1] == base || solid.rough[*v as usize]) { continue; }
            let [a, b, d] = c.map(|i| mesh.positions[i as usize]);
            let f = unit3(cross3(sub3(b, a), sub3(d, a)));
            let m = unit3(c.iter().fold([0.0; 3], |s, v| add3(s, mesh.normals[*v as usize])));
            if dot3(f, m) >= 0.9396926207859084 { continue; }
            let centre = [(a[0] + b[0] + d[0]) / 3.0, (a[1] + b[1] + d[1]) / 3.0];
            let (i, _) = field.xs.locate(centre[0]);
            let (j, _) = field.ys.locate(centre[1]);
            let mut kinds = [false; 2];
            for dj in -1..=2 { for di in -1..=2 {
                let n = field.ys.real(j + dj) * nx + field.xs.real(i + di);
                kinds[0] |= thin[n]; kinds[1] |= notch2[n];
            }}
            let key = match kinds { [true, false] => "thin", [false, true] => "notch2", [true, true] => "both", _ => "other" };
            *tally.entry(key).or_insert(0) += 1;
            if key == "other" { eprintln!("{label} other at {centre:?} z {:.2}", a[2]); }
        }
    }
    eprintln!("TALLY {tally:?}");
}

#[test]
#[ignore]
fn debug_nonfinite() {
    let want = std::env::var("DEBUG_LABEL").unwrap_or_default();
    for (label, layout) in meshes::layouts().into_iter().filter(|(l, _)| l.ends_with(&want)).take(1) {
        let meshes::Body { region, spec, cap } = meshes::body_parts(&layout);
        eprintln!("{label} spec {spec:?} thickness {}", cap.thickness());
        eprintln!("free: {:?}", inflate(&region, &spec).err());
        let mut bad = 0;
        for j in 0..100 { for i in 0..100 {
            let p = [i as f64 * 2.4, j as f64 * 2.4];
            let c = cap.at(p);
            if !c[0].is_finite() { bad += 1; if bad < 5 { eprintln!("cap NaN at {p:?}"); } }
        }}
        eprintln!("bad cap samples {bad}");
    }
}

#[test]
#[ignore]
fn debug_nan_half() {
    let want = std::env::var("DEBUG_LABEL").unwrap_or_default();
    for (label, layout) in meshes::layouts().into_iter().filter(|(l, _)| l.ends_with(&want)).take(1) {
        let meshes::Body { region, spec, cap } = meshes::body_parts(&layout);
        let at = |p: [f64; 2]| cap.at(p);
        let field = super::field::Field::new(&region, spec.cell, spec.axis, spec.base).unwrap();
        let shape = super::Shape { field, front: spec.front, back: spec.back, axis: spec.axis, cap: Some(&at) };
        let half = super::nets::surface_nets(&shape, spec.base).unwrap();
        for (v, p) in half.positions.iter().enumerate() {
            let n = half.normals[v];
            if p.iter().chain(&n).any(|x| !x.is_finite()) {
                eprintln!("{label} v{v} p {p:?} n {n:?} crease {:?} axis {}", half.crease[v], half.on_axis[v]);
            }
        }
        for (t, c) in half.triangles.iter().enumerate() {
            let f = super::super::face_cross(&half.positions, *c);
            let area = 0.5 * super::super::dot3(f, f).sqrt();
            if !(area > 1e-6) {
                eprintln!("{label} tri {t} area {area:e}");
                for v in c { eprintln!("   v{v} {:?} crease {:?} axis {}", half.positions[*v as usize], half.crease[*v as usize], half.on_axis[*v as usize]); }
            }
        }
        eprintln!("{label} checked {}", half.positions.len());
    }
}

/// Temporary review aid: flat-shaded front and side views of a body as PNG.
#[test]
#[ignore]
fn debug_render() {
    let want = std::env::var("DEBUG_LABEL").unwrap_or_default();
    let out = std::env::var("DEBUG_OUT").unwrap();
    for (label, layout) in meshes::layouts().into_iter().filter(|(l, _)| l.ends_with(&want)).take(1) {
        let solid = meshes::body(&layout).unwrap();
        let mesh = &solid.mesh;
        let scale = 3.0;
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &mesh.positions { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } }
        let pad = 10.0;
        let fw = ((hi[0] - lo[0]) * scale + 2.0 * pad) as usize;
        let sw = ((hi[2] - lo[2]) * scale + 2.0 * pad) as usize;
        let ht = ((hi[1] - lo[1]) * scale + 2.0 * pad) as usize;
        let w = fw + sw;
        let mut img = vec![[255u8; 3]; w * ht];
        let mut depth = vec![f64::NEG_INFINITY; w * ht];
        // view 0: front (u = x, toward +z); view 1: side from +x (u = -z so front faces right... use u = z)
        for view in 0..2 {
            let (ox, eye) = if view == 0 { (0usize, [0.0, 0.0, 1.0]) } else { (fw, [1.0, 0.0, 0.0]) };
            let light = super::super::unit3([eye[0] + 0.4, -0.5, eye[2] + 0.3]);
            for t in &mesh.triangles {
                let ps = t.map(|v| mesh.positions[v as usize]);
                let f = super::super::unit3(super::super::face_cross(&mesh.positions, *t));
                if super::super::dot3(f, eye) <= 0.0 { continue; }
                let shade = 0.25 + 0.75 * super::super::dot3(f, light).max(0.0);
                let proj = |p: [f64; 3]| -> (f64, f64, f64) {
                    if view == 0 { ((p[0] - lo[0]) * scale + pad, (p[1] - lo[1]) * scale + pad, p[2]) }
                    else { ((p[2] - lo[2]) * scale + pad, (p[1] - lo[1]) * scale + pad, p[0]) }
                };
                let q = ps.map(proj);
                let (minx, maxx) = (q.iter().map(|a| a.0).fold(f64::INFINITY, f64::min).floor() as isize, q.iter().map(|a| a.0).fold(f64::NEG_INFINITY, f64::max).ceil() as isize);
                let (miny, maxy) = (q.iter().map(|a| a.1).fold(f64::INFINITY, f64::min).floor() as isize, q.iter().map(|a| a.1).fold(f64::NEG_INFINITY, f64::max).ceil() as isize);
                let area = (q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[2].0 - q[0].0) * (q[1].1 - q[0].1);
                if area.abs() < 1e-12 { continue; }
                for py in miny.max(0)..=maxy.min(ht as isize - 1) {
                    for px in minx.max(0)..=maxx.min(if view == 0 { fw } else { sw } as isize - 1) {
                        let (x, y) = (px as f64 + 0.5, py as f64 + 0.5);
                        let w0 = ((q[1].0 - x) * (q[2].1 - y) - (q[2].0 - x) * (q[1].1 - y)) / area;
                        let w1 = ((q[2].0 - x) * (q[0].1 - y) - (q[0].0 - x) * (q[2].1 - y)) / area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 { continue; }
                        let d = w0 * q[0].2 + w1 * q[1].2 + w2 * q[2].2;
                        let n = py as usize * w + ox + px as usize;
                        if d > depth[n] {
                            depth[n] = d;
                            let c = (shade * 230.0) as u8;
                            img[n] = [c, (c as f64 * 0.85) as u8, (c as f64 * 0.7) as u8];
                        }
                    }
                }
            }
        }
        // PNG, stored deflate blocks.
        fn crc(data: &[u8]) -> u32 {
            let mut c = 0xffff_ffffu32;
            for b in data { c ^= u32::from(*b); for _ in 0..8 { c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 }; } }
            !c
        }
        let mut raw = Vec::new();
        for y in 0..ht { raw.push(0u8); for x in 0..w { raw.extend_from_slice(&img[y * w + x]); } }
        let mut z = vec![0x78, 0x01];
        for (k, chunk) in raw.chunks(65535).enumerate() {
            let last = (k + 1) * 65535 >= raw.len();
            z.push(u8::from(last));
            let len = chunk.len() as u16;
            z.extend_from_slice(&len.to_le_bytes());
            z.extend_from_slice(&(!len).to_le_bytes());
            z.extend_from_slice(chunk);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for x in &raw { a = (a + u32::from(*x)) % 65521; b = (b + a) % 65521; }
        z.extend_from_slice(&((b << 16) | a).to_be_bytes());
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        let mut chunk = |kind: &[u8], data: &[u8]| {
            png.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let mut body = kind.to_vec();
            body.extend_from_slice(data);
            png.extend_from_slice(&body);
            png.extend_from_slice(&crc(&body).to_be_bytes());
        };
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&(w as u32).to_be_bytes());
        ihdr.extend_from_slice(&(ht as u32).to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        chunk(b"IHDR", &ihdr);
        chunk(b"IDAT", &z);
        chunk(b"IEND", &[]);
        std::fs::create_dir_all(std::path::Path::new(&out).parent().unwrap()).unwrap();
        std::fs::write(&out, png).unwrap();
        eprintln!("{label} rendered {w}x{ht} to {out}");
    }
}
