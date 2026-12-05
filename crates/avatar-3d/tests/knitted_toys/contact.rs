//! Every part touches what it is sewn to, and a stacked head its body: some
//! vertex of the part lies inside its host or within a hair of its
//! surface.

use avatar_3d::knitted_toys::{self, SCALE};
use avatar_3d::mesh::Mesh;

use crate::support::{cases, models, Solid};

/// How near, in canvas units, a part's vertex must come to its host's
/// surface to count as touching it.
const REACH: f64 = 0.5;

fn touches(part: &Mesh, host: &Mesh) -> bool {
    let solid = Solid::of(host, (0..host.triangles.len()).collect());
    part.positions
        .iter()
        .any(|p| solid.contains(*p) || solid.near(*p, REACH * SCALE))
}

#[test]
fn every_part_touches_its_host() {
    let mut failures = Vec::new();
    let mut checked = 0;
    for (case, model) in cases().iter().zip(models()) {
        let ext = knitted_toys::extension(model);
        for p in &ext.parts {
            checked += 1;
            if !touches(&model.parts[p.part].mesh, &model.parts[p.host].mesh) {
                // How far the part is from its host, for the report.
                let host = &model.parts[p.host].mesh;
                let solid = Solid::of(host, (0..host.triangles.len()).collect());
                let gap = (1..200)
                    .map(|k| f64::from(k) * 0.25)
                    .find(|&r| {
                        model.parts[p.part]
                            .mesh
                            .positions
                            .iter()
                            .any(|q| solid.near(*q, r * SCALE))
                    })
                    .unwrap_or(f64::INFINITY);
                let root = p.spine[0].map(|v| v / SCALE);
                failures.push(format!(
                    "{} {} ({:?}) does not touch {}: {gap} units apart, root at {root:.1?}",
                    case.label, model.parts[p.part].name, p.kind, model.parts[p.host].name
                ));
            }
        }
        if let [body, head] = ext.pieces[..] {
            if !touches(&model.parts[head].mesh, &model.parts[body].mesh) {
                failures.push(format!("{}: the head does not touch the body", case.label));
            }
        }
    }
    println!("parts checked: {checked}");
    assert!(
        failures.is_empty(),
        "{} failures: {failures:#?}",
        failures.len()
    );
}
