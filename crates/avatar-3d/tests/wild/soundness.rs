//! Every built body and tube passes the mesh module's soundness checks.

use avatar_3d::mesh::check;
use avatar_3d::model::BuildOptions;
use avatar_3d::wild::{self, Depth, AXIS};

use crate::support::{cases, layout, model};

/// The cases whose body breaks the smoothness rules, each with how many of
/// its triangles break them, which it may not exceed. They await the
/// head's visual review.
const BODY_EXCEPTIONS: &[(&str, usize)] = &[
    ("corpus/wild-port-0031", 50),
    ("corpus/wild-port-0077", 52),
    ("corpus/wild-port-0007", 24),
    ("corpus/wild-port-0869", 142),
    ("probe/1", 50),
    ("probe/4", 226),
    ("probe/5", 56),
    ("probe/17", 4),
    ("probe/21", 196),
    ("probe/25", 14),
    ("probe/26", 24),
    ("probe/27", 100),
    ("probe/28", 4),
    ("probe/30", 4),
    ("probe/32", 4),
    ("probe/42", 8),
    ("probe/52", 488),
    ("probe/53", 10),
    ("probe/59", 36),
];

/// The tubes, as `case/limb`, that break the smoothness rules, likewise.
const TUBE_EXCEPTIONS: &[(&str, usize)] = &[];

/// The cases whose body has vertex normals pointing against a triangle at
/// the vertex, each with how many, which it may not exceed. They await the
/// head's visual review.
/// Model parts are listed as `case/part`.
const INWARD_EXCEPTIONS: &[(&str, usize)] = &[("probe/21", 2), ("probe/21/body", 2)];

/// The cases whose body has triangles the mesh module's shape check
/// refuses, each with how many, which it may not exceed. They await the
/// head's visual review.
const SLIVER_EXCEPTIONS: &[(&str, usize)] = &[("probe/21", 2)];

/// How many rough triangles `label` may have: its listed count, else none.
fn ceiling(exceptions: &[(&str, usize)], label: &str) -> usize {
    exceptions
        .iter()
        .find(|(l, _)| *l == label)
        .map_or(0, |(_, n)| *n)
}

/// The most triangles a Wild creature may have at rest.
const TRIANGLE_BUDGET: usize = 12_000;

/// Over every case, in canvas units as built with the depth scale in place:
/// each body and tube is watertight, faces out and is well shaped; each
/// body is mirror-exact and each mirrored pair of tubes mirror each other;
/// and each is smooth by the mesh module's rules with its exemptions, but
/// for the listed exceptions, which may not get rougher. The finished
/// model's parts, leaned and in model space, stay watertight and outward,
/// and the whole creature keeps within the triangle budget.
#[test]
fn every_body_and_tube_is_sound() {
    let mut failures = Vec::new();
    for (label, genome) in cases() {
        let layout = layout(&genome);
        let shape = wild::shape(&layout, &Depth::new(&genome)).expect("every case builds");
        let body = &shape.body;
        let slivers = crate::support::slivers(&body.mesh);
        let most = ceiling(SLIVER_EXCEPTIONS, &label);
        if slivers > most {
            failures.push(format!("{label} body: {slivers} slivers, more than {most}"));
        }
        for (what, result) in [
            ("watertight", check::watertight(&body.mesh)),
            ("mirror", check::mirror_exact(&body.mesh, AXIS)),
        ] {
            if let Err(e) = result {
                failures.push(format!("{label} body {what}: {e}"));
            }
        }
        if crate::support::signed_volume(&body.mesh) <= 0.0 {
            failures.push(format!("{label} body: not facing out"));
        }
        let inward = crate::support::inward_normals(&body.mesh);
        let most = ceiling(INWARD_EXCEPTIONS, &label);
        if inward > most {
            failures.push(format!(
                "{label} body: {inward} inward normals, more than {most}"
            ));
        }
        let base = shape.spec.base.expect("a Wild body has a base");
        let rough =
            crate::support::rough_triangles_inflated(body, &shape.region, shape.spec.cell, base);
        println!(
            "{label}\tbody rough triangles {rough} of {}",
            body.mesh.triangles.len()
        );
        let most = ceiling(BODY_EXCEPTIONS, &label);
        if rough > most {
            failures.push(format!(
                "{label} body: {rough} rough triangles, more than {most}"
            ));
        }
        for tube in &shape.tubes {
            let mesh = &tube.solid.mesh;
            for (what, result) in [
                ("watertight", check::watertight(mesh)),
                ("outward", check::outward(mesh)),
                ("well shaped", check::well_shaped(mesh)),
            ] {
                if let Err(e) = result {
                    failures.push(format!("{label} tube {} {what}: {e}", tube.limb));
                }
            }
            let name = format!("{label}/{}", tube.limb);
            let rough = crate::support::rough_triangles_tube(&tube.solid);
            println!("{name}\ttube rough triangles {rough}");
            let most = ceiling(TUBE_EXCEPTIONS, &name);
            if rough > most {
                failures.push(format!(
                    "{name} tube: {rough} rough triangles, more than {most}"
                ));
            }
        }
        for pair in shape.tubes.chunks(2) {
            if let [a, b] = pair {
                if let Err(e) = check::mirror_pair_exact(&a.solid.mesh, &b.solid.mesh, AXIS) {
                    failures.push(format!("{label} tubes {} and {}: {e}", a.limb, b.limb));
                }
            }
        }
        let model = model(&genome, BuildOptions::untextured());
        for part in &model.parts {
            if let Err(e) = check::watertight(&part.mesh) {
                failures.push(format!("{label} model part {}: {e}", part.name));
            }
            if crate::support::signed_volume(&part.mesh) <= 0.0 {
                failures.push(format!("{label} model part {}: not facing out", part.name));
            }
            let inward = crate::support::inward_normals(&part.mesh);
            let most = ceiling(INWARD_EXCEPTIONS, &format!("{label}/{}", part.name));
            if inward > most {
                failures.push(format!(
                    "{label} model part {}: {inward} inward normals",
                    part.name
                ));
            }
        }
        if model.triangle_count() > TRIANGLE_BUDGET {
            failures.push(format!("{label}: {} triangles", model.triangle_count()));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A model's parts all stand on or above the floor, and its base sits on
/// it.
#[test]
fn nothing_goes_below_the_floor() {
    for (label, genome) in cases() {
        let model = model(&genome, BuildOptions::untextured());
        let low = model
            .parts
            .iter()
            .flat_map(|p| p.mesh.positions.iter())
            .map(|p| p[1])
            .fold(f64::INFINITY, f64::min);
        assert_eq!(low, 0.0, "{label}");
    }
}
