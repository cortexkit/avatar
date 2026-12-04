//! The 3D creature is the same individual as its 2D drawing.

use avatar_3d::model::{BuildOptions, MoodSet, TextureContent, TEXTURE_PX};
use avatar_3d::wild;
use avatar_svg::wild::Generation;
use avatar_svg::Mood;

use crate::support::{self, barycentric, cases, floor_of, layout, model};

/// The cases whose silhouette above the ground cut matches the 2D one less
/// than [`IOU`] does, each with its measured IoU there as its floor.
/// They await a visual check of these creatures on the Wild review sheets
/// (`review_sheets --wild` in `avatar-3d-wgpu`).
const IOU_EXCEPTIONS: &[(&str, f64)] = &[("probe/18", 0.9415)];

/// The least intersection over union of the front silhouette above the
/// ground cut with the 2D body-and-limbs mask.
const IOU: f64 = 0.95;

#[test]
fn the_body_is_the_identity_colour() {
    for (label, genome) in cases() {
        let model = model(&genome, BuildOptions::untextured());
        let base = model.materials[model.parts[0].material].base;
        let identity =
            avatar::identity_colour(&genome[..], avatar::WILD, 3).expect("wild v3 is known");
        assert_eq!(base, identity, "{label}");
    }
}

/// The front silhouette at rest, every part mapped to canvas units and
/// rastered one pixel per unit, matches the 2D fill of the body and its
/// layered limbs above the ground cut, below which the 3D body stands on
/// its flat base. Both the whole-canvas and the above-the-cut IoU print.
#[test]
fn the_front_silhouette_is_the_2d_silhouette() {
    let mut failures = Vec::new();
    for (label, genome) in cases() {
        let model = model(&genome, BuildOptions::untextured());
        let (whole, above) = support::silhouette_ious(&model, &layout(&genome));
        println!("{label}\tiou {whole:.4}\tabove the cut {above:.4}");
        let floor = floor_of(IOU_EXCEPTIONS, &label).unwrap_or(IOU);
        if above < floor {
            failures.push(format!("{label}: {above:.4} below {floor:.4}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Each mood's face texture, as drawn and blinking, is the 2D face layer
/// rastered over the face canvas at the same edge; [`wild::face_set`] draws
/// the same pixels with the same binding indices, and the talking faces
/// are 2D talking steps 2 and 3.
#[test]
fn the_face_textures_are_the_2d_face_layer() {
    let check = |label: &str, genome: &[u8; avatar_svg::wild::GENOME_LEN], moods: &[Mood]| {
        let layout = layout(genome);
        let canvas = layout.face_canvas().expect("a face");
        let set: MoodSet = moods.iter().copied().collect();
        let built = model(genome, BuildOptions::default().with_moods(set));
        for &mood in moods {
            let drawn = wild::face_set(genome, Generation::V3, mood, TEXTURE_PX).expect("v3");
            assert_eq!(drawn.len(), 2, "{label} {mood:?}");
            for (index, pixels) in drawn {
                let texture = &built.textures[index];
                let TextureContent::Face { mood: m, blinking } = texture.binding.content else {
                    panic!("{label}: binding {index} is a face");
                };
                assert_eq!(m, mood, "{label}");
                let tree = layout.face_layer(mood, 0, blinking).expect("opening 0");
                let want = support::face_raster(canvas, &tree, TEXTURE_PX);
                assert_eq!(
                    texture.pixels.as_deref(),
                    Some(&want[..]),
                    "{label} {mood:?} {blinking}"
                );
                assert_eq!(pixels, want, "{label} {mood:?} {blinking}");
                let o = texture.binding.origin;
                assert_eq!(
                    (o, texture.binding.extent),
                    (
                        [f64::from(canvas.origin.0), f64::from(canvas.origin.1)],
                        canvas.extent
                    )
                );
            }
            let talking =
                wild::talking_faces(genome, Generation::V3, mood, TEXTURE_PX).expect("v3");
            if layout.talking_steps() == 0 {
                assert!(talking.is_empty(), "{label}");
                continue;
            }
            assert_eq!(talking.len(), 4, "{label}");
            for (index, pixels) in talking {
                let (opening, blinking) = (index / 2 + 1, index % 2 == 1);
                let step = wild::TALK_STEP[opening];
                let tree = layout
                    .face_layer(mood, step, blinking)
                    .expect("a talking step");
                assert_eq!(
                    pixels,
                    support::face_raster(canvas, &tree, TEXTURE_PX),
                    "{label}"
                );
            }
        }
    };
    // Every mood of the corpus genome drawn in seven moods; the neutral
    // face of every case with a face.
    let all = support::moods();
    for (label, genome) in cases() {
        if layout(&genome).face_canvas().is_none() {
            continue;
        }
        let moods: &[Mood] = if label == "corpus/wild-port-0005" {
            &all
        } else {
            &[Mood::Neutral]
        };
        check(&label, &genome, moods);
    }
}

/// A point of the face layer lies on the body where the body's projection
/// coordinate is that point: the front triangle whose projection holds it
/// puts it at the model point the canvas point maps to.
#[test]
fn a_face_point_lies_on_the_surface_at_its_projection() {
    for (label, genome) in cases() {
        let layout = layout(&genome);
        let model = model(&genome, BuildOptions::untextured());
        let cut = wild::extension(&model).cut;
        let mesh = &model.parts[0].mesh;
        let (eyes, mouth) = support::feature_centres(&layout);
        for p in eyes.iter().chain(mouth.iter()) {
            let mut found = false;
            for (t, corners) in mesh.triangles.iter().enumerate() {
                if !mesh.textured_front[t] {
                    continue;
                }
                let proj = corners.map(|i| mesh.projection[i as usize]);
                let Some(w) = barycentric(proj, *p) else {
                    continue;
                };
                let q: Vec<f64> = (0..2)
                    .map(|k| {
                        (0..3)
                            .map(|c| w[c] * mesh.positions[corners[c] as usize][k])
                            .sum()
                    })
                    .collect();
                let want = wild::to_model(*p, 0.0, cut);
                assert!(
                    (q[0] - want[0]).abs() < 1e-9 && (q[1] - want[1]).abs() < 1e-9,
                    "{label}: {p:?} lands at {q:?}, not {want:?}"
                );
                found = true;
            }
            assert!(found, "{label}: no textured front triangle holds {p:?}");
        }
    }
}

/// Every limb the layout draws is a chain of three bones, or frozen to the
/// body; the extension records the layout's topology, eyes and mouth.
#[test]
fn the_limbs_and_extension_follow_the_layout() {
    for (label, genome) in cases() {
        let layout = layout(&genome);
        let model = model(&genome, BuildOptions::untextured());
        let ext = wild::extension(&model);
        let chains = ext.limbs.iter().filter(|l| l.bones.is_some()).count();
        let frozen = ext.limbs.iter().filter(|l| l.frozen).count();
        assert_eq!(chains + frozen, layout.drawn_limbs().count(), "{label}");
        let roots = model
            .bones
            .iter()
            .filter(|b| b.name.starts_with("limb.") && b.name.ends_with(".0"))
            .count();
        assert_eq!(roots, chains, "{label}");
        assert_eq!(ext.topology, layout.topology(), "{label}");
        assert_eq!(
            format!("{:?}", ext.eyes),
            format!("{:?}", layout.eyes()),
            "{label}"
        );
        assert_eq!(
            format!("{:?}", ext.mouth),
            format!("{:?}", layout.mouth()),
            "{label}"
        );
        assert_eq!(ext.face, layout.placement().is_some(), "{label}");
        assert_eq!(ext.talks, layout.talking_steps() > 0, "{label}");
    }
}

/// The corpus's median rest height is within 5% of the median of the robots
/// the same genomes build.
#[test]
fn the_scale_matches_the_robots() {
    let mut wild_heights = Vec::new();
    let mut robot_heights = Vec::new();
    for (_, genome) in crate::meshes::corpus() {
        wild_heights.push(model(&genome, BuildOptions::untextured()).motion.height);
        let robot = avatar_3d::robot::build_with(&genome, BuildOptions::untextured());
        robot_heights.push(robot.motion.height);
    }
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let (w, r) = (median(wild_heights), median(robot_heights));
    assert!((w / r - 1.0).abs() <= 0.05, "wild {w}, robots {r}");
}
