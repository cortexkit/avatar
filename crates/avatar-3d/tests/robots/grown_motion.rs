//! Version 4 robots moving: their longer arms, masts and grown hands keep
//! the floor, raised hands go up beside the head rather than through it, and
//! hands close with the fingers they have.

use avatar_3d::model::{Model, Skin};
use avatar_3d::motion::{Actor, Pose, REACTIONS};
use avatar_3d::robot::{extension, Version};
use avatar_small_robots::{Mood, MOODS};

use crate::grown::{assert_none, each, genome, untextured, winding};
use crate::motion::{posed, V3};
use crate::motion_floor::Bounds;

/// Every mood at rest and every reaction at `steps` times spread over it, in
/// the neutral mood and one other, without idle motion.
fn poses(model: &Model, steps: u32) -> Vec<(String, Pose)> {
    let mut out = Vec::new();
    for mood in MOODS {
        let still = || Actor::new(model, mood).without_idle();
        out.push((format!("{mood:?}"), still().evaluate(0.0)));
        if !matches!(mood, Mood::Neutral | Mood::Sleepy) {
            continue;
        }
        for reaction in REACTIONS {
            let mut actor = still();
            actor.play(0.0, reaction);
            let long = model.motion.reaction(reaction).duration;
            for k in 1..steps {
                let t = long * f64::from(k) / f64::from(steps);
                let what = format!("{mood:?} {} at {t:.2}", reaction.name());
                out.push((what, actor.evaluate(t)));
            }
        }
    }
    out
}

#[test]
fn no_part_of_a_moving_grown_robot_goes_below_the_floor() {
    let reports = each(120, |i| {
        let model = untextured(&genome(i, 80), Version::V4);
        let bounds = Bounds::new(&model);
        poses(&model, 24)
            .iter()
            .filter_map(|(what, pose)| {
                let (part, y) = bounds.lowest(&model, pose)?;
                (y < -1e-9).then(|| format!("{part} of robot {i} is at {y:.4} in {what}"))
            })
            .collect()
    });
    assert_none(&reports);
}

/// How many of `poses` have a hand inside the head.
fn hands_in_head(model: &Model, poses: &[(String, Pose)]) -> usize {
    let head = &model.parts[0];
    let Skin::Rigid { bone } = head.skin else {
        panic!("the head is rigid");
    };
    let joint = model.bones[bone].joint;
    let hands: Vec<usize> = (0..model.parts.len())
        .filter(|&p| extension(model).parts[p].entry.0 == "hand")
        .collect();
    poses
        .iter()
        .filter(|(_, pose)| {
            // Back to where the head was built: its bone's rest rotation is
            // the identity, and it is never scaled but by a squash of the
            // whole robot, whose axes the inverse takes one by one.
            let m = &pose.bones[bone];
            let axis = |k: usize| [m[4 * k], m[4 * k + 1], m[4 * k + 2]];
            let back = |p: V3| {
                let d = [0, 1, 2].map(|r| p[r] - m[12 + r]);
                [0, 1, 2].map(|k| {
                    let a = axis(k);
                    let long = a[0] * a[0] + a[1] * a[1] + a[2] * a[2];
                    (d[0] * a[0] + d[1] * a[1] + d[2] * a[2]) / long + joint[k]
                })
            };
            hands.iter().any(|&part| {
                posed(model, pose, part)
                    .into_iter()
                    .step_by(5)
                    .any(|p| winding(&head.mesh, back(p)) != 0)
            })
        })
        .count()
}

/// Hands go into the head in at most a quarter as many poses as version 3's,
/// whose raised hands go through a head wider than the body.
#[test]
fn grown_hands_keep_beside_the_head() {
    let count = |version| {
        let found = each(200, |i| {
            let model = untextured(&genome(i, 200), version);
            let poses = poses(&model, 8);
            let inside = hands_in_head(&model, &poses);
            vec![format!("{inside} {} {i}", poses.len())]
        });
        found.iter().fold([0, 0, 0], |[inside, all, robots], line| {
            let n: Vec<usize> = line
                .split(' ')
                .map(|n| n.parse().expect("a count"))
                .collect();
            [inside + n[0], all + n[1], robots + usize::from(n[0] > 0)]
        })
    };
    let (before, after) = (count(Version::V3), count(Version::V4));
    println!(
        "hands inside the head, poses of all and robots: version 3 {before:?}, version 4 {after:?}"
    );
    assert!(4 * after[0] <= before[0], "{after:?} against {before:?}");
}

/// How far a hand's closing fingers reach to each side of its middle, seen
/// from the wrist: the least and the greatest place across the hand.
fn reach(model: &Model, pose: &Pose, jaw: usize, side: &str) -> [f64; 2] {
    let wrist = model.bone(&format!("wrist.{side}")).expect("a wrist");
    // Across the hand in the wrist's own axes: the way the grip narrows.
    let w = &pose.bones[wrist];
    posed(model, pose, jaw)
        .into_iter()
        .map(|p| {
            let d = [0, 1, 2].map(|r| p[r] - w[12 + r]);
            d[0] * w[0] + d[1] * w[1] + d[2] * w[2]
        })
        .fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], x| {
            [lo.min(x), hi.max(x)]
        })
}

/// In the mood that closes hands the most, the fingers that close come
/// nearer to the hand's middle from both sides, a thumb among them.
#[test]
fn closing_fingers_meet_from_both_sides() {
    let mut kinds = std::collections::BTreeSet::new();
    let reports = std::sync::Mutex::new(Vec::new());
    for i in 0..120 {
        let model = untextured(&genome(i, 120), Version::V4);
        for side in ["L", "R"] {
            let name = format!("hand.{side}.jaw");
            let Some(jaw) = model.parts.iter().position(|p| p.name == name) else {
                continue;
            };
            let at = |mood| Actor::new(&model, mood).without_idle().evaluate(0.0);
            let spread = |mood| {
                let [lo, hi] = reach(&model, &at(mood), jaw, side);
                hi - lo
            };
            let open = spread(Mood::Neutral);
            let shut = MOODS.map(spread).into_iter().fold(f64::INFINITY, f64::min);
            kinds.insert(extension(&model).parts[jaw].entry.1);
            if shut > 0.97 * open {
                reports.lock().expect("no panics").push(format!(
                    "{name} of robot {i}: {open:.3} open, {shut:.3} shut"
                ));
            }
        }
    }
    assert_none(&reports.into_inner().expect("no panics"));
    assert_eq!(
        kinds.into_iter().collect::<Vec<_>>(),
        ["clamp", "claw", "pincer"]
    );
}
