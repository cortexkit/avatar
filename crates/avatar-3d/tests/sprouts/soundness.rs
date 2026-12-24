//! Every mesh is sound: watertight, outward and free of degenerate
//! triangles; the body is mirror-exact; and rest is the floor rule's safe
//! input, with what the creature stands on carried by `root`.

use avatar_3d::mesh::check;
use avatar_3d::model::Skin;
use avatar_3d::motion::FLOOR_GIVE;
use avatar_3d::sprouts::{self, Depth, Source};
use avatar_sprouts::layout::Version;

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

/// Every body, as inflated in canvas units and before any bend, is
/// mirror-exact about the layout's axis, and its weld discs and rosette
/// lobes joined its outline.
#[test]
fn every_body_is_mirror_exact() {
    let mut failures = Vec::new();
    for (case, model) in cases().iter().zip(models()) {
        let layout = case.layout();
        let body = sprouts::body_solid(&layout, &Depth::new(&case.genome)).expect("a body");
        // A grown rosette has lobes of different shapes on its two sides.
        let uneven = case.version == Version::V4 && layout.body().lobes.is_some();
        if let (false, Err(e)) = (uneven, check::mirror_exact(&body.mesh, layout.axis_x())) {
            failures.push(format!("{} body: {e}", case.label));
        }
        if !sprouts::extension(model).joined {
            failures.push(format!(
                "{}: the body's discs and lobes did not join",
                case.label
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// At rest no vertex lies more than the floor rule's give below the floor,
/// something stands on it, and every root's support span (its floor disc
/// and everything beyond it) is carried wholly by `root`.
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
            failures.push(format!("{}: nothing stands on the floor", case.label));
        }
        let root = model.bone("root").expect("a root bone");
        let ext = sprouts::extension(model);
        for (i, part) in model.parts.iter().enumerate() {
            if let Source::Root { support: true, .. } = ext.sources[i] {
                if part.skin != (Skin::Rigid { bone: root }) {
                    failures.push(format!("{} {}: not carried by root", case.label, part.name));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
