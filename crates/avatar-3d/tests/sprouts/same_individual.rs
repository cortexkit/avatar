//! A 3D Sprout is the same individual as its 2D drawing: for every corpus
//! genome at its own version, the body kind, the shoots (welded or free),
//! the organs (kind, host and side), the coat sites with their element
//! tips, and the roots are the 2D's.

use avatar_3d::mesh::Mesh;
use avatar_3d::sprouts::{self, to_model, SCALE};
use avatar_sprouts::layout::{Side, Version};
use avatar_svg::wild::math;
use avatar_svg::Mood;

use crate::support::corpus_cases;

/// Whether the front view of `mesh` covers model point (x, y).
fn covers(mesh: &Mesh, p: [f64; 2]) -> bool {
    mesh.triangles.iter().any(|t| {
        let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area == 0.0 {
            return false;
        }
        let wa = ((b[0] - p[0]) * (c[1] - p[1]) - (b[1] - p[1]) * (c[0] - p[0])) / area;
        let wb = ((c[0] - p[0]) * (a[1] - p[1]) - (c[1] - p[1]) * (a[0] - p[0])) / area;
        wa >= 0.0 && wb >= 0.0 && wa + wb <= 1.0
    })
}

/// Whether (x, y) lies inside the closed polygon `ring` (even-odd).
fn inside(ring: &[(f64, f64)], p: (f64, f64)) -> bool {
    let mut odd = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a.1 <= p.1) != (b.1 <= p.1) {
            let x = a.0 + (p.1 - a.1) * (b.0 - a.0) / (b.1 - a.1);
            if x > p.0 {
                odd = !odd;
            }
        }
    }
    odd
}

/// The distance from (x, y) to the closed polygon `ring`.
fn distance(ring: &[(f64, f64)], p: (f64, f64)) -> f64 {
    (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let ab = (b.0 - a.0, b.1 - a.1);
            let l = ab.0 * ab.0 + ab.1 * ab.1;
            let t = if l > 0.0 {
                (((p.0 - a.0) * ab.0 + (p.1 - a.1) * ab.1) / l).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = (p.0 - a.0 - t * ab.0, p.1 - a.1 - t * ab.1);
            (d.0 * d.0 + d.1 * d.1).sqrt()
        })
        .fold(f64::INFINITY, f64::min)
}

/// How far beyond the outline of a grown body, in canvas units, a tip in a
/// notch may still be hidden.
const NOTCH: f64 = 2.0;

#[test]
fn the_parts_are_the_2d_creatures() {
    let mut failures = Vec::new();
    let mut tips = 0;
    for (case, model) in corpus_cases() {
        let layout = case.layout();
        let ext = sprouts::extension(model);
        let label = &case.label;
        if ext.kind != layout.body().kind {
            failures.push(format!(
                "{label}: body kind {} not {}",
                ext.kind,
                layout.body().kind
            ));
        }
        let shoots = layout.shoots(Mood::Neutral);
        if shoots.len() != ext.shoots.len() {
            failures.push(format!(
                "{label}: {} shoots, 2D {}",
                ext.shoots.len(),
                shoots.len()
            ));
            continue;
        }
        for (i, (s2, s3)) in shoots.iter().zip(&ext.shoots).enumerate() {
            if (s2.place, s2.side, s2.welded) != (s3.place, s3.side, s3.welded) {
                failures.push(format!("{label} shoot {i}: differs"));
            }
            for (a, (a2, a3)) in s2.axes.iter().zip(&s3.axes).enumerate() {
                if a2.welded != a3.welded || a3.part.is_none() || a3.bones.is_empty() {
                    failures.push(format!(
                        "{label} shoot {i} axis {a}: welded or built differs"
                    ));
                }
            }
            if s2.organs.len() != s3.organs.len() {
                failures.push(format!("{label} shoot {i}: organ count differs"));
                continue;
            }
            for (k, (o2, o3)) in s2.organs.iter().zip(&s3.organs).enumerate() {
                let side = if o2.base.0 < layout.axis_x() {
                    Side::Left
                } else if o2.base.0 > layout.axis_x() {
                    Side::Right
                } else {
                    Side::Centre
                };
                let host = o2
                    .axis
                    .map_or(Some(0), |a| s3.axes.get(a).and_then(|a| a.part));
                if o2.kind != o3.kind || o2.axis != o3.axis || side != o3.side {
                    failures.push(format!("{label} shoot {i} organ {k}: kind, axis or side"));
                }
                if Some(o3.host) != host {
                    failures.push(format!("{label} shoot {i} organ {k}: host"));
                }
                if o3.parts.is_empty() {
                    failures.push(format!("{label} shoot {i} organ {k}: not built"));
                }
            }
        }
        let roots = layout.roots(Mood::Neutral);
        if roots.len() != ext.roots.len() {
            failures.push(format!(
                "{label}: {} roots, 2D {}",
                ext.roots.len(),
                roots.len()
            ));
        }
        for (r, (r2, r3)) in roots.iter().zip(&ext.roots).enumerate() {
            if r2.side != r3.side || r2.back != r3.back || r3.leg.is_none() || r3.support.is_empty()
            {
                failures.push(format!("{label} root {r}: differs or not built"));
            }
        }
        // Each coat site's element tips, where the 2D draws them in the
        // front view, outside the 3D body where the 2D's lie outside the
        // body outline.
        let coat = layout.coat(Mood::Neutral);
        let sites = coat.as_ref().map_or(&[][..], |c| &c.sites[..]);
        if sites.len() != ext.coat.len() {
            failures.push(format!(
                "{label}: {} coat sites, 2D {}",
                ext.coat.len(),
                sites.len()
            ));
            continue;
        }
        let b = layout.drawn_body();
        let mut masses: Vec<Vec<(f64, f64)>> = vec![b.outline.polygon(6)];
        for d in &b.discs {
            masses.push(
                (0..32)
                    .map(|k| {
                        let a = std::f64::consts::TAU * f64::from(k) / 32.0;
                        (
                            d.centre.0 + d.radius * math::cos(a),
                            d.centre.1 + d.radius * math::sin(a),
                        )
                    })
                    .collect(),
            );
        }
        if let Some(lobes) = &b.lobes {
            for lens in &lobes.lobes {
                let [[c1, c2, tip], [d1, d2, end]] = lens.cubics();
                let mut ring = Vec::new();
                for (from, a, b2, to) in [(lens.base, c1, c2, tip), (tip, d1, d2, end)] {
                    for k in 0..8 {
                        let t = f64::from(k) / 8.0;
                        let u = 1.0 - t;
                        let (w0, w1, w2, w3) =
                            (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                        ring.push((
                            w0 * from.0 + w1 * a.0 + w2 * b2.0 + w3 * to.0,
                            w0 * from.1 + w1 * a.1 + w2 * b2.1 + w3 * to.1,
                        ));
                    }
                }
                masses.push(ring);
            }
        }
        let body = &model.parts[0].mesh;
        let (axis, ground) = (ext.axis, ext.ground);
        for (i, (s2, s3)) in sites.iter().zip(&ext.coat).enumerate() {
            if s2.elements.len() != s3.tips.len() {
                failures.push(format!("{label} coat site {i}: element count differs"));
                continue;
            }
            let meshes: Vec<&Mesh> = s3.parts.iter().map(|&p| &model.parts[p].mesh).collect();
            for (e, element) in s2.elements.iter().enumerate() {
                tips += 1;
                let tip = to_model([element.tip.0, element.tip.1], 0.0, axis, ground);
                let found = meshes.iter().flat_map(|m| m.positions.iter()).any(|p| {
                    let d = [p[0] - tip[0], p[1] - tip[1]];
                    (d[0] * d[0] + d[1] * d[1]).sqrt() <= 0.5 * SCALE
                });
                if !found {
                    failures.push(format!(
                        "{label} coat site {i} element {e}: no 3D tip at {:?} (ground {ground})",
                        element.tip
                    ));
                }
                // A 2D tip under the ink of the body's masses (its outline,
                // weld discs and lobes) is hidden in the 2D too; one beyond
                // it shows, as the 3D tip must. A grown body has knobs with
                // notches between them narrower than its mesh's cells, which
                // the mesh fills: a tip that hardly leaves one is hidden.
                let under = if case.version == Version::V4 {
                    NOTCH
                } else {
                    sprouts::INK
                };
                let beyond = masses
                    .iter()
                    .all(|m| !inside(m, element.tip) && distance(m, element.tip) > under);
                if beyond && covers(body, [tip[0], tip[1]]) {
                    failures.push(format!(
                        "{label} coat site {i} element {e}: tip inside body"
                    ));
                }
            }
        }
    }
    println!("coat tips matched: {tips}");
    assert!(
        failures.is_empty(),
        "{} failures: {failures:#?}",
        failures.len()
    );
}
