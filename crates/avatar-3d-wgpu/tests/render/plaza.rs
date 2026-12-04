//! The plaza layout: from the projected boxes and anchors, no robot covers
//! another robot's face, and no label touches another label or another
//! robot.

use avatar_3d::model::{BuildOptions, Skin};
use avatar_3d::motion::math::m_apply;
use avatar_3d::motion::{Actor, Reaction};
use avatar_3d::robot::build_with;
use avatar_3d_wgpu::plaza::{self, Clash, Plaza};
use avatar_small_robots::Mood;

use crate::genomes;

/// The review sheet's plaza: genomes 0 to 32 of seed 503, neutral, idle
/// off, at t = 0, in a 1600 × 1000 frame.
const SEED: u64 = 503;

#[test]
fn the_plaza_hides_no_face_and_no_label_touches_anything() {
    let prints: Vec<_> = (0..33)
        .map(|i| {
            let robot = build_with(&genomes::random(SEED, i), BuildOptions::untextured());
            let pose = Actor::new(&robot, Mood::Neutral)
                .without_idle()
                .evaluate(0.0);
            plaza::footprint(&robot, &pose)
        })
        .collect();
    let placed = plaza::layout(&prints, 1600, 1000);
    assert_eq!(plaza::clashes(&placed, &prints), Vec::<Clash>::new());
    assert!(
        placed.label_scale >= 2,
        "labels at {} px",
        placed.label_scale
    );

    // The rules do catch a crowd: every robot on one spot covers faces and
    // stacks labels.
    let crowd = Plaza {
        offsets: vec![[0.0; 3]; prints.len()],
        ..placed
    };
    let found = plaza::clashes(&crowd, &prints);
    assert!(found.iter().any(|c| matches!(c, Clash::Face { .. })));
    assert!(found.iter().any(|c| matches!(c, Clash::Labels(..))));
}

/// A footprint poses each skinned vertex on the CPU by the skinning
/// formula: each bone the vertex keeps carries the vertex's rest position
/// by the bone's posed matrix times its inverse rest matrix, and the
/// carried points are summed scaled by the bone's weight. A vertex pulled
/// by six bones keeps its four strongest, and one pulled by two leaves its
/// unused slots on bone 0 with weight 0.
#[test]
fn a_footprint_poses_skinned_vertices_by_the_skinning_formula() {
    let mut robot = build_with(&genomes::random(SEED, 0), BuildOptions::untextured());
    let n = robot.bones.len();
    assert!(n > 6, "{n} bones");
    let positions = robot.parts[0].mesh.positions.clone();
    let influences: Vec<Vec<(usize, f64)>> = (0..positions.len())
        .map(|i| match i % 2 {
            0 => vec![(n - 1, 0.7), (1, 0.3)],
            _ => (0..6).map(|k| ((i + k) % n, 1.0 + k as f64)).collect(),
        })
        .collect();
    robot.parts[0].skin = Skin::blended(&positions, &influences);
    let Skin::Skinned { joints, weights } = robot.parts[0].skin.clone() else {
        panic!("a blended skin is skinned");
    };
    assert!(joints.iter().any(|j| j[2] == 0 && j[3] == 0));
    assert!(weights.iter().any(|w| w.iter().all(|w| *w > 0.0)));

    let mut actor = Actor::new(&robot, Mood::Happy);
    actor.play(0.0, Reaction::Done);
    let pose = actor.evaluate(0.6);
    let print = plaza::footprint(&robot, &pose);
    for (i, v) in positions.iter().enumerate() {
        let mut want = [0.0; 3];
        let mut sum = 0.0;
        for (j, w) in joints[i].iter().zip(&weights[i]) {
            sum += w;
            if *w == 0.0 {
                continue;
            }
            // Every rest matrix is the translation to the bone's joint.
            let joint = robot.bones[*j as usize].joint;
            let local = [v[0] - joint[0], v[1] - joint[1], v[2] - joint[2]];
            let q = m_apply(&pose.bones[*j as usize], local);
            for k in 0..3 {
                want[k] += w * q[k];
            }
        }
        assert!(
            (sum - 1.0).abs() <= 1e-12,
            "vertex {i} weights sum to {sum}"
        );
        let got = print.vertices[i];
        for k in 0..3 {
            assert!(
                (got[k] - want[k]).abs() < 1e-12,
                "vertex {i}: {got:?}, the formula gives {want:?}"
            );
        }
    }
}
