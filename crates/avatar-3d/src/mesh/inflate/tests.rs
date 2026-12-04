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
        scale: None,
        levels: None,
        swell: None,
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
    assert!(
        (top - 48.0).abs() < 0.5 && (bottom + 45.0).abs() < 0.5,
        "{top} {bottom}"
    );
}

#[test]
fn a_scale_of_one_changes_nothing_and_a_smooth_scale_keeps_the_disc_sound() {
    let (region, spec) = disc();
    let plain = inflate(&region, &spec).unwrap();
    let one = |_: &dyn Fn([f64; 2]) -> f64| -> Box<dyn Fn([f64; 2]) -> f64> { Box::new(|_| 1.0) };
    let scaled_by_one = inflate(
        &region,
        &Inflation {
            scale: Some(&one),
            ..spec
        },
    )
    .unwrap();
    assert_eq!(scaled_by_one.mesh, plain.mesh);
    // Half as deep toward the right, smoothly: the solid stays sound, smooth
    // and mirror-exact, and its depth follows the scale.
    let lean = |_: &dyn Fn([f64; 2]) -> f64| -> Box<dyn Fn([f64; 2]) -> f64> {
        Box::new(|p: [f64; 2]| {
            let u = (p[0].abs() / 60.0).clamp(0.0, 1.0);
            1.0 - 0.5 * u * u * (3.0 - 2.0 * u)
        })
    };
    let solid = inflate(
        &region,
        &Inflation {
            scale: Some(&lean),
            ..spec
        },
    )
    .unwrap();
    assert_sound("scaled disc", &solid.mesh);
    check::mirror_exact(&solid.mesh, 0.0).unwrap();
    check::smooth_inflated(&solid, &region, &spec).unwrap();
    let top = solid
        .mesh
        .positions
        .iter()
        .map(|p| p[2])
        .fold(0.0, f64::max);
    assert!((top - 48.0).abs() < 0.5, "{top}");
    // Toward the rim, where the scale is about a half, the solid is about
    // half as deep as unscaled.
    let near_rim = |m: &Mesh| {
        m.positions
            .iter()
            .filter(|p| (p[0] - 50.0).abs() < 2.0 && p[1].abs() < 2.0)
            .map(|p| p[2])
            .fold(0.0, f64::max)
    };
    let ratio = near_rim(&solid.mesh) / near_rim(&plain.mesh);
    assert!((0.45..0.65).contains(&ratio), "{ratio}");
}

/// A disc swelled by 0.4 and inflated 80 deep in front and 75 behind is as
/// deep at the middle as that, and near the rim about as deep as the plain
/// disc inflated 48 and 45 deep, six tenths of it: the swell keeps the rim
/// and deepens the middle, and the solid stays sound, smooth and
/// mirror-exact.
#[test]
fn a_swell_keeps_the_rim_and_deepens_the_middle() {
    let (region, spec) = disc();
    let plain = inflate(&region, &spec).unwrap();
    let swelled_spec = Inflation {
        front: 80.0,
        back: 75.0,
        swell: Some(0.4),
        ..spec
    };
    let solid = inflate(&region, &swelled_spec).unwrap();
    assert_sound("swelled disc", &solid.mesh);
    check::mirror_exact(&solid.mesh, 0.0).unwrap();
    check::smooth_inflated(&solid, &region, &swelled_spec).unwrap();
    let top = solid
        .mesh
        .positions
        .iter()
        .map(|p| p[2])
        .fold(0.0, f64::max);
    let bottom = solid
        .mesh
        .positions
        .iter()
        .map(|p| p[2])
        .fold(0.0, f64::min);
    assert!(
        (top - 80.0).abs() < 1.0 && (bottom + 75.0).abs() < 1.0,
        "{top} {bottom}"
    );
    // The front's depth over the plain disc's is 1 + (2/3)·h/h_max: barely
    // above 1 three units inside the rim, where the field is low, and
    // clearly above it halfway out, on the way to 5/3 at the middle.
    let front_at = |m: &Mesh, x: f64| {
        m.positions
            .iter()
            .filter(|p| (p[0] - x).abs() < 2.0 && p[1].abs() < 2.0)
            .map(|p| p[2])
            .fold(0.0, f64::max)
    };
    let rim = front_at(&solid.mesh, 57.0) / front_at(&plain.mesh, 57.0);
    assert!((1.0..1.15).contains(&rim), "{rim}");
    let halfway = front_at(&solid.mesh, 45.0) / front_at(&plain.mesh, 45.0);
    assert!((1.15..1.5).contains(&halfway), "{halfway}");
}

#[test]
fn a_lower_first_level_keeps_a_strip_too_shallow_for_the_usual_levels() {
    // A strip 4 wide and 60 long, 1 deep: shallower than half a 3-unit
    // cell, so the usual levels mesh nothing of it, while levels a tenth of
    // a cell from z = 0 keep it.
    let ring = vec![[-30.0, -2.0], [30.0, -2.0], [30.0, 2.0], [-30.0, 2.0]];
    let region = Region::new(&[ring]).unwrap();
    let thin = Inflation {
        axis: Some(0.0),
        ..spec(3.0, 1.0, 1.0)
    };
    assert!(inflate(&region, &thin).is_err_or_empty());
    let kept = inflate(
        &region,
        &Inflation {
            levels: Some(0.1),
            ..thin
        },
    )
    .unwrap();
    assert_sound("thin strip", &kept.mesh);
    check::mirror_exact(&kept.mesh, 0.0).unwrap();
    let reach = kept.mesh.positions.iter().map(|p| p[0]).fold(0.0, f64::max);
    assert!(reach > 25.0, "the strip reaches only {reach}");
}

/// Whether an inflation failed or made no triangles.
trait ErrOrEmpty {
    fn is_err_or_empty(&self) -> bool;
}

impl ErrOrEmpty for Result<Solid, MeshError> {
    fn is_err_or_empty(&self) -> bool {
        self.as_ref().map_or(true, |s| s.mesh.triangles.is_empty())
    }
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
        assert!(
            n == [0.0, 1.0, 0.0] || n[1] == 0.0,
            "vertex {v} normal {n:?}"
        );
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
    assert_eq!(error(&|s| s.swell = Some(1.0)), parameter("swell"));
    assert_eq!(error(&|s| s.swell = Some(-0.1)), parameter("swell"));
    assert_eq!(
        error(&|s| s.swell = Some(f64::NAN)),
        Some(MeshError::NonFinite)
    );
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
/// the stand-in cap. The smoothness check leaves out triangles at a crease:
/// a pinch cell, a notch's closed end, or a sharp turn of the outline. For
/// each body this prints how many there are of each kind and what share of
/// its triangles they make, and at the end the largest share.
#[test]
fn the_wild_corpus_and_probe_bodies_are_sound() {
    use super::nets::Crease;
    let mut failures = Vec::new();
    let mut largest = (0.0, String::new());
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
        assert_eq!(
            solid,
            meshes::body(&layout).unwrap(),
            "{label}: the pinned recipe"
        );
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
        let touching = |kind: Option<Crease>| {
            mesh.triangles
                .iter()
                .filter(|t| {
                    t.iter().any(|v| match kind {
                        Some(kind) => creases[*v as usize] == kind,
                        None => creases[*v as usize] != Crease::None,
                    })
                })
                .count()
        };
        let total = mesh.triangles.len();
        let share = touching(None) as f64 / total as f64;
        eprintln!(
            "{label}\ttriangles {total}\tpinch {}\tnotch {}\tturn {}\tshare {share:.4}",
            touching(Some(Crease::Pinch)),
            touching(Some(Crease::Notch)),
            touching(Some(Crease::Turn)),
        );
        if share > largest.0 {
            largest = (share, label);
        }
    }
    eprintln!("largest crease share {:.4} ({})", largest.0, largest.1);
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
