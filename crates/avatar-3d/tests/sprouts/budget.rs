//! The budgets: every case keeps within the triangle and bone caps, and a
//! constructed worst-case genome, with the most organs, petals, leaflets
//! and coat sites found, fits within the bone cap and holds together in
//! its bristling and bud moods.

use avatar_3d::model::BuildOptions;
use avatar_3d::sprouts::{self, MAX_BONES, TRIANGLE_CAP};

use avatar_sprouts::layout::{Layout, Version};

use crate::contact::touches;
use crate::support::{cases, models, posed, Local};
use crate::worst::{bristle, closing, mood_by, worst, FORCED_CAP};

#[test]
fn every_case_keeps_within_the_triangle_and_bone_caps() {
    let mut failures = Vec::new();
    let (mut most, mut bones) = ((0, String::new()), (0, String::new()));
    for (case, model) in cases().iter().zip(models()) {
        let t = model.triangle_count();
        if t > most.0 {
            most = (t, case.label.clone());
        }
        if model.bones.len() > bones.0 {
            bones = (model.bones.len(), case.label.clone());
        }
        if t > TRIANGLE_CAP || model.bones.len() > MAX_BONES {
            failures.push(format!(
                "{}: {t} triangles, {} bones",
                case.label,
                model.bones.len()
            ));
        }
    }
    println!(
        "most triangles {} ({}), most bones {} ({})",
        most.0, most.1, bones.0, bones.1
    );
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn the_worst_case_fits_and_holds_together_in_its_bristling_and_bud_moods() {
    for cap in [MAX_BONES, FORCED_CAP] {
        holds_together(cap);
    }
}

fn holds_together(cap: usize) {
    let genome = worst();
    let layout = Layout::from_genome(&genome, Version::V1);
    let model = sprouts::build_within(&genome, Version::V1, BuildOptions::untextured(), cap)
        .expect("builds");
    let ext = sprouts::extension(&model);
    println!(
        "worst case within {cap}: {} bones asked for, {} made, reductions {:?}, {} coat sites, \
         {} triangles",
        ext.bones_wanted,
        model.bones.len(),
        ext.reductions,
        ext.coat.len(),
        model.triangle_count()
    );
    assert!(model.bones.len() <= cap);
    assert!(!ext.coat.is_empty(), "the worst case has a coat");
    if cap < ext.bones_wanted {
        assert!(
            !ext.reductions.is_empty(),
            "a creature over its cap is reduced"
        );
    }

    // Bristling: each coat site with a bone of its own scaled about it by
    // the mood's coat length over the rest length (fuzz keeps its length).
    let bristling = mood_by(&layout, |l, m| l.pose(m).bristle, false);
    let scale = bristle(&layout, bristling);
    let locals: Vec<(usize, Local)> = ext
        .coat
        .iter()
        .filter_map(|s| s.bone)
        .map(|b| {
            (
                b,
                Local {
                    axis: [0.0, 0.0, 1.0],
                    angle: 0.0,
                    scale,
                },
            )
        })
        .collect();
    let meshes = posed(&model, &locals);
    let mut failures = Vec::new();
    for (i, site) in ext.coat.iter().enumerate() {
        for &p in &site.parts {
            if !touches(&meshes[p], &meshes[0]) {
                failures.push(format!("{bristling:?}: coat site {i} leaves the body"));
            }
        }
    }

    // Bud: every petal hinge closed; each flower's parts still touch its
    // stem or the rest of the flower.
    let bud = mood_by(&layout, |l, m| l.pose(m).bloom, true);
    let closed: Vec<(usize, Local)> = closing(&model, &layout)
        .into_iter()
        .map(|(bone, axis, angle)| {
            (
                bone,
                Local {
                    axis,
                    angle,
                    scale: 1.0,
                },
            )
        })
        .collect();
    let meshes = posed(&model, &closed);
    for (s, shoot) in ext.shoots.iter().enumerate() {
        for (o, organ) in shoot.organs.iter().enumerate() {
            for &p in &organ.parts {
                let held = touches(&meshes[p], &meshes[organ.host])
                    || organ
                        .parts
                        .iter()
                        .any(|&q| q != p && touches(&meshes[p], &meshes[q]));
                if !held {
                    failures.push(format!("{bud:?}: shoot {s} organ {o} part {p} comes away"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
