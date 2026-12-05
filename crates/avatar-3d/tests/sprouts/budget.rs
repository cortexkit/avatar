//! The budgets: every case keeps within the triangle and bone caps, and a
//! constructed worst-case genome, with the most organs, petals, leaflets
//! and coat sites found, fits within the bone cap and holds together in
//! its bristling and bud moods.

use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::sprouts::{self, MAX_BONES, TRIANGLE_CAP};

use avatar_small_robots::MOODS;
use avatar_sprouts::layout::{Layout, OrganShape, Version};
use avatar_sprouts::GENOME_LEN;
use avatar_svg::wild::probe_genome;
use avatar_svg::Mood;

use crate::contact::touches;
use crate::support::{cases, models, posed, Local};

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

/// The probe genome the worst case is constructed from, and its gene bytes
/// from [`WORST_FROM`] on, two hex digits each, `__` where the probe
/// genome's byte is kept: found by searching 3,000 probe genomes for the
/// one asking for the most bones, then changing gene bytes at random,
/// keeping each change that did not lower that number or lose the coat.
const WORST_SEED: u64 = 1234;
const WORST_FROM: usize = 1024;
const WORST_GENES: &str = concat!(
    "bff0d4f767b819e52e6a92609d1c9b75735bdaa7992f5c7ef43a37a4fa4d2d9d81446dad",
    "e9be97f0c38816172bbf2e7ae79e1a03d696a42d96c8d848d8a6cbc04d01b0d0a848b86b",
    "c3dd71376459d8258d4f82ca058cf6c1b9286bb26d735ed03e1a1a3257a2317e8f0511c5",
    "3d250a6fa603e58022da563e77c1774630641c9b1223bdd4b80914933464b9346b2df8dc",
    "347136b3abadf1336324f59beee947a65f83b32bf84afbbdcf302542485ae55a__005112",
    "92943fc68933c4a9239ef26874c9de96a5287990452e7d22662911b0ed89596b63f75926",
    "6af0e96af616f75fb3b26cd6b1b8aa1960550ce8f04924a5d049341c9d3c9bc06149b21c",
    "d77d64ec7a5b45d493d22498f9bb3b403f4af759101003be4f3be4b8e76dcdc259261448",
    "e4d44ed5b8d5888724f5bc28b50c6e764b1016c1a3d6ac60c906de57c9eecc8bd49f8791",
    "ce6abdafcff1e51321f07e8a74c89c4e930b9b0b938563c13cbae032e00e03267209e22c",
    "44e6988613d11160580ca4b5f56a0919dbe809479fc8c24e20657f3845c39990bca3fb14",
    "034846c981caf68055d40fae95a65980d52267731e556fc2cac93ea876a65eeb2b0674cf",
    "115f364070f0a46054764d6e70020501ad085bee9076920abccca3cee2b04d4e7a7d3866",
    "e0c8be8487f4f641f1952e38ab1242d7867cb4be1306f94d363de1b32c8975a70ee9a995",
    "9f685d4485f5",
);

/// The constructed worst-case genome.
pub fn worst() -> Box<[u8; GENOME_LEN]> {
    let mut genome = Box::new(probe_genome(WORST_SEED));
    for (k, pair) in WORST_GENES.as_bytes().chunks(2).enumerate() {
        let hex = std::str::from_utf8(pair).expect("ascii");
        if hex != "__" {
            genome[WORST_FROM + k] = u8::from_str_radix(hex, 16).expect("hex");
        }
    }
    genome
}

/// The mood the layout gives the most of `of`, or the least when `least`.
fn mood_by(layout: &Layout, of: impl Fn(&Layout, Mood) -> f64, least: bool) -> Mood {
    let mut best = (Mood::Neutral, of(layout, Mood::Neutral));
    for m in MOODS {
        let v = of(layout, m);
        if (least && v < best.1) || (!least && v > best.1) {
            best = (m, v);
        }
    }
    best.0
}

/// The petal hinge turns that close every head of `layout`'s flowers
/// fully, as the bud mood stands for: each hinge a quarter turn about its
/// petal's own tangent, its tip coming toward the viewer.
fn closing(model: &Model, layout: &Layout) -> Vec<(usize, Local)> {
    let mut out = Vec::new();
    let mut number = 0;
    for shoot in layout.shoots(Mood::Neutral) {
        for organ in &shoot.organs {
            let OrganShape::Flower(f) = &organ.shape else {
                continue;
            };
            if f.bud.is_some() {
                continue;
            }
            for head in &f.heads {
                for (k, petal) in head.petals.iter().enumerate() {
                    let Some(bone) = model.bone(&format!("petal.{number}.{k}")) else {
                        continue;
                    };
                    // The petal's direction in model space (y up), and the
                    // tangent that turns it toward +z.
                    let r = [petal.direction.0, -petal.direction.1, 0.0];
                    out.push((
                        bone,
                        Local {
                            axis: [r[1], -r[0], 0.0],
                            angle: std::f64::consts::FRAC_PI_2,
                            scale: 1.0,
                        },
                    ));
                }
                number += 1;
            }
        }
    }
    out
}

/// A bone cap low enough that the worst case needs every reduction that
/// keeps the coat bristling: built within it, the reductions are checked
/// even though no genome found needs them under [`MAX_BONES`].
const FORCED_CAP: usize = 100;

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
    let coat = layout.coat(bristling).expect("a coat");
    let scale = if coat.kind == "fuzz" {
        1.0
    } else {
        coat.length / coat.base_length
    };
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
    let meshes = posed(&model, &closing(&model, &layout));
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
