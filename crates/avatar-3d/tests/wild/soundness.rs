//! Every built body and tube passes the mesh module's soundness checks.

use avatar_3d::mesh::check;
use avatar_3d::model::BuildOptions;
use avatar_3d::wild::{self, Depth, AXIS};

use crate::support::{cases, layout, model};

/// The cases whose body breaks the smoothness rules, each with how many of
/// its triangles break them, which it may not exceed.
/// They await a visual check of these creatures on the Wild review sheets
/// (`review_sheets --wild` in `avatar-3d-wgpu`).
const BODY_EXCEPTIONS: &[(&str, usize)] = &[
    ("corpus/wild-port-0031", 30),
    ("corpus/wild-port-0077", 18),
    ("corpus/wild-port-0007", 20),
    ("corpus/wild-port-0869", 64),
    ("probe/1", 22),
    ("probe/4", 72),
    // The depth floor thickens probe/5's trunk, while its side arms' limb
    // factor already sits at LEAST_FACTOR and cannot take up the deeper
    // trunk; at each shoulder, where an arm leaves the trunk, a few
    // triangles face 20.8 to 27.7 degrees from their corners' normals. The
    // crease does not show at render size (the Wild review sheets'
    // wild-thickened).
    ("probe/5", 6),
    ("probe/21", 82),
    ("probe/25", 14),
    ("probe/26", 4),
    ("probe/27", 80),
    ("probe/28", 4),
    ("probe/30", 4),
    ("probe/32", 4),
    ("probe/42", 8),
    ("probe/52", 334),
    ("probe/59", 34),
];

/// The tubes, as `case/limb`, that break the smoothness rules, likewise.
const TUBE_EXCEPTIONS: &[(&str, usize)] = &[];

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
/// each body and tube is watertight, faces out and is well shaped, with no
/// exceptions; each body is mirror-exact and each mirrored pair of tubes
/// mirror each other; and each is smooth by the mesh module's rules with
/// its exemptions, but for the listed exceptions, which may not get
/// rougher. The finished model's parts, leaned and in model space, stay
/// watertight and outward, and the whole creature keeps within the
/// triangle budget.
#[test]
fn every_body_and_tube_is_sound() {
    let mut failures = Vec::new();
    for (label, genome) in cases() {
        let layout = layout(&genome);
        let shape = wild::shape(&layout, &Depth::new(&genome)).expect("every case builds");
        let body = &shape.body;
        for (what, result) in [
            ("watertight", check::watertight(&body.mesh)),
            ("outward", check::outward(&body.mesh)),
            ("well shaped", check::well_shaped(&body.mesh)),
            ("mirror", check::mirror_exact(&body.mesh, AXIS)),
        ] {
            if let Err(e) = result {
                failures.push(format!("{label} body {what}: {e}"));
            }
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
            if let Err(e) = check::watertight(&part.mesh).and_then(|_| check::outward(&part.mesh)) {
                failures.push(format!("{label} model part {}: {e}", part.name));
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
