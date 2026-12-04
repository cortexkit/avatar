//! Every part touches what it grows from.

use avatar_3d::wild_plus::{self, SCALE};

use crate::support::{cases, models, Solid};

/// How near a part must come to its host, in model units: one canvas
/// unit.
const EPSILON: f64 = SCALE;

/// Each part other than the body is joined to the body: some vertex of it
/// lies inside, or within [`EPSILON`] of the surface of, the body or
/// another part built from the same layout part that is itself joined to
/// the body (the shape it grows from, the shapes it is laid on, or the
/// stalk an eye sits on).
#[test]
fn every_part_touches_its_host() {
    let mut failures = Vec::new();
    for (case, model) in cases().iter().zip(models()) {
        let ext = wild_plus::extension(model);
        let solids: Vec<Solid> = model.parts.iter().map(|p| Solid::new(&p.mesh)).collect();
        let touches = |i: usize, h: usize| {
            model.parts[i]
                .mesh
                .positions
                .iter()
                .any(|&p| solids[h].contains(p) || solids[h].near(p, EPSILON))
        };
        for chain in &ext.chains {
            // Grow the set joined to the body until it stops growing.
            let mut joined: Vec<usize> = vec![0];
            let mut left: Vec<usize> = chain.parts.clone();
            loop {
                let before = left.len();
                left.retain(|&i| {
                    let found = joined.iter().any(|&h| touches(i, h) || touches(h, i));
                    if found {
                        joined.push(i);
                    }
                    !found
                });
                if left.len() == before {
                    break;
                }
            }
            for i in left {
                // How far it is from the body and the rest of its part.
                let gap = model.parts[i]
                    .mesh
                    .positions
                    .iter()
                    .map(|&p| {
                        joined
                            .iter()
                            .map(|&h| solids[h].distance(p))
                            .fold(f64::INFINITY, f64::min)
                    })
                    .fold(f64::INFINITY, f64::min);
                failures.push(format!(
                    "{} {}: {:.3} canvas units away",
                    case.label,
                    model.parts[i].name,
                    gap / SCALE
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
