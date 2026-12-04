//! Welded limbs are no deeper front to back than about as wide.

use avatar_3d::mesh::Region;
use avatar_3d::model::BuildOptions;
use avatar_3d::wild::{self, SCALE};

use crate::support::{cases, depth_through, layout, model};

/// For each welded limb that is not frozen and whose spine point half way
/// along it lies at least one half-width outside the trunk and outside
/// every other limb, the body's depth front to back there, at rest, is at
/// most 1.1 times the limb's full width; and some case has such a limb.
/// Each limb's depth over its width prints.
#[test]
fn welded_limbs_are_no_deeper_than_wide() {
    let mut measured = 0;
    let mut failures = Vec::new();
    for (label, genome) in cases() {
        let layout = layout(&genome);
        let model = model(&genome, BuildOptions::untextured());
        let ext = wild::extension(&model);
        let trunk =
            Region::new(&[layout.trunk().iter().map(|&(x, y)| [x, y]).collect()]).expect("a ring");
        let drawn: Vec<_> = layout.drawn_limbs().collect();
        for (k, limb) in drawn.iter().enumerate() {
            if !limb.welded || ext.limbs[k].frozen {
                continue;
            }
            let mut along = vec![0.0];
            for i in 1..limb.spine.len() {
                let (a, b) = (limb.spine[i - 1], limb.spine[i]);
                let d = [b.0 - a.0, b.1 - a.1];
                along.push(along[i - 1] + (d[0] * d[0] + d[1] * d[1]).sqrt());
            }
            let half = along[along.len() - 1] / 2.0;
            let i = along
                .iter()
                .position(|s| *s >= half)
                .expect("a point past half")
                .max(1);
            let u = (half - along[i - 1]) / (along[i] - along[i - 1]);
            let (a, b) = (limb.spine[i - 1], limb.spine[i]);
            let p = [a.0 + u * (b.0 - a.0), a.1 + u * (b.1 - a.1)];
            let w = limb.half_widths[i - 1] + u * (limb.half_widths[i] - limb.half_widths[i - 1]);
            if trunk.contains(p) || trunk.distance_to_outline(p) < w {
                continue;
            }
            let clear = drawn.iter().enumerate().all(|(j, other)| {
                if j == k {
                    return true;
                }
                let ring = Region::new(&[other.outline.iter().map(|&(x, y)| [x, y]).collect()])
                    .expect("a ring");
                !ring.contains(p) && ring.distance_to_outline(p) >= w
            });
            if !clear {
                continue;
            }
            let at = wild::to_model(p, 0.0, ext.cut);
            let depth = depth_through(&model.parts[0].mesh, [at[0], at[1]])
                .expect("the body covers its limb");
            let ratio = depth / (2.0 * w * SCALE);
            println!("{label}\tlimb {k}\tdepth over width {ratio:.3}");
            measured += 1;
            if ratio > 1.1 {
                failures.push(format!("{label} limb {k}: {ratio:.3}"));
            }
        }
    }
    assert!(measured > 0, "no case has a welded limb clear of the trunk");
    assert!(failures.is_empty(), "{failures:#?}");
}
