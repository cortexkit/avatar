//! Nothing a layer is sewn over shows through it: in the front view, the
//! surface a felt patch, a foot pad, a toe bean, a button, a knitted belly
//! or a snout is sewn on never stands in front of it, but in a band at the
//! layer's rim, where a stuffed round meets the surface it rises from and a
//! felt edge meets the surface under it.

use avatar_3d::knitted_toys::{self, SCALE};
use avatar_3d::mesh::Mesh;
use avatar_knitted_toys::layout::{PartKind, Placement};

use crate::support::{cases, models};

/// Raster pixels per canvas unit.
const PX: f64 = 3.0;

/// The raster's edge: the 200-unit frame.
const EDGE: usize = (200.0 * PX) as usize;

/// The band at a layer's rim, in canvas units, where its host may show.
const RIM: f64 = 2.0;

/// How far in front of a layer, in canvas units, its host may stand before
/// it counts as showing through: the depth buffer's own error.
const SLACK: f64 = 0.05;

/// The nearest z, in canvas units, of `mesh` over each pixel of the front
/// view, for a toy about canvas x `axis` on canvas y `ground`.
fn depth(mesh: &Mesh, axis: f64, ground: f64) -> Vec<f32> {
    let mut out = vec![f32::NEG_INFINITY; EDGE * EDGE];
    let points: Vec<[f64; 3]> = mesh
        .positions
        .iter()
        .map(|p| {
            [
                (p[0] / SCALE + axis) * PX,
                (ground - p[1] / SCALE) * PX,
                p[2] / SCALE,
            ]
        })
        .collect();
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| points[i as usize]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area == 0.0 {
            continue;
        }
        let x0 = a[0].min(b[0]).min(c[0]).floor().max(0.0) as usize;
        let x1 = (a[0].max(b[0]).max(c[0]).ceil().max(0.0) as usize).min(EDGE - 1);
        let y0 = a[1].min(b[1]).min(c[1]).floor().max(0.0) as usize;
        let y1 = (a[1].max(b[1]).max(c[1]).ceil().max(0.0) as usize).min(EDGE - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let p = [x as f64 + 0.5, y as f64 + 0.5];
                let wa = ((b[0] - p[0]) * (c[1] - p[1]) - (b[1] - p[1]) * (c[0] - p[0])) / area;
                let wb = ((c[0] - p[0]) * (a[1] - p[1]) - (c[1] - p[1]) * (a[0] - p[0])) / area;
                let wc = 1.0 - wa - wb;
                if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                    continue;
                }
                let z = (wa * a[2] + wb * b[2] + wc * c[2]) as f32;
                let i = y * EDGE + x;
                out[i] = out[i].max(z);
            }
        }
    }
    out
}

/// The pixels of `covered` at least `RIM` from any uncovered pixel.
fn inner(covered: &[bool]) -> Vec<bool> {
    let r = (RIM * PX).ceil() as i64;
    let mut out = covered.to_vec();
    for y in 0..EDGE as i64 {
        for x in 0..EDGE as i64 {
            let i = (y * EDGE as i64 + x) as usize;
            if !covered[i] {
                continue;
            }
            'near: for dy in -r..=r {
                for dx in -r..=r {
                    if dx * dx + dy * dy > r * r {
                        continue;
                    }
                    let (nx, ny) = (x + dx, y + dy);
                    let outside = nx < 0
                        || ny < 0
                        || nx >= EDGE as i64
                        || ny >= EDGE as i64
                        || !covered[(ny * EDGE as i64 + nx) as usize];
                    if outside {
                        out[i] = false;
                        break 'near;
                    }
                }
            }
        }
    }
    out
}

#[test]
fn no_host_shows_through_a_layer_sewn_over_it() {
    let mut failures = Vec::new();
    let mut checked = 0;
    for (case, model) in cases().iter().zip(models()) {
        let ext = knitted_toys::extension(model);
        for p in &ext.parts {
            let layer = matches!(
                p.kind,
                PartKind::Patch(_) | PartKind::FootPad | PartKind::ToeBean | PartKind::Snout(_)
            );
            if !layer || p.placement != Placement::Over {
                continue;
            }
            checked += 1;
            let mine = depth(&model.parts[p.part].mesh, ext.axis, ext.ground);
            let host = depth(&model.parts[p.host].mesh, ext.axis, ext.ground);
            let covered: Vec<bool> = mine.iter().map(|z| z.is_finite()).collect();
            let (mut through, mut most) = (0, 0.0_f32);
            for (i, keep) in inner(&covered).into_iter().enumerate() {
                if keep && host[i] > mine[i] + SLACK as f32 {
                    through += 1;
                    most = most.max(host[i] - mine[i]);
                }
            }
            if through > 0 {
                failures.push(format!(
                    "{} {}: {} shows through at {through} pixels, up to {most:.2} units in front",
                    case.label, model.parts[p.part].name, model.parts[p.host].name
                ));
            }
        }
    }
    println!("layers checked: {checked}");
    assert!(
        failures.is_empty(),
        "{} failures: {failures:#?}",
        failures.len()
    );
}
