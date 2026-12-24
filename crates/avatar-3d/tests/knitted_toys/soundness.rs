//! Every mesh is sound: watertight, outward and free of degenerate
//! triangles; the pieces are mirror-exact; and rest is the floor rule's safe
//! input, with what the toy stands on carried by `root`.

use avatar_3d::knitted_toys::{self, Source};
use avatar_3d::mesh::check;
use avatar_3d::model::Skin;
use avatar_3d::motion::FLOOR_GIVE;
use avatar_knitted_toys::layout::{LegKind, PartKind};

use crate::support::{area, cases, models};

/// Every part of every case, in model space, is watertight and
/// edge-manifold once vertices are welded by exact position, faces out,
/// and has no triangle with less area than a millionth of its box's
/// squared diagonal.
#[test]
fn every_part_is_sound() {
    let mut failures = Vec::new();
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
    }
    assert!(
        failures.is_empty(),
        "{} failures: {failures:#?}",
        failures.len()
    );
}

/// Every piece of a toy that isn't lopsided is mirror-exact about the toy's
/// axis, model x = 0: it is built symmetric, its press under a stacked head
/// and its flattening under the face included.
#[test]
fn every_piece_is_mirror_exact() {
    let mut failures = Vec::new();
    for (case, model) in cases().iter().zip(models()) {
        if case.layout().bend().is_some() {
            continue;
        }
        for &k in &knitted_toys::extension(model).pieces {
            if let Err(e) = check::mirror_exact(&model.parts[k].mesh, 0.0) {
                failures.push(format!("{} {}: {e}", case.label, model.parts[k].name));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Every knitted surface carries a knit coordinate per vertex and a yarn
/// on its material; nothing else does.
#[test]
fn every_knitted_surface_carries_its_knitting() {
    let mut knitted = 0;
    for (case, model) in cases().iter().zip(models()) {
        let layout = case.layout();
        let ext = knitted_toys::extension(model);
        for (i, part) in model.parts.iter().enumerate() {
            let knit_layout = match ext.sources[i] {
                Source::Piece(_) => true,
                Source::Part(k) => {
                    let p = &layout.parts()[k];
                    p.knit.is_some()
                        && matches!(p.material, avatar_knitted_toys::layout::Material::Knit(_))
                }
                _ => false,
            };
            let yarn = model.materials[part.material].yarn.is_some();
            match &part.mesh.knit {
                Some(coords) => {
                    knitted += 1;
                    assert!(knit_layout && yarn, "{} {}", case.label, part.name);
                    assert_eq!(coords.len(), part.mesh.positions.len());
                }
                None => assert!(!knit_layout && !yarn, "{} {}", case.label, part.name),
            }
        }
    }
    assert!(knitted > 0);
}

/// At rest no vertex lies more than the floor rule's give below the floor,
/// something stands on it, and the feet, and every leg's and leg
/// tentacle's stretch on the floor, are carried wholly by `root`, as is a
/// one-piece toy's base.
#[test]
fn rest_is_safe_on_the_floor() {
    let mut failures = Vec::new();
    for (case, model) in cases().iter().zip(models()) {
        let low = model
            .parts
            .iter()
            .flat_map(|p| p.mesh.positions.iter())
            .map(|p| p[1])
            .fold(f64::INFINITY, f64::min);
        if low < -FLOOR_GIVE {
            failures.push(format!("{}: lowest vertex at {low}", case.label));
        }
        if model.grounded.is_empty() {
            let lowest = model
                .parts
                .iter()
                .map(|p| {
                    let y = p
                        .mesh
                        .positions
                        .iter()
                        .map(|q| q[1])
                        .fold(f64::INFINITY, f64::min);
                    (y / knitted_toys::SCALE, p.name.as_str())
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            failures.push(format!(
                "{}: nothing stands on the floor; the lowest part is {lowest:?}",
                case.label
            ));
        }
        let root = model.bone("root").expect("a root bone") as u32;
        let ext = knitted_toys::extension(model);
        for (i, part) in model.parts.iter().enumerate() {
            let contact_kind = match ext.sources[i] {
                Source::Part(k) => matches!(
                    ext.parts[k].kind,
                    PartKind::Leg(_) | PartKind::FootPad | PartKind::ToeBean
                ),
                Source::Piece(0) => true,
                _ => false,
            };
            // Every vertex on the floor of a foot, a leg, a leg tentacle or
            // a base follows root alone.
            for (v, p) in part.mesh.positions.iter().enumerate() {
                if p[1] > 1e-9 || !contact_kind {
                    continue;
                }
                let wholly = match &part.skin {
                    Skin::Rigid { bone } => *bone as u32 == root,
                    Skin::Skinned { joints, weights } => (0..4).all(|k| {
                        weights[v][k] == 0.0 || (joints[v][k] == root && weights[v][k] == 1.0)
                    }),
                    _ => false,
                };
                if !wholly {
                    failures.push(format!(
                        "{} {}: vertex {v} on the floor is not carried by root alone",
                        case.label, part.name
                    ));
                    break;
                }
            }
            if let Source::Part(k) = ext.sources[i] {
                if ext.parts[k].kind == PartKind::Leg(LegKind::Foot)
                    && part.skin
                        != (Skin::Rigid {
                            bone: root as usize,
                        })
                {
                    failures.push(format!(
                        "{} {}: a foot not rigid to root",
                        case.label, part.name
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
