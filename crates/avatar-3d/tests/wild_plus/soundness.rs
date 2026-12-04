//! Every mesh is sound: watertight, outward and free of degenerate
//! triangles; the body and each mirrored pair are mirror-exact; nothing
//! goes below the floor; and the creature keeps within its triangle budget.

use avatar_3d::mesh::check;
use avatar_3d::wild_plus::{self, Depth};

use crate::support::{area, case, cases, models};

/// The most triangles a Wild++ creature may have at rest.
const TRIANGLE_BUDGET: usize = 12_000;

/// Every part of every case, leaned and in model space, is watertight and
/// edge-manifold once vertices are welded by exact position (each welded
/// edge in exactly two triangles running along it opposite ways), faces
/// out, and has no triangle with less area than a millionth of its box's
/// squared diagonal; and the whole creature keeps within the triangle
/// budget.
#[test]
fn every_part_is_sound() {
    let mut failures = Vec::new();
    let mut worst = (0, String::new());
    for (case, model) in cases().iter().zip(models()) {
        for part in &model.parts {
            let mesh = &part.mesh;
            for (what, result) in [
                ("watertight", check::watertight(mesh)),
                ("outward", check::outward(mesh)),
            ] {
                if let Err(e) = result {
                    failures.push(format!("{} {} {what}: {e}", case.label, part.name));
                }
            }
            let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for p in &mesh.positions {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            let d = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
            let least = 1e-6 * (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
            // A NaN area counts as degenerate too.
            let degenerate = |t: usize| {
                let a = area(mesh, t);
                a.is_nan() || a < least
            };
            if let Some(t) = (0..mesh.triangles.len()).find(|&t| degenerate(t)) {
                failures.push(format!(
                    "{} {} triangle {t} is degenerate",
                    case.label, part.name
                ));
            }
        }
        let triangles = model.triangle_count();
        if triangles > worst.0 {
            worst = (triangles, case.label.clone());
        }
        if triangles > TRIANGLE_BUDGET {
            failures.push(format!("{}: {triangles} triangles", case.label));
        }
    }
    println!("most triangles: {} ({})", worst.0, worst.1);
    assert!(failures.is_empty(), "{failures:#?}");
}

/// In canvas units as built, each body is mirror-exact about the layout's
/// axis, and each part built in a mirrored pair is the exact mirror image
/// of its twin, shape by shape and eye by eye.
#[test]
fn the_body_and_each_pair_are_mirror_exact() {
    let mut failures = Vec::new();
    let mut pairs = 0;
    for case in cases() {
        let layout = case.layout();
        let axis = layout.axis_x();
        let shape =
            wild_plus::shape(&layout, &Depth::new(&case.genome)).expect("every case builds");
        if let Err(e) = check::mirror_exact(&shape.body.solid.mesh, axis) {
            failures.push(format!("{} body: {e}", case.label));
        }
        let parts = layout.parts();
        for (i, a) in shape.parts.iter().enumerate() {
            let Some(b) = shape.parts.get(i + 1) else {
                continue;
            };
            if parts[a.layout].pair != parts[b.layout].pair {
                continue;
            }
            pairs += 1;
            assert_eq!(a.pieces.len(), b.pieces.len(), "{}", case.label);
            for (p, q) in a.pieces.iter().zip(&b.pieces) {
                if let Err(e) = check::mirror_pair_exact(&p.solid.mesh, &q.solid.mesh, axis) {
                    failures.push(format!(
                        "{} parts {} and {}: {e}",
                        case.label, a.layout, b.layout
                    ));
                }
            }
            if let (Some(p), Some(q)) = (&a.eye, &b.eye) {
                if let Err(e) = check::mirror_pair_exact(&p.solid.mesh, &q.solid.mesh, axis) {
                    failures.push(format!(
                        "{} eyes of {} and {}: {e}",
                        case.label, a.layout, b.layout
                    ));
                }
            }
        }
    }
    assert!(pairs > 0);
    assert!(failures.is_empty(), "{failures:#?}");
}

/// No vertex of any part lies below the floor, and the lowest lies on it.
#[test]
fn nothing_goes_below_the_floor() {
    for (case, model) in cases().iter().zip(models()) {
        let low = model
            .parts
            .iter()
            .flat_map(|p| p.mesh.positions.iter())
            .map(|p| p[1])
            .fold(f64::INFINITY, f64::min);
        assert_eq!(low, 0.0, "{}", case.label);
    }
}

/// A creature standing on its feet below its body: each foot is cut flat
/// at the floor, stands on it, and stays sound, and the body stands clear
/// of the floor on them.
#[test]
fn feet_cut_at_the_floor_stay_sound() {
    let (case, model) = case("corpus/wild-port-0031/V1");
    let layout = case.layout();
    let ext = wild_plus::extension(model);
    let mut feet = 0;
    for (i, part) in model.parts.iter().enumerate() {
        let Some(l) = ext.part_of[i] else { continue };
        if layout.parts()[l].kind != "foot" {
            continue;
        }
        feet += 1;
        let low = part
            .mesh
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f64::INFINITY, f64::min);
        assert_eq!(low, 0.0, "{} stands on the floor", part.name);
        // Its flat sole: the triangles lying on the floor face straight down.
        let sole = part
            .mesh
            .triangles
            .iter()
            .filter(|t| t.iter().all(|&v| part.mesh.positions[v as usize][1] == 0.0))
            .count();
        assert!(sole > 0, "{} has a sole", part.name);
        check::watertight(&part.mesh).expect("a cut foot is watertight");
        check::outward(&part.mesh).expect("a cut foot faces out");
    }
    assert_eq!(feet, 2);
    let body_low = model.parts[0]
        .mesh
        .positions
        .iter()
        .map(|p| p[1])
        .fold(f64::INFINITY, f64::min);
    assert!(body_low > 0.0, "the body stands on its feet: {body_low}");
    assert_eq!(model.grounded.len(), 2, "{:?}", model.grounded);
}
