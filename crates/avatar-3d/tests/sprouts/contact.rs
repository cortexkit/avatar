//! Every piece touches what it grows from: each stem its parent stem or
//! the body, each organ its stem (or the body, for one at a shoot's foot),
//! each curl, leg and coat site the body, and each root's support span its
//! leg.

use avatar_3d::mesh::Mesh;
use avatar_3d::model::Model;
use avatar_3d::sprouts::{self, SCALE};

use crate::support::{cases, models, Solid};

/// How near, in model units, a piece must come to its host to touch it:
/// half a canvas unit.
const REACH: f64 = 0.5 * SCALE;

/// Whether `a` touches `b`: a vertex of either lies inside the other or
/// within [`REACH`] of its surface.
pub fn touches(a: &Mesh, b: &Mesh) -> bool {
    let sa = Solid::of(a, (0..a.triangles.len()).collect());
    let sb = Solid::of(b, (0..b.triangles.len()).collect());
    a.positions
        .iter()
        .any(|p| sb.contains(*p) || sb.near(*p, REACH))
        || b.positions.iter().any(|p| sa.contains(*p))
}

/// Each part of `model` with the part it grows from.
fn hosts(model: &Model) -> Vec<(usize, usize)> {
    let ext = sprouts::extension(model);
    let mut out = Vec::new();
    for shoot in &ext.shoots {
        for (a, axis) in shoot.axes.iter().enumerate() {
            let Some(part) = axis.part else { continue };
            let _ = a;
            out.push((part, 0));
        }
        for organ in &shoot.organs {
            // An organ touches its host through one of its parts; each
            // other part touches the organ's first (a blade its stalk, a
            // flower's centre its petals).
            if let Some(&first) = organ.parts.first() {
                out.push((first, organ.host));
            }
            for &p in organ.parts.iter().skip(1) {
                out.push((p, organ.parts[0]));
            }
        }
    }
    for c in ext.curls.iter().flatten() {
        out.push((*c, 0));
    }
    for root in &ext.roots {
        if let Some(leg) = root.leg {
            out.push((leg, 0));
            for &s in &root.support {
                out.push((s, leg));
            }
        }
    }
    for site in &ext.coat {
        for &p in &site.parts {
            out.push((p, 0));
        }
    }
    out
}

/// A stem grows from its parent stem, or for a shoot's own axis from the
/// body: it touches one of them.
fn axis_touches(model: &Model, part: usize) -> bool {
    let ext = sprouts::extension(model);
    for shoot in &ext.shoots {
        let parts: Vec<Option<usize>> = shoot.axes.iter().map(|a| a.part).collect();
        if let Some(a) = parts.iter().position(|p| *p == Some(part)) {
            let mesh = &model.parts[part].mesh;
            return parts
                .iter()
                .enumerate()
                .filter(|(b, _)| *b != a)
                .filter_map(|(_, p)| *p)
                .chain([0])
                .any(|other| touches(mesh, &model.parts[other].mesh));
        }
    }
    false
}

#[test]
fn every_piece_touches_its_host() {
    let mut failures = Vec::new();
    let mut checked = 0;
    for (case, model) in cases().iter().zip(models()) {
        let ext = sprouts::extension(model);
        let axes: Vec<usize> = ext
            .shoots
            .iter()
            .flat_map(|s| s.axes.iter().filter_map(|a| a.part))
            .collect();
        for (part, host) in hosts(model) {
            checked += 1;
            let ok = if axes.contains(&part) {
                axis_touches(model, part)
            } else {
                touches(&model.parts[part].mesh, &model.parts[host].mesh)
            };
            if !ok {
                failures.push(format!(
                    "{}: {} does not touch {}",
                    case.label, model.parts[part].name, model.parts[host].name
                ));
            }
        }
    }
    assert!(checked > 0);
    assert!(
        failures.is_empty(),
        "{} failures: {failures:#?}",
        failures.len()
    );
}
